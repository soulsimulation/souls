// Prints a soak's minutes around a window (world jump probe, 2 Dec): per minute the world's anon MB, tick mean, over
// budget, max, the oldest queue item, Souls, and the world folder's entries over 1 MB with their growth since the
// minute before. Reads only.
//
//   node v2/tools/soak/jump/old.mjs <run folder> [from minute] [to minute]
import fs from 'node:fs';
import path from 'node:path';

const [dir, from = '1', to = '200'] = process.argv.slice(2);
const lines = fs.readFileSync(path.join(dir, 'minutes.jsonl'), 'utf8').split('\n').filter(Boolean).map((l) => JSON.parse(l));
const t0 = Number(fs.readFileSync(path.join(dir, 'start.txt'), 'utf8').trim());
const mb = (b) => (b / 1048576).toFixed(0);
let prev = null;
for (const m of lines) {
  const min = Math.round((m.t - t0) / 60);
  if (min >= Number(from) && min <= Number(to) && (min % 5 === 0 || min >= 95)) {
    const q = m.queues ? Math.max(0, ...Object.values(m.queues).filter((v) => typeof v === 'number')) : null;
    const bytes = Object.entries(m.bytes ?? {}).filter(([, v]) => v >= 1 << 20)
      .map(([k, v]) => `${k}=${mb(v)}${prev?.bytes?.[k] != null ? `(${v - prev.bytes[k] >= 0 ? '+' : ''}${mb(v - prev.bytes[k])})` : ''}`).join(' ');
    const qs = m.queues ? Object.entries(m.queues).filter(([, v]) => v > 1e6).map(([k, v]) => `${k}:${(v / 1e6).toFixed(1)}s`).join(',') : '';
    console.log(`min ${min} anon ${m.world ? (m.world.anonKb / 1024).toFixed(0) : '-'} hwm ${m.world ? (m.world.peakKb / 1024).toFixed(0) : '-'}`
      + ` thr ${m.world?.threads ?? '-'} tick mean ${m.tick?.meanUs ?? '-'} over ${m.tick?.overBudget ?? '-'} max ${m.tick?.maxUs ?? '-'}`
      + ` q ${q != null ? (q / 1e6).toFixed(1) : '-'}s [${qs}] souls ${JSON.stringify(m.souls)?.slice(0, 60)} | ${bytes}`);
  }
  prev = m;
}
