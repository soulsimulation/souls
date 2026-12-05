import assert from 'node:assert/strict';
import test from 'node:test';
import {createHash} from 'node:crypto';
import {readFileSync} from 'node:fs';
import {setupParts} from './build-setup.mjs';

test('timber shade reuses the served shade staging with five loose original materials', () => {
  const parts = setupParts('timber_shade', 'fixture-ground');
  assert.deepEqual(parts, [
    {place: 'bent_a', op: {op: 'place', name: 1, kind: 'mars:timber_bent', in: 'fixture-ground', at: [4, 0, 7], title: 'bent a'}},
    {place: 'bent_b', op: {op: 'place', name: 2, kind: 'mars:timber_bent', in: 'fixture-ground', at: [4, 0, 10], title: 'bent b'}},
    {place: 'rail_l', op: {op: 'place', name: 3, kind: 'mars:timber_rail', in: 'fixture-ground', at: [2.65, 0, 8.5], title: 'rail l'}},
    {place: 'rail_r', op: {op: 'place', name: 4, kind: 'mars:timber_rail', in: 'fixture-ground', at: [5.35, 0, 8.5], title: 'rail r'}},
    {place: 'cloth', op: {op: 'place', name: 5, kind: 'mars:shade_cloth', in: 'fixture-ground', at: [4, 0, 8.5], title: 'cloth'}},
  ]);
});

test('shade site and all three shade material entries retain their accepted bytes', () => {
  for (const [name, hash] of Object.entries({
    shade_site: '5d368feb191e19a2b569f59a8b347929bdc986cd9ce611fd1ca75843fd536525',
    timber_bent: 'e6877e7456cc4f8c2e48b3a21f39dd049468db400e6da529c92d1e9ddeb642c7',
    timber_rail: '6757924e9fda7fdde05191c43067cd8038025e210406fadbc996638183a97003',
    shade_cloth: '06544740b59eda613be222087c2c354ca34edcfcce6388a7cea92a23ee12163c',
  })) {
    const bytes = readFileSync(new URL(`../../../content/kinds/carpentry/${name}.json`, import.meta.url));
    assert.equal(createHash('sha256').update(bytes).digest('hex'), hash, name);
  }
});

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
  ['two_bays', 'deck_row_2_no_stair', 25, 'cec783201cb0c456a224fbb80c3ddc13a011b90219366ea63afb44e42feb2deb'],
  ['corridor', 'deck_corridor_3', 31, '2d64a3220183f10219b6f45b3f1b791d3d9bdd3209863083466623662879bd95'],
  ['partial_deck', 'deck_partial_2', 23, '4216d0682954ea58ad036a1bc9add7a325dbf2597f08e7869ce9c87d9e9acb65'],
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
