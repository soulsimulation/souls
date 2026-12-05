// #4175: a v2 body in a slot sits (or lies) there in the take, stands when it leaves; a thing in its hand is its prop.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { sampleTake } from '../../../../mars/viewer/engine/take/replay.ts';
import type { Take } from '../../../../mars/viewer/engine/take/types.ts';
import { PEOPLE, templateNameFor } from '../../../../mars/viewer/app/engine-view/people-light.ts';
import { entityOf, V2Bridge } from './bridge.ts';
import { TICK_US } from './takes.ts';
import { bodySlotsOf, bodiesUrl, catalogueOf, defaultLookOf, entityWithLook, heldAt, legacyBodyOf, lookBodyOf, LOOKS, postureOf, propOf, seatOf } from './take-bodies.ts';
import { lookBody } from '../humanoid/look.ts';
import { PROPS, carriedProp, carrySide } from '../../../../mars/viewer/app/engine-view/activity-poses.ts';

const E = entityWithLook('v2_b_7', defaultLookOf('b.7'));

const Q = 2 ** 30, T0 = 1_000_000_000_000;
const node = (id: string, kind: string, parent: string | null, pos: [number, number, number], extra: object = {}) =>
  ({ id, kind, parent, slot: null as number | null, pos, rot: [Q, 0, 0, 0] as [number, number, number, number], at: null, ...extra });
const world = node('w.0', 'souls:place@1', null, [0, 0, 0]);
// a chair 2 m east with a seat 450 mm up; a bed 5 m east with a slot 600 mm up; a cup on the ground
const chair = node('w.3', 'eden:chair@1', 'w.0', [2_000_000, 0, 0], { slots: [[0, 0, 450, 0, 0, 1]] });
const bed = node('w.4', 'eden:bed@2', 'w.0', [5_000_000, 0, 0], { slots: [[0, 0, 600, 0, 0, 1]] });
const cup = node('w.5', 'eden:cup@1', 'w.0', [1_000_000, 0, 1_000_000]);
const body = node('b.7', 'souls:body@1', 'w.0', [0, 0, 0], { soul: 'soul-abc-7', name: 'Ada', at: T0 });
const part = (n: number, nodes: object[] = [], samples: [string, string, number | null, number, number, number, number][] = []) =>
  ({ t: 'part' as const, p: { number: n, from: T0 + n * 500_000, to: T0 + (n + 1) * 500_000, nodes, removed: [], samples } as never });
const on = (b: V2Bridge, s: number) => {
  const tick = T0 / TICK_US + Math.round(s / 0.05), c = b.view.takes.chunks.find((x) => x.fromTick <= tick && tick < x.toTick)!;
  return sampleTake(c.take as unknown as Take, (tick - c.fromTick) * 0.05).entities[E];
};

test('a body in a chair\'s slot is drawn sitting at the seat\'s height, feet on the floor, and stands when it leaves', () => {
  const b = new V2Bridge({ rulesVersion: 'test/1' });
  b.receive({ t: 'snapshot', s: { nodes: [world, chair, { ...body, pos: [2_000_000, 0, 0] }], removed: [] } as never });
  b.receive(part(0));
  b.receive(part(1));
  b.receive(part(2, [{ ...body, parent: 'w.3', slot: 0, pos: [0, 0, 0] }])); // sits at 1 s
  b.receive(part(3));
  b.receive(part(4, [{ ...body, parent: 'w.0', slot: null, pos: [2_500_000, 0, 0] }])); // stands at 2 s, beside it
  for (let n = 5; n < 14; n++) b.receive(part(n));
  assert.equal(on(b, 0.5).activity, 'idle');
  const seated = on(b, 1.5);
  assert.equal(seated.activity, 'sit');
  assert.equal(seated.state.seatHeight, 0.45);
  assert.deepEqual(seated.p.map((x) => +x.toFixed(3)), [2, 0, 0], 'the take has the feet on the floor under the seat');
  const up = on(b, 3);
  assert.equal(up.activity, 'idle');
  assert.ok(!up.state.seatHeight, 'standing, no seat height');
});

test('a body in a bed\'s slot is drawn lying', () => {
  const b = new V2Bridge({ rulesVersion: 'test/1' });
  b.receive({ t: 'snapshot', s: { nodes: [world, bed, { ...body, parent: 'w.4', slot: 0, pos: [0, 0, 0] }], removed: [] } as never });
  for (let n = 0; n < 10; n++) b.receive(part(n));
  const lying = on(b, 0.5);
  assert.equal(lying.activity, 'lie');
  assert.equal(lying.state.seatHeight, 0.6);
});

test('a thing in a body\'s frame is drawn in its hand while held, and gone when put down', () => {
  const b = new V2Bridge({ rulesVersion: 'test/1' });
  b.receive({ t: 'snapshot', s: { nodes: [world, cup, body], removed: [] } as never });
  b.receive(part(0));
  b.receive(part(1));
  b.receive(part(2, [{ ...cup, parent: 'b.7', pos: [300_000, 1_000_000, 0] }])); // picked up at 1 s
  b.receive(part(3));
  b.receive(part(4, [{ ...cup, parent: 'w.0', pos: [500_000, 0, 0] }])); // put down at 2 s
  for (let n = 5; n < 14; n++) b.receive(part(n));
  assert.equal(on(b, 0.5).state.prop, undefined, 'empty hands before');
  assert.equal(on(b, 1.5).state.prop, 'cup');
  assert.ok(!on(b, 2.5).state.prop, 'empty hands after');
  assert.ok(!on(b, 3).state.prop, 'and in the chunks after');
});

test('the pure parts: seats, postures, props and what is held when', () => {
  assert.deepEqual(seatOf('eden:bench@3', [1, 0, 420, 0, 0, 2]), { height: 420, lie: false });
  // the fountain's rim seat 1 (core-fountain@2's row, as the import writes it): sat on at the rim's height
  assert.deepEqual(seatOf('eden:fountain@1', [1, 1925, 575, 0, 90000, 1]), { height: 575, lie: false });
  assert.equal(seatOf('eden:hammock@1', [0, 0, 900, 0, 0, 1]).lie, true);
  assert.equal(seatOf('eden:sleeping_mat@1', [0, 0, 40, 0, 0, 1]).lie, true, 'a sleeping mat is lain on');
  assert.equal(seatOf('eden:bedside-table@1', [0, 0, 600, 0, 0, 1]).lie, false, 'a bedside table is not a bed');
  assert.equal(postureOf(null), null);
  assert.equal(postureOf({ height: 400, lie: true }), 'lie');
  assert.equal(propOf('eden:tea-cup@1'), 'cup');
  assert.equal(propOf('eden:paperback_book@2'), 'book');
  assert.equal(propOf('eden:crate@1'), 'tool');
  assert.equal(propOf('eden:basket@1'), 'basket', 'a basket is drawn as one, not as a tool');
  assert.equal(propOf('eden:dumbbell_2kg@1'), 'dumbbell');
  const held = [{ at: 10, prop: 'cup' }, { at: 20, prop: null }];
  assert.deepEqual([5, 10, 15, 20, 25].map((t) => heldAt(held, t)), [null, 'cup', 'cup', null, null]);
});

test('a body with no body kind is the same default person on both pages', () => {
  // the v2 page's BODIES (crowd/bodies.ts), its people in its order, and its id hash (FNV-1a), which picks a default
  // person by `hash(id) % defaults`: pinned here (X1), so this needs nothing from v2/web
  const v2Bodies = ['casual', 'punk', 'woman'];
  const v2Hash = (x: string) => { let h = 2166136261; for (let i = 0; i < x.length; i++) h = Math.imul(h ^ x.charCodeAt(i), 16777619); return h >>> 0; };
  assert.deepEqual([...LOOKS], v2Bodies, 'the v2 page\'s people, in its order');
  assert.deepEqual([...LOOKS], [...PEOPLE], 'the old page\'s people, in the same order');
  for (let i = 0; i < 300; i++) {
    const id = `${(i * 7919).toString(16)}.${i}`, v2Look = v2Bodies[v2Hash(id) % v2Bodies.length];
    assert.equal(defaultLookOf(id), v2Look);
    assert.equal(templateNameFor(entityWithLook(entityOf(id), v2Look), PEOPLE), v2Look, `body ${id}`);
  }
});

test('a body kind is drawn in the old page\'s record of the same body, from the world\'s catalogue', () => {
  const pip = { family: 'floater', type: 'ceramic', model: 'pip', modelUrl: '/world-assets/pip.glb', radius: 0.35, hoverHeight: 1.45 };
  const h = 'ab'.repeat(32), catalogue = [{ hash: h, legacy: [pip] }, { hash: 'cd'.repeat(32), legacy: [null] }];
  assert.deepEqual(legacyBodyOf(h, new Map(catalogue.map((c) => [c.hash, c]))), pip);
  assert.equal(legacyBodyOf('cd'.repeat(32), new Map(catalogue.map((c) => [c.hash, c]))), null, 'a default body stays the default person');
  const b = new V2Bridge({ rulesVersion: 'test/1' });
  b.looks(catalogue);
  b.receive({ t: 'snapshot', s: { nodes: [world, { ...body, body: h }], removed: [] } as never });
  for (let n = 0; n < 10; n++) b.receive(part(n));
  const take = b.view.takes.chunks[0].take as unknown as Take & { finalState: { entities: Record<string, { body?: unknown }> } };
  assert.deepEqual(take.finalState.entities[entityOf('b.7')].body, pip);
  assert.deepEqual(sampleTake(take, 0.5).entities[entityOf('b.7')].state.body, pip, 'and in its state, which the page reads first');
});

test('V3: a Soul\'s own look (field 33) is drawn as the old page\'s humanoid look from its params; a worn kind wins', () => {
  const punk = '{"preset":"punk"}', mine = '{"frame":"fem","hair":"bob","skin":"#a0785a"}';
  assert.deepEqual(lookBodyOf(punk), lookBody({ preset: 'punk' }));
  assert.equal((lookBodyOf(mine) as { family?: string }).family, 'humanoid');
  assert.notDeepEqual(lookBodyOf(mine), lookBodyOf(punk), 'two looks, two bodies');
  for (const bad of [undefined, '', 'not json', '[1]', '{"hair":"no-such-hair"}']) assert.equal(lookBodyOf(bad), null, String(bad));
  const b = new V2Bridge({ rulesVersion: 'test/1' });
  b.receive({ t: 'snapshot', s: { nodes: [world, { ...body, look: mine }], removed: [] } as never });
  for (let n = 0; n < 10; n++) b.receive(part(n));
  const take = b.view.takes.chunks[0].take as unknown as Take & { finalState: { entities: Record<string, { body?: unknown }> } };
  assert.deepEqual(take.finalState.entities[entityOf('b.7')].body, lookBodyOf(mine), 'drawn in its own look');
  // A body that wears a kind by hash is drawn in that kind (G2 refuses a look on it; a worn hash always wins).
  const pip = { family: 'floater', type: 'ceramic', model: 'pip' }, h = 'ab'.repeat(32);
  const w = new V2Bridge({ rulesVersion: 'test/1' });
  w.looks([{ hash: h, legacy: [pip] }]);
  w.receive({ t: 'snapshot', s: { nodes: [world, { ...body, body: h, look: mine }], removed: [] } as never });
  for (let n = 0; n < 10; n++) w.receive(part(n));
  const worn = w.view.takes.chunks[0].take as unknown as Take & { finalState: { entities: Record<string, { body?: unknown }> } };
  assert.deepEqual(worn.finalState.entities[entityOf('b.7')].body, pip);
});

test('the catalogue is read from the v2 body assets the page names, and a body kind takes its look once it is in', () => {
  assert.equal(bodiesUrl('/v2/assets/bodies/'), '/v2/assets/bodies/bodies.json');
  for (const bad of ['https://elsewhere.example/assets/', '//elsewhere.example/', '/v2/../x/', '/v2/assets', 7, null]) assert.equal(bodiesUrl(bad), null, String(bad));
  const h = 'ef'.repeat(32), pip = { family: 'floater', model: 'pip', modelUrl: '/world-assets/pip.glb' };
  assert.deepEqual(catalogueOf({ format: 'souls/bodies/1', bodies: [{ hash: h, preset: 'pip', legacy: [pip] }, { hash: 'nope' }, null] }), [{ hash: h, preset: 'pip', legacy: [pip] }]);
  assert.equal(catalogueOf({ format: 'other', bodies: [] }), null);
  assert.equal(catalogueOf(null), null);
  // the catalogue arrives after the body is first drawn: chunks from then on carry its look
  const b = new V2Bridge({ rulesVersion: 'test/1' });
  b.receive({ t: 'snapshot', s: { nodes: [world, { ...body, body: h }], removed: [] } as never });
  for (let n = 0; n < 7; n++) b.receive(part(n));
  const before = b.view.takes.chunks.length;
  b.looks(catalogueOf({ format: 'souls/bodies/1', bodies: [{ hash: h, legacy: [pip] }] })!);
  for (let n = 7; n < 12; n++) b.receive(part(n));
  const looks = b.view.takes.chunks.map((c) => (c.take as { finalState: { entities: Record<string, { body?: unknown }> } }).finalState.entities[entityOf('b.7')].body);
  assert.ok(before > 0 && looks.slice(0, before).every((x) => x === undefined), 'before: the default person');
  assert.ok(looks.length > before && looks.slice(before).every((x) => JSON.stringify(x) === JSON.stringify(pip)), 'after: its own look');
});

test('a sit that moves the record into a seat with no motion sample is drawn seated; an unplaceable frame is named', () => {
  const b = new V2Bridge({ rulesVersion: 'test/1' });
  b.receive({ t: 'snapshot', s: { nodes: [world, chair, { ...body, pos: [2_000_000, 0, 0] }], removed: [] } as never });
  b.receive(part(0, [], [['b.7', 'w.0', null, T0 + 200_000, 2_000_000, 0, 0]])); // its newest motion sample, at 0.2 s
  b.receive(part(1));
  // at 1 s the sit moves its record into the chair's slot; `at` is still its newest motion sample's time (0.2 s)
  b.receive(part(2, [{ ...body, parent: 'w.3', slot: 0, pos: [0, 0, 0], at: T0 + 200_000 }]));
  for (let n = 3; n < 12; n++) b.receive(part(n));
  assert.equal(on(b, 0.5).activity, 'idle');
  assert.equal(on(b, 1.5).activity, 'sit', 'seated from the part that moved it');
  assert.equal(on(b, 3).activity, 'sit', 'and while it stays');
  assert.equal(b.view.unplaced, 0);
  // a sample in a frame the copy does not hold is not drawn, and the page can say which
  b.receive(part(12, [], [['b.7', 'w.99', 2, T0 + 6_100_000, 0, 0, 0]]));
  assert.equal(b.view.unplaced, 1);
  assert.deepEqual(b.view.unplacedFrames, ['w.99/2 (not in the public copy)']);
});

test('K2: a walk to a seat and the sit in one part is drawn seated, not standing on the walk\'s last sample', () => {
  const b = new V2Bridge({ rulesVersion: 'test/1' });
  b.receive({ t: 'snapshot', s: { nodes: [world, chair, body], removed: [] } as never });
  b.receive(part(0));
  b.receive(part(1));
  // one part: the walk's samples to the chair (1.0 to 1.4 s), and the sit's record in its slot (`at`: its newest sample)
  const walk = [0, 1, 2, 3, 4].map((k): [string, string, number | null, number, number, number, number] => ['b.7', 'w.0', null, T0 + 1_000_000 + k * 100_000, 500_000 * k, 0, 0]);
  b.receive(part(2, [{ ...body, parent: 'w.3', slot: 0, pos: [0, 0, 0], at: T0 + 1_400_000 }], walk));
  for (let n = 3; n < 12; n++) b.receive(part(n));
  assert.equal(on(b, 1.2).activity, 'walk');
  assert.equal(on(b, 2).activity, 'sit', 'seated once there');
  assert.equal(on(b, 2).state.seatHeight, 0.45);
  assert.equal(on(b, 4).activity, 'sit', 'and while it stays');
});

test('V5: a state that lists a seated body before its chair (a history bundle\'s) draws it seated, not nowhere', () => {
  const b = new V2Bridge({ rulesVersion: 'test/1' });
  // as history.ts replays a bundle: its whole state in one part, the body ahead of the chair it sits in, no motion
  b.receive(part(0, [{ ...body, parent: 'w.3', slot: 0, pos: [0, 0, 0] }, world, chair]));
  for (let n = 1; n < 10; n++) b.receive(part(n));
  assert.equal(b.view.unplaced, 0, 'its frame was found');
  const seated = on(b, 1);
  assert.equal(seated?.activity, 'sit');
  assert.deepEqual(seated.p.map((x) => +x.toFixed(3)), [2, 0, 0]);
});

test('every prop the page hands the old renderer is one it draws; a held book is carried closed and read open', () => {
  for (const k of ['book', 'cup', 'mug', 'plate', 'hammer', 'tulip', 'basket', 'letter', 'pen', 'brush', 'spoon', 'bread', 'apple', 'guitar', 'dumbbell_2kg'])
    assert.ok((PROPS as readonly string[]).includes(propOf(`eden:${k}@1`)), `${k}: ${propOf(`eden:${k}@1`)}`);
  assert.equal(carriedProp('book', 'idle'), 'tome');
  assert.equal(carriedProp('book', 'walk'), 'tome', 'walking with it, the book is closed');
  assert.equal(carriedProp('book', 'read'), 'book', 'read, it is open in both hands');
  assert.equal(carriedProp('cup', 'idle'), 'cup');
  assert.equal(carrySide('plate'), 'left');
  assert.equal(carrySide('tome'), 'right');
});

const entryNode = (kind: string, entry: unknown) => node('entry.1', 'souls:kind', null, [0, 0, 0], { defines: kind, entry: new TextEncoder().encode(JSON.stringify(entry)) });

test('declared standing slots retain their actual platform root; physical role slots are not seats', () => {
  const kind = 'example:platform@1', entry = { owner: 'thing', roles: { speaker: {} }, slots: { item: { admits: 'thing', at_mm: [0, 0, 0] }, podium: { admits: 'body', at_mm: [100, 100, -350] } } };
  assert.deepEqual(bodySlotsOf(entry), [{ row: [2, 100, 100, -350, 0, 1], posture: 'stand' }]);
  const b = new V2Bridge({ rulesVersion: 'test/1' });
  // No field-13 coordinates: as with the lecture, the entry must supply its declared place. Body precedes definition.
  b.receive({ t: 'snapshot', s: { nodes: [world, node('lectern.1', kind, world.id, [2_000_000, 0, 0]), { ...body, parent: 'lectern.1', slot: 2, pos: [0, 0, 0] }, entryNode(kind, entry)], removed: [] } } as never);
  for (let n = 0; n < 10; n++) b.receive(part(n));
  const standing = on(b, .5);
  assert.equal(standing.activity, 'idle');
  assert.equal(standing.state.seatHeight, undefined);
  assert.deepEqual(standing.p, [2.1, .1, -.35], 'the entry slot is a transform, not a cosmetic body offset');
});

test('declared sit and lie take precedence over kind names and preserve recorded slot coordinates', () => {
  for (const [posture, kind, activity] of [['sit', 'example:bed', 'sit'], ['lie', 'example:chair', 'lie']] as const) {
    const b = new V2Bridge({ rulesVersion: 'test/1' });
    const entry = { owner: 'thing', slots: { place: { admits: 'body', posture, at_mm: [100, 200, 300] } } };
    b.receive({ t: 'snapshot', s: { nodes: [world, entryNode(kind, entry), node('place.1', kind, world.id, [2_000_000, 0, 0], { slots: [[1, 0, 450, 0, 90000, 1]] }), { ...body, parent: 'place.1', slot: 1, pos: [0, 0, 0] }], removed: [] } } as never);
    for (let n = 0; n < 10; n++) b.receive(part(n));
    const resting = on(b, .5);
    assert.equal(resting.activity, activity);
    assert.equal(resting.state.seatHeight, .45);
    assert.deepEqual(resting.p, [2, 0, 0], 'recorded coordinates take precedence over entry defaults');
  }
});

test('canonical body resources require the exact verified companion; defaults and digest mismatches stay unknown', async () => {
  const { createHash } = await import('node:crypto');
  const { loadBodyResources, legacyBodyOf, bodyResources, catalogueOf } = await import('./take-bodies.ts');
  const raw = JSON.stringify({kind:'body:declared', kindHash:'ab'.repeat(32), resources:[['souls:hand-left',2,7],['souls:hand-right',2,4]]});
  const hash = 'ab'.repeat(32), entryHash = createHash('sha256').update(raw).digest('hex');
  const row = { hash, entry:'declared.json', entryHash, legacy:[{family:'humanoid'}] };
  const read = (async () => new Response(raw)) as typeof fetch;
  const inline=catalogueOf({format:'souls/bodies/1',bodies:[{...row,resources:[['souls:hand-left',2,99]]}]})!;
  assert.equal(inline[0].resources,undefined,'unverified catalogue metadata cannot preempt companion verification');
  assert.equal(legacyBodyOf(hash,new Map(inline.map(r=>[r.hash,r])))?.nativeResources,undefined);
  const nested=catalogueOf({format:'souls/bodies/1',bodies:[{...row,legacy:[{family:'humanoid',nativeResources:[['souls:hand-left',2,99]],nativeKindHash:hash,nativeBody:'unverified'}]}]})!;
  const cleanLook=legacyBodyOf(hash,new Map(nested.map(r=>[r.hash,r])))!;
  for(const name of ['nativeResources','nativeKindHash','nativeBody'])assert.equal(cleanLook[name],undefined,'legacy look cannot supply '+name);
  const verifiedNested=await loadBodyResources(nested,'/',read);
  assert.deepEqual(legacyBodyOf(hash,new Map(verifiedNested.map(r=>[r.hash,r])))?.nativeResources,[['souls:hand-left',2,7],['souls:hand-right',2,4]],'only verified companion can replace malicious legacy metadata');
  const failed=await loadBodyResources(inline,'/',(async()=>new Response('',{status:404})) as typeof fetch);
  assert.equal(legacyBodyOf(hash,new Map(failed.map(r=>[r.hash,r])))?.nativeResources,undefined,'failed companion never revives unverified inline metadata');
  const loaded = await loadBodyResources([row], '/assets/bodies/', read);
  assert.deepEqual(loaded[0].resources,[['souls:hand-left',2,7],['souls:hand-right',2,4]]);
  const catalog = new Map(loaded.map(r => [r.hash,r]));
  assert.equal(legacyBodyOf(undefined,catalog),null,'native default is not a catalogue kind');
  assert.equal(legacyBodyOf('cd'.repeat(32),catalog),null,'no crossrevision lookup');
  assert.deepEqual(legacyBodyOf(hash,catalog)?.nativeResources,loaded[0].resources);
  assert.equal((await loadBodyResources([{...row,entryHash:'00'.repeat(32)}], '/', read))[0].resources,undefined);
  assert.equal(bodyResources([['souls:hand-left',2,7],['souls:hand-right',2,7]]),undefined,'ambiguous slot');
});

test('#5068: a default body\'s hands are the world\'s default family\'s, never guessed', async () => {
  const { defaultHandsOf } = await import('./take-bodies.ts');
  const family = { kind: 'souls:humanoid@1', resources: [{ name: 'souls:leg-left', class: 1 as const }, { name: 'souls:hand-left', class: 2 as const, slot: 1 }, { name: 'souls:hand-right', class: 2 as const, slot: 2 }] };
  assert.deepEqual(defaultHandsOf({ kind: 'souls:humanoid@1' }, family), { nativeKind: 'souls:humanoid@1', nativeResources: [['souls:leg-left', 1], ['souls:hand-left', 2, 1], ['souls:hand-right', 2, 2]] });
  assert.equal(defaultHandsOf({ kind: 'souls:humanoid@1' }, undefined), null);
  assert.equal(defaultHandsOf({ kind: 'souls:humanoid@2' }, family), null, 'only the exact pinned kind');
  assert.equal(defaultHandsOf({ kind: 'souls:humanoid@1', body: 'ab'.repeat(32) }, family), null, 'a worn catalogue body comes first');
  assert.equal(defaultHandsOf({ kind: 'souls:humanoid@1' }, { ...family, resources: family.resources.slice(0, 1) }), null, 'no hand named');
});
