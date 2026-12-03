// REC5 (#5783): each kind of notable moment from a fixture of public history timelines (what history-nodes.ts reads
// from a bundle). Run: node --test apps/web/src/v2-engine/moments.test.ts
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { GATHER_S, GATHER_SOULS, momentLink, momentsOf, type Timeline } from './moments.ts';
import type { NodeRec } from './source/source.ts';

const S = 1_000_000, Q = 2 ** 30;
const world: NodeRec = { id: 'w.0', kind: 'souls:place', parent: null, slot: null, pos: [0, 0, 0], rot: [Q, 0, 0, 0], at: null };
const ground: NodeRec = { ...world, id: 'w.1', kind: 'souls:ground', parent: 'w.0' };
const body = (n: number, x: number, z: number, parent = 'w.1'): NodeRec =>
  ({ id: `b.${n}`, kind: 'souls:body@1', parent, slot: null, pos: [x * 1e6, 0, z * 1e6], rot: [Q, 0, 0, 0], at: null });
const one = (from: number, nodes: NodeRec[], transitions: Timeline['transitions'] = []): Timeline => ({ from, nodes: [world, ground, ...nodes], transitions });

test('a gathering: three bodies within reach of one place for longer than GATHER_S; a short one is none', () => {
  assert.equal(GATHER_SOULS, 3);
  const long = momentsOf({ world: 'dev', timelines: [one(0, [body(1, 10, 10), body(2, 12, 10), body(3, 10, 13), body(4, 80, 80)])], until: 40 * S });
  const g = long.filter((m) => m.kind === 'gathering');
  assert.equal(g.length, 1);
  assert.deepEqual(g[0]!.souls, ['b.1', 'b.2', 'b.3']);
  assert.deepEqual([g[0]!.from, g[0]!.to], [0, 40 * S]);
  assert.equal(g[0]!.place.node, 'w.1');
  assert.ok(Math.abs(g[0]!.place.x - 10.7) < 0.1 && Math.abs(g[0]!.place.z - 11) < 0.1);
  // the same three, but the third walks away after 10 s: shorter than GATHER_S
  const away = { ...body(3, 50, 50), at: 10 * S };
  const short = momentsOf({ world: 'dev', timelines: [one(0, [body(1, 10, 10), body(2, 12, 10), body(3, 10, 13)], [{ at: 10 * S, nodes: [away], removed: [] }])], until: 60 * S });
  assert.equal(short.filter((m) => m.kind === 'gathering').length, 0);
  assert.ok(10 < GATHER_S);
});

test('a first meeting: two bodies come within reach the first time, for as long as they stay; again is not new', () => {
  const t = (at: number, x: number) => ({ at: at * S, nodes: [{ ...body(2, x, 0), at: at * S }], removed: [] });
  const ms = momentsOf({ world: 'dev', timelines: [one(0, [body(1, 0, 0), body(2, 20, 0)], [t(5, 1.5), t(8, 20), t(20, 1)])], until: 30 * S });
  const met = ms.filter((m) => m.kind === 'first-meeting');
  assert.equal(met.length, 1);
  assert.deepEqual(met[0]!.souls, ['b.1', 'b.2']);
  assert.deepEqual([met[0]!.from, met[0]!.to], [5 * S, 8 * S]);
  assert.equal(met[0]!.place.x, 0.8);
});

test('an arrival: a body that appears; bodies there when the read starts have not arrived', () => {
  const newcomer = { ...body(9, -3, 4), at: 3 * S };
  const ms = momentsOf({ world: 'dev', timelines: [one(0, [body(1, 30, 30)], [{ at: 3 * S, nodes: [newcomer], removed: [] }]), one(10 * S, [body(1, 30, 30), newcomer])], until: 20 * S });
  const arrivals = ms.filter((m) => m.kind === 'arrival');
  assert.equal(arrivals.length, 1);
  assert.deepEqual(arrivals[0]!.souls, ['b.9']);
  assert.deepEqual([arrivals[0]!.from, arrivals[0]!.to, arrivals[0]!.place.x, arrivals[0]!.place.z], [3 * S, 3 * S, -3, 4]);
});

test('a place in a turned, moved room is on the world ground', () => {
  const half = Math.SQRT1_2 * Q; // a quarter turn about y
  const room: NodeRec = { ...world, id: 'r.1', kind: 'souls:room', parent: 'w.0', pos: [100e6, 0, 0], rot: [half, 0, half, 0] };
  const ms = momentsOf({ world: 'dev', timelines: [one(0, [room], [{ at: 2 * S, nodes: [body(5, 0, 10, 'r.1')], removed: [] }])], until: 3 * S });
  const a = ms.find((m) => m.kind === 'arrival')!;
  assert.deepEqual([a.place.x, a.place.z, a.place.node], [110, 0, 'r.1']);
});

test('each moment holds only plain public facts and #5781\'s link to its place and time', () => {
  const ms = momentsOf({ world: 'dev', timelines: [one(0, [body(1, 1, 2), body(2, 1.5, 2), body(3, 2, 2)])], until: 31 * S, site: 'https://soul.game' });
  assert.deepEqual(new Set(ms.map((m) => m.kind)), new Set(['gathering', 'first-meeting']));
  for (const m of ms) {
    assert.deepEqual(Object.keys(m).sort(), ['from', 'kind', 'link', 'place', 'souls', 'to', 'world']);
    assert.deepEqual(Object.keys(m.place).sort(), ['node', 'x', 'z']);
    assert.equal(m.link, `https://soul.game/w/dev?at=${m.place.x},${m.place.z}#t=${m.from}`);
  }
  assert.equal(momentLink('my world', -1.26, 3, 1_500_000), '/w/my%20world?at=-1.3,3#t=1500000');
});
