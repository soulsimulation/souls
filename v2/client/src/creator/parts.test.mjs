// K15 (#6065): a labelled part's batch, made on a copy's export with no world (parts.mjs). The world run is
// parts.world.test.mjs.

import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { asOf, boxOf, partOps, partVerbOf, standOf } from './parts.mjs';
import { requestOf } from './souls-god.mjs';
import { offersOf } from '../check/offers.mjs';

const nodes = [
  { id: 'aa-0', kind: 'souls:place', parent: null },
  { id: 'aa-1', kind: 'eden:ground@g', parent: 'aa-0', pose: { at: [0, 0, 0] } },
  { id: 'aa-2', kind: 'eden:hall@h', parent: 'aa-1', pose: { at: [10e6, 0, 0] } },
  { id: 'aa-3', kind: 'eden:floor@f', parent: 'aa-2', pose: { at: [0, 0, 0] }, fields: { 5: 0 } },
  { id: 'aa-4', kind: 'eden:chair@c', parent: 'aa-3', pose: { at: [1e6, 0, 1e6] } },
];
// A Soul standing on the hall's floor, turned a quarter (a quaternion [w, x, y, z] about y), and one seated.
const q = Math.SQRT1_2;
const rows = [
  { id: 'aa-9', soul: 's_ab', name: 'Ada', parent: 'aa-3', pos: [2e6, 0, 3e6], rot: [q, 0, q, 0] },
  { id: 'aa-10', soul: 's_cd', name: 'Bo', parent: 'aa-4', pos: [0, 450e3, 0] },
];
const entries = {
  'eden:television': { kind: 'eden:television', forms: { switch_on: {} } },
  'eden:chair': { kind: 'eden:chair', slots: { 1: { admits: 'body', posture: 'sit' } } },
  'eden:swap_shelf': { kind: 'eden:swap_shelf', slots: { shelf: { admits: 'thing', most: 3, at_mm: [0, 1015, -10] } } },
};

test('label reads its words; the god command sends it as a world verb', () => {
  assert.deepEqual(partVerbOf('label', ['Cinema screen', '--here', 'Ada', '--box', '8,4,0.2', '--ahead', '6', '--alias', 'big screen', '--alias', 'the screen', '--as', 'eden:television']),
    { verb: 'label', here: 'Ada', box: '8,4,0.2', ahead: '6', as: 'eden:television', aliases: ['big screen', 'the screen'], name: 'Cinema screen' });
  for (const bad of [[], ['a', 'b'], ['--here', 'Ada']]) assert.throws(() => partVerbOf('label', bad), (e) => e.code === 'usage', bad.join(' '));
  assert.deepEqual(requestOf(['label', 'Screen', '--at', '1,0,2', '--in', 'aa-3']).req, { op: 'edit', world: { verb: 'label', at: '1,0,2', in: 'aa-3', name: 'Screen' } });
  assert.equal(requestOf(['check', 'label', 'Screen', '--at', '1,0,2', '--in', 'aa-3']).req.op, 'check');
});

test('where one stands: a Soul on its floor, facing its way, or coordinates on a floor, a room or the ground', () => {
  assert.deepEqual(standOf({ here: 'Ada' }, { nodes, rows }), { in: 'aa-3', at: [2000, 0, 3000], yaw: 90_000 });
  assert.deepEqual(standOf({ here: 's_ab' }, { nodes, rows }).in, 'aa-3');
  assert.equal(standOf({ here: 'Bo' }, { nodes, rows }).code, 'label.not-standing');
  assert.equal(standOf({ here: 'Cy' }, { nodes, rows }).code, 'label.no-soul');
  assert.deepEqual(standOf({ at: '1,0,-2.5', in: 'aa-3', yaw: String(-Math.PI / 2) }, { nodes }), { in: 'aa-3', at: [1000, 0, -2500], yaw: 270_000 });
  assert.equal(standOf({ at: '1,0,2', in: 'aa-4' }, { nodes }).code, 'label.where', 'not on a chair');
  assert.equal(standOf({ at: '1,0,2', in: 'aa-77' }, { nodes }).code, 'label.where');
  for (const w of [{}, { here: 'Ada', at: '1,0,2' }, { at: '1,2', in: 'aa-3' }, { at: '1,0,2' }, { here: 'Ada', yaw: '1' }]) assert.equal(standOf(w, { nodes, rows }).code, 'label.point', JSON.stringify(w));
});

test('the box is in the node frame, ahead of where one stands, resting on the floor; --as never borrows a seat', () => {
  assert.equal(boxOf({}), undefined);
  assert.deepEqual(boxOf({ box: '8,4,0.2', ahead: '6' }), [0, 2000, 6000, 4000, 2000, 100]);
  assert.deepEqual(boxOf({ box: '1,1,1' }), [0, 500, 1000, 500, 500, 500]);
  for (const w of [{ ahead: '2' }, { box: '1,1' }, { box: '0,1,1' }, { box: '1,1,1', ahead: '-1' }]) assert.equal(boxOf(w).code, 'label.box', JSON.stringify(w));
  assert.equal(asOf(undefined, entries), undefined);
  assert.equal(asOf('eden:television@ab12', entries), 'eden:television');
  assert.equal(asOf('eden:chair', entries).code, 'label.seat');
  assert.equal(asOf('eden:fridge', entries).code, 'label.as', 'not a kind of this world');
  assert.equal(asOf('eden:fridge', {}).code, 'label.as', 'no kinds in the home: a seat could not be told, so refused');
  assert.equal(asOf('eden:chair', {}).code, 'label.as', 'nor a chair');
  for (const bad of ['fridge', 'eden:part', 'Eden:TV']) assert.equal(asOf(bad, entries).code, 'label.as', bad);
});

test('a part is one place of eden:part: its words, its box, and what it borrows with no walk box and no slots', () => {
  const out = partOps('eden:part@p', { verb: 'label', name: ' Cinema screen ', at: '2,0,3', in: 'aa-3', yaw: String(Math.PI / 2), box: '8,4,0.2', ahead: '6', aliases: ['big screen', 'big screen'], what: 'Films are shown on it.', as: 'eden:television' }, { nodes, rows, entries });
  assert.deepEqual(out.ops, [{
    op: 'place', name: 1, kind: 'eden:part@p', in: 'aa-3', at: [2000, 0, 3000], yaw: 90_000,
    fields: { 4: { words: 'Cinema screen' }, 101: { words: 'big screen' }, 106: { words: 'Films are shown on it.' }, 108: [0, 2000, 6000, 4000, 2000, 100], 27: 'eden:television', 12: [], 13: [] },
  }]);
  assert.deepEqual(out.part, { in: 'aa-3', at: [2, 0, 3], yaw: 1.57, box: [0, 2, 6, 4, 2, 0.1], as: 'eden:television' });
  assert.equal(partOps('eden:part', { verb: 'label', name: 'Remote', here: 'Ada', as: 'eden:television' }, { nodes, rows, entries }).code, 'label.here-as', 'the world would judge the borrowed bounds over the Soul');
  const plainPart = partOps('eden:part@p', { verb: 'label', name: 'Ticket window', at: '0,0,0', in: 'aa-1' }, { nodes, rows });
  assert.deepEqual(plainPart.ops[0].fields, { 4: { words: 'Ticket window' } }, 'no box, no borrowed kind, no field 12');
  for (const w of [{ name: '' }, { name: 'a\nb' }, { name: 'x'.repeat(121) }, { name: 'ok', aliases: [''] }, { name: 'ok', what: 'x'.repeat(2001) }]) {
    assert.equal(partOps('eden:part', { verb: 'label', at: '0,0,0', in: 'aa-1', ...w }, { nodes }).code, 'label.words', JSON.stringify(w).slice(0, 40));
  }
});

test('a part never has slots: a borrowed shelf is lent its forms, not its shelf; its offers never sit or lie', () => {
  const shelf = partOps('eden:part@p', { verb: 'label', name: 'Swap shelf', at: '0,0,0', in: 'aa-3', as: 'eden:swap_shelf' }, { nodes, entries });
  assert.deepEqual(shelf.ops[0].fields, { 4: { words: 'Swap shelf' }, 27: 'eden:swap_shelf', 12: [], 13: [] });
  // A row whose kind is eden:part leaves out the moves its (borrowed) entry's slots would offer; another kind keeps them.
  const bench = { kind: 'eden:bench', slots: { 1: { posture: 'sit' }, 2: { posture: 'lie' } }, forms: { polish: {} } };
  assert.deepEqual(offersOf('aa-5', bench, { part: true }).map((o) => o.name), ['walk', 'polish']);
  assert.deepEqual(offersOf('aa-5', bench).map((o) => o.name), ['walk', 'sit', 'lie', 'polish']);
});
