import assert from 'node:assert/strict';
import test from 'node:test';
import {createHash} from 'node:crypto';
import {mkdtempSync, mkdirSync, readFileSync, writeFileSync, rmSync, existsSync} from 'node:fs';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {v1BuildPlan, seedV1BuildPlan} from './v1-build-plan.mjs';
import {setupParts} from './build-setup.mjs';

test('single-bay selection pins the draft high-first revision', () => {
  const selection = v1BuildPlan('single_bay');
  assert.equal(selection.pin.sha256, '25b40358da65b4dfdf6399146e89ae2353ba07c4364900533e7a4f65f3443d1f');
  assert.equal(selection.file, 'content/kinds/construction/deck_single.json');
});

test('timber shade selects a genuine five-place non-rack plan with the ordinary build child', () => {
  const selected = v1BuildPlan('timber_shade');
  const original = JSON.parse(readFileSync(new URL('../../../content/kinds/carpentry/shade_site.json', import.meta.url)));
  assert.equal(selected.file, 'content/kinds/construction/timber_shade.json');
  assert.equal(selected.pin.sha256, '2b3e43f416dece8ba30da92843beee03dc92911715b2b899f349ba559a9d46bd');
  assert.equal(selected.pin.count, 5);
  assert.deepEqual(Object.keys(selected.plan.slots), ['bent_a', 'bent_b', 'rail_l', 'rail_r', 'cloth']);
  assert.deepEqual(selected.plan, {...original, kind: 'mars:timber_shade',
    children: {build: {kind: 'mars:carry_activity', most: 1}}});
  assert.deepEqual([...new Set(Object.values(selected.plan.slots).flatMap(s => s.kinds))],
    ['mars:timber_bent', 'mars:timber_rail', 'mars:shade_cloth']);
});

for (const [name, count] of [['single_bay', 13], ['two_bays', 25], ['corridor', 31], ['partial_deck', 23]]) {
  test(`V1 ${name} selects its exact entry without historical preset fallback`, () => {
    const selected = v1BuildPlan(name);
    assert.equal(selected.pin.count, count);
    assert.equal(Object.keys(selected.plan.slots).length, count);
    assert.ok(Object.values(selected.plan.slots).every(s => !s.kinds.includes('mars:stair_flight')));
  });
}
test('unknown V1 case cannot select a default plan', () => {
  for (const name of ['toString', 'two_bay', '', 'stack']) assert.throws(() => v1BuildPlan(name), /unknown V1/);
});

// The first-frame pile moves 1200 mm south to clear the witnessed second-frame lay.
// All other #5870 setup operations are unchanged. Pins prove bytes, not geometry safety.
const original = {
  single_bay: 'd7ea20c5aa184c267a1b6364d7cdb2c0384513efd01a6723ad700049061411f6',
  two_bays: 'eb911e74bfab0d3c6ec093d5fe0665cf4371723ba1d093314f3f2b4c70d98f54',
  partial_deck: '0288734796f5113b10dc695209b81c6713f4b2cbdec3af163e1bf9b6172a2f8a',
};
for (const [name, hash] of Object.entries(original)) test(`V1 ${name} preserves retained creator staging operations`, () => {
  const parts = setupParts(name, 'fixture-ground');
  // Restore the three accepted first-bay staging changes to retain the original-operation control;
  // build-setup.test.mjs separately checks the exact new authored coordinates.
  if (name === 'single_bay') for (const part of parts) {
    if (part.place === 'beam_1_low_l') part.op.at[0] = 4 - 3.5;
    if (part.place === 'beam_1_high_l') part.op.at[0] = 4 - 3.6;
    if (part.place === 'sheet_1_2') part.op.at = [-0.9000000000000004, 0, 10.307];
  }
  if (['two_bays', 'partial_deck'].includes(name)) for (const part of parts) {
    if (part.place === 'beam_1_low_l') part.op.at[0] = 4 - 3.5;
    if (part.place === 'beam_1_high_l') part.op.at[0] = 4 - 3.6;
    if (part.place === 'sheet_1_2') part.op.at = [-0.9000000000000004, 0, 8.859];
  }
  assert.equal(createHash('sha256').update(JSON.stringify(parts)).digest('hex'), hash);
});
test('corridor stages its authoritative 31 places through ordinary creator operations', () => {
  const parts = setupParts('corridor', 'fixture-ground');
  assert.equal(parts.length, 31);
  assert.deepEqual(parts.map(p => p.place).sort(), Object.keys(v1BuildPlan('corridor').plan.slots).sort());
});

test('seeding retains exact selected bytes and rejects a different launcher checkout revision', () => {
  const local = fileURLToPath(new URL('../../../.local/', import.meta.url));
  mkdirSync(local, {recursive: true});
  const root = mkdtempSync(join(local, 'v1-plan-fixture-'));
  try {
    const dir = join(root, '.local/run'), checkout = join(root, 'checkout');
    mkdirSync(dir, {recursive: true}); mkdirSync(checkout);
    const selection = v1BuildPlan('two_bays');
    seedV1BuildPlan({root, dir, checkout, selection});
    const seeded = join(dir, 'world/world/seed/entries/construction/deck_row_2_no_stair.json');
    assert.deepEqual(readFileSync(seeded), selection.bytes);
    assert.deepEqual(JSON.parse(readFileSync(join(dir, 'plan-pin.json'))), selection.pin);
    const source = join(checkout, selection.file);
    mkdirSync(join(checkout, 'content/kinds/construction'), {recursive: true});
    writeFileSync(source, selection.bytes);
    seedV1BuildPlan({root, dir, checkout, selection});
    writeFileSync(source, Buffer.concat([selection.bytes, Buffer.from('\n')]));
    const refused = join(root, '.local/refused');
    assert.throws(() => seedV1BuildPlan({root, dir: refused, checkout, selection}), /different V1 plan revision/);
    assert.equal(existsSync(refused), false);
    assert.throws(() => v1BuildPlan('two_bays', {root: checkout}), /revision mismatch/);
  } finally { rmSync(root, {recursive: true, force: true}); }
});

test('two-bay selected order begins with the complete translated passing thirteen-place recipe',()=>{
  const one=v1BuildPlan('single_bay').plan,two=v1BuildPlan('two_bays').plan;
  assert.deepEqual(Object.keys(two.slots).slice(0,13),Object.keys(one.slots));
  assert.deepEqual(Object.keys(two.slots).slice(13),['frame_3','beam_2_high_l','beam_2_high_r','beam_2_low_l','beam_2_low_r','joist_2_1','joist_2_2','joist_2_3','joist_2_4','joist_2_5','sheet_2_1','sheet_2_2']);
  for(const [name,slot]of Object.entries(one.slots)){
    const translated=structuredClone(two.slots[name]);translated.at_mm[2]+=1448;
    assert.deepEqual(translated,slot,name);
  }
});

test('two-bay first-bay staging uses the translated passing thirteen-place stock recipe',()=>{
  const one=setupParts('single_bay','fixture-ground'),two=setupParts('two_bays','fixture-ground');
  for(const part of one){
    const other=two.find(p=>p.place===part.place);
    assert.deepEqual(other.op.at.map((n,i)=>Math.round(n*1000)+(i===2?1448:0)),part.op.at.map(n=>Math.round(n*1000)),part.place);
  }
});

for (const [preset, prefixCount, translation] of [['partial_deck', 13, 1448], ['corridor', 11, 2896]]) {
  test(`${preset} completes each high-first bay and preserves the translated passing prefix`, () => {
    const one = v1BuildPlan('single_bay').plan;
    const plan = v1BuildPlan(preset).plan;
    const prefix = Object.keys(one.slots).filter(name => preset !== 'corridor' || !name.startsWith('sheet_'));
    assert.equal(prefix.length, prefixCount);
    assert.deepEqual(Object.keys(plan.slots).slice(0, prefixCount), prefix);
    for (const name of prefix) {
      const translated = structuredClone(plan.slots[name]);
      translated.at_mm[2] += translation;
      assert.deepEqual(translated, one.slots[name], name);
    }
    const order = [...prefix];
    for (let bay = 2; bay <= (preset === 'corridor' ? 3 : 2); bay++) {
      order.push(`frame_${bay + 1}`);
      for (const level of ['high', 'low']) for (const side of ['l', 'r']) order.push(`beam_${bay}_${level}_${side}`);
      for (let joist = 1; joist <= 5; joist++) order.push(`joist_${bay}_${joist}`);
    }
    assert.deepEqual(Object.keys(plan.slots), order);
  });
}

test('partial-deck first-bay staging copies only the three accepted two-bay corrections', () => {
  const partial = setupParts('partial_deck', 'fixture-ground');
  const two = setupParts('two_bays', 'fixture-ground');
  for (const part of partial) assert.deepEqual(partial.find(p => p.place === part.place), two.find(p => p.place === part.place));
  for (const part of setupParts('single_bay', 'fixture-ground')) {
    const other = partial.find(p => p.place === part.place);
    assert.deepEqual(other.op.at.map((n, i) => Math.round(n * 1000) + (i === 2 ? 1448 : 0)),
      part.op.at.map(n => Math.round(n * 1000)), part.place);
  }
});


test('west candidate selects the unchanged single-bay plan through the case alias', () => {
  const original = v1BuildPlan('single_bay');
  const candidate = v1BuildPlan('single_bay_west');
  assert.deepEqual(candidate.bytes, original.bytes);
  assert.deepEqual(candidate.plan, original.plan);
  assert.equal(candidate.file, original.file);
  assert.deepEqual(candidate.pin, {...original.pin, case: 'single_bay_west'});
});

for (const [alias, original] of [['two_bays_composed', 'two_bays'], ['partial_deck_composed', 'partial_deck']]) {
  test(`${alias} selects the unchanged authoritative plan through an explicit alias`, () => {
    const selected = v1BuildPlan(alias), retained = v1BuildPlan(original);
    assert.deepEqual(selected.bytes, retained.bytes);
    assert.deepEqual(selected.plan, retained.plan);
    assert.equal(selected.file, retained.file);
    assert.deepEqual(selected.pin, {...retained.pin, case: alias});
  });
}


test('corridor composed selects the unchanged authoritative thirty-one-place plan', () => {
  const selected = v1BuildPlan('corridor_composed'), original = v1BuildPlan('corridor');
  assert.deepEqual(selected.bytes, original.bytes);
  assert.deepEqual(selected.plan, original.plan);
  assert.equal(selected.file, original.file);
  assert.deepEqual(selected.pin, {...original.pin, case: 'corridor_composed'});
});


test('east final-sheet candidate selects the exact unchanged west single-bay plan', () => {
  const candidate = v1BuildPlan('single_bay_east_final_sheet'), west = v1BuildPlan('single_bay_west');
  assert.deepEqual(candidate.bytes, west.bytes);
  assert.deepEqual(candidate.plan, west.plan);
  assert.equal(candidate.file, west.file);
  assert.deepEqual(candidate.pin, {...west.pin, case: 'single_bay_east_final_sheet'});
});
