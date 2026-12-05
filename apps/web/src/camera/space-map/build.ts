// C06 (#5346): draws the space map's tiles (space-map.ts has the layout) from plain items: boxes, floors, waters, rooms
// and doorways in world metres. A pure function of its input; `SpaceBuilder` keeps the items by owner (a node id) so an
// edit redraws only the tiles the owner's old and new items touch.

import { CELL, DOOR, KEY_SPAN, N, ROOFED, SOFT_COVER, TILE, WATER, emptyRooms, terrainAt, tileKey, type Rooms, type Terrain, type Tile, type TileUpdate } from './space-map.ts';

/** An oriented box: centre, half sizes, yaw (about +y, three's sense), height span; `rel`: heights above the terrain at
 *  its centre (a path's or an area's own boxes); `soft`: soft cover (a canopy), which sight sees through as SOFT. */
export type Box = { t: 'box'; x: number; z: number; hx: number; hz: number; yaw: number; y0: number; y1: number; soft?: boolean; rel?: boolean };
/** A floor surface at height y (flat x, z pairs). */
export type Floor = { t: 'floor'; y: number; ring: Float64Array };
/** A water: its level over a ring, or along a line of a width. */
export type Water = { t: 'water'; level: number; ring?: Float64Array; line?: Float64Array; width?: number };
/** A room: its outline, floor and ceiling; `roof` the top of what covers it. */
export type Room = { t: 'room'; id: string; ring: Float64Array; y0: number; y1: number; roof: number };
/** A doorway: centre, yaw, width; `y` its sill and `height` its opening over it (with both, the opening is drawn
 *  clear: see drawTile). */
export type Door = { t: 'door'; x: number; z: number; yaw: number; width: number; y?: number; height?: number };
export type Item = Box | Floor | Water | Room | Door;

/** Floors this close above the terrain are the ground there (a ground floor's slab). */
const GROUND_FLOOR = 1.5;
/** A doorway's opening is cut from a span that starts no higher than this over its sill. */
const DOOR_SILL = 0.4;

/** An item's plan bounds [x0, z0, x1, z1]. */
export function boundsOf(it: Item): [number, number, number, number] {
  if (it.t === 'box') {
    const c = Math.abs(Math.cos(it.yaw)), s = Math.abs(Math.sin(it.yaw)), ex = it.hx * c + it.hz * s, ez = it.hx * s + it.hz * c;
    return [it.x - ex, it.z - ez, it.x + ex, it.z + ez];
  }
  if (it.t === 'door') { const r = it.width / 2 + CELL; return [it.x - r, it.z - r, it.x + r, it.z + r]; }
  const r = it.t === 'water' && it.line ? it.line : it.ring!, w = it.t === 'water' && it.line ? (it.width ?? 0) / 2 : 0;
  let x0 = Infinity, z0 = Infinity, x1 = -Infinity, z1 = -Infinity;
  for (let i = 0; i < r.length; i += 2) { x0 = Math.min(x0, r[i]); x1 = Math.max(x1, r[i]); z0 = Math.min(z0, r[i + 1]); z1 = Math.max(z1, r[i + 1]); }
  return [x0 - w, z0 - w, x1 + w, z1 + w];
}

/** The tile keys an item's bounds reach. */
function tilesOf(it: Item, out: Set<number>): void {
  const [x0, z0, x1, z1] = boundsOf(it);
  if (!Number.isFinite(x0)) return;
  for (let tz = Math.floor(z0 / TILE); tz <= Math.floor(z1 / TILE); tz++) for (let tx = Math.floor(x0 / TILE); tx <= Math.floor(x1 / TILE); tx++) out.add(tileKey(tx, tz));
}

/** Distance from (x, z) to a line's nearest segment. */
function toLine(l: Float64Array, x: number, z: number): number {
  let best = Infinity;
  for (let i = 0; i + 3 < l.length; i += 2) {
    const ax = l[i], az = l[i + 1], ex = l[i + 2] - ax, ez = l[i + 3] - az, ll = ex * ex + ez * ez;
    const u = ll ? Math.max(0, Math.min(1, ((x - ax) * ex + (z - az) * ez) / ll)) : 0;
    best = Math.min(best, Math.hypot(ax + ex * u - x, az + ez * u - z));
  }
  return best;
}


/** The cells of tile (ox, oz) whose centres a ring holds, as a mask (a scanline fill: one pass over the ring's edges
 *  per row, never a point-in-ring test per cell). */
function ringMask(r: Float64Array, ox: number, oz: number, mask: Uint8Array, xs: Float64Array): boolean {
  mask.fill(0);
  let any = false;
  for (let j = 0; j < N; j++) {
    const z = oz + (j + 0.5) * CELL;
    let n = 0;
    for (let a = 0, b = r.length - 2; a < r.length; b = a, a += 2) {
      const za = r[a + 1], zb = r[b + 1];
      if ((za > z) !== (zb > z) && n < xs.length) xs[n++] = r[a] + ((z - za) * (r[b] - r[a])) / (zb - za);
    }
    if (n < 2) continue;
    const row = xs.subarray(0, n).sort();
    for (let q = 0; q + 1 < n; q += 2) {
      const i0 = Math.max(0, Math.ceil((row[q] - ox) / CELL - 0.5)), i1 = Math.min(N - 1, Math.floor((row[q + 1] - ox) / CELL - 0.5));
      for (let i = i0; i <= i1; i++) { mask[j * N + i] = 1; any = true; }
    }
  }
  return any;
}

const cm = (v: number) => Math.max(-32767, Math.min(32766, Math.round(v * 100)));

/** Draws one tile from the items that reach it, or null when none stands there. */
export function drawTile(tx: number, tz: number, items: readonly Item[], terrain: Terrain | null, roomIndex: (id: string) => number, rooms: Rooms): Tile | null {
  if (!items.length) return null;
  const C = N * N, ox = tx * TILE, oz = tz * TILE;
  // ground: the terrain at each cell's centre
  const g = new Float32Array(C);
  let base = Infinity;
  for (let j = 0; j < N; j++) for (let i = 0; i < N; i++) {
    const h = terrainAt(terrain, ox + (i + 0.5) * CELL, oz + (j + 0.5) * CELL);
    g[j * N + i] = h; if (h < base) base = h;
  }
  base = Math.floor(base) - 1;
  const lo = new Float32Array(C).fill(Infinity), hi = new Float32Array(C).fill(-Infinity), hard = new Uint8Array(C), any = new Uint8Array(C);
  const flags = new Uint8Array(C), room = new Uint16Array(C), roomFloor = new Float32Array(C).fill(-Infinity), touching = new Set<number>();
  const cellRange = (x0: number, z0: number, x1: number, z1: number) => [
    Math.max(0, Math.floor((x0 - ox) / CELL)), Math.max(0, Math.floor((z0 - oz) / CELL)), Math.min(N - 1, Math.floor((x1 - ox) / CELL)), Math.min(N - 1, Math.floor((z1 - oz) / CELL))] as const;
  // waters and floors first: they set the ground the boxes stand on
  const mask = new Uint8Array(C), xs = new Float64Array(4096);
  for (const it of items) {
    if (it.t === 'water' && it.line) {
      // a river: each segment's own cells, within half its width
      const l = it.line, w = (it.width ?? 0) / 2;
      for (let q = 0; q + 3 < l.length; q += 2) {
        const [i0, j0, i1, j1] = cellRange(Math.min(l[q], l[q + 2]) - w, Math.min(l[q + 1], l[q + 3]) - w, Math.max(l[q], l[q + 2]) + w, Math.max(l[q + 1], l[q + 3]) + w);
        for (let j = j0; j <= j1; j++) for (let i = i0; i <= i1; i++) {
          const k = j * N + i;
          if (toLine(l.subarray(q, q + 4), ox + (i + 0.5) * CELL, oz + (j + 0.5) * CELL) > w) continue;
          flags[k] |= WATER; if (it.level > g[k]) g[k] = it.level;
        }
      }
      continue;
    }
    if ((it.t !== 'water' && it.t !== 'floor') || !ringMask(it.ring!, ox, oz, mask, xs)) continue;
    for (let k = 0; k < C; k++) {
      if (!mask[k]) continue;
      if (it.t === 'water') { flags[k] |= WATER; if (it.level > g[k]) g[k] = it.level; }
      else if (it.y <= g[k] + GROUND_FLOOR && it.y > g[k]) g[k] = it.y;
    }
  }
  for (const it of items) {
    if (it.t === 'box') {
      // a cell is in the box when its centre is; a box thinner than a cell is widened to a cell's projected width
      // along that axis, so a thin wall stays a closed line of cells a ray cannot slip through (growing every box
      // instead made the map block 0.3 m short of every wall: measured in Eden, #5346)
      const c = Math.cos(it.yaw), s = Math.sin(it.yaw), grow = (CELL / 2) * (Math.abs(c) + Math.abs(s));
      const hu = it.hx > grow ? it.hx : grow, hv = it.hz > grow ? it.hz : grow;
      const [i0, j0, i1, j1] = cellRange(...boundsOf(it));
      const lift = it.rel ? terrainAt(terrain, it.x, it.z) : 0, y0 = it.y0 + lift, y1 = it.y1 + lift;
      for (let j = j0; j <= j1; j++) for (let i = i0; i <= i1; i++) {
        const px = ox + (i + 0.5) * CELL - it.x, pz = oz + (j + 0.5) * CELL - it.z;
        // the point in the box's frame (three's yaw: x' = x cos + z sin, z' = -x sin + z cos turns local to world)
        const u = px * c - pz * s, v = px * s + pz * c;
        if (Math.abs(u) > hu || Math.abs(v) > hv) continue;
        const k = j * N + i;
        any[k] = 1;
        if (y0 < lo[k]) lo[k] = y0;
        if (y1 > hi[k]) hi[k] = y1;
        if (!it.soft) hard[k] = 1;
      }
    } else if (it.t === 'room') {
      const ri = roomIndex(it.id);
      if (!ri || !ringMask(it.ring, ox, oz, mask, xs)) continue;
      touching.add(ri);
      for (let k = 0; k < C; k++) {
        if (!mask[k] || it.y0 <= roomFloor[k]) continue;
        roomFloor[k] = it.y0; room[k] = ri; flags[k] |= ROOFED;
      }
    } else if (it.t === 'door') {
      const c = Math.cos(it.yaw), s = Math.sin(it.yaw), [i0, j0, i1, j1] = cellRange(...boundsOf(it));
      for (let j = j0; j <= j1; j++) for (let i = i0; i <= i1; i++) {
        const px = ox + (i + 0.5) * CELL - it.x, pz = oz + (j + 0.5) * CELL - it.z;
        if (Math.abs(px * c - pz * s) <= it.width / 2 && Math.abs(px * s + pz * c) <= CELL) flags[j * N + i] |= DOOR;
      }
    }
  }
  // C16 (#5356): a doorway's opening is clear. A wall drawn whole across its doorway (and widened to a cell) stood in
  // the opening from the floor to its top, so no look through any such door passed. The cells the opening's own line
  // crosses (half a cell in from each jamb, so the jambs and a wall that meets one stay closed) keep only what is over
  // the opening: the lintel and the wall above. A doorway on a floor the cell's one span does not start at (an upper
  // storey's, over a wall that runs from the ground) is left as it is: one span cannot hold two openings.
  for (const it of items) {
    if (it.t !== 'door' || it.y === undefined || !it.height) continue;
    const c = Math.cos(it.yaw), s = Math.sin(it.yaw), top = it.y + it.height, [i0, j0, i1, j1] = cellRange(...boundsOf(it));
    for (let j = j0; j <= j1; j++) for (let i = i0; i <= i1; i++) {
      const px = ox + (i + 0.5) * CELL - it.x, pz = oz + (j + 0.5) * CELL - it.z, k = j * N + i;
      if (!any[k] || Math.abs(px * c - pz * s) > it.width / 2 - CELL / 2 || Math.abs(px * s + pz * c) > CELL / 2 + 1e-6) continue;
      if (lo[k] > it.y + DOOR_SILL || lo[k] >= top) continue;
      if (hi[k] > top) lo[k] = top; else { any[k] = 0; hard[k] = 0; lo[k] = Infinity; hi[k] = -Infinity; }
    }
  }
  const ground = new Int16Array(C), bottom = new Int16Array(C), top = new Int16Array(C);
  const c2 = new Float32Array(256).fill(-Infinity), c8 = new Float32Array(16).fill(-Infinity);
  let c32 = -Infinity;
  for (let k = 0; k < C; k++) {
    ground[k] = cm(g[k] - base);
    let tall = g[k];
    if (any[k]) {
      bottom[k] = cm(lo[k] - base); top[k] = cm(hi[k] - base);
      if (!hard[k]) flags[k] |= SOFT_COVER;
      if (hi[k] > tall) tall = hi[k];
    } else { bottom[k] = 32767; top[k] = -32768; }
    if (room[k] && rooms.roof[room[k]] > tall) tall = rooms.roof[room[k]];
    const i = k % N, j = (k - i) / N, b2 = (j >> 2) * 16 + (i >> 2), b8 = (j >> 4) * 4 + (i >> 4);
    if (tall > c2[b2]) c2[b2] = tall;
    if (tall > c8[b8]) c8[b8] = tall;
    if (tall > c32) c32 = tall;
  }
  return { tx, tz, base, ground, bottom, top, flags, room, c2, c8, c32, rooms: Uint16Array.from([...touching].sort((a, b) => a - b)) };
}

/** Keeps the items by owner and the tiles they reach, and redraws tiles. */
export class SpaceBuilder {
  private readonly owners = new Map<string, { items: Item[]; tiles: Set<number> }>();
  private readonly byTile = new Map<number, Set<string>>();
  private readonly roomIx = new Map<string, number>();
  private rooms: Rooms = emptyRooms();
  private roomsDirty = false;
  terrain: Terrain | null = null;

  /** Sets (or with no items, removes) one owner's items; returns the tiles it touched before and now. */
  set(owner: string, items: Item[], dirty: Set<number>): void {
    const was = this.owners.get(owner);
    if (was) for (const k of was.tiles) { dirty.add(k); this.byTile.get(k)?.delete(owner); }
    if (!items.length) { this.owners.delete(owner); return; }
    const tiles = new Set<number>();
    for (const it of items) {
      tilesOf(it, tiles);
      if (it.t === 'room') this.room(it);
    }
    this.owners.set(owner, { items, tiles });
    for (const k of tiles) { dirty.add(k); let s = this.byTile.get(k); if (!s) this.byTile.set(k, (s = new Set())); s.add(owner); }
  }

  /** Every tile any item reaches (for a whole redraw after the terrain changed). */
  allTiles(): Set<number> { return new Set(this.byTile.keys()); }

  private room(r: Room): void {
    let i = this.roomIx.get(r.id);
    if (i === undefined) {
      i = this.rooms.ids.length; this.roomIx.set(r.id, i);
      const grow = (a: Float32Array) => { const b = new Float32Array(i! + 1); b.set(a); return b; };
      this.rooms = { y0: grow(this.rooms.y0), y1: grow(this.rooms.y1), roof: grow(this.rooms.roof), rings: [...this.rooms.rings, r.ring], ids: [...this.rooms.ids, r.id] };
    }
    this.rooms.y0[i] = r.y0; this.rooms.y1[i] = r.y1; this.rooms.roof[i] = r.roof; this.rooms.rings[i] = r.ring;
    this.roomsDirty = true;
  }

  /** Redraws the dirty tiles: the update to send (whole tiles; tiles nothing stands on any more are gone). */
  draw(dirty: Iterable<number>): TileUpdate {
    const tiles: Tile[] = [], gone: number[] = [];
    for (const k of dirty) {
      const owners = this.byTile.get(k), items: Item[] = [];
      if (owners) for (const o of owners) for (const it of this.owners.get(o)!.items) items.push(it);
      const tx = Math.floor(k / KEY_SPAN) - KEY_SPAN / 2, tz = (k % KEY_SPAN) - KEY_SPAN / 2;
      const t = drawTile(tx, tz, items, this.terrain, (id) => this.roomIx.get(id) ?? 0, this.rooms);
      if (t) tiles.push(t); else { gone.push(k); this.byTile.delete(k); }
    }
    const u: TileUpdate = { tiles, gone };
    if (this.roomsDirty) { u.rooms = this.rooms; this.roomsDirty = false; }
    return u;
  }
}
