import test from 'node:test';
import assert from 'node:assert/strict';
import {rootFootLift} from './ground-foot-fit.ts';

test('a foot below the world height rises to it; a swing foot above it stays', () => {
  assert.ok(Math.abs(rootFootLift(.374, .36) - .017) < 1e-9);
  assert.equal(rootFootLift(.374, .42), 0);
});
test('the lift is bounded and broken numbers lift nothing', () => {
  assert.equal(rootFootLift(0, -.1), .08);
  assert.equal(rootFootLift(0, Infinity), 0);
  assert.equal(rootFootLift(NaN, 0), 0);
});
test('no page ground is read: the world height alone is the support', () => {
  assert.equal(rootFootLift.length, 2);
});
