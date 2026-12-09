// #5624: the take gives each body its newest one-off gesture (`gestureSpan`), so the page draws a bow's or a point's age
// and its return from the record and the clock only, the same after a jump in time as played through.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { sampleTake } from '../../../../mars/viewer/engine/take/replay.ts';
import type { Take } from '../../../../mars/viewer/engine/take/types.ts';
import { GESTURE_RETURN } from '../../../../mars/viewer/app/engine-view/activity-poses.ts';
import { cut, gestureFrom } from './take-gestures.ts';
import { GESTURE_SPAN_TAIL, TICK_US, chunkOf, gestureSpanRec, type Body } from './takes.ts';

const FROM = 2000, t0 = FROM * TICK_US, frame = { rulesVersion: 'test/1', datetime: null };
const move = (name: string, start: number, long = 1_150_000) => gestureFrom({ name, start, ends: [start + long] })!;
const body = (gestures: Body['gestures']): Body => ({ entity: 'v2_a', soul: 's-a', name: 'Ada', heading: 0, samples: [{ at: t0 - 1_000_000, p: [0, 0, 0] }], gestures });

test('the span is the newest one-off gesture, from its start until its return is over', () => {
  assert.equal(GESTURE_SPAN_TAIL, GESTURE_RETURN * 1e6, 'kept for exactly the page\'s return');
  const bow = move('souls:bow@1', t0 + 200_000);
  assert.equal(gestureSpanRec([bow], bow.start - 1), null, 'before it');
  assert.deepEqual(gestureSpanRec([bow], bow.start), { activity: 'bow', start: bow.start, end: bow.end });
  assert.deepEqual(gestureSpanRec([bow], bow.end + GESTURE_SPAN_TAIL - 1), { activity: 'bow', start: bow.start, end: bow.end }, 'while it returns');
  assert.equal(gestureSpanRec([bow], bow.end + GESTURE_SPAN_TAIL), null, 'after its return');
  const cutBow = move('souls:bow@1', t0 + 200_000);
  cut([cutBow], t0 + 800_000);
  assert.equal(gestureSpanRec([cutBow], t0 + 900_000)?.end, t0 + 800_000, 'an interrupted gesture ends where it was cut');
  const point = move('souls:point@1', bow.end + 100_000);
  assert.equal(gestureSpanRec([bow, point], point.start + 1)?.activity, 'point', 'the newest decides');
});

test('every take window restates the span, so a page that jumps into it has the gesture\'s start', () => {
  const bow = move('souls:bow@1', t0 + 200_000);
  const first = chunkOf([body([bow])], FROM, frame).take as unknown as Take, next = chunkOf([body([bow])], FROM + 10, frame).take as unknown as Take;
  const spans = (c: Take) => c.changes.filter((x) => x[2] === 'gestureSpan');
  assert.deepEqual(spans(first).map((x) => [x[0], x[3]]), [[4, { activity: 'bow', start: bow.start, end: bow.end }]]);
  assert.deepEqual(spans(next)[0], [0, 'v2_a', 'gestureSpan', { activity: 'bow', start: bow.start, end: bow.end }], 'restated at a window begun inside it');
  assert.deepEqual(sampleTake(next, 0.2).entities.v2_a.state.gestureSpan, { activity: 'bow', start: bow.start, end: bow.end });
});
