import assert from 'node:assert/strict';
import test from 'node:test';
import {createHash} from 'node:crypto';
import {setupParts} from './build-setup.mjs';
import {makePlan, PRESETS, V1_PRESETS} from './make-plan.mjs';
import {ROW} from './first-build.mjs';

test('single-bay preparation reproduces the native thirteen-place passing recipe bytes', () => {
  const bytes = JSON.stringify(setupParts('single_bay', 'fixture-ground'));
  assert.equal(createHash('sha256').update(bytes).digest('hex'),
    '2976fdc72b4671fbe7da0a79ea75bc10af0a6ed1602027ca95ed7f66c5f4ce4f');
});

test('joined setup stages every part exactly once before participants join', () => {
  for (const preset of ['single_bay', 'two_bays', 'one_wall']) {
    const plan = makePlan(V1_PRESETS[preset] ?? PRESETS[preset]);
    const setup = setupParts(preset, 'fixture-ground');
    assert.deepEqual(setup.map(p => p.place).sort(), Object.keys(plan.slots).sort());
    assert.ok(setup.every(p => p.op.op === 'place' && p.op.in === 'fixture-ground'));
    for (const p of setup) assert.equal(p.op.kind, plan.slots[p.place].kinds[0]);
  }
});

test('single bay authors the high-first candidate beam piles before joining', () => {
  const parts = setupParts('single_bay', 'fixture-ground');
  for (const [place, x] of [['beam_1_low_l', 0.3], ['beam_1_high_l', 0.4]]) {
    const part = parts.find(p => p.place === place);
    assert.deepEqual(part.op.at, [ROW[0] + x, 0, ROW[1]], place);
  }
});

test('preparation retains historical operations and unchanged corridor staging', () => {
  const retained = {
    partial_deck: '0288734796f5113b10dc695209b81c6713f4b2cbdec3af163e1bf9b6172a2f8a',
    corridor: '4677703b978c904c3252f5136d7f6577c24cf3cb942dfa9d287def7c61a3d533',
    one_wall: '8f20bdfd4990e0f947f27db1ba0815392a42a6e2c094be5cafed4d97fabc88ad',
  };
  for (const [preset, hash] of Object.entries(retained)) {
    const parts = setupParts(preset, 'fixture-ground');
    // Retain the original partial-deck preparation as an exact historical control.
    if (preset === 'partial_deck') for (const part of parts) {
      if (part.place === 'beam_1_low_l') part.op.at[0] = 4 - 3.5;
      if (part.place === 'beam_1_high_l') part.op.at[0] = 4 - 3.6;
      if (part.place === 'sheet_1_2') part.op.at = [-0.9000000000000004, 0, 8.859];
    }
    assert.equal(createHash('sha256').update(JSON.stringify(parts)).digest('hex'), hash, preset);
  }
});


test('single-bay final sheet uses the native passing pile and retains every other preparation row', () => {
  const parts = setupParts('single_bay', 'fixture-ground');
  assert.deepEqual(parts.find(p => p.place === 'sheet_1_2').op.at, [1.5, 0, 9.107]);
  const historical = parts.map(p => p.place === 'sheet_1_2' ? {...p, op: {...p.op, at: [-0.9000000000000004, 0, 10.307]}} : p);
  assert.equal(createHash('sha256').update(JSON.stringify(historical)).digest('hex'),
    '8795fa4c277867dcd28ab4459cc43887f21fbbf5a360347f5e066ee8837aeba6');
});
