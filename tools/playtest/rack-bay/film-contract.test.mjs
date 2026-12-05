import test from 'node:test';
import assert from 'node:assert/strict';
import {filmBodies, verifyFilmBody, filmVideo} from './film-contract.mjs';
const catalogue = {format: 'souls/bodies/1', bodies: ['a', 'b', 'c'].map((preset, i) => ({preset, hash: String(i + 1).repeat(64)}))};
test('a film may use the ordinary default humanoids without a replacement BODY catalogue', () => {
  assert.equal(filmBodies(null, undefined, 5), null);
});
test('explicit custom-BODY films retain one distinct admitted revision per visible Soul', () => {
  assert.throws(() => filmBodies(catalogue, undefined, 3));
  assert.throws(() => filmBodies(catalogue, 'a,b', 3));
  assert.throws(() => filmBodies(catalogue, 'a,a,c', 3));
  const aliases = structuredClone(catalogue); aliases.bodies[1].hash = aliases.bodies[0].hash;
  assert.throws(() => filmBodies(aliases, 'a,b,c', 3));
  const bodies = filmBodies(catalogue, 'a,b,c', 3);
  assert.equal(verifyFilmBody({body: bodies[0].hash}, bodies[0]), true);
  assert.equal(verifyFilmBody({}, bodies[0]), false);
  assert.equal(verifyFilmBody({body: bodies[1].hash}, bodies[0]), false);
});
test('film metadata requires measured 720p dimensions and a valid frame rate', () => {
  const stream = {width: 1280, height: 720, avg_frame_rate: '25/1'};
  assert.deepEqual(filmVideo(stream), {width: 1280, height: 720, fps: 25, speed: 1, uncut: true});
  assert.throws(() => filmVideo({...stream, height: 719}));
  assert.throws(() => filmVideo({...stream, avg_frame_rate: '0/0'}));
});
