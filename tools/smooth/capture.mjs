// Watches one world page as a visitor does and records when each part of its stream reached the page, every drawn
// frame's clock and every stream request (#8085, tranche #8086). It only watches: one headless viewer at a time, no
// sign-in, no click, nothing written to the world.
//
//   node tools/smooth/capture.mjs <world-url> --out <folder> [--seconds 300] [--query '' --query streamcdn=0 --query '']
//   node tools/smooth/capture.mjs --report <folder>/run-1.json [<folder>/run-2.json ...]
//
// One run for each `--query` (what is added to the address), one after the other. Any world page does: soul.game's or a
// local one. Each run writes `run-<n>.json` (everything below) and `run-<n>-<cdn|origin|local>.jsonl`, the arrival trace
// the yardstick plays: node --import=./tools/test-harness/web-loader.mjs tools/smooth/holds.mjs --trace <that file>
//
// Read from the page each frame: `__soulsLive` (the tick drawn, its target, the newest chunk the frame loop has) and
// `__soulsV2` (parts counted, the world time reached, the newest chunk made). Arrivals are seen once a frame, so their
// times are late by up to a frame. A still world writes no parts: its pointer's quiet time moves on instead, and each
// step of it is one arrival with no part number, however many half seconds it covers. `partTimes` is the same arrivals
// as a moving world would have had them: one for each half second reached. Three runs of still Eden are in traces/.
// Freezes and frame times mean nothing on a software renderer (the run says so); arrival gaps still count.
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { loadavg } from 'node:os';
import { join, resolve } from 'node:path';
import { parseArgs } from 'node:util';
import { isMain } from '../lib/is-main.mjs';
import { worldArrived, worldBase } from '../playtest/lib/arrival.mjs';
import { launchArgs } from '../playtest/lib/platform.mjs';
import { chromium, launchOptions, lease, readGl, softwareGl } from '../world-launcher/deploy/ship/browser.mjs';

/** World µs a tick, and ticks a second. */
const TICK_US = 50_000, TPS = 20;
/** Recorded but not counted at the start of each run, ms: as the yardstick leaves out (holds.mjs SETTLE). */
export const SETTLE = 10_000;
/** The least freeze counted, less half a ms for rounding, and the longest frame that is not long, ms (#8086). */
const FREEZE = 49.5, LONG = 50;
/** Gate G1's gap, ms. */
export const G1_GAP = 900;

const at = (list, f) => { const s = [...list].sort((a, b) => a - b); return s.length ? s[Math.min(s.length - 1, Math.floor(f * s.length))] : null; };
const share = (list, over) => (list.length ? list.filter((x) => x > over).length / list.length : null);
const spread = (list) => ({ n: list.length, p10: at(list, 0.1), p50: at(list, 0.5), p90: at(list, 0.9), p95: at(list, 0.95), max: at(list, 1) });
const gaps = (times) => times.slice(1).map((t, i) => t - times[i]);

/** A frame as recorded: [ms since the run began, tick drawn, its target, newest chunk's end in the frame loop, parts
 *  counted, world µs reached, newest chunk's end as made, play delay (#8093: it may follow the connection; a recording
 *  from before has none)]. */
const T = 0, TICK = 1, TARGET = 2, NEWEST = 3, PARTS = 4, TO = 5, MADE = 6, DELAY = 7;

/** The arrivals seen in `frames`, as lines of the trace: one a part, or one a step of a still world's quiet time. */
export function arrivalsOf(frames, period) {
  const out = [];
  for (let i = 1; i < frames.length; i++) {
    const was = frames[i - 1], now = frames[i], parts = now[PARTS] - was[PARTS];
    if (!(now[TO] > was[TO])) continue;
    if (parts <= 0) { out.push({ t: now[T], n: null, from: was[TO], to: now[TO] }); continue; }
    for (let k = parts - 1; k >= 0; k--) out.push({ t: now[T], n: now[PARTS] - k, from: now[TO] - (k + 1) * period, to: now[TO] - k * period });
  }
  return out;
}

/** When each half second of world time was first reached: what a moving world's parts would have shown. */
export const partTimes = (arrivals, period) => arrivals.flatMap((a) => Array(Math.max(0, Math.floor(a.to / period) - Math.floor(a.from / period))).fill(a.t));

/** Runs of frames pinned at the newest chunk's end, wherever the target is (#8093): [first frame, the frame that moves again]. */
export function holdsOf(frames) {
  const out = [], held = (f) => f[NEWEST] !== null && f[TICK] >= f[NEWEST];
  for (let i = 0; i < frames.length; i++) if (held(frames[i])) { const from = i; while (i < frames.length && held(frames[i])) i++; if (i < frames.length) out.push([from, i]); }
  return out;
}

/** Which hop a freeze comes from, with `ms` its length and `handoff` what its chunk waited for the 200 ms timer:
 *  `hand-off` when it would be no freeze without that wait; else by the pointer reads answered since the arrival before:
 *  `edge` when a cache answered one with what the page already had, `world` when the origin did, `reader` when none. */
export function hopOf({ ms, handoff, reads }) {
  if (ms - handoff < FREEZE) return 'hand-off';
  const old = reads.filter((r) => r.old);
  return old.some((r) => r.cache === 'HIT') ? 'edge' : old.length ? 'world' : 'reader';
}

/** The numbers of one recorded run. */
export function numbers(run) {
  const { period, anchor } = run, frames = run.frames.filter((f) => f[T] >= SETTLE), arrivals = arrivalsOf(run.frames, period).filter((a) => a.t >= SETTLE);
  const seconds = (frames.at(-1)[T] - frames[0][T]) / 1000, per10 = (n) => n / seconds * 10;
  const wallOf = (us) => anchor.wallMs + (us - anchor.world) / 1000;   // ms, the world's clock
  const pointers = run.requests.filter((r) => r.kind === 'pointer' && r.done !== null), parts = run.requests.filter((r) => r.kind === 'part' && r.done !== null);
  // the chunks: when each was made and when the frame loop had it
  const chunks = [];
  for (let i = 1; i < frames.length; i++) if (frames[i][MADE] > frames[i - 1][MADE]) {
    const k = frames.findIndex((f, j) => j >= i && f[NEWEST] >= frames[i][MADE]);
    if (k >= 0) chunks.push({ end: frames[i][MADE], made: frames[i][T], had: frames[k][T] });
  }
  const freezes = holdsOf(frames).map(([i, j]) => {
    const ms = frames[j][T] - frames[i][T], ended = frames[j][T], chunk = chunks.findLast((c) => c.had <= ended) ?? null, before = arrivals.findLast((a) => a.t < (chunk?.made ?? ended))?.t ?? 0;
    const known = arrivals.findLast((a) => a.t <= before)?.to ?? 0;
    const reads = pointers.filter((r) => r.done > before && r.done <= (chunk?.made ?? ended)).map((r) => ({ cache: r.cache, old: r.names !== null && r.names <= known }));
    // how fast it then plays, over the next 200 ms, against what the clock's rule says for the lag it has
    const k = frames.findIndex((f, n) => n > j && f[T] >= frames[j][T] + 200), lag = (frames[j][TARGET] - frames[j][TICK]) / TPS;
    const rate = k > 0 ? (frames[k][TICK] - frames[j][TICK]) / TPS / ((frames[k][T] - frames[j][T]) / 1000) : null;
    const handoff = chunk ? chunk.had - chunk.made : 0;
    return { t: frames[i][T], ms, handoff, lag, rate, delay: frames[i][DELAY], hop: hopOf({ ms, handoff, reads }) };
  });
  const counted = freezes.filter((f) => f.ms >= FREEZE), steps = gaps(frames.map((f) => f[T]));
  const long = steps.filter((ms, i) => ms > LONG && frames[i + 1][TICK] > frames[i][TICK]);
  const lag = arrivals.map((a) => run.wall0 + a.t - wallOf(a.to)), least = lag.length ? Math.min(...lag) : 0;
  const count = (list, key) => list.reduce((o, x) => ({ ...o, [x[key]]: (o[x[key]] ?? 0) + 1 }), {});
  const G = gaps(arrivals.map((a) => a.t)), P = gaps(partTimes(arrivals, period));
  return {
    seconds, frames: frames.length, fps: frames.length / seconds, frameMs: spread(steps), still: arrivals.every((a) => a.n === null),
    arrivals: arrivals.length, gap: spread(G), over900: share(G, G1_GAP), over600: share(G, 600), partGap: spread(P), partsOver900: share(P, G1_GAP),
    worldStepMs: spread(arrivals.map((a) => (a.to - a.from) / 1000)), lateMs: spread(lag.map((x) => x - least)),
    freezes: counted.length, freezesPer10s: per10(counted.length), freezeMs: spread(counted.map((f) => f.ms)), shorterPer10s: per10(freezes.length - counted.length), hops: count(counted, 'hop'),
    longPer10s: per10(long.length), longMs: spread(long), chunkGap: spread(gaps(chunks.map((c) => c.had))), handoffMs: spread(chunks.map((c) => c.had - c.made)),
    freezesPastSlack: counted.filter((f) => { const i = chunks.findLastIndex((c) => c.had <= f.t + f.ms); return i > 0 && chunks[i].had - chunks[i - 1].had > (f.delay ?? run.playDelay) * 1000 / TPS; }).length,
    rateAfter: spread(counted.map((f) => f.rate).filter((x) => x !== null)), rateRule: spread(counted.map((f) => 1 + Math.max(0, f.lag) / 2)),
    latencyMs: spread(frames.map((f) => run.wall0 + f[T] - wallOf(f[TICK] * TICK_US))),
    pointerReads: pointers.length, pointerTripMs: spread(pointers.map((r) => r.done - r.sent)), pointerCache: count(pointers, 'cache'), pointerAge: count(pointers, 'age'),
    partReads: parts.length, partTripMs: spread(parts.map((r) => r.done - r.sent)), partCache: count(parts, 'cache'),
  };
}

const ms = (x) => (x === null ? '-' : x.toFixed(0)), pc = (x) => (x === null ? '-' : `${(x * 100).toFixed(1)} %`), said = (o) => Object.entries(o).map(([k, n]) => `${k} ${n}`).join(', ') || '-';
const ROWS = [
  ['began (UTC), seconds counted', (r, n) => `${r.began.slice(0, 16).replace('T', ' ')}, ${n.seconds.toFixed(0)}`],
  ['world; Souls, walking', (r, n) => `${r.world}${n.still ? ' (still)' : ''}; ${r.souls}, ${r.walking}`],
  ['renderer', (r) => `${r.renderer}${softwareGl(r.renderer) ? ' (software: freezes void)' : ''}`],
  ['load before / after (1 min)', (r) => `${r.load[0].toFixed(1)} / ${r.load[1].toFixed(1)}`],
  ['arrivals', (r, n) => n.arrivals],
  ['arrival gap, ms: p10 / p50 / p90 / max', (r, n) => [n.gap.p10, n.gap.p50, n.gap.p90, n.gap.max].map(ms).join(' / ')],
  ['**gaps over 0.9 s (gate G1)**', (r, n) => `**${pc(n.over900)}**`],
  ['the same, a gap for each half-second part', (r, n) => `${pc(n.partsOver900)} of ${n.partGap.n}`],
  ['arrival past the least late, ms: p50 / p95 / max', (r, n) => [n.lateMs.p50, n.lateMs.p95, n.lateMs.max].map(ms).join(' / ')],
  ['freezes per 10 s (shorter holds)', (r, n) => `${n.freezesPer10s.toFixed(2)} (${n.shorterPer10s.toFixed(2)})`],
  ['freeze length, ms: p50 / p95 / max', (r, n) => [n.freezeMs.p50, n.freezeMs.p95, n.freezeMs.max].map(ms).join(' / ')],
  ['freezes by hop', (r, n) => said(n.hops)],
  ['long frames per 10 s (longest, ms)', (r, n) => `${n.longPer10s.toFixed(2)} (${ms(n.longMs.max)})`],
  ['frames a second', (r, n) => n.fps.toFixed(1)],
  ['glass latency, ms: p50 / p95', (r, n) => `${ms(n.latencyMs.p50)} / ${ms(n.latencyMs.p95)}`],
  ['hand-off wait, ms: p50 / p95 / max', (r, n) => [n.handoffMs.p50, n.handoffMs.p95, n.handoffMs.max].map(ms).join(' / ')],
  ['playback rate after a freeze: p50 / max (the rule: p50)', (r, n) => (n.rateAfter.n ? `${n.rateAfter.p50.toFixed(2)} / ${n.rateAfter.max.toFixed(2)} (${n.rateRule.p50.toFixed(2)})` : '-')],
  ['pointer reads: trip p50 / p95, ms', (r, n) => `${n.pointerReads}: ${ms(n.pointerTripMs.p50)} / ${ms(n.pointerTripMs.p95)}`],
  ['pointer cache status', (r, n) => said(n.pointerCache)],
  ['pointer Age, s', (r, n) => said(n.pointerAge)],
  ['part reads: trip p50 / p95, ms; cache', (r, n) => (n.partReads ? `${n.partReads}: ${ms(n.partTripMs.p50)} / ${ms(n.partTripMs.p95)}; ${said(n.partCache)}` : 'none')],
];
export function table(runs) {
  const all = runs.map((r) => [r, numbers(r)]);
  return [`| | ${runs.map((r, i) => `${i + 1}: ${r.via}`).join(' | ')} |`, `|---|${runs.map(() => '---').join('|')}|`, ...ROWS.map(([name, f]) => `| ${name} | ${all.map(([r, n]) => f(r, n)).join(' | ')} |`)].join('\n');
}

/** The trace of a run, in the tranche's format (#8086). */
export const traceOf = (run) => [{ world: run.world, via: run.via, period: run.period, note: `${run.began.slice(0, 16)}Z, ${run.renderer}${softwareGl(run.renderer) ? ' (software)' : ''}; tools/smooth/capture.mjs` },
  ...arrivalsOf(run.frames, run.period).map((a) => ({ ...a, t: Math.round(a.t * 10) / 10 }))].map((l) => JSON.stringify(l)).join('\n') + '\n';

const kindOf = (file) => (file === 'pointer' ? 'pointer' : /^\d+$/.test(file) ? 'part' : /^\d+\.text$/.test(file) ? 'words' : 'other');

/** Watches `url` in `browser` for `seconds` after the page has arrived. */
async function watch(browser, url, seconds) {
  const { decode } = await import(new URL('../../apps/web/node_modules/cborg/cborg.js', import.meta.url).href);
  const pointer = (bytes) => { const p = decode(bytes, { useMaps: true }), n = (k) => (p.get(k) == null ? null : Number(p.get(k))); return { to: Math.max(n(4) ?? -Infinity, n(7) ?? -Infinity), world: n(5), wallMs: n(6) }; };
  const site = new URL(url), world = /\/w\/([^/]+)/.exec(site.pathname)?.[1] ?? 'world';
  const ctx = await browser.newContext({ viewport: { width: 1280, height: 720 }, locale: 'en-US' });
  try {
    // A watcher writes nothing, not even the page's own reports to the site: they are answered here and never sent. In the
    // page, not by Playwright's routing, which would pass every stream request through this process and change its time.
    await ctx.addInitScript(() => {
      const send = window.fetch, read = (m) => ['GET', 'HEAD', 'OPTIONS'].includes(String(m ?? 'GET').toUpperCase());
      window.fetch = function (input, init) { return read(init?.method ?? input?.method) ? send.apply(this, arguments) : Promise.resolve(new Response(null, { status: 204 })); };
      navigator.sendBeacon = () => true;
    });
    const page = await ctx.newPage(), seen = [], errors = [];
    const writes = [];   // anything that is not a read, with where it went: a watcher sends none of its own
    page.on('pageerror', (e) => errors.push(String(e?.message ?? e).slice(0, 200)));
    page.on('request', (r) => { if (!['GET', 'HEAD', 'OPTIONS'].includes(r.method())) { const u = new URL(r.url()); writes.push(`${r.method()} ${u.host}${u.pathname}`); } });
    const log = async (request) => {
      const u = new URL(request.url());
      if (!u.pathname.startsWith('/s/') || request.method() !== 'GET') return;
      const kind = kindOf(u.pathname.split('/').pop()), res = await request.response().catch(() => null), time = request.timing(), head = res ? await res.allHeaders().catch(() => ({})) : {};
      const names = kind === 'pointer' && res?.ok() ? await res.body().then((b) => pointer(new Uint8Array(b)).to, () => null) : null;
      seen.push({ kind, own: u.origin === site.origin, sent: time.startTime, answered: time.responseStart < 0 ? null : time.startTime + time.responseStart, done: time.responseEnd < 0 ? null : time.startTime + time.responseEnd,
        status: res?.status() ?? null, cache: head['cf-cache-status'] ?? '-', age: head.age ?? '-', names });
    };
    const logging = [];
    page.on('requestfinished', (r) => logging.push(log(r)));
    page.on('requestfailed', (r) => logging.push(log(r)));
    const html = await (await page.goto(url, { waitUntil: 'domcontentloaded', timeout: 60_000 })).text();
    const stream = /"v2Stream"\s*:\s*"([^"]+)"/.exec(html)?.[1];
    if (!stream) throw new Error('the page names no v2 stream');
    await page.waitForFunction(worldArrived, null, { timeout: 120_000, polling: 250 });
    await page.waitForFunction(() => window.__soulsLive?.newest != null && window.__soulsV2?.newestTo != null, null, { timeout: 60_000, polling: 250 });
    // the world's anchor, once, from the page's own origin: what time it is in the world
    const read = await ctx.request.get(new URL(`${stream}pointer`, site).href), anchor = pointer(new Uint8Array(await read.body()));
    const load = [loadavg()[0]], began = new Date().toISOString();
    const start = await page.evaluate(() => {
      const t0 = performance.now(), frames = [], s = window.__smooth = { frames, on: true };
      const frame = () => {
        if (!s.on) return;
        const l = window.__soulsLive, v = window.__soulsV2;
        frames.push([performance.now() - t0, l.tick, l.target, l.newest, v.parts, v.newestTo, v.takes.serverTick, v.follow?.ticks ?? v.takes.playDelay]);
        requestAnimationFrame(frame);
      };
      requestAnimationFrame(frame);
      return { wall0: Date.now(), late: v0(), playDelay: window.__soulsV2.takes.playDelay };
      function v0() { return window.__soulsV2.lateParts; }
    });
    await page.waitForTimeout(seconds * 1000 + SETTLE);
    const end = await page.evaluate(() => {
      const s = window.__smooth, v = window.__soulsV2, souls = [...v.souls.values()];
      s.on = false;
      return { frames: s.frames, souls: souls.length, walking: souls.filter((x) => x.doing === 'walking').length, lateParts: v.lateParts, error: v.error, hidden: document.hidden };
    });
    load.push(loadavg()[0]);
    await Promise.allSettled(logging);
    const inRun = (x) => (x === null ? null : x - start.wall0), last = end.frames.at(-1)[T];
    const requests = seen.map((r) => ({ ...r, sent: inRun(r.sent), answered: inRun(r.answered), done: inRun(r.done) })).filter((r) => r.sent >= 0 && r.sent <= last).sort((a, b) => a.sent - b.sent);
    // where the stream really came from, not where it was asked to
    const own = requests.filter((r) => r.kind === 'pointer').every((r) => r.own), via = !own ? 'cdn' : worldBase(url) ? 'local' : 'origin';
    return { world, via, query: site.search, began, period: 500_000, playDelay: start.playDelay, anchor, wall0: start.wall0, load, souls: end.souls, walking: end.walking, lateParts: end.lateParts - start.late, error: end.error, hidden: end.hidden, writes, errors, requests, frames: end.frames };
  } finally { await ctx.close().catch(() => {}); }
}

export async function main(argv = process.argv.slice(2)) {
  const { values, positionals } = parseArgs({ args: argv, allowPositionals: true, options: { out: { type: 'string' }, seconds: { type: 'string', default: '300' }, query: { type: 'string', multiple: true, default: [''] }, report: { type: 'boolean', default: false } } });
  if (values.report) { console.log(table(positionals.map((f) => JSON.parse(readFileSync(f, 'utf8'))))); return; }
  const [url] = positionals, seconds = Number(values.seconds);
  if (!url || !values.out || !(seconds > 0)) throw new Error("usage: capture.mjs <world-url> --out <folder> [--seconds 300] [--query '' --query streamcdn=0 ...], or --report <run.json> ...");
  const out = resolve(values.out), runs = [];
  mkdirSync(out, { recursive: true });
  for (const [i, query] of values.query.entries()) {
    const release = await lease('smooth capture');
    try {
      const browser = await chromium().launch(launchOptions(launchArgs().args));
      try {
        const { renderer } = await readGl(browser), address = new URL(url);
        for (const [k, v] of new URLSearchParams(query)) address.searchParams.set(k, v);
        const run = { ...(await watch(browser, address.href, seconds)), renderer };
        runs.push(run);
        writeFileSync(join(out, `run-${i + 1}.json`), JSON.stringify(run));
        writeFileSync(join(out, `run-${i + 1}-${run.via}.jsonl`), traceOf(run));
        console.log(`run ${i + 1} (${run.via}): ${run.frames.length} frames, ${run.requests.length} stream requests, ${run.writes.length} requests that were not reads${run.writes.length ? ` (${[...new Set(run.writes)].join(', ')})` : ''}, ${run.errors.length} page errors${run.error ? `, stream error: ${run.error.slice(0, 200)}` : ''}`);
      } finally { await browser.close().catch(() => {}); }
    } finally { await release(); }
  }
  console.log(`\n${table(runs)}`);
}

if (isMain(import.meta.url)) main().catch((e) => { console.error(e.message); process.exit(1); });
