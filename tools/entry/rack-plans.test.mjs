import test from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { parseEntry, validateEntry } from './format.mjs';
import { siteOps, siteScene } from '../playtest/rack-bay/site.mjs';
import { makePlan } from '../playtest/rack-bay/make-plan.mjs';
import { readPlan } from '../playtest/rack-bay/v1-build-plan.mjs';
import { setupParts } from '../playtest/rack-bay/build-setup.mjs';
import { checkCase } from '../playtest/rack-bay/build-case.mjs';

const read = path => readFileSync(new URL('../../' + path, import.meta.url), 'utf8');
const hash = raw => createHash('sha256').update(raw).digest('hex');
const east = 'tools/playtest/rack-bay/fixtures/single-bay-east-final-sheet.json';
const entry = path => read('content/kinds/' + path + '.json');
const cases = [
  ['construction/deck_single', 'mars:deck_single', 13,
    '25b40358da65b4dfdf6399146e89ae2353ba07c4364900533e7a4f65f3443d1f',
    'e819b101f1643f745b58410aba02897f6fb96dfcf716209a58e871d4430df66e'],
  ['carpentry/shade_site', 'mars:shade_site', 5,
    '43b55aaebfc99e8dc79407c4f5484a9936ee996a748279f82377b4871fdb877f',
    'ccc8ea58187530919ed6e2751af910fcca024b5ecc5b631f74039b5bbc9f16ae'],
];

for (const [path, kind, count, pin, stock] of cases) test(kind + ' has one current plan and one loose part per place', () => {
  const raw = entry(path);
  assert.equal(hash(raw), pin);
  assert.deepEqual(parseEntry(raw).errors, []);
  const plan = readPlan(kind, raw);
  assert.throws(() => readPlan(kind, raw + ' '));
  assert.deepEqual(plan, JSON.parse(raw));
  assert.equal(plan.kind, kind);
  assert.deepEqual(plan.children.build, { kind: 'mars:carry_activity', most: 1 });
  assert.equal(Object.keys(plan.slots).length, count);
  assert.deepEqual(readPlan(kind), plan);
  const list = setupParts(kind);
  assert.equal(list.length, count);
  assert.deepEqual(list.map(r => r.place).sort(), Object.keys(plan.slots).sort());
  if (count === 13) {
    assert.equal(makePlan(), raw);
    assert.equal(hash(read(east)), stock);
    assert.deepEqual(list, JSON.parse(read(east)));
    assert.deepEqual(Object.keys(plan.slots).slice(0, 4), ['frame_2', 'frame_1', 'beam_1_high_l', 'beam_1_high_r']);
    assert.ok(!plan.slots.stair);
  } else {
    assert.equal(hash(JSON.stringify(list)), stock);
  }
  const ops = siteOps(list, {plan: kind, ground: 'ground', at: {x: 4, z: 8.5}});
  const scene = siteScene(list, {plan: kind, name: 'test', footprint_m: [18, 18]});
  assert.equal(ops.length, count + 1);
  assert.equal(ops[0].kind, kind);
  for (const [i, {place, op}] of list.entries()) {
    assert.deepEqual(plan.slots[place].kinds, [op.kind]);
    assert.equal(op.in, 'fixture-ground');
    assert.deepEqual(ops[i + 1], {...op, name: 1, in: 'ground'});
    assert.equal(scene.ops[i + 1].name, 'part-' + (i + 1));
    assert.equal(scene.ops[i + 1].yaw ?? 0, (op.yaw ?? 0) / 180000 * Math.PI);
    assert.equal(op.at[1], 0);
  }
  checkCase(plan, list);
  assert.throws(() => checkCase(plan, list.slice(1)));
  assert.throws(() => checkCase(plan, [list[1], ...list.slice(1)]));
  const wrong = structuredClone(list);
  wrong[0].op.kind = kind;
  assert.throws(() => checkCase(plan, wrong));
});

test('assembly is public and the frame retains two carriers and raisers', () => {
  const mode = JSON.parse(entry('construction/carry')).state.member_steps;
  assert.deepEqual(mode, {n:61, type:'enum', values:['none','assembly','moves'], default:'assembly', audience:{rule:'everyone'}});
  const {state} = JSON.parse(entry('construction/rack_upright_12ft'));
  assert.deepEqual(['hold_crew','carry_crew','raise_crew','brace_levels'].map(k => state[k].default), [1,2,2,2]);
  assert.equal(state.symmetry.default, 'front_back');
});

test('slot approach is an optional whole half-turn', () => {
  const plan = JSON.parse(entry('construction/deck_single'));
  assert.deepEqual(validateEntry(plan), []);
  for (const angle of [0, 180000, 90000, -180000, 360000, '0', 0.1, null]) {
    plan.slots.frame_2.approach_mdeg = angle;
    const errors = validateEntry(plan);
    if (angle === 0 || angle === 180000) assert.deepEqual(errors, []);
    else assert.ok(errors.some(e => e.path === 'slots.frame_2.approach_mdeg'));
  }
});
