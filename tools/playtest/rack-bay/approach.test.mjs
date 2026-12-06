import assert from 'node:assert/strict';
import test from 'node:test';
import {libraryKinds} from '../../entry/plan.mjs';
import {checkApproach} from './check-plan.mjs';

const frame = () => structuredClone(libraryKinds().get('mars:rack_upright_12ft'));

test('reverse lay is achievable by ordinary carry resting and a permitted upright half turn', () => {
  const result = checkApproach(frame(), {at_mm: [0, 0, 0], approach_mdeg: 180000});
  assert.equal(result.ok, true, JSON.stringify(result));
  assert.equal(result.restingCompatible, true);
  assert.equal(result.uprightMatchesApproach, true);
  assert.ok(result.top[2] > 0);
});

test('reverse approach composes with the authored slot yaw', () => {
  const slot = {at_mm: [0, 0, 0], turn_mdeg: 90000, approach_mdeg: 180000};
  const result = checkApproach(frame(), slot);
  assert.equal(result.ok, true, JSON.stringify(result));
  assert.equal(result.restingCompatible, true);
  assert.equal(result.uprightMatchesApproach, true);
  assert.ok(result.top[0] > 0);
  assert.ok(Math.abs(result.top[2]) <= 1);
  assert.equal(slot.turn_mdeg, 90000);
});

test('reverse approach refuses a part without front-back symmetry', () => {
  const entry = frame();
  entry.state.symmetry.default = 'none';
  const result = checkApproach(entry, {at_mm: [0, 0, 0], approach_mdeg: 180000});
  assert.equal(result.ok, false);
  assert.equal(result.reason, 'raise.not-at-slot');
});
