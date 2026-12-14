import * as THREE from 'three';

/** #7965: how tall (m) a scattered thing may stand and still be seen through by the camera's sightlines. Ground cover
 *  under this (grass, flowers, ferns, low scrub, stones, a lying tyre) never moves the camera; anything taller (a crown
 *  and its trunk, a tall rock, a cactus) stands in a sightline like any solid, so Follow and the name cards see it. */
export const SEE_OVER_M = 1.5;

const box = new THREE.Box3(), m = new THREE.Matrix4();

/** The tallest drawn instance of `mesh` (metres, bottom to top in the world's frame of its instances). */
export function tallestInstance(mesh: THREE.InstancedMesh): number {
  const g = mesh.geometry;
  if (!g.boundingBox) g.computeBoundingBox();
  if (!g.boundingBox || g.boundingBox.isEmpty()) return 0;
  let tallest = 0;
  for (let i = 0; i < mesh.count; i++) {
    mesh.getMatrixAt(i, m);
    box.copy(g.boundingBox).applyMatrix4(m);
    tallest = Math.max(tallest, box.max.y - box.min.y);
  }
  return tallest;
}

/** Marks scattered instances the camera sees over (`cameraTransparent`) only when every one is lower than SEE_OVER_M. */
export function scatterSight(mesh: THREE.InstancedMesh): void {
  // (the realism pass leaves scatter as it was drawn whether or not the camera sees through it: WorldEdenRealism)
  mesh.userData.scatter = true;
  if (tallestInstance(mesh) < SEE_OVER_M) mesh.userData.cameraTransparent = true;
  else delete mesh.userData.cameraTransparent;
}
