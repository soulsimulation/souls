// A stuck disk under load (2 Dec soak follow-up): a world of Eden's content with AGENTS scripted agents (fake minds: the driver's
// acts are scripted, no model is called), its log's syncs held for the windows in STALL by a `log-stall` build
// (worldd/src/log_stall.rs), memory read every second. Then the world is killed (SIGKILL) and started again on its
// folder, with no stall, to time the restart and check it serves. Linux only; nothing leaves loopback.
//
//   STALL=300:30,600:90 AGENTS=1000 SECONDS=900 node v2/tools/soak/log-stall/run.mjs <run folder> <bin> <facts>
//
// <bin> holds a `log-stall` worldd, gatewayd and driver. Writes only into <run folder>: the world, its logs,
// samples.jsonl (one line a second: the world's RssAnon, VmRSS and VmHWM in kB, and health.json's queues, ticks and
// log gauge) and summary.txt. Every process it starts it ends, by its own handle.
import fs from 'node:fs';
import path from 'node:path';
import { spawn, spawnSync } from 'node:child_process';

const [dir, bin, facts] = process.argv.slice(2).map((p) => path.resolve(p));
const V2 = path.resolve(path.dirname(new URL(import.meta.url).pathname), '../../..');
const AGENTS = process.env.AGENTS ?? '1000';
// RUN_SECONDS first: a bash parent counts an inherited SECONDS up, so through job.sh the run grew by the build's time.
const SECONDS = Number(process.env.RUN_SECONDS ?? process.env.SECONDS ?? '900');
const STALL = process.env.STALL ?? '';
const W = path.join(dir, 'w');
const E = path.join(dir, 'entries');
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const read = (f) => { try { return fs.readFileSync(f, 'utf8'); } catch { return null; } };
const say = (s) => { const l = `${new Date().toISOString()} ${s}`; console.log(l); fs.appendFileSync(path.join(dir, 'summary.txt'), l + '\n'); };
const kb = (s, k) => Number(s?.match(new RegExp(`^${k}:\\s+(\\d+)`, 'm'))?.[1] ?? NaN);

fs.mkdirSync(dir, { recursive: true });
if (!fs.existsSync(path.join(E, 'ok'))) {
  fs.cpSync(path.join(V2, '../content/kinds'), E, { recursive: true });
  fs.writeFileSync(path.join(E, 'ok'), '');
}
if (!fs.existsSync(path.join(W, 'views/world.json'))) {
  say(`seeding ${AGENTS} Souls`);
  const s = spawnSync(path.join(bin, 'worldd'), ['seed', '--facts', facts, '--dir', W, '--entries', E, '--souls', AGENTS],
    { encoding: 'utf8', maxBuffer: 1 << 28 });
  fs.writeFileSync(path.join(dir, 'seed.log'), (s.stdout ?? '') + (s.stderr ?? ''));
  if (s.status !== 0) { say(`seed failed: ${s.status}`); process.exit(1); }
}
const sched = path.join(dir, 'schedule-all.txt');
spawnSync('node', [path.join(V2, 'tools/driver/loads.mjs'), 'target-even', '--agents', AGENTS, '--seconds', String(SECONDS),
  '--seed', '1', '--out', sched], { stdio: 'ignore' });
const lines = fs.readFileSync(sched, 'utf8').split('\n').filter(Boolean);
// The driver's 15 s drain fits after the last act.
fs.writeFileSync(path.join(dir, 'schedule.txt'),
  [lines[0], ...lines.slice(1).filter((l) => Number(l.split(' ')[0]) < (SECONDS - 60) * 1000)].join('\n') + '\n');

const procs = new Set();
const start = (name, args, env = {}) => {
  const out = fs.openSync(path.join(dir, `${name}.log`), 'a');
  const p = spawn(path.join(bin, name), args, { stdio: ['ignore', out, out], env: { ...process.env, MALLOC_ARENA_MAX: '2', ...env } });
  procs.add(p);
  p.on('exit', () => procs.delete(p));
  return p;
};
const until = async (ok, ms) => { const t = Date.now(); while (Date.now() - t < ms) { if (ok()) return true; await wait(100); } return false; };
const serving = () => fs.existsSync(`${W}.sock`) && /"at_unix_ms"/.test(read(path.join(W, 'health.json')) ?? '');
const end = (code) => { for (const p of procs) p.kill('SIGTERM'); process.exitCode = code; };

const t0 = Date.now();
let world = start('worldd', ['serve', '--dir', W, '--socket', `${W}.sock`], { WORLDD_LOG_STALL: STALL });
if (!(await until(serving, 900_000))) { say('the world did not serve'); end(1); process.exit(1); }
say(`world serving after ${((Date.now() - t0) / 1000).toFixed(1)} s; stall windows ${STALL} from its log's open`);
const gw = start('gatewayd', ['--listen', '127.0.0.1:0', '--world', `${W}.sock`, '--tokens', path.join(W, 'tokens'), '--build', '1220',
  '--entries', path.join(W, 'entries')]);
let addr = null;
await until(() => (addr = read(path.join(dir, 'gatewayd.log'))?.match(/^listening (\S+)/m)?.[1] ?? null), 60_000);
if (!addr) { say('the gateway did not listen'); end(1); process.exit(1); }

const samples = path.join(dir, 'samples.jsonl');
let peak = 0;
const sample = () => {
  const s = world.pid ? read(`/proc/${world.pid}/status`) : null;
  let h = null;
  try { h = JSON.parse(read(path.join(W, 'health.json'))); } catch {}
  const x = { t: Math.round((Date.now() - t0) / 100) / 10, anonKb: kb(s, 'RssAnon'), rssKb: kb(s, 'VmRSS'), hwmKb: kb(s, 'VmHWM'),
    log: h?.queues?.log ?? null, waiting: h?.log_waiting ?? null, ticks: h?.ticks?.count ?? null, over: h?.over_budget ?? null };
  if (x.anonKb > peak) peak = x.anonKb;
  fs.appendFileSync(samples, JSON.stringify(x) + '\n');
};
const timer = setInterval(sample, 1000);
say(`driver: ${lines.length - 1} acts over ${SECONDS} s, ${AGENTS} agents`);
const driver = start('driver', ['--schedule', path.join(dir, 'schedule.txt'), '--dir', path.join(dir, 'run'), '--tokens',
  path.join(W, 'souls.tokens'), '--remote', `ws://${addr}`]);
const code = await new Promise((r) => driver.on('exit', (c) => r(c)));
say(`driver exit ${code}: ${(read(path.join(dir, 'driver.log')) ?? '').split('\n').filter((l) => /^Acts/.test(l)).join(' | ').slice(0, 300)}`);
await wait(120_000);
clearInterval(timer);
say(`peak anon ${(peak / 1024).toFixed(0)} MB`);

// The restart: SIGKILL, then serve again on the same folder with no stall.
const k = Date.now();
world.kill('SIGKILL');
await new Promise((r) => (world.exitCode !== null || world.signalCode !== null ? r() : world.on('exit', r)));
fs.rmSync(`${W}.sock`, { force: true });
fs.rmSync(path.join(W, 'health.json'), { force: true });
world = start('worldd', ['serve', '--dir', W, '--socket', `${W}.sock`], { WORLDD_LOG_STALL: '' });
const back = await until(serving, 900_000);
say(back ? `restart: serving ${((Date.now() - k) / 1000).toFixed(1)} s after the kill` : 'restart: did not serve');
end(back ? 0 : 1);
