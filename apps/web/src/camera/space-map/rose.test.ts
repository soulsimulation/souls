import { test } from 'node:test';
import assert from 'node:assert/strict';
import { SpaceMap } from './space-map.ts';
import { SpaceWorkerState } from './space-map.worker.ts';
import { BACK_MAX, DEEP_MAX, ViewRoses } from './rose.ts';
import type { MapNode } from './inputs.ts';

const Q = 2 ** 30;
const node = (id: string, kind: string, at: [number, number, number], extra: Partial<MapNode> = {}): MapNode =>
  ({ id, kind, parent: null, slot: null, pos: [at[0] * 1e6, at[1] * 1e6, at[2] * 1e6], rot: [Q, 0, 0, 0], ...extra });
/** A wall along x, `len` m long, 0.2 m thick, `h` m tall, centred at (x, z). */
const wall = (id: string, x: number, z: number, len: number, h: number) =>
  node(id, 'eden:wall', [x, 0, z], { solids: [[0, 0, len * 500, 100, 0, 0, h * 1000, 1, 0]] });

function mapOf(...nodes: MapNode[]) {
  const st = new SpaceWorkerState(), map = new SpaceMap();
  map.apply(st.receive({ t: 'snapshot', s: { nodes, removed: [] } })!);
  return { st, map, roses: new ViewRoses(map) };
}

const N = 0, E = 4, S = 8, W = 12;

test('an open field: room everywhere, deep background, open horizon', () => {
  const { roses } = mapOf(node('world', 'souls:world', [0, 0, 0]));
  const h = roses.rose(3, 3);
  for (let d = 0; d < 16; d++) {
    assert.equal(roses.back(h, d), BACK_MAX);
    assert.equal(roses.deep(h, d), DEEP_MAX);
    assert.equal(roses.sky(h, d), 0);
  }
});

test('a wall south of the subject: no room south, a shallow background and a high skyline seen from the north', () => {
  const { roses } = mapOf(wall('w', 5, 5, 10, 3));
  const h = roses.rose(5, 3); // the cell's centre is (5.25, 3.25); the wall's face is at z 4.9
  assert.ok(roses.back(h, S) >= 0.9 && roses.back(h, S) < 1.6, `back south ${roses.back(h, S)}`);
  assert.equal(roses.back(h, N), BACK_MAX);
  assert.ok(roses.deep(h, N) >= 0.9 && roses.deep(h, N) < 2, `deep ${roses.deep(h, N)}`);
  assert.ok(roses.sky(h, N) > 30 && roses.sky(h, N) < 50, `sky ${roses.sky(h, N)}`);
  assert.equal(roses.deep(h, S), DEEP_MAX); // shot from the south: the open field behind
  assert.equal(roses.sky(h, S), 0);
});

test('a narrow street: room along it, none across it, walls high behind the subject across it', () => {
  const { roses } = mapOf(wall('a', 20, 0, 40, 6), wall('b', 20, 4, 40, 6));
  const h = roses.rose(19.9, 1.9);
  for (const d of [E, W]) { assert.equal(roses.back(h, d), BACK_MAX); assert.ok(roses.deep(h, d) > 15, `deep ${d}`); }
  for (const d of [N, S]) {
    assert.ok(roses.back(h, d) < 2, `back ${d} ${roses.back(h, d)}`);
    assert.ok(roses.deep(h, d) < 2.2, `deep ${d}`);
    assert.ok(roses.sky(h, d) > 60, `sky ${d} ${roses.sky(h, d)}`);
  }
});

test('a hill in the terrain: the background ends at its flank and its top sets the skyline', () => {
  const h = new Int32Array(65 * 65);
  for (let j = 0; j < 65; j++) for (let i = 0; i < 65; i++) h[j * 65 + i] = Math.max(0, 10000 - Math.abs(i - 32) * 2000);
  const ground = node('g', 'eden:ground', [0, 0, 0], { tileSize: 64000, tiles: [[0, 0, new Uint8Array(h.buffer), new Uint8Array(65 * 65)]] });
  const { roses, map } = mapOf(ground);
  assert.equal(map.tiles.size, 0);
  const r = roses.rose(10, 20); // the hill's flank reaches eye height near x 27.7, its ridge (10 m) at x 32
  assert.ok(Math.abs(roses.deep(r, W) - 17.4) < 1, `deep ${roses.deep(r, W)}`);
  assert.ok(Math.abs(roses.sky(r, W) - 21) < 2, `sky ${roses.sky(r, W)}`);
  assert.equal(roses.sky(r, E), 0);
});

test('roses are cached; an edit drops those within reach and keeps the rest', () => {
  const { st, map, roses } = mapOf(wall('w', 5, 5, 10, 3), wall('far', 400, 5, 10, 3));
  const near = roses.rose(5, 3), far = roses.rose(400, 3);
  assert.equal(roses.rose(5, 3), near);
  assert.equal(roses.size, 2);
  map.apply(st.receive({ t: 'part', p: { nodes: [], removed: ['w'] } })!);
  assert.equal(roses.size, 1);
  assert.equal(roses.rose(400, 3), far);
  assert.equal(roses.back(roses.rose(5, 3), S), BACK_MAX); // recomputed without the wall
  roses.dispose();
  assert.equal(map.watchers.length, 0);
});

test('trackRoom: metres of a path with room for a camera alongside', () => {
  const { roses } = mapOf(wall('w', 15, 4, 10, 3)); // from x 10 to 20, 2 m south of the path
  const path = [0, 0, 2, 15, 0, 2, 30, 0, 2]; // heading east: right is south
  assert.equal(roses.trackRoom(path, 'left', 3), 30);
  const r = roses.trackRoom(path, 'right', 3);
  assert.ok(r > 9 && r <= 10, `right ${r}`);
  assert.equal(roses.trackRoom(path, 'right', 1), 30);
});
