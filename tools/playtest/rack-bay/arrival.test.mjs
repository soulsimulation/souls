import assert from 'node:assert/strict';
import test from 'node:test';
import {libraryKinds} from '../../entry/plan.mjs';
import {checkArrival} from './check-plan.mjs';

test('an isolated clear put pocket has no incoming loaded-crew path', () => {
  const entry = libraryKinds().get('mars:two_by_four');
  const slot = {at_mm: [0, 0, 0], kinds: [entry.kind]};
  const walls = [
    [-5000, 0, -5000, -4500, 4000, 5000],
    [4500, 0, -5000, 5000, 4000, 5000],
    [-5000, 0, -5000, 5000, 4000, -4500],
    [-5000, 0, 4500, 5000, 4000, 5000],
  ];
  assert.equal(checkArrival(entry, slot, []).ok, true);
  const result = checkArrival(entry, slot, walls);
  assert.equal(result.ok, false);
  assert.equal(result.reason, 'carry.arrival-unproven');
  assert.equal(result.localArrivalClear, true);
});
