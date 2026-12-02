// Reads fine.jsonl (world jump probe, 2 Dec): every 30th sample, and every sample where the world's anon moved more
// than 20 MB or a tick ran long, with the busiest threads, the world log's new lines and the folder's growth. Reads only.
//
//   node v2/tools/soak/jump/fine-read.mjs <run folder> [all]
import fs from 'node:fs';
import path from 'node:path';

const [dir, all] = process.argv.slice(2);
const xs = fs.readFileSync(path.join(dir, 'fine.jsonl'), 'utf8').split('\n').filter(Boolean).map((l) => JSON.parse(l));
const t0 = Number(fs.readFileSync(path.join(dir, 'start.txt'), 'utf8').trim());
const mb = (b) => (b / 1048576).toFixed(0);
if (xs[1]?.health) console.log('health keys:', Object.keys(xs[1].health).join(' '));
let prev = null, prevDu = null, prevOver = null;
for (const x of xs) {
  const anon = x.world?.anonKb ?? null;
  const d = prev?.world && anon != null ? (anon - prev.world.anonKb) / 1024 : 0;
  const h = x.health;
  const last = h?.last_tick_us ? Object.values(h.last_tick_us).reduce((a, b) => a + b, 0) : null;
  const over = h?.over_budget ?? null;
  const dOver = prevOver != null && over != null ? over - prevOver : null;
  const log = (x.worldLog?.lines ?? []).filter((l) => !/^heap settled/.test(l));
  const heap = (x.worldLog?.lines ?? []).filter((l) => /^heap /.test(l)).map((l) => l.match(/in_use_B=(\d+)/)?.[1]).filter(Boolean);
  const loud = Math.abs(d) > 20 || (dOver ?? 0) > 3 || (last ?? 0) > 200_000 || log.length > 0;
  if (all || x.i % 30 === 0 || loud) {
    const top = Object.entries(x.cpuTicks ?? {}).sort((a, b) => b[1] - a[1]).slice(0, 4).map(([k, v]) => `${k}:${v}`).join(',');
    const q = h?.queues ? Object.entries(h.queues).filter(([, v]) => (v?.oldest_us ?? 0) > 1e6).map(([k, v]) => `${k}:${(v.oldest_us / 1e6).toFixed(1)}s`).join(',') : '';
    let grow = '';
    if (x.du && !x.du.error) {
      if (prevDu) grow = Object.entries(x.du).filter(([k, v]) => Math.abs(v - (prevDu[k] ?? 0)) >= 20 << 20).map(([k, v]) => `${k}${v - (prevDu[k] ?? 0) >= 0 ? '+' : ''}${mb(v - (prevDu[k] ?? 0))}`).join(' ');
      prevDu = x.du;
    }
    console.log(`m${((x.t - t0) / 60).toFixed(1)} anon ${anon != null ? (anon / 1024).toFixed(0) : '-'} (${d >= 0 ? '+' : ''}${d.toFixed(0)})`
      + ` last ${last ?? '-'}us over+${dOver ?? '-'} io w${x.io ? mb(x.io.write) : '-'} r${x.io ? mb(x.io.read) : '-'} top ${top}`
      + (q ? ` q[${q}]` : '') + (heap.length ? ` heap_in_use ${heap.map(mb).join(',')}` : '') + (grow ? ` du ${grow}` : '')
      + (log.length ? `\n    log(${x.worldLog.n}): ${log.slice(0, 8).map((l) => l.slice(0, 200)).join('\n    ')}` : ''));
  }
  prev = x; prevOver = over;
}
