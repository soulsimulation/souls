import { test } from 'node:test';
import assert from 'node:assert/strict';
import { BLOCKED, CLEAR, SOFT, SpaceMap, tileKey } from './space-map.ts';
import { SpaceWorkerState } from './space-map.worker.ts';
import type { MapNode } from './inputs.ts';

const Q = 2 ** 30;
const node = (id: string, kind: string, at: [number, number, number], extra: Partial<MapNode> = {}): MapNode =>
  ({ id, kind, parent: null, slot: null, pos: [at[0] * 1e6, at[1] * 1e6, at[2] * 1e6], rot: [Q, 0, 0, 0], ...extra });
/** A wall 10 m long (x), 0.2 m thick, 3 m tall, at the node's origin. */
const wall = node('wall', 'eden:wall', [5, 0, 5], { solids: [[0, 0, 5000, 100, 0, 0, 3000, 1, 0]] });

function mapOf(...nodes: MapNode[]) {
  const st = new SpaceWorkerState(), map = new SpaceMap();
  map.apply(st.receive({ t: 'snapshot', s: { nodes, removed: [] } })!);
  return { st, map };
}

test('an empty world holds no tiles', () => {
  const { map } = mapOf(node('world', 'souls:world', [0, 0, 0]));
  assert.equal(map.tiles.size, 0);
  assert.equal(map.sight(0, 1.5, 0, 30, 1.5, 0), CLEAR);
  assert.equal(map.sight(0, 1.5, 0, 30, -1, 0), BLOCKED); // into the flat ground
});

test('a thin wall blocks sight across it at any angle, not over it', () => {
  const { map } = mapOf(wall);
  assert.equal(map.sight(5, 1.5, 0, 5, 1.5, 10), BLOCKED);
  for (let a = 0.1; a < 1.5; a += 0.2) assert.equal(map.sight(5 - 4 * Math.cos(a), 1.5, 5 - 4 * Math.sin(a), 5 + 4 * Math.cos(a), 1.5, 5 + 4 * Math.sin(a)), BLOCKED, `angle ${a}`);
  assert.equal(map.sight(5, 4, 0, 5, 4, 10), CLEAR);
  assert.equal(map.sight(-1, 1.5, 0, -1, 1.5, 10), CLEAR); // past its end
  assert.equal(map.sight(5, 1.5, 0, 15, 1.5, 0), CLEAR); // along it
});

test('a turned wall (yaw 90 deg) stands along z', () => {
  const { map } = mapOf(node('w', 'eden:wall', [5, 0, 5], { rot: [Math.round(Math.SQRT1_2 * Q), 0, Math.round(Math.SQRT1_2 * Q), 0], solids: [[0, 0, 5000, 100, 0, 0, 3000, 1, 0]] }));
  assert.equal(map.sight(0, 1.5, 5, 10, 1.5, 5), BLOCKED);
  assert.equal(map.sight(3, 1.5, -2, 3, 1.5, 12), CLEAR);
});

test('a tree canopy is soft cover', () => {
  const { map } = mapOf(node('t', 'eden:oak', [5, 0, 5], { solids: [[0, 0, 2000, 2000, 0, 2000, 6000, 0, 0]] }));
  assert.equal(map.sight(0, 4, 5, 10, 4, 5), SOFT);
  assert.equal(map.sight(0, 1, 5, 10, 1, 5), CLEAR);
});

test('a room is roofed: sight through its roof is blocked, roomAt names it', () => {
  const room = node('r1', 'eden:room', [10, 0, 10], { outline: [[-2000, -2000], [2000, -2000], [2000, 2000], [-2000, 2000]], fields: { 9: 2500 } });
  const { map } = mapOf(room);
  assert.equal(map.sight(10, 1.5, 10, 10, 10, 10), BLOCKED);
  assert.equal(map.sight(9, 1.5, 9, 11, 1.5, 11), CLEAR);
  assert.equal(map.roomId(map.roomAt(10, 1, 10)), 'r1');
  assert.equal(map.roomAt(20, 1, 20), 0);
});

test('clearance and pathClear', () => {
  const { map } = mapOf(wall);
  const c = map.clearance(5, 1.5, 3);
  assert.ok(c > 1.3 && c <= 1.9, `clearance ${c}`);
  assert.equal(map.clearance(5, 5, 3), 8); // above the wall
  assert.equal(map.pathClear([0, 1.5, 3, 10, 1.5, 3], 0.4), true);
  assert.equal(map.pathClear([0, 1.5, 3, 5, 1.5, 7], 0.4), false);
});

test('water raises the ground', () => {
  const { map } = mapOf(node('pond', 'eden:water', [0, 0, 0], { outline: [[0, 0], [10000, 0], [10000, 10000], [0, 10000]], waterLevel: 500 }));
  assert.ok(Math.abs(map.groundAt(5, 5) - 0.5) < 0.02);
});

test('an edit redraws only the tiles it touched', () => {
  const far = node('far', 'eden:wall', [205, 0, 5], { solids: [[0, 0, 1000, 100, 0, 0, 3000, 1, 0]] });
  const { st, map } = mapOf(wall, far);
  assert.equal(map.tiles.size, 2);
  const moved = { ...wall, pos: [5e6, 0, 45e6] as [number, number, number] };
  const u = st.receive({ t: 'part', p: { nodes: [moved], removed: [] } })!;
  map.apply(u);
  assert.deepEqual(u.tiles.map((t) => [t.tx, t.tz]).sort(), [[0, 1]]);
  assert.deepEqual(u.gone, [tileKey(0, 0)]);
  assert.equal(map.sight(5, 1.5, 0, 5, 1.5, 10), CLEAR);
  assert.equal(map.sight(5, 1.5, 40, 5, 1.5, 50), BLOCKED);
  const r = st.receive({ t: 'part', p: { nodes: [], removed: ['far'] } })!;
  assert.deepEqual(r.gone, [tileKey(6, 0)]);
});

test('a river raises the ground along its line; a place\'s level is not water', () => {
  const river = node('river', 'eden:river', [0, 0, 0], { line: [[0, 5000], [40000, 5000]], lineWidth: 4000, waterLevel: 300 });
  const place = node('p', 'eden:place', [0, 0, 0], { outline: [[0, 20000], [10000, 20000], [10000, 30000], [0, 30000]], waterLevel: 9000 });
  const { map } = mapOf(river, place);
  assert.ok(Math.abs(map.groundAt(35, 5) - 0.3) < 0.02);
  assert.equal(map.groundAt(35, 9), 0);
  assert.equal(map.groundAt(5, 25), 0);
});

test('a hill in the terrain blocks sight where no tile stands', () => {
  const h = new Int32Array(65 * 65);
  for (let j = 0; j < 65; j++) for (let i = 0; i < 65; i++) h[j * 65 + i] = Math.max(0, 10000 - Math.abs(i - 32) * 2000);
  const ground = node('g', 'eden:ground', [0, 0, 0], { tileSize: 64000, tiles: [[0, 0, new Uint8Array(h.buffer), new Uint8Array(65 * 65)]] });
  const { map } = mapOf(ground);
  assert.equal(map.tiles.size, 0);
  assert.equal(map.sight(10, 1.6, 20, 54, 1.6, 20), BLOCKED);
  assert.equal(map.sight(10, 12, 20, 54, 12, 20), CLEAR);
  assert.equal(map.sight(2, 1.6, 10, 2, 1.6, 60), CLEAR);
  assert.ok(Math.abs(map.groundAt(32, 5) - 10) < 0.01);
});

test('a doorway in a wall drawn whole is clear up to its lintel, and only between its jambs (C16)', () => {
  // the wall runs unbroken across its doorway: 1.2 m wide, 2.1 m high, at the wall's middle
  const { map } = mapOf(wall, node('house', 'eden:house', [5, 0, 5], { doorways: [[0, 0, 0, 1200, 2100]] }));
  assert.equal(map.sight(5, 1.5, 3, 5, 1.5, 7), CLEAR); // through the opening
  assert.equal(map.sight(4.3, 1.5, 3, 5.6, 1.2, 7), CLEAR); // and at a slant
  assert.equal(map.sight(5, 2.5, 3, 5, 2.5, 7), BLOCKED); // the lintel and the wall over it
  assert.equal(map.sight(6, 1.5, 3, 6, 1.5, 7), BLOCKED); // beside the jamb
  assert.equal(map.sight(2, 1.5, 3, 2, 1.5, 7), BLOCKED); // the wall away from the door
  // without the doorway the wall is whole
  assert.equal(mapOf(wall).map.sight(5, 1.5, 3, 5, 1.5, 7), BLOCKED);
});
