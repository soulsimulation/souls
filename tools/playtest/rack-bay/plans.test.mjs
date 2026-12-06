// #5737 D2–D4: public-rule checks and description-to-entry acceptance.
import assert from 'node:assert/strict';
import test from 'node:test';
import {readFileSync} from 'node:fs';
import {createHash} from 'node:crypto';
import {libraryKinds, write} from '../../entry/plan.mjs';
import {makePlan, PRESETS} from './make-plan.mjs';
import {checkPlan, checkEscape} from './check-plan.mjs';

const kinds = libraryKinds();
const two = () => makePlan(PRESETS.two_bays, {kinds});
const checked = plan => checkPlan(plan, {kinds});

test('historical maker presets retain their exact serialized bytes', () => {
  const hashes = {
    two_bays: '13603fd499bc3470df7fd8b7ff998a72b981341e50d698b7954cc4bd135989d5',
    stack: '12cb7daeeb720a2e4ffbfe5aec91d7b2bbed50a7072c017f6632a9639295343e',
    corridor: '6b487b37b2cd50ce19a1984dc04ae1d61e62c9530ecdfee1b612a211ba5575fd',
    single_bay: '48d25ec6a797e1871e339814a0b48c9ed9e44fb4147cb0d20734f138c2d57e27',
    one_wall: '5cfaaf9af334e41575174a505598fdb3d20409fe319f23fcdb6c974e71bb454e',
  };
  for (const [name, hash] of Object.entries(hashes))
    assert.equal(createHash('sha256').update(write(makePlan(PRESETS[name], {kinds}))).digest('hex'), hash, name);
});

test('maker refuses incomplete, duplicate and unsupported beam level ordering', () => {
  for (const beamLevels of [null, 'high', [], ['high'], ['high', 'high'], ['low', 'other'], [, 'high'], ['high', 'low', 'high']])
    assert.throws(() => makePlan({...PRESETS.single_bay, beamLevels}, {kinds}), /invalid-beam-level-order/);
});

test('maker reproduces every corrected two-bay place and join in order', () => {
  const entry = JSON.parse(readFileSync(new URL('../../../content/kinds/construction/deck_row_2.json', import.meta.url)));
  assert.deepEqual(two().slots, entry.slots);
  assert.deepEqual(Object.keys(two().slots), Object.keys(entry.slots));
});

test('approach direction preserves the far frame final turn and named connectors', () => {
  const plan = two();
  assert.equal(plan.slots.frame_3.approach_mdeg, 180000);
  assert.equal(plan.slots.frame_3.turn_mdeg ?? 0, 0);
  assert.equal(plan.slots.frame_2.approach_mdeg ?? 0, 0);
  assert.equal(plan.slots.frame_1.approach_mdeg ?? 0, 0);
  assert.equal(plan.slots.beam_2_low_l.joins[1].its, 'seat_back_l_0');
});

for (const [name, description] of Object.entries(PRESETS)) test(`${name}: full build order, reach, escape and arrival`, () => {
  const plan = makePlan(description, {kinds}), result = checked(plan);
  assert.equal(result.ok, true, JSON.stringify(result));
  assert.equal(result.order.length, Object.keys(plan.slots).length);
  assert.equal(new Set(result.order).size, result.order.length);
  assert.equal(result.steps.length, result.order.length);
  for (const step of result.steps) {
    assert.equal(step.incomingPath.length, 2);
    assert.ok(step.incomingPath.every(p => p.length === 3 && p.every(Number.isFinite)));
  }
  assert.ok(result.maxCrew >= 2);
  assert.equal(result.heldAtEnd, 0);
  assert.deepEqual(plan.children.build, {kind: 'mars:carry_activity', most: 1});
  assert.equal(result.rules.support, 'sim::structure::Structure');
  assert.equal(result.rules.escape, 'sim::ground::exits::check');
});

test('first fillable place defers an early beam without changing successful crew accounting', () => {
  const plan = makePlan(PRESETS.single_bay, {kinds});
  const baseline = checked(plan);
  assert.equal(baseline.ok, true, JSON.stringify(baseline));
  const early = 'beam_1_low_l';
  plan.slots = Object.fromEntries([
    [early, plan.slots[early]],
    ...Object.entries(plan.slots).filter(([name]) => name !== early),
  ]);
  const result = checked(plan);
  assert.equal(result.ok, true, JSON.stringify(result));
  assert.deepEqual(result.order, baseline.order);
  assert.deepEqual(result.steps, baseline.steps);
  assert.equal(result.maxCrew, baseline.maxCrew);
  assert.equal(result.heldAtEnd, baseline.heldAtEnd);
});

test('largest crew includes holders retained while another part arrives', () => {
  const result = checked(two());
  const retained = result.steps.find(step => step.retainedHolders > 0);
  assert.ok(retained);
  assert.equal(retained.crew, retained.retainedHolders + retained.incomingCrew);
  assert.equal(result.maxCrew, Math.max(...result.steps.map(step => step.crew)));
});

test('broken sheet with no supporting joins names the sheet and actual support refusal', () => {
  const plan = two();
  plan.slots.sheet_1_1.joins = [];
  const result = checked(plan);
  assert.equal(result.ok, false);
  assert.equal(result.place, 'sheet_1_1');
  assert.equal(result.reason, 'support.none');
});

test('broken elevated sheet names its unreachable grips', () => {
  const plan = two();
  plan.slots.sheet_1_1.at_mm[1] = 10000;
  const result = checked(plan);
  assert.equal(result.ok, false);
  assert.equal(result.place, 'sheet_1_1');
  assert.equal(result.reason, 'part.grip-out-of-reach');
});

test('broken far-frame approach names the obstructing arrival', () => {
  const plan = two();
  plan.slots.frame_3.approach_mdeg = 0;
  const result = checked(plan);
  assert.equal(result.ok, false);
  assert.equal(result.place, 'frame_3');
  assert.equal(result.reason, 'carry-load-blocked');
});

test('one wall leaves an exit; closing a real enclosure traps an interior ground component', () => {
  const wall = (name, box) => ({name, box});
  const walls = [wall('west', [-2100, 0, -2100, -1900, 2400, 2100]),
    wall('east', [1900, 0, -2100, 2100, 2400, 2100]),
    wall('north', [-2100, 0, -2100, 2100, 2400, -1900]),
    wall('south', [-2100, 0, 1900, 2100, 2400, 2100])];
  assert.equal(checkEscape(walls.slice(0, 1)).ok, true);
  assert.equal(checkEscape(walls.slice(0, 3)).ok, true);
  const result = checkEscape(walls);
  assert.equal(result.ok, false);
  assert.equal(result.place, 'south');
  assert.equal(result.reason, 'no-way-out');
});

test('maker refuses unsupported storeys and beam heights with a reason', () => {
  assert.throws(() => makePlan({...PRESETS.two_bays, levels: 3}, {kinds}), /unsupported-levels/);
  assert.throws(() => makePlan({...PRESETS.two_bays, deckMm: 3500}, {kinds}), /unsupported-height/);
});


test('stack rows meet at a continuous plywood seam at the approved deck height', () => {
  const plan = makePlan(PRESETS.stack, {kinds});
  const width = kinds.get('mars:plywood_sheet').geometry.bounds_mm[0];
  for (const bay of [1, 2]) for (const sheet of [1, 2]) {
    const a = plan.slots[`row_1_sheet_${bay}_${sheet}`];
    const b = plan.slots[`row_2_sheet_${bay}_${sheet}`];
    assert.equal(a.at_mm[0] + width / 2, b.at_mm[0] - width / 2);
    assert.equal(a.at_mm[1], b.at_mm[1]);
    assert.equal(b.at_mm[2] - a.at_mm[2], 400);
    const depth = kinds.get('mars:plywood_sheet').geometry.bounds_mm[2];
    assert.ok(a.at_mm[2] + depth / 2 > b.at_mm[2] - depth / 2);
    for (const slot of [a, b]) assert.ok(slot.joins.length >= 2);
  }
  assert.equal(plan.slots.row_1_beam_1_high_l.at_mm[1], 1800);
  assert.equal(plan.slots.row_2_beam_1_high_l.at_mm[1], 1800);
});
