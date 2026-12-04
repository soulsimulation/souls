import assert from 'node:assert/strict';
import test from 'node:test';
import {setupParts} from './build-setup.mjs';
import {makePlan, PRESETS, V1_PRESETS} from './make-plan.mjs';

test('joined setup stages every part exactly once before participants join', () => {
  for (const preset of ['single_bay', 'two_bays', 'one_wall']) {
    const plan = makePlan(V1_PRESETS[preset] ?? PRESETS[preset]);
    const setup = setupParts(preset, 'fixture-ground');
    assert.deepEqual(setup.map(p => p.place).sort(), Object.keys(plan.slots).sort());
    assert.ok(setup.every(p => p.op.op === 'place' && p.op.in === 'fixture-ground'));
    for (const p of setup) assert.equal(p.op.kind, plan.slots[p.place].kinds[0]);
  }
});
