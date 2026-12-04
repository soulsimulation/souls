import assert from 'node:assert/strict';
import test from 'node:test';
import {makePlan, PRESETS} from './make-plan.mjs';

const partial = { ...PRESETS.two_bays, stair: false, plywoodBays: [1] };

test('partial plywood retains every support but only bay one sheets', () => {
  const full = makePlan({...PRESETS.two_bays, stair: false});
  const plan = makePlan(partial);
  assert.equal(Object.keys(plan.slots).length, 23);
  assert.deepEqual(Object.keys(plan.slots).filter(n => n.startsWith('sheet_')), ['sheet_1_1', 'sheet_1_2']);
  for (const [name, slot] of Object.entries(full.slots)) {
    if (name.startsWith('sheet_2_')) continue;
    assert.deepEqual(plan.slots[name], slot, name);
    for (const joint of slot.joins ?? []) assert.ok(plan.slots[joint.to], `${name}: missing ${joint.to}`);
  }
});

test('partial plywood rejects ambiguous and nonexistent bay selections', () => {
  for (const plywoodBays of [null, '1', 1, [0], [3], [1.5], ['1'], [1, 1]])
    assert.throws(() => makePlan({...partial, plywoodBays}), /invalid-plywood-bays/);
  assert.throws(() => makePlan({...partial, plywood: false}), /conflicting-plywood-selection/);
});

test('empty plywood selection agrees with the existing open-joist plan', () => {
  const explicit = makePlan({...partial, plywoodBays: []});
  const open = makePlan({...PRESETS.two_bays, stair: false, plywood: false});
  assert.deepEqual(explicit, open);
});
