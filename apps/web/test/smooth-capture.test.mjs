// #8085: what the arrival capture (tools/smooth/capture.mjs) makes of the frames it recorded, on made-up frames whose
// arrivals and freezes are known. The browser half is not run here.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { arrivalsOf, holdsOf, hopOf, numbers, partTimes, traceOf } from '../../../tools/smooth/capture.mjs';
import { recorded } from '../../../tools/smooth/traces.mjs';

const PERIOD = 500_000, FRAME = 20;
/** 60 s of frames at 50 a second. Every `every` ms the world time reached moves on by as much; `still` by quiet time.
 *  The clock is held for the last 100 ms before each. */
function run({ every, still }) {
  const frames = [];
  for (let t = 0; t <= 60_000; t += FRAME) {
    const k = Math.floor(t / every), held = t % every >= every - 100, newest = (k + 1) * every / 50, tick = held ? newest : newest - 2 - (every - 100 - t % every) / 50;
    frames.push([t, tick, held ? newest + 1 : tick, newest, still ? 0 : k * every / 500, k * every * 1000, newest]);
  }
  return { world: 'made-up', via: 'local', period: PERIOD, playDelay: 12, began: '2026-01-01T00:00:00.000Z', renderer: 'made-up', anchor: { world: 0, wallMs: 0 }, wall0: 0, load: [0, 0], souls: 0, walking: 0, requests: [], frames };
}

test('parts that come two at a time are two arrivals at one time, and half the gaps are the long one', () => {
  const r = run({ every: 1000, still: false }), list = arrivalsOf(r.frames, PERIOD);
  assert.deepEqual(list.slice(0, 2), [{ t: 1000, n: 1, from: 0, to: 500_000 }, { t: 1000, n: 2, from: 500_000, to: 1_000_000 }]);
  const n = numbers(r);
  assert.ok(Math.abs(n.over900 - 0.5) < 0.02, `${n.over900}`);
  assert.equal(n.partsOver900, n.over900);
});

test('a still world has one arrival a step; counted by half seconds it is the moving world', () => {
  const still = run({ every: 1000, still: true }), list = arrivalsOf(still.frames, PERIOD), n = numbers(still);
  assert.deepEqual(list[0], { t: 1000, n: null, from: 0, to: 1_000_000 });
  assert.equal(n.over900, 1);
  assert.equal(n.partsOver900, numbers(run({ every: 1000, still: false })).over900);
  assert.deepEqual(partTimes(list.slice(0, 1), PERIOD), [1000, 1000]);
});

test('on time: no gap over 0.9 s; each hold is counted with its length', () => {
  const r = run({ every: 500, still: false }), n = numbers(r);
  assert.equal(n.over900, 0);
  assert.equal(n.freezeMs.p50, 100);
  assert.equal(holdsOf(r.frames).length, 120);
});

test('a freeze is put down to the hand-off, the edge, the world or the reader', () => {
  const reads = [{ cache: 'HIT', old: true }, { cache: 'EXPIRED', old: false }];
  assert.equal(hopOf({ ms: 100, handoff: 80, reads }), 'hand-off');
  assert.equal(hopOf({ ms: 400, handoff: 80, reads }), 'edge');
  assert.equal(hopOf({ ms: 400, handoff: 80, reads: [{ cache: '-', old: true }] }), 'world');
  assert.equal(hopOf({ ms: 400, handoff: 80, reads: [] }), 'reader');
});

test('the trace it writes is one the yardstick reads', () => {
  const r = run({ every: 500, still: false }), back = recorded(traceOf(r));
  assert.equal(back.head.via, 'local');
  assert.deepEqual(back.parts, arrivalsOf(r.frames, PERIOD));
});
