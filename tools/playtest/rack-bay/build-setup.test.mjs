import assert from 'node:assert/strict';
import test from 'node:test';
import {createHash} from 'node:crypto';
import {setupParts} from './build-setup.mjs';
import {makePlan, PRESETS, V1_PRESETS} from './make-plan.mjs';
import {ROW} from './first-build.mjs';

test('single-bay preparation reproduces the preserved twelve-place-progress candidate bytes', () => {
  const bytes = JSON.stringify(setupParts('single_bay', 'fixture-ground'));
  assert.equal(createHash('sha256').update(bytes).digest('hex'),
    '8795fa4c277867dcd28ab4459cc43887f21fbbf5a360347f5e066ee8837aeba6');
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

test('single bay authors both formerly western beam piles east before joining', () => {
  const parts = setupParts('single_bay', 'fixture-ground');
  for (const [place, x] of [['beam_1_low_l', 3.1], ['beam_1_high_l', 4.2]]) {
    const part = parts.find(p => p.place === place);
    assert.deepEqual(part.op.at, [ROW[0] + x, 0, ROW[1]], place);
  }
});

test('the single-bay preparation change leaves every other preset byte intact', () => {
  const retained = {
    two_bays: 'eb911e74bfab0d3c6ec093d5fe0665cf4371723ba1d093314f3f2b4c70d98f54',
    partial_deck: '0288734796f5113b10dc695209b81c6713f4b2cbdec3af163e1bf9b6172a2f8a',
    corridor: '4677703b978c904c3252f5136d7f6577c24cf3cb942dfa9d287def7c61a3d533',
    one_wall: '8f20bdfd4990e0f947f27db1ba0815392a42a6e2c094be5cafed4d97fabc88ad',
  };
  for (const [preset, hash] of Object.entries(retained)) {
    assert.equal(createHash('sha256').update(JSON.stringify(setupParts(preset, 'fixture-ground'))).digest('hex'), hash, preset);
  }
});
