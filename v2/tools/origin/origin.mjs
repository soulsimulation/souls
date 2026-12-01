// The viewer's origin (Engine v2 V2, #2711): a plain file server over the directory V1's stream writer fills
// (worldd::view_out), run apart from the world process. Caches in front of it keep what its headers say
// (v2/docs/viewer-cache.md):
//
// - a part, and a bundle's header: `public, max-age=31536000, immutable, no-transform` (never changes once written);
// - a text file (`<n>.text`, `baseline.text`: a part's words): `public, max-age=60, no-transform`, so a removal that
//   writes it again without the removed words (W7, #2826) reaches every cache within a minute;
// - the pointer: `public, max-age=1, no-transform`, the shortest whole number of seconds at or above half a period
//   (max-age takes whole seconds; half of V1's 0.5 s period would round to 0, and every read would reach here);
// - every 404, a temporary file (`*.tmp`) and any URL with a query string: `no-store`. A 404 a browser asked for as a
//   page (Accept naming text/html, not an API path) carries site.mjs's "No page here" page (C1, #3673).
//
// Each 200 carries a strong ETag, the SHA-256 of the bytes, which the reader tool checks.
//
// An immutable file of at least COMPRESS_FROM bytes that packs well (a generation's baseline, 8.8 MB on Eden, 1.1 MB
// as brotli) is served encoded to a reader that accepts it: br, else gzip, compressed once per file in each process
// and held with its buffer (`encoded`), with `Vary: Accept-Encoding`. Its ETag is the decoded bytes' hash, which is
// what a reader checks, made weak (`W/"…"`) on an encoded copy. A request with one valid `Range` (a crossing reader
// asks for a baseline's first 16 bytes, worker.ts) gets those bytes of the decoded file, 206, never encoded.
//
// Memory, with stallMs: a stalled reader of an encoded copy pins only that copy (about 1.1 MB for Eden's 9 MB
// baseline); a 206 is a view of the shared decoded buffer and pins it for up to stallMs; the packed copies add at most
// about 0.32 times the held bytes in a process when both br and gzip are asked for (Eden: 1.11 + 1.83 MB a 9 MB file).
//
// An immutable file is read once and its one buffer is shared by every request for it (#4018: a join wave of 250
// viewers, each with its own copy of a 9 MB baseline, took the origin past its unit's 256 MB). Requests in flight
// share one read; the newest `cacheBytes` (ORIGIN_CACHE_MB, default 64) stay held after it, and a buffer a slow
// response still holds is found again. Each request checks the file's inode, size and modification time, so a file
// removed or replaced on disk answers as it does on disk. The pointer is read afresh for every request.
//
// The site's own pages (/changelog, /changelog.md, /v1/feed, /ops; O23, #3324) are answered first, by site.mjs, from
// the page's files and the release's news (SOULS_WEB, SOULS_DATA); every other path is a stream file as above.
// Usage: node origin.mjs <dir> [port] [host]. Prints `origin <port>`; on SIGTERM or SIGINT prints `stats {json}`
// (requests by kind, requests per part path, processor seconds) and exits.
//
// Several processes serve one port (`processCount`, ORIGIN_PROCESSES; #4018: one thread saturated near 1,000 viewers):
// this one then only starts them, starts again any that ends, and sums their figures (`supervise`).
import { fork } from 'node:child_process';
import { createHash } from 'node:crypto';
import { readFile, rename, stat, writeFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { availableParallelism } from 'node:os';
import { promisify } from 'node:util';
import { brotliCompress, constants as zlib, gzip } from 'node:zlib';
import { basename, dirname, join, normalize, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { realpathSync } from 'node:fs';
import { noPage, siteRoutes, wantsPage } from './site.mjs';
import { upgradeRefusal } from './upgrade-refusal.mjs';
import { worldRoutes } from './world-routes.mjs';

export const IMMUTABLE = 'public, max-age=31536000, immutable, no-transform';
export const POINTER = 'public, max-age=1, no-transform';
/** A stream's text file: written again whole when words are removed (W7, #2826), so kept a minute at most. */
export const TEXT = 'public, max-age=60, no-transform';
/** A world's public history object that is rewritten in place: asked again each time, a 304 while its ETag holds. */
export const REVALIDATE = 'public, no-cache, no-transform';
export const MISS = 'no-store';
/** Smaller immutable files (a part is a few hundred bytes, already packed) are always sent as they are. */
export const COMPRESS_FROM = 16 * 1024;

const brotli = promisify(brotliCompress), gz = promisify(gzip);
// A baseline: brotli 5 packs Eden's 8.8 MB to 1.11 MB in 63 ms (quality 9: 1.09 MB in 167 ms); gzip 6 to 1.83 MB in 154 ms.
const ENCODERS = {
  br: (b) => brotli(b, { params: { [zlib.BROTLI_PARAM_QUALITY]: 5, [zlib.BROTLI_PARAM_SIZE_HINT]: b.length } }),
  gzip: (b) => gz(b, { level: 6 }),
};

/** The encoding a request's Accept-Encoding takes: br, else gzip, else none (q=0 refuses one). */
export function chooseEncoding(accept = '') {
  const take = new Map();
  for (const part of String(accept).toLowerCase().split(',')) {
    const [name, ...params] = part.trim().split(';');
    const q = params.map((p) => p.trim()).find((p) => p.startsWith('q='));
    take.set(name.trim(), q === undefined ? 1 : Number(q.slice(2)));
  }
  for (const e of ['br', 'gzip']) if ((take.get(e) ?? take.get('*') ?? 0) > 0) return e;
  return null;
}

/**
 * `body` encoded as `encoding`, once per buffer: every request for that buffer shares one compression, and the
 * result lives as long as the buffer. Null when it does not pack to nine tenths or less (sent as it is).
 */
export function encoder(stats = {}) {
  const held = new WeakMap(); // body -> { br: Promise<Buffer|null>, gzip: … }
  stats.compressions = 0;
  return (body, encoding) => {
    let e = held.get(body);
    if (!e) held.set(body, (e = {}));
    if (!e[encoding]) stats.compressions++;
    return (e[encoding] ??= ENCODERS[encoding](body).then((out) => (out.length <= body.length * 0.9 ? out : null), () => null));
  };
}

/**
 * The one byte range `range` names in a file of `size` bytes ({start, end} inclusive), 'unsatisfiable' (it starts past
 * the end, or asks for the last 0 bytes), or null: no range, more than one, or an invalid one (first after last), which
 * RFC 9110 14.1.1 treats as absent (the whole file).
 */
export function byteRange(range, size) {
  const m = /^bytes=(\d*)-(\d*)$/.exec(String(range ?? '').trim());
  if (!m || (m[1] === '' && m[2] === '')) return null;
  if (m[1] !== '' && m[2] !== '' && Number(m[1]) > Number(m[2])) return null;
  let start, end;
  if (m[1] === '') { start = Math.max(0, size - Number(m[2])); end = size - 1; }
  else { start = Number(m[1]); end = m[2] === '' ? size - 1 : Math.min(Number(m[2]), size - 1); }
  return start > end || start >= size ? 'unsatisfiable' : { start, end };
}
const SLICE = 256 * 1024; // a response body is written this much at a time (createOrigin's stallMs)

/** A day's object of a world's public event index (`…/history/everyone/events/<day>`). */
const EVENTS_DAY = /(?:^|\/)history\/everyone\/events\/-?\d+$/;

/**
 * Whether `path` is a world's public history object that worldd's mirror rewrites in place (`history_mutable_key`):
 * the event index and counts, a day's bundle index and a numbered (open) bundle. A content-addressed bundle
 * (`<start>-<sha256>`) and the header never change, and stay immutable.
 */
export function rewritten(path) {
  return /(?:^|\/)history\/everyone\/(?:events|counts)\/[^/]+(?:\/[^/]+)*$/.test(path)
    || /(?:^|\/)history\/bundles\/-?\d+\/(?:index|-?\d+)$/.test(path);
}

/** What a path is: the pointer, an immutable file (a part or a header), or nothing to serve. */
export function kindOf(path) {
  const name = basename(path);
  if (name.endsWith('.tmp')) return null;
  if (name === 'pointer' || /(?:^|\/)history\/live$/.test(path)) return 'pointer';
  return 'immutable';
}

/**
 * Immutable files shared by path: `get(file)` gives `{ body, etag }` for the file as it is on disk now, reading it
 * only when no request in flight, no held buffer and no buffer a response still holds has that version (inode,
 * size, modification time). `held` is the newest buffers up to `cacheBytes`; `live` finds any other still in use.
 * `stats.reads` counts reads from disk.
 */
export function sharedFiles(cacheBytes, stats = {}) {
  const held = new Map(); // file -> entry, oldest first
  const live = new Map(); // file -> { version, etag, ref: WeakRef(body) }
  const reading = new Map(); // file -> { version, promise }
  const gone = new FinalizationRegistry(({ file, ref }) => { if (live.get(file)?.ref === ref) live.delete(file); });
  let heldBytes = 0;
  stats.reads = 0;
  const hold = (file, e) => {
    const old = held.get(file);
    if (old) { held.delete(file); heldBytes -= old.body.length; }
    if (e.body.length > cacheBytes) return;
    held.set(file, e);
    heldBytes += e.body.length;
    for (const [f, o] of held) {
      if (heldBytes <= cacheBytes) break;
      held.delete(f);
      heldBytes -= o.body.length;
    }
  };
  return async (file) => {
    const s = await stat(file);
    if (!s.isFile()) throw new Error('not a file');
    const version = `${s.ino}:${s.size}:${s.mtimeMs}`;
    let e = held.get(file);
    if (e?.version === version) { hold(file, e); return e; }
    const l = live.get(file), body = l?.version === version ? l.ref.deref() : undefined;
    if (body) { e = { version, etag: l.etag, body }; hold(file, e); return e; }
    let r = reading.get(file);
    if (r?.version !== version) {
      r = { version, promise: readFile(file).then((b) => {
        stats.reads++;
        const n = { version, body: b, etag: `"${createHash('sha256').update(b).digest('hex')}"` };
        const ref = new WeakRef(b);
        live.set(file, { version, etag: n.etag, ref });
        gone.register(b, { file, ref });
        hold(file, n);
        return n;
      }).finally(() => { if (reading.get(file) === r) reading.delete(file); }) };
      reading.set(file, r);
    }
    return r.promise;
  };
}

/** #5239: joined objects. The page's side, and their format, is apps/web/src/v2-engine/source/joined.ts. */
export const PARTS_MOST = 128, WORDS_MOST = 1024, STEP = 4, ABSENT = 0xffffffff;
/** The largest one that is made in memory, so it can be packed and shared; a larger one goes straight from its files. */
export const JOINED_WHOLE = 4 * 2 ** 20;
/** How long joined words are shared before they are read from the disk again: removed words (W7) go as soon as now. */
const WORDS_MS = 1000;
const JOINED = /(?:^|\/)g\/[0-9a-f]{64}\/(0|[1-9]\d{0,9})-(0|[1-9]\d{0,9})\.(parts|words)$/;

/** The joined object `path` names (`{ from, to, kind }`), or null. Only a block's start and a cut-off name one, so a
 *  generation has few and every page asks for the same. */
export function joinedOf(path) {
  const m = JOINED.exec(path);
  if (!m) return null;
  const from = Number(m[1]), to = Number(m[2]), kind = m[3], most = kind === 'parts' ? PARTS_MOST : WORDS_MOST;
  return from % most === 0 && to >= from && to - from < most && (to + 1) % STEP === 0 ? { from, to, kind } : null;
}

/**
 * Joined objects: `get(dir, joined, encoding)` gives `{ size, etag, encoding, chunks }`, `chunks()` its bytes in order.
 * It throws unless every part in the range is there, so an object is never sent without one; a part is named after its
 * words, so its words are then all there too.
 *
 * One of at most JOINED_WHOLE is made in memory and packed, once for all who ask while it is made or kept. Those kept
 * (as sent) are the newest within `keepBytes`. Those being made hold at most `buildBytes` together, three times each
 * one's size (its files, the object, its packed bytes). Both are for every world together, and neither makes anyone
 * wait or go without: one that would pass them, and any larger one, goes straight from its files, one at a time and
 * unpacked. A kept one is made again when its first or last part is another file, and joined words after WORDS_MS.
 * `stats` counts those `built` and `straight`, and has the bytes kept, being made now and at most. `onMade` is given
 * each object made, before it is packed (tests).
 */
export function joinedFiles({ shared, encode, keepBytes = 16 * 2 ** 20, buildBytes = 32 * 2 ** 20, stats = {}, onMade = () => {} }) {
  const kept = new Map(); // name -> { version, at, size, ... }, oldest first
  const making = new Map(); // name -> { version, promise }
  Object.assign(stats, { built: 0, straight: 0, keptBytes: 0, buildingBytes: 0, buildingMost: 0 });
  const drop = (name) => {
    const e = kept.get(name);
    if (e && kept.delete(name)) stats.keptBytes -= e.size;
  };
  const keep = (name, e) => {
    drop(name);
    if (e.size > keepBytes) return;
    kept.set(name, e);
    stats.keptBytes += e.size;
    for (const old of kept.keys()) {
      if (stats.keptBytes <= keepBytes) break;
      drop(old);
    }
  };
  const statOf = async (file) => {
    const s = await stat(file);
    if (!s.isFile()) throw new Error('not a file');
    return { size: s.size, version: `${s.ino}:${s.size}:${s.mtimeMs}` };
  };
  const absent = (e) => {
    if (e?.code !== 'ENOENT') throw e;
    return null;
  };
  /** Each file's length, then its bytes, read as they are taken. A file gone or changed since it was counted throws. */
  async function* straight(files) {
    for (const { path, size } of files) {
      const head = Buffer.allocUnsafe(4);
      head.writeUInt32BE(size ?? ABSENT);
      yield head;
      if (!size) continue;
      const { body } = await shared(path);
      if (body.length !== size) throw new Error('changed');
      yield body;
    }
  }
  const make = async (name, dir, { from, to, kind }, encoding, version) => {
    const at = performance.now(), paths = Array.from({ length: to - from + 1 }, (_, k) => join(dir, String(from + k)));
    // The parts first: one that is there has all its words.
    const parts = await Promise.all(paths.map(statOf));
    const found = kind === 'parts' ? parts : await Promise.all(paths.map((p) => statOf(`${p}.text`).catch(absent)));
    const files = found.map((f, k) => ({ path: kind === 'parts' ? paths[k] : `${paths[k]}.text`, size: f ? f.size : null }));
    const size = files.reduce((n, f) => n + 4 + (f.size ?? 0), 0), cost = size * 3;
    // Its tag is of which files it holds, not of their bytes, so it is known before any of them is read.
    const etag = `"${createHash('sha256').update(found.map((f) => f?.version ?? '-').join(' ')).digest('hex')}"`;
    if (size > JOINED_WHOLE || stats.buildingBytes + cost > buildBytes) {
      stats.straight++;
      return { size, etag, encoding: null, chunks: () => straight(files) };
    }
    stats.buildingBytes += cost;
    stats.buildingMost = Math.max(stats.buildingMost, stats.buildingBytes);
    try {
      const chunks = [];
      for await (const chunk of straight(files)) chunks.push(chunk);
      const whole = Buffer.concat(chunks, size);
      stats.built++;
      onMade(whole);
      const packed = encoding && size >= COMPRESS_FROM ? await encode(whole, encoding) : null, body = packed ?? whole;
      const made = { version, at, size: body.length, etag: packed ? `W/${etag}` : etag, encoding: packed ? encoding : null, chunks: () => [body] };
      keep(name, made);
      return made;
    } finally { stats.buildingBytes -= cost; }
  };
  return async (dir, joined, encoding) => {
    const name = `${dir}/${joined.from}-${joined.to}.${joined.kind} ${encoding}`;
    const version = (await Promise.all([joined.from, joined.to].map((n) => statOf(join(dir, String(n)))))).map((f) => f.version).join(' ');
    const e = kept.get(name);
    if (e?.version === version && (joined.kind === 'parts' || performance.now() - e.at < WORDS_MS)) { keep(name, e); return e; }
    drop(name);
    let m = making.get(name);
    if (m?.version !== version) {
      m = { version, promise: make(name, dir, joined, encoding, version).finally(() => { if (making.get(name) === m) making.delete(name); }) };
      making.set(name, m);
    }
    return m.promise;
  };
}

/** Sends `chunks`, a slice at a time, each once the last has drained. Cuts the answer if one cannot be had. */
async function sendChunks(res, chunks) {
  try {
    for await (const chunk of chunks) {
      for (let at = 0; at < chunk.length; at += SLICE) {
        if (!res.write(chunk.subarray(at, at + SLICE))) {
          await new Promise((ok, no) => {
            const closed = () => no(new Error('closed'));
            res.once('close', closed);
            res.once('drain', () => { res.off('close', closed); ok(); });
          });
        }
      }
    }
    res.end();
  } catch { res.destroy(); }
}

/**
 * An origin over `dir`, with the site's pages from `site` ({web, data}; site.mjs). `stats` counts what it served.
 * `cacheBytes` bounds the immutable buffers held after their requests end (sharedFiles), `joinedBytes` and
 * `buildBytes` the joined objects kept and being made (joinedFiles; `stats.joined`). `stallMs` is how long a response may go with its reader taking nothing before the connection is closed (`stats.stalled`).
 */
export function createOrigin(dir, site = {}, { cacheBytes = Number(process.env.ORIGIN_CACHE_MB ?? 64) * 2 ** 20, joinedBytes, buildBytes, onJoined, stallMs = 20_000 } = {}) {
  const root = resolve(dir), pages = siteRoutes(site), worlds = worldRoutes(site.worldRoutes), upgrade = upgradeRefusal(site.client);
  const stats = { pointer: 0, immutable: 0, miss: 0, stalled: 0, perPath: new Map(), bytes: {}, joined: {} }; // bytes: served, by first segment (O11)
  const shared = sharedFiles(cacheBytes, stats);
  const encode = encoder(stats);
  const joinedFile = joinedFiles({ shared, encode, keepBytes: joinedBytes, buildBytes, stats: stats.joined, onMade: onJoined });
  const server = createServer(async (req, res) => {
    const miss = () => {
      stats.miss++;
      if (wantsPage(req)) return noPage(req, res); // C1 (#3673): a person gets a page, a program the empty 404
      res.writeHead(404, { 'cache-control': MISS, 'content-length': 0 }).end();
    };
    try {
      if (upgrade.handle(req, res)) return;
      if (worlds.handle(req, res)) return;
      if (pages.handle(req, res)) return;
    } catch {
      return miss();
    }
    if (req.method !== 'GET' && req.method !== 'HEAD') return miss();
    if (req.url.includes('?')) return miss();
    let rel;
    try {
      rel = decodeURIComponent(req.url.slice(1));
    } catch {
      return miss();
    }
    let file = normalize(resolve(root, rel));
    if (!file.startsWith(root + sep)) return miss();
    // V4: a day's event index whose hours split off sits in the day's directory, beside them, as `day` (worldd's
    // history mirror); its URL stays the day's.
    if (EVENTS_DAY.test(rel) && (await stat(file).then((s) => s.isDirectory(), () => false))) file = join(file, 'day');
    const kind = kindOf(file);
    if (!kind) return miss();
    const joined = joinedOf(file.slice(root.length));
    if (joined) {
      let made;
      try { made = await joinedFile(dirname(file), joined, chooseEncoding(req.headers['accept-encoding'])); } catch { return miss(); }
      stats.immutable++;
      stats.perPath.set(rel, (stats.perPath.get(rel) ?? 0) + 1);
      if (req.method === 'GET') stats.bytes[rel.split('/')[0]] = (stats.bytes[rel.split('/')[0]] ?? 0) + made.size;
      res.writeHead(200, {
        'content-type': 'application/octet-stream', 'cache-control': joined.kind === 'words' ? TEXT : IMMUTABLE, etag: made.etag,
        vary: 'accept-encoding', ...(made.encoding ? { 'content-encoding': made.encoding } : {}), 'content-length': made.size,
      });
      if (req.method === 'HEAD') return res.end();
      res.setTimeout(stallMs, () => { stats.stalled++; res.destroy(); });
      return sendChunks(res, made.chunks());
    }
    let body, etag;
    try {
      if (kind === 'immutable') ({ body, etag } = await shared(file));
      else {
        body = await readFile(file);
        etag = `"${createHash('sha256').update(body).digest('hex')}"`;
      }
    } catch {
      return miss();
    }
    const again = kind === 'immutable' && rewritten(file);
    const cache = kind === 'pointer' ? POINTER : again ? REVALIDATE : file.endsWith('.text') ? TEXT : IMMUTABLE;
    const headers = { 'content-type': 'application/octet-stream', 'cache-control': cache, etag };
    let status = 200;
    if (kind === 'immutable') {
      headers['accept-ranges'] = 'bytes';
      const range = byteRange(req.headers.range, body.length);
      if (range === 'unsatisfiable') {
        stats.miss++;
        return res.writeHead(416, { 'cache-control': MISS, 'content-range': `bytes */${body.length}`, 'content-length': 0 }).end();
      }
      if (range) {
        status = 206;
        headers['content-range'] = `bytes ${range.start}-${range.end}/${body.length}`;
        body = body.subarray(range.start, range.end + 1);
      } else if (body.length >= COMPRESS_FROM) {
        headers.vary = 'accept-encoding';
        const encoding = chooseEncoding(req.headers['accept-encoding']);
        const packed = encoding && await encode(body, encoding);
        // weak: a strong validator names one representation's bytes (RFC 9110 8.8.3), and a Range is answered from
        // the decoded file, so an encoded copy's tag must never match a resumed download's If-Range
        if (packed) { headers['content-encoding'] = encoding; headers.etag = `W/${etag}`; body = packed; }
      }
    }
    // A rewritten history object whose ETag the reader holds: a 304 with the validators the 200 would carry (weak when
    // encoded, and its Vary). If-None-Match compares weakly (RFC 9110 13.1.2).
    if (again && status === 200 && String(req.headers['if-none-match'] ?? '').split(',').some((t) => t.trim().replace(/^W\//, '') === etag)) {
      stats[kind]++;
      return res.writeHead(304, { 'cache-control': REVALIDATE, etag: headers.etag, ...(headers.vary ? { vary: headers.vary } : {}) }).end();
    }
    stats[kind]++;
    stats.perPath.set(rel, (stats.perPath.get(rel) ?? 0) + 1);
    if (req.method === 'GET') stats.bytes[rel.split('/')[0]] = (stats.bytes[rel.split('/')[0]] ?? 0) + body.length;
    headers['content-length'] = body.length;
    res.writeHead(status, headers);
    if (req.method === 'HEAD') return res.end();
    // A reader that takes nothing for stallMs is let go: its socket closes, and the page asks again from the newest
    // baseline. Without this a stalled connection held its socket, and the buffer of the file it asked for, for as long
    // as it stayed connected (Node gives a response no time limit), one 9 MB baseline per generation it stalled on.
    // The body goes in slices of the one shared buffer, each written once the last has drained, so a slow reader that
    // keeps taking bytes resets the clock with each slice and is never let go.
    res.setTimeout(stallMs, () => { stats.stalled++; res.destroy(); });
    let at = 0;
    const more = () => {
      while (at < body.length) {
        const slice = body.subarray(at, at = Math.min(body.length, at + SLICE));
        if (!res.write(slice)) return res.once('drain', more);
      }
      res.end();
    };
    more();
  });
  server.on('upgrade', worlds.upgrade);
  server.keepAliveTimeout = 60_000;
  return { server, stats };
}

/**
 * How many origin processes share its port: `ORIGIN_PROCESSES`, else the host's cores less `ORIGIN_RESERVE_CORES`
 * (default 2: the worlds and gateway need under 2 cores at goal load, v2/docs/machines.md), at least 1. Processes
 * share one port through the kernel's SO_REUSEPORT (`listen({ reusePort })`, Linux with Node 22.12 or later); where
 * that is missing the default is 1 and more is refused.
 */
export function processCount(env = process.env, cores = availableParallelism(), platform = process.platform, node = process.versions.node) {
  const [major, minor] = node.split('.').map(Number);
  const shares = platform === 'linux' && (major > 22 || (major === 22 && minor >= 12));
  if (env.ORIGIN_PROCESSES !== undefined && env.ORIGIN_PROCESSES !== '') {
    const n = Number(env.ORIGIN_PROCESSES);
    if (!Number.isInteger(n) || n < 1) throw new Error(`ORIGIN_PROCESSES must be a whole number of at least 1, not ${env.ORIGIN_PROCESSES}`);
    if (n > 1 && !shares) throw new Error('ORIGIN_PROCESSES above 1 needs Linux and Node 22.12 or later (one port shared with reusePort)');
    return n;
  }
  if (!shares) return 1;
  const reserve = Number(env.ORIGIN_RESERVE_CORES || 2);
  return Math.max(1, cores - (Number.isFinite(reserve) && reserve >= 0 ? reserve : 2));
}

/** The `stats` line printed at exit, from one or more processes' ends (`{ pointer, immutable, miss, parts, cpuSeconds }`). */
export function endStats(ends) {
  const perPart = new Map();
  for (const e of ends) for (const [p, n] of Object.entries(e.parts)) perPart.set(p, (perPart.get(p) ?? 0) + n);
  const parts = [...perPart.values()], sum = (k) => ends.reduce((a, e) => a + e[k], 0);
  return {
    pointer: sum('pointer'), immutable: sum('immutable'), miss: sum('miss'),
    parts: parts.length, perPartMax: Math.max(0, ...parts),
    perPartMean: parts.length ? parts.reduce((a, b) => a + b, 0) / parts.length : 0,
    cpuSeconds: sum('cpuSeconds'),
  };
}

const writeStats = (file, value) => writeFile(`${file}.tmp`, JSON.stringify(value)).then(() => rename(`${file}.tmp`, file)).catch(() => {});

/**
 * One serving process: alone (prints `origin <port>`, writes ORIGIN_STATS, prints `stats {json}` at exit), or one of
 * several (ORIGIN_INDEX, set by `supervise`: it listens with reusePort and sends the same to the supervisor).
 */
function serveOne(dir, port, host, every) {
  const child = process.env.ORIGIN_INDEX !== undefined && Boolean(process.send);
  const index = child ? Number(process.env.ORIGIN_INDEX) : 0;
  const { server, stats } = createOrigin(dir);
  const started = Date.now();
  const figures = () => {
    const cpu = process.cpuUsage();
    return { index, pid: process.pid, started, pointer: stats.pointer, immutable: stats.immutable, miss: stats.miss,
      stalled: stats.stalled, reads: stats.reads, bytes: stats.bytes, joined: stats.joined, cpu_s: (cpu.user + cpu.system) / 1e6, rss_bytes: process.memoryUsage.rss() };
  };
  const end = () => {
    const f = figures();
    const parts = Object.fromEntries([...stats.perPath].filter(([p]) => /(^|\/)\d+$/.test(p)));
    return { pointer: f.pointer, immutable: f.immutable, miss: f.miss, parts, cpuSeconds: f.cpu_s };
  };
  server.listen({ port: Number(port), host, reusePort: child }, () => {
    if (child) process.send({ listening: server.address().port });
    else console.log(`origin ${server.address().port}`);
  });
  if (child) {
    setInterval(() => process.send({ figures: figures() }), every).unref();
    process.on('disconnect', () => process.exit(0)); // the supervisor is gone: never serve unsupervised
    process.on('SIGINT', () => {}); // a terminal's ^C reaches the whole group; the supervisor ends this one
    process.on('SIGTERM', () => process.send({ figures: figures(), end: end() }, () => process.exit(0)));
    return;
  }
  // O11 (#2721): bytes served by first path segment (a world's name), every 10 s, for v2/tools/ops/cost.
  const statsFile = process.env.ORIGIN_STATS;
  if (statsFile) setInterval(() => writeStats(statsFile, { started, bytes: stats.bytes, processes: [{ ...figures(), restarts: 0 }] }), every).unref();
  const stop = () => {
    console.log(`stats ${JSON.stringify(endStats([end()]))}`);
    process.exit(0);
  };
  process.on('SIGTERM', stop);
  process.on('SIGINT', stop);
}

/**
 * `n` serving processes on one port, this one not among them: the kernel spreads connections across them, so no
 * process sits in the path. The first takes the port (0: any free one), the rest join it there. One that ends is
 * started again a second later (its row's `restarts`) while the others keep serving. ORIGIN_STATS gets `bytes`
 * summed over every process this supervisor ran (an ended one's last figures kept) and `processes`, a row each.
 * Each process holds its own buffers: ORIGIN_CACHE_MB applies per process, default 32 here.
 */
async function supervise(n, dir, port, host, every) {
  const self = fileURLToPath(import.meta.url), started = Date.now(), slots = [], ends = [], retired = {};
  let shared = Number(port), stopping = false, done;
  const start = (i) => new Promise((ok, fail) => {
    const slot = (slots[i] ??= { restarts: -1 });
    slot.restarts++;
    slot.figures = null;
    slot.child = fork(self, [dir, String(shared), host], {
      env: { ...process.env, ORIGIN_INDEX: String(i), ORIGIN_CACHE_MB: process.env.ORIGIN_CACHE_MB ?? '32' },
    });
    let up = false;
    slot.child.on('message', (m) => {
      if (m.listening) { up = true; ok(m.listening); }
      if (m.figures) slot.figures = m.figures;
      if (m.end) ends.push(m.end);
    });
    slot.child.on('exit', (code, signal) => {
      for (const [w, b] of Object.entries(slot.figures?.bytes ?? {})) retired[w] = (retired[w] ?? 0) + b;
      slot.figures = null;
      slot.child = null;
      if (stopping) return slots.every((s) => !s.child) && done();
      if (!up) return fail(new Error(`origin: process ${i} ended before it listened (${signal ?? code})`));
      console.error(`origin: process ${i} ended (${signal ?? code}); starting it again in 1 s`);
      setTimeout(() => start(i).catch((e) => { console.error(String(e)); process.exit(1); }), 1000);
    });
  });
  shared = await start(0);
  await Promise.all(Array.from({ length: n - 1 }, (_, i) => start(i + 1)));
  console.log(`origin ${shared}`);
  const statsFile = process.env.ORIGIN_STATS;
  if (statsFile) setInterval(() => {
    const bytes = { ...retired };
    for (const s of slots) for (const [w, b] of Object.entries(s.figures?.bytes ?? {})) bytes[w] = (bytes[w] ?? 0) + b;
    writeStats(statsFile, { started, bytes, processes: slots.map((s, i) => ({ index: i, ...s.figures, restarts: s.restarts })) });
  }, every).unref();
  const stop = () => {
    if (stopping) return;
    stopping = true;
    done = () => {
      console.log(`stats ${JSON.stringify({ ...endStats(ends), processes: n, restarts: slots.reduce((a, s) => a + s.restarts, 0) })}`);
      process.exit(0);
    };
    setTimeout(() => { for (const s of slots) s.child?.kill('SIGKILL'); done(); }, 5000).unref();
    for (const s of slots) s.child?.kill('SIGTERM');
    if (slots.every((s) => !s.child)) done();
  };
  process.on('SIGTERM', stop);
  process.on('SIGINT', stop);
}

// tools/lib/is-main.mjs, inlined: this file is bundled or copied alone. A start through a symlink still runs main.
const startedAsScript = () => { try { return !!process.argv[1] && realpathSync(process.argv[1]) === realpathSync(fileURLToPath(import.meta.url)); } catch { return false; } };
if (startedAsScript()) {
  const [dir, port = '0', host = '127.0.0.1'] = process.argv.slice(2);
  if (!dir) throw new Error('usage: node origin.mjs <dir> [port] [host]');
  const every = Number(process.env.ORIGIN_STATS_MS || 10_000);
  const n = process.env.ORIGIN_INDEX !== undefined ? 1 : processCount();
  if (n > 1) await supervise(n, dir, port, host, every);
  else serveOne(dir, port, host, every);
}
