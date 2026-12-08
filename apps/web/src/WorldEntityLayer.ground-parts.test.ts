// Offline: node --import=./tools/test-harness/web-loader.mjs --test apps/web/src/WorldEntityLayer.ground-parts.test.ts
// #7047: the entity layer bakes the ground it draws a tile per step, so its first build and fill hand the main thread back
// between tiles: before a thing that drapes on the ground (a road, an area), before a terrain sector, and before a coarse
// sector is refined; and a builder that gives steps (a draped area) builds its thing in parts. Built in parts, the picture
// is the same as built at once, vertex for vertex.
import test from 'node:test';
import assert from 'node:assert/strict';
import * as THREE from 'three';
import { registerHooks } from 'node:module';
import { CORE_KIT, WorldModel, applyBatch, coreRef, type Entity } from '@souls/world-compiler';

type Inner = {
  model: WorldModel; drawn: Map<string, { obj: THREE.Object3D }>; sectors: Map<string, THREE.Mesh>; coarse: Set<string>;
  draw(e: Entity, ease: boolean): void; groundReady(e: Entity, until: number): boolean; partsReady(e: Entity, until: number): boolean;
  terrainSteps(): Generator<void>; parts: unknown; dropParts(): void;
  rebuildTerrain(): void; refineCoarseSector(at: [number, number] | null, until?: number): boolean;
};

async function layerClass() {
  (globalThis as { location?: unknown }).location ??= new URL('http://offline.invalid/w/fixture');
  const index = new URL('./gen-mesh/index.ts', import.meta.url).href;
  const hook = registerHooks({ load(url, ctx, next) { return url === index ? { format: 'module', shortCircuit: true, source: "export { meshFor } from './registry.ts';" } : next(url, ctx); } });
  const { WorldEntityLayer } = await import('./WorldEntityLayer.ts').finally(() => hook.deregister());
  await import('./gen-mesh/roads.mesh.ts'); await import('./gen-mesh/areas.mesh.ts');
  return WorldEntityLayer;
}

/** A world with hills (so a tile bake is real work) and a long road over them, across many tiles. Fresh each time: no tile baked. */
function world(): { model: WorldModel; road: Entity; lawn: Entity } {
  const model = new WorldModel({ constants: { extent: 400, ground: 'land' }, seed: 'ground-parts' });
  for (const d of CORE_KIT) model.defineDef(d, 'core', 0);
  const r = applyBatch(model, { ops: [
    { op: 'place', def: coreRef('hill'), name: 'hill-a', p: [-90, 40], params: { height: 18, radius: 70 } },
    { op: 'place', def: coreRef('hill'), name: 'hill-b', p: [110, -60], params: { height: 12, radius: 90 } },
    { op: 'define', def: { schema: 'def/1', name: 'road', version: 1, form: 'path', layer: 'surface', size: { box: [10, 0.1, 10] }, make: { kind: 'gen', gen: 'road/1' } } },
    { op: 'place', def: 'road@1', name: 'long-road', shape: { path: [[-170, 30], [-60, 50], [60, -40], [170, -70]], width: 6 } },
    { op: 'define', def: { schema: 'def/1', name: 'lawn', version: 1, form: 'area', layer: 'surface', size: { box: [10, 0.1, 10] }, make: { kind: 'gen', gen: 'lawn/1' } } },
    { op: 'place', def: 'lawn@1', name: 'wide-lawn', shape: { area: [[-150, -120], [120, -140], [150, 110], [-130, 150]] }, params: { stripes: true } },
  ] } as never, 'god', 1);
  assert.equal(r.result.accepted, true, JSON.stringify(r.result));
  return { model, road: model.get('long-road')!, lawn: model.get('wide-lawn')! };
}

function layerOn(Layer: Awaited<ReturnType<typeof layerClass>>, model: WorldModel) {
  const layer = new Layer((p: string) => p), inner = layer as unknown as Inner;
  inner.model = model; layer.active = true;
  return { layer, inner };
}
const baked = (m: WorldModel) => m.terrain.baked().size;
/** Every vertex of every mesh under `o`, in traversal order. */
const vertices = (o: THREE.Object3D) => { const out: number[][] = []; o.traverse((c) => { const g = (c as THREE.Mesh).geometry; if ((c as THREE.Mesh).isMesh && g?.attributes.position) out.push([...(g.attributes.position.array as Float32Array)]); }); return out; };

test('a road over many tiles: its ground is baked a tile per step before it is built, and it is the same road as built at once', async () => {
  const Layer = await layerClass();
  const once = world(), a = layerOn(Layer, once.model);
  a.inner.draw(once.road, false);
  const whole = vertices(a.inner.drawn.get(once.road.id)!.obj);
  assert.ok(whole.length > 0 && baked(once.model) >= 8, `the road reads many tiles (${baked(once.model)})`);

  const parts = world(), b = layerOn(Layer, parts.model);
  // a slice that is always over: each call bakes one tile and hands back
  let calls = 0; while (!b.inner.groundReady(parts.road, -Infinity)) { calls++; assert.equal(baked(parts.model), calls, 'one tile per step'); }
  assert.ok(calls >= 8, `baked in ${calls} steps`);
  const before = baked(parts.model);
  b.inner.draw(parts.road, false);
  assert.equal(baked(parts.model), before, 'building the road bakes nothing more: its ground was ready');
  assert.deepEqual(vertices(b.inner.drawn.get(parts.road.id)!.obj), whole, 'the same road, vertex for vertex');
  assert.equal(b.inner.groundReady(parts.road, -Infinity), true, 'ready at once the second time');
  a.layer.dispose(); b.layer.dispose();
});

test('terrain sectors drawn from their tiles bake them a step each; the ground is the same as rebuilt at once', async () => {
  const Layer = await layerClass();
  const once = world(), a = layerOn(Layer, once.model);
  a.inner.rebuildTerrain();
  const parts = world(), b = layerOn(Layer, parts.model);
  let steps = 0; for (const _ of b.inner.terrainSteps()) steps++;
  assert.ok(steps > b.inner.sectors.size, `more steps (${steps}) than sectors (${b.inner.sectors.size}): a tile each`);
  assert.equal(steps, b.inner.sectors.size + baked(parts.model), 'one step per tile baked and one per sector');
  assert.deepEqual([...b.inner.sectors.keys()], [...a.inner.sectors.keys()]);
  for (const [key, mesh] of a.inner.sectors) assert.deepEqual(vertices(b.inner.sectors.get(key)!), vertices(mesh), `sector ${key}`);
  a.layer.dispose(); b.layer.dispose();
});

test('a coarse sector is refined after its tiles are baked, one per call when the slice is over; the same sector as at once', async () => {
  const Layer = await layerClass();
  const once = world(), a = layerOn(Layer, once.model), parts = world(), b = layerOn(Layer, parts.model);
  a.inner.coarse.add('0,0'); b.inner.coarse.add('0,0');
  assert.equal(a.inner.refineCoarseSector(null), true);
  let calls = 0; while (b.inner.coarse.has('0,0')) { assert.equal(b.inner.refineCoarseSector(null, -Infinity), true); calls++; }
  assert.equal(calls, baked(parts.model) + 1, 'a call per tile, then the sector');
  assert.ok(calls > 2);
  assert.deepEqual(vertices(b.inner.sectors.get('0,0')!), vertices(a.inner.sectors.get('0,0')!));
  assert.equal(b.inner.refineCoarseSector(null, -Infinity), false, 'none left');
  a.layer.dispose(); b.layer.dispose();
});

test('a wide lawn (a builder with steps) is built in parts between tasks, and is the same lawn as built at once', async () => {
  const Layer = await layerClass();
  const once = world(), a = layerOn(Layer, once.model);
  a.inner.draw(once.lawn, false);
  const whole = vertices(a.inner.drawn.get(once.lawn.id)!.obj);
  assert.ok(whole.length > 0 && whole[0].length > 30000, 'a wide lawn');

  const parts = world(), b = layerOn(Layer, parts.model);
  while (!b.inner.groundReady(parts.lawn, -Infinity)) { /* its ground first, a tile per step */ }
  let calls = 1; while (!b.inner.partsReady(parts.lawn, -Infinity)) calls++;
  assert.ok(calls >= 20, `built in ${calls} parts`);
  assert.equal(b.inner.partsReady(parts.lawn, -Infinity), true, 'built: ready at once');
  b.inner.draw(parts.lawn, false);
  assert.equal(b.inner.parts, null, 'draw took the part-built lawn');
  assert.deepEqual(vertices(b.inner.drawn.get(parts.lawn.id)!.obj), whole, 'the same lawn, vertex for vertex');

  // a build left half way (the first build was stopped, or moved on to another thing) is dropped, not drawn
  const again = world(), c = layerOn(Layer, again.model);
  assert.equal(c.inner.partsReady(again.lawn, -Infinity), false);
  assert.ok(c.inner.parts); c.inner.dropParts(); assert.equal(c.inner.parts, null);
  c.inner.draw(again.lawn, false);
  assert.deepEqual(vertices(c.inner.drawn.get(again.lawn.id)!.obj), whole, 'drawn at once after a dropped part-build');
  a.layer.dispose(); b.layer.dispose(); c.layer.dispose();
});

test('a builder that is not a world builder keeps its steps through the look wrapper, and they give what build gives', async () => {
  await layerClass();
  const { registerMesh, meshFor, runSteps } = await import('./gen-mesh/registry.ts');
  registerMesh({ gen: 'test-steps/1', *buildSteps() { const g = new THREE.Group(); for (let i = 0; i < 3; i++) { g.add(new THREE.Mesh(new THREE.BoxGeometry(1 + i, 1, 1))); yield; } return g; } });
  const { model } = world();
  const def = { ref: 'test-steps@1', hash: 'h', tags: [], make: { kind: 'gen', gen: 'test-steps/1' } } as never;
  const b = meshFor(def)!; assert.ok(b.buildSteps, 'steps kept');
  const ctx = { def, entity: { id: 'x', def: 'test-steps@1', in: { parent: 'world' } }, params: {}, args: {}, model } as never;
  let n = 0; const steps = b.buildSteps!(ctx); let s; while (!(s = steps.next()).done) n++;
  assert.equal(n, 3);
  assert.deepEqual(vertices(s.value!), vertices(b.build(ctx)!));
  assert.deepEqual(vertices(runSteps(b.buildSteps!(ctx))!), vertices(b.build(ctx)!));
});
