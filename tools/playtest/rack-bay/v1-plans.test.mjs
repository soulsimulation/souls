import assert from 'node:assert/strict';
import test from 'node:test';
import {readFileSync} from 'node:fs';
import {createHash} from 'node:crypto';
import {checkPlan} from './check-plan.mjs';
import {makePlan, PRESETS, V1_PRESETS} from './make-plan.mjs';
import {write} from '../../entry/plan.mjs';

test('V1 single-bay maker reproduces the preserved high-first candidate bytes', () => {
  const bytes = write(makePlan(V1_PRESETS.single_bay));
  assert.equal(createHash('sha256').update(bytes).digest('hex'),
    '25b40358da65b4dfdf6399146e89ae2353ba07c4364900533e7a4f65f3443d1f');
  assert.equal(bytes, readFileSync(new URL('../../../content/kinds/construction/deck_single.json', import.meta.url), 'utf8'));
  assert.deepEqual(Object.keys(JSON.parse(bytes).slots).slice(0, 6), [
    'frame_2', 'frame_1', 'beam_1_high_l', 'beam_1_high_r', 'beam_1_low_l', 'beam_1_low_r',
  ]);
});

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

const entry = name => readFileSync(new URL(`../../../content/kinds/construction/${name}.json`, import.meta.url));
const counts = {single_bay: 13, two_bays: 25, corridor: 31, partial_deck: 23, one_wall: 14};

for (const [name, description] of Object.entries(V1_PRESETS)) test(`V1 ${name}: exact entry, complete native order, support, reach, escape and arrival`, () => {
  const plan = makePlan(description);
  assert.deepEqual(plan, JSON.parse(entry(plan.kind.split(':')[1])));
  assert.equal(Object.keys(plan.slots).length, counts[name]);
  assert.ok(Object.values(plan.slots).every(slot => !slot.kinds.includes('mars:stair_flight')));
  const result = checkPlan(plan);
  assert.equal(result.ok, true, JSON.stringify(result));
  assert.equal(result.order.length, counts[name]);
  assert.equal(new Set(result.order).size, counts[name]);
  assert.equal(result.heldAtEnd, 0);
  assert.equal(result.rules.support, 'sim::structure::Structure');
  assert.equal(result.rules.escape, 'sim::ground::exits::check');
  for (const step of result.steps) assert.equal(step.incomingPath.length, 2);
});

test('V1 retains historical plan revisions and the low-first maker payload', () => {
  const hashes = {
    deck_row_2: '13603fd499bc3470df7fd8b7ff998a72b981341e50d698b7954cc4bd135989d5',
    deck_wall: '8f033f324220ec11f7e20bcba3a304d0bef46968fef39d241081f398e7d98232',
  };
  for (const [name, hash] of Object.entries(hashes))
    assert.equal(createHash('sha256').update(entry(name)).digest('hex'), hash, name);
  // The previous deck_single file remains in immutable source history at 8d346af.
  // Its ordinary historical maker still reproduces the complete low-first payload.
  const {format, kind, owner, slots, children, ...rest} = makePlan(PRESETS.single_bay);
  assert.equal(createHash('sha256').update(write({format, kind, owner, slots, children, ...rest})).digest('hex'),
    '9cceac3e9c9e7c8141741105f305374f6138f17b3d4804d20807e4707d54c62b');
});

test('explicit full plywood selection preserves the existing plan and ordering', () => {
  assert.deepEqual(makePlan({...PRESETS.two_bays, plywoodBays: [2, 1]}), makePlan(PRESETS.two_bays));
});

test('two-bay maker completes the passing first bay before starting the next',()=>{
  const plan=makePlan(V1_PRESETS.two_bays);
  assert.deepEqual(Object.keys(plan.slots).slice(0,13),Object.keys(makePlan(V1_PRESETS.single_bay).slots));
  assert.equal(write(plan),entry('deck_row_2_no_stair').toString('utf8'));
});

test('two-bay historical low-first plan remains reproducible and completion option is explicit',()=>{
  const historical=makePlan({...PRESETS.two_bays,kind:'mars:deck_row_2_no_stair',stair:false});
  assert.equal(createHash('sha256').update(write(historical)).digest('hex'),'e635511bd7d5eb7c8b9a8fe04153c7e26eabec19470a129b26b3609c9f92a677');
  for(const completeBays of ['true',1,null])assert.throws(()=>makePlan({...V1_PRESETS.two_bays,completeBays}),/invalid-complete-bays/);
});

for (const [preset, description, hash] of [
  ['corridor', PRESETS.corridor, '0f90922312823fc28bbbbc0dc4cba176b115f261ac3a3aaaa7ace98921b28e53'],
  ['partial_deck', {...PRESETS.two_bays, kind: 'mars:deck_partial_2', stair: false, plywoodBays: [1]}, 'ba6a995ea8b3e0ce97f9407b48b5c0003371efd677d8dbd6e92e2c6e64bb1fa1'],
]) test(`${preset} preserves historical bytes and changes only authored arrival order`, () => {
  const historical = makePlan(description);
  const {format, kind, owner, slots, children, ...rest} = historical;
  assert.equal(createHash('sha256').update(write({format, kind, owner, slots, children, ...rest})).digest('hex'), hash);
  const plan = makePlan(V1_PRESETS[preset]);
  assert.equal(write(plan), entry(plan.kind.split(':')[1]).toString('utf8'));
  assert.deepEqual({...plan, slots: null}, {...historical, slots: null});
  assert.deepEqual(plan.slots, historical.slots);
  assert.notDeepEqual(Object.keys(plan.slots), Object.keys(historical.slots));
});
