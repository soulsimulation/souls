// #8087: the freeze yardstick (tools/smooth/holds.mjs) on the made-up traces `on-time` and `edge`, pinned so its numbers
// do not drift unseen. A change to the page's bridge, clock or hand-off that is meant to move them moves the pins with it.
import assert from 'node:assert/strict';
import { PlayDelay } from '../src/play-delay.ts';
import { test } from 'node:test';
import { arrivalsOf, FRAME, holdsOf, lost, measure, play, SETTLE } from '../../../tools/smooth/holds.mjs';
import { askedDirectly, recorded, TRACES } from '../../../tools/smooth/traces.mjs';

const pins = (r) => ({ freezesPer10s: +r.freezesPer10s.toFixed(2), runsWithFreezes: r.runsWithFreezes, shorterPer10s: +r.shorterPer10s.toFixed(2), longestMs: Math.round(r.longestMs), heldFrames: r.heldFrames, latencyMs: Math.round(r.latencyMs) });

test('on-time: the 200 ms hand-off holds a frame or two each second, three at its worst place; at once, none', () => {
  assert.deepEqual(pins(measure(TRACES['on-time'](), { runs: 20, timerOnly: true, delay: 12 })), { freezesPer10s: 0.5, runsWithFreezes: 1, shorterPer10s: 9, longestMs: 50, heldFrames: 8984, latencyMs: 1282 });
  assert.deepEqual(pins(measure(TRACES['on-time'](), { runs: 4, delay: 12 })), { freezesPer10s: 0, runsWithFreezes: 0, shorterPer10s: 0, longestMs: 0, heldFrames: 0, latencyMs: 1250 });
});

test('edge: parts learned of two or three at a time freeze the page at each', () => {
  assert.deepEqual(pins(measure(TRACES.edge(), { runs: 4, delay: 12 })), { freezesPer10s: 7.42, runsWithFreezes: 4, shorterPer10s: 1.3, longestMs: 300, heldFrames: 13956, latencyMs: 2012 });
  assert.deepEqual(pins(measure(TRACES.edge(), { runs: 4, timerOnly: true, delay: 12 })), { freezesPer10s: 8.07, runsWithFreezes: 4, shorterPer10s: 0, longestMs: 383, heldFrames: 15693, latencyMs: 2093 });
});

test('#8093 a page that follows its connection: fewer freezes on a poor line, nothing changed on a good one, and back where a longer delay does not help', () => {
  const [poor, fixed] = [measure(TRACES.poor(), { runs: 4 }), measure(TRACES.poor(), { runs: 4, delay: 12 })];
  assert.ok(poor.freezesPer10s < fixed.freezesPer10s / 2, `${poor.freezesPer10s} freezes per 10 s, ${fixed.freezesPer10s} at the fixed delay`);
  assert.ok(poor.longestDelay <= 18 && poor.latencyMs - fixed.latencyMs <= 300);
  for (const name of ['on-time', 'lab', 'jitter']) assert.equal(measure(TRACES[name](), { runs: 2 }).longestDelay, 12, name);
  const edge = measure(TRACES.edge(), { runs: 2 });
  assert.equal(edge.longestDelay, 18);
  assert.ok(edge.delay < 13, `${edge.delay} ticks on average`);
});

test('#8093 the picture never plays below 0.9 of its rate, on any line, and on a good line as at 12 ticks', () => {
  for (const [name, line] of [...Object.entries(TRACES), ['asked', askedDirectly]]) {
    const m = measure(line(), { runs: 4 });
    assert.ok(m.slowest >= 0.9 && m.slowShare === 0, `${name}: ${m.slowest.toFixed(3)} at the lowest`);
    if (!['on-time', 'lab', 'jitter', 'asked'].includes(name)) continue;
    const fixed = measure(line(), { runs: 4, delay: 12 });
    for (const k of ['slowest', 'fastest', 'latencyMs', 'freezesPer10s']) assert.equal(m[k], fixed[k], `${name}: ${k}`);
  }
});

test('#8093 a thing taken or put down by hand changes as the picture reaches it, also while the delay is raised', () => {
  for (const name of ['poor', 'stall', 'edge']) {
    // #8850: also when it is taken again at once; at 12 ticks and at the following delay
    for (const gap of [0.3, 0.5, 1]) for (const delay of [12, undefined]) {
      const m = lost(TRACES[name](), gap, { runs: 4, delay });
      assert.ok(m.setDowns > 20 && m.share === 0, `${name}, taken again ${gap} s later: ${(m.share * 100).toFixed(1)} % of ${m.setDowns} set-downs with a frame that draws the thing nowhere or twice`);
    }
  }
  assert.ok(measure(TRACES.poor(), { runs: 2 }).longestDelay >= 14, 'the delay was raised');
});

test('#8093 a world that stands still raises no delay: pauses of 1, 15 and 120 s on a steady line', () => {
  // a part each half second, in hand 150 ms after it ends. Once the world is still the page reads its pointer each 1.3 s, as
  // the real worker does (#8096): that says up to when nothing moved, and the first parts after the pause come with the next
  const HALF = 500, READ = 1300, parts = [];
  let n = 0, from = 0, read = 0;
  const part = (end, t) => { parts.push({ t, n: n++, from: (end - HALF) * 1000, to: end * 1000 }); from = end; };
  for (const [stops, goesOn] of [[40_000, 41_000], [80_000, 95_000], [140_000, 260_000], [400_000, 400_000]]) {
    for (let end = from + HALF; end <= stops; end += HALF) part(end, Math.max(end + 150, read));
    for (read = stops + 150 + READ; read - 150 < goesOn + HALF; read += READ) {
      const to = Math.min(goesOn, Math.floor((read - 150) / HALF) * HALF);
      if (to > from) { parts.push({ t: read, n: null, from: from * 1000, to: to * 1000 }); from = to; }
    }
    from = goesOn;
  }
  for (const frameAt of [0, 5, 11]) {
    const follow = new PlayDelay(12), frames = play(arrivalsOf({ parts }), { follow, frameAt });
    assert.equal(follow.changes, 0, `${follow.changes} changes, up to ${Math.max(...frames.map((f) => f.delay))} ticks`);
  }
});

test('#8093 what a crew carries stays with its carriers: a change of the delay takes them no further apart than its own step, and a poor line no further than at 12 ticks', () => {
  // carried things are placed by the delay's target (use-v2-souls.ts), bodies are drawn by the clock that closes on it
  const follow = new PlayDelay(12), arrivals = arrivalsOf(TRACES['on-time']()), even = play(arrivals, { delay: 12 });
  const settled = (frames) => frames.filter((f) => f.at > frames[0].at + SETTLE), most = (frames) => Math.max(...settled(frames).map((f) => Math.abs(f.apart)));
  const at = arrivals[Math.floor(arrivals.length / 3)].at, frame = follow.frame.bind(follow);
  let poked = false;
  follow.frame = (now, ...rest) => { if (!poked && now > at) { poked = true; follow.arrived(now, -0.25); } frame(now, ...rest); };
  const raised = play(arrivals, { follow });
  assert.ok(raised.at(-1).delay > 12 || follow.changes >= 3, `${follow.changes} changes`);
  assert.ok(most(raised) <= most(even) + 2.01, `${most(raised)} ticks apart, ${most(even)} at an even 12`);
  const poor = arrivalsOf(TRACES.poor());
  assert.ok(most(play(poor, {})) <= most(play(poor, { delay: 12 })) + 0.01);
});

test('a held frame is one the walker stands still in, and no other is', () => {
  // `poor`, at a raised delay: the clock is ahead of its target at times, and stands at the newest chunk's end all the same
  for (const name of ['edge', 'poor']) {
    const frames = play(arrivalsOf(TRACES[name]()), { walker: true }).slice(600), firsts = new Set(holdsOf(frames).map(([i]) => i));
    if (name === 'poor') assert.ok(frames.some((f) => f.held && f.apart < 0), 'the clock was ahead of its target at a hold');
    // the first frame of a hold still moves, up to the end of the data
    for (let i = 1; i < frames.length; i++) if (!firsts.has(i)) assert.equal(Math.abs(frames[i].x - frames[i - 1].x) < 1.4 * FRAME / 1000 / 100, frames[i].held, `${name}: frame ${i}`);
  }
});

test('a recorded trace is read as it was written, and a still world\'s lines move its time on', () => {
  const { parts } = TRACES.stall(), lines = (l) => [{ world: 'made-up', via: 'local', period: 500_000, note: '' }, ...l].map((x) => JSON.stringify(x)).join('\n');
  const same = recorded(lines(parts));
  assert.deepEqual(same.parts, parts);
  assert.equal(measure(same, { runs: 1 }).heldFrames, measure(TRACES.stall(), { runs: 1 }).heldFrames);
  // the world still for its second half: the same times, told by the pointer
  const still = measure(recorded(lines(parts.map((p) => (p.n < 300 ? p : { ...p, n: null })))), { runs: 1 });
  assert.equal(still.heldFrames, measure(TRACES.stall(), { runs: 1 }).heldFrames);
});
