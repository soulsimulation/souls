import assert from 'node:assert/strict';
import test from 'node:test';
import { LINK_NOTES, linkNote, linkPlace, linkTimeVerdict, onLinkNote, pointPose, sayLinkNote } from './place-link.ts';
import { TICK_US } from './v2-engine/takes.ts';

test('L1: ?at=<x>,<z> names a point, ?place= a place; ?at= with &eye= stays the shot camera', () => {
  assert.deepEqual(linkPlace('?at=12.5,-40'), { at: [12.5, -40] });
  assert.deepEqual(linkPlace('?at=1,2,3'), { at: [1, 3] });
  assert.deepEqual(linkPlace('?place=p_square'), { place: 'p_square' });
  assert.equal(linkPlace('?at=1,2,3&eye=4,5,6'), null);
  assert.equal(linkPlace(''), null);
  // L3: a point the page cannot read is a bad link, said once
  for (const s of ['?at=', '?at=abc', '?at=1', '?at=1,,2', '?at=1,2,3,4']) assert.deepEqual(linkPlace(s), { bad: LINK_NOTES.offMap }, s);
  assert.deepEqual(linkPlace('?place=%20'), { bad: LINK_NOTES.unknownPlace });
});

test('L1/L3: the camera looks at a point on the map from above and behind; off the map, no pose', () => {
  const pose = pointPose(10, -20, 3, 400)!;
  assert.deepEqual(pose.target, [10, 3, -20]);
  assert.ok(pose.eye[1] > 3 && pose.eye[2] > -20);
  assert.equal(pointPose(201, 0, 0, 400), null);
  assert.equal(pointPose(0, -1e6, 0, 400), null);
  assert.deepEqual(pointPose(5, 5, null, null)!.target, [5, 0, 5]);
});

test('L2/L3: a time is sought where it is kept; one not kept or not reached opens live', () => {
  const hour = 3600e6 / TICK_US, now = 100 * hour;
  // an old world keeps its last hour
  assert.equal(linkTimeVerdict(now - hour / 2, now, 0, false, hour), 'seek');
  assert.equal(linkTimeVerdict(now - 2 * hour, now, 0, false, hour), 'unavailable');
  assert.equal(linkTimeVerdict(now + hour, now, 0, false, hour), 'future');
  // a moved world keeps everything; a real-time world's future is past the wall clock
  const wallUs = Date.UTC(2026, 11, 2) * 1000, wallTick = wallUs / TICK_US;
  assert.equal(linkTimeVerdict(wallTick - 1000 * hour, wallTick - hour, wallUs, true, 0), 'seek');
  assert.equal(linkTimeVerdict(wallTick - 10, wallTick - hour, wallUs, true, 0), 'seek');
  assert.equal(linkTimeVerdict(wallTick + hour, wallTick, wallUs, true, 0), 'future');
});

test('L2/L3: each note is said once', () => {
  const heard: (string | null)[] = [];
  const off = onLinkNote((n) => heard.push(n));
  sayLinkNote(LINK_NOTES.future); sayLinkNote(LINK_NOTES.future);
  off();
  assert.deepEqual(heard, [LINK_NOTES.future]);
  assert.equal(linkNote(), LINK_NOTES.future);
});
