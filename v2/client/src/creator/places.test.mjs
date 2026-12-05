// K14 (#6064): a creator names a place, also a room inside a building, by things, by a Soul standing there or by
// coordinates; the place is an `eden:place` under the open ground with its words, outline and building; it goes and
// moves with its building; and a Soul's copy finds it by its name and by an alias once the world's record arrives.
import test from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { encode } from '../history/day.mjs';
import { rememberPublicWords, rowsOf } from '../brief/copy.mjs';
import { find } from '../find/find.mjs';
import { F, placeOps, placeVerbOf, pointed, withRiders } from './places.mjs';
import { put } from './things.mjs';
import { aboutOps, requestOf } from './souls-god.mjs';

const S = 'ab'.repeat(16), id = (n) => `${S}-${n}`;
const I = [2 ** 30, 0, 0, 0];
const turned = (yaw) => [Math.round(Math.cos(yaw / 2) * 2 ** 30), 0, Math.round(Math.sin(yaw / 2) * 2 ** 30), 0];
const on = (parent, at, q = I) => ({ frame: id(parent), at, orientation: q, support: { which: 1, node: id(parent), height: 0 } });
const node = (n, parent, kind, fields, pose) => ({ id: id(n), kind, parent: parent === null ? null : id(parent), fields, ...(pose ? { pose } : {}) });

/** Mars in small: a mesh building at (100, 50) m with two floors and no rooms; a projector and two seats on the
 *  ground floor, a lamp upstairs, a bench on the open ground; a Soul standing on the ground floor. */
function world() {
  return [
    node(0, null, 'souls:place', {}),
    node(1, 0, 'eden:ground@x', { 24: 64000, 25: [] }, on(0, [0, 0, 0])),
    node(2, 1, 'eden:building@x', {}, on(1, [100e6, 0, 50e6])),
    node(3, 2, 'eden:floor@x', { 5: 0 }, on(2, [0, 0, 0])),
    node(4, 2, 'eden:floor@x', { 5: 1 }, on(2, [0, 4e6, 0])),
    node(5, 3, 'eden:projector@x', {}, on(3, [-4e6, 0, -2e6])),
    node(6, 3, 'eden:chair@x', {}, on(3, [2e6, 0, 3e6])),
    node(7, 3, 'eden:chair@x', {}, on(3, [4e6, 0, 3e6])),
    node(8, 4, 'eden:lamp@x', {}, on(4, [0, 0, 0])),
    node(9, 1, 'eden:bench@x', {}, on(1, [10e6, 0, 10e6])),
  ];
}
const rows = [{ id: id(20), name: 'Oriel', soul: 's_oriel', parent: id(3), pos: [1e6, 0, 1e6] }, { id: id(6), name: 'seat 1' }];
const W = { nodes: world(), rows, ground: id(1) };
const m = (pts) => pts.map(([x, z]) => [x * 1000, z * 1000]);

test('the words: a name first, then one way to point; reshape takes a place\'s id and no words', () => {
  assert.deepEqual(placeVerbOf('name-place', ['Cinema', '--around', id(5), id(7), '--alias', 'movie theater', '--alias', 'theatre', '--what', 'Films on Friday nights.']),
    { verb: 'name-place', name: 'Cinema', around: [id(5), id(7)], what: 'Films on Friday nights.', aliases: ['movie theater', 'theatre'] });
  assert.deepEqual(placeVerbOf('reshape', [id(30), '--here', 'Oriel', '--size', '8,6']), { verb: 'reshape', ref: id(30), here: 'Oriel', size: '8,6' });
  assert.deepEqual(requestOf(['name-place', 'Tool camp', '--rect', '40,-12,18,14']).req, { op: 'edit', world: { verb: 'name-place', name: 'Tool camp', rect: '40,-12,18,14' } });
  assert.equal(requestOf(['check', 'name-place', 'Tool camp', '--rect', '40,-12,18,14']).req.op, 'check');
  for (const bad of [[], ['--around', id(5)], ['a', 'b', '--rect', '1,1,1,1']]) assert.throws(() => placeVerbOf('name-place', bad), (e) => e.code === 'usage');
  assert.throws(() => placeVerbOf('reshape', [id(30), '--rect', '1,1,2,2', '--alias', 'x']), (e) => e.code === 'usage');
});

test('by things: the box round them, padded 1.5 m, in the world\'s frame, with their building and storey', () => {
  assert.deepEqual(pointed({ around: [id(5), id(6), id(7)] }, W), { area: [[94.5, 46.5], [105.5, 46.5], [105.5, 54.5], [94.5, 54.5]], in: id(2), level: 0 });
  assert.deepEqual(pointed({ around: [id(9)], pad: '2' }, W).area, [[8, 8], [12, 8], [12, 12], [8, 12]], 'on the open ground: no building');
  assert.equal(pointed({ around: [id(9)] }, W).in, undefined);
  // two storeys of one building: every storey; a building and the open ground: refused
  assert.deepEqual(pointed({ around: [id(5), id(8)] }, W).in, id(2));
  assert.equal(pointed({ around: [id(5), id(8)] }, W).level, undefined);
  assert.equal(pointed({ around: [id(5), id(9)] }, W).code, 'place.apart');
  assert.equal(pointed({ around: [id(5), 'nothing-1'] }, W).code, 'place.where');
});

test('by a Soul standing there: a box round its point on its floor; by coordinates with a building and a level', () => {
  assert.deepEqual(pointed({ here: 'Oriel', size: '8,6' }, W), { area: [[97, 48], [105, 48], [105, 54], [97, 54]], in: id(2), level: 0 });
  assert.deepEqual(pointed({ here: 's_oriel' }, W).area, [[98, 48], [104, 48], [104, 54], [98, 54]]);
  assert.equal(pointed({ here: 'Nobody' }, W).code, 'place.no-soul');
  assert.deepEqual(pointed({ rect: '100,50,10,8', in: id(2), level: '1' }, W), { area: [[95, 46], [105, 46], [105, 54], [95, 54]], in: id(2), level: 1 });
  assert.deepEqual(pointed({ rect: '100,50,10,8', in: id(2) }, W).in, id(2));
  assert.equal(pointed({ rect: '100,50,10,8', in: id(2), level: '3' }, W).code, 'place.level');
  assert.equal(pointed({ rect: '100,50,10,8', level: '1' }, W).code, 'place.level');
  assert.equal(pointed({ rect: '100,50,10,8', in: id(9) }, W).code, 'place.not-a-building');
  for (const two of [{ rect: '1,1,1,1', here: 'Oriel' }, {}, { around: [id(5)], in: id(2) }, { here: 'Oriel', pad: '1' }]) assert.equal(pointed(two, W).code, 'place.point');
});

test('the place is an eden:place under the open ground: name, aliases and description as words, outline, area, building', () => {
  const w = placeVerbOf('name-place', ['Cinema', '--around', id(5), id(6), id(7), '--alias', 'movie theater', '--alias', 'theatre', '--what', 'Films are shown here on Friday nights.']);
  const r = placeOps('eden:place@1220aa', w, W);
  assert.equal(r.ops.length, 1);
  const [op] = r.ops;
  assert.equal(op.op, 'place');
  assert.equal(op.kind, 'eden:place@1220aa');
  assert.equal(op.in, id(1), 'under the open ground, never the building');
  assert.deepEqual(op.fields, {
    [F.NAME]: { words: 'Cinema' },
    [F.ALIASES]: { words: 'movie theater\ntheatre' },
    [F.WHAT]: { words: 'Films are shown here on Friday nights.' },
    [F.IN]: [[{ hex: S }, 2], 0],
    [F.OUTLINE]: m([[94.5, 46.5], [105.5, 46.5], [105.5, 54.5], [94.5, 54.5]]),
    20: 'eden:area',
  });
  // the answer: its outline, size, building and storey, and what it now holds (the three things and the Soul)
  assert.deepEqual(r.place.size, [11, 8]);
  assert.deepEqual(r.place.holds.things.map((t) => t.id).sort(), [id(5), id(6), id(7), id(20)].sort());
  assert.equal(r.place.holds.things.find((t) => t.id === id(6)).name, 'seat 1');
  assert.match(r.says, /^named Cinema: 11 x 8 m round 100, 50.5 in .* level 0, holding 4$/);
  // the lamp upstairs is inside the outline but not on its storey; open ground: no 107
  assert.equal(r.place.holds.things.some((t) => t.id === id(8)), false);
  assert.equal(placeOps('eden:place', placeVerbOf('name-place', ['Tool camp', '--rect', '40,-12,18,14']), W).ops[0].fields[F.IN], undefined);
  for (const [words, code] of [[['a\nb', '--rect', '1,1,1,1'], 'place.words'], [['x'.repeat(121), '--rect', '1,1,1,1'], 'place.words'], [['ok', '--rect', '1,1,1,1', '--what', 'y'.repeat(2001)], 'place.words']]) {
    assert.equal(placeOps('eden:place', placeVerbOf('name-place', words), W).code, code);
  }
  // a flat ground holds no tiles: the node of kind *:ground is the open ground
  assert.equal(placeOps('eden:place', placeVerbOf('name-place', ['ok', '--rect', '1,1,1,1']), { ...W, ground: undefined }).ops[0].in, id(1));
  assert.equal(placeOps('eden:place', placeVerbOf('name-place', ['ok', '--rect', '1,1,1,1']), { ...W, nodes: W.nodes.filter((n) => n.id !== id(1)), ground: undefined }).code, 'place.no-ground');
});

const withPlace = (fields) => [...world(), node(30, 1, 'eden:place@x', { 11: m([[94, 46], [106, 46], [106, 54], [94, 54]]), 20: 'eden:area', ...fields }, on(1, [0, 0, 0]))];

test('reshape redraws the outline and building; rename and redescribe are about\'s words', () => {
  const nodes = withPlace({ 107: [{ id: id(2) }, 0] });
  const r = placeOps('eden:place', placeVerbOf('reshape', [id(30), '--rect', '20,20,4,4']), { ...W, nodes });
  assert.deepEqual(r.ops, [{ op: 'set', node: id(30), field: 11, value: m([[18, 18], [22, 18], [22, 22], [18, 22]]) }, { op: 'set', node: id(30), field: 107, value: false }]);
  assert.equal(r.place.id, id(30));
  assert.deepEqual(placeOps('eden:place', placeVerbOf('reshape', [id(30), '--around', id(8)]), { ...W, nodes }).ops[1], { op: 'set', node: id(30), field: 107, value: [[{ hex: S }, 2], 1] });
  assert.equal(placeOps('eden:place', placeVerbOf('reshape', [id(9), '--rect', '1,1,1,1']), W).code, 'place.where');
  assert.deepEqual(aboutOps([id(30), '--title', 'Picture house', '--what', 'Closed on Mondays.']), [
    { op: 'set', node: id(30), field: 4, value: { words: 'Picture house' } },
    { op: 'set', node: id(30), field: 106, value: { words: 'Closed on Mondays.' } },
  ]);
  assert.deepEqual(aboutOps([id(30), '--what', '']), [{ op: 'set', node: id(30), field: 106, value: false }]);
  assert.throws(() => aboutOps([id(30), '--what', 'z'.repeat(2001)]), (e) => e.code === 'usage');
});

test('a place goes and moves with the building its field 107 names, in the same batch', () => {
  const nodes = withPlace({ 107: [{ id: id(2) }, 0] });
  assert.deepEqual(withRiders(nodes, [{ op: 'remove', node: id(2) }]), [{ op: 'remove', node: id(2) }, { op: 'remove', node: id(30) }]);
  assert.deepEqual(withRiders(nodes, [{ op: 'remove', node: id(2) }, { op: 'remove', node: id(30) }]).length, 2, 'never twice');
  // moved 10 m east (mm, as move --at writes it): the outline 10 m east
  assert.deepEqual(withRiders(nodes, [{ op: 'move', node: id(2), at: [110000, 0, 50000] }])[1], { op: 'set', node: id(30), field: 11, value: m([[104, 46], [116, 46], [116, 54], [104, 54]]) });
  // turned a half turn in place (µm, as move --by writes it): the outline turns round the building's point
  const half = withRiders(nodes, [{ op: 'move', node: id(2), atUm: [100e6, 0, 50e6], orientation: turned(Math.PI) }])[1].value;
  assert.deepEqual(half, m([[106, 54], [94, 54], [94, 46], [106, 46]]));
  // other nodes, and places on the open ground, are left alone
  const plain = [{ op: 'remove', node: id(9) }, { op: 'move', node: id(5), at: [0, 0, 0] }];
  assert.deepEqual(withRiders(nodes, plain), plain);
  assert.deepEqual(withRiders(withPlace({}), [{ op: 'remove', node: id(2) }]), [{ op: 'remove', node: id(2) }]);
});

test('a building turned 33 degrees moved with --at faces as the world puts it: no turn, its places turned with it', () => {
  const yaw = (33 * Math.PI) / 180, from = { x: 100, z: 50, yaw };
  const local = [[-3, -2], [3, -2], [3, 2], [-3, 2]];
  const ring = local.map(([x, z]) => put(from, x, z)).map((q) => [Math.round(q.x * 1000), Math.round(q.z * 1000)]);
  const nodes = [...world().map((n) => (n.id === id(2) ? { ...n, pose: on(1, [100e6, 0, 50e6], turned(yaw)) } : n)),
    node(30, 1, 'eden:place@x', { 11: ring, 20: 'eden:area', 107: [{ id: id(2) }, 0] }, on(1, [0, 0, 0]))];
  // move --at writes no orientation: the world's spot_of gives the identity, so the building no longer turns
  const [, set] = withRiders(nodes, [{ op: 'move', node: id(2), at: [110000, 0, 50000] }]);
  const want = local.map(([x, z]) => [Math.round((110 + x) * 1000), Math.round((50 + z) * 1000)]);
  set.value.forEach((p, i) => p.forEach((v, k) => assert.ok(Math.abs(v - want[i][k]) <= 1, `${p} is ${want[i]}`)));
  // with its turn written (move --by keeps it): the outline only moves
  const [, kept] = withRiders(nodes, [{ op: 'move', node: id(2), atUm: [110e6, 0, 50e6], orientation: turned(yaw) }]);
  kept.value.forEach((p, i) => p.forEach((v, k) => assert.ok(Math.abs(v - (ring[i][k] + (k === 0 ? 10000 : 0))) <= 1)));
});

test('a place in a building that stands in another (a kiosk on a hall\'s floor) rides with the outer one', () => {
  const nodes = [...world(),
    node(40, 3, 'eden:kiosk@x', {}, on(3, [0, 0, 0])),
    node(41, 40, 'eden:floor@x', { 5: 0 }, on(40, [0, 0, 0])),
    node(42, 1, 'eden:place@x', { 11: m([[99, 49], [101, 49], [101, 51], [99, 51]]), 20: 'eden:area', 107: [{ id: id(40) }, 0] }, on(1, [0, 0, 0]))];
  assert.deepEqual(withRiders(nodes, [{ op: 'remove', node: id(2) }]), [{ op: 'remove', node: id(2) }, { op: 'remove', node: id(42) }]);
  assert.deepEqual(withRiders(nodes, [{ op: 'move', node: id(2), at: [105000, 0, 50000] }])[1], { op: 'set', node: id(42), field: 11, value: m([[104, 49], [106, 49], [106, 51], [104, 51]]) });
  // the kiosk itself moved: the same; something beside it moved: nothing
  assert.deepEqual(withRiders(nodes, [{ op: 'move', node: id(40), at: [0, 0, 2000] }])[1].value, m([[99, 51], [101, 51], [101, 53], [99, 53]]));
  assert.equal(withRiders(nodes, [{ op: 'remove', node: id(5) }]).length, 1);
});

test('a Soul\'s copy finds the named place by its name and by an alias once the world\'s record and words arrive', () => {
  const w = placeVerbOf('name-place', ['Cinema', '--around', id(5), id(6), id(7), '--alias', 'movie theater', '--what', 'Films on Friday nights.']);
  const [op] = placeOps('eden:place@1220aa', w, W).ops;
  // The world commits it: each words value is kept in its text store and the field names it ({21: id}); the record
  // and the words come to every Soul's daemon together (key 27 of the records answer), as `about` does today.
  const scope = Buffer.from(S, 'hex');
  const words = [];
  const fields = new Map(Object.entries(op.fields).map(([k, v]) => {
    if (v?.words) { words.push([[scope, 100 + words.length], Buffer.from(v.words)]); return [Number(k), new Map([[21, words.at(-1)[0]]])]; }
    return [Number(k), v];
  }).filter(([k]) => k !== F.IN && k !== F.OUTLINE));
  const raw = encode(new Map([[1, [scope, 31]], [2, op.kind], [3, [scope, 1]], [5, new Map([[1, 1]])], [6, fields], [10, []]]));
  const hash = `1220${createHash('sha256').update(raw).digest('hex')}`;
  const copy = { roots: () => JSON.stringify({ 0: hash }), record: (h) => (h === hash ? raw : undefined) };
  rememberPublicWords(copy, encode(new Map([[22, [raw]], [27, words]])));
  const all = () => rowsOf(copy).values();
  assert.equal(find(all(), 'cinema').found[0]?.id, id(31));
  assert.equal(find(all(), 'movie theater').found[0]?.id, id(31));
  assert.equal(find(all(), 'movie theater').found[0]?.name, 'Cinema');
});
