import assert from 'node:assert/strict';
import { test } from 'node:test';
import { cbor, checkMarks, EVENT_MARKS, HOPS, MARKS, nodeKey, partMoves, readPointer, splitOf, summarise, table, unpack } from './intent.mjs';

const marks = (o = 0) => ({ t0: 1000 + o, line: 2100 + o, act: 2500 + o, send: 2560 + o, accepted: 2620 + o, part: 2900 + o, pixel: 4300 + o });
const event = (o = 0, wait = 0) => ({ marks: { t0: 9000 + o, line: 9400 + o + wait, turn: 9420 + o + wait } });

test('the split sums to the total, within 5 ms (A3)', () => {
  for (const o of [0, 7, 1333]) {
    const { total, split } = splitOf(marks(o));
    assert.deepEqual(Object.keys(split), HOPS);
    assert.ok(Math.abs(Object.values(split).reduce((a, b) => a + b, 0) - total) <= 5);
  }
  const r = summarise({ message: [0, 50, 900].map((o) => ({ marks: { ...marks(), pixel: marks().pixel + o }, bytes: 100 })), event: [event()], stepMs: 5000 });
  assert.equal(r.messageToPixelMs.p50, 3350);
  assert.equal(Object.values(r.messageToPixelMs.split).reduce((a, b) => a + b, 0), r.messageToPixelMs.p50);
});

test('a run with a mark missing fails by name (A2)', () => {
  const { part: _part, ...rest } = marks();
  assert.deepEqual(checkMarks(rest), { ok: false, missing: ['part'], disorder: [] });
  assert.deepEqual(checkMarks({ ...marks(), pixel: 2000 }).disorder, ['pixel before part']);
  const r = summarise({ message: [{ marks: marks(), bytes: 1 }, { marks: rest, bytes: 1 }], event: [event(), { marks: { t0: 1, line: null, turn: 3 } }], stepMs: 5000 });
  assert.deepEqual(r.failures.map((f) => [f.run, f.measure, f.missing]), [[2, 'messageToPixel', ['part']], [2, 'eventToTurn', ['line']]]);
  assert.match(table(r), /FAILED run 2 messageToPixel: no part/);
  assert.deepEqual(MARKS, ['t0', 'line', 'send', 'accepted', 'part', 'pixel']);
  assert.deepEqual(EVENT_MARKS, ['t0', 'line', 'turn']);
});

test('the result is speed/1, with the budget\'s wait apart and model time as steps × step', () => {
  const r = summarise({ message: [{ marks: marks(), bytes: 2400 }], event: [event(0), event(100, 30), event(200, 10)], lags: [900, 1200, 1100], stepMs: 4000, commit: 'abc', date: '2026-12-07', machine: { cores: 8, load: 1 } });
  for (const k of ['schema', 'commit', 'date', 'runs', 'stepMs', 'messageToPixelMs', 'commandsPerIntent', 'bytesPerIntent', 'eventToTurnMs', 'liveLagMs', 'machine']) assert.ok(k in r, k);
  assert.equal(r.schema, 'speed/1');
  assert.equal(r.commandsPerIntent, 3);
  assert.equal(r.modelMsPerIntent, 12000);
  assert.equal(r.eventToTurnMs.budgetWaitMs, 30);
  assert.equal(r.eventToTurnMs.p50, 430);
  assert.deepEqual([r.liveLagMs.p50, r.liveLagMs.max], [1100, 1200]);
  assert.doesNotMatch(JSON.stringify(r), /127\.0\.0\.1|localhost|\/Users\/|\/home\//);
});

test('a part moves a body by its own motion sample, read through the LZ and CBOR of the stream', () => {
  // CBOR by hand: {6: <packed T6 part>}; T6 part {1: h'', 2: [entry]}; entry {6: [h'ab', 3], 7: [{1: 7}]}
  const entry = (counter, change) => Buffer.from([0xa2, 0x06, 0x82, 0x41, 0xab, counter, 0x07, 0x81, 0xa1, 0x01, change]);
  const t6 = (e) => Buffer.concat([Buffer.from([0xa2, 0x01, 0x40, 0x02, 0x81]), e]);
  const packedOf = (raw) => Buffer.concat([Buffer.from([raw.length, raw.length]), raw, Buffer.from([0])]); // all literals
  const partOf = (raw) => { const p = packedOf(raw); return Buffer.concat([Buffer.from([0xa1, 0x06, 0x40 + p.length]), p]); };
  assert.deepEqual(unpack(packedOf(Buffer.from('abc'))), Buffer.from('abc'));
  assert.deepEqual(unpack(Buffer.from([7, 3, 0x61, 0x62, 0x63, 1, 3, 0, 0])), Buffer.from('abcabca')); // a match of 4 at offset 3
  assert.throws(() => unpack(Buffer.from([7, 3, 0x61, 0x62, 0x63, 1, 9, 0, 0])), /outside/);
  assert.equal(nodeKey([Buffer.from([0xab]), 3]), 'ab-3');
  assert.equal(partMoves(partOf(t6(entry(3, 7))), 'ab-3'), true);
  assert.equal(partMoves(partOf(t6(entry(3, 4))), 'ab-3'), false); // a field set is not a move
  assert.equal(partMoves(partOf(t6(entry(4, 7))), 'ab-3'), false); // another node's sample
});

test('the pointer is read by the local reader: newest, anchor and generation', () => {
  // {1: 7, 5: 1000, 6: 2000, 8: h'0aff'}
  const p = readPointer(Buffer.from([0xa4, 0x01, 0x07, 0x05, 0x19, 0x03, 0xe8, 0x06, 0x19, 0x07, 0xd0, 0x08, 0x42, 0x0a, 0xff]));
  assert.deepEqual([p.newest, p.anchorWorld, p.anchorWallMs, p.generation], [7, 1000, 2000, '0aff']);
  assert.deepEqual([cbor(Buffer.from([0xf5])), cbor(Buffer.from([0x20]))], [true, -1]);
});
