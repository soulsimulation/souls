import test from 'node:test';
import assert from 'node:assert/strict';
import * as THREE from 'three';
import { WorldRenderedVisibility } from '../src/WorldRenderedVisibility.ts';
import { answersNothing } from '../src/WorldVisibilityInstances.ts';
import { WorldBroadcast } from '../src/WorldBroadcast.ts';
import type { Entity } from '../../../mars/viewer/engine/world/types.ts';
import type { SampledEntity } from '../../../mars/viewer/engine/take/replay.ts';

// #2617: rays visit only the objects an XZ grid says their segment can meet (WorldVisibilityInstances.along). Every
// answer, and so every Broadcast choice, must be what visiting every object gives.
const material = new THREE.MeshBasicMaterial();
function rng(seed: number) { let s = seed >>> 0; return () => ((s = (s * 1664525 + 1013904223) >>> 0) / 2 ** 32); }
function town(seed: number) {
  const r = rng(seed), group = new THREE.Group();
  for (let k = 0; k < 160; k++) {   // huts, posts and a few long walls, some far apart, some large
    const w = .2 + r() * (k % 23 === 0 ? 60 : 5), h = .5 + r() * 6, d = .2 + r() * 5;
    const m = new THREE.Mesh(new THREE.BoxGeometry(w, h, d), material); m.position.set(-90 + r() * 180, h / 2, -90 + r() * 180); m.rotation.y = r() * 3; m.geometry.computeBoundingSphere(); group.add(m);   // as a drawn frame leaves them
  }
  const trees = new THREE.InstancedMesh(new THREE.CylinderGeometry(.3, .3, 4), material, 80), q = new THREE.Matrix4();
  for (let i = 0; i < 80; i++) trees.setMatrixAt(i, q.makeTranslation(-60 + r() * 120, 2, -60 + r() * 120));
  trees.computeBoundingSphere(); group.add(trees);
  // no bounds yet (never pre-rejected): the grid always visits it
  const ground = new THREE.Mesh(new THREE.PlaneGeometry(400, 400), material); ground.rotation.x = -Math.PI / 2; group.add(ground);
  group.updateWorldMatrix(true, true);
  return group;
}
/** Every object on every ray: the answers before the grid. */
function everyObject(v: WorldRenderedVisibility) {
  const inst = (v as unknown as { instances: { along(r: THREE.Raycaster, out: number[]): number[] }; objects: THREE.Object3D[] });
  inst.instances.along = (_r, out) => { out.length = 0; for (let i = 0; i < inst.objects.length; i++) out.push(i); return out; };
}

test('rendered visibility answers the same with the grid as over every object', () => {
  for (const seed of [1, 2, 3]) {
    const root = town(seed), grid = new WorldRenderedVisibility(), all = new WorldRenderedVisibility();
    everyObject(all); grid.prepare([root]); all.prepare([root]);
    const r = rng(seed * 7), pt = (y = 0): [number, number, number] => [-100 + r() * 200, y + r() * 8, -100 + r() * 200];
    let blocked = 0;
    for (let k = 0; k < 300; k++) {
      const a = pt(), b = k % 10 === 0 ? [a[0], a[1] + 40, a[2]] : k % 7 === 0 ? [a[0] + .02, a[1] + 1, a[2] - .03] : pt();
      const pose = { position: a, target: b, fov: 50 }, subjects = { s: { p: [b[0], 0, b[2]] as [number, number, number], yaw: 0, height: 1.75 } };
      const g = grid.evaluate(() => [grid.reach(a, b), grid.clear(a, .8), grid.score(pose, ['s'], subjects), grid.seen(pose, ['s'], subjects), grid.foreground(pose, 16 / 9), grid.around(a, 12, 3)]);
      const e = all.evaluate(() => [all.reach(a, b), all.clear(a, .8), all.score(pose, ['s'], subjects), all.seen(pose, ['s'], subjects), all.foreground(pose, 16 / 9), all.around(a, 12, 3)]);
      assert.deepEqual(g, e, `seed ${seed} ray ${k}`);
      if (Number.isFinite(e[0])) blocked++;
    }
    assert.ok(blocked > 50, `the town blocks many rays (${blocked})`);
  }
});

test('a custom raycast among the occluders: the same answers, and instances validated once per query', () => {
  // The page's scenery holds hundreds of no-op custom raycasts; every path must still answer as over every object.
  const root = town(4), odd = new THREE.Mesh(new THREE.BoxGeometry(2, 2, 2), material);
  odd.raycast = function (r, out) { THREE.Mesh.prototype.raycast.call(this, r, out); }; odd.position.set(3, 1, 3); root.add(odd); root.updateWorldMatrix(true, true);
  const grid = new WorldRenderedVisibility(), all = new WorldRenderedVisibility(); everyObject(all); grid.prepare([root]); all.prepare([root]);
  const r = rng(11);
  for (let k = 0; k < 100; k++) {
    const a = [-60 + r() * 120, r() * 6, -60 + r() * 120], b = [-60 + r() * 120, r() * 6, -60 + r() * 120];
    assert.deepEqual(grid.evaluate(() => [grid.clear(a, .8), grid.reach(a, b), grid.around(a, 12, 3)]), all.evaluate(() => [all.clear(a, .8), all.reach(a, b), all.around(a, 12, 3)]), `ray ${k}`);
  }
  // The custom raycast no longer sends the instanced trees back to revalidating their instances on every ray.
  const inst = (grid as unknown as { instances: { prepare(m: THREE.InstancedMesh): unknown } }).instances, prepare = inst.prepare.bind(inst);
  let validations = 0; inst.prepare = (m) => { validations++; return prepare(m); };
  grid.evaluate(() => { for (let k = 0; k < 50; k++) grid.reach([-60 + r() * 120, 2, -60 + r() * 120], [-60 + r() * 120, 2, -60 + r() * 120]); });
  assert.ok(validations <= 1, `instanced validations in one query of 50 rays: ${validations}`);
});

test('Broadcast makes the same choices with the grid, frame for frame', () => {
  // #5366: the town views are what Broadcast still checks against the drawn scenery itself (the planner has its own)
  const scene = { bounds: [-40, -40, 40, 40] as [number, number, number, number], levels: [], surfaces: [], obstacles: [], links: [] };
  const run = (grid: boolean) => {
    const roots = [town(9)], camera = new WorldBroadcast({ load: () => new Promise<never>(() => {}) }), rendered = (camera as unknown as { rendered: WorldRenderedVisibility }).rendered;
    camera.hints = () => ({ soulEntity: () => null, eden: true, daylight: .8 });
    if (!grid) everyObject(rendered);
    (camera as unknown as { tour: { next: () => number } }).tour.next = rng(7); // the same draws of views each run
    const out: unknown[] = [];
    for (let f = 0; f < 60 * 40; f += 4) {
      const wall = (f + 1) / 60, shot = camera.sample({}, {}, scene, Math.floor(wall * 20), 1 / 20, 16 / 9, wall, 1 / 15, roots);
      out.push([shot?.shot, shot?.pose]);
    }
    return out;
  };
  const a = run(true), b = run(false);
  assert.deepEqual(a, b, 'identical shots and poses');
  assert.ok(new Set(a.map(x => String((x as [string])[0]).split(':')[2])).size >= 2, 'the views change');
});

// #7948: the world bounds (and their grid) are kept from one query to the next and worked out again only where a
// matrix or a sphere changed; the next query sees every mesh that moved, came or went.
test('a moved, added or removed mesh is seen by the next query', () => {
  const root = new THREE.Group(), wall = new THREE.Mesh(new THREE.BoxGeometry(.2, 4, 4), material);
  wall.position.set(5, 2, 0); root.add(wall);
  for (let k = 0; k < 200; k++) { const m = new THREE.Mesh(new THREE.BoxGeometry(1, 1, 1), material); m.position.set(-80 + (k % 20) * 8, .5, 40 + Math.floor(k / 20) * 8); root.add(m); }
  root.updateWorldMatrix(true, true);
  const v = new WorldRenderedVisibility(); v.prepare([root]);
  // Rays along +x at z = 0 and z = 30; `drawn` reads the matrices as they are (as the page does after a draw).
  const reach = (z: number) => v.drawn(() => v.reach([0, 1, z], [12, 1, z]));
  assert.ok(Math.abs(reach(0) - 4.9) < 1e-6, 'the wall stands across z = 0');
  assert.equal(reach(30), Infinity, 'nothing across z = 30');
  wall.position.z = 30; wall.updateMatrixWorld();
  assert.equal(reach(0), Infinity, 'moved: gone from z = 0');
  assert.ok(Math.abs(reach(30) - 4.9) < 1e-6, 'moved: met at z = 30, far from where the grid first listed it');
  wall.scale.set(1, 1, 1); wall.position.x = 3; wall.updateMatrixWorld();
  assert.ok(Math.abs(reach(30) - 2.9) < 1e-6, 'moved again');
  const post = new THREE.Mesh(new THREE.BoxGeometry(.4, 3, .4), material); post.position.set(1.5, 1.5, 0); root.add(post); root.updateWorldMatrix(true, true);
  v.prepare([root]);
  assert.ok(Math.abs(reach(0) - 1.3) < 1e-6, 'added: the post is met');
  post.removeFromParent(); v.prepare([root]);
  assert.equal(reach(0), Infinity, 'removed: the post is no longer met');
  // A replaced geometry (a new local sphere, the same matrix) is seen too.
  wall.geometry = new THREE.BoxGeometry(.2, 4, 80); wall.geometry.computeBoundingSphere();
  assert.ok(Math.abs(reach(0) - 2.9) < 1e-6, 'a longer wall reaches z = 0 again');
});

test('kept bounds answer as every object does while a few or many meshes move between queries', () => {
  // A fence: clusters of posts far apart, so its whole sphere is too large for the grid and its instances are not.
  const town5 = town(5), fence = new THREE.InstancedMesh(new THREE.BoxGeometry(.3, 3, .3), material, 160), q0 = new THREE.Matrix4(), r0 = rng(17);
  // (each cluster in one 6 m cell)
  for (let c = 0; c < 10; c++) { const x = 6 * Math.floor(-13 + r0() * 26) + .5, z = 6 * Math.floor(-13 + r0() * 26) + .5; for (let k = 0; k < 16; k++) fence.setMatrixAt(c * 16 + k, q0.makeTranslation(x + (k % 4) * .9, 1.5, z + Math.floor(k / 4) * .9)); }
  fence.computeBoundingSphere(); town5.add(fence); town5.updateWorldMatrix(true, true);
  const root = town5, trees = fence, meshes = root.children.filter((o): o is THREE.Mesh => o instanceof THREE.Mesh && !(o instanceof THREE.InstancedMesh) && o.geometry.boundingSphere !== null);
  // The reference starts from nothing for each ray: every object, bounds worked out afresh.
  const grid = new WorldRenderedVisibility(), fresh = () => { const v = new WorldRenderedVisibility(); everyObject(v); v.prepare([root]); return v; }; grid.prepare([root]);
  const r = rng(13), pt = (): [number, number, number] => [-100 + r() * 200, r() * 6, -100 + r() * 200];
  for (let round = 0; round < 24; round++) {
    // Rounds alternate: a few meshes moved (kept grid), many moved (grid built again), and none.
    const moving = round % 3 === 0 ? 3 : round % 3 === 1 ? 120 : 0;
    for (let k = 0; k < moving; k++) { const m = meshes[Math.floor(r() * meshes.length)]; m.position.set(-90 + r() * 180, m.position.y, -90 + r() * 180); m.updateMatrixWorld(); }
    // and every other round one cluster of the fence's posts (gridded by its instances' chunks) is moved, or all of it
    const shifted: number[] = [];
    if (round % 2) { const q = new THREE.Matrix4(), c = Math.floor(r() * 10), x = 6 * Math.floor(-10 + r() * 20) + .5, z = 6 * Math.floor(-10 + r() * 20) + .5; for (let k = 0; k < 16; k++) { shifted.push(c * 16 + k); trees.setMatrixAt(c * 16 + k, q.makeTranslation(x + (k % 4) * .9, 1.5, z + Math.floor(k / 4) * .9)); } }
    if (round % 8 === 5) { trees.position.x += 7; trees.updateMatrixWorld(); }
    const post = new THREE.Matrix4(), at = new THREE.Vector3();
    for (let k = 0; k < 30; k++) {
      // a third of the rays are aimed at a post where the fence stands now, half of those at a post just moved
      if (k % 3 === 0) { trees.getMatrixAt(shifted.length && k % 2 ? shifted[k % shifted.length] : Math.floor(r() * trees.count), post); at.setFromMatrixPosition(post).applyMatrix4(trees.matrixWorld); }
      const a = pt(), b: [number, number, number] = k % 3 === 0 ? [at.x, 1, at.z] : pt(), pose = { position: a, target: b, fov: 50 };
      const ask = (v: WorldRenderedVisibility) => v.drawn(() => [v.reach(a, b), v.depths(pose, 16 / 9, [[-.5, 0], [0, 0], [.5, .3]], 60), v.depths(pose, 16 / 9, [[0, -.4]], 200)]);
      assert.deepEqual(ask(grid), ask(fresh()), `round ${round} ray ${k}`);
    }
  }
});

// #7948: a raycast that does nothing is never visited; any other custom raycast still is, wherever a ray crosses it.
test('a custom raycast a ray crosses is still met; a silent one is skipped, and seen again once it answers', () => {
  const root = town(6), silentCalls = { n: 0 };
  class Proxy extends THREE.Mesh { override raycast() {} }
  const wall = new THREE.Mesh(new THREE.BoxGeometry(.2, 4, 4), material);
  // A custom raycast with no stock bounds: it answers for the stock box (so a ray across it is blocked).
  wall.raycast = function (r, out) { THREE.Mesh.prototype.raycast.call(this, r, out); }; wall.position.set(205, 2, 0);
  const proxy = new Proxy(new THREE.BoxGeometry(.2, 4, 4), material); proxy.position.set(203, 2, 0);
  const arrow = new THREE.Mesh(new THREE.BoxGeometry(.2, 4, 4), material); arrow.raycast = () => { silentCalls.n++; }; arrow.position.set(201, 2, 0);
  root.add(wall, proxy, arrow); root.updateWorldMatrix(true, true);
  const v = new WorldRenderedVisibility(); v.prepare([root]);
  const reach = () => v.drawn(() => v.reach([200, 1, 0], [212, 1, 0]));
  assert.ok(Math.abs(reach() - 4.9) < 1e-6, 'the custom-raycast wall is met');
  assert.ok(silentCalls.n > 0, 'a raycast with a body is called, even one that adds no hit');
  for (const f of [Proxy.prototype.raycast, () => {}, function () {}, function named() {}]) assert.equal(answersNothing(f), true, String(f));
  for (const f of [wall.raycast, arrow.raycast, THREE.Mesh.prototype.raycast, (r: unknown) => {}, async () => {}]) assert.equal(answersNothing(f), false, String(f));
  // The proxy answers from now on: the next query meets it.
  proxy.raycast = function (r, out) { THREE.Mesh.prototype.raycast.call(this, r, out); };
  assert.ok(Math.abs(reach() - 2.9) < 1e-6, 'a silent raycast that answers again is met by the next query');
  proxy.raycast = () => {};
  assert.ok(Math.abs(reach() - 4.9) < 1e-6, 'silent again');
});
