// Reads the stream-part-sync measurement (2 Dec 2026; not for merge): one table row per size and arm.
//
//   node tools/soak/part-sync/read.mjs <job folder>
//
// Per arm (its driver's start to its end, the first 60 s left out): the stream thread's busy share of wall time (its
// own profile: stages' summed time over the profile's wall), its CPU and the part writer's (% of one core, from
// /proc), the part writer's busy share (health.json's stream_files.busy_ms) and its queue (max), how far viewers are
// behind (stream_behind_ms p50 / p95 / max over the 5 s samples), ticks over budget (exact, from the counters), parts a
// second, the load average (min / median / max) and the other farm lanes seen.
import fs from 'node:fs';
import path from 'node:path';

const job = process.argv[2];
const q = (xs, p) => { if (!xs.length) return null; const s = [...xs].sort((a, b) => a - b); return s[Math.min(s.length - 1, Math.ceil(s.length * p) - 1)]; };
const f1 = (x) => (x == null || Number.isNaN(x) ? '-' : x.toFixed(1));
const rows = [];
for (const n of ['n1000', 'n500']) {
  const run = path.join(job, n);
  let arms, samples;
  try {
    arms = fs.readFileSync(path.join(run, 'arms.txt'), 'utf8').trim().split('\n').map((l) => l.split(' '));
    samples = fs.readFileSync(path.join(run, 'samples.jsonl'), 'utf8').trim().split('\n').map((l) => JSON.parse(l));
  } catch { continue; }
  for (const arm of ['uneven', 'even']) {
    const from = arms.find((a) => a[0] === arm), to = arms.find((a) => a[0] === `${arm}-end`);
    if (!from || !to) continue;
    const t0 = Number(from[1]) * 1000 + 60_000, t1 = Number(to[1]) * 1000;
    const w = samples.filter((s) => s.t >= t0 && s.t <= t1);
    if (w.length < 2) continue;
    const a = w[0], b = w[w.length - 1], secs = (b.t - a.t) / 1000;
    const prof = w.slice(1).flatMap((s) => s.profile.filter((p) => p.wall));
    const wall = prof.reduce((x, p) => x + p.wall, 0), staged = prof.reduce((x, p) => x + p.staged, 0);
    const cpu = (name) => (a.threads?.[name] == null || b.threads?.[name] == null ? null : (b.threads[name] - a.threads[name]) / secs);
    const lag = w.map((s) => s.behindMs).filter((x) => x != null);
    const loads = w.map((s) => s.load).filter((x) => x > 0);
    const lanes = new Set(w.flatMap((s) => (s.farm ?? '').split('\n').map((l) => l.trim().split(/\s+/)[1]).filter(Boolean)));
    rows.push({
      run: `${n} ${arm}`,
      minutes: f1(secs / 60),
      streamBusyPct: f1(wall ? (100 * staged) / (wall * 1000) : null),
      streamCpuPct: f1(cpu('public-stream')),
      writerBusyPct: f1(a.files && b.files ? (100 * (b.files.busy_ms - a.files.busy_ms)) / (secs * 1000) : null),
      writerCpuPct: f1(cpu('stream-files')),
      writerQueueMax: w.some((s) => s.files) ? Math.max(...w.map((s) => s.files?.queued ?? 0)) : '-',
      lagMs: `${q(lag, 0.5)} / ${q(lag, 0.95)} / ${lag.length ? Math.max(...lag) : null}`,
      overBudgetPct: f1(b.ticks > a.ticks ? (100 * (b.overBudget - a.overBudget)) / (b.ticks - a.ticks) : null),
      partsPerSec: f1(b.io && a.io ? (b.io.parts - a.io.parts) / secs : null),
      worldCpuPct: f1(cpu('all')),
      load: `${f1(Math.min(...loads))} / ${f1(q(loads, 0.5))} / ${f1(Math.max(...loads))}`,
      otherLanes: [...lanes].filter((l) => l !== 'stream-part-sync').join(','),
    });
  }
}
console.table(rows);
fs.writeFileSync(path.join(job, 'read.json'), JSON.stringify(rows, null, 1));
