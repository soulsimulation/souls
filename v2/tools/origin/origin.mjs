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
// (requests by kind, requests per part path for the newest of them, processor seconds) and exits.
//
// Several processes serve one port (`processCount`, ORIGIN_PROCESSES; #4018: one thread saturated near 1,000 viewers):
// this one then only starts them, starts again any that ends, and sums their figures (`supervise`).
import { fork } from 'node:child_process';
import { createHash } from 'node:crypto';
import { readFile, rename, stat, writeFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { createConnection } from 'node:net';
import { availableParallelism } from 'node:os';
import { promisify } from 'node:util';
import { brotliCompress, constants as zlib, createBrotliCompress, gzip } from 'node:zlib';
import { pipeline } from 'node:stream';
import { basename, dirname, join, normalize, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { close as closeFile, fstat, open as openFile, read as readFrom, realpathSync } from 'node:fs';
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

/** The most paths of numbered files (parts) a process keeps its requests for: 34 minutes of one busy world's parts. */
const PATHS_MOST = 4096;
/** #6531: a world's stream pointer, as the origin is asked for it (`/s/w/<world>/...` less the proxy's `/s`). */
const WORLD_POINTER = /^w\/([0-9a-f]{32}-[0-9a-f]{32}-[0-9]+)\/(?:[^/]+\/)*pointer$/;

/**
 * #6531: tells the machine's alarm daemon (`socket`, ORIGIN_ALARMS) that a world's stream pointer was served, so a
 * sleeping world someone watches is woken for its due changes: `watched <world>`, at most once each `everyMs` a world,
 * sent and forgotten (a daemon that is down or refuses changes nothing here). No socket: nothing is sent.
 */
export function watchedSender(socket, { everyMs = 60_000, now = Date.now } = {}) {
  const last = new Map();
  return (served) => {
    const world = socket && WORLD_POINTER.exec(served.split(sep).join('/'))?.[1];
    if (!world) return false;
    const t = now();
    if (t - (last.get(world) ?? -Infinity) < everyMs) return false;
    // A name read more than a minute ago is forgotten, so the map holds about a minute's worlds.
    if (last.size >= 1024) for (const [w, at] of last) if (t - at >= everyMs) last.delete(w);
    last.set(world, t);
    const c = createConnection(socket, () => c.end(`watched ${world}\n`));
    c.on('error', () => {});
    c.on('data', () => {});
    c.setTimeout(2_000, () => c.destroy());
    return true;
  };
}
const NUMBERED = /(?:^|\/)\d+$/;

/**
 * Counts by key for the newest `most` keys at most (#5667): the newest half, and the half before it, which goes all at
 * once when the newest is full. A key used again moves to the newest with its count. `dropped` counts those let go; one
 * of them that comes back starts again from 1, and can be let go again.
 */
export function recentCounts(most) {
  let newest = new Map(), before = new Map(), dropped = 0;
  return {
    add(key) {
      let n = newest.get(key);
      if (n === undefined) {
        n = before.get(key) ?? 0;
        before.delete(key);
        if (newest.size >= most / 2) {
          dropped += before.size;
          before = newest;
          newest = new Map();
        }
      }
      newest.set(key, n + 1);
    },
    entries: () => [...before, ...newest],
    get size() { return before.size + newest.size; },
    get dropped() { return dropped; },
  };
}

/** What keeping one file costs beside its bytes: its path, version, ETag and entries (about 1 KB, measured on #5667). */
const HELD_EACH = 1024;

/**
 * Immutable files shared by path: `get(file)` gives `{ body, etag }` for the file as it is on disk now, reading it
 * only when no request in flight, no held buffer and no buffer a response still holds has that version (inode,
 * size, modification time). `held` is the newest buffers up to `cacheBytes`, each counted as its bytes and HELD_EACH, so
 * small and empty files have a limit too; `live` finds any other still in use.
 * `stats.reads` counts reads from disk.
 */
export function sharedFiles(cacheBytes, stats = {}) {
  const held = new Map(); // file -> entry, oldest first
  const live = new Map(); // file -> { version, etag, ref: WeakRef(body) }
  const reading = new Map(); // file -> { version, promise }
  const cost = (e) => e.body.length + HELD_EACH;
  const gone = new FinalizationRegistry(({ file, ref }) => { if (live.get(file)?.ref === ref) live.delete(file); });
  let heldBytes = 0;
  stats.reads = 0;
  const hold = (file, e) => {
    const old = held.get(file);
    if (old) { held.delete(file); heldBytes -= cost(old); }
    if (cost(e) > cacheBytes) return;
    held.set(file, e);
    heldBytes += cost(e);
    for (const [f, o] of held) {
      if (heldBytes <= cacheBytes) break;
      held.delete(f);
      heldBytes -= cost(o);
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
export const PARTS_MOST = 128, WORDS_MOST = 1024, STEP = 4;
/** Each answer of a joined object is sent through one buffer of at most SEND bytes. */
const SEND = 16 * 1024;
/** #7960: how joined words are packed for a reader that takes br. Before #7986 each part's words file held the world's
 *  whole table of words again (Eden: 152 files of 197 KB, a 30 MB object, sent as it is to every page that joined; a
 *  generation written then, or a writer's first part after a start, still does), so a window
 *  over one file (lgwin 18, 256 KB) packs it to 41 KB in about 25 ms. Quality 3 holds an encoder of about 1.4 MB
 *  while it packs (quality 4 and up: 5 MB), for tens of ms where the 30 MB answer took seconds of the network. gzip's 32 KB window finds none of that (6 MB), so only br is offered. */
export const JOINED_WORDS_BR = { params: { [zlib.BROTLI_PARAM_QUALITY]: 3, [zlib.BROTLI_PARAM_LGWIN]: 18 } };
/** How many of a joined object's files are looked up at once. */
const LOOK_AT_ONCE = 8;
const JOINED = /(?:^|\/)g\/[0-9a-f]{64}\/(0|[1-9]\d{0,9})-(0|[1-9]\d{0,9})\.(parts|words)$/;

/** The joined object `path` names (`{ from, to, kind }`), or null. Only a block's start and a cut-off name one, so a
 *  generation has few and every page asks for the same. */
export function joinedOf(path) {
  const m = JOINED.exec(path);
  if (!m) return null;
  const from = Number(m[1]), to = Number(m[2]), kind = m[3], most = kind === 'parts' ? PARTS_MOST : WORDS_MOST;
  return from % most === 0 && to >= from && to - from < most && (to + 1) % STEP === 0 ? { from, to, kind } : null;
}

/** A file by its plain descriptor: a FileHandle that is ever lost while open ends the process (Node closes it and throws). */
const files = { open: promisify(openFile), stat: promisify(fstat), read: promisify(readFrom), close: promisify(closeFile) };

/**
 * What a joined object holds: `{ size, etag, path(k), inos, sizes }`, its k-th file and each one's inode and size. It
 * throws (a miss) unless every part in the range is there, and for words every words file too: the writer names a
 * part, then its words (each part has them), then the pointer (worldd's PublicWriter::flush), so a part alone does not
 * say its words are there, and nor does one in a generation being pruned. Its tag is of which files it holds (inode,
 * size, modification time), not of their bytes. Files are looked up a few at a time, and only two numbers are kept for
 * each: a hundred worlds joining at once look up 72,000, and keeping what each lookup gives took 150 MB of heap.
 */
async function lookJoined(dir, { from, to, kind }) {
  const count = to - from + 1, inos = new Float64Array(count), sizes = new Float64Array(count), tag = createHash('sha256');
  const path = (k) => join(dir, kind === 'words' ? `${from + k}.text` : String(from + k));
  let size = 0;
  for (let at = 0; at < count; at += LOOK_AT_ONCE) {
    const found = await Promise.all(Array.from({ length: Math.min(LOOK_AT_ONCE, count - at) }, async (_, k) => {
      if (kind === 'words' && !(await stat(join(dir, String(from + at + k)))).isFile()) throw new Error('not a file');
      return stat(path(at + k));
    }));
    found.forEach((s, k) => {
      if (!s.isFile()) throw new Error('not a file');
      tag.update(`${s.ino}:${s.size}:${s.mtimeMs} `);
      inos[at + k] = s.ino;
      sizes[at + k] = s.size;
      size += 4 + s.size;
    });
  }
  return { size, etag: `"${tag.digest('hex')}"`, path, inos, sizes };
}

/**
 * Sends a joined object straight from its files: each as its length (4 bytes, big-endian) and its bytes, through one
 * buffer of at most SEND bytes, filled again only once the connection has taken what it holds. Nothing is built,
 * compressed or kept, so an answer holds that one buffer however large its object is, and many worlds joining at once
 * hold one each (#5239: building and keeping compressed objects took a process past its memory goal, and their limits
 * made most joins under load a miss). A file that is gone, or is not the one looked up, cuts the answer short of its
 * content-length, which the page and a cache take as not whole. `stats`: `sent`, `cut`, and `sending` now and at most.
 */
async function sendJoined(res, { size, path, inos, sizes }, stats) {
  stats.sending++;
  stats.sendingMost = Math.max(stats.sendingMost, stats.sending);
  let closed = false, onClose = null;
  res.once('close', () => { closed = true; onClose?.(); });
  const buffer = Buffer.allocUnsafeSlow(Math.min(SEND, size));
  let held = 0;
  const flush = async () => {
    if (!held) return;
    if (closed || res.destroyed) throw new Error('closed');
    await new Promise((ok, no) => {
      onClose = () => no(new Error('closed'));
      res.write(buffer.subarray(0, held), (e) => (e ? no(e) : ok()));
    });
    onClose = null;
    held = 0;
  };
  try {
    for (let k = 0; k < sizes.length; k++) {
      const fd = await files.open(path(k), 'r');
      try {
        const s = await files.stat(fd), length = sizes[k];
        if (s.ino !== inos[k] || s.size !== length) throw new Error('not the file looked up');
        if (held + 4 > buffer.length) await flush();
        buffer.writeUInt32BE(length, held);
        held += 4;
        for (let at = 0; at < length;) {
          if (held === buffer.length) await flush();
          const { bytesRead } = await files.read(fd, buffer, held, Math.min(buffer.length - held, length - at), at);
          if (!bytesRead) throw new Error('cut short');
          at += bytesRead;
          held += bytesRead;
        }
      } finally { await files.close(fd); }
    }
    await flush();
    res.end();
    stats.sent++;
  } catch {
    stats.cut++;
    res.destroy();
  } finally { stats.sending--; }
}

/**
 * #7960 (scaling): joined words packed once and kept, so a join wave packs each object once (about 25 ms and a 1.4 MB
 * encoder on Eden), not once per page. `key` names the object and the files it holds (lookJoined's tag), so words
 * written again (W7) are a new key. Requests while it packs share the one packing. The newest are kept up to `most`
 * bytes of packed objects (Eden's is 41 KB); `stats.packedWords` is the gauge: entries, bytes, packs, hits, and fails
 * (an object that could not be read whole: that request packs on its way, as before). → (key, found) => Buffer|null
 */
export function packedWords(most, stats, send) {
  const kept = new Map(), gauge = stats.packedWords = { entries: 0, bytes: 0, most, packs: 0, hits: 0, fails: 0 };
  const count = () => { gauge.entries = kept.size; gauge.bytes = [...kept.values()].reduce((a, e) => a + (e.body?.length ?? 0), 0); };
  return async (key, found) => {
    const had = kept.get(key);
    if (had) { gauge.hits++; kept.delete(key); kept.set(key, had); return had.body ?? had.packing; }
    const e = {};
    kept.set(key, e);
    gauge.packs++;
    e.packing = new Promise((done) => {
      const out = createBrotliCompress(JOINED_WORDS_BR), chunks = [];
      let ended = false;
      out.on('data', (c) => chunks.push(c));
      out.on('end', () => { ended = true; done(Buffer.concat(chunks)); });
      out.on('close', () => { if (!ended) done(null); });
      out.on('error', () => done(null));
      void send(found, out);
    }).then((body) => {
      if (!body || body.length > most) { if (kept.get(key) === e) kept.delete(key); if (!body) gauge.fails++; count(); return body; }
      e.body = body;
      count();
      for (const k of [...kept.keys()]) { if (gauge.bytes <= most) break; if (k !== key) { kept.delete(k); count(); } }
      return body;
    });
    return e.packing;
  };
}

/**
 * An origin over `dir`, with the site's pages from `site` ({web, data}; site.mjs). `stats` counts what it served.
 * `cacheBytes` bounds the immutable buffers held after their requests end (sharedFiles); joined objects are sent from
 * their files (sendJoined; `stats.joined`). `stallMs` is how long a response may go with its reader taking nothing
 * before the connection is closed (`stats.stalled`).
 */
export function createOrigin(dir, site = {}, { cacheBytes = Number(process.env.ORIGIN_CACHE_MB ?? 64) * 2 ** 20, packedBytes = Number(process.env.ORIGIN_PACKED_WORDS_MB ?? 8) * 2 ** 20, stallMs = 20_000, alarms = process.env.ORIGIN_ALARMS } = {}) {
  const watched = watchedSender(alarms);
  const root = resolve(dir), pages = siteRoutes(site), worlds = worldRoutes(site.worldRoutes, site.machines), upgrade = upgradeRefusal(site.client);
  const stats = { pointer: 0, immutable: 0, miss: 0, stalled: 0, passed: 0, passFailed: 0, passRefused: 0, machines: worlds.state.machines, perPath: recentCounts(PATHS_MOST), bytes: {}, // bytes: served, by first segment (O11)
    joined: { sent: 0, cut: 0, sending: 0, sendingMost: 0 } };
  const shared = sharedFiles(cacheBytes, stats);
  const encode = encoder(stats);
  const packedJoined = packedWords(packedBytes, stats, (found, out) => sendJoined(out, found, stats.joined));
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
      // #6537: the stream and history of a world on another listed machine, from that machine's own origin
      if (worlds.pass(req, res, stats)) return;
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
    const served = file.slice(root.length + 1); // what it counts as: one name for a file, however its URL is written
    // V4: a day's event index whose hours split off sits in the day's directory, beside them, as `day` (worldd's
    // history mirror); its URL stays the day's.
    if (EVENTS_DAY.test(rel) && (await stat(file).then((s) => s.isDirectory(), () => false))) file = join(file, 'day');
    const kind = kindOf(file);
    if (!kind) return miss();
    const joined = joinedOf(file.slice(root.length));
    if (joined) {
      let found;
      try { found = await lookJoined(dirname(file), joined); } catch { return miss(); }
      stats.immutable++;
      stats.perPath.add(served);
      if (req.method === 'GET') {
        const first = served.split(sep, 1)[0];
        stats.bytes[first] = (stats.bytes[first] ?? 0) + found.size;
      }
      // #7960: joined words go packed as br (JOINED_WORDS_BR)
      const packed = joined.kind === 'words' && chooseEncoding(req.headers['accept-encoding']) === 'br';
      // #7960 (scaling): packed once per object and its files (its tag), and kept (packedWords): N joiners pay once
      const kept = packed ? await packedJoined(`${dirname(file)}|${joined.from}-${joined.to}|${found.etag}`, found) : null;
      res.writeHead(200, {
        'content-type': 'application/octet-stream', 'cache-control': joined.kind === 'words' ? TEXT : IMMUTABLE,
        ...(packed ? { 'content-encoding': 'br', vary: 'accept-encoding', etag: `W/${found.etag}`, ...(kept ? { 'content-length': kept.length } : {}) }
          : { etag: found.etag, 'content-length': found.size }),
      });
      if (req.method === 'HEAD') return res.end();
      res.setTimeout(stallMs, () => { stats.stalled++; res.destroy(); });
      if (!packed) return sendJoined(res, found, stats.joined);
      if (kept) return res.end(kept);
      // not kept (it could not be packed whole): packed on the way; a cut answer ends the stream unfinished (no last
      // chunk), which the page and a cache take as not whole
      const out = createBrotliCompress(JOINED_WORDS_BR);
      pipeline(out, res, () => {});
      return sendJoined(out, found, stats.joined);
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
    if (kind === 'pointer') watched(served);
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
    if (NUMBERED.test(served)) stats.perPath.add(served);
    if (req.method === 'GET') {
      const first = served.split(sep, 1)[0];
      stats.bytes[first] = (stats.bytes[first] ?? 0) + body.length;
    }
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

/**
 * The `stats` line printed at exit, from one or more processes' ends (`{ pointer, immutable, miss, parts, partsDropped,
 * cpuSeconds }`). The part figures are of the newest part paths each process kept; `partsDropped` is how many it let go,
 * so they are of every part only when it is 0. The others are exact.
 */
export function endStats(ends) {
  const perPart = new Map();
  for (const e of ends) for (const [p, n] of Object.entries(e.parts)) perPart.set(p, (perPart.get(p) ?? 0) + n);
  const parts = [...perPart.values()], sum = (k) => ends.reduce((a, e) => a + e[k], 0);
  return {
    pointer: sum('pointer'), immutable: sum('immutable'), miss: sum('miss'),
    parts: parts.length, perPartMax: Math.max(0, ...parts),
    perPartMean: parts.length ? parts.reduce((a, b) => a + b, 0) / parts.length : 0,
    partsDropped: sum('partsDropped'),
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
      stalled: stats.stalled, passed: stats.passed, passFailed: stats.passFailed, passRefused: stats.passRefused, machines: stats.machines, reads: stats.reads, bytes: stats.bytes, joined: stats.joined, packedWords: stats.packedWords, cpu_s: (cpu.user + cpu.system) / 1e6, rss_bytes: process.memoryUsage.rss() };
  };
  const end = () => {
    const f = figures();
    const parts = Object.fromEntries(stats.perPath.entries());
    return { pointer: f.pointer, immutable: f.immutable, miss: f.miss, parts, partsDropped: stats.perPath.dropped, cpuSeconds: f.cpu_s };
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
