import assert from 'node:assert/strict';
import { test } from 'node:test';
import { HOPS, hops, table } from './time-to-live.mjs';

// one software-drawn cold load of Eden on soul.game (#7958), as time-to-live.mjs reads it
const load = { nav: { ttfb: 182, dcl: 192 }, live: 48791, marks: { 'stream-claimed': 1088, 'snapshot-received': 1092, 'stream-first-take': 4343,
  'initial-downloading': 4698, 'initial-preparing': 4761, 'entity-built': 5859, 'initial-first-frame': 6306, 'first-live-frame': 27585, 'card-done': 27877 } };

test('the hops of a load add up to its time to Live, each from the latest mark before it', () => {
  const h = hops(load);
  assert.equal(h.length, HOPS.length);
  assert.equal(h.reduce((a, b) => a + b, 0), load.live);
  assert.deepEqual(h, [192, 896, 3255, 1516, 447, 21279, 292, 20914]);
});

test('a missing mark is no hop, and the next hop runs from the mark before it', () => {
  const h = hops({ ...load, marks: { ...load.marks, 'card-done': undefined } });
  assert.equal(h[6], null);
  assert.equal(h[7], load.live - load.marks['first-live-frame']);
});

test('the table gives each hop\'s median and a load never Live as over the limit', () => {
  const t = table([['software cold', [load, { ...load, live: 30000 }, { ...load, live: null }]]]);
  assert.match(t, /\| first frame drawn \(waits on links\) \| 21\.3 \|/);
  assert.match(t, /\*\*48\.8\*\* \(48\.8, 30\.0, >120\)/);
});
