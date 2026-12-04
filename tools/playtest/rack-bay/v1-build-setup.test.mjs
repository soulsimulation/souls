import assert from 'node:assert/strict';
import test from 'node:test';
import {createHash} from 'node:crypto';
import {readFileSync} from 'node:fs';
import {setupParts} from './build-setup.mjs';

const cases = [
  ['single_bay', 'deck_single', 13, '9cceac3e9c9e7c8141741105f305374f6138f17b3d4804d20807e4707d54c62b'],
  ['two_bays', 'deck_row_2_no_stair', 25, 'e635511bd7d5eb7c8b9a8fe04153c7e26eabec19470a129b26b3609c9f92a677'],
  ['corridor', 'deck_corridor_3', 31, '0f90922312823fc28bbbbc0dc4cba176b115f261ac3a3aaaa7ace98921b28e53'],
  ['partial_deck', 'deck_partial_2', 23, 'ba6a995ea8b3e0ce97f9407b48b5c0003371efd677d8dbd6e92e2c6e64bb1fa1'],
];
for (const [preset, name, count, hash] of cases) test(`V1 ${preset} stages exactly the pinned ${count} places without a stair`, () => {
  const bytes = readFileSync(new URL(`../../../content/kinds/construction/${name}.json`, import.meta.url));
  assert.equal(createHash('sha256').update(bytes).digest('hex'), hash);
  const plan = JSON.parse(bytes);
  assert.equal(Object.keys(plan.slots).length, count);
  if (preset === 'corridor') {
    assert.throws(() => setupParts(preset, 'fixture-ground'), /V1 corridor staging unproved/);
    return;
  }
  const parts = setupParts(preset, 'fixture-ground');
  assert.equal(parts.length, count);
  assert.deepEqual(parts.map(p => p.place).sort(), Object.keys(plan.slots).sort());
  assert.equal(new Set(parts.map(p => p.place)).size, count);
  for (const {place, op} of parts) {
    assert.equal(op.op, 'place');
    assert.equal(op.in, 'fixture-ground');
    assert.equal(op.kind, plan.slots[place].kinds[0]);
    assert.notEqual(op.kind, 'mars:stair_flight');
  }
});

test('the first staged frame leaves the witnessed second-frame lying approach clear', () => {
  for (const preset of ['single_bay', 'two_bays', 'partial_deck', 'one_wall']) {
    const first = setupParts(preset, 'fixture-ground').find(p => p.place === 'frame_1');
    // The actual two-post captured frame ends 1829 mm north of its creator midpoint.
    // The selected second-frame lay begins 3658 mm south of its target foot.
    const plan = preset === 'one_wall'
      ? JSON.parse(readFileSync(new URL('../../../content/kinds/construction/deck_wall.json', import.meta.url)))
      : JSON.parse(readFileSync(new URL(`../../../content/kinds/construction/${cases.find(c => c[0] === preset)[1]}.json`, import.meta.url)));
    const targetFootZ = 8500 + plan.slots.frame_2.at_mm[2];
    const stagedNorthZ = Math.round(first.op.at[2] * 1000) + 1829;
    assert.ok(stagedNorthZ < targetFootZ - 3658, `${preset}: actual staged posts cross the required lay`);
  }
});
