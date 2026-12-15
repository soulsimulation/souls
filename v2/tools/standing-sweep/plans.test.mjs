// #8468: a showcase plan's ops applied to a template's facts (`plans.mjs`), as a live world's edit changes its tree.
import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { applyPlans } from './plans.mjs';

const facts = () => ({
  things: [
    { id: 'e_1', name: 'hall', parent: null, pose: [10000, 0, 20000, 90000], world: [10000, 0, 20000, 90000], rooms: [{ id: 'main', name: 'Main', pose: [1000, 0, 0, 0] }] },
    { id: 'e_2', name: 'bench', parent: 'e_1', slot: { room: 'main' }, pose: [0, 0, 500, 0], world: [0, 0, 0, 0] },
    { id: 'e_3', name: 'cup', parent: 'e_2', pose: [0, 450, 0, 0], world: [0, 0, 0, 0] },
    { id: 'e_4', name: 'tree', parent: null, pose: [0, 0, 0, 0], world: [0, 0, 0, 0] },
  ],
  kinds: [],
});
const entries = new Map([['eden:band', { hash: 'ab' }]]);
const plan = (ops) => [{ name: 'p', batch: { ops } }];

test('a place in a room stands in that room, in its frame, and is marked with its plan', () => {
  const r = applyPlans(facts(), plan([{ op: 'place', name: 'stand', kind: 'eden:band', in: 'hall/Main', at: [1, 0, 2], yaw: 0 }]), entries);
  const t = r.facts.things.find((x) => x.name === 'stand');
  assert.equal(r.applied, 1);
  assert.deepEqual([t.parent, t.slot, t.pose, t.entry, t.plan], ['e_1', { room: 'main' }, [1000, 0, 2000, 0], 'eden:band', 'p']);
  // the hall turned a quarter about y, the room 1 m along its x: (1+1, 2) in the hall is (10 + 2, 20 - 2) in the world
  assert.deepEqual(t.world, [12000, 0, 18000, 90000]);
  assert.ok(r.facts.kinds.some((k) => k.ref === 'entry:eden:band'));
});

test('a move in the room it names, a remove with what it holds, and what is not applied is counted', () => {
  const r = applyPlans(facts(), plan([
    { op: 'move', node: 'hall/bench', room: 'main', at: [0.5, 0, 0.5], r: 0 },
    { op: 'move', node: 'tree', at: [3, 0, 4], r: 0 },
    { op: 'remove', node: 'bench' },
    { op: 'place', name: 'x', kind: 'eden:band', on: 'tree' },
    { op: 'place', name: 'y', kind: 'eden:nothing', in: 'ground', at: [0, 0, 0] },
    { op: 'remove', node: 'nowhere' },
    { op: 'about', node: 'tree' },
  ]), entries);
  assert.equal(r.applied, 3);
  assert.deepEqual(r.facts.things.map((t) => t.name), ['hall', 'tree']);
  assert.deepEqual(r.facts.things[1].pose, [3000, 0, 4000, 0]);
  assert.deepEqual(r.skipped.map((s) => s.why), ["in a thing's slot", 'kind eden:nothing has no entry', 'names nothing', 'words only']);
});
