// #6933: a creator's fresh build comes into view once. On a world the new engine runs, the creator's agent builds from
// its own chat (the creator Start places its first build near where Souls arrive), so the creator's page may be looking
// elsewhere, from far above, or from under God Mode. When the page's stream shows new things standing in the world (not
// in a body's hand, not a body), and they are not already on screen near enough to see, the camera flies to them, as a
// command's "Go there" does (GodModal.tsx), once for each new batch. #8254: God Mode is never closed here: open, it stays
// open over the flight, so the owner who asked for the build sees its ticket reach Done there, and the build stands in
// view when they close it. Nothing here moves anything but the camera, and only through `flyTo`; a later build that is
// already in view leaves the camera alone.
import * as THREE from 'three';
import { buildFound, buildNodes, isThing, placedAt, type BuildNode } from '../v2-engine/creator-build.ts';
import { flyTo } from './camera.ts';

type Nodes = ReadonlyMap<string, BuildNode>;
/** How often the page's nodes are looked at. */
export const LOOK_MS = 500;
/** Nearer than this, a thing about a metre across reads on the page. */
export const SEEN_M = 45;
/** How far in from the picture's edges a thing counts as on screen (a share of the half-width and half-height). */
const EDGE = 0.85;

/** Whether `n` is held: a body, or a thing whose parent chain passes through a body. */
function held(nodes: Nodes, n: BuildNode): boolean {
  for (let p: BuildNode | undefined = n, hops = 0; p && hops < 64; p = p.parent ? nodes.get(p.parent) : undefined, hops++) {
    if (p.soul || /:(humanoid|body)$/.test(p.kind.split('@')[0]!)) return true;
  }
  return false;
}

/** The things `nodes` holds that `known` does not, standing in the world, by id. */
export function freshThings(nodes: Nodes, known: ReadonlySet<string>): string[] {
  const out: string[] = [];
  for (const n of nodes.values()) if (!known.has(n.id) && isThing(n) && !held(nodes, n)) out.push(n.id);
  return out;
}

/** Where a batch of things stands: the middle of their places (metres, the world's frame) and how far they spread. */
export function batchFocus(points: readonly [number, number, number][]): { x: number; y: number; z: number; span: number } | null {
  if (!points.length) return null;
  const lo = [Infinity, Infinity, Infinity], hi = [-Infinity, -Infinity, -Infinity];
  for (const p of points) for (let k = 0; k < 3; k++) { lo[k] = Math.min(lo[k]!, p[k]!); hi[k] = Math.max(hi[k]!, p[k]!); }
  return { x: (lo[0]! + hi[0]!) / 2, y: (lo[1]! + hi[1]!) / 2, z: (lo[2]! + hi[2]!) / 2, span: Math.max(hi[0]! - lo[0]!, hi[2]! - lo[2]!) };
}

/** Whether every point is in the camera's picture, away from its edges, and near enough to read. */
export function inView(camera: THREE.Camera, points: readonly [number, number, number][]): boolean {
  camera.updateMatrixWorld();
  const eye = new THREE.Vector3().setFromMatrixPosition(camera.matrixWorld), v = new THREE.Vector3();
  return points.every((p) => {
    v.set(p[0], p[1], p[2]);
    if (v.distanceTo(eye) > SEEN_M) return false;
    v.project(camera);
    return v.z < 1 && Math.abs(v.x) <= EDGE && Math.abs(v.y) <= EDGE;
  });
}

type Host = { __soulsEntity?: { camera?: THREE.Camera } };

/** Watches the page's nodes for the creator; returns its stop. The world as found is what the stream shows once it has
 *  played the parts that were there when the page opened (#8060: taken from its first nodes, the parts it was still
 *  catching up on came as one fresh build, and God Mode opened during a page's load closed and the camera flew off).
 *  `god`: whether God Mode is open over the picture (god-store.ts), which hides what is in view; `stream`: the page's
 *  nodes and whether the world as found has been shown (creator-build.ts). */
export function watchFreshBuilds(god: { open(): boolean }, stream: { nodes(): Nodes | null; found(): boolean } = { nodes: buildNodes, found: buildFound }): () => void {
  let known: Set<string> | null = null, waiting: string[] = [];
  const look = () => {
    const nodes = stream.nodes();
    if (!nodes?.size || !stream.found()) { known = null; waiting = []; return; }
    if (!known) { known = new Set(nodes.keys()); return; }
    const fresh = freshThings(nodes, known);
    for (const id of fresh) known.add(id);
    // a batch is looked at once its things have places; one the stream shows without one yet waits a look
    const batch = [...waiting, ...fresh].filter((id) => nodes.has(id));
    const points = batch.map((id) => placedAt(nodes, id));
    if (points.some((p) => !p)) { waiting = batch; return; }
    waiting = [];
    const at = points as [number, number, number][], f = batchFocus(at), camera = (window as unknown as Host).__soulsEntity?.camera;
    if (!f || !camera || (!god.open() && inView(camera, at))) return;
    flyTo(f.x, f.y + 0.5, f.z, { distance: Math.max(18, f.span * 1.6 + 8) });
  };
  const t = setInterval(look, LOOK_MS);
  return () => clearInterval(t);
}
