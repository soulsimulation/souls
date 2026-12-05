import assert from 'node:assert/strict';
import test from 'node:test';
import {createHash} from 'node:crypto';
import {readFileSync} from 'node:fs';
import {setupParts} from './build-setup.mjs';

test('the shipped upright matches the accepted one-holder native build revision', () => {
  const bytes = readFileSync(new URL('../../../content/kinds/construction/rack_upright_12ft.json', import.meta.url));
  assert.equal(createHash('sha256').update(bytes).digest('hex'), 'b17a77ca89067628eafe2e52739de7e0358aac2b307061aafb75386c7ab8c64b');
  const frame = JSON.parse(bytes);
  assert.equal(frame.state.hold_crew.default, 1);
  assert.equal(frame.state.raise_crew.default, 2);
  assert.equal(frame.state.carry_crew.default, 2);
});

const cases = [
  ['single_bay', 'deck_single', 13, '25b40358da65b4dfdf6399146e89ae2353ba07c4364900533e7a4f65f3443d1f'],
  ['two_bays', 'deck_row_2_no_stair', 25, 'e635511bd7d5eb7c8b9a8fe04153c7e26eabec19470a129b26b3609c9f92a677'],
  ['corridor', 'deck_corridor_3', 31, '0f90922312823fc28bbbbc0dc4cba176b115f261ac3a3aaaa7ace98921b28e53'],
  ['partial_deck', 'deck_partial_2', 23, 'ba6a995ea8b3e0ce97f9407b48b5c0003371efd677d8dbd6e92e2c6e64bb1fa1'],
];
for (const [preset, name, count, hash] of cases) test(`V1 ${preset} stages exactly the pinned ${count} places without a stair`, () => {
  const bytes = readFileSync(new URL(`../../../content/kinds/construction/${name}.json`, import.meta.url));
  assert.equal(createHash('sha256').update(bytes).digest('hex'), hash);
  const plan = JSON.parse(bytes);
  assert.equal(Object.keys(plan.slots).length, count);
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
