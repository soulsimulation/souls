// A fine sampler beside the soak's own (world jump probe, 2 Dec): every N seconds (default 10) one JSON line to
// <run folder>/fine.jsonl with the world's memory, its threads' CPU since the last sample, its disk reads and writes,
// its health.json whole, and the world and gateway log lines written since. Every third sample also the world
// folder's bytes two levels down. Reads only; writes only fine.jsonl. Stops on <run folder>/STOP.
//
//   node v2/tools/soak/jump/fine.mjs <run folder> <world folder> [seconds]
import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';

const [dir, world, secs = '10'] = process.argv.slice(2);
const out = path.join(dir, 'fine.jsonl');
const read = (f) => { try { return fs.readFileSync(f, 'utf8'); } catch { return null; } };
const kb = (s, k) => Number(s?.match(new RegExp(`^${k}:\\s+(\\d+)`, 'm'))?.[1] ?? NaN);
const threads = (pid) => {
  const o = {};
  let tids = [];
  try { tids = fs.readdirSync(`/proc/${pid}/task`); } catch { return o; }
  for (const tid of tids) {
    const st = read(`/proc/${pid}/task/${tid}/stat`);
    if (!st) continue;
    const comm = st.slice(st.indexOf('(') + 1, st.lastIndexOf(')'));
    const f = st.slice(st.lastIndexOf(')') + 2).split(' ');
    o[comm] = (o[comm] ?? 0) + Number(f[11]) + Number(f[12]);
  }
  return o;
};
const io = (pid) => {
  const s = read(`/proc/${pid}/io`);
  if (!s) return null;
  const v = (k) => Number(s.match(new RegExp(`^${k}: (\\d+)`, 'm'))?.[1] ?? NaN);
  return { rchar: v('rchar'), wchar: v('wchar'), read: v('read_bytes'), write: v('write_bytes') };
};
const offsets = {};
const fresh = (f, keep) => {
  let st;
  try { st = fs.statSync(f); } catch { return null; }
  const from = offsets[f] ?? st.size;
  offsets[f] = st.size;
  if (st.size <= from) return { n: 0, lines: [] };
  const fd = fs.openSync(f, 'r');
  const len = Math.min(st.size - from, 1 << 20);
  const b = Buffer.alloc(len);
  fs.readSync(fd, b, 0, len, from);
  fs.closeSync(fd);
  const lines = b.toString('utf8').split('\n').filter(Boolean);
  return { n: lines.length, bytes: st.size - from, lines: lines.slice(0, keep).map((l) => l.slice(0, 400)) };
};
const du = () => {
  try {
    const t = execFileSync('du', ['-b', '--max-depth=2', world], { encoding: 'utf8', maxBuffer: 64 << 20 });
    const o = {};
    for (const l of t.split('\n')) {
      const [n, p] = l.split('\t');
      if (p && Number(n) >= 1 << 20) o[path.relative(world, p) || '.'] = Number(n);
    }
    return o;
  } catch (e) { return { error: String(e).slice(0, 200) }; }
};

let prevThreads = null, prevPid = null, i = 0;
const sample = () => {
  const [wp] = (read(path.join(dir, 'pids.txt')) ?? '').trim().split(/\s+/);
  const s = wp ? read(`/proc/${wp}/status`) : null;
  const th = wp ? threads(wp) : {};
  let cpu = null;
  if (prevThreads && prevPid === wp) {
    cpu = {};
    for (const [k, v] of Object.entries(th)) { const d = v - (prevThreads[k] ?? 0); if (d > 0) cpu[k] = d; }
  }
  prevThreads = th; prevPid = wp;
  let health = null;
  try { health = JSON.parse(read(path.join(world, 'health.json'))); } catch {}
  const line = {
    t: Math.round(Date.now() / 1000), i, pid: wp ?? null,
    world: s ? { anonKb: kb(s, 'RssAnon'), rssKb: kb(s, 'VmRSS'), hwmKb: kb(s, 'VmHWM'), threads: kb(s, 'Threads') } : null,
    cpuTicks: cpu, io: wp ? io(wp) : null,
    worldLog: fresh(path.join(dir, 'worldd.log'), 40), gwLog: fresh(path.join(dir, 'gw.log'), 10),
    du: i % 3 === 0 ? du() : undefined, health,
  };
  fs.appendFileSync(out, JSON.stringify(line) + '\n');
  if (i % 30 === 0) {
    const top = Object.entries(cpu ?? {}).sort((a, b) => b[1] - a[1]).slice(0, 3).map(([k, v]) => `${k}:${v}`).join(',');
    console.log(`fine ${new Date().toISOString()} anon ${line.world ? (line.world.anonKb / 1024).toFixed(0) : '-'} MB`
      + ` over ${health?.over_budget ?? '-'} ticks ${health?.ticks?.count ?? '-'} top ${top}`);
  }
  i += 1;
  if (fs.existsSync(path.join(dir, 'STOP'))) process.exit(0);
};
sample();
setInterval(sample, Number(secs) * 1000);
