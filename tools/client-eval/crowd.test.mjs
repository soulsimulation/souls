import { test } from 'node:test';
import assert from 'node:assert/strict';
import { arrivals, areaOf, card, codeOf, cpuSpent, parseSs, splitTable, spreadOf, statOf, table, took } from './crowd.mjs';

test('arrivals: all at once, or evenly over the time given', () => {
  assert.deepEqual(arrivals(3, 'burst'), [0, 0, 0]);
  assert.deepEqual(arrivals(4, 'spread', 600_000), [0, 150_000, 300_000, 450_000]);
  assert.throws(() => arrivals(2, 'queue'));
});

test('an act that is going or done took; a refusal did not, and names its code', () => {
  assert.equal(took({ ok: true, phase: 'running' }), true);
  assert.equal(took({ ok: false, code: 'spot-none-free' }), false);
  assert.equal(codeOf({ ok: false, code: 'spot-none-free' }), 'spot-none-free');
  assert.equal(took({ ok: true, phase: 'refused', code: 'slot-taken' }), false);
});

test('the area is the outermost named place a find row names', () => {
  assert.equal(areaOf({ in: 'Hall, region-festival-meadow-big-top, land-festival-meadow-borders' }), 'land-festival-meadow-borders');
  assert.equal(areaOf({}), '?');
});

test('ss: bytes in and out per process, over each of its sockets', () => {
  const text = [
    '0 0 127.0.0.1:1 127.0.0.1:2 users:(("node",pid=11,fd=3))',
    '\t cubic bytes_sent:100 bytes_acked:100 bytes_received:900 segs_out:1',
    '0 0 127.0.0.1:3 127.0.0.1:4 users:(("node",pid=11,fd=4))',
    '\t cubic bytes_acked:10 bytes_received:20',
    '0 0 127.0.0.1:5 127.0.0.1:6 users:(("node",pid=12,fd=3))',
    '\t cubic bytes_received:5',
  ].join('\n');
  assert.deepEqual([...parseSs(text)], [[11, 1030], [12, 5]]);
});

test('the card: the last Soul\'s wait, refusals by step and code, and the table row', () => {
  const souls = [
    { k: 1, arrivedMs: 3000, seatedMs: 40_000, joinedMs: 90_000, seatArea: 'a', wanted: ['a'], refusals: [{ step: 'seat', code: 'spot-none-free' }], bytesPerMin: 1000, settledBytesPerMin: 100 },
    { k: 2, arrivedMs: 3000, seatedMs: null, joinedMs: 150_000, wanted: ['a', 'a'], refusals: [{ step: 'seat', code: 'spot-none-free' }, { step: 'join', code: 'none-open' }], bytesPerMin: 2000, settledBytesPerMin: 200 },
  ];
  const c = card(souls, { arrive: 'burst' });
  assert.equal(c.lastWaitMs, 150_000);
  assert.equal(c.placedInBar, 1);
  assert.deepEqual(c.refusals, { 'seat:spot-none-free': 2, 'join:none-open': 1 });
  assert.deepEqual(c.wantedByArea, { a: 3 });
  assert.match(table([c]), /\| 2 \| burst \| 1 \| 2 \| 1 \| 2 \| 1 of 2 \| 150 s \|/);
  assert.equal(card([{ k: 1, refusals: [], wanted: [] }]).lastWaitMs, null);
});

test('#7205: a process\'s CPU from /proc/<pid>/stat, its name and group; the CPU spent between two samples', () => {
  const line = '4242 (gatewayd) S 1 4200 4200 0 -1 4194560 100 0 0 0 250 50 30 20 20 0 8 0 100 1 1';
  assert.deepEqual(statOf(line), { comm: 'gatewayd', pgrp: 4200, s: 3, children: 0.5 });
  assert.equal(statOf('nonsense'), null);
  assert.deepEqual(cpuSpent({ worldd: 1, daemons: 2 }, { worldd: 4.5, daemons: 2 }), { worldd: 3.5, daemons: 0 });
  assert.equal(cpuSpent(null, { worldd: 1 }), null);
});

test('#7205: the wait in two and the seat refusals per Soul, in the card and the split table', () => {
  const souls = [
    { k: 1, arrivedMs: 2000, seatedMs: 12_000, refusals: [{ step: 'seat', code: 'place.none-free' }], wanted: [] },
    { k: 2, arrivedMs: 4000, seatedMs: 34_000, refusals: [], wanted: [] },
    { k: 3, refusals: [], wanted: [] },
  ];
  const c = card(souls, { arrive: 'burst', cpu: { arriving: { worldd: 10, gatewayd: 5, directoryd: 0, worldOther: 1, daemons: 40, driver: 3 } }, arriveS: 4 });
  assert.deepEqual(c.arriveMs, { p50: 4000, p90: 4000, max: 4000 });
  assert.deepEqual(c.toSeatMs, { p50: 30_000, p90: 30_000, max: 30_000 });
  assert.deepEqual(c.seatTakenPerSoul, { p50: 0, p90: 1, max: 1 });
  assert.deepEqual(spreadOf([null, 3, 1, 2]), { p50: 2, p90: 3, max: 3 });
  assert.match(splitTable([c]), /\| 3 burst r1 \| 4 \/ 4 \/ 4 \| 30 \/ 30 \/ 30 \| 0 \/ 1 \| 4 s: 16 \(worldd 10, gatewayd 5\) · 40 · 3 \|/);
});
