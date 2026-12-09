// Mesh halves of generators: one id → one builder. Files named `*.mesh.ts` anywhere under
// gen-mesh/ register themselves (Vite glob), so lanes add files without touching this one.
// Owner: L1. Spec <eden4>/33 §4.3.
import type * as THREE from 'three';
import type { Baked, Value } from '@souls/generators';
import type { Entity, StoredDef, WorldModel } from '@souls/world-compiler';
import type { MaterialLib } from './materials.ts';
import { applyLook, buildOnOutline, buildOnOutlineSteps, lookKey } from './vocab-look.ts';

export type MeshCtx = {
  /** Immutable architectural capture: no implicit camera-dependent roof/storey cuts. */
  canonicalContext?: boolean;
  /** A preview build (God mode's ghost of an edit): drawn once, with no live hooks (#5766: a slide face is not registered). */
  preview?: boolean;
  def: StoredDef;
  entity: Entity;
  /** Instance params with generator and def defaults filled. */
  params: Record<string, Value>;
  /** Def-level `make.args`. */
  args: Record<string, unknown>;
  baked: Baked;
  model: WorldModel;
  materials: MaterialLib;
  /** Colour for a tint key: instance param → def palette → fallback. */
  tint(key: string | undefined, fallback: string): string;
};

export type MeshBuilder = {
  /** Generator id (e.g. 'kit/2'), or `tag:<name>` to match defs by tag before the generator (flags, signs). */
  gen: string;
  /** Build the picture in the entity's local frame (origin at its base, +z front). Null = nothing to draw. */
  build(ctx: MeshCtx): THREE.Object3D | null;
  /** Entities with the same key share geometry/materials and may be instanced (L1). Null = unique. */
  instanceKey?(ctx: MeshCtx): string | null;
  /** True if the builder places things in world coordinates (path/area forms that drape on terrain). */
  world?: boolean;
  /** #7047: the same picture in steps, for a builder whose one thing can be seconds of work (a wide draped area): each
   *  `yield` is a point where the page may hand the main thread back. `build` is these steps run to the end. */
  buildSteps?(ctx: MeshCtx): Generator<void, THREE.Object3D | null>;
};

const builders = new Map<string, MeshBuilder>();
/** A builder gives `build`, or `buildSteps` (then `build` runs them to the end, so both give the same picture). */
export function registerMesh(b: MeshBuilder | (Omit<MeshBuilder, 'build'> & Required<Pick<MeshBuilder, 'buildSteps'>>)) {
  builders.set(b.gen, 'build' in b ? b : { ...b, build: (ctx) => runSteps(b.buildSteps(ctx)) });
}
/** Runs a builder's steps to the end (one task). */
export function runSteps<T>(steps: Generator<void, T>): T { for (;;) { const step = steps.next(); if (step.done) return step.value; } }
export function meshFor(def: StoredDef): MeshBuilder | undefined {
  // tag builders (creature, flag, sign-text) draw generated shapes; a stored model is always drawn by `mesh`
  if (def.make.kind !== 'mesh') for (const t of def.tags) { const byTag = builders.get(`tag:${t}`); if (byTag) return looked(byTag); }
  const b = def.make.kind === 'gen' ? builders.get(def.make.gen) : def.make.kind === 'mesh' ? builders.get('mesh') : undefined;
  return b && looked(b);
}
/** VOCAB-MECH: every builder gets the catalogue's look conventions (stretch, warp, paint, wear, state roles; vocab-look.ts),
 *  laid on the thing's outline when it has one (#6895).
 *  An instance with a look is never merged into the plain instances' InstancedMesh. */
const wrapped = new WeakMap<MeshBuilder, MeshBuilder>();
function looked(b: MeshBuilder): MeshBuilder {
  if (b.world) return b;
  let w = wrapped.get(b);
  if (!w) {
    const steps = b.buildSteps;
    w = { ...b, build: (ctx) => buildOnOutline((c) => applyLook(b.build(c), c), ctx), instanceKey: b.instanceKey ? (ctx) => (lookKey(ctx) ? null : b.instanceKey!(ctx)) : undefined,
      // #7047: a builder with steps keeps them, with the same look laid on as `build`
      buildSteps: steps ? (ctx) => buildOnOutlineSteps(function* (c) { return applyLook(yield* steps.call(b, c), c); }, ctx) : undefined };
    wrapped.set(b, w);
  }
  return w;
}
export function registeredMeshes() { return [...builders.keys()].sort(); }

