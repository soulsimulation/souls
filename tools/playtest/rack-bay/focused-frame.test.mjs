import assert from 'node:assert/strict';
import test from 'node:test';
import {readFileSync} from 'node:fs';
import {focusedFrame} from './focused-frame.mjs';
const entry = name => JSON.parse(readFileSync(new URL(`../../../content/kinds/construction/${name}.json`, import.meta.url)));

test('focused history fixture keeps the proved frame geometry and one join per builder', () => {
  const frame = entry('rack_upright_12ft'), bay = entry('deck_bay');
  // The library frame is now the admitted one-holder owner revision; any other revision is refused.
  const twoHolder = structuredClone(frame); twoHolder.state.hold_crew.default = 2;
  assert.throws(() => focusedFrame({frame: twoHolder, bay}), /pinned owner/);
  assert.equal(frame.state.hold_crew.default, 1);
  const original = structuredClone(frame);
  const recipe = focusedFrame({frame, bay});
  assert.deepEqual(frame, original, 'source revision is not changed');
  assert.deepEqual(recipe.frame.geometry, frame.geometry);
  assert.deepEqual(recipe.frame.points, frame.points);
  assert.deepEqual(recipe.frame.looks, frame.looks);
  assert.deepEqual({...recipe.frame, kind: frame.kind}, frame, 'only the fixture kind is renamed');
  assert.equal(recipe.frame.state.hold_crew.default, 1);
  for (const field of ['raise_crew', 'member_stand_mm', 'member_raise_foot_mm'])
    assert.deepEqual(recipe.frame.state[field], frame.state[field]);
  assert.deepEqual(Object.keys(recipe.plan.slots), ['upright_a']);
  assert.deepEqual(recipe.plan.slots.upright_a.at_mm, bay.slots.upright_a.at_mm);
  assert.deepEqual(recipe.plan.slots.upright_a.kinds, [recipe.frame.kind]);
  assert.equal(recipe.plan.children.work.kind, 'mars:carry_activity');
  assert.equal(recipe.plan.children.work.most, 1);
  assert.equal(recipe.crew, 2);
  assert.equal(recipe.history, true);
  assert.deepEqual(recipe.commands, ['activity:join']);
  assert.equal(recipe.part.yaw, 90000);
  assert.deepEqual(recipe.part.at, [4, 0, 8.5 - 1.448 - .06 - 3.658 / 2]);
});

test('focused frame keeps the identity targeted by the real bearing links', () => {
  const frame = entry('rack_upright_12ft'); frame.state.hold_crew.default = 1;
  const recipe = focusedFrame({frame, bay: entry('deck_bay')});
  const beam = entry('deck_beam');
  assert.equal(recipe.frame.kind, beam.links.joint.from);
  assert.deepEqual(recipe.frame, frame, 'the exact owner entry is seeded without a renamed structural identity');
});
