// Reads run.mjs's samples.jsonl (2 Dec soak follow-up): each stall (the log queue's oldest tick older than 2 s), the world's
// anonymous memory before it, its peak, and 60 and 120 s after it cleared; the memory per waiting tick and per second
// of stall. Reads only.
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
  while (j + 1 < xs.length && old(xs[j + 1]) > 2) j += 1;
  const begin = xs[i].t - old(xs[i]);
  const cleared = xs[j].t;
  const before = [...xs].reverse().find((x) => x.t < begin - 1) ?? xs[0];
  const span = xs.filter((x) => x.t >= begin && x.t <= cleared + 30);
  const top = span.reduce((a, x) => (x.anonKb > a.anonKb ? x : a), span[0]);
  const s = cleared - begin;
  const ticks = (top.ticks ?? 0) - (before.ticks ?? 0);
  const held = top.anonKb - before.anonKb;
  const most = span.reduce((a, x) => Math.max(a, x.waiting?.bytes ?? 0), 0);
  console.log(`stall ${begin.toFixed(0)}-${cleared.toFixed(0)} s (${s.toFixed(0)} s, oldest ${old(xs[j]).toFixed(1)} s):`
    + ` anon ${mb(before.anonKb)} MB before, peak ${mb(top.anonKb)} MB at ${top.t.toFixed(0)} s`
    + ` (+${mb(held)} MB, ${(held / 1024 / s).toFixed(1)} MB/s, ${ticks > 0 ? (held * 1024 / ticks / 1024).toFixed(0) : '-'} KB a tick`
    + ` over ${ticks} ticks), ${mb(at(cleared + 60).anonKb)} MB 60 s after, ${mb(at(cleared + 120).anonKb)} MB 120 s after`
    + (most ? `; most bytes waiting ${(most / 1048576).toFixed(0)} MB` : ''));
  i = j + 1;
}
const last = xs.at(-1);
console.log(`end ${last.t.toFixed(0)} s: anon ${mb(last.anonKb)} MB, peak (VmHWM) ${mb(last.hwmKb)} MB, ticks ${last.ticks}, over budget ${last.over}`);
