// #6812: a body in a thing's slot is drawn in that thing's drawn frame, whatever the thing is: a raft that bobs and rolls
// here, which is neither a boat, a carousel nor a wheel, needs nothing but its drawing.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import * as THREE from 'three';
import { carry, carryPoint, drawnMove, still } from './drawn-frame.ts';

/** A thing at `p` turned `yaw`, then drawn bobbed by `bob` (m), rolled `roll` and pitched `pitch` (rad) about its origin. */
function thing(p: [number, number, number], yaw: number, bob = 0, roll = 0, pitch = 0) {
  const o = new THREE.Object3D();
  o.position.set(...p); o.rotation.set(0, yaw, 0); o.updateMatrixWorld(true);
  const rest = o.matrixWorld.clone();
  o.rotation.order = 'YXZ'; o.position.y += bob; o.rotation.set(pitch, yaw, roll); o.updateMatrixWorld(true);
  return { o, rest, drawn: o.matrixWorld.clone() };
}

test('a raft\'s rider is drawn where the raft\'s drawing has its slot, bobbed, rolled and pitched with it', () => {
  const slot = new THREE.Vector3(0.6, 0.3, -0.4);   // the rider's place in the raft's frame
  for (const [bob, roll, pitch] of [[0.05, 0.05, 0.018], [-0.04, -0.03, 0], [0, 0, 0.2]]) {
    const r = thing([12, 0.2, -7], 0.8, bob, roll, pitch), move = drawnMove(r.rest, r.drawn);
    // the world puts the rider at the slot of the raft where the raft rests; the page draws the raft moved
    const world = slot.clone().applyMatrix4(r.rest), drawnSlot = slot.clone().applyMatrix4(r.drawn);
    const scene = new THREE.Group(), holder = new THREE.Object3D();
    scene.add(holder); holder.position.copy(world); holder.rotation.set(0, 1.1, 0);
    carry(holder, move);
    assert.ok(holder.getWorldPosition(new THREE.Vector3()).distanceTo(drawnSlot) < 1e-9, `bob ${bob}, roll ${roll}, pitch ${pitch}`);
    // it leans as the raft does: its up is the raft's drawn up
    const up = new THREE.Vector3(0, 1, 0).applyQuaternion(holder.quaternion), raftUp = new THREE.Vector3(0, 1, 0).applyQuaternion(r.o.quaternion);
    assert.ok(up.distanceTo(raftUp) < 1e-9);
    // the ground point labels and rings start from goes the same way
    const p = [world.x, world.y, world.z];
    carryPoint(p, move);
    assert.ok(new THREE.Vector3(...p).distanceTo(drawnSlot) < 1e-9);
  }
});

test('a thing drawn where it rests moves nobody', () => {
  const r = thing([3, 0, 4], 2.1);
  assert.ok(still(drawnMove(r.rest, r.drawn)));
  assert.ok(!still(drawnMove(r.rest, thing([3, 0, 4], 2.1, 0.01).drawn)));
});

test('a rider under a parent group is moved in the world frame, not the group\'s', () => {
  const r = thing([0, 0, 0], 0, 0.1, 0.1), move = drawnMove(r.rest, r.drawn);
  const scene = new THREE.Group(), people = new THREE.Group(), holder = new THREE.Object3D();
  people.position.set(5, 0, 0); scene.add(people); people.add(holder); holder.position.set(-5, 0.5, 0);
  carry(holder, move);
  const want = new THREE.Vector3(0, 0.5, 0).applyMatrix4(r.drawn);
  assert.ok(holder.getWorldPosition(new THREE.Vector3()).distanceTo(want) < 1e-9);
});
