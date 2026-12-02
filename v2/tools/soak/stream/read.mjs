// Stream-thread probe (2 Dec, not for merge): reads one run folder of run.mjs and prints, per arm, the threads' CPU
// (median and mean % of one core over 10 s windows, the first 60 s of each arm and perf windows left out), the ticks
// (exact over-budget share and mean from health.json's counters; p50, p90, p99 and max of the sampled last ticks, and
// which phase led each sampled tick over budget), the stream's bytes a second, its queue and lag, the machine's load,
// the busy share of the world's cores, the farm's job list, the correlation of the stream thread's CPU with each
// window's over-budget share, and the public-stream profile's stages (worldd.log). Reads only.
//
//   node v2/tools/soak/stream/read.mjs <run folder>
import fs from 'node:fs';
import path from 'node:path';

const D = process.argv[2];
const lines = fs.readFileSync(path.join(D, 'samples.jsonl'), 'utf8').split('\n').filter(Boolean).map((l) => JSON.parse(l));
const q = (xs, p) => { if (!xs.length) return null; const s = [...xs].sort((a, b) => a - b); return s[Math.min(s.length - 1, Math.max(0, Math.ceil(s.length * p) - 1))]; };
const mean = (xs) => (xs.length ? xs.reduce((a, b) => a + b, 0) / xs.length : null);
const f = (x, d = 1) => (x == null || Number.isNaN(x) ? '-' : x.toFixed(d));
const corr = (xs, ys) => {
  const mx = mean(xs), my = mean(ys);
  let a = 0, b = 0, c = 0;
  for (let i = 0; i < xs.length; i++) { a += (xs[i] - mx) * (ys[i] - my); b += (xs[i] - mx) ** 2; c += (ys[i] - my) ** 2; }
  return b && c ? a / Math.sqrt(b * c) : null;
};
const cores = (spec) => spec.split(',').flatMap((r) => { const [a, b] = r.split('-').map(Number); return Array.from({ length: (b ?? a) - a + 1 }, (_, i) => String(a + i)); });
const decl = fs.readFileSync(path.join(D, 'declared.txt'), 'utf8');
const wc = cores(decl.match(/world_cpus (\S+)/)[1]);
console.log(decl.trim());
for (const arm of ['uneven', 'even']) {
  const all = lines.filter((l) => l.arm === arm);
  const L = all.filter((l) => l.armS > 60 && !l.perf && l.hd);
  if (!L.length) continue;
  console.log(`\n== ${arm}: ${L.length} windows of 10 s used (${all.length} in the arm; ${all.filter((l) => l.perf).length} under perf)`);
  const names = new Set(L.flatMap((l) => Object.keys(l.thr)));
  const rows = [...names].map((k) => { const v = L.map((l) => l.thr[k] ?? 0); return [k, q(v, 0.5), mean(v), q(v, 0.95), Math.max(...v)]; }).sort((a, b) => b[2] - a[2]);
  console.log('thread | median % | mean % | p95 % | max %');
  for (const r of rows.filter((r) => r[2] >= 0.5)) console.log(`${r[0]} | ${f(r[1])} | ${f(r[2])} | ${f(r[3])} | ${f(r[4])}`);
  const wsum = L.map((l) => Object.values(l.thr).reduce((a, b) => a + b, 0));
  console.log(`world process | ${f(q(wsum, 0.5))} | ${f(mean(wsum))} | ${f(q(wsum, 0.95))} | ${f(Math.max(...wsum))}`);
  const g = L.map((l) => l.gw ?? 0), dv = L.map((l) => l.drv).filter((x) => x != null);
  console.log(`gateway process | ${f(q(g, 0.5))} | ${f(mean(g))} | ${f(q(g, 0.95))} | ${f(Math.max(...g))}`);
  console.log(`driver process | ${f(q(dv, 0.5))} | ${f(mean(dv))} | ${f(q(dv, 0.95))} | ${f(Math.max(...dv))}`);
  const ticks = L.reduce((a, l) => a + l.hd.ticks, 0), over = L.reduce((a, l) => a + l.hd.over, 0), sum = L.reduce((a, l) => a + l.hd.sumUs, 0);
  const secs = L.reduce((a, l) => a + l.dt, 0);
  console.log(`ticks ${ticks} (${f(ticks / secs)} a second), over budget ${over} = ${f((100 * over) / ticks, 2)} %, mean ${f(sum / ticks / 1000, 2)} ms`);
  const st = L.flatMap((l) => l.sampled.map((p) => ({ tot: Object.values(p).reduce((a, b) => a + b, 0), p })));
  const tv = st.map((s) => s.tot / 1000);
  console.log(`sampled ticks ${st.length}: p50 ${f(q(tv, 0.5), 2)} p90 ${f(q(tv, 0.9), 2)} p99 ${f(q(tv, 0.99), 2)} max ${f(Math.max(...tv), 2)} ms; over 50 ms ${st.filter((s) => s.tot > 50_000).length}`);
  const ph = {};
  for (const l of L) for (const [k, v] of Object.entries(l.hd.phaseSumUs)) ph[k] = (ph[k] ?? 0) + v;
  console.log(`phase mean ms a tick: ${Object.entries(ph).map(([k, v]) => `${k} ${f(v / ticks / 1000, 2)}`).join(', ')}`);
  const lead = {};
  for (const s of st.filter((s) => s.tot > 50_000)) { const [k] = Object.entries(s.p).sort((a, b) => b[1] - a[1])[0]; lead[k] = (lead[k] ?? 0) + 1; }
  console.log(`sampled over-budget ticks, phase that led: ${JSON.stringify(lead)}`);
  const sb = L.map((l) => l.hd.streamBytes / l.dt), sp = L.map((l) => l.hd.streamParts / l.dt), sy = L.map((l) => l.hd.streamSyncs / l.dt);
  console.log(`stream bytes/s median ${f(q(sb, 0.5) / 1024)} KiB mean ${f(mean(sb) / 1024)} KiB max ${f(Math.max(...sb) / 1024)} KiB; parts/s ${f(mean(sp), 2)}; syncs/s ${f(mean(sy), 2)}`);
  const beh = L.map((l) => l.stream?.behindMs).filter((x) => x != null), qd = L.map((l) => l.stream?.q?.queued ?? 0), ql = L.map((l) => l.stream?.q?.in_log ?? 0);
  console.log(`stream behind ms p50 ${q(beh, 0.5)} p95 ${q(beh, 0.95)} max ${Math.max(...beh)}; queued max ${Math.max(...qd)}; in_log max ${Math.max(...ql)}; states ${[...new Set(L.map((l) => l.stream?.state))].join(',')}`);
  const sc = L.map((l) => l.thr['public-stream'] ?? 0), ob = L.map((l) => (l.hd.ticks ? l.hd.over / l.hd.ticks : 0)), ck = L.map((l) => l.thr.clock ?? 0);
  console.log(`corr(stream CPU, over share) ${f(corr(sc, ob), 2)}; corr(clock CPU, over share) ${f(corr(ck, ob), 2)}; corr(stream CPU, clock CPU) ${f(corr(sc, ck), 2)}`);
  const hi = L.filter((l) => (l.thr['public-stream'] ?? 0) >= q(sc, 0.75)), lo = L.filter((l) => (l.thr['public-stream'] ?? 0) <= q(sc, 0.25));
  const share = (S) => { const t = S.reduce((a, l) => a + l.hd.ticks, 0); return t ? (100 * S.reduce((a, l) => a + l.hd.over, 0)) / t : null; };
  console.log(`over-budget share in the stream's busiest quarter of windows ${f(share(hi), 2)} %, its quietest quarter ${f(share(lo), 2)} %`);
  const busy = L.map((l) => mean(wc.map((c) => l.core[c] ?? 0)));
  const allc = L.map((l) => l.core.all ?? 0);
  console.log(`world cores ${wc[0]}-${wc.at(-1)} busy mean ${f(mean(busy))} % max ${f(Math.max(...busy))} %; whole machine busy mean ${f(mean(allc))} % max ${f(Math.max(...allc))} %`);
  const ld = L.map((l) => Number(l.load?.split(' ')[0]));
  console.log(`load average (1 min) min ${f(Math.min(...ld))} median ${f(q(ld, 0.5))} max ${f(Math.max(...ld))}`);
  const rooms = [...new Set(all.filter((l) => l.room).map((l) => l.room.join('; ')))];
  console.log(`farm jobs seen: ${rooms.join(' | ')}`);
  const an = L.map((l) => l.anonKb / 1024);
  console.log(`world anon MB first ${f(an[0], 0)} last ${f(an.at(-1), 0)} max ${f(Math.max(...an), 0)}; souls ${L.at(-1).souls}`);
  const oq = L.map((l) => Math.max(...Object.values(l.queues ?? {}).map((v) => v.oldest_us ?? 0)) / 1000);
  console.log(`oldest queue item ms p50 ${f(q(oq, 0.5))} max ${f(Math.max(...oq))}`);
  try {
    const rep = JSON.parse(fs.readFileSync(path.join(D, `arm-${arm}`, 'report.json'), 'utf8'));
    const pm = rep.perMinute ?? [];
    console.log(`driver: intended ${rep.intendedActs ?? '-'} achieved ${f(100 * (rep.achievedShare ?? NaN))} %; receipts/s median ${f(q(pm.map((m) => m.receiptsPerS ?? 0), 0.5))}; answered/min median ${q(pm.map((m) => m.answered ?? 0), 0.5)}; answer p99 ms median ${f(q(pm.map((m) => m.latencyP99Ms ?? 0), 0.5))} max ${f(Math.max(...pm.map((m) => m.latencyP99Ms ?? 0)))}`);
  } catch (e) { console.log(`driver report: ${String(e).slice(0, 120)}`); }
}
// The public-stream profile (STREAM_PROFILE=1): each line covers at least 10 s of the stream thread's wall time.
const wlog = fs.readFileSync(path.join(D, 'worldd.log'));
const at = Object.fromEntries([...fs.readFileSync(path.join(D, 'run.log'), 'utf8').matchAll(/arm (\w+): driver starts; worldd.log at byte (\d+)/g)].map((m) => [m[1], Number(m[2])]));
const parts_ = [['uneven', at.uneven ?? 0, at.even ?? wlog.length], ['even', at.even ?? wlog.length, wlog.length]];
for (const [arm, a, b] of parts_) profile(arm, wlog.subarray(a, b).toString('utf8'));
function profile(arm, text) {
const prof = text.split('\n').filter((l) => l.startsWith('public-stream profile:'));
if (!prof.length) return;
const tot = {}; let wall = 0, cpu = 0, rec = 0, parts = 0, whole = 0;
for (const l of prof) {
  const m = l.match(/wall ([\d.]+)s cpu ([\d.]+)s staged (\d+)ms records (\d+) parts (\d+) whole-cuts (\d+)/);
  if (!m) continue;
  wall += +m[1]; cpu += +m[2]; rec += +m[4]; parts += +m[5]; whole += +m[6];
  const body = l.split(' structural-by')[0];
  for (const s of body.matchAll(/ ((?:push|flush|idle)\.[a-z]+) (\d+)ms/g)) tot[s[1]] = (tot[s[1]] ?? 0) + Number(s[2]);
}
const staged = Object.values(tot).reduce((a, b) => a + b, 0);
console.log(`\n== public-stream profile, ${arm} arm (its first lines include the arm's start): ${prof.length} lines, wall ${f(wall, 0)} s, cpu ${f(cpu, 0)} s (${f((100 * cpu) / wall)} %), records ${rec}, parts ${parts}, whole cuts ${whole}`);
for (const [k, v] of Object.entries(tot).sort((a, b) => b[1] - a[1])) console.log(`${k} | ${f(v / 1000, 1)} s | ${f((100 * v) / staged)} % of staged | ${f((100 * v) / 1000 / wall)} % of wall`);
const causes = {};
for (const l of prof) { const m = l.match(/structural-by \{(.*?)\}/); if (m) for (const c of m[1].matchAll(/"([^"]+)": (\d+)/g)) causes[c[1]] = (causes[c[1]] ?? 0) + Number(c[2]); }
console.log(`structural causes: ${JSON.stringify(causes)}`);
console.log(`last profile line: ${prof.at(-1)?.slice(0, 900)}`);
}
