// Stream-thread probe (2 Dec, not for merge): one world of Eden's facts with N seeded Souls under `worldd serve`
// (STREAM_PROFILE=1) and its gatewayd, driven by the driver for an uneven arm then an even arm, with a 10 s sampler
// of every world thread's CPU, the gateway's and driver's CPU, health.json's tick counters and stream gauges, the
// machine's load and the farm's job list. Optional perf records of one named thread at set times. Everything it
// starts is its own child, stopped by its own handle (SIGTERM, then SIGKILL after 20 s). It deletes nothing; the world
// program itself manages its own folder as it always does.
//
//   node v2/tools/soak/stream/run.mjs <run folder> <facts> <bin folder> <agents> <uneven s> <even s> [perf plan]
//
// perf plan: comma list of `<arm>:<at s>:<thread comm>:<secs>`, e.g. `even:300:public-stream:30`.
import fs from 'node:fs';
import path from 'node:path';
import { spawn, execFileSync } from 'node:child_process';

const [dirArg, facts, bin, agentsArg, unevenS, evenS, plan = ''] = process.argv.slice(2);
const D = path.resolve(dirArg), W = path.join(D, 'w'), E = path.join(D, 'entries');
const AGENTS = Number(agentsArg);
const V2 = path.resolve(path.dirname(new URL(import.meta.url).pathname), '../../..');
const WORLD_CPUS = process.env.WORLD_CPUS ?? '36-46', DRIVER_CPUS = process.env.DRIVER_CPUS ?? '47';
fs.mkdirSync(E, { recursive: true });
const log = (s) => { const l = `${new Date().toISOString()} ${s}`; console.log(l); fs.appendFileSync(path.join(D, 'run.log'), l + '\n'); };
const read = (f) => { try { return fs.readFileSync(f, 'utf8'); } catch { return null; } };
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const env = { ...process.env, MALLOC_ARENA_MAX: process.env.MALLOC_ARENA_MAX ?? '2' };

const run = (cmd, args, out, extraEnv = {}) => {
  const fd = fs.openSync(out, 'a');
  const c = spawn(cmd, args, { stdio: ['ignore', fd, fd], env: { ...env, ...extraEnv } });
  c.done = new Promise((r) => c.on('exit', (code, sig) => r({ code, sig })));
  return c;
};
const stop = async (c, name) => {
  if (!c || c.exitCode !== null || c.signalCode !== null) return;
  c.kill('SIGTERM');
  const r = await Promise.race([c.done, wait(20_000).then(() => null)]);
  if (r) { log(`${name} ended ${JSON.stringify(r)}`); return; }
  log(`${name} still running 20 s after SIGTERM: SIGKILL`);
  c.kill('SIGKILL');
  log(`${name} ended ${JSON.stringify(await c.done)}`);
};

// --- seed ----------------------------------------------------------------------------------------------------------
fs.writeFileSync(path.join(D, 'declared.txt'), [
  `commit ${execFileSync('git', ['-C', V2, 'rev-parse', 'HEAD'], { encoding: 'utf8' }).trim()}`,
  `agents ${AGENTS} uneven_s ${unevenS} even_s ${evenS} world_cpus ${WORLD_CPUS} driver_cpus ${DRIVER_CPUS} MALLOC_ARENA_MAX ${env.MALLOC_ARENA_MAX} STREAM_PROFILE 1`,
  `cores ${execFileSync('nproc', { encoding: 'utf8' }).trim()} kernel ${execFileSync('uname', ['-r'], { encoding: 'utf8' }).trim()}`,
  `plan ${plan}`, ''].join('\n'));
fs.cpSync(path.join(V2, '../content/kinds'), E, { recursive: true });
log(`seeding ${AGENTS} Souls`);
const seeded = await run(path.join(bin, 'worldd'), ['seed', '--facts', facts, '--dir', W, '--entries', E, '--souls', String(AGENTS)], path.join(D, 'seed.log')).done;
if (seeded.code !== 0) { log(`seed failed ${JSON.stringify(seeded)}`); process.exit(1); }
const arms = [['uneven', 'target', Number(unevenS)], ['even', 'target-even', Number(evenS)]].filter((a) => a[2] > 0);
for (const [arm, load, secs] of arms) {
  execFileSync('node', [path.join(V2, 'tools/driver/loads.mjs'), load, '--agents', String(AGENTS), '--seconds', String(secs), '--seed', '1', '--out', path.join(D, `schedule-${arm}.txt`)], { stdio: 'ignore' });
  log(`schedule ${arm}: ${read(path.join(D, `schedule-${arm}.txt`)).split('\n')[0].slice(0, 220)}`);
}

// --- world and gateway ---------------------------------------------------------------------------------------------
const world = run('taskset', ['-c', WORLD_CPUS, path.join(bin, 'worldd'), 'serve', '--dir', W, '--socket', `${W}.sock`], path.join(D, 'worldd.log'), { STREAM_PROFILE: '1' });
for (let i = 0; i < 1200 && !(fs.existsSync(`${W}.sock`) && /"at_unix_ms"/.test(read(path.join(W, 'health.json')) ?? '')); i++) await wait(50);
const gw = run('taskset', ['-c', WORLD_CPUS, path.join(bin, 'gatewayd'), '--listen', '127.0.0.1:0', '--world', `${W}.sock`, '--tokens', path.join(W, 'tokens'), '--build', '1220', '--entries', path.join(W, 'entries')], path.join(D, 'gw.log'));
let ADDR = null;
for (let i = 0; i < 600 && !ADDR; i++) { ADDR = read(path.join(D, 'gw.log'))?.match(/^listening (\S+)/m)?.[1] ?? null; if (!ADDR) await wait(100); }
log(`world ${world.pid} gateway ${gw.pid} ${ADDR ? 'listening' : 'NOT listening'}`);
if (!ADDR) { await stop(gw, 'gateway'); await stop(world, 'world'); process.exit(1); }

// --- sampler -------------------------------------------------------------------------------------------------------
const ticksOf = (pid) => { const s = read(`/proc/${pid}/stat`); if (!s) return null; const f = s.slice(s.lastIndexOf(')') + 2).split(' '); return Number(f[11]) + Number(f[12]); };
const threads = (pid) => {
  const o = {}, tids = {};
  let list = [];
  try { list = fs.readdirSync(`/proc/${pid}/task`); } catch { return { o, tids }; }
  for (const tid of list) {
    const st = read(`/proc/${pid}/task/${tid}/stat`);
    if (!st) continue;
    const comm = st.slice(st.indexOf('(') + 1, st.lastIndexOf(')'));
    const f = st.slice(st.lastIndexOf(')') + 2).split(' ');
    o[comm] = (o[comm] ?? 0) + Number(f[11]) + Number(f[12]);
    (tids[comm] ??= []).push(Number(tid));
  }
  return { o, tids };
};
const cpus = () => {
  const o = {};
  for (const l of (read('/proc/stat') ?? '').split('\n')) {
    const m = l.match(/^cpu(\d*) (.*)$/);
    if (!m) continue;
    const v = m[2].trim().split(/\s+/).map(Number);
    const total = v.slice(0, 8).reduce((a, b) => a + b, 0), idle = v[3] + v[4];
    o[m[1] === '' ? 'all' : m[1]] = [total, total - idle];
  }
  return o;
};
const room = () => { try { return execFileSync('bash', ['-c', 'ps -eo args | grep "^bash bin/farm-exec " | cut -d\' \' -f3 | sort | uniq -c'], { encoding: 'utf8' }).trim().split('\n').map((l) => l.trim()).filter(Boolean); } catch { return []; } };
let driver = null, armName = 'idle', armStart = Date.now();
let sampled = [], lastWritten = null, health = null;
setInterval(() => {
  try { const h = JSON.parse(read(path.join(W, 'health.json'))); health = h; if (h.written !== lastWritten && h.last_tick_us) { lastWritten = h.written; sampled.push(h.last_tick_us); } } catch {}
}, 1000);
let prev = null, n = 0;
const perfWindows = [];
const sample = () => {
  const th = threads(world.pid), c = cpus(), g = ticksOf(gw.pid), dr = driver ? ticksOf(driver.pid) : null, h = health;
  const cur = { t: Date.now(), th: th.o, c, g, dr, drPid: driver?.pid ?? null, h };
  if (prev) {
    const dt = (cur.t - prev.t) / 1000;
    const pct = (a, b) => (a == null || b == null ? null : Math.round(((a - b) / dt) * 10) / 10);
    const thr = {};
    for (const [k, v] of Object.entries(th.o)) { const p = pct(v, prev.th[k] ?? 0); if (p) thr[k] = p; }
    const core = {};
    for (const [k, [tot, busy]] of Object.entries(c)) { const p = prev.c[k]; if (p && tot > p[0]) core[k] = Math.round(((busy - p[1]) / (tot - p[0])) * 1000) / 10; }
    const hp = prev.h, hd = h && hp && h.ticks && hp.ticks ? {
      ticks: h.ticks.count - hp.ticks.count, over: h.over_budget - hp.over_budget,
      sumUs: h.ticks.mean_us * h.ticks.count - hp.ticks.mean_us * hp.ticks.count,
      phaseSumUs: Object.fromEntries(Object.keys(h.phases ?? {}).map((k) => [k, h.phases[k].mean_us * h.phases[k].count - (hp.phases?.[k] ? hp.phases[k].mean_us * hp.phases[k].count : 0)])),
      streamBytes: (h.stream_io?.bytes ?? 0) - (hp.stream_io?.bytes ?? 0), streamParts: (h.stream_io?.parts ?? 0) - (hp.stream_io?.parts ?? 0),
      streamSyncs: (h.stream_io?.syncs ?? 0) - (hp.stream_io?.syncs ?? 0),
    } : null;
    const line = {
      t: Math.round(cur.t / 1000), arm: armName, armS: Math.round((cur.t - armStart) / 1000), dt,
      thr, gw: pct(g, prev.g), drv: cur.drPid && cur.drPid === prev.drPid ? pct(dr, prev.dr) : null, core,
      load: read('/proc/loadavg')?.trim(), hd, sampled, perf: perfWindows.some(([a, b]) => b >= prev.t && a <= cur.t),
      stream: h ? { q: h.stream_queue, behindMs: h.stream_behind_ms, state: h.stream?.state } : null,
      queues: h?.queues ?? null, souls: h?.souls ?? null,
      anonKb: Number(read(`/proc/${world.pid}/status`)?.match(/^RssAnon:\s+(\d+)/m)?.[1] ?? NaN),
      room: n % 6 === 0 ? room() : undefined,
    };
    fs.appendFileSync(path.join(D, 'samples.jsonl'), JSON.stringify(line) + '\n');
    if (n % 30 === 0) {
      const top = Object.entries(thr).sort((a, b) => b[1] - a[1]).slice(0, 4).map(([k, v]) => `${k}:${v}%`).join(' ');
      log(`${armName}+${line.armS}s over ${hd?.over ?? '-'}/${hd?.ticks ?? '-'} ${top} load ${line.load?.split(' ').slice(0, 3).join(' ')}`);
    }
  }
  sampled = [];
  prev = cur; n += 1;
};
setInterval(sample, 10_000);
sample();

// --- perf ----------------------------------------------------------------------------------------------------------
const perfs = [];
const perfOk = (() => { try { execFileSync('perf', ['--version'], { stdio: 'ignore' }); return true; } catch { return false; } })();
log(`perf ${perfOk ? 'present' : 'absent'}; perf_event_paranoid ${read('/proc/sys/kernel/perf_event_paranoid')?.trim()}`);
const schedulePerf = (arm) => {
  for (const p of plan.split(',').filter(Boolean)) {
    const [a, at, comm, secs] = p.split(':');
    if (a !== arm || !perfOk) continue;
    setTimeout(() => {
      const tid = threads(world.pid).tids[comm]?.[0];
      if (!tid) { log(`perf: no thread ${comm}`); return; }
      const out = path.join(D, `perf-${arm}-${comm}.data`);
      const t0 = Date.now();
      perfWindows.push([t0, t0 + Number(secs) * 1000 + 2000]);
      const c = run('perf', ['record', '-e', 'cpu-clock', '-F', '499', '--call-graph', 'dwarf', '-t', String(tid), '-o', out], path.join(D, `perf-${arm}-${comm}.log`));
      log(`perf on ${comm} (${tid}) for ${secs} s`);
      setTimeout(() => c.kill('SIGINT'), Number(secs) * 1000);
      perfs.push(c.done.then((r) => log(`perf ${comm} ended ${JSON.stringify(r)}`)));
    }, Number(at) * 1000);
  }
};

// --- arms ----------------------------------------------------------------------------------------------------------
for (const [arm] of arms) {
  const R = path.join(D, `arm-${arm}`);
  fs.mkdirSync(R, { recursive: true });
  armName = arm; armStart = Date.now();
  log(`arm ${arm}: driver starts; worldd.log at byte ${fs.statSync(path.join(D, 'worldd.log')).size}`);
  schedulePerf(arm);
  driver = run('taskset', ['-c', DRIVER_CPUS, path.join(bin, 'driver'), '--schedule', path.join(D, `schedule-${arm}.txt`), '--dir', R, '--tokens', path.join(W, 'souls.tokens'), '--remote', `ws://${ADDR}`], path.join(R, 'driver.out'));
  const r = await driver.done;
  log(`arm ${arm}: driver ended ${JSON.stringify(r)}`);
  driver = null;
}
await Promise.all(perfs);
armName = 'end';
sample();
await stop(gw, 'gateway');
await stop(world, 'world');
log('run ended');
process.exit(0);
