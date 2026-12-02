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
import { createHash, randomUUID } from 'node:crypto';
import { readFile, rename, stat, unlink, writeFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { availableParallelism, tmpdir } from 'node:os';
import { promisify } from 'node:util';
import { brotliCompress, constants as zlib, createBrotliCompress, createGzip, gzip } from 'node:zlib';
import { basename, dirname, join, normalize, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { close as closeFile, fstat, open as openFile, read as readFrom, realpathSync, write as writeTo } from 'node:fs';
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
/** A joined object is built through one buffer of PIECE bytes, and each answer is sent through one of at most SEND. */
const PIECE = 64 * 1024, SEND = 16 * 1024;
/** How long joined words are shared before they are read from the disk again: removed words (W7) go at most this much
 *  later than from their own file. */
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

/** A file by its plain descriptor: a FileHandle that is ever lost while open ends the process (Node closes it and throws). */
const files = { open: promisify(openFile), stat: promisify(fstat), read: promisify(readFrom), write: promisify(writeTo), close: promisify(closeFile) };
const opened = async (path, flags, mode) => {
  const fd = await files.open(path, flags, mode);
  return { stat: () => files.stat(fd), read: (...a) => files.read(fd, ...a), write: (...a) => files.write(fd, ...a), close: () => files.close(fd) };
};

/** A joined object's file: opened, then its name is taken away at once, so it is gone when closed, or if the process
 *  ends in any way. Only an end between the two leaves anything: this process's one name, for an empty file. */
const temporary = (tempDir) => {
  const path = join(tempDir, `souls-joined-${process.pid}-${randomUUID()}`);
  return async () => {
    const file = await opened(path, 'wx+', 0o600);
    try { await unlink(path); } catch (e) { await file.close(); throw e; }
    return file;
  };
};

/**
 * Joined objects: `get(dir, joined, encoding)` gives `{ size, etag, encoding, read(buffer, at), done() }`; the caller calls
 * `done` once. It throws (a miss) unless every part in the range is there, and for words every words file too: the
 * writer names a part, then its words (each part has them), then the pointer (worldd's PublicWriter::flush), so a part
 * alone does not say its words are there, and nor does one in a generation being pruned.
 *
 * None is held in memory. One at a time is built, from its files, through a small buffer and the packer, to a file with
 * no name (`temporary`), and only once it is whole is it sent, from that file, to all who asked. For all worlds together:
 * at most `queueMost` are being built or waiting to be, `fileMost` files hold `fileBytes`, and `sendMost` requests wait or are
 * being sent, one small buffer each (`SEND`). Nobody waits for a build for more than `waitMs`. Past any of these, or when
 * the temporary folder is full, missing or stuck, it is a miss: the page reads each file on its own. The files' reads and
 * writes are made one at a time, so a stuck disk holds one of the process's few file threads and single files go on.
 *
 * A kept object goes, the one used longest ago first, when there is no room for another, but never while it is being
 * sent. One is built again when its first or last part is another file, and joined words after WORDS_MS.
 * `stats`: those `built`, `failed` and `late` (a wait that ended first, or no room to wait); `files`, `fileBytes`, `building`,
 * `queued` and `sending` now, and each at most.
 */
export function joinedFiles({ tempDir = process.env.ORIGIN_JOINED_DIR || tmpdir(), openTemp = temporary(tempDir), fileBytes = 16 * 2 ** 20,
  fileMost = 256, queueMost = 64, waitMs = 1000, sendMost = 1024, stats = {} } = {}) {
  const kept = new Map(); // name -> object, used longest ago first
  const making = new Map(); // name and version -> promise of an object
  Object.assign(stats, { built: 0, failed: 0, late: 0 });
  for (const k of ['files', 'fileBytes', 'building', 'queued', 'sending']) stats[k] = stats[`${k}Most`] = 0;
  const count = (k, n) => { stats[k] += n; stats[`${k}Most`] = Math.max(stats[`${k}Most`], stats[k]); };
  let turn = Promise.resolve(), disk = Promise.resolve();
  const onDisk = (act) => {
    const acted = disk.then(act);
    disk = acted.catch(() => {});
    return acted;
  };
  const free = (o) => { // once nothing reads it
    if (o.used || !o.gone || o.freed) return;
    o.freed = true;
    count('files', -1);
    count('fileBytes', -o.size);
    if (o.file) onDisk(() => o.file.close()).catch(() => {});
  };
  const drop = (name) => {
    const o = kept.get(name);
    if (!o) return;
    kept.delete(name);
    o.gone = true;
    free(o);
  };
  /** Makes room for one more file, or `bytes` more, by letting go of kept objects nobody is reading. */
  const room = (files, bytes) => {
    const full = () => stats.files + files > fileMost || stats.fileBytes + bytes > fileBytes;
    for (const [name, o] of kept) {
      if (!full()) return;
      if (!o.used) drop(name);
    }
    if (full()) throw new Error('no room');
  };
  const statOf = (s) => {
    if (!s.isFile()) throw new Error('not a file');
    return `${s.ino}:${s.size}:${s.mtimeMs}`;
  };
  const build = async (name, dir, { from, to, kind }, encoding, version) => {
    room(1, 0);
    const o = { version, at: performance.now(), size: 0, used: 1, gone: false, freed: false, file: null, encoding };
    count('files', 1);
    count('building', 1);
    const packer = encoding === 'br' ? createBrotliCompress({ params: { [zlib.BROTLI_PARAM_QUALITY]: 5 } }) : encoding === 'gzip' ? createGzip({ level: 6 }) : null;
    try {
      o.file = await onDisk(openTemp);
      const store = async (b) => {
        for (let at = 0; at < b.length;) {
          room(0, b.length - at);
          const { bytesWritten } = await onDisk(() => o.file.write(b, at, b.length - at, o.size));
          if (!bytesWritten) throw new Error('not written');
          count('fileBytes', bytesWritten);
          o.size += bytesWritten;
          at += bytesWritten;
        }
      };
      const packed = packer && (async () => { for await (const b of packer) await store(b); })();
      packed?.catch(() => {});
      // The buffer is filled again only once the packer, or the file, has taken what it holds.
      const put = packer ? (b) => Promise.race([packed.then(() => { throw new Error('ended early'); }),
        new Promise((ok, no) => packer.write(b, (e) => (e ? no(e) : ok())))]) : store;
      const buffer = Buffer.allocUnsafeSlow(PIECE), found = createHash('sha256');
      for (let n = from; n <= to; n++) {
        const part = join(dir, String(n));
        if (kind === 'words') statOf(await stat(part));
        const source = await opened(kind === 'words' ? `${part}.text` : part, 'r');
        try {
          const s = await source.stat();
          found.update(`${statOf(s)} `);
          buffer.writeUInt32BE(s.size);
          let held = 4;
          for (let at = 0; at < s.size;) {
            const { bytesRead } = await source.read(buffer, held, Math.min(PIECE - held, s.size - at), at);
            if (!bytesRead) throw new Error('cut short');
            at += bytesRead;
            held += bytesRead;
            if (held === PIECE) { await put(buffer.subarray(0, held)); held = 0; }
          }
          if (held) await put(buffer.subarray(0, held));
        } finally { await source.close(); }
      }
      if (packer) { packer.end(); await packed; }
      // Its tag is of which files it holds, not of their bytes.
      o.etag = `${packer ? 'W/' : ''}"${found.digest('hex')}"`;
      stats.built++;
      drop(name);
      kept.set(name, o);
      // Held until all who wait for it have taken it, so the next one built cannot take its room first.
      setImmediate(() => { o.used--; free(o); });
      return o;
    } catch (e) {
      stats.failed++;
      o.gone = true;
      o.used--;
      free(o);
      throw e;
    } finally {
      packer?.destroy();
      count('building', -1);
    }
  };
  const ask = (key, ...what) => {
    let m = making.get(key);
    if (m) return m;
    if (making.size >= queueMost) throw new Error('busy');
    const until = performance.now() + waitMs;
    count('queued', 1);
    m = turn.then(() => {
      if (performance.now() > until) throw new Error('late'); // nobody who asked first is still waiting
      return build(...what);
    }).finally(() => { making.delete(key); count('queued', -1); });
    turn = m.catch(() => {});
    making.set(key, m);
    return m;
  };
  const find = async (dir, joined, encoding) => {
    const name = `${dir}/${joined.from}-${joined.to}.${joined.kind} ${encoding}`;
    const version = (await Promise.all([joined.from, joined.to].map((n) => stat(join(dir, String(n)))))).map(statOf).join(' ');
    let o = kept.get(name);
    if (o && (o.version !== version || (joined.kind === 'words' && performance.now() - o.at >= WORDS_MS))) { drop(name); o = undefined; }
    if (!o) {
      let timer;
      const late = new Promise((_, no) => { timer = setTimeout(no, waitMs, new Error('late')); });
      try {
        o = await Promise.race([ask(`${name} ${version}`, name, dir, joined, encoding, version), late]);
      } catch (e) {
        if (e.message === 'late' || e.message === 'busy') stats.late++;
        throw e;
      } finally { clearTimeout(timer); }
    }
    if (o.gone) throw new Error('gone');
    kept.delete(name);
    kept.set(name, o);
    return o;
  };
  const get = async (dir, joined, encoding) => {
    if (stats.sending >= sendMost) throw new Error('busy');
    count('sending', 1);
    let o;
    try {
      o = await find(dir, joined, encoding);
    } catch (e) {
      count('sending', -1);
      throw e;
    }
    o.used++;
    let over = false;
    return {
      size: o.size, etag: o.etag, encoding: o.encoding,
      read: (buffer, at) => onDisk(() => o.file.read(buffer, 0, Math.min(buffer.length, o.size - at), at)).then((r) => r.bytesRead),
      done: () => {
        if (over) return;
        over = true;
        count('sending', -1);
        o.used--;
        free(o);
      },
    };
  };
  return { get, close: () => { for (const name of [...kept.keys()]) drop(name); } };
}

/** Sends a joined object through one small buffer, filled again only once the connection has taken what it holds. */
async function sendJoined(res, made) {
  const closed = new Promise((_, no) => res.once('close', () => no(new Error('closed'))));
  closed.catch(() => {});
  try {
    const buffer = Buffer.allocUnsafeSlow(Math.min(SEND, made.size));
    for (let at = 0; at < made.size;) {
      if (res.destroyed) return;
      const n = await made.read(buffer, at);
      if (!n) throw new Error('cut short');
      at += n;
      await Promise.race([closed, new Promise((ok, no) => res.write(buffer.subarray(0, n), (e) => (e ? no(e) : ok())))]);
    }
    res.end();
  } catch { res.destroy(); } finally { made.done(); }
}

/**
 * An origin over `dir`, with the site's pages from `site` ({web, data}; site.mjs). `stats` counts what it served.
 * `cacheBytes` bounds the immutable buffers held after their requests end (sharedFiles), and `joinedLimits` are the
 * joined objects' limits (joinedFiles; `stats.joined`). `stallMs` is how long a response may go with its reader taking
 * nothing before the connection is closed (`stats.stalled`).
 */
export function createOrigin(dir, site = {}, { cacheBytes = Number(process.env.ORIGIN_CACHE_MB ?? 64) * 2 ** 20, joinedLimits, stallMs = 20_000 } = {}) {
  const root = resolve(dir), pages = siteRoutes(site), worlds = worldRoutes(site.worldRoutes), upgrade = upgradeRefusal(site.client);
  const stats = { pointer: 0, immutable: 0, miss: 0, stalled: 0, perPath: recentCounts(PATHS_MOST), bytes: {}, joined: {} }; // bytes: served, by first segment (O11)
  const shared = sharedFiles(cacheBytes, stats);
  const encode = encoder(stats);
  const joinedObjects = joinedFiles({ ...joinedLimits, stats: stats.joined });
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
    const served = file.slice(root.length + 1); // what it counts as: one name for a file, however its URL is written
    // V4: a day's event index whose hours split off sits in the day's directory, beside them, as `day` (worldd's
    // history mirror); its URL stays the day's.
    if (EVENTS_DAY.test(rel) && (await stat(file).then((s) => s.isDirectory(), () => false))) file = join(file, 'day');
    const kind = kindOf(file);
    if (!kind) return miss();
    const joined = joinedOf(file.slice(root.length));
    if (joined) {
      let made;
      try { made = await joinedObjects.get(dirname(file), joined, chooseEncoding(req.headers['accept-encoding'])); } catch { return miss(); }
      stats.immutable++;
      stats.perPath.set(rel, (stats.perPath.get(rel) ?? 0) + 1);
      if (req.method === 'GET') stats.bytes[rel.split('/')[0]] = (stats.bytes[rel.split('/')[0]] ?? 0) + made.size;
      res.writeHead(200, {
        'content-type': 'application/octet-stream', 'cache-control': joined.kind === 'words' ? TEXT : IMMUTABLE, etag: made.etag,
        vary: 'accept-encoding', ...(made.encoding ? { 'content-encoding': made.encoding } : {}), 'content-length': made.size,
      });
      if (req.method === 'HEAD') { made.done(); return res.end(); }
      res.setTimeout(stallMs, () => { stats.stalled++; res.destroy(); });
      return sendJoined(res, made);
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
  server.on('close', joinedObjects.close);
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
      stalled: stats.stalled, reads: stats.reads, bytes: stats.bytes, joined: stats.joined, cpu_s: (cpu.user + cpu.system) / 1e6, rss_bytes: process.memoryUsage.rss() };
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
