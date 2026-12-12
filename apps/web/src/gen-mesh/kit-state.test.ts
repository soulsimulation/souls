// #7675: a kit's `@field` gates read the def's state defaults under the entity's own state. A thing the page places from
// the stream (creator-kinds.ts) carries only the fields it maps: a placed apple (core-apple@1, every part gated on
// `@left`) was drawn with no part at all.
import test from 'node:test';
import assert from 'node:assert/strict';
import * as THREE from 'three';
import { WorldModel, coreLibrary, applyBatch } from '@souls/world-compiler';
import { meshFor } from './registry.ts';
import { kitState } from './kit.mesh.ts';
import { MaterialLib } from './materials.ts';

const meshes = (o: THREE.Object3D) => { let n = 0; o.traverse((x) => { if ((x as THREE.Mesh).isMesh) n++; }); return n; };

function drawn(def: string, state: Record<string, number>) {
  const model = new WorldModel({ constants: { ground: 'land' }, seed: 'kit-state' }); model.library = coreLibrary();
  const r = applyBatch(model, { ops: [{ op: 'place', def, name: 'it', p: [0, 0] }] }, 'god', 1);
  assert.equal(r.result.accepted, true, JSON.stringify(r.result));
  const e = model.get('it')!, d = model.resolvedDef(e.def)!;
  return meshFor(d)!.build({ def: d, entity: { ...e, state }, params: Object.fromEntries(Object.entries(d.params).map(([k, v]) => [k, v.default])) as never,
    args: d.make.kind === 'gen' ? d.make.args ?? {} : {}, baked: model.bake(d, e.params ?? {}, e.seed ?? 0), model, materials: new MaterialLib(), tint: (key, fallback) => d.palette?.[key ?? ''] ?? fallback })!;
}

test('a placed apple with only the fields the stream maps is drawn whole, as its def\'s defaults have it', () => {
  const whole = meshes(drawn('core/apple@1', { left: 1, bites: 3 }));
  assert.ok(whole > 0, 'the apple with its state filled is drawn');
  assert.equal(meshes(drawn('core/apple@1', {})), whole, 'no state: drawn whole (left defaults to 1)');
  assert.equal(meshes(drawn('core/apple@1', { bites: 0 })), whole, 'only the field the stream maps');
  assert.ok(meshes(drawn('core/apple@1', { left: 0 })) > 0, 'eaten to the core: its own parts, still drawn');
});

test('kitState: the def\'s defaults, the entity\'s own over them', () => {
  const def = { state: { left: { type: 'number', default: 1 }, open: { type: 'bool', default: false }, note: { type: 'string' } } } as never;
  assert.deepEqual(kitState(def, undefined), { left: 1, open: false });
  assert.deepEqual(kitState(def, { left: 0.3, tint: 'x' }), { left: 0.3, open: false, tint: 'x' });
});
