import assert from 'node:assert/strict';
import test from 'node:test';
import { foremanPoint, openRequest, siteOps, siteScene, stations } from './site.mjs';

const plan = 'mars:rack_bay';
const ground = 'ground';
const at = Object.freeze({ x: 4, z: 48.5 });
const row = (place, kind, at, yaw) => Object.freeze({
  place,
  op: Object.freeze({ op: 'place', kind, at: Object.freeze(at), title: 'stock', ...(yaw === undefined ? {} : { yaw }) }),
});
const list = Object.freeze([
  row('upright_a', 'mars:rack_upright_12ft', [4.3, 0, 8.5], 90_000),
  row('beam_a', 'mars:deck_beam', [2, 0, 6.5]),
  row('upright_b', 'mars:rack_upright_12ft', [3, 0, 9.5], 0),
]);

test('one creator operation per call: plan first, translated stock in list order and yaw in millidegrees', () => {
  const ops = siteOps(list, { plan, ground, at });
  assert.deepEqual(ops, [
    { op: 'place', name: 1, kind: plan, in: ground, at: [4, 0, 48.5], title: 'joined build' },
    { ...list[0].op, in: ground, name: 1, at: [4.3, 0, 48.5] },
    { ...list[1].op, in: ground, name: 1, at: [2, 0, 46.5] },
    { ...list[2].op, in: ground, name: 1, at: [3, 0, 49.5] },
  ]);
  assert.deepEqual(siteOps(list, { plan, ground, at: { x: -2, z: 0 } }).map((op) => op.at), [
    [-2, 0, 0], [4.3 - 6, 0, 0], [-4, 0, -2], [-3, 0, 1],
  ]);
  assert.notStrictEqual(ops[1].at, list[0].op.at);
});

test('scene file uses the plan origin, scene names, and radians', () => {
  const footprint_m = Object.freeze([10, 12]);
  const scene = siteScene(list, Object.freeze({
    plan, name: 'yard', what: 'A build site.', about: 'A plan with its stock.', footprint_m,
  }));
  assert.deepEqual(JSON.parse(JSON.stringify(scene)), {
    schema: 'souls-scene/1',
    name: 'yard',
    what: 'A build site.',
    about: 'A plan with its stock.',
    footprint_m: [10, 12],
    ops: [
      { op: 'place', name: 'plan', kind: plan, in: 'spot', at: [0, 0, 0], title: 'joined build' },
      { ...list[0].op, name: 'part-1', in: 'spot', at: [4.3 - 4, 0, 0], yaw: Math.PI / 2 },
      { ...list[1].op, name: 'part-2', in: 'spot', at: [-2, 0, -2] },
      { ...list[2].op, name: 'part-3', in: 'spot', at: [-1, 0, 1], yaw: 0 },
    ],
  });
  assert.notStrictEqual(scene.footprint_m, footprint_m);
  assert.notStrictEqual(scene.ops[1].at, list[0].op.at);
});

test('builder stations and foreman point are relative to the plan', () => {
  assert.deepEqual(stations({ x: 0, z: 0 }), [
    [-3, 0, -5], [-3.5, 0, -4.134], [-4.5, 0, -4.134], [-5, 0, -5],
  ]);
  assert.deepEqual(stations({ x: 10, z: -2 }), [
    [7, 0, -7], [6.5, 0, -6.134], [5.5, 0, -6.134], [5, 0, -7],
  ]);
  assert.deepEqual(foremanPoint(at), [-6, 0, 34]);
});

test('the open request uses the exact act shape and the Soul client id', () => {
  const scope = '0123456789abcdef0123456789abcdef';
  const kind = 'mars:carry_activity@aabbccdd';
  const request = { op: 'act', verb: 'activity:propose', target: `${scope}-12`, params: { 1: kind } };
  assert.deepEqual(openRequest(`${scope}.12`, kind), request);
  assert.deepEqual(openRequest(`${scope}-12`, kind), request);
});
