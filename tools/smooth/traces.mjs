// Arrival traces for the freeze yardstick (holds.mjs, #8087): when each part of the stream reached the page. Made up by
// the named generators below (a fixed seed: the same trace every time), or read from a recording in the tranche's format
// (#8086): one JSON object a line, first `{"world", "via", "period", "note"}`, then one line a part
// `{"t": <ms on the page's clock>, "n": <part number, or null for a still world's quiet time>, "from", "to": <world µs>}`.
//
// A trace here is `{ name, parts: [{ t, n, from, to }], zero }`: `zero` is the ms at which world time 0 was now, so the
// yardstick can say how old a drawn moment is. A recording does not hold it: there it is the quickest part's, so that
// part counts as having taken no time, and glass latency is short by that part's own lag.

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
 * #8089's rule as arithmetic, on the `edge` trace's world and edge: each part is asked for at its end plus a learned lag.
 * The lag starts 40 ms over the least a pointer read has shown; an ask that is early adds 20 ms (at most 200 over the
 * least); eight in a row got first time take 5 off. An early ask is tried again after 60, 120, 240 and 480 ms, each
 * varied by a fifth; after five asks the part comes by the pointer. `asks` and `early` count them.
 */
export function askedDirectly(seed = 3) {
  const r = random(seed), count = { asks: 0, early: 0 };
  // PollDue's lag is from the newest part's end to the read that named it
  const least = Math.min(...Array.from({ length: 16 }, (_, n) => learnedAt(n) - ends(n)));
  let lag = least + 40, good = 0;
  const trace = made('edge, asked directly', (n) => {
    let ask = ends(n) + lag;
    for (const wait of [60, 120, 240, 480, null]) {
      count.asks++;
      if (ask + TRIP / 2 >= ends(n) + NAMED) {
        if (wait === 60 && ++good === 8) { good = 0; lag -= 5; }
        return ask + TRIP;
      }
      if (wait === 60) { count.early++; good = 0; lag = Math.min(least + 200, lag + 20); }
      if (wait !== null) ask += TRIP + wait * (0.8 + 0.4 * r());
    }
    return learnedAt(n) + TRIP;
  });
  return { ...trace, ...count };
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
