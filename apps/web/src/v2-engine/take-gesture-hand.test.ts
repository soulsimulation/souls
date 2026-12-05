// #6028: the page draws a one-hand gesture on the arm the world's record names (`limbs`), as a point already is. A take
// whose records name no hand is the take it always was.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { sampleTake } from '../../../../mars/viewer/engine/take/replay.ts';
import type { Take } from '../../../../mars/viewer/engine/take/types.ts';
import { ONE_HAND_GESTURES, activityFrame, onRecordedHand } from '../../../../mars/viewer/app/engine-view/activity-poses.ts';
import { GESTURES, HAND_RETURN, gestureFrom, gestureHandAt } from './take-gestures.ts';
import { chunkOf, TICK_US, type Body } from './takes.ts';

const FROM = 2000, t0 = FROM * TICK_US, frame = { rulesVersion: 'test/1', datetime: null };
const wave = (limbs?: string[], start = t0 + 200_000) => gestureFrom({ name: 'souls:wave@1', start, ends: [start + 1_500_000], ...(limbs ? { limbs } : {}) })!;
const body = (gestures: Body['gestures']): Body => ({ entity: 'v2_a', soul: 's-a', name: 'Ada', heading: 0, samples: [{ at: t0 - 1_000_000, p: [0, 0, 0] }], gestures });
const takeOf = (gestures: Body['gestures']) => chunkOf([body(gestures)], FROM, frame).take as unknown as Take;

test('a one-hand gesture keeps the hand its record names; two hands or none name none', () => {
  assert.equal(wave(['souls:hand-left']).hand, 'left');
  assert.equal(wave(['souls:hand-right']).hand, 'right');
  assert.equal(wave(['souls:hand-left', 'souls:hand-right']).hand, undefined);
  assert.equal(wave().hand, undefined);
  assert.equal(gestureFrom({ name: 'souls:touch@1', start: t0, ends: [t0 + 900_000], limbs: ['souls:hand-left'] })!.hand, 'left');
});

test('the recorded hand names the arm while the gesture plays and returns, and the newest gesture decides', () => {
  const left = wave(['souls:hand-left']), end = left.end;
  assert.equal(gestureHandAt([left], left.start - 1), null, 'before it');
  assert.equal(gestureHandAt([left], left.start), 'left');
  assert.equal(gestureHandAt([left], end + HAND_RETURN - 1), 'left', 'while the arm comes back');
  assert.equal(gestureHandAt([left], end + HAND_RETURN), null, 'after its return');
  assert.equal(gestureHandAt([wave(['souls:hand-right'])], t0 + 500_000), 'right');
  assert.equal(gestureHandAt([wave()], t0 + 500_000), null, 'no hand named: as before');
  assert.equal(gestureHandAt([wave(['souls:hand-left', 'souls:hand-right'])], t0 + 500_000), null, 'two hands: as before');
  const next = wave(['souls:hand-right'], end + 100_000);
  assert.equal(gestureHandAt([left, next], end + 200_000), 'right', 'a newer right-hand wave is drawn on the right');
});

test('a take names the recorded hand while a one-hand wave plays and returns; one whose records name none is as it was', () => {
  const left = takeOf([wave(['souls:hand-left'])]);
  const at = (s: number) => sampleTake(left, s).entities.v2_a;
  assert.equal(at(0.1).state.gestureHand ?? null, null);
  assert.equal(at(0.5).activity, 'wave');
  assert.equal(at(0.5).state.gestureHand, 'left');
  assert.equal(at(1.9).state.gestureHand, 'left', 'the wave lowers on the same arm');
  assert.deepEqual(left.changes.filter((c) => c[2] === 'gestureHand').map((c) => c[3]), ['left']);
  const right = takeOf([wave(['souls:hand-right'])]);
  assert.equal(sampleTake(right, 0.5).entities.v2_a.state.gestureHand, 'right');
  // Records naming no hand give the take with no new field, change for change the take of the same wave named right
  // but for that field.
  const old = takeOf([wave()]);
  assert.ok(!old.changes.some((c) => c[2] === 'gestureHand'));
  assert.deepEqual({ ...right, changes: right.changes.filter((c) => c[2] !== 'gestureHand') }, old);
});

test('each one-hand gesture recorded on the left is posed on the left arm; on the right, or two-handed, as before', () => {
  for (const activity of ONE_HAND_GESTURES) {
    const f = activityFrame(activity, 'idle', 1.2, 'v2_a', { since: 0.6 })!;
    assert.ok(f.hands && !f.hands[0] && f.hands[1], `${activity} is posed on one arm`);
    const moved = onRecordedHand(f, 'left')!;
    assert.deepEqual(moved.hands, [f.hands![1], null], `${activity}: the right arm's goal on the left arm`);
    if (f.handW) assert.deepEqual(moved.handW, [f.handW[1], f.handW[0]]);
    if (f.curl) assert.deepEqual(moved.curl, [f.curl[1], f.curl[0]]);
    assert.equal(onRecordedHand(f, 'right'), f, `${activity} on the right: the same frame`);
    assert.equal(onRecordedHand(f, undefined), f, `${activity} with no hand named: the same frame`);
  }
  const clap = activityFrame('clap', 'idle', 1.2, 'v2_a', { since: 0.6 });
  assert.equal(onRecordedHand(clap, 'left'), clap, 'a two-hand pose is not moved');
  assert.equal(onRecordedHand(null, 'left'), null);
});

test('every gesture the page draws on one arm follows the recorded hand (the point by its own aim)', () => {
  for (const activity of new Set(Object.values(GESTURES))) {
    const f = activityFrame(activity, 'idle', 1.2, 'v2_a', { since: 0.6 });
    const oneArm = !!f?.hands && !f.hands[0] && !!f.hands[1];
    assert.equal(oneArm, ONE_HAND_GESTURES.has(activity) || activity === 'point', `${activity}: one arm ${oneArm}`);
  }
});
