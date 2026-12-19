// The freeze yardstick (#8087, tranche #8086): plays a list of part arrival times through the page's own bridge and
// live clock, without drawing, and counts the freezes a viewer would get. In model time: a loaded machine gives the same
// numbers.
//
//   node --import=./tools/test-harness/web-loader.mjs tools/smooth/holds.mjs --trace <name | file | all> [--timer-only] [--delay fixed] [--json]
//
// `<name>` is a made-up trace (traces.mjs: on-time, lab, edge, jitter, poor, stall), `<file>` a recorded one (#8085).
// `--timer-only` hands a new chunk to the frame loop only on the page's 200 ms timer, as the page did before #8088.
// `--delay fixed` keeps the page's 12 ticks, as `?delay=fixed` does, where the page follows the arrivals (#8093).
//
// The page's own code: V2Bridge (parts in, chunks out), validChunks and chunkAt (the chunk a frame draws), stepLive and
// LiveClock (the tick it draws), sampleTake (where the walker then is), handOver (a new chunk to the frame loop, called
// by the bridge as it makes one). Not run, and why:
//  - the hook that sets the bridge's callback and has the 200 ms timer (use-v2-souls.ts): a React hook built by Vite
//    (import.meta.glob). Both are set here as it sets them, the timer on the same period;
//  - the frame loop (LiveWorld.tsx): it needs a browser and WebGL. Frames here come every 1/60 s, none long or lost;
//  - the stream's reader (source/worker.ts): a trace says when its parts were in. The network is not modelled.
// Where the timer and the frames fall against the parts is chance (when the page was opened), and the timer's place
// changes the result: each trace is played RUNS times, their places evenly apart, and the numbers are over all of them.
import { existsSync, readFileSync } from 'node:fs';
import { basename, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { LiveClock } from '../../apps/web/src/live-clock.ts';
import { stepLive } from '../../apps/web/src/live-target.ts';
import { PlayDelay } from '../../apps/web/src/play-delay.ts';
import { chunkAt, recordingTick, validChunks } from '../../apps/web/src/WorldGeometry.ts';
import { PLAY_DELAY, V2Bridge } from '../../apps/web/src/v2-engine/bridge.ts';
import { framesAt, handOver } from '../../apps/web/src/v2-engine/hand-over.ts';
import { DT, TICK_US } from '../../apps/web/src/v2-engine/takes.ts';
import { bodiesTick } from '../../apps/web/src/v2-engine/picture-hands.ts';
import { CarriedParts } from '../../apps/web/src/v2-engine/take-parts.ts';
import { sampleTake } from '../../mars/viewer/engine/take/replay.ts';
import { askedDirectly, PERIOD, recorded, TRACES } from './traces.mjs';

/** The page's timer: use-v2-souls.ts's setInterval, ms. */
export const HANDOFF = 200;
export const FRAME = 1000 / 60;
/** The least freeze counted (#8086): three frames at 60 a second, ms. */
export const FREEZE = 50;
/** Left out at the start of each run, ms: the page's first chunks and the clock settling. */
export const SETTLE = 10_000;
/** Below this rate the picture is slow enough to count (#8093). */
export const SLOW_RATE = 0.9;
/** Enough that the timer's worst place, 5 ms wide in every 100, is among them. */
export const RUNS = 40;
const TPS = 1 / DT;

/**
 * Plays `arrivals` (`{ at: ms, m: what the reader posts }`, in order) and returns every frame up to the last of them.
 * `timerOnly` leaves out the bridge's callback; `first` is when the timer first fires and `frameAt` the first frame, ms
 * after the first arrival; `delay` plays that many ticks behind, in place of a delay that
 * follows the arrivals (`follow`: the page's own, #8093). A frame is `held` when the playhead is
 * pinned at the newest chunk's end, also where its target is not there yet: a clock ahead of it stands there too. `apart`: how far the target, by which the things
 * a crew carries are placed, is from the tick the bodies are drawn at, ticks. `out`, `inHand`: with
 * a thing on the stream (arrivalsOf `gap`), whether it is drawn out of the hands and in the walker's. `x`: where the walker is drawn, m (with `walker` only).
 */
export function play(arrivals, { timerOnly = false, first = HANDOFF, frameAt = 0, delay, walker, follow = new PlayDelay(PLAY_DELAY) } = {}) {
  const bridge = new V2Bridge({ rulesVersion: 'smooth/1' }), clock = new LiveClock(), frames = [], realNow = performance.now;
  if (delay === undefined) bridge.view.follow = follow;
  const start = arrivals[0].at, end = arrivals.at(-1).at;
  const page = { takes: null, conn: { replica: { tick: 0 }, anchor: null } }, hand = () => handOver(bridge, page, () => {});
  const asDrawn = () => (page.takes && delay !== undefined ? { ...page.takes, playDelay: delay } : page.takes);
  let now = start, seen = null, chunks = [], last = start, next = 0;
  const things = arrivals.some((a) => a.m.p?.carryChanges) ? new CarriedParts({ apply() {} }) : null;
  let out = false;
  const put = (nodes) => { for (const n of nodes) if (n.id === THING) out = n.parent !== 'b.1'; };
  let timer = start + first;
  if (!timerOnly) bridge.onTakes = hand;
  performance.now = () => now;
  try {
    for (let k = 0; ; k++) {
      const frame = start + frameAt + k * FRAME;
      if (frame > end) break;
      // what comes before this frame, in order: a part first where a part and the timer come together
      while (Math.min(arrivals[next]?.at ?? Infinity, timer) <= frame) {
        if ((arrivals[next]?.at ?? Infinity) <= timer) {
          now = arrivals[next].at;
          things?.receive(arrivals[next].m);
          bridge.receive(arrivals[next++].m);
        } else {
          now = timer; hand(); timer += HANDOFF;
          if (things && page.takes?.chunks.length) put(things.frames(framesAt(asDrawn(), now)));
        }
      }
      now = frame;
      const takes = asDrawn();
      // LiveWorld's liveChunks: the chunks are checked again only when they change
      if ((takes?.chunks ?? null) !== seen) { seen = takes?.chunks ?? null; chunks = validChunks(seen).filter((c) => c.fromTick <= takes.serverTick); }
      const at = stepLive(clock, (now - last) / 1000, takes, chunks, TPS, now);
      last = now;
      const f = { at: now, tick: at.tick, delay: delay ?? follow.ticks, rate: clock.rate, held: at.newest !== null && at.tick >= at.newest, apart: at.target - at.tick };
      if (things && chunks.length) put(things.handsAt(bodiesTick(chunks, at.tick) * TICK_US)?.nodes ?? []);
      if (walker !== undefined) {
        const pick = chunkAt(chunks, at.tick);
        const drawn = pick && Object.values(sampleTake(pick.chunk.take, (recordingTick(pick.chunk, at.tick) - pick.chunk.fromTick) * DT).entities)[0];
        f.x = drawn ? drawn.p[0] : null;
        if (things) { f.out = out; f.inHand = !!drawn?.state?.heldEntries?.entries?.some((e) => e.id === THING); }
      }
      frames.push(f);
    }
  } finally { performance.now = realNow; }
  return frames;
}

const Q = 2 ** 30, SPEED = 1.4, SAMPLE = 200_000;
const node = (id, parent, kind, extra = {}) => ({ id, kind, parent, slot: null, pos: [0, 0, 0], rot: [Q, 0, 0, 0], at: null, ...extra });
const THING = 'c.1', EVERY = 3_300_000;
/** When the walker sets the thing down: every EVERY, over the trace's parts that came. */
const setDowns = (parts, gap) => {
  const from = parts[0].from, to = parts.at(-1).to, out = [];
  for (let at = from + EVERY; at + gap * 1e6 < to; at += EVERY) if (parts.some((p) => p.n !== null && p.from <= at && at < p.to)) out.push(at);
  return out;
};
/** A trace's parts as the reader posts them, with one walker on a straight line at 1.4 m/s and a sample every 0.2 s of
 *  world time (what the world sends: v2/crates/worldd/src/bodies.rs KEYFRAME_US). A recorded line with no part number
 *  (a still world's quiet time) is the pointer message the reader posts for it. `gap`: the walker also holds a thing, sets
 *  it down every EVERY of world time and takes it again `gap` s later (#8850), each dated as the world's transfers are. */
export function arrivalsOf({ parts }, gap) {
  const from = parts[0].from, out = [{ at: parts[0].t, m: { t: 'snapshot', s: { nodes: [node('w.0', null, 'souls:place@1'), node('b.1', 'w.0', 'souls:body@1', { soul: 'soul-walker-1', name: 'Walker', at: from })], removed: [] } } }];
  const thing = node(THING, 'b.1', 'fixture:cup@1'), down = gap === undefined ? [] : setDowns(parts, gap).flatMap((at) => [{ at, parent: 'w.0' }, { at: at + gap * 1e6, parent: 'b.1' }]);
  if (gap !== undefined) out[0].m.s.nodes.push(thing);
  for (const { t, n, from: a, to: b } of parts) {
    if (n === null) { out.push({ at: t, m: { t: 'pointer', p: { newest: null, newestTo: null, period: PERIOD, anchorWorld: b, anchorWallMs: 0, quietUntil: b } } }); continue; }
    const samples = [];
    for (let at = Math.ceil(a / SAMPLE) * SAMPLE; at < b; at += SAMPLE) samples.push(['b.1', 'w.0', null, at, Math.round((at - from) * SPEED), 0, 0]);
    const now = down.filter((d) => d.at >= a && d.at < b);
    out.push({ at: t, m: { t: 'part', p: { number: n, from: a, to: b, nodes: now.length ? [{ ...thing, parent: now.at(-1).parent }] : [], removed: [], samples,
      ...(gap === undefined ? {} : { carryChanges: now.map((d) => ({ at: d.at, node: THING, pose: { parent: d.parent, slot: null, pos: [0, 0, 0], rot: [Q, 0, 0, 0] } })) }) } } });
  }
  return out;
}

/** The runs of held frames, as `[first frame, frames]`: the picture stands still from the first to the next one that moves. */
export function holdsOf(frames) {
  const out = [];
  for (let i = 0; i < frames.length; i++) if (frames[i].held) { if (i && frames[i - 1].held) out.at(-1)[1]++; else out.push([i, 1]); }
  return out;
}
/** The share of the thing's set-downs around which some frame of the page draws it nowhere or twice (#8850), taken again `gap`
 *  s later, over RUNS runs; and those frames' share of the frames from each set-down to its take. */
export function lost(trace, gap, { runs = RUNS, delay } = {}) {
  const arrivals = arrivalsOf(trace, gap), downs = setDowns(trace.parts, gap);
  let bad = 0, all = 0, frames = 0, wrong = 0;
  for (let r = 0; r < runs; r++) {
    const part = (r + 0.5) / runs, played = play(arrivals, { delay, first: part * HANDOFF, frameAt: part * FRAME, walker: true });
    const seen = played.filter((f) => f.at >= played[0].at + SETTLE && f.x !== null);
    let i = 0;
    for (const at of downs) {
      const near = [];
      while (i < seen.length && seen[i].tick * TICK_US < at - 200_000) i++;
      for (let k = i; k < seen.length && seen[k].tick * TICK_US < at + gap * 1e6 + 200_000; k++) near.push(seen[k]);
      if (!near.length) continue;
      const n = near.filter((f) => f.out === f.inHand).length;
      all++; frames += near.length; wrong += n; if (n) bad++;
    }
  }
  return { share: bad / all, frames: wrong / frames, setDowns: all };
}
const at = (sorted, f) => (sorted.length ? sorted[Math.min(sorted.length - 1, Math.floor(f * sorted.length))] : NaN);

/** The numbers for one trace (traces.mjs), over RUNS runs. Lengths, latency in ms. */
export function measure(trace, { timerOnly = false, runs = RUNS, delay } = {}) {
  const arrivals = arrivalsOf(trace), lengths = [], latency = [], perRun = [];
  let changes = 0, longest = 0, delays = 0, seconds = 0, heldFrames = 0, slow = 0, still = 0, low = Infinity, high = -Infinity;
  for (let r = 0; r < runs; r++) {
    const part = (r + 0.5) / runs;
    const follow = new PlayDelay(PLAY_DELAY);
    const all = play(arrivals, { timerOnly, delay, follow, first: part * HANDOFF, frameAt: part * FRAME, walker: true });
    const frames = all.filter((f) => f.at >= all[0].at + SETTLE);
    if (!frames.length) throw new Error(`${trace.name}: shorter than the ${SETTLE / 1000} s left out at the start`);
    const holds = holdsOf(frames).map(([, n]) => n * FRAME);
    lengths.push(...holds);
    changes += follow.changes;
    const spent = frames.length * FRAME / 1000;
    seconds += spent;
    perRun.push(holds.filter(isFreeze).length / spent * 10);
    for (const [i, f] of frames.entries()) {
      latency.push(f.at - trace.zero - f.tick * TICK_US / 1000);
      longest = Math.max(longest, f.delay); delays += f.delay;
      if (f.held) heldFrames++; else { if (f.rate < SLOW_RATE) slow++; low = Math.min(low, f.rate); high = Math.max(high, f.rate); }
      if (i && Math.abs(f.x - frames[i - 1].x) < SPEED * FRAME / 1000 * 0.01) still++;
    }
  }
  latency.sort((a, b) => a - b);
  const freezes = lengths.filter(isFreeze).sort((a, b) => a - b), sum = (l) => l.reduce((a, b) => a + b, 0);
  return {
    trace: trace.name, handoff: timerOnly ? `${HANDOFF} ms timer` : 'as made', seconds: Math.round(seconds),
    freezesPer10s: freezes.length / seconds * 10, worstRunPer10s: Math.max(...perRun), runs, runsWithFreezes: perRun.filter(Boolean).length,
    freezeMsPerMinute: sum(freezes) / seconds * 60, medianMs: freezes.length ? at(freezes, 0.5) : 0,
    longestMs: lengths.length ? lengths.reduce((a, b) => Math.max(a, b)) : 0,
    shorterPer10s: (lengths.length - freezes.length) / seconds * 10,
    heldFrames, frames: latency.length, stillFrames: still,
    latencyMs: at(latency, 0.5), latency95Ms: at(latency, 0.95), slowest: low, fastest: high, slowShare: slow / latency.length,
    delay: delays / latency.length, longestDelay: longest, changesPerMinute: changes / seconds * 60,
  };
}
/** Half a millisecond to spare: three frames are 50 ms but for their rounding. */
const isFreeze = (ms) => ms > FREEZE - 0.5;

const COLUMNS = [
  ['trace', (r) => r.trace],
  ['hand-off', (r) => r.handoff],
  ['freezes per 10 s', (r) => r.freezesPer10s.toFixed(2)],
  ['runs with any (the worst, per 10 s)', (r) => `${r.runsWithFreezes} of ${r.runs} (${r.worstRunPer10s.toFixed(2)})`],
  ['freeze time per minute, ms', (r) => r.freezeMsPerMinute.toFixed(0)],
  ['median freeze, ms', (r) => (r.freezesPer10s ? r.medianMs.toFixed(0) : '-')],
  ['longest hold, ms', (r) => r.longestMs.toFixed(0)],
  ['holds under 50 ms per 10 s', (r) => r.shorterPer10s.toFixed(2)],
  ['frames held', (r) => `${r.heldFrames} of ${r.frames} (${(r.heldFrames / r.frames * 100).toFixed(1)} %)`],
  ['glass latency, ms: median / 95th', (r) => `${r.latencyMs.toFixed(0)} / ${r.latency95Ms.toFixed(0)}`],
  ['play delay, ticks: mean / longest (changes a minute)', (r) => `${r.delay.toFixed(1)} / ${r.longestDelay} (${r.changesPerMinute.toFixed(1)})`],
  ['playback rate (share of the time below 0.9)', (r) => `${r.slowest.toFixed(3)} to ${r.fastest.toFixed(3)} (${(r.slowShare * 100).toFixed(1)} %)`],
];
export const table = (rows) => [COLUMNS.map(([h]) => h), COLUMNS.map(() => '---'), ...rows.map((r) => COLUMNS.map(([, f]) => f(r)))].map((c) => `| ${c.join(' | ')} |`).join('\n');

/** The traces `--trace` names: `edge` comes with the same parts asked for directly (#8089). */
export function tracesOf(name) {
  if (name === 'all') return Object.keys(TRACES).flatMap(tracesOf);
  if (Object.hasOwn(TRACES, name)) return name === 'edge' ? [TRACES.edge(), askedDirectly()] : [TRACES[name]()];
  if (existsSync(name)) return [recorded(readFileSync(name, 'utf8'), basename(name))];
  throw new Error(`no trace or file ${name}; the made-up ones are ${Object.keys(TRACES).join(', ')}, or all`);
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2), name = args[args.indexOf('--trace') + 1];
  if (!args.includes('--trace') || !name) { console.error('usage: holds.mjs --trace <name | file | all> [--timer-only] [--delay fixed] [--json]'); process.exit(2); }
  const traces = tracesOf(name), rows = traces.map((t) => measure(t, { timerOnly: args.includes('--timer-only'), delay: args.includes('--delay') && args[args.indexOf('--delay') + 1] === 'fixed' ? PLAY_DELAY : undefined }));
  if (args.includes('--json')) console.log(JSON.stringify(rows, null, 1));
  else {
    console.log(table(rows));
    for (const t of traces) if (t.asks) console.log(`\n${t.name}: ${t.asks} asks for ${t.parts.length} parts, ${t.early} parts asked for too early`);
  }
}
