// Offline: node --test apps/web/src/ride-carriers.test.ts
// D1: any native carrier is a ride (balloon, ferris wheel, carousel, punt), not only balloon-tagged things.
import test from 'node:test';
import assert from 'node:assert/strict';
import {isRideCarrierDef, carrierIdOf, recordedCarriers, carrierPoses, hasOwnCars} from './ride-carriers.ts';
import {isRideBalloonDef} from './gen-mesh/kits/ride-balloon.ts';
import {rideEntry, riderAzimuths, ridingCarrier} from './WorldBroadcast.ts';

test('a ferris wheel or carousel with a carrier component is a ride; it is not a ride balloon', () => {
  const wheel = {tags: ['ferris-wheel', 'attraction'], components: {carrier: {seats: 2}}};
  assert.equal(isRideCarrierDef(wheel), true); assert.equal(isRideBalloonDef(wheel), false);
  assert.equal(isRideCarrierDef({tags: ['balloon', 'carrier'], components: {hover: {}}}), true);
  assert.equal(isRideCarrierDef({tags: ['tree'], components: {}}), false);
  assert.equal(isRideCarrierDef(undefined), false);
});

test('a god ride\'s carrier id mirrors the server: its name when free, else ride-<thing id>', () => {
  const none = () => false;
  assert.equal(carrierIdOf({id: 'e_12AB', name: 'resort-ferris-wheel'}, none), 'resort-ferris-wheel');
  assert.equal(carrierIdOf({id: 'e_12AB', name: 'Big Wheel'}, none), 'ride-e_12ab');
  assert.equal(carrierIdOf({id: 'e_12AB'}, none), 'ride-e_12ab');
  assert.equal(carrierIdOf({id: 'e_12AB', name: 'wheel'}, id => id === 'wheel'), 'ride-e_12ab');
});

test('recorded carriers (a punt, a wheel car) are framed where the frame has them, so a rider in one counts as riding', () => {
  const records = {s1: {human: {}}, 'pond-punt': {def: 'rowing-punt', carrier: {phase: 'aloft'}}, 'resort-ferris-wheel': {def: 'hot-air-balloon', carrier: {phase: 'aloft'}}, 'eden-balloon': {carrier: {}}};
  const ids = recordedCarriers(records);
  assert.deepEqual(ids, ['eden-balloon', 'pond-punt', 'resort-ferris-wheel']);
  const frame = {'pond-punt': {p: [3, 0, 4], yaw: 1}, 'resort-ferris-wheel': {p: [-20, 9, -9], yaw: 0}};
  const poses = carrierPoses(ids, frame, new Set(['eden-balloon']));
  assert.deepEqual(poses.map(c => c.id), ['pond-punt', 'resort-ferris-wheel']);
  // a rider 9 m up at the wheel's car is riding it (the camera frames it with its car), one on the grass below is not
  assert.ok(ridingCarrier([-20, 9.3, -9], poses)); assert.equal(ridingCarrier([-20, 0, -9], poses), null);
});

test('#2198: a big wheel with hanging gondolas is ridden in its own cars; the core wheel (round pods) still gets a drawn car', () => {
  assert.equal(hasOwnCars({make: {kind: 'gen', args: {shapes: [{kind: 'box', role: 'wheel'}, {kind: 'box', role: 'gondola', pivot: [0, 2, 0]}]}}}), true);
  assert.equal(hasOwnCars({make: {kind: 'gen', args: {shapes: [{kind: 'sphere', role: 'wheel'}]}}}), false);
  assert.equal(hasOwnCars({make: {kind: 'mesh'}}), false);
  assert.equal(hasOwnCars(undefined), false);
});

test('the card names a ride pose, never the idle doing; the server\'s body line reads as written', async () => {
  const {doingText} = await import('./place-names.ts');
  assert.equal(doingText('standing around', 'ride'), 'Riding');
  assert.equal(doingText('standing around', 'row'), 'Rowing');
  assert.equal(doingText('standing around', 'board'), 'Boarding');
  assert.equal(doingText('riding the ferris wheel', 'ride'), 'Riding the ferris wheel');
});

test('#1976: a wheel\'s car is drawn fixed to its rim by an arm to the wheel\'s plane; none while parked in front of it', async () => {
  const {rimArm} = await import('./WorldRideCars.ts');
  // a wheel at (12, 46) turned 0.3: its front is (sin 0.3, cos 0.3); its car faces into it (Core yaw -0.3 - pi/2, server god/rides.ts)
  const w: [number, number] = [12, 46], yaw = -0.3 - Math.PI / 2, out = (d: number, y: number) => [w[0] + Math.sin(0.3) * d, y, w[1] + Math.cos(0.3) * d];
  const on = rimArm(out(1.56, 1.15), yaw, w);
  assert.ok(on !== null && Math.abs(on - 0.81) < 1e-9, `the arm reaches from the car's wall to the wheel's plane: ${on}`);
  assert.equal(rimArm(out(5.6, 0), yaw, w), null, 'parked at its home in front of the wheel: no arm');
  assert.equal(rimArm(out(1.56, 1.15), yaw + Math.PI, w), null, 'a car facing away from the wheel gets no arm');
});

test('#6977: a ride shown again opens on the next clear side, not the side it opened on before', () => {
  const all = () => true, first = rideEntry(0, 0, all), second = rideEntry(0, first.next, all);
  assert.equal(first.azimuth, riderAzimuths(0)[0]);
  assert.ok(Math.abs(second.azimuth - first.azimuth) > Math.PI / 4, 'another side, a quarter turn or more round');
  // a blocked side is passed over, and the side after the one taken is where the next entry starts
  const blocked = (a: number) => Math.abs(a - riderAzimuths(0)[1]) > 1e-9, third = rideEntry(0, first.next, blocked);
  assert.equal(third.azimuth, riderAzimuths(0)[2]); assert.equal(third.next, 3);
  // nothing clear: the side in turn, still moving on
  assert.deepEqual(rideEntry(0, 7, () => false), { azimuth: riderAzimuths(0)[7], next: 0 });
});
