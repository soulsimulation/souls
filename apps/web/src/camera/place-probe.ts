// #7925: the drawn world as place-shot.ts asks of it: how far a ray goes before it meets a drawn solid. Only the meshes
// near the place are tried (a shot asks a few hundred rays), and only what hides the view: a hidden object, a
// see-through one (below half opacity, or marked `cameraTransparent`) and a body are passed through.
import * as THREE from 'three';
import type { SolidProbe, V3 } from './place-shot.ts';

const visible = (o: THREE.Object3D) => { for (let p: THREE.Object3D | null = o; p; p = p.parent) if (!p.visible) return false; return true; };
const solid = (o: THREE.Object3D) => {
  if (o.userData.cameraTransparent === true) return false;
  const m = (o as THREE.Mesh).material;
  return [m].flat().some((x) => !!x && x.visible && (!x.transparent || x.opacity >= 0.5));
};

/** A probe over the meshes under `roots` whose bounds come within `reach` (m) of `centre`. */
export function drawnSolidProbe(roots: readonly THREE.Object3D[], centre: V3, reach: number): SolidProbe {
  const near = new THREE.Sphere(new THREE.Vector3(...centre), reach), box = new THREE.Box3(), meshes: THREE.Object3D[] = [];
  for (const root of roots) root.traverse((o) => {
    if (!(o as THREE.Mesh).isMesh || !visible(o) || !solid(o) || o.userData.soulId || o.userData.body) return;
    const g = (o as THREE.Mesh).geometry;
    if (!g) return;
    if (!g.boundingBox) g.computeBoundingBox();
    if (!g.boundingBox) return;
    box.copy(g.boundingBox).applyMatrix4(o.matrixWorld);
    if ((o as THREE.InstancedMesh).isInstancedMesh || box.intersectsSphere(near)) meshes.push(o);
  });
  const ray = new THREE.Raycaster(), from = new THREE.Vector3(), dir = new THREE.Vector3();
  return (f, d, far) => {
    ray.set(from.set(f[0], f[1], f[2]), dir.set(d[0], d[1], d[2]));
    ray.near = 0; ray.far = far;
    const hit = ray.intersectObjects(meshes, false)[0];
    return hit ? hit.distance : null;
  };
}
