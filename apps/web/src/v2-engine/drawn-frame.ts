// #6812: a body in a thing's slot is drawn in that thing's drawn frame. The world places the body at the slot of the thing
// where the world has the thing; the page then draws the thing moved by its own animation (a moored boat's bob, roll,
// pitch, surge and swing, gen-mesh/motion.ts). The move from where the thing rests to where it is drawn is the same move
// for whoever is in its slots, so the body goes with it and the thing never rocks through its rider. One rule for every
// thing, read from the take's `seatIn` (the thing whose slot holds the body): no kind is named, and the body gets no
// movement of its own (it is the world's place, moved as the thing's drawing moves).
import * as THREE from 'three';

/** The move that takes a thing from `rest` (its world-placed transform) to `drawn` (after its animation): drawn · rest⁻¹. */
export function drawnMove(rest: THREE.Matrix4, drawn: THREE.Matrix4, out = new THREE.Matrix4()): THREE.Matrix4 {
  return out.copy(rest).invert().premultiply(drawn);
}

const I = new THREE.Matrix4().elements;
/** Whether `m` moves nothing (each entry within 1e-4 of the identity's: 0.1 mm, 0.1 mrad): a thing drawn where it rests. */
export function still(m: THREE.Matrix4): boolean {
  return m.elements.every((x, i) => Math.abs(x - I[i]) < 1e-4);
}

const world = new THREE.Matrix4(), parentInv = new THREE.Matrix4(), scale = new THREE.Vector3();

/** Draw `holder` (a body's drawn root, posed at its world place) moved by `move`, in world coordinates. */
export function carry(holder: THREE.Object3D, move: THREE.Matrix4): void {
  holder.updateWorldMatrix(true, false);
  world.copy(holder.matrixWorld).premultiply(move);
  if (holder.parent) world.premultiply(parentInv.copy(holder.parent.matrixWorld).invert());
  world.decompose(holder.position, holder.quaternion, scale);
  holder.updateMatrixWorld(true);
}

/** A point (a body's sampled ground point, metres) moved by `move`, in place. */
export function carryPoint(p: number[], move: THREE.Matrix4): void {
  const v = new THREE.Vector3(p[0], p[1], p[2]).applyMatrix4(move);
  p[0] = v.x; p[1] = v.y; p[2] = v.z;
}
