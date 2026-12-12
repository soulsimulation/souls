// C05 (#5345): the camera's world facts, read from the page's stream records: small records in the shape the stream
// worker posts them (worker.ts `nodeRec`), and the links as the replica's node query lists them (key 9).
import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { NodeRec, PartRec, SnapshotRec } from '../v2-engine/source/source.ts';
import { publicLinks } from '../v2-engine/source/source.ts';
import { boxOf, WorldFacts } from './world-facts.ts';

const Q = 2 ** 30;
const node = (id: string, kind: string, parent: string | null, extra: Partial<NodeRec> = {}): NodeRec =>
  ({ id, kind, parent, slot: null, pos: [0, 0, 0], rot: [Q, 0, 0, 0], at: null, ...extra });
const part = (n: number, nodes: NodeRec[], extra: Partial<PartRec> = {}): PartRec =>
  ({ number: n, from: n * 1e6, to: (n + 1) * 1e6, nodes, removed: [], samples: [], hash: true, ...extra });
const crew = (role: string, body: string) => ({ role, body, soul: `soul-${body}`, link: `l-${body}`, intent: `i-${body}` });

// A building whose floor 0 holds two rooms side by side, the second turned a quarter about the vertical; a bench
// outside, a balloon on a course, three bodies.
const world: SnapshotRec = { removed: [], nodes: [
  node('ground', 'eden:ground@1', null),
  node('house', 'core/cottage@3', 'ground', { solids: [[0, 0, 4000, 3000, 0, 0, 5000, 0, 0]], placeName: 'Rose cottage' }),
  node('f0', 'eden:floor@1', 'house', { fields: { 5: 0 } }),
  node('f1', 'eden:floor@1', 'house', { fields: { 5: 1 } }),
  node('kitchen', 'eden:room@1', 'f0', { pos: [-2_000_000, 0, 0], outline: [[-2000, -3000], [2000, -3000], [2000, 3000], [-2000, 3000]], placeName: 'Kitchen' }),
  node('parlour', 'eden:room@1', 'f0', { pos: [2_000_000, 0, 0], rot: [Math.round(Q * Math.SQRT1_2), 0, Math.round(Q * Math.SQRT1_2), 0], outline: [[-3000, -2000], [3000, -2000], [3000, 2000], [-3000, 2000]], placeName: 'Parlour' }),
  node('bench', 'core/bench@1', 'ground', { solids: [[0, 0, 900, 250, 90_000, 0, 450, 0, 0]], slots: [[0, -400, 450, 0, 0, 1]] }),
  node('balloon', 'core/balloon@1', 'ground', { solids: [[0, 0, 1000, 1000, 0, 0, 12_000, 0, 0]], scale: 2_000_000, course: new Uint8Array([1]) }),
  node('a', 'souls:body@1', 'ground', { soul: 'soul-a' }),
  node('b', 'souls:body@1', 'ground', { soul: 'soul-b' }),
  node('c', 'souls:body@1', 'f0', { soul: 'soul-c', pos: [-1_000_000, 0, 500_000] }),
] };

test('membership: the activity node and the member links together, roles from the node, state from field 2', () => {
  const f = new WorldFacts();
  f.snapshot(world);
  const v0 = f.version;
  f.part(part(1, [
    node('dance', 'souls:dance@abc', 'ground', { crewMembers: [crew('lead', 'a')], fields: { 2: 1 } }),
    node('a', 'souls:body@1', 'ground', { soul: 'soul-a', links: [['souls:member', 'dance']] }),
  ]));
  assert.ok(f.version > v0);
  assert.deepEqual(f.of('a')!.activities.map((x) => [x.id, x.name, x.started, x.members.map((m) => [m.body, m.role])]),
    [['dance', 'dance', false, [['a', 'lead']]]]);
  // b joins: its link arrives with it, the node's rows after; until then b is a member without a role
  f.part(part(2, [node('b', 'souls:body@1', 'ground', { soul: 'soul-b', links: [['souls:member', 'dance']] })]));
  assert.deepEqual(f.activity('dance')!.members.map((m) => [m.body, m.role]), [['a', 'lead'], ['b', null]]);
  f.part(part(3, [node('dance', 'souls:dance@abc', 'ground', { crewMembers: [crew('lead', 'a'), crew('follow', 'b')], fields: { 2: 2 } })]));
  assert.equal(f.activity('dance')!.started, true);
  assert.deepEqual(f.partners('a'), ['b']);
  // a leaves: its link and its row go
  f.part(part(4, [node('dance', 'souls:dance@abc', 'ground', { crewMembers: [crew('follow', 'b')], fields: { 2: 2 } }),
    node('a', 'souls:body@1', 'ground', { soul: 'soul-a' })]));
  assert.deepEqual(f.of('a')!.activities, []);
  assert.deepEqual(f.partners('b'), []);
  // the node removed: nothing names it
  f.part(part(5, [node('b', 'souls:body@1', 'ground', { soul: 'soul-b' })], { removed: ['dance'] }));
  assert.equal(f.activity('dance'), null);
});

test('an activity whose node is private is still known from the member links, without kind or roles', () => {
  const f = new WorldFacts();
  f.snapshot(world);
  f.part(part(1, [node('a', 'souls:body@1', 'ground', { soul: 'soul-a', links: [['souls:member', 'secret']] }),
    node('b', 'souls:body@1', 'ground', { soul: 'soul-b', links: [['souls:member', 'secret']] })]));
  assert.deepEqual(f.activity('secret'), { id: 'secret', kind: null, name: null, started: null,
    members: [{ body: 'a', role: null, soul: 'soul-a' }, { body: 'b', role: null, soul: 'soul-b' }] });
});

test('a link read from the other end (the thing, the activity) names the same body', () => {
  const f = new WorldFacts();
  f.snapshot(world);
  f.part(part(1, [node('bench', 'core/bench@1', 'ground', { solids: [[0, 0, 900, 250, 0, 0, 450, 0, 0]], links: [['souls:reserves', 'b']] })]));
  assert.equal(f.of('b')!.reserved!.id, 'bench');
  assert.equal(f.of('bench')!.reserved, null);
});

test('reservation from souls:reserves, known before the body arrives, gone with the link', () => {
  const f = new WorldFacts();
  f.snapshot(world);
  assert.equal(f.of('a')!.reserved, null);
  f.part(part(1, [node('a', 'souls:body@1', 'ground', { soul: 'soul-a', pos: [9_000_000, 0, 0], links: [['souls:reserves', 'bench']] })]));
  const { pose, ...reserved } = f.of('a')!.reserved!;
  assert.deepEqual(reserved, { id: 'bench', kind: 'core/bench@1', box: boxOf([[0, 0, 900, 250, 90_000, 0, 450, 0, 0]]) });
  assert.ok(pose && pose.p.length === 3, 'the reserved thing has its place in the world (C15)');
  assert.equal(f.of('a')!.ride, null, 'walking to it, not on it');
  f.part(part(2, [node('a', 'souls:body@1', 'bench', { soul: 'soul-a', slot: 0, links: [['souls:reserves', 'bench']] })]));
  { const { pose, frame, ...ride } = f.of('a')!.ride!;
    assert.deepEqual(ride, { id: 'bench', kind: 'core/bench@1', slot: 0, moving: false, course: false, seat: false, box: boxOf([[0, 0, 900, 250, 90_000, 0, 450, 0, 0]]) });
    assert.ok(pose && frame, 'where it was placed, and its parent frame'); }
  f.part(part(3, [node('a', 'souls:body@1', 'ground', { soul: 'soul-a' })]));
  assert.equal(f.of('a')!.reserved, null);
  assert.equal(f.of('a')!.ride, null);
});

test('a ride is the thing the body is a child of; on a course it moves; its size is its solids, scaled', () => {
  const f = new WorldFacts();
  f.snapshot(world);
  f.part(part(1, [node('b', 'souls:body@1', 'balloon', { soul: 'soul-b', slot: 2 })]));
  { const { pose, frame, ...ride } = f.of('b')!.ride!;
    assert.deepEqual(ride, { id: 'balloon', kind: 'core/balloon@1', slot: 2, moving: true, course: true, seat: false, box: { cx: 0, cz: 0, hx: 2000, hz: 2000, y0: 0, y1: 24_000 } });
    assert.ok(pose && frame); }
  // a sample moves it back onto the ground between records
  f.part(part(2, [], { samples: [['b', 'ground', null, 2_500_000, 1, 2, 3]] }));
  assert.equal(f.of('b')!.ride, null);
});

test('place: the floor it stands on, its level and building, and the room whose outline holds it', () => {
  const f = new WorldFacts();
  f.snapshot(world);
  assert.deepEqual(f.of('c')!.place, { floor: 'f0', level: 0, room: 'kitchen', roomName: 'Kitchen', building: 'house', buildingName: 'Rose cottage' });
  // the parlour is turned a quarter: its 6 m by 4 m outline covers 4 m in x and 6 m in z on the floor
  f.part(part(1, [], { samples: [['c', 'f0', null, 1_500_000, 3_500_000, 0, 2_800_000]] }));
  assert.equal(f.of('c')!.place.room, 'parlour');
  assert.equal(f.roomAt('f0', 3_500, 2_800), 'parlour');
  assert.equal(f.roomAt('f0', 4_500, 0), null, 'outside the turned outline');
  f.part(part(2, [], { samples: [['c', 'f1', null, 2_500_000, 0, 3_000_000, 0]] }));
  assert.deepEqual(f.of('c')!.place, { floor: 'f1', level: 1, room: null, roomName: null, building: 'house', buildingName: 'Rose cottage' });
  assert.deepEqual(f.of('a')!.place, { floor: null, level: null, room: null, roomName: null, building: null, buildingName: null });
  // a body sitting on a thing in a room: the room through the thing
  f.part(part(3, [node('chair', 'core/chair@1', 'kitchen'), node('c', 'souls:body@1', 'chair', { soul: 'soul-c', slot: 0 })]));
  assert.equal(f.of('c')!.place.room, 'kitchen');
  assert.equal(f.of('c')!.place.floor, 'f0');
});

test('conversation: the newest private conversation a body spoke or heard in, members and time; never words', () => {
  const f = new WorldFacts();
  f.snapshot(world);
  const turn = (speaker: string, at: number, conversation: string, members: string[]) =>
    ({ speaker, at, length: 0, reach: 0, ref: `private:${conversation}`, words: null, private: { conversation, members } });
  f.part(part(1, [], { said: [turn('a', 1_000, 'c1', ['b'])] }));
  assert.deepEqual(f.of('b')!.conversation, { id: 'c1', members: ['a', 'b'], at: 1_000 });
  assert.deepEqual(f.partners('a'), ['b']);
  f.part(part(2, [], { said: [turn('b', 2_000, 'c2', ['c'])] }));
  assert.equal(f.of('b')!.conversation!.id, 'c2');
  assert.equal(f.of('a')!.conversation!.id, 'c1');
});

test('answers are cached until something changes, and nothing changes when nothing came', () => {
  const f = new WorldFacts();
  f.snapshot(world);
  const v = f.version, first = f.of('a');
  assert.equal(f.of('a'), first);
  f.part(part(1, []));
  assert.equal(f.version, v);
  assert.equal(f.of('a'), first);
  assert.equal(f.of('nobody'), null);
});

test('publicLinks keeps public member and reserves links, and kinds\' own links (#6484)', () => {
  const id = (n: number) => [new Uint8Array(16).fill(1), n];
  const key = (v: unknown) => `k${(v as [Uint8Array, number])[1]}`;
  const everyone = new Map([[1, 1]]), some = new Map([[1, 2]]);
  assert.deepEqual(publicLinks([
    [id(1), 'souls:member@1', id(5), everyone],
    [id(2), 'souls:reserves', id(6), everyone],
    [id(3), 'souls:body-of', id(7), everyone],
    [id(4), 'souls:member', id(8), some],
    [id(9), 'souls:member', 'not an id', everyone],
    [id(10), 'eden:player', id(11), everyone],
    [id(12), 'eden:player', id(13), some],
  ], (v) => { if (!Array.isArray(v)) throw Error('id'); return key(v); }), [['souls:member', 'k5'], ['souls:reserves', 'k6'], ['eden:player', 'k11']]);
  assert.equal(publicLinks([], key), undefined);
  assert.equal(publicLinks(undefined, key), undefined);
});

test('#6510 A1: a state change, an added node and a removed node are each told once; the first look tells none', () => {
  const f = new WorldFacts();
  f.snapshot({ removed: [], nodes: [...world.nodes, node('lamp', 'core/lamp@1', 'ground', { pos: [4_000_000, 0, 2_000_000], fields: { 3: 0 } })] });
  assert.deepEqual(f.changesSince(-1), [], 'the first snapshot is no change');
  const v0 = f.version;
  // the lamp is lit; a crate is set down; the bench is taken away; a body walks and the balloon moves on (place is not state)
  f.part(part(1, [
    node('lamp', 'core/lamp@1', 'ground', { pos: [4_000_000, 0, 2_000_000], fields: { 3: 1 } }),
    node('crate', 'core/crate@1', 'ground', { pos: [-3_000_000, 0, 1_000_000] }),
    node('a', 'souls:body@1', 'ground', { soul: 'soul-a', pos: [1_000_000, 0, 0] }),
    node('balloon', 'core/balloon@1', 'ground', { pos: [0, 5_000_000, 0], solids: [[0, 0, 1000, 1000, 0, 0, 12_000, 0, 0]], scale: 2_000_000, course: new Uint8Array([1]) }),
  ], { removed: ['bench'] }));
  const c = f.changesSince(v0);
  assert.deepEqual(c.map((x) => [x.id, x.what]).sort(), [['bench', 'removed'], ['crate', 'added'], ['lamp', 'state']]);
  assert.deepEqual(c.find((x) => x.id === 'lamp')!.place, [4, 0, 2], 'where it stands, metres');
  const v1 = f.version;
  // the same records again, and a text whose words were not known yet: nothing new
  f.part(part(2, [node('lamp', 'core/lamp@1', 'ground', { pos: [4_000_000, 0, 2_000_000], fields: { 3: 1 }, texts: { 9: null } })]));
  f.part(part(3, [node('lamp', 'core/lamp@1', 'ground', { pos: [4_000_000, 0, 2_000_000], fields: { 3: 1 }, texts: { 9: 'Open' } })]));
  assert.deepEqual(f.changesSince(v1), [], 'unchanged records and words come to light are no change');
  assert.equal(f.changesSince(v0).length, 3, 'each told once');
  f.part(part(4, [node('lamp', 'core/lamp@1', 'ground', { pos: [4_000_000, 0, 2_000_000], fields: { 3: 1 }, texts: { 9: 'Closed' } })]));
  assert.deepEqual(f.changesSince(f.version - 1).map((x) => x.what), ['state'], 'a text that changed is a change');
});

test('#6510: a first part with no snapshot before it is the first look; changes are kept 30 s and 200 at most', () => {
  const f = new WorldFacts();
  f.part(part(0, world.nodes));
  assert.deepEqual(f.changesSince(-1), []);
  const many = Array.from({ length: 300 }, (_, i) => node(`t${i}`, 'core/stone@1', 'ground'));
  f.part(part(1, many));
  assert.equal(f.changesSince(-1).length, 200);
  f.part(part(40, [node('late', 'core/stone@1', 'ground')]));
  assert.deepEqual(f.changesSince(-1).map((x) => x.id), ['late'], 'older than 30 s of world time: let go');
});

test('#6510: a field set the part names is a change though the thing\'s record is not sent again', () => {
  const f = new WorldFacts();
  f.snapshot({ removed: [], nodes: [...world.nodes, node('lamp', 'core/lamp@1', 'ground', { pos: [4_000_000, 0, 2_000_000] })] });
  f.part(part(1, []));
  const v = f.version;
  f.part(part(2, [], { happened: [{ at: 2_000_000, node: 'lamp', field: 28, to: 1 }, { at: 2_000_000, node: 'a', name: 'pressed' }] }));
  assert.deepEqual(f.changesSince(v).map((x) => [x.id, x.what, x.place]), [['lamp', 'state', [4, 0, 2]]], 'a named event alone, or a body, is not');
});

test('#6510: a big whole number in a record is state like any other, and never stops a part being read', () => {
  const f = new WorldFacts();
  const big = (v: bigint) => node('clock', 'core/clock@1', 'ground', { fields: { 4: v } as unknown as NodeRec['fields'] });
  f.snapshot({ removed: [], nodes: [...world.nodes, big(1n << 60n)] });
  f.part(part(1, []));
  const v = f.version;
  f.part(part(2, [big((1n << 60n) + 1n), node('crate', 'core/crate@1', 'ground')]));
  assert.deepEqual(f.changesSince(v).map((x) => [x.id, x.what]).sort(), [['clock', 'state'], ['crate', 'added']]);
});

test('#6510: a change is placed when the world\'s root above the ground is not held', () => {
  const f = new WorldFacts();
  f.snapshot({ removed: [], nodes: [node('ground', 'eden:ground@1', 'root', { pos: [1_000_000, 0, 0] })] });
  f.part(part(1, [node('shrub', 'core/shrub@1', 'ground', { pos: [4_000_000, 0, 6_000_000] })]));
  assert.deepEqual(f.changesSince(-1).map((c) => c.place), [[5, 0, 6]]);
});

test('#6484: a thing\'s link ends and holders, by the entity the page draws it as, read from either end', async () => {
  const { entityId } = await import('../v2-engine/entity-id.ts');
  const f = new WorldFacts();
  f.snapshot({ removed: [], nodes: [
    node('ground', 'eden:ground@1', null),
    node('band', 'eden:band@9', 'ground', { pos: [2_000_000, 0, 0], links: [['eden:player', 'b1'], ['eden:leader', 'b3']] }),
    node('piano', 'eden:piano@1', 'ground', { origin: 'e_piano1', links: [['eden:player', 'aa.7']] }),
    node('b1', 'souls:body@1', 'ground', { soul: 'soul-aa-7', pos: [1_000_000, 0, 0] }),
    node('b2', 'souls:body@1', 'ground', { soul: 'soul-b2', links: [['eden:player', 'band']] }),
    node('b3', 'souls:body@1', 'ground', { soul: 'soul-b3' }),
    node('guitar', 'eden:guitar@1', 'b2', { origin: 'e_guitar1' }),
    node('harp', 'eden:harp@1', 'ground', { origin: 'e_harp1' }),
  ] });
  assert.deepEqual(f.ends(entityId('band'), 'player')?.sort(), ['b1', 'b2'], 'its own record and the body\'s');
  assert.deepEqual(f.ends(entityId('band'), 'leader'), ['b3']);
  assert.deepEqual(f.ends(entityId('band'), 'listener'), []);
  assert.equal(f.ends('e_nothing', 'player'), null);
  assert.deepEqual(f.holders('e_piano1'), ['b1'], 'a link from a Soul names its body');
  assert.deepEqual(f.holders('e_guitar1'), ['b2'], 'held in the hand');
  assert.deepEqual(f.holders('e_harp1'), []);
  assert.deepEqual(f.at('b1'), [1, 0, 0]);
  f.part(part(1, [], { removed: ['b2'] }));
  assert.deepEqual(f.ends(entityId('band'), 'player'), ['b1']);
});

test('#6832: a thing\'s looks table and state as the world publishes them, whatever the page draws it with', async () => {
  const { entityId } = await import('../v2-engine/entity-id.ts');
  const entry = (o: unknown) => new TextEncoder().encode(JSON.stringify({ format: 'souls-entry/1', ...(o as object) }));
  const linkRow = { do: 'sound', sound: 'tune', field: 'playing', at: { true: 700, false: 0 }, tune_from: 'tune', link: 'player', reach_mm: 24000 };
  const moodRow = { do: 'sound', sound: 'tune', mood: 'calm', mode: 'loop', field: 'music', at: { calm: 700 }, reach_mm: 18000 };
  const f = new WorldFacts();
  f.snapshot({ removed: [], nodes: [
    node('ground', 'eden:ground@1', null),
    node('k1', 'souls:kind@1', null, { defines: 'eden:stand@9', entry: entry({ state: { tune: { n: 28, type: 'enum', values: ['none', 'waltz'], default: 'none' }, playing: { n: 29, type: 'bool', default: false }, words: { n: 30, type: 'text' } }, looks: { table: [linkRow] } }) }),
    node('k3', 'souls:kind@1', null, { defines: 'eden:lamp@1', entry: entry({ state: { lit: { n: 28, type: 'bool' } }, looks: { table: [{ do: 'show', part: 'bulb', field: 'lit' }] } }) }),
    node('stand', 'eden:stand@9', 'ground', { pos: [2_000_000, 0, 0], fields: { 28: 'eden:waltz', 29: 1 } }),
    node('piano', 'eden:keys@1', 'ground', { origin: 'e_keys1', pos: [0, 0, 3_000_000], fields: { 28: 'eden:calm' } }),
    node('lamp', 'eden:lamp@1', 'ground', { origin: 'e_lamp1', fields: { 28: 1 } }),
  ] });
  assert.deepEqual(f.sounders(), [entityId('stand')], 'a lamp\'s table makes no sound; the keys\' kind is not told yet');
  const stand = f.looks(entityId('stand'))!;
  assert.deepEqual(stand.table, [linkRow]);
  assert.deepEqual(stand.state, { tune: 'waltz', playing: true }, 'enum by its plain name, bool from 1; no text field');
  assert.deepEqual(stand.values('tune'), ['none', 'waltz']);
  assert.deepEqual(stand.at, [2, 0, 0]);
  assert.equal(f.looks('e_lamp1'), null);
  assert.equal(f.looks('e_keys1'), null);
  // a kind told after its things: they sound from then on
  f.part(part(1, [node('k2', 'souls:kind@1', null, { defines: 'eden:keys@1', entry: entry({ state: { music: { n: 28, type: 'enum', values: ['silent', 'calm'], default: 'silent' } }, looks: { table: [moodRow] } }) })]));
  assert.deepEqual([...f.sounders()].sort(), [entityId('stand'), 'e_keys1'].sort());
  assert.deepEqual(f.looks('e_keys1')!.state, { music: 'calm' });
  f.part(part(2, [node('piano', 'eden:keys@1', 'ground', { origin: 'e_keys1', fields: {} })]));
  assert.deepEqual(f.looks('e_keys1')!.state, { music: 'silent' }, 'a field cleared reads its default');
  f.part(part(3, [], { removed: ['stand'] }));
  assert.deepEqual(f.sounders(), ['e_keys1']);
  assert.equal(f.looks(entityId('stand')), null);
});

test('#6832: a thing whose kind the stream does not define reads the page\'s content entry, by its own kind or the one it borrows', async () => {
  const { setKindEntries } = await import('../v2-engine/kind-entries.ts');
  const moodRow = { do: 'sound', sound: 'tune', mood: 'calm', mode: 'loop', field: 'music', at: { calm: 700 }, reach_mm: 18000 };
  const harp = new TextEncoder().encode(JSON.stringify({ format: 'souls-entry/1', state: { music: { n: 28, type: 'enum', values: ['silent', 'calm'], default: 'silent' } }, looks: { table: [moodRow] } }));
  const f = new WorldFacts();
  f.snapshot({ removed: [], nodes: [
    node('ground', 'eden:ground@1', null),
    node('h1', 'eden:harp@4', 'ground', { origin: 'e_harp1', fields: { 28: 'eden:calm' } }),
    node('h2', 'core/harp@1', 'ground', { origin: 'e_harp2', fields: { 27: 'eden:harp@4' } }),
  ] });
  try {
    assert.deepEqual(f.sounders(), [], 'no entries yet');
    setKindEntries(new Map([['eden:harp', harp]]));
    assert.deepEqual([...f.sounders()].sort(), ['e_harp1', 'e_harp2']);
    assert.deepEqual(f.looks('e_harp1')!.state, { music: 'calm' });
    assert.deepEqual(f.looks('e_harp2')!.state, { music: 'silent' });
    assert.deepEqual(f.looks('e_harp2')!.table, [moodRow]);
  } finally { setKindEntries(new Map()); }
});
