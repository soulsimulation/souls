import test from 'node:test';
import assert from 'node:assert/strict';
import * as THREE from 'three';
import { SEE_OVER_M, scatterSight, tallestInstance } from '../src/gen-mesh/scatter-sight.ts';
import { WorldRenderedVisibility } from '../src/WorldRenderedVisibility.ts';
import { applyWorldRealism } from '../src/WorldEdenRealism.ts';
import { FollowPlanner, type View } from '../src/camera/planner/planner.ts';
import { SpaceMap } from '../src/camera/space-map/space-map.ts';
import { SpaceWorkerState } from '../src/camera/space-map/space-map.worker.ts';
import type { SubjectIn, Vec3 } from '../src/camera/planner/subject.ts';

/** #7965: scattered things as the world's scatter draws them, one InstancedMesh per sort. */
function scattered(geometry: THREE.BufferGeometry, at: readonly [number, number, number][], scale = 1) {
  const mesh = new THREE.InstancedMesh(geometry, new THREE.MeshBasicMaterial(), at.length), m = new THREE.Matrix4();
  at.forEach((p, i) => { m.makeScale(scale, scale, scale).setPosition(...p); mesh.setMatrixAt(i, m); });
  mesh.computeBoundingSphere(); scatterSight(mesh);
  return mesh;
}
/** A crown 1.5 m round whose underside hangs at a body's chest: what stood over Dune's head and chest. */
const crown = () => new THREE.SphereGeometry(1.5, 16, 12).translate(0, 2.6, 0);

test('#7965: low scatter stays see-through to the camera; a crown taller than SEE_OVER_M is a solid', () => {
  const grass = scattered(new THREE.ConeGeometry(.1, .6, 4).translate(0, .3, 0), [[0, 0, 0], [1, 0, 1]]);
  assert.equal(grass.userData.cameraTransparent, true, 'grass under 1.5 m is seen over');
  const tree = scattered(crown(), [[0, 0, 2.5]]);
  assert.ok(tallestInstance(tree) >= SEE_OVER_M);
  assert.equal(tree.userData.cameraTransparent, undefined, 'a crown blocks sightlines like any solid');
  const leaves = tree.material as THREE.Material, before = leaves.onBeforeCompile;
  applyWorldRealism(new THREE.Group().add(tree), { classify: () => 'foliage' });
  assert.equal(leaves.onBeforeCompile, before, 'the realism pass leaves solid scatter as it was drawn');
  // one tall instance among small ones makes the whole sort a solid (it is one mesh to the camera's rays)
  const mixed = scattered(new THREE.BoxGeometry(.4, 1, .4).translate(0, .5, 0), [[0, 0, 0], [3, 0, 0]], 1);
  mixed.setMatrixAt(1, new THREE.Matrix4().makeScale(2, 2, 2).setPosition(3, 0, 0));
  scatterSight(mixed);
  assert.equal(mixed.userData.cameraTransparent, undefined);
});

test('#7965: Follow with a crown between its eye and the Soul moves to a clear line to the head within a second, never through it', () => {
  const g = new THREE.Group(), tree = scattered(crown(), [[0, 0, 2.5]]);
  g.add(tree); g.updateWorldMatrix(true, true);
  const vis = new WorldRenderedVisibility(); vis.prepare([g]);
  const probe = (ax: number, ay: number, az: number, bx: number, by: number, bz: number) => vis.reach([ax, ay, az], [bx, by, bz]) === Infinity;
  // the map knows nothing of scatter (a tree is no wall there): only the drawn scene says the crown is in the way
  const st = new SpaceWorkerState(), map = new SpaceMap(), u = st.receive({ t: 'snapshot', s: { nodes: [{ id: 'world', kind: 'souls:world', parent: null, slot: null, pos: [0, 0, 0], rot: [2 ** 30, 0, 0, 0] }], removed: [] } });
  if (u) map.apply(u);
  const planner = new FollowPlanner(map, probe);
  const head: Vec3 = [0, 1.575, 0], start: Vec3 = [0, 2.6, 6];
  assert.equal(probe(...start, ...head), false, 'the view Follow starts from looks at the crown, not the head');
  const still = (): SubjectIn => ({ kind: 'soul', members: [{ id: 'a', p: [0, 0, 0], future: Array.from({ length: 10 }, (_, i) => [(i + 1) / 10, 0, 0, 0]).flat(), facing: Math.PI / 2 }] });
  let view: View = { eye: start, look: [0, 1, 0], fov: 45, aspect: 16 / 9 }, clearAt: number | null = null;
  const ray = new THREE.Raycaster();
  for (let i = 0; i < 60 * 3; i++) {
    const t = i / 60, pose = planner.update(t, 1 / 60, still(), view);
    const step = new THREE.Vector3(...pose.eye).sub(new THREE.Vector3(...view.eye)), d = step.length();
    // a glide from one eye to the next never passes through the crown (a cut sets the camera down; it travels nowhere)
    if (!pose.cut && d > 1e-6) { ray.set(new THREE.Vector3(...view.eye), step.normalize()); ray.far = d; assert.equal(ray.intersectObject(tree).length, 0, `frame ${i}: the eye moved through the crown`); }
    view = { ...view, eye: pose.eye, look: pose.look };
    if (clearAt === null && probe(...pose.eye, ...head)) clearAt = t;
  }
  assert.ok(clearAt !== null && clearAt <= 1, `a clear line to the head ${clearAt === null ? 'never' : `after ${clearAt.toFixed(2)} s`}`);
  assert.ok(probe(...view.eye, ...head), 'and it keeps it');
});
