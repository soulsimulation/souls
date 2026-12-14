// #8151: God Mode's flights go to the world viewer's own camera when one listens, and fly themselves when none does.
import test from 'node:test';
import assert from 'node:assert/strict';
import { onFlyToRequest, requestFlyTo } from './look-at-request.ts';

test('a fly-to request is taken by the viewer that listens, and only once', () => {
  const target = new EventTarget(), got: unknown[] = [];
  assert.equal(requestFlyTo({ x: 1, y: 0, z: 2, distance: 45 }, target), false, 'no viewer: the caller flies');
  const off = onFlyToRequest((at) => { got.push(at); return true; }, target);
  const second = onFlyToRequest((at) => { got.push(['second', at]); return true; }, target);
  assert.equal(requestFlyTo({ x: 3, y: 1, z: -7, distance: 28 }, target), true);
  assert.deepEqual(got, [{ x: 3, y: 1, z: -7, distance: 28 }]);
  assert.equal(requestFlyTo({ x: NaN, y: 0, z: 1, distance: 28 }, target), false, 'not a point: nothing asked');
  off(); second();
  assert.equal(requestFlyTo({ x: 1, y: 0, z: 1, distance: 28 }, target), false);
  assert.equal(got.length, 1);
});

test('a viewer that cannot fly leaves the flight to the caller', () => {
  const target = new EventTarget();
  const off = onFlyToRequest(() => false, target);
  assert.equal(requestFlyTo({ x: 1, y: 0, z: 1, distance: 28 }, target), false);
  off();
});
