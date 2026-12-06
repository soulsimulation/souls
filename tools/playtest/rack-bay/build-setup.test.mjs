import assert from 'node:assert/strict';
import test from 'node:test';
import {createHash} from 'node:crypto';
import fs from 'node:fs';
import {syncBuiltinESMExports} from 'node:module';
import {setupParts} from './build-setup.mjs';
import {v1BuildPlan} from './v1-build-plan.mjs';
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


const westFixture = new URL('./fixtures/single-bay-west.json', import.meta.url);
const westHash = 'f713a05ca2c3d8a95fb93636df695f8ad393e19d8b8f33135fee561010229cf5';

test('west candidate retains the exact native preparation bytes and substitutes only ground', () => {
  const bytes = fs.readFileSync(westFixture);
  assert.equal(createHash('sha256').update(bytes).digest('hex'), westHash);
  const native = JSON.parse(bytes);
  for (const ground of ['candidate-ground', null]) {
    const parts = setupParts('single_bay_west', ground);
    assert.deepEqual(parts, native.map(part => ({...part, op: {...part.op, in: ground}})));
  }
  assert.deepEqual(JSON.parse(fs.readFileSync(westFixture)), native);
});

test('west candidate changes only the two sheet positions from normal preparation', () => {
  const original = setupParts('single_bay', 'fixture-ground');
  const candidate = setupParts('single_bay_west', 'fixture-ground');
  const positions = {sheet_1_1: [1.5, 0, 7.9], sheet_1_2: [1.5, 0, 9.2]};
  assert.deepEqual(candidate, original.map(part => positions[part.place]
    ? {...part, op: {...part.op, at: positions[part.place]}} : part));
});

test('west candidate refuses changed raw preparation bytes before using valid JSON', t => {
  const read = fs.readFileSync;
  t.mock.method(fs, 'readFileSync', (file, ...args) => {
    const bytes = read(file, ...args);
    return String(file).endsWith('/fixtures/single-bay-west.json')
      ? Buffer.concat([Buffer.from(bytes), Buffer.from('\n')]) : bytes;
  });
  syncBuiltinESMExports();
  try {
    assert.throws(() => setupParts('single_bay_west', 'fixture-ground'), /preparation revision mismatch/);
  } finally {
    t.mock.restoreAll();
    syncBuiltinESMExports();
  }
});

const composedFixture = new URL('./fixtures/two-bays-composed.json', import.meta.url);
const composedHash = '7486868cea04bb37dde67171482c057af04162a620d210dba3a8c736125a6525';

for (const preset of ['two_bays_composed', 'partial_deck_composed']) {
  test(`${preset} preserves the exact native composed operations with only filtering and ground substitution`, () => {
    const actual = setupParts(preset, 'fixture-ground');
    const bytes = fs.readFileSync(composedFixture);
    assert.equal(createHash('sha256').update(bytes).digest('hex'), composedHash);
    const native = JSON.parse(bytes);
    const expected = native.filter(part => preset === 'two_bays_composed' || !['sheet_2_1', 'sheet_2_2'].includes(part.place));
    assert.deepEqual(actual, expected);
    for (const ground of ['composed-ground', null]) {
      assert.deepEqual(setupParts(preset, ground), expected.map(part => ({...part, op: {...part.op, in: ground}})));
    }
    assert.equal(actual.length, preset === 'two_bays_composed' ? 25 : 23);
    assert.deepEqual(fs.readFileSync(composedFixture), bytes);
  });
}

test('partial composed preparation changes only the three accepted future-beam x coordinates', () => {
  const original = setupParts('partial_deck', 'fixture-ground');
  const positions = {beam_2_low_l: 7.1, beam_2_low_r: 7.3, beam_2_high_l: 7.2};
  assert.deepEqual(setupParts('partial_deck_composed', 'fixture-ground'), original.map(part =>
    Object.hasOwn(positions, part.place)
      ? {...part, op: {...part.op, at: [positions[part.place], ...part.op.at.slice(1)]}}
      : part));
});

test('composed aliases reject changed raw preparation bytes', t => {
  const read = fs.readFileSync;
  t.mock.method(fs, 'readFileSync', (file, ...args) => {
    const bytes = read(file, ...args);
    return String(file).endsWith('/fixtures/two-bays-composed.json')
      ? Buffer.concat([Buffer.from(bytes), Buffer.from('\n')]) : bytes;
  });
  syncBuiltinESMExports();
  try {
    for (const preset of ['two_bays_composed', 'partial_deck_composed'])
      assert.throws(() => setupParts(preset, 'fixture-ground'), /preparation revision mismatch/);
  } finally {
    t.mock.restoreAll();
    syncBuiltinESMExports();
  }
});


const corridorComposedFixture = new URL('./fixtures/corridor-composed.json', import.meta.url);
const corridorComposedHash = '7280e1d493ce49c93dd7547a102be17c1ecc9cb3279c607bed870995ffdbec41';

test('corridor composed changes exactly six future beam x fields and preserves all other stock data', () => {
  const original = setupParts('corridor', 'fixture-ground');
  const candidate = setupParts('corridor_composed', 'fixture-ground');
  const positions = {beam_2_low_l: 7.1, beam_2_low_r: 7.3, beam_2_high_l: 7.2,
    beam_3_low_l: 7.1, beam_3_low_r: 7.3, beam_3_high_l: 7.2};
  assert.equal(original.length, 31);
  assert.equal(candidate.length, 31);
  assert.equal(new Set(candidate.map(part => part.place)).size, 31);
  assert.deepEqual(candidate, original.map(part => Object.hasOwn(positions, part.place)
    ? {...part, op: {...part.op, at: [positions[part.place], ...part.op.at.slice(1)]}}
    : part));
  assert.equal(candidate.filter((part, i) => JSON.stringify(part) === JSON.stringify(original[i])).length, 25);
  assert.equal(createHash('sha256').update(JSON.stringify(original)).digest('hex'),
    '4677703b978c904c3252f5136d7f6577c24cf3cb942dfa9d287def7c61a3d533');
});

// A crew takes the loose stock of an allowed kind nearest its first free member. In the native journals that
// member ends a beam's seating 450 mm west and 850 mm north of the beam's middle. From there each bay's own
// remaining beam stock must be nearer than every later bay's, or the crew carries a later bay's beam past a frame.
test('corridor composed keeps each bay\'s remaining beam stock nearer than any later bay\'s', () => {
  const {slots} = v1BuildPlan('corridor_composed').plan;
  const stock = Object.fromEntries(setupParts('corridor_composed', 'fixture-ground')
    .map(part => [part.place, [(part.op.at[0] - ROW[0]) * 1000, (part.op.at[2] - ROW[1]) * 1000]]));
  const sides = ['low_l', 'low_r', 'high_l', 'high_r'];
  const after = place => [slots[place].at_mm[0] - 450, slots[place].at_mm[2] + 850];
  const far = (from, place) => Math.hypot(stock[place][0] - from[0], stock[place][1] - from[1]);
  // The sixth place: the first bay's last stock, seen from where the fifth place (its left low beam) ended.
  const cases = [[after('beam_1_low_l'), ['beam_1_high_r'], 2],
    ...sides.map(side => [after(`beam_2_${side}`), sides.map(s => `beam_2_${s}`), 3])];
  for (const [from, own, later] of cases) for (const mine of own) for (const side of sides)
    assert.ok(far(from, mine) < far(from, `beam_${later}_${side}`), `${mine} is nearer than beam_${later}_${side}`);
});

test('corridor composed uses pinned authored bytes and substitutes only the ground placeholder', () => {
  const bytes = fs.readFileSync(corridorComposedFixture);
  assert.equal(bytes.length, 4432);
  assert.equal(createHash('sha256').update(bytes).digest('hex'), corridorComposedHash);
  const authored = JSON.parse(bytes);
  for (const ground of ['fixture-ground', 'other-ground', null])
    assert.deepEqual(setupParts('corridor_composed', ground), authored.map(part => ({...part, op: {...part.op, in: ground}})));
  assert.deepEqual(fs.readFileSync(corridorComposedFixture), bytes);
});

test('corridor composed refuses changed raw preparation bytes', t => {
  const read = fs.readFileSync;
  t.mock.method(fs, 'readFileSync', (file, ...args) => {
    const bytes = read(file, ...args);
    return String(file).endsWith('/fixtures/corridor-composed.json')
      ? Buffer.concat([Buffer.from(bytes), Buffer.from('\n')]) : bytes;
  });
  syncBuiltinESMExports();
  try {
    assert.throws(() => setupParts('corridor_composed', 'fixture-ground'), /preparation revision mismatch/);
  } finally {
    t.mock.restoreAll();
    syncBuiltinESMExports();
  }
});


const eastFinalSheetFixture = new URL('./fixtures/single-bay-east-final-sheet.json', import.meta.url);
const eastFinalSheetHash = 'e819b101f1643f745b58410aba02897f6fb96dfcf716209a58e871d4430df66e';

test('east final-sheet candidate changes exactly one west stock position and no other preparation field', () => {
  const west = setupParts('single_bay_west', 'fixture-ground');
  const candidate = setupParts('single_bay_east_final_sheet', 'fixture-ground');
  assert.equal(candidate.length, 13);
  assert.equal(new Set(candidate.map(part => part.place)).size, 13);
  assert.deepEqual(west.find(part => part.place === 'sheet_1_2').op.at, [1.5, 0, 9.2]);
  assert.deepEqual(candidate, west.map(part => part.place === 'sheet_1_2'
    ? {...part, op: {...part.op, at: [11.5, 0, 11.207]}} : part));
  assert.equal(candidate.filter((part, i) => JSON.stringify(part) === JSON.stringify(west[i])).length, 12);
  assert.equal(createHash('sha256').update(fs.readFileSync(westFixture)).digest('hex'), westHash);
});

test('east final-sheet candidate pins authored raw bytes and substitutes only ground', () => {
  const bytes = fs.readFileSync(eastFinalSheetFixture);
  assert.equal(bytes.length, 3270);
  assert.equal(createHash('sha256').update(bytes).digest('hex'), eastFinalSheetHash);
  const authored = JSON.parse(bytes);
  for (const ground of ['fixture-ground', 'east-ground', null])
    assert.deepEqual(setupParts('single_bay_east_final_sheet', ground), authored.map(part => ({...part, op: {...part.op, in: ground}})));
  assert.deepEqual(fs.readFileSync(eastFinalSheetFixture), bytes);
});

test('east final-sheet candidate refuses changed raw fixture bytes', t => {
  const read = fs.readFileSync;
  t.mock.method(fs, 'readFileSync', (file, ...args) => {
    const bytes = read(file, ...args);
    return String(file).endsWith('/fixtures/single-bay-east-final-sheet.json')
      ? Buffer.concat([Buffer.from(bytes), Buffer.from('\n')]) : bytes;
  });
  syncBuiltinESMExports();
  try {
    assert.throws(() => setupParts('single_bay_east_final_sheet', 'fixture-ground'), /preparation revision mismatch/);
  } finally {
    t.mock.restoreAll();
    syncBuiltinESMExports();
  }
});
