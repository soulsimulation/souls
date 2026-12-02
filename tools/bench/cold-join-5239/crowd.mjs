// #5239 bench (WIP, removed before the PR is ready): one local crowd of cold joins through one shared cache in front of
// a real origin process, while parts are written. The same bench as #5666's "one world, with a shared cache" table.
//   node crowd.mjs <main|5666|branch> <even|uneven> <bytes a part> <new output folder> <folder with main's copies> [viewers] [spread ms]
// Writes only in the new output folder (stream files, a stand-in replica, a peak hook, origin stats, result.json).
// Starts one origin process and ends it through its own handle (SIGTERM). Deletes nothing itself; the origin renames its
// stats file over its older one, and the branch's origin unlinks each joined object's temporary file as soon as it is
// opened. A stand-in replica, synthetic parts, no network between reader and cache (40 ms a read): not a real page,
// CDN or live speed.
import { AsyncLocalStorage } from 'node:async_hooks';
import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import { Agent, get } from 'node:http';
import { registerHooks } from 'node:module';
import { loadavg } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { brotliDecompressSync, gunzipSync } from 'node:zlib';

const [arm, shape, sizeArg, out, mainDir, viewersArg, spreadArg] = process.argv.slice(2);
const root = fileURLToPath(new URL('../../../', import.meta.url));
const src = join(root, 'apps/web/src/v2-engine/source/'), PART = Number(sizeArg), PERIOD = 500_000, FIRST = 215;
const VIEWERS = Number(viewersArg || 200), SPREAD_MS = Number(spreadArg || 10_000), PARTS = Math.max(260, FIRST + Math.ceil(SPREAD_MS / 500) + 60);
const loadBefore = loadavg();
mkdirSync(out); // refuses a folder that is there
mkdirSync(join(out, 'temps'));
const hook = join(out, 'peak.mjs'), peakFile = join(out, 'peak.txt');
writeFileSync(hook, "import { writeFileSync } from 'node:fs';\nprocess.on('exit', () => writeFileSync(process.env.PEAK_FILE, String(process.resourceUsage().maxRSS)));\n", { flag: 'wx' });

// --- the replica's stand-in: one per worker, keeps what it was given
globalThis.__v = new Map();
const fakeFile = join(out, 'replica.mjs');
writeFileSync(fakeFile, `
const v = globalThis.__v.get(Number(new URL(import.meta.url).searchParams.get('n')));
export default async function init() {}
export const readPointer = (b) => new TextDecoder().decode(b);
export class StreamPlayer {
  static fromBaseline() { return new StreamPlayer(); }
  next() { return BigInt(v.played); }
  go(b) { globalThis.__check(v, b); const n = v.played++; return JSON.stringify({ number: n, from: n * ${PERIOD}, to: (n + 1) * ${PERIOD}, version: n + 1, hash: true }); }
  play(b) { return this.go(b); }
  playDeferred(b) { return this.go(b); }
  verify() {}
  query() { return new Uint8Array([0x80]); }
  snapshot() { return globalThis.__snapshot; }
  samples() { return '[]'; }
  events() { return new Uint8Array([0x80]); }
  publicHash() { return 'state'; }
  cross() {}
  free() {}
}
`, { flag: 'wx' });
const mainWorker = pathToFileURL(join(mainDir, 'worker-main.ts')).href, realWorker = pathToFileURL(join(src, 'worker.ts')).href;
registerHooks({ resolve(s, c, next) {
  if (s === 'replica') return { url: `${pathToFileURL(fakeFile).href}?n=${new URL(c.parentURL).searchParams.get('n')}`, shortCircuit: true };
  // main's reader stands in another folder: its imports are found from where it belongs
  return next(s, c.parentURL?.startsWith(mainWorker) ? { ...c, parentURL: realWorker } : c);
} });
const { encode } = await import(pathToFileURL(join(root, 'apps/web/node_modules/cborg/cborg.js')).href);

// --- the stream: synthetic parts (64 bytes of every 100 repeat between parts), each with a words file, every third with words
const sha = (b) => createHash('sha256').update(b).digest('hex');
const ids = Buffer.concat(Array.from({ length: 400 }, (_, k) => createHash('sha512').update(`id ${k}`).digest()));
const parts = Array.from({ length: PARTS }, (_, n) => {
  const b = Buffer.alloc(PART);
  for (let at = 0, k = 0; at < PART; at += 100, k++) {
    ids.copy(b, at, (k % 400) * 64, (k % 400) * 64 + 64);
    createHash('sha512').update(`${n} ${k}`).digest().copy(b, at + 64, 0, 36);
  }
  return b;
});
const node = [new Uint8Array(16).fill(7), 1], ref = [new Uint8Array(16).fill(9), 5];
globalThis.__snapshot = encode([new Map([[1, node], [2, 'world'], [6, new Map([[30, new Map([[21, ref]])]])]])]);
const rows = (w) => Buffer.from(encode([[ref, new TextEncoder().encode(w)]])), none = Buffer.from(encode([]));
const baseline = Buffer.from(encode(new Map([[3, new Map([[1, 0]])]]))), gen = sha(baseline);
const stream = join(out, 'www/a/b/c/d'), dir = join(stream, 'g', gen);
mkdirSync(dir, { recursive: true });
mkdirSync(join(out, 'www/a/headers'), { recursive: true });
writeFileSync(join(out, 'www/a/headers/h'), 'header');
writeFileSync(join(dir, 'baseline'), baseline);
writeFileSync(join(dir, 'baseline.text'), rows('base'));
const whole = (file, b) => { writeFileSync(`${file}.tmp`, b); renameSync(`${file}.tmp`, file); };
let newest = -1;
const write = (n) => { // worldd's order: the part, its words, then (the caller) the pointer
  whole(join(dir, String(n)), parts[n]);
  whole(join(dir, `${n}.text`), n % 3 ? none : rows(`said by ${n}`));
  newest = n;
};
const point = () => whole(join(stream, 'pointer'), JSON.stringify({ newest, newestTo: (newest + 1) * PERIOD, period: PERIOD,
  anchorWorld: (newest + 1) * PERIOD, anchorWallMs: Date.now(), header: 'h', baseline: gen, generation: gen }));
for (let n = 0; n <= FIRST; n++) write(n);
point();

// --- the origin: its own process
const statsFile = join(out, 'origin-stats.json');
const origin = spawn(process.execPath, ['--import', pathToFileURL(hook).href, arm === 'main' ? join(mainDir, 'origin-main.mjs') : arm === '5666' ? join(mainDir, 'origin-5666.mjs') : join(root, 'v2/tools/origin/origin.mjs'), join(out, 'www'), '0'], {
  // One serving process, as on a Mac and in #5666's runs (on Linux the origin would otherwise start one per core).
  env: { PATH: process.env.PATH, ORIGIN_PROCESSES: '1', ORIGIN_STATS: statsFile, ORIGIN_STATS_MS: '50', ORIGIN_JOINED_DIR: join(out, 'temps'), PEAK_FILE: peakFile }, stdio: ['ignore', 'pipe', 'inherit'] });
let text = '';
origin.stdout.on('data', (d) => { text += d; });
const ended = new Promise((ok) => origin.on('exit', ok));
while (!/origin (\d+)/.test(text)) await new Promise((r) => setTimeout(r, 20));
const port = Number(/origin (\d+)/.exec(text)[1]);
let peakRss = 0, idleRss = 0, joined = null;
const sample = setInterval(() => { try { const p = JSON.parse(readFileSync(statsFile, 'utf8')).processes[0]; idleRss ||= p.rss_bytes; peakRss = Math.max(peakRss, p.rss_bytes); joined = p.joined ?? null; } catch { /* being replaced */ } }, 25);

// --- the shared cache: one location, keeps what max-age says, one request upstream for all who ask at once, asks for br
const agent = new Agent({ keepAlive: true, maxSockets: 64 });
const kept = new Map(), flying = new Map();
const up = { reads: 0, bytes: 0, urls: new Set(), per: new Map() };
const upstream = (path) => new Promise((ok, no) => {
  up.reads++;
  up.urls.add(path);
  up.per.set(path, (up.per.get(path) ?? 0) + 1);
  get({ host: '127.0.0.1', port, path, agent, headers: { 'accept-encoding': 'gzip, br' } }, (res) => {
    const chunks = [];
    res.on('data', (c) => chunks.push(c));
    res.on('error', no);
    res.on('end', () => {
      const body = Buffer.concat(chunks), enc = res.headers['content-encoding'];
      up.bytes += body.length;
      ok({ status: res.statusCode, sent: body.length, cc: res.headers['cache-control'] ?? '', body: enc === 'br' ? brotliDecompressSync(body) : enc === 'gzip' ? gunzipSync(body) : body });
    });
  }).on('error', no);
});
const cache = async (path) => {
  const k = kept.get(path);
  if (k && k.until > Date.now()) return k;
  if (!flying.has(path)) flying.set(path, upstream(path).then((e) => {
    const age = /max-age=(\d+)/.exec(e.cc);
    if (e.status === 200 && age && !/no-store/.test(e.cc)) kept.set(path, { ...e, until: Date.now() + Number(age[1]) * 1000 });
    return e;
  }).finally(() => flying.delete(path)));
  return flying.get(path);
};

// --- the readers: each page's own worker code, its reads and its first poll's end told apart by the store
const als = new AsyncLocalStorage(), wrong = [];
globalThis.__check = (v, b) => { if (!parts[v.played] || !parts[v.played].equals(b)) { wrong.push(`viewer ${v.id}: part ${v.played}`); throw new Error('wrong part'); } };
const realInterval = globalThis.setInterval, timers = [];
globalThis.fetch = async (input) => {
  const v = als.getStore(), path = new URL(String(input)).pathname;
  v.reads++;
  if (/-\d+\.(parts|words)$/.test(path)) v.joined++; else if (/\/\d+\.text$/.test(path)) v.words++; else if (/\/\d+$/.test(path)) v.parts++;
  await new Promise((r) => setTimeout(r, 40));
  const e = await cache(path);
  if (e.status === 200) v.bytes += e.sent;
  return new Response(e.status === 200 ? e.body : null, { status: e.status });
};
const viewers = [];
for (let id = 0; id < VIEWERS; id++) {
  const v = { id, played: 0, reads: 0, joined: 0, words: 0, parts: 0, bytes: 0, snapshots: 0, done: 0, errors: [] };
  globalThis.__v.set(id, v);
  const scope = { postMessage: (m) => {
    if (m.t === 'error') v.errors.push(m.message);
    if (m.t !== 'snapshot') return;
    const want = v.played === 0 ? 'base' : `said by ${Math.floor((v.played - 1) / 3) * 3}`, got = m.s.nodes[0]?.name;
    if (v.snapshots++ === 0) v.firstAt = performance.now();
    if (got !== want) wrong.push(`viewer ${id}: words "${got}", not "${want}", at ${v.played}`);
  } };
  globalThis.self = scope;
  await import(arm === 'main' ? `${mainWorker}?n=${id}` : `${realWorker}?n=${id}`);
  viewers.push({ v, scope });
}
globalThis.setInterval = (fn, ms) => {
  const v = als.getStore();
  if (!v) return realInterval(fn, ms);
  v.done = performance.now(); // the first poll has ended: the join is over, and this viewer asks nothing more
  v.newest = newest;
  return 0;
};

const cpuNow = async () => { // the stats file can be read while it is being replaced: read it again
  for (let tries = 0; ; tries++) {
    try { return JSON.parse(readFileSync(statsFile, 'utf8')).processes[0].cpu_s; } catch (e) { if (tries > 100) throw e; }
    await new Promise((r) => setTimeout(r, 10));
  }
};
const cpu0 = await cpuNow(), t0 = performance.now();
const writing = realInterval(() => { if (newest < PARTS - 2) { write(newest + 1); point(); } }, 500);
viewers.forEach(({ v, scope }, k) => {
  const at = shape === 'even' ? (k * SPREAD_MS) / VIEWERS : k < VIEWERS * 0.75 ? (k * 500) / (VIEWERS * 0.75) : 500 + ((k - VIEWERS * 0.75) * (SPREAD_MS - 500)) / (VIEWERS * 0.25);
  timers.push(setTimeout(() => { v.start = performance.now(); als.run(v, () => scope.onmessage({ data: { stream: 'http://stream.invalid/a/b/c/d/' } })); }, at));
});
while (viewers.some(({ v }) => !v.done) && performance.now() - t0 < SPREAD_MS + 50_000) await new Promise((r) => setTimeout(r, 50));
const tEnd = performance.now();
clearInterval(writing);
await new Promise((r) => setTimeout(r, 300));
const cpu1 = await cpuNow();
clearInterval(sample);
origin.kill('SIGTERM');
await ended;
agent.destroy();

const all = viewers.map(({ v }) => v), nums = (f) => all.map(f).sort((a, b) => a - b);
const span = (xs) => ({ least: xs[0], mean: Math.round((xs.reduce((a, b) => a + b, 0) / xs.length) * 10) / 10, p95: xs[Math.floor(xs.length * 0.95)], most: xs.at(-1) });
const joinedPaths = [...up.per].filter(([p]) => /-\d+\.(parts|words)$/.test(p));
const viewerReads = all.reduce((a, v) => a + v.reads, 0);
const result = {
  loadBefore, loadAfter: loadavg(), realPeakMiB: Math.round(Number(readFileSync(peakFile, 'utf8')) / 1024),
  arm, shape, partBytes: PART, viewers: VIEWERS, spreadMs: SPREAD_MS, finished: all.filter((v) => v.done).length, newestAtEnd: newest,
  reads: span(nums((v) => v.reads)), over10: all.filter((v) => v.reads > 10).length, over12: all.filter((v) => v.reads > 12).length,
  readsOf: { joined: span(nums((v) => v.joined)), parts: span(nums((v) => v.parts)), words: span(nums((v) => v.words)) },
  // reads a second at the cache (the edge), over the time the joins took, and at the origin
  edgeReadsPerSecond: Math.round(viewerReads / ((tEnd - t0) / 1000)), viewerReads, joinsSeconds: Math.round(tEnd - t0) / 1000,
  origin: { reads: up.reads, urls: up.urls.size, bytes: up.bytes, joinedUrls: joinedPaths.length, joinedAskedMost: Math.max(0, ...joinedPaths.map(([, n]) => n)), joined,
    cpuSeconds: Math.round((cpu1 - cpu0) * 1000) / 1000, idleMB: Math.round(idleRss / 2 ** 20), peakMB: Math.round(peakRss / 2 ** 20) },
  viewerBytes: all.reduce((a, v) => a + v.bytes, 0),
  firstPictureMs: span(nums((v) => Math.round(v.firstAt - v.start))), caughtUpMs: span(nums((v) => Math.round(v.done - v.start))),
  wrong: wrong.length, wrongFirst: wrong.slice(0, 3), errors: all.reduce((a, v) => a + v.errors.length, 0), errorFirst: all.flatMap((v) => v.errors)[0]?.slice(0, 300) ?? null,
  behindAtEnd: span(nums((v) => v.newest + 1 - v.played)),
  snapshotsChecked: all.reduce((a, v) => a + v.snapshots, 0),
};
writeFileSync(join(out, 'result.json'), JSON.stringify(result, null, 1), { flag: 'wx' });
console.log(JSON.stringify(result));
process.exit(0);
