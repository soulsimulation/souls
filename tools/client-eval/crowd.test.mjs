import { test } from 'node:test';
import assert from 'node:assert/strict';
import { arrivals, areaOf, card, codeOf, parseSs, table, took } from './crowd.mjs';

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
