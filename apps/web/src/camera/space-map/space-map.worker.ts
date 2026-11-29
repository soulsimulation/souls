// C06 (#5346): the space map's worker. It takes the stream's snapshot and parts (the same `{t: 'snapshot', s}` and
// `{t: 'part', p}` messages the stream worker sends the page) or an old world's scene (`{t: 'scene', scene}`), keeps
// the nodes, and answers each with the tiles it redrew (`{t: 'tiles', u: TileUpdate, ms}`), transferring their arrays.
// An edit redraws only the tiles its nodes (and their children) touched before and after.

import { SpaceBuilder } from './build.ts';
import { itemsOf, itemsOfScene, terrainOf, type MapNode } from './inputs.ts';
import type { SpatialScene } from '../../../../../mars/viewer/engine/spatial/types.ts';
import type { TileUpdate } from './space-map.ts';

export type SpaceIn =
  | { t: 'snapshot'; s: { nodes: MapNode[]; removed: string[] } }
  | { t: 'part'; p: { nodes: MapNode[]; removed: string[] } }
  | { t: 'scene'; scene: Pick<SpatialScene, 'obstacles'> };
export type SpaceOut = { t: 'tiles'; u: TileUpdate; ms: number };

/** The map's state in a worker (or anywhere): feed it messages, get updates. */
export class SpaceWorkerState {
  readonly nodes = new Map<string, MapNode>();
  private readonly children = new Map<string, Set<string>>();
  readonly builder = new SpaceBuilder();

  receive(msg: SpaceIn): TileUpdate | null {
    const dirty = new Set<number>();
    if (msg.t === 'scene') { this.builder.set('scene', itemsOfScene(msg.scene), dirty); return this.builder.draw(dirty); }
    const c = msg.t === 'snapshot' ? msg.s : msg.p;
    if (!c) return null;
    const touched = new Set<string>();
    for (const id of c.removed) { this.unlink(id); this.nodes.delete(id); this.builder.set(id, [], dirty); this.subtree(id, touched); }
    let terrain = false;
    for (const n of c.nodes) {
      this.unlink(n.id); this.nodes.set(n.id, n);
      if (n.parent) { let s = this.children.get(n.parent); if (!s) this.children.set(n.parent, (s = new Set())); s.add(n.id); }
      if (n.tiles?.length && n.tileSize) terrain = true;
      this.subtree(n.id, touched);
    }
    if (terrain) {
      const ground = c.nodes.find((n) => n.tiles?.length && n.tileSize);
      this.builder.terrain = terrainOf(ground);
      for (const k of this.builder.allTiles()) dirty.add(k);
    }
    for (const id of touched) { const n = this.nodes.get(id); if (n) this.builder.set(id, itemsOf(this.nodes, n), dirty); }
    const u = this.builder.draw(dirty);
    if (terrain) u.terrain = this.builder.terrain;
    return u;
  }

  private unlink(id: string): void {
    const was = this.nodes.get(id);
    if (was?.parent) this.children.get(was.parent)?.delete(id);
  }

  /** A node and everything below it (an edit to a building moves its floors and rooms). */
  private subtree(id: string, out: Set<string>): void {
    if (out.has(id)) return;
    out.add(id);
    for (const c of this.children.get(id) ?? []) this.subtree(c, out);
  }
}

/** The arrays an update can hand over without copying. */
export function transferables(u: TileUpdate): ArrayBuffer[] {
  const out: ArrayBuffer[] = [];
  for (const t of u.tiles) for (const a of [t.ground, t.bottom, t.top, t.flags, t.room, t.c2, t.c8, t.rooms]) out.push(a.buffer as ArrayBuffer);
  return out;
}

const scope = globalThis as unknown as { onmessage: ((e: MessageEvent<SpaceIn>) => void) | null; postMessage(m: SpaceOut, t: ArrayBuffer[]): void; document?: unknown; WorkerGlobalScope?: unknown };
if (typeof scope.WorkerGlobalScope !== 'undefined' && typeof scope.document === 'undefined') {
  const state = new SpaceWorkerState();
  scope.onmessage = (e) => {
    const t0 = performance.now(), u = state.receive(e.data);
    if (u) scope.postMessage({ t: 'tiles', u, ms: performance.now() - t0 }, transferables(u));
  };
}
