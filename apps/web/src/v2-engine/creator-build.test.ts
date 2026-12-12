// 0.133 item 6: Build's place, move and remove from what the stream shows.
import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { ARRIVAL, arrivalSet, buildHeader, buildKinds, groundOf, isPlace, isThing, moveOp, placeMiddle, placeOp, placeUnder, removeOp, shortKind, spotIn, thingNear, thingOf, turnOp, watchHeader, type BuildNode } from './creator-build.ts';
import { entityId } from './creator-kinds.ts';

const S = '1a'.repeat(16), Q = 1 << 30, I: [number, number, number, number] = [Q, 0, 0, 0];
const HASH = '1220' + 'ab'.repeat(32);
const nodes = new Map<string, BuildNode>([
  [`${S}.1`, { id: `${S}.1`, kind: 'eden:world', parent: null, pos: [0, 0, 0], rot: I }],
  [`${S}.2`, { id: `${S}.2`, kind: 'eden:ground', parent: `${S}.1`, pos: [0, 0, 0], rot: I, tiles: [[0, 0]] }],
  [`${S}.3`, { id: `${S}.3`, kind: `eden:park_bench@${HASH}`, parent: `${S}.2`, pos: [4e6, 1e6, -2e6], rot: [0, 0, Q, 0], origin: 'e_bench1' }],
  [`${S}.4`, { id: `${S}.4`, kind: 'eden:humanoid@x', parent: `${S}.2`, pos: [4e6, 0, -2e6], rot: I, soul: 'soul-a' }],
  // a hut turned a quarter about +y, and a stool inside it, and one held in its slot
  [`${S}.5`, { id: `${S}.5`, kind: 'eden:hut@y', parent: `${S}.2`, pos: [10e6, 0, 0], rot: [Math.round(Q * Math.SQRT1_2), 0, Math.round(Q * Math.SQRT1_2), 0] }],
  [`${S}.6`, { id: `${S}.6`, kind: 'eden:stool@z', parent: `${S}.5`, pos: [1e6, 0, 0], rot: I }],
  [`${S}.7`, { id: `${S}.7`, kind: 'eden:cup@z', parent: `${S}.5`, pos: [0, 0, 0], rot: I, slot: 2 }],
  [`${S}.8`, { id: `${S}.8`, kind: 'souls:kind', parent: `${S}.1`, defines: `me:lamp@${HASH}` }],
  [`${S}.9`, { id: `${S}.9`, kind: 'eden:lawn@w', parent: `${S}.2`, pos: [0, 0, 0], rot: I, outline: [[0, 0], [1, 0], [1, 1]] }],
]);

test('the kinds offered are those of the things on the ground and the creator-defined, by full name; bodies, frames and areas are not things', () => {
  assert.deepEqual(buildKinds(nodes), ['eden:hut@y', `me:lamp@${HASH}`, `eden:park_bench@${HASH}`], 'what stands on the ground, not what is in a building');
  assert.equal(shortKind(`eden:park_bench@${HASH}`), 'park bench');
  assert.deepEqual([...nodes.values()].filter(isThing).map((n) => n.id.split('.')[1]), ['3', '5', '6', '7']);
});

test('a place goes on the open ground, at the clicked point in its frame, µm', () => {
  assert.equal(groundOf(nodes), `${S}.2`);
  assert.deepEqual(placeOp(nodes, `eden:park_bench@${HASH}`, [1.5, 0.25, -3]), { op: 'place', name: 1, kind: `eden:park_bench@${HASH}`, parent: `${S}.2`, at: { x: 1_500_000, y: 250_000, z: -3_000_000 } });
  assert.deepEqual(placeOp(new Map(), 'eden:x', [0, 0, 0]), { why: 'The world\'s ground is not loaded yet.' });
});

test('a move is in the thing\'s parent\'s frame and keeps its facing; one held in a slot is not moved', () => {
  assert.deepEqual(moveOp(nodes, `${S}.3`, [5, 1, -2]), { op: 'move', node: `${S}.3`, at: { x: 5e6, y: 1e6, z: -2e6 }, rot: [0, 0, Q, 0] });
  // the hut stands at x 10 turned +90° about y: the world's (10, 0, -1) is its (1, 0, 0)
  const at = spotIn(nodes, `${S}.5`, [10, 0, -1])!;
  assert.deepEqual([Math.round(at.x / 1000), Math.round(at.y / 1000), Math.round(at.z / 1000)], [1000, 0, 0]);
  assert.match((moveOp(nodes, `${S}.7`, [0, 0, 0]) as { why: string }).why, /held in a slot/);
  assert.match((moveOp(nodes, `${S}.4`, [0, 0, 0]) as { why: string }).why, /not in the world/, 'a Soul\'s body is never Build\'s');
  assert.deepEqual(removeOp(`${S}.3`), { op: 'remove', node: `${S}.3` });
});

test('a click names a thing by the entity the page draws it as, or by standing nearest', () => {
  assert.equal(thingOf(nodes, 'e_bench1'), `${S}.3`, 'the world\'s own thing by its origin');
  assert.equal(thingOf(nodes, entityId(`${S}.6`)), `${S}.6`, 'a creator\'s by the id made from its node');
  assert.equal(thingOf(nodes, entityId(`${S}.4`)), null);
  assert.equal(thingNear(nodes, [4.4, -2.2]), `${S}.3`);
  assert.equal(thingNear(nodes, [40, 40]), null);
});

test('#5006 row 9: a turn is one move where the thing stands, turned about +y; one held in a slot or a body is not turned', () => {
  // the bench stands a half turn about y; a quarter turn left more is three quarters (the sign rule's form)
  assert.deepEqual(turnOp(nodes, `${S}.3`, Math.PI / 2), { op: 'move', node: `${S}.3`, at: { x: 4e6, y: 1e6, z: -2e6 }, rot: [759250125, 0, -759250125, 0] });
  assert.deepEqual((turnOp(nodes, `${S}.6`, -Math.PI / 2) as { rot: number[] }).rot, [759250125, 0, -759250125, 0], 'in its parent\'s frame');
  assert.match((turnOp(nodes, `${S}.7`, 1) as { why: string }).why, /held in a slot/);
  assert.match((turnOp(nodes, `${S}.4`, 1) as { why: string }).why, /not in the world/, 'a Soul\'s body is never Build\'s');
});

test('#5006 row 7: the header Build reads the pinned kinds from is noted from the reader\'s pointer', () => {
  const fns: ((e: MessageEvent) => void)[] = [];
  const w = watchHeader({ addEventListener: (_t: 'message', f: (e: MessageEvent) => void) => { fns.push(f); } }, 'https://example.test/s/w/a/live/0/');
  fns[0]!({ data: { t: 'part', p: {} } } as MessageEvent);
  assert.equal(buildHeader(), null);
  fns[0]!({ data: { t: 'pointer', p: { header: `1220${'ab'.repeat(32)}` } } } as MessageEvent);
  assert.equal(buildHeader(), `https://example.test/s/w/headers/1220${'ab'.repeat(32)}`, 'where the worker reads it');
  fns[0]!({ data: { t: 'pointer', p: { header: '../x' } } } as MessageEvent);
  assert.match(buildHeader()!, /headers\/1220ab/, 'never a path from a message');
  assert.ok(w);
});

test('#5006: a place under the pointer is the smallest area on the open ground there, and New Souls arrive here names it on the root', () => {
  const big = { id: `${S}.10`, kind: 'eden:place@p', parent: `${S}.2`, outline: [[-20000, -20000], [20000, -20000], [20000, 20000], [-20000, 20000]] };
  const pond = { id: `${S}.11`, kind: 'eden:place@p', parent: `${S}.2`, outline: [[2000, 2000], [6000, 2000], [6000, 8000], [2000, 8000]], placeName: 'the pond' };
  const room = { id: `${S}.12`, kind: 'eden:room@r', parent: `${S}.5`, outline: [[0, 0], [4000, 0], [4000, 4000]] };
  const all = new Map<string, BuildNode>([...nodes, [big.id, big], [pond.id, pond], [room.id, room]]);
  assert.equal(placeUnder(all, [3, 5]), pond.id, 'the pond, not the field round it');
  assert.equal(placeUnder(all, [-10, 0]), big.id);
  assert.equal(placeUnder(all, [30, 0]), null);
  assert.ok(isPlace(all, pond) && !isPlace(all, room), 'a room\'s outline is not a place on the open ground');
  assert.deepEqual(placeMiddle(pond), [4, 5]);
  assert.deepEqual(arrivalSet(all, pond.id), { sets: [{ node: `${S}.1`, field: ARRIVAL, value: [Uint8Array.from(Array(16).fill(0x1a)), 11] }] });
  assert.match((arrivalSet(all, `${S}.3`) as { why: string }).why, /not a place/);
});

// K41 (#6097): naming from the page sends the creator command's own edits (K14's `name-place --area`, `about`).
const { NAMED, aboutSets, boxIn, boxOf, isNamedPlace, namePlaceOp, namingOf, placeKind, unnameSets, wordsValue } = await import('./creator-build.ts');
Object.assign(globalThis, { location: { origin: 'http://localhost:5960', pathname: '/w/dev/', search: '', hash: '', href: 'http://localhost:5960/w/dev/' } });
const { opValue, intentOf, ZERO } = await import('./creator-socket.ts');
// the creator command's own module (plain JS, no types), the reference the page's edits are held to: the client people
// are served (v2/client/release.json; #7364), fetched by hash and unpacked once (gh's sign-in or GH_TOKEN)
const { pinnedClient } = await import(new URL('../../../../tools/lib/pinned-client.mjs', import.meta.url).href) as { pinnedClient: () => Promise<{ module: (path: string) => Promise<unknown> }> };
const { placeOps } = await (await pinnedClient()).module('creator/places.mjs') as { placeOps: (kind: string, w: object, world: object) => unknown };
const { encode: cbor, decode: uncbor } = await import('cborg');

// a hall on the open ground, turned a quarter, its floor at level 1 and a stool on it; a bench on the ground
const PLACE = `eden:place@${HASH}`, H = Math.round(Q * Math.SQRT1_2);
const named = new Map<string, BuildNode>([
  [`${S}.1`, { id: `${S}.1`, kind: 'eden:world', parent: null, pos: [0, 0, 0], rot: I }],
  [`${S}.2`, { id: `${S}.2`, kind: 'eden:ground', parent: `${S}.1`, pos: [0, 0, 0], rot: I }],
  [`${S}.20`, { id: `${S}.20`, kind: 'eden:hall@h', parent: `${S}.2`, pos: [20e6, 0, 10e6], rot: [H, 0, H, 0] }],
  [`${S}.21`, { id: `${S}.21`, kind: 'eden:floor@f', parent: `${S}.20`, pos: [0, 3e6, 0], rot: I, fields: { 5: 1 } }],
  [`${S}.22`, { id: `${S}.22`, kind: 'eden:stool@z', parent: `${S}.21`, pos: [2e6, 0, 0], rot: I }],
  [`${S}.3`, { id: `${S}.3`, kind: `eden:park_bench@${HASH}`, parent: `${S}.2`, pos: [4e6, 0, -2e6], rot: I }],
]);
/** The same world as the creator's daemon exports it (ids `<scope>-<counter>`, poses µm). */
const exported = [...named.values()].map((n) => ({ id: n.id.replace('.', '-'), kind: n.kind, parent: n.parent?.replace('.', '-') ?? null,
  fields: n.fields ?? {}, ...(n.pos ? { pose: { at: n.pos, orientation: n.rot } } : {}) }));
/** K14's ops for `name-place`, as the daemon passes them to the wire (`batchOf`: `atUm` is `at`). */
const command = (w: Record<string, unknown>) => {
  const r = placeOps(PLACE, { verb: 'name-place', ...w }, { nodes: exported, ground: `${S}-2` }) as { ops: Record<string, unknown>[] };
  return r.ops.map(({ atUm, ...o }) => ({ ...o, at: atUm }));
};
const hexBytes = (h: string) => Uint8Array.from(h.match(/../g)!, (x) => parseInt(x, 16));
/** A JSON batch value as `replica` `field_value` writes it: words `{23: bytes}`, false 0, `{hex}` bytes. */
const wire = (v: unknown): unknown => Array.isArray(v) ? v.map(wire) : v === false ? 0 : v && typeof v === 'object'
  ? ('words' in v ? wordsValue(String((v as { words: string }).words)) : hexBytes(String((v as { hex: string }).hex))) : v;
/** The command's place op as `replica::edit::wire` writes it. */
const cliPlace = (o: Record<string, unknown>) => {
  const id = (t: unknown) => [hexBytes(String(t).split('-')[0]!), Number(String(t).split('-')[1])];
  const [plainKind, h] = String(o.kind).split('@');
  const s = o.support as { node: string };
  return new Map<number, unknown>([[1, 1], [2, o.name], [3, plainKind], [4, hexBytes(h!)], [5, id(o.in)],
    [6, new Map<number, unknown>([[1, o.at], [2, o.orientation], [3, new Map<number, unknown>([[1, 1], [2, id(s.node)], [3, 0]])]])],
    [8, new Map(Object.entries(o.fields as object).map(([k, v]) => [Number(k), wire(v)] as [number, unknown]).sort((a, b) => a[0] - b[0]))]]);
};
const bytesOf = (v: unknown) => uncbor(cbor(v), { useMaps: true });

test('K41: a box drawn on the open ground names a place with the same op as name-place --area', () => {
  const area = boxOf([3.004, 1], [-2, -4.5]);
  assert.deepEqual(area, [[-2, -4.5], [3, -4.5], [3, 1], [-2, 1]], 'corners to the centimetre, as --area takes them');
  assert.deepEqual(boxIn(named, area), {}, 'the bench is on the open ground');
  const w = { name: ' the green ', aliases: ['lawn', 'the lawn', 'lawn'], what: 'Where the bench is.' };
  const op = namePlaceOp(named, placeKind(named, [PLACE]), area, w, boxIn(named, area));
  assert.ok(!('why' in op));
  const cli = command({ name: w.name, aliases: w.aliases, what: w.what, area: JSON.stringify(area) });
  assert.equal(cli.length, 1);
  assert.deepEqual(bytesOf(opValue(op)), bytesOf(cliPlace(cli[0]!)), 'the page\'s place is the command\'s, field for field');
});

test('K41: a box round things on one storey of a building names the building and its level, as --in --level', () => {
  const area = boxOf([19, 7], [21, 9.5]); // the stool, inside the turned hall: (20, 3, 8) in the world
  assert.deepEqual(boxIn(named, area), { in: `${S}.20`, level: 1 });
  const w = { name: 'the cinema', aliases: [], what: '' };
  const op = namePlaceOp(named, PLACE, area, w, boxIn(named, area));
  const cli = command({ name: w.name, area: JSON.stringify(area), in: `${S}-20`, level: '1' });
  assert.deepEqual(bytesOf(opValue(op as never)), bytesOf(cliPlace(cli[0]!)));
  assert.deepEqual(boxIn(named, boxOf([0, -5], [30, 20])), {}, 'a box holding the bench and the stool is on the open ground');
});

test('K41: a thing or a place clicked is renamed, redescribed or cleared with about\'s sets; a named place is removed whole', () => {
  const was = { name: 'the green', aliases: ['lawn'], what: 'Grass.' };
  assert.deepEqual(aboutSets(`${S}.3`, { name: 'the green', aliases: ['lawn'], what: 'Grass.' }, was), { why: 'Nothing changed.' });
  assert.deepEqual(aboutSets(`${S}.3`, { name: 'the common', aliases: [], what: '' }, was), { sets: [
    { node: `${S}.3`, field: NAMED.NAME, value: wordsValue('the common') },
    { node: `${S}.3`, field: NAMED.ALIASES, value: 0 },
    { node: `${S}.3`, field: NAMED.WHAT, value: 0 },
  ] }, 'about --title "the common" --alias (none) --what \'\'');
  assert.match((aboutSets(`${S}.3`, { name: 'two\nlines', aliases: [], what: '' }, was) as { why: string }).why, /one line/);
  assert.deepEqual(unnameSets(`${S}.3`), { sets: [4, 101, 106].map((field) => ({ node: `${S}.3`, field, value: 0 })) }, 'about --clear, --what \'\'');
  const green: BuildNode = { id: `${S}.30`, kind: PLACE, parent: `${S}.2`, outline: [[0, 0], [1000, 0], [1000, 1000]], texts: { 4: 'the green', 101: 'lawn\nthe lawn', 106: 'Grass.' } };
  const all = new Map([...named, [green.id, green]]);
  assert.deepEqual(namingOf(green), { name: 'the green', aliases: ['lawn', 'the lawn'], what: 'Grass.' }, 'read from the words the stream carries');
  assert.ok(isNamedPlace(all, green) && !isNamedPlace(all, named.get(`${S}.3`)!));
  assert.equal(placeKind(all), PLACE, 'the kind a named place already has');
  assert.equal(placeKind(named), 'eden:place', 'else the world\'s pinned one');
});

/** The replica's own encoding (the creator's daemon sends `wireEdit`'s bytes), when a built package is named. */
const PKG = process.env.SOULS_REPLICA_PKG;
test('K41: the page\'s edit intent carries the same batch the daemon\'s wireEdit makes', { skip: PKG ? false : 'SOULS_REPLICA_PKG names no replica package' }, async () => {
  const { readFileSync } = await import('node:fs');
  const replica = await import(`${PKG}/replica.js`);
  replica.initSync({ module: readFileSync(`${PKG}/replica_bg.wasm`) });
  const scope = Uint8Array.from(Array(16).fill(0x2b));
  const area = boxOf([19, 7], [21, 9.5]), w = { name: 'the cinema', aliases: ['pictures'], what: 'Films on Fridays.' };
  const page = intentOf([scope, 7], 1, ZERO, { ops: [namePlaceOp(named, PLACE, area, w, boxIn(named, area)) as never] });
  const json = JSON.stringify(command({ name: w.name, aliases: w.aliases, what: w.what, area: JSON.stringify(area), in: `${S}-20`, level: '1' }));
  const basis = cbor(ZERO); // a version's bytes, as the daemon passes its basis
  const daemon = uncbor(replica.wireEdit(scope, 7n, true, 1n, basis, json), { useMaps: true }) as Map<number, unknown>;
  const batch = (m: Map<number, unknown>) => bytesOf((m.get(4) as Map<number, unknown>).get(1));
  assert.deepEqual(batch(page), batch(daemon), 'name-place: one batch, the same');
  const set = aboutSets(`${S}.3`, { name: 'the bench', aliases: [], what: 'Sit.' }, { name: '', aliases: [], what: '' });
  const about = JSON.stringify([{ op: 'set', node: `${S}-3`, field: 4, value: { words: 'the bench' } }, { op: 'set', node: `${S}-3`, field: 106, value: { words: 'Sit.' } }]);
  assert.deepEqual(batch(intentOf([scope, 7], 2, ZERO, set as never)), batch(uncbor(replica.wireEdit(scope, 7n, true, 2n, basis, about), { useMaps: true }) as Map<number, unknown>), 'about --title --what');
});
