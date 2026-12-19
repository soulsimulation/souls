// #8087: the freeze yardstick (tools/smooth/holds.mjs) on the made-up traces `on-time` and `edge`, pinned so its numbers
// do not drift unseen. A change to the page's bridge, clock or hand-off that is meant to move them moves the pins with it.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { arrivalsOf, FRAME, holdsOf, measure, play } from '../../../tools/smooth/holds.mjs';
import { recorded, TRACES } from '../../../tools/smooth/traces.mjs';

const pins = (r) => ({ freezesPer10s: +r.freezesPer10s.toFixed(2), runsWithFreezes: r.runsWithFreezes, shorterPer10s: +r.shorterPer10s.toFixed(2), longestMs: Math.round(r.longestMs), heldFrames: r.heldFrames, latencyMs: Math.round(r.latencyMs) });

test('on-time: no frame is held; with the 200 ms timer alone (before #8088), one or two each second, three at its worst place', () => {
  assert.deepEqual(pins(measure(TRACES['on-time'](), { runs: 20, timerOnly: true })), { freezesPer10s: 0.5, runsWithFreezes: 1, shorterPer10s: 9, longestMs: 50, heldFrames: 8984, latencyMs: 1282 });
  assert.deepEqual(pins(measure(TRACES['on-time'](), { runs: 4 })), { freezesPer10s: 0, runsWithFreezes: 0, shorterPer10s: 0, longestMs: 0, heldFrames: 0, latencyMs: 1250 });
});

test('edge: parts learned of two or three at a time freeze the page at each', () => {
  assert.deepEqual(pins(measure(TRACES.edge(), { runs: 4 })), { freezesPer10s: 7.42, runsWithFreezes: 4, shorterPer10s: 1.3, longestMs: 300, heldFrames: 13956, latencyMs: 2012 });
  assert.deepEqual(pins(measure(TRACES.edge(), { runs: 4, timerOnly: true })), { freezesPer10s: 8.07, runsWithFreezes: 4, shorterPer10s: 0, longestMs: 383, heldFrames: 15693, latencyMs: 2093 });
});

test('a held frame is one the walker stands still in, and no other is', () => {
  const frames = play(arrivalsOf(TRACES.edge()), { walker: true }).slice(600), firsts = new Set(holdsOf(frames).map(([i]) => i));
  // the first frame of a hold still moves, up to the end of the data
  for (let i = 1; i < frames.length; i++) if (!firsts.has(i)) assert.equal(Math.abs(frames[i].x - frames[i - 1].x) < 1.4 * FRAME / 1000 / 100, frames[i].held, `frame ${i}`);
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
