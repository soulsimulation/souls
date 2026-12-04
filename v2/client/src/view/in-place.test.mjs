// #5946: a walk to a place says whether this Soul is in it, and, not in a raised place, its way up or why none.
import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { placeCheck } from './in-place.mjs';

const M = 1e6;
/** A camp's ground with a 2 m deck (placed by its outline: at the ground's origin), its floor, a building with a
 *  ground floor, a chair, and `extra` rows; my body where `at` says (a parent id and a point, metres). */
function camp({ at = ['g', [10, 0, 0]], extra = [] } = {}) {
  const rows = new Map();
  const add = (r) => rows.set(r.id, { children: 0, ...r });
  add({ id: 'g', name: 'ground 1', kind: 'eden:ground', parent: null });
  add({ id: 'd', name: 'lookout-bay', kind: 'eden:deck', parent: 'g' });
  add({ id: 'df', name: 'floor 98', kind: 'eden:floor', parent: 'd', level: 1, surfaces: [[2000, [[9000, -1000], [12000, -1000], [12000, 1000], [9000, 1000]]]] });
  add({ id: 'h', name: 'kitchen', kind: 'eden:building', parent: 'g', pos: [30 * M, 0, 0] });
  add({ id: 'hf', name: 'floor 1', kind: 'eden:floor', parent: 'h', level: 0, surfaces: [[0, [[-3000, -3000], [3000, -3000], [3000, 3000], [-3000, 3000]]]] });
  add({ id: 'c', name: 'chair', kind: 'eden:chair', parent: 'g', pos: [5 * M, 0, 0] });
  for (const r of extra) add(r);
  add({ id: 'b', name: 'Ada', kind: 'souls:body', soul: 's_ada', parent: at[0], pos: at[1].map((c) => c * M) });
  return rows;
}
const FLIGHT = { 'eden:stair_flight': { forms: { go_up: { steps: [{ step: 'walk_to', point: 'top' }] } } } };

test('A2: in a place by the node tree; a thing walked to is no place', () => {
  // On the deck's floor: in the floor and in the deck; not in the kitchen.
  const on = camp({ at: ['df', [10, 2, 0]] });
  assert.deepEqual(placeCheck(on, {}, 's_ada', 'df'), { in_place: true });
  assert.deepEqual(placeCheck(on, {}, 's_ada', 'd'), { in_place: true });
  assert.equal(placeCheck(on, {}, 's_ada', 'h').in_place, false);
  // A building walked into at its ground floor is not raised: no way up named.
  assert.deepEqual(placeCheck(camp({ at: ['g', [26, 0, 0]] }), {}, 's_ada', 'h'), { in_place: false });
  assert.deepEqual(placeCheck(camp({ at: ['hf', [0, 0, 0]] }), {}, 's_ada', 'h'), { in_place: true });
  // A chair, an unknown id, a copy without my body: nothing said.
  assert.equal(placeCheck(on, {}, 's_ada', 'c'), null);
  assert.equal(placeCheck(on, {}, 's_ada', 'nope'), null);
  assert.equal(placeCheck(on, {}, 's_bo', 'd'), null);
});

test('A3: under a raised deck, the way up a flight offers (`go_up`), as acts to send', () => {
  const rows = camp({ extra: [{ id: 's', name: 'stair-flight', kind: 'eden:stair_flight', parent: 'g', pos: [13 * M, 0, 0] }] });
  for (const target of ['d', 'df']) {
    const said = placeCheck(rows, FLIGHT, 's_ada', target);
    assert.deepEqual(said, { in_place: false, try: `act go_up:s, then act ${target}` }, target);
  }
});

test('A3: a stair the walk did not climb, or none, is named in why', () => {
  const stair = { id: 's', name: 'lookout-stair', kind: 'eden:mars_lookout_stair', parent: 'g', pos: [13 * M, 0, 0] };
  const said = placeCheck(camp({ extra: [stair] }), {}, 's_ada', 'df');
  assert.equal(said.in_place, false);
  assert.equal(said.try, undefined);
  assert.match(said.why, /lookout-bay is raised \(2\.0 m up\)\. lookout-stair \(s\) stands beside it, but the walk did not climb it/);
  // A stair far off is not beside it; with none, why says nothing leads up.
  const far = placeCheck(camp({ extra: [{ ...stair, pos: [60 * M, 0, 0] }] }), {}, 's_ada', 'd');
  assert.match(far.why, /^lookout-bay is raised \(2\.0 m up\) and nothing beside it leads up/);
  // A flight with `go_up` comes before a plain stair nearer by.
  const both = camp({ extra: [stair, { id: 'f2', name: 'flight', kind: 'eden:stair_flight', parent: 'g', pos: [16 * M, 0, 0] }] });
  assert.equal(placeCheck(both, FLIGHT, 's_ada', 'd').try, 'act go_up:f2, then act d');
});
