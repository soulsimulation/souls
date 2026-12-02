// Reads run.mjs's samples.jsonl (2 Dec soak follow-up): each time the disk was behind (the log queue's oldest tick
// older than 2 s; spells under 30 s apart are one), the world's anonymous memory as it began, as the stall cleared
// (the oldest tick's age at its most) and at its peak, how long the backlog took to answer (oldest under 2 s again),
// and the memory 60 and 120 s after that; per second of stall and per waiting tick (20 ticks a second). Reads only.
//
//   node v2/tools/soak/log-stall/read.mjs <run folder>
import fs from 'node:fs';
import path from 'node:path';

const dir = process.argv[2];
const xs = fs.readFileSync(path.join(dir, 'samples.jsonl'), 'utf8').split('\n').filter(Boolean).map((l) => JSON.parse(l));
const mb = (k) => (k / 1024).toFixed(0);
const old = (x) => (x.log?.oldest_us ?? 0) / 1e6;
const at = (t) => xs.find((x) => x.t >= t) ?? xs.at(-1);
let i = 0;
while (i < xs.length) {
  if (old(xs[i]) <= 2) { i += 1; continue; }
  let j = i;
  for (let k = i; k < xs.length && xs[k].t - xs[j].t < 30; k += 1) if (old(xs[k]) > 2) j = k;
  const span = xs.slice(i, j + 1);
  const top = span.reduce((a, x) => (old(x) > old(a) ? x : a), span[0]);
  const begin = top.t - old(top);
  const before = [...xs].reverse().find((x) => x.t < begin - 1) ?? xs[0];
  const s = old(top);
  const grew = top.anonKb - before.anonKb;
  const answered = xs[j].t;
  const peak = xs.filter((x) => x.t >= begin && x.t <= answered + 30).reduce((a, x) => (x.anonKb > a.anonKb ? x : a), before);
  const most = xs.filter((x) => x.t <= answered + 5).reduce((a, x) => Math.max(a, x.waiting?.bytes ?? 0), 0);
  console.log(`stall from ${begin.toFixed(0)} s, ${s.toFixed(0)} s long; backlog answered at ${answered.toFixed(0)} s`
    + ` (${(answered - begin - s).toFixed(0)} s after it cleared): anon ${mb(before.anonKb)} MB before,`
    + ` ${mb(top.anonKb)} MB as it cleared (+${mb(grew)} MB: ${(grew / 1024 / s).toFixed(1)} MB a second,`
    + ` ${(grew / (20 * s)).toFixed(0)} KB a waiting tick), peak ${mb(peak.anonKb)} MB at ${peak.t.toFixed(0)} s,`
    + ` ${mb(at(answered + 60).anonKb)} MB 60 s and ${mb(at(answered + 120).anonKb)} MB 120 s after`
    + (most ? `; most bytes waiting (gauge) ${(most / 1048576).toFixed(0)} MB` : ''));
  i = j + 1;
}
const last = xs.at(-1);
console.log(`end ${last.t.toFixed(0)} s: anon ${mb(last.anonKb)} MB, peak (VmHWM) ${mb(last.hwmKb)} MB, ticks ${last.ticks}, over budget ${last.over}`);
