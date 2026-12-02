// Reads fine.jsonl over a window of minutes (world jump probe, 2 Dec): every sample with the world's anon, heap in
// use (heap-count build), the last tick's longest phases, queues with items, the stream's queue and lag, stalls,
// the threads' CPU and the world folder's growth. Reads only.
//
//   node v2/tools/soak/jump/fine-window.mjs <run folder> <from minute> <to minute>
import fs from 'node:fs';
import path from 'node:path';

const [dir, from, to] = process.argv.slice(2);
const xs = fs.readFileSync(path.join(dir, 'fine.jsonl'), 'utf8').split('\n').filter(Boolean).map((l) => JSON.parse(l));
const t0 = Number(fs.readFileSync(path.join(dir, 'start.txt'), 'utf8').trim());
const mb = (b) => (b / 1048576).toFixed(0);
let prev = null, prevDu = null, heapLast = null;
for (const x of xs) {
  const min = (x.t - t0) / 60;
  for (const l of x.worldLog?.lines ?? []) { const m = l.match(/in_use_B=(\d+)/); if (m) heapLast = Number(m[1]); }
  if (x.du && !x.du.error) {
    if (min >= Number(from) && min <= Number(to) && prevDu) {
      const g = Object.entries(x.du).filter(([k, v]) => Math.abs(v - (prevDu[k] ?? 0)) >= 5 << 20)
        .map(([k, v]) => `${k}${v - (prevDu[k] ?? 0) >= 0 ? '+' : ''}${mb(v - (prevDu[k] ?? 0))}=${mb(v)}`).join(' ');
      if (g) console.log(`  du m${min.toFixed(1)} ${g}`);
    }
    prevDu = x.du;
  }
  if (min < Number(from) || min > Number(to)) { prev = x; continue; }
  const h = x.health ?? {};
  const anon = x.world?.anonKb;
  const d = prev?.world && anon != null ? ((anon - prev.world.anonKb) / 1024).toFixed(0) : '-';
  const phases = Object.entries(h.last_tick_us ?? {}).sort((a, b) => b[1] - a[1]).slice(0, 2).map(([k, v]) => `${k}:${v}`).join(',');
  const qs = Object.entries(h.queues ?? {}).filter(([, v]) => v.items > 0).map(([k, v]) => `${k}:${v.items}/${(v.oldest_us / 1e6).toFixed(1)}s`).join(',');
  const top = Object.entries(x.cpuTicks ?? {}).sort((a, b) => b[1] - a[1]).slice(0, 4).map(([k, v]) => `${k}:${v}`).join(',');
  const extra = ['stream_queue', 'stream_behind_ms', 'stalled', 'archive', 'sync'].map((k) => h[k] != null ? `${k}=${JSON.stringify(h[k]).slice(0, 160)}` : '').filter(Boolean).join(' ');
  const logs = (x.worldLog?.lines ?? []).filter((l) => !/^heap /.test(l));
  console.log(`m${min.toFixed(1)} anon ${anon != null ? mb(anon * 1024) : '-'} (${d}) heap ${heapLast != null ? mb(heapLast) : '-'} over ${h.over_budget ?? '-'}`
    + ` last[${phases}] q[${qs}] cpu[${top}] io w${x.io ? mb(x.io.write) : '-'} ${extra}`
    + (logs.length ? `\n    log(${x.worldLog.n}): ${logs.slice(0, 6).map((l) => l.slice(0, 220)).join('\n    ')}` : ''));
  prev = x;
}
