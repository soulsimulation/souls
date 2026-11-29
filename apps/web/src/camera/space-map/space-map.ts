// Camera C06 (#5346, tracking #5340 §4.3): the space map. A grid of where solid things are, built from what the world
// publishes, that the camera asks thousands of times a second: can this point see that one, how much room is round
// this point, which room is this, is this path clear. It is a pure function of public world data (`inputs.ts` reads it
// from the stream's nodes or an old world's SpatialScene), with no page dependencies, so it can later be built on the
// server unchanged in meaning (C24). The builder runs in a worker (`space-map.worker.ts`); the page holds the finished tiles and
// asks them (`client.ts`). An edit redraws only the tiles it touches.
//
// Layout (metres, the world frame: x east, z south, y up):
//
// - Tiles of TILE = 32 m hold N × N = 64 × 64 cells of CELL = 0.5 m, row-major: cell (i, j) of tile (tx, tz) is index
//   j * N + i and covers x in [tx * 32 + i * 0.5, + 0.5), z likewise. A tile exists only where something stands (a box,
//   a floor, water, a room or a doorway); elsewhere the ground is the terrain's own (1 m samples) or 0 with none.
// - Per cell, Int16 centimetres above the tile's `base` (metres): `ground` (the terrain, raised by water and by a floor
//   near it), `bottom` and `top` of what stands there (one span: the union of every box in the cell; bottom > top is
//   none). `flags` (Uint8): ROOFED, SOFT (the span is soft cover only, such as a tree canopy), WATER, DOOR. `room`
//   (Uint16): the topmost room over the cell, an index into the room table (0 is none).
// - Coarse levels per tile, Float32 metres: the tallest thing (ground, a span's top or a roof's top) in each 2 m block
//   (`c2`, 16 × 16), 8 m block (`c8`, 4 × 4) and the whole tile (`c32`). A sight test walks the 32 m grid, then 8 m,
//   2 m and cells (a DDA at each level), and skips a block whose tallest thing is under the ray.
// - Rooms: `y0` (its floor), `y1` (its ceiling), `roof` (the top of what covers it), its outline (flat x, z pairs) and
//   its node id. A roofed cell blocks sight between its room's ceiling and roof.
//
// Queries (allocation-free; positions in metres):
//
//   sight(ax, ay, az, bx, by, bz)   CLEAR (0), BLOCKED (1) or SOFT (2: blocked only by soft cover)
//   clearance(x, y, z, most = 8)     metres to the nearest hard solid at height y (or ground above y), at most `most`
//   roomAt(x, y, z)                  the room index the point is in (0: none); `roomId(i)` is its node id
//   pathClear(points, radius)        whether a body of `radius` passes along the polyline `points` (flat x, y, z …)
//   groundAt(x, z)                   the ground height there
//
// The view rose (C14) is in rose.ts: per spot and compass direction, room for a camera, background depth, skyline.
//
// Known limits: one span per cell, so a table under a lamp reads as one block from the table's foot to the lamp's top,
// and arches and bridges only roughly (§4.3). Roofs are estimated from their rooms (the stream publishes no roof).

export const TILE = 32;
export const CELL = 0.5;
export const N = 64; // cells per tile edge
const N2 = 16, N8 = 4; // 2 m and 8 m blocks per tile edge
/** Cell sizes of the sight walk's levels: tiles, 8 m, 2 m, cells. */
const SIZES = new Float64Array([32, 8, 2, 0.5]);
export const CLEAR = 0, BLOCKED = 1, SOFT = 2;
export const ROOFED = 1, SOFT_COVER = 2, WATER = 4, DOOR = 8;
const NONE_LO = 32767, NONE_HI = -32768;
/** A ray this far under a cell's ground is under it (cell centres sample a slope). */
const GROUND_SLACK = 0.05;

/** Packs a tile's coordinates into one number key, a small integer (under 2^28, so V8 keeps it unboxed and a lookup
 *  allocates nothing): ±8192 tiles each way, ±262 km of 32 m tiles. */
export const KEY_SPAN = 16384;
export const tileKey = (tx: number, tz: number) => ((tx + 8192) * KEY_SPAN + (tz + 8192)) | 0;

export type Tile = {
  tx: number; tz: number; base: number;
  ground: Int16Array; bottom: Int16Array; top: Int16Array; flags: Uint8Array; room: Uint16Array;
  c2: Float32Array; c8: Float32Array; c32: number;
  /** The rooms that reach this tile (room table indices). */
  rooms: Uint16Array;
};

/** Rooms by index (0 unused): floor, ceiling and roof heights, outlines and node ids. */
export type Rooms = { y0: Float32Array; y1: Float32Array; roof: Float32Array; rings: Float64Array[]; ids: string[] };

/** The open ground's heights: tiles of `size` m with n × n corner samples (row-major), keyed by `tileKey`. */
/** `max`: per terrain tile, the highest sample in each of its TB × TB blocks (row-major), so sight skips flat ground. */
export type Terrain = { size: number; n: number; tiles: Map<number, Float32Array>; max: Map<number, Float32Array> };
export const TB = 8;

/** What a worker sends: tiles drawn (whole), tiles gone, and the room table when it changed. */
export type TileUpdate = { tiles: Tile[]; gone: number[]; rooms?: Rooms; terrain?: Terrain | null };

export function emptyRooms(): Rooms {
  return { y0: new Float32Array(1), y1: new Float32Array(1), roof: new Float32Array(1), rings: [new Float64Array(0)], ids: [''] };
}

/** Bilinear terrain height, or 0 where there is none. */
export function terrainAt(t: Terrain | null, x: number, z: number): number {
  if (!t) return 0;
  const tx = Math.floor(x / t.size), tz = Math.floor(z / t.size), h = t.tiles.get(tileKey(tx, tz));
  if (!h) return 0;
  const step = t.size / (t.n - 1), fx = (x - tx * t.size) / step, fz = (z - tz * t.size) / step;
  const i = Math.min(t.n - 2, Math.max(0, Math.floor(fx))), j = Math.min(t.n - 2, Math.max(0, Math.floor(fz)));
  const u = fx - i, v = fz - j, k = j * t.n + i;
  return (h[k] * (1 - u) + h[k + 1] * u) * (1 - v) + (h[k + t.n] * (1 - u) + h[k + t.n + 1] * u) * v;
}

/** Whether (x, z) is inside a ring of flat x, z pairs (even-odd). */
export function inRing(r: Float64Array, x: number, z: number): boolean {
  let inside = false;
  for (let i = 0, j = r.length - 2; i < r.length; j = i, i += 2) {
    const xi = r[i], zi = r[i + 1], xj = r[j], zj = r[j + 1];
    if ((zi > z) !== (zj > z) && x < ((xj - xi) * (z - zi)) / (zj - zi) + xi) inside = !inside;
  }
  return inside;
}

export class SpaceMap {
  readonly tiles = new Map<number, Tile>();
  rooms: Rooms = emptyRooms();
  terrain: Terrain | null = null;
  // the ray of the sight test in hand (fields, so the walk allocates nothing)
  /** The ray: a, then b - a (a typed array: a double written to a plain field may be boxed, which allocates). */
  private readonly ray = new Float64Array(6);
  private soft = false;
  // the last tile looked up (neighbouring cells are mostly in the same tile)
  private readonly span = new Float64Array(8);
  /** Numbers handed to helpers that may not be inlined (a double passed as an argument is boxed, which allocates):
   *  0, 1 a ray's t span and 2 its lowest height (underTerrain); 3, 4 a height band (hardIn); 5 to 8 a point and a
   *  radius (blockedNear). */
  private readonly arg = new Float64Array(9);
  private lastKey = -1; private last: Tile | undefined = undefined;
  /** Called with each update after it is applied (the view roses drop what an edit can change, rose.ts). */
  readonly watchers: ((u: TileUpdate) => void)[] = [];

  /** The tile at (tx, tz), or undefined. */
  tileAt(tx: number, tz: number): Tile | undefined {
    const k = tileKey(tx, tz);
    if (k !== this.lastKey) { this.lastKey = k; this.last = this.tiles.get(k); }
    return this.last;
  }

  /** Takes a worker's update: whole tiles replace their old selves. */
  apply(u: TileUpdate): void {
    this.lastKey = -1; this.last = undefined;
    for (const k of u.gone) this.tiles.delete(k);
    for (const t of u.tiles) this.tiles.set(tileKey(t.tx, t.tz), t);
    if (u.rooms) this.rooms = u.rooms;
    if (u.terrain !== undefined) this.terrain = u.terrain;
    for (const w of this.watchers) w(u);
  }

  /** Bytes held by the tiles, the room table and the terrain copy. */
  bytes(): number {
    let b = 0;
    for (const t of this.tiles.values()) b += t.ground.byteLength * 3 + t.flags.byteLength + t.room.byteLength + t.c2.byteLength + t.c8.byteLength + t.rooms.byteLength + 64;
    const r = this.rooms;
    b += r.y0.byteLength * 3 + r.rings.reduce((a, x) => a + x.byteLength, 0);
    if (this.terrain) for (const h of this.terrain.tiles.values()) b += h.byteLength;
    return b;
  }

  groundAt(x: number, z: number): number {
    const tx = Math.floor(x / TILE) | 0, tz = Math.floor(z / TILE) | 0, t = this.tileAt(tx, tz);
    if (!t) return terrainAt(this.terrain, x, z);
    const i = Math.min(N - 1, Math.floor((x - tx * TILE) / CELL)), j = Math.min(N - 1, Math.floor((z - tz * TILE) / CELL));
    return t.base + t.ground[j * N + i] / 100;
  }

  // --- sight ------------------------------------------------------------------------------------------------------

  /** Whether a sees b: CLEAR, BLOCKED, or SOFT (only soft cover between them). */
  sight(ax: number, ay: number, az: number, bx: number, by: number, bz: number): number {
    const r = this.ray; r[0] = ax; r[1] = ay; r[2] = az; r[3] = bx - ax; r[4] = by - ay; r[5] = bz - az; this.soft = false;
    this.span[0] = 0; this.span[1] = 1;
    if (this.walk(0, null) === BLOCKED) return BLOCKED;
    return this.soft ? SOFT : CLEAR;
  }

  /** A DDA over level `level`'s grid (0 the tiles, 1 the 8 m blocks, 2 the 2 m blocks, 3 the cells of `tile`) from
   *  span[2 level] to span[2 level + 1] of the ray. Ray parameters pass through `span` (a Float64Array), never as
   *  arguments, so the recursion boxes no numbers. */
  private walk(level: number, tile: Tile | null): number {
    const r = this.ray, ax = r[0], ay = r[1], az = r[2], dx = r[3], dy = r[4], dz = r[5], span = this.span;
    const s = SIZES[level], t0 = span[2 * level], t1 = span[2 * level + 1], tm = t0 + (t1 - t0) * 1e-6;
    let ix = Math.floor((ax + dx * tm) / s) | 0, iz = Math.floor((az + dz * tm) / s) | 0;
    const sx = dx > 0 ? 1 : -1, sz = dz > 0 ? 1 : -1; // ix, iz stay small integers (| 0): never boxed
    const ddx = dx !== 0 ? s / Math.abs(dx) : Infinity, ddz = dz !== 0 ? s / Math.abs(dz) : Infinity;
    let nx = dx > 0 ? ((ix + 1) * s - ax) / dx : dx < 0 ? (ix * s - ax) / dx : Infinity;
    let nz = dz > 0 ? ((iz + 1) * s - az) / dz : dz < 0 ? (iz * s - az) / dz : Infinity;
    let t = t0;
    const rooms = this.rooms;
    for (let guard = 0; t < t1 && guard < 4096; guard++) {
      const tn = nx < nz ? (nx < t1 ? nx : t1) : (nz < t1 ? nz : t1);
      const y0 = ay + dy * t, y1 = ay + dy * tn, lo = y0 < y1 ? y0 : y1, hi = y0 < y1 ? y1 : y0;
      let down = false, tl = tile;
      if (level === 0) {
        tl = this.tileAt(ix, iz) ?? null;
        if (tl) down = lo <= tl.c32;
        else { const g = this.arg; g[0] = t; g[1] = tn; g[2] = lo; if (this.underTerrain()) return BLOCKED; }
      } else if (level === 1) {
        down = lo <= tl!.c8[clampI(iz - tl!.tz * N8, N8) * N8 + clampI(ix - tl!.tx * N8, N8)];
      } else if (level === 2) {
        down = lo <= tl!.c2[clampI(iz - tl!.tz * N2, N2) * N2 + clampI(ix - tl!.tx * N2, N2)];
      } else {
        const c = tl!, k = clampI(iz - c.tz * N, N) * N + clampI(ix - c.tx * N, N), base = c.base;
        if (lo < base + c.ground[k] / 100 - GROUND_SLACK) return BLOCKED;
        const b = c.bottom[k], tp = c.top[k];
        if (b <= tp && lo < base + tp / 100 && hi > base + b / 100) {
          if (c.flags[k] & SOFT_COVER) this.soft = true; else return BLOCKED;
        }
        const r = c.room[k];
        if (r && lo < rooms.roof[r] && hi > rooms.y1[r]) return BLOCKED;
      }
      if (down) {
        span[2 * level + 2] = t; span[2 * level + 3] = tn;
        if (this.walk(level + 1, tl) === BLOCKED) return BLOCKED;
      }
      if (nx < nz) { ix = (ix + sx) | 0; nx += ddx; } else { iz = (iz + sz) | 0; nz += ddz; }
      t = tn;
    }
    return CLEAR;
  }

  /** Where no tile stands: whether the ray dips under the terrain between t0 and t1 (sampled each metre). */
  private underTerrain(): boolean {
    const tr = this.terrain, t0 = this.arg[0], t1 = this.arg[1], lo = this.arg[2], ray = this.ray;
    if (!tr) return lo < -GROUND_SLACK;
    const len = Math.hypot(ray[3], ray[5]) * (t1 - t0), steps = Math.max(1, Math.ceil(len));
    const bs = tr.size / TB;
    for (let s = 0; s <= steps; s++) {
      const t = t0 + ((t1 - t0) * s) / steps, x = ray[0] + ray[3] * t, z = ray[2] + ray[5] * t, y = ray[1] + ray[4] * t;
      const tx = Math.floor(x / tr.size), tz = Math.floor(z / tr.size), m = tr.max.get(tileKey(tx, tz));
      if (m === undefined) { if (y < -GROUND_SLACK) return true; continue; }
      const bi = Math.min(TB - 1, Math.floor((x - tx * tr.size) / bs)), bj = Math.min(TB - 1, Math.floor((z - tz * tr.size) / bs));
      if (y > m[bj * TB + bi]) continue;
      if (y < terrainAt(tr, x, z) - GROUND_SLACK) return true;
    }
    return false;
  }

  // --- room, clearance, paths ---------------------------------------------------------------------------------------

  /** The room (index into `rooms`, 0 for none) whose outline holds (x, z) and whose floor-to-ceiling holds y. */
  roomAt(x: number, y: number, z: number): number {
    const tx = Math.floor(x / TILE) | 0, tz = Math.floor(z / TILE) | 0, t = this.tileAt(tx, tz);
    if (!t || !t.rooms.length) return 0;
    const r = this.rooms;
    let best = 0;
    for (let n = 0; n < t.rooms.length; n++) {
      const i = t.rooms[n];
      if (y < r.y0[i] - 0.3 || y > r.y1[i] + 0.3 || !inRing(r.rings[i], x, z)) continue;
      if (!best || r.y0[i] > r.y0[best]) best = i;
    }
    return best;
  }

  roomId(i: number): string { return this.rooms.ids[i] ?? ''; }

  /** Whether the cell holds something hard between ylo and yhi (a span, the ground above ylo, or a roof). */
  private hardIn(t: Tile, k: number): boolean {
    const ylo = this.arg[3], yhi = this.arg[4];
    const base = t.base;
    if (base + t.ground[k] / 100 > ylo + GROUND_SLACK) return true;
    const b = t.bottom[k], tp = t.top[k];
    if (b <= tp && !(t.flags[k] & SOFT_COVER) && ylo < base + tp / 100 && yhi > base + b / 100) return true;
    const r = t.room[k];
    return !!r && ylo < this.rooms.roof[r] && yhi > this.rooms.y1[r];
  }

  /** Metres from (x, z) to the nearest cell holding something hard at height y, at most `most`. */
  clearance(x: number, y: number, z: number, most = 8): number {
    let best = most;
    const bx0 = Math.floor((x - most) / 2), bx1 = Math.floor((x + most) / 2), bz0 = Math.floor((z - most) / 2), bz1 = Math.floor((z + most) / 2);
    for (let bz = bz0; bz <= bz1; bz++) for (let bx = bx0; bx <= bx1; bx++) {
      const near = dist(x, z, bx * 2, bz * 2, bx * 2 + 2, bz * 2 + 2);
      if (near >= best) continue;
      const tx = Math.floor(bx / N2) | 0, tz = Math.floor(bz / N2) | 0, t = this.tileAt(tx, tz);
      if (!t) { if (terrainAt(this.terrain, bx * 2 + 1, bz * 2 + 1) > y + GROUND_SLACK) best = Math.max(near, 0); continue; }
      if (t.c2[(bz - tz * N2) * N2 + (bx - tx * N2)] < y) continue;
      const i0 = (bx - tx * N2) * 4, j0 = (bz - tz * N2) * 4;
      for (let j = j0; j < j0 + 4; j++) for (let i = i0; i < i0 + 4; i++) {
        const cx = tx * TILE + i * CELL, cz = tz * TILE + j * CELL, d = dist(x, z, cx, cz, cx + CELL, cz + CELL);
        if (d < best) { this.arg[3] = y; this.arg[4] = y; if (this.hardIn(t, j * N + i)) best = d; }
      }
    }
    return best;
  }

  /** Whether anything hard is within `r` of (x, y, z) (a box of side 2r round it, cell-exact). */
  private blockedNear(): boolean {
    const x = this.arg[5], y = this.arg[6], z = this.arg[7], r = this.arg[8];
    const ylo = y - r, yhi = y + r;
    const i0 = Math.floor((x - r) / CELL), i1 = Math.floor((x + r) / CELL), j0 = Math.floor((z - r) / CELL), j1 = Math.floor((z + r) / CELL);
    for (let j = j0; j <= j1; j++) for (let i = i0; i <= i1; i++) {
      const tx = Math.floor(i / N) | 0, tz = Math.floor(j / N) | 0, t = this.tileAt(tx, tz);
      if (!t) { if (terrainAt(this.terrain, (i + 0.5) * CELL, (j + 0.5) * CELL) > ylo + GROUND_SLACK) return true; continue; }
      const li = i - tx * N, lj = j - tz * N, k = lj * N + li;
      if (dist(x, z, i * CELL, j * CELL, (i + 1) * CELL, (j + 1) * CELL) > r) continue;
      if (t.c2[(lj >> 2) * N2 + (li >> 2)] < ylo) continue;
      this.arg[3] = ylo; this.arg[4] = yhi;
      if (this.hardIn(t, k)) return true;
    }
    return false;
  }

  /** Whether a sphere of `radius` passes along the polyline `points` (flat x, y, z …) touching nothing hard. */
  pathClear(points: ArrayLike<number>, radius: number): boolean {
    const step = Math.max(0.1, Math.min(radius, CELL));
    for (let p = 0; p + 2 < points.length; p += 3) {
      const x0 = points[p], y0 = points[p + 1], z0 = points[p + 2];
      const last = p + 5 >= points.length;
      const g = this.arg;
      g[8] = radius;
      if (last) { g[5] = x0; g[6] = y0; g[7] = z0; return !this.blockedNear(); }
      const x1 = points[p + 3], y1 = points[p + 4], z1 = points[p + 5];
      const n = Math.max(1, Math.ceil(Math.hypot(x1 - x0, y1 - y0, z1 - z0) / step));
      for (let s = 0; s < n; s++) {
        const u = s / n;
        g[5] = x0 + (x1 - x0) * u; g[6] = y0 + (y1 - y0) * u; g[7] = z0 + (z1 - z0) * u;
        if (this.blockedNear()) return false;
      }
    }
    return true;
  }
}

const clampI = (i: number, n: number) => (i < 0 ? 0 : i >= n ? n - 1 : i);
/** Distance from (x, z) to the rectangle [x0, x1] × [z0, z1]. */
function dist(x: number, z: number, x0: number, z0: number, x1: number, z1: number): number {
  const ex = x < x0 ? x0 - x : x > x1 ? x - x1 : 0, ez = z < z0 ? z0 - z : z > z1 ? z - z1 : 0;
  return Math.sqrt(ex * ex + ez * ez);
}
