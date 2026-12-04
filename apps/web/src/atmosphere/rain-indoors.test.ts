// #5990: camera-local rain is hidden for a camera under a roof (node --test apps/web/src/atmosphere/rain-indoors.test.ts).
// A god world's atmosphere asks the cover probe (world-env.ts CoverProbe, an upward ray into the drawn things) whether the
// camera is indoors; WorldAtmosphere then hides the rain. Eden 2026's classroom (core/hall@2, eden-classroom-1) is drawn
// with `roof: "none"`: open-topped walls with the sky above, so rain falls into it. The same hall with a roof covers the
// camera; outside it, nothing does.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import * as THREE from 'three';
import { GENERATORS, type Value } from '@souls/generators';
import { CORE_KIT, WorldModel, type Entity } from '@souls/world-compiler';
import { meshFor, type MeshCtx } from '../gen-mesh/registry.ts';
import { MaterialLib } from '../gen-mesh/materials.ts';
import '../gen-mesh/building.mesh.ts';
import { CoverProbe } from '../world-env.ts';

// eden-classroom-1's params in worlds/templates/eden-2026.json, with its roof as given
function classroom(roof: string) {
  const w = new WorldModel({ constants: { extent: 1000, ground: 'land' }, seed: 'c1' });
  for (const d of CORE_KIT) w.defineDef(d, 'core', 0);
  const def = w.def('core/hall@2')!;
  const params: Record<string, unknown> = Object.fromEntries(Object.entries({ ...GENERATORS['building/1'].params, ...def.params }).filter(([, f]) => f.default !== undefined).map(([k, f]) => [k, f.default]));
  Object.assign(params, { w: 16, d: 19, floorHeight: 2.6, roof, windows: 0, plan: { floors: [{ rooms: [{ id: 'classroom', name: 'Classroom', rect: [0, 0, 16, 19] }],
    exterior: [{ room: 'classroom', wall: 's', kind: 'door', at: 0.5, width: 1.5, leaf: false }, { room: 'classroom', wall: 'n', kind: 'door', at: 0.5, width: 1.5, leaf: false }] }], stairs: [] } });
  const e = { id: 'c1', def: def.ref, in: { parent: 'world' }, by: 'c1', born: 0, v: 1, params } as Entity;
  const ctx = { def, entity: e, params, args: def.make.kind === 'gen' ? def.make.args ?? {} : {}, baked: w.bake(def, params as Record<string, Value>, 7), model: w, materials: new MaterialLib(), tint: (_k: string, f: string) => f } as unknown as MeshCtx;
  const root = new THREE.Group(); root.add(meshFor(def)!.build(ctx)!); root.updateMatrixWorld(true);
  return root;
}
const covered = (root: THREE.Object3D, x: number, y: number, z: number) => new CoverProbe(() => [root]).test(x, y, z);
/** Camera spots over the room's floor at sitting and standing eye height, a metre apart (off the room's centre line, where
 *  the hanging lights are: a camera right under one reads as covered in either hall). */
const spots: [number, number, number][] = [];
for (let x = -7.5; x <= 7.5; x += 1) for (let z = -9; z <= 9; z += 1.5) for (const y of [1.2, 1.7]) spots.push([x, y, z]);

test('a camera inside the roofed hall is under cover everywhere in the room; outside it is not', () => {
  const hall = classroom('gable');
  for (const [x, y, z] of spots) assert.equal(covered(hall, x, y, z), true, `inside at (${x}, ${y}, ${z})`);
  for (const [x, z] of [[0, 14], [12, 0], [-12, -3]]) assert.equal(covered(hall, x, 1.7, z), false, `outside at (${x}, ${z})`);
});

test("Eden 2026's classroom has no roof: a camera inside it is under open sky, so rain is drawn there", () => {
  const hall = classroom('none');
  for (const [x, y, z] of spots) assert.equal(covered(hall, x, y, z), false, `inside at (${x}, ${y}, ${z})`);
});
