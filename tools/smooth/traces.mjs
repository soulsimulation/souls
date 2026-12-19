// Arrival traces for the freeze yardstick (holds.mjs, #8087): when each part of the stream reached the page. Made up by
// the named generators below (a fixed seed: the same trace every time), or read from a recording in the tranche's format
// (#8086): one JSON object a line, first `{"world", "via", "period", "note"}`, then one line a part
// `{"t": <ms on the page's clock>, "n": <part number, or null for a still world's quiet time>, "from", "to": <world µs>}`.
//
// A trace here is `{ name, parts: [{ t, n, from, to }], zero }`: `zero` is the ms at which world time 0 was now, so the
// yardstick can say how old a drawn moment is. A recording does not hold it: there it is the quickest part's, so that
// part counts as having taken no time, and glass latency is short by that part's own lag.

import { PartAsk } from '../../apps/web/src/v2-engine/source/part-ask.ts';

/** The world cuts a part every half second, µs. */
export const PERIOD = 500_000;
/** World time of the first made-up part, µs: on the stream's half-second grid. */
export const T0 = 1_000_000_000_000;
/** How long after its half second ends the world names a part, and one round trip from the page, ms: with both, a part on
 *  time is in 150 ms after its end (0.1 to 0.2 s at the origin on 13 Dec, #8085). */
export const NAMED = 100, TRIP = 50;
/** The edge's pointer: kept this long, then this long to refresh, ms (#8085: it moved on every 1.15 s). */
export const KEPT = 1000, REFRESH = 150;
/** How long a made-up trace is, parts: 310 s, of which the yardstick leaves out the first 10. */
export const PARTS = 620;

/** Seeded numbers in [0, 1) (mulberry32). */
export function random(seed) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6D2B79F5) >>> 0;
    let t = Math.imul(a ^ (a >>> 15), a | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 2 ** 32;
  };
}

/** Ms at which part `n`'s half second ends: what a part's lateness is counted from. */
const ends = (n) => (n + 1) * PERIOD / 1000;
/** The trace of the made-up world whose part `n` reaches the page at `at(n)` ms, never before the part before it. */
function made(name, at) {
  const parts = [];
  for (let n = 0; n < PARTS; n++) parts.push({ t: Math.max(at(n), parts.at(-1)?.t ?? 0), n, from: T0 + n * PERIOD, to: T0 + (n + 1) * PERIOD });
  return { name, parts, zero: -T0 / 1000 };
}
/** Each part up to `ms` early or late, evenly. */
const spread = (ms, seed) => { const r = random(seed); return (n) => ends(n) + NAMED + TRIP + (2 * r() - 1) * ms; };

/** When the edge's pointer first says part `n` is there: the refresh `k` reads the origin half way through. */
function learnedAt(n) {
  const k = Math.ceil((ends(n) + NAMED - REFRESH / 2) / (KEPT + REFRESH));
  return k * (KEPT + REFRESH) + REFRESH;
}

/**
 * #8089's rule, the page's own (part-ask.ts), over a world and an edge: part `n` ends at `ended[n]` and is there at
 * `written[n]`, the page reads of it on the pointer at `named[n]`, and an ask takes `trip`, all ms. → when each part is
 * in, with `asks` made and `early`, the parts not there at their first ask.
 */
function asking({ ended, written, named, trip }, seed) {
  const ask = new PartAsk(random(seed)), t = [], N = ended.length;
  // world time here counts from the first part's end
  const pointer = (n) => ({ newestTo: (ended[n] - ended[0]) * 1000, period: PERIOD, anchorWorld: 0, anchorWallMs: ended[0], quietUntil: null });
  let now = -Infinity, asks = 0, early = 0, missed = -1;
  while (t.length < N) {
    const n = t.length, due = n ? ask.at(pointer(n - 1), now) : null;
    if (due === null || Math.max(now, due) >= named[n]) {
      now = Math.max(now, named[n]);
      while (t.length < N && named[t.length] <= now) t.push(now);
      ask.named(pointer(t.length - 1), now);
      continue;
    }
    const sent = Math.max(now, due);
    now = sent + trip;
    asks++;
    if (sent + trip / 2 >= written[n]) { ask.got(); t.push(now); } else { ask.missed(now); if (missed !== n) { missed = n; early++; } }
  }
  return { t, asks, early };
}

/** The `edge` trace's world and edge, its parts asked for directly. */
export function askedDirectly(seed = 3) {
  const all = Array.from({ length: PARTS }, (_, n) => n);
  const { t, asks, early } = asking({ ended: all.map(ends), written: all.map((n) => ends(n) + NAMED), named: all.map((n) => learnedAt(n) + TRIP), trip: TRIP }, seed);
  return { ...made('edge, asked directly', (n) => t[n]), asks, early };
}

/**
 * A recording made straight from the origin (#8085), as it would have come through the edge: `[by the pointer, asked
 * directly]`. A part is taken as written one `TRIP` before the recording has it; a still world's quiet time, as the half
 * seconds it covers. The edge's pointer moves on every `cycle` ms, as the page finds it, and a part the edge must fetch
 * takes `trip` (1.25 s and 190 ms on 18 Dec, #8085).
 */
export function overEdge(trace, { cycle = 1250, trip = 190, seed = 3 } = {}) {
  const half = [];
  for (const p of trace.parts) for (let to = (Math.floor(p.from / PERIOD) + 1) * PERIOD; to <= p.to; to += PERIOD) if (!half.length || to > half.at(-1).to) half.push({ to, written: p.t - TRIP });
  const first = half[0].written, named = half.map((h) => first + Math.ceil((h.written - first) / cycle) * cycle + TRIP);
  const as = (name, t) => ({ name, zero: trace.zero, parts: half.map((h, n) => ({ t: t[n], n, from: h.to - PERIOD, to: h.to })) });
  const { t, asks, early } = asking({ ended: half.map((h) => h.to / 1000 + trace.zero), written: half.map((h) => h.written), named, trip }, seed);
  return [as(`${trace.name}, over an edge`, named.map((x) => x + trip)), { ...as(`${trace.name}, over an edge, asked directly`, t), asks, early }];
}

export const TRACES = {
  /** Every 500 ms exactly. */
  'on-time': () => made('on-time', (n) => ends(n) + NAMED + TRIP),
  /** 490 to 510 ms apart. */
  lab: () => made('lab', spread(5, 2)),
  /** Cut on time, but learned of only when the edge's pointer next changes: two or three at a time, every 1,150 ms. */
  edge: () => made('edge', (n) => learnedAt(n) + TRIP),
  /** Each part up to 80 ms early or late. */
  jitter: () => made('jitter', spread(80, 4)),
  /** Each part up to 150 ms early or late, and one gap of 1 s every 30 s (the parts held in it come at its end). */
  poor: () => {
    const at = spread(150, 5), held = { until: 0, last: 0 };
    return made('poor', (n) => {
      if (n % 60 === 59) held.until = held.last + 1000;
      return (held.last = Math.max(at(n), held.until, held.last));
    });
  },
  /** On time, but once a minute the world is 0.7 s late with a part, and those it missed come with it. */
  stall: () => made('stall', (n) => {
    const late = n - n % 120 + 119, due = ends(n) + NAMED + TRIP;
    // the late part is each minute's last; the one after it is due inside the stall too, and comes at its end
    const from = n === late ? n : n > 0 && n % 120 === 0 ? n - 1 : null;
    return from === null ? due : Math.max(due, ends(from) + NAMED + TRIP + 700);
  }),
};

/** A recorded trace (#8085), from its file's text. */
export function recorded(text, name = 'recorded') {
  const lines = text.split('\n').filter((l) => l.trim()).map((l) => JSON.parse(l));
  const parts = lines.filter((l) => typeof l.t === 'number' && typeof l.to === 'number').sort((a, b) => a.t - b.t);
  if (!parts.length) throw new Error(`${name}: no arrivals (one JSON object a line: t, n, from, to)`);
  return { name, head: lines.find((l) => l.t === undefined) ?? {}, parts, zero: parts.reduce((least, p) => Math.min(least, p.t - p.to / 1000), Infinity) };
}
