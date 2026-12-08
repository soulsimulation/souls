// #6812: a ride's seats on their own courses turn its drawn ring (seat-turns.ts): one rule for any ring, read from the
// seats' points, whatever the thing is.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import * as THREE from 'three';
import { ringTurn } from './seat-turns.ts';

type V3 = [number, number, number];
/** n seats evenly round `axis` (radius r, centre c), the first at `start` radians; as three.js turns a point. */
function ring(n: number, axis: 'x' | 'y' | 'z', r: number, c: V3, turn = 0): V3[] {
  const first = axis === 'y' ? new THREE.Vector3(r, 0, 0) : axis === 'z' ? new THREE.Vector3(0, -r, 0) : new THREE.Vector3(0, 0, r);
  const about = new THREE.Vector3(axis === 'x' ? 1 : 0, axis === 'y' ? 1 : 0, axis === 'z' ? 1 : 0);
  return Array.from({ length: n }, (_, k) => {
    const p = first.clone().applyAxisAngle(about, (k * 2 * Math.PI) / n + turn);
    return [p.x + c[0], p.y + c[1], p.z + c[2]];
  });
}
const close = (a: number, b: number) => assert.ok(Math.abs(Math.atan2(Math.sin(a - b), Math.cos(a - b))) < 1e-9, `${a} vs ${b}`);

test('a ring of seats upright (a wheel) turns about z by as much as its seats have gone round, as three.js turns it', () => {
  const rests = ring(16, 'z', 13_000, [0, 14_500, 0]);
  for (const turn of [0, Math.PI / 8 + Math.PI / 16, -2.5, Math.PI]) {
    const got = ringTurn(rests, ring(16, 'z', 13_000, [0, 14_500, 0], turn));
    assert.equal(got?.axis, 'z');
    close(got!.angle, turn);
  }
});

test('a ring of seats lying flat (a roundabout) turns about y', () => {
  const rests = ring(6, 'y', 4_000, [0, 1_500, 0]);
  const got = ringTurn(rests, ring(6, 'y', 4_000, [0, 1_500, 0], Math.PI / 3));
  assert.equal(got?.axis, 'y');
  close(got!.angle, Math.PI / 3);
});

test('A2: any other ring needs only its seats: one square to x (neither a wheel nor a roundabout) turns about x', () => {
  const rests = ring(5, 'x', 2_000, [500, 3_000, -200]);
  const got = ringTurn(rests, ring(5, 'x', 2_000, [500, 3_000, -200], 0.7));
  assert.equal(got?.axis, 'x');
  close(got!.angle, 0.7);
  // and its declared order may run either way round
  const back = ringTurn([...rests].reverse(), ring(5, 'x', 2_000, [500, 3_000, -200], 0.7).reverse());
  close(back!.angle, 0.7);
});

test('seats that make no ring, or leave its plane, give no turn: the page keeps its own', () => {
  assert.equal(ringTurn([[0, 0, 0], [1, 0, 0]], [[0, 0, 0], [1, 0, 0]]), null);
  assert.equal(ringTurn([[0, 0, 0], [1, 0, 0], [2, 0, 0]], [[0, 0, 0], [1, 0, 0], [2, 0, 0]]), null);
  const rests = ring(6, 'y', 4_000, [0, 1_500, 0]), lifted = rests.map(([x, y, z]): V3 => [x, y + 2_000, z]);
  assert.equal(ringTurn(rests, lifted), null);
  // a ring tilted off every axis is no turn about one of them
  const tilted = ring(8, 'y', 4_000, [0, 0, 0]).map(([x, y, z]): V3 => [x, y + 0.5 * x, z]);
  assert.equal(ringTurn(tilted, tilted), null);
});
