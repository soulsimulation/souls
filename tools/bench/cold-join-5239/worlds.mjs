// #5239 bench (WIP, removed before the PR is ready): 100 worlds joined at once at each of 1 or 6 origin processes; each
// joined object that is a miss is read file by file. The same bench as #5666's "100 worlds" table, with its paths given.
//   node worlds.mjs <main|5666|branch> <processes> <bytes a part> <new output folder> <folder with main's origin-main.mjs>
// Writes only in the new output folder (stream files, a peak hook, stats, result.json). Starts that many origin processes
// and as many client processes (this file); the clients end by themselves and each origin is ended through its own
// handle (SIGTERM). This script deletes nothing; each origin renames its stats file over its older one, and the branch's
// origin unlinks each joined object's temporary file, in the output folder's `temps`, as soon as it is opened.
// Each process has its own port, as in #5666's runs (not the service's own supervisor).
import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdirSync, readFileSync, readdirSync, symlinkSync, writeFileSync } from 'node:fs';
import { Agent, get } from 'node:http';
import { loadavg } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { brotliDecompressSync } from 'node:zlib';

const WORLDS = 100, LAST = 239;
if (process.argv[2] === 'client') {
  const [, , , arm, port, one, gen] = process.argv;
  const agent = new Agent({ keepAlive: true, maxSockets: 300 });
  const c = { reads: 0, bytes: 0, wrong: 0, errors: 0, joined: 0, missed: 0, singles: 0 };
  const files = new Map();
  for (let n = 0; n <= LAST; n++) for (const f of [`${n}`, `${n}.text`]) files.set(f, readFileSync(join(one, f)));
  const read = (path) => new Promise((ok) => get({ host: '127.0.0.1', port, path, agent, headers: { 'accept-encoding': 'br' } }, (res) => {
    const chunks = [];
    c.reads++;
    res.on('data', (b) => { chunks.push(b); c.bytes += b.length; });
    res.on('error', () => { c.errors++; ok(null); });
    res.on('end', () => {
      const body = Buffer.concat(chunks);
      ok({ status: res.statusCode, body: res.headers['content-encoding'] === 'br' ? brotliDecompressSync(body) : body, cc: res.headers['cache-control'] });
    });
  }).on('error', () => { c.errors++; ok(null); }));
  const single = async (w, f) => { // one file, as a page reads it
    c.singles++;
    const r = await read(`/w${w}/g/${gen}/${f}`);
    if (r && (r.status !== 200 || !r.body.equals(files.get(f)))) c.wrong++;
  };
  const object = async (w, from, to, kind) => {
    const r = await read(`/w${w}/g/${gen}/${from}-${to}.${kind}`);
    const names = Array.from({ length: to - from + 1 }, (_, k) => (kind === 'words' ? `${from + k}.text` : `${from + k}`));
    if (r?.status === 200) {
      c.joined++;
      let at = 0;
      for (const f of names) {
        const want = files.get(f);
        if (at + 4 > r.body.length || r.body.readUInt32BE(at) !== want.length || !r.body.subarray(at + 4, at + 4 + want.length).equals(want)) { c.wrong++; return; }
        at += 4 + want.length;
      }
      if (at !== r.body.length) c.wrong++;
      return;
    }
    c.missed++;
    if (r && (r.status !== 404 || r.cc !== 'no-store')) c.wrong++;
    await Promise.all(names.map((f) => single(w, f)));
  };
  const t0 = performance.now();
  await Promise.all(Array.from({ length: WORLDS }, (_, w) => Promise.all(arm === 'main' ? [...files.keys()].map((f) => single(w, f))
    : [object(w, 0, 127, 'parts'), object(w, 128, LAST, 'parts'), object(w, 0, LAST, 'words')])));
  c.ms = Math.round(performance.now() - t0);
  agent.destroy();
  console.log(JSON.stringify(c));
} else {
  const [arm, procsArg, sizeArg, outArg, mainDir] = process.argv.slice(2), PROCS = Number(procsArg), PART = Number(sizeArg), out = resolve(outArg);
  const root = fileURLToPath(new URL('../../../', import.meta.url)), one = join(out, 'one');
  const loadBefore = loadavg(), gen = createHash('sha256').update(`${arm}-${PROCS}-${PART}`).digest('hex');
  mkdirSync(out); // refuses a folder that is there
  mkdirSync(one);
  for (const d of ['www', 'temps']) mkdirSync(join(out, d));
  const ids = Buffer.concat(Array.from({ length: 400 }, (_, k) => createHash('sha512').update(`id ${k}`).digest()));
  for (let n = 0; n <= LAST; n++) {
    const b = Buffer.alloc(PART);
    for (let at = 0, k = 0; at < PART; at += 100, k++) {
      ids.copy(b, at, (k % 400) * 64, (k % 400) * 64 + 64);
      createHash('sha512').update(`${n} ${k}`).digest().copy(b, at + 64, 0, 36);
    }
    writeFileSync(join(one, String(n)), b, { flag: 'wx' });
    writeFileSync(join(one, `${n}.text`), Buffer.from([0x80]), { flag: 'wx' });
  }
  for (let w = 0; w < WORLDS; w++) {
    mkdirSync(join(out, 'www', `w${w}`, 'g'), { recursive: true });
    symlinkSync(one, join(out, 'www', `w${w}`, 'g', gen));
  }
  // At its end each origin writes the most memory the system saw it use.
  const hook = join(out, 'peak.mjs');
  // It also samples what the memory was, so the peak can be told apart (heap, buffers, the rest).
  writeFileSync(hook, `import { writeFileSync } from 'node:fs';
const most = {};
setInterval(() => { for (const [k, v] of Object.entries(process.memoryUsage())) most[k] = Math.max(most[k] ?? 0, v); }, 10).unref();
process.on('exit', () => { writeFileSync(process.env.PEAK_FILE, String(process.resourceUsage().maxRSS)); writeFileSync(process.env.PEAK_FILE + '.json', JSON.stringify(most)); });
`, { flag: 'wx' });
  const origins = await Promise.all(Array.from({ length: PROCS }, async (_, k) => {
    const statsFile = join(out, `stats-${k}.json`), peakFile = join(out, `peak-${k}.txt`);
    const child = spawn(process.execPath, ['--import', pathToFileURL(hook).href, arm === 'main' ? join(mainDir, 'origin-main.mjs') : arm === '5666' ? join(mainDir, 'origin-5666.mjs') : join(root, 'v2/tools/origin/origin.mjs'), join(out, 'www'), '0'], {
      env: { PATH: process.env.PATH, ...(process.env.ORIGIN_NODE_OPTIONS ? { NODE_OPTIONS: process.env.ORIGIN_NODE_OPTIONS } : {}), ORIGIN_PROCESSES: '1', ORIGIN_CACHE_MB: '32', ORIGIN_STATS: statsFile, ORIGIN_STATS_MS: '20', ORIGIN_JOINED_DIR: join(out, 'temps'), PEAK_FILE: peakFile }, stdio: ['ignore', 'pipe', 'inherit'] });
    let text = '';
    child.stdout.on('data', (d) => { text += d; });
    const ended = new Promise((ok) => child.on('exit', ok));
    while (!/origin (\d+)/.test(text)) await new Promise((r) => setTimeout(r, 20));
    return { child, ended, statsFile, peakFile, port: /origin (\d+)/.exec(text)[1], last: null };
  }));
  let sampledMost = 0, namedMost = 0;
  const sample = () => {
    for (const o of origins) try { o.last = JSON.parse(readFileSync(o.statsFile, 'utf8')).processes[0]; } catch { /* being replaced */ }
    sampledMost = Math.max(sampledMost, origins.reduce((a, o) => a + (o.last?.rss_bytes ?? 0), 0));
    namedMost = Math.max(namedMost, readdirSync(join(out, 'temps')).length);
  };
  const timer = setInterval(sample, 10);
  const clients = await Promise.all(origins.map((o) => new Promise((ok) => {
    const child = spawn(process.execPath, [fileURLToPath(import.meta.url), 'client', arm, o.port, one, gen], { stdio: ['ignore', 'pipe', 'inherit'] });
    let text = '';
    child.stdout.on('data', (d) => { text += d; });
    child.on('exit', () => ok(JSON.parse(text)));
  })));
  await new Promise((r) => setTimeout(r, 300));
  clearInterval(timer);
  sample();
  for (const o of origins) o.child.kill('SIGTERM');
  await Promise.all(origins.map((o) => o.ended));
  const peaks = origins.map((o) => Math.round(Number(readFileSync(o.peakFile, 'utf8')) / 1024)), sum = (xs) => xs.reduce((a, b) => a + b, 0);
  const total = (k) => sum(clients.map((c) => c[k]));
  const result = { arm, processes: PROCS, worldsEach: WORLDS, partBytes: PART,
    peakMiB: peaks, peakMiBSum: sum(peaks),
    sampledMostMiB: origins.map((o) => Object.fromEntries(Object.entries(JSON.parse(readFileSync(`${o.peakFile}.json`, 'utf8'))).map(([k, v]) => [k, Math.round(v / 2 ** 20)]))), sampledTogetherMiB: Math.round(sampledMost / 2 ** 20),
    reads: total('reads'), joined: total('joined'), missed: total('missed'), singles: total('singles'), bytes: total('bytes'), wrong: total('wrong'), errors: total('errors'),
    ms: Math.max(...clients.map((c) => c.ms)), cpuSeconds: Math.round(sum(origins.map((o) => o.last.cpu_s)) * 100) / 100,
    joinedStats: origins.map((o) => o.last.joined ?? null).slice(0, 1), namesSeenMost: namedMost, namesLeft: readdirSync(join(out, 'temps')).length,
    loadBefore: loadBefore.map((x) => Math.round(x * 100) / 100), loadAfter: loadavg().map((x) => Math.round(x * 100) / 100) };
  writeFileSync(join(out, 'result.json'), JSON.stringify(result, null, 1), { flag: 'wx' });
  console.log(JSON.stringify(result));
}
