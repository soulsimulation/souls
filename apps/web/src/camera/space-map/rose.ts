// Camera C14 (#5354, tracking #5340 §4.3): the view rose. For a spot a subject stands on, and each of 16 compass
// directions, how good a shot from that direction can be before the subject is considered: how far back a camera can
// sit, how deep the background is behind the subject, and how low the skyline is (how much sky shows). Plain
// TypeScript over the space map's typed arrays (no page globals), so the server can run it unchanged (C24).
//
//   const roses = new ViewRoses(map);         // watches the map: an edit drops the roses it can change
//   const h = roses.rose(x, z);                // the rose of the 0.5 m cell holding (x, z); computed once, then cached
//   roses.back(h, d)   metres a camera can sit back from the subject in direction d, at eye height (0 to 15)
//   roses.deep(h, d)   metres of background behind the subject, seen from direction d (0 to 100; 100 is "open")
//   roses.sky(h, d)    degrees above level of the highest thing behind the subject within 100 m (0: open horizon)
//   roses.trackRoom(path, 'left' | 'right', distance)
//                      metres of the path (flat x, y, z …, where the subject stands) a camera can travel alongside,
//                      `distance` off to that side at eye height, before something is in the way
//
// Directions: d = 0 … 15 clockwise from north (-z) seen from above; 0 north, 4 east (+x), 8 south (+z), 12 west.
// "A shot from direction d": the camera stands in direction d from the subject and looks back at it, so `back` marches
// in direction d and `deep` and `sky` march the opposite way (d + 8), behind the subject.
//
// Storage: a handle is a slot in one slab, `data`, of 48 bytes per rose: back[16] in quarter metres, deep[16] in half
// metres, sky[16] in half degrees. A handle stays good until the map's next update (an edit may recycle it): ask again
// each frame, which is one lookup. Roses are keyed per 32 m tile (one Uint16Array of 64 × 64 slot numbers per tile
// that holds any rose). Only spots asked for are ever computed, never a whole world.
//
// The marches: one horizontal ray per direction from the subject's eye (the cell's ground + EYE), over the map's
// coarse levels: a tile, 8 m block or 2 m block whose tallest thing cannot matter is skipped whole; otherwise cell by
// cell. The first cell holding anything (hard or soft cover) within CAM_R of eye height ends the camera's room that
// way (`back`, less CAM_R) and is the background's depth for the shot from the opposite side (`deep`); the march goes
// on to 100 m keeping the steepest rise to the top of anything (ground, a span, a roof) for that shot's `sky`, counting
// blocks whole from 24 m (2 m blocks) and 64 m (8 m blocks) at their nearest distance, which reads a skyline a little
// high, never low. Where no tile stands, the terrain's block maxima are skipped the same way and its heights sampled at
// its own spacing, sparser with distance. The marches allocate nothing: numbers pass through a scratch Float64Array.

import { CELL, KEY_SPAN, N, TB, TILE, tileKey, type SpaceMap, type TileUpdate } from './space-map.ts';

export const DIRS = 16;
/** Caps of the marches, metres (the issue's latitude: they may change). */
export const BACK_MAX = 15, DEEP_MAX = 100;
/** Eye height above the ground, and the camera's radius. */
export const EYE = 1.6, CAM_R = 0.25;
/** Bytes per rose: back, deep, sky × 16. */
export const ROSE_BYTES = DIRS * 3;
/** A rose's marches start this far out: past the subject's own cell in any direction (its chair is not a wall). */
const START = CELL * 0.72;
/** Tiles this many away can change a rose (a march reaches DEEP_MAX). */
const REACH = Math.ceil(DEEP_MAX / TILE);
const SLACK = 0.05;
const EPS = 1e-6;
const DX = new Float64Array(DIRS), DZ = new Float64Array(DIRS);
for (let d = 0; d < DIRS; d++) { const a = (d * 2 * Math.PI) / DIRS; DX[d] = Math.sin(a); DZ[d] = -Math.cos(a); }
const N2 = 16, N8 = 4, C2 = 2, C8 = 8;
/** Past the first hit, a sky march counts 2 m blocks whole from this far, 8 m blocks from this far. */
const FAR2 = 24, FAR8 = 64;
const NO_SLOT = 0, MAX_SLOTS = 65534;

type TileRoses = { tx: number; tz: number; slots: Uint16Array };

export class ViewRoses {
  /** 48 bytes per rose at handle × 48: back[16] (¼ m), deep[16] (½ m), sky[16] (½°). */
  data = new Uint8Array(ROSE_BYTES * 256);
  private readonly byTile = new Map<number, TileRoses>();
  private used = 0;
  private free: number[] = [];
  private lastKey = -1; private last: TileRoses | undefined = undefined;
  /** The march in hand: 0 x, 1 z, 2 dx, 3 dz, 4 eye y, 5 t start, 6 t end; out: 7 the steepest rise (tan), 8 the first
   *  hit (out through the array: a double returned from a call that is not inlined is boxed, which allocates). */
  private readonly m = new Float64Array(9);
  private readonly watch: (u: TileUpdate) => void;
  readonly map: SpaceMap;

  constructor(map: SpaceMap) {
    this.map = map;
    this.watch = (u) => this.edited(u);
    map.watchers.push(this.watch);
  }

  /** Stops watching the map. */
  dispose(): void { const w = this.map.watchers, i = w.indexOf(this.watch); if (i >= 0) w.splice(i, 1); }

  /** How many roses are cached. */
  get size(): number { return this.used - this.free.length; }

  /** Bytes held: the slab and the per-tile slot tables. */
  bytes(): number { return this.data.byteLength + this.byTile.size * (N * N * 2 + 64); }

  /** Drops every cached rose. */
  clear(): void { this.byTile.clear(); this.used = 0; this.free.length = 0; this.lastKey = -1; this.last = undefined; }

  /** The rose of the cell holding (x, z): its handle, computed on first request. */
  rose(x: number, z: number): number {
    const ci = Math.floor(x / CELL) | 0, cj = Math.floor(z / CELL) | 0, tx = Math.floor(ci / N) | 0, tz = Math.floor(cj / N) | 0;
    const key = tileKey(tx, tz);
    let tr = this.last;
    if (key !== this.lastKey) { tr = this.byTile.get(key); this.lastKey = key; this.last = tr; }
    if (!tr) { tr = { tx, tz, slots: new Uint16Array(N * N) }; this.byTile.set(key, tr); this.last = tr; }
    const k = (cj - tz * N) * N + (ci - tx * N), s = tr.slots[k];
    if (s !== NO_SLOT) return s - 1;
    const h = this.slot();
    // `slot` may have cleared everything (a full cache): the table in hand is then gone, so look it up again
    if (this.lastKey === -1) return this.rose(x, z);
    tr.slots[k] = h + 1;
    this.compute(h, (ci + 0.5) * CELL, (cj + 0.5) * CELL);
    return h;
  }

  back(h: number, d: number): number { return this.data[h * ROSE_BYTES + d] / 4; }
  deep(h: number, d: number): number { return this.data[h * ROSE_BYTES + DIRS + d] / 2; }
  sky(h: number, d: number): number { return this.data[h * ROSE_BYTES + 2 * DIRS + d] / 2; }

  /** Metres of `path` (flat x, y, z …: where the subject stands) along which a camera `distance` m off to `side`, at
   *  eye height, has room all the way out to it; the path's whole length when it has room everywhere. */
  trackRoom(path: ArrayLike<number>, side: 'left' | 'right', distance: number): number {
    const m = this.m, sgn = side === 'right' ? 1 : -1, step = CELL;
    let along = 0;
    for (let p = 0; p + 5 < path.length; p += 3) {
      const x0 = path[p], y0 = path[p + 1], z0 = path[p + 2], ex = path[p + 3] - x0, ey = path[p + 4] - y0, ez = path[p + 5] - z0;
      const len = Math.hypot(ex, ez);
      if (len < EPS) continue;
      // right of travel, seen from above with y up, is (-ez, ex) / len
      const rx = (-ez / len) * sgn, rz = (ex / len) * sgn, n = Math.ceil(len / step), last = p + 6 >= path.length;
      for (let s = 0; s <= n; s++) {
        if (s === n && !last) break; // the next segment's first sample is this one's end
        const u = s / n;
        m[0] = x0 + ex * u; m[1] = z0 + ez * u; m[2] = rx; m[3] = rz; m[4] = y0 + ey * u + EYE; m[5] = START; m[6] = distance + CAM_R;
        this.march(false);
        if (m[8] < distance + CAM_R) return along + len * u;
      }
      along += len;
    }
    return along;
  }

  // --- internals -----------------------------------------------------------------------------------------------------

  private slot(): number {
    if (this.free.length) return this.free.pop()!;
    if (this.used >= MAX_SLOTS) { this.clear(); }
    const h = this.used++;
    if ((h + 1) * ROSE_BYTES > this.data.length) { const d = new Uint8Array(this.data.length * 2); d.set(this.data); this.data = d; }
    return h;
  }

  /** Fills rose `h` for a subject on the cell centred at (x, z). */
  private compute(h: number, x: number, z: number): void {
    const m = this.m, data = this.data, o = h * ROSE_BYTES, y = this.map.groundAt(x, z) + EYE;
    // one march per direction serves two shots: the camera's room in direction d (back[d]) is the same first hit as
    // the background's depth behind a subject seen from the opposite direction (deep[d + 8])
    for (let d = 0; d < DIRS; d++) {
      m[0] = x; m[1] = z; m[2] = DX[d]; m[3] = DZ[d]; m[4] = y; m[5] = START; m[6] = DEEP_MAX;
      this.march(true);
      const hit = m[8], b = (hit < BACK_MAX + CAM_R ? hit : BACK_MAX + CAM_R) - CAM_R, e = (d + DIRS / 2) % DIRS;
      data[o + d] = b <= 0 ? 0 : Math.min(BACK_MAX * 4, Math.floor(b * 4));
      data[o + DIRS + e] = Math.min(DEEP_MAX * 2, Math.floor(hit * 2));
      data[o + 2 * DIRS + e] = Math.min(180, Math.round((Math.atan(m[7]) * 360) / Math.PI));
    }
  }

  /** One march, as set in `m`. Leaves in m[8] the distance to the first cell holding anything within CAM_R of eye
   *  height (m[6] when none). With `sky`, goes on to m[6] past it and leaves the steepest rise (tan, at least 0) in m[7]. */
  private march(sky: boolean): void {
    const m = this.m, map = this.map, x0 = m[0], z0 = m[1], dx = m[2], dz = m[3], y = m[4], tEnd = m[6];
    const lo = y - CAM_R, hi = y + CAM_R, rooms = map.rooms, terrain = map.terrain;
    const tStep = terrain ? terrain.size / (terrain.n - 1) : CELL;
    let t = m[5], hit = -1, rise = 0;
    // the terrain tile in hand (a march crosses few)
    let tKey = -1, tMax: Float32Array | undefined = undefined, tH: Float32Array | undefined = undefined;
    // the map tile in hand
    let ltx = 0x7fffffff, ltz = 0, tile = map.tileAt(0, 0);
    const idx = dx !== 0 ? 1 / dx : 0, idz = dz !== 0 ? 1 / dz : 0;
    for (let guard = 0; t < tEnd && guard < 8192; guard++) {
      const px = x0 + dx * t, pz = z0 + dz * t, near = t > CELL ? t : CELL;
      // a block whose tallest thing is at most `cap` cannot matter: nothing in it reaches the eye line (until the first
      // hit), and on a sky march nothing in it rises steeper than the steepest so far
      let cap = hit < 0 ? lo : Infinity;
      if (sky && y + rise * near < cap) cap = y + rise * near;
      // past the first hit only the skyline is wanted: far blocks count whole, at their nearest distance (a slightly
      // high skyline, never a low one)
      const far = sky && hit >= 0 ? (t >= FAR8 ? C8 : t >= FAR2 ? C2 : 0) : 0;
      const tx = Math.floor(px * (1 / TILE)) | 0, tz = Math.floor(pz * (1 / TILE)) | 0;
      if (tx !== ltx || tz !== ltz) { ltx = tx; ltz = tz; tile = map.tileAt(tx, tz); }
      let s = 0, s2 = 0, top = 0, cell = false;
      if (tile) {
        const i = Math.floor((px - tx * TILE) * (1 / CELL)) | 0, j = Math.floor((pz - tz * TILE) * (1 / CELL)) | 0;
        const ci = i < 0 ? 0 : i >= N ? N - 1 : i, cj = j < 0 ? 0 : j >= N ? N - 1 : j;
        const t8 = tile.c8[(cj >> 4) * N8 + (ci >> 4)], t2 = tile.c2[(cj >> 2) * N2 + (ci >> 2)];
        if (tile.c32 <= cap) s = TILE;
        else if (t8 <= cap) s = C8;
        else if (far === C8) { s = C8; top = t8; cell = true; }
        else if (t2 <= cap) s = C2;
        else if (far === C2) { s = C2; top = t2; cell = true; }
        else {
          s = CELL; cell = true;
          const k = cj * N + ci, base = tile.base, g = base + tile.ground[k] / 100, b = tile.bottom[k], tp = tile.top[k], r = tile.room[k];
          let any = g > lo + SLACK;
          top = g;
          if (b <= tp) {
            const yb = base + b / 100, yt = base + tp / 100;
            if (yt > top) top = yt;
            if (lo < yt && hi > yb) any = true; // soft cover too: a camera does not sit in a bush; a canopy is background
          }
          if (r) { const roof = rooms.roof[r]; if (roof > top) top = roof; if (lo < roof && hi > rooms.y1[r]) any = true; }
          if (any && hit < 0) { hit = t; if (!sky) { m[8] = t; return; } }
        }
      } else if (terrain) {
        // no tile: the terrain's own heights, its TB × TB block maxima first, then samples at its spacing
        const ts = terrain.size, ttx = Math.floor(px / ts) | 0, ttz = Math.floor(pz / ts) | 0, tk = tileKey(ttx, ttz);
        if (tk !== tKey) { tKey = tk; tMax = terrain.max.get(tk); tH = terrain.tiles.get(tk); }
        if (tMax === undefined || tH === undefined) {
          if (0 <= cap) { s = TILE; s2 = ts; } else { s = tStep; cell = true; }
        } else {
          const bs = ts / TB, bi = Math.min(TB - 1, Math.floor((px - ttx * ts) / bs)), bj = Math.min(TB - 1, Math.floor((pz - ttz * ts) / bs));
          const bm = tMax[bj * TB + bi];
          if (bm <= cap) { s = TILE; s2 = bs; }
          else if (far === C8) { s = TILE; s2 = bs; top = bm; cell = true; }
          else {
            // the terrain's bilinear height here (terrainAt, without its lookup), sampled at its own spacing near the
            // subject and sparser with distance (twice from 24 m, four times from 48 m: smooth ground, under 5 degrees)
            s = TILE; s2 = t < 24 ? tStep : t < 48 ? 2 * tStep : t < 96 ? 4 * tStep : 8 * tStep; cell = true;
            const tn = terrain.n, fx = (px - ttx * ts) / tStep, fz = (pz - ttz * ts) / tStep;
            const ii = Math.min(tn - 2, Math.max(0, Math.floor(fx))), jj = Math.min(tn - 2, Math.max(0, Math.floor(fz)));
            const u = fx - ii, v = fz - jj, q = jj * tn + ii;
            top = (tH[q] * (1 - u) + tH[q + 1] * u) * (1 - v) + (tH[q + tn] * (1 - u) + tH[q + tn + 1] * u) * v;
          }
        }
        if (cell && top > lo + SLACK && hit < 0) { hit = t; if (!sky) { m[8] = t; return; } }
      } else if (0 <= cap) s = TILE; // no tile and no terrain: flat ground at 0
      else { s = CELL; cell = true; if (0 > lo + SLACK && hit < 0) { hit = t; if (!sky) { m[8] = t; return; } } }
      if (cell && sky) { const tn = (top - y) / near; if (tn > rise) rise = tn; }
      // advance to where the ray leaves the block (the nearer exit of the two grids when there are two)
      const is = 1 / s;
      let ex = dx > 0 ? ((Math.floor(px * is) + 1) * s - px) * idx : dx < 0 ? (Math.floor(px * is) * s - px) * idx : Infinity;
      let ez = dz > 0 ? ((Math.floor(pz * is) + 1) * s - pz) * idz : dz < 0 ? (Math.floor(pz * is) * s - pz) * idz : Infinity;
      if (s2 > 0) {
        const is2 = 1 / s2;
        const fx = dx > 0 ? ((Math.floor(px * is2) + 1) * s2 - px) * idx : dx < 0 ? (Math.floor(px * is2) * s2 - px) * idx : Infinity;
        const fz = dz > 0 ? ((Math.floor(pz * is2) + 1) * s2 - pz) * idz : dz < 0 ? (Math.floor(pz * is2) * s2 - pz) * idz : Infinity;
        if (fx < ex) ex = fx;
        if (fz < ez) ez = fz;
      }
      t += (ex < ez ? ex : ez) + EPS;
    }
    m[7] = rise; m[8] = hit < 0 ? tEnd : hit;
  }

  /** A map update: drops the roses within REACH tiles of a redrawn or removed tile (all of them on new terrain). */
  private edited(u: TileUpdate): void {
    this.lastKey = -1; this.last = undefined;
    if (u.terrain !== undefined) { this.clear(); return; }
    if (!this.byTile.size || (!u.tiles.length && !u.gone.length)) return;
    for (const [key, tr] of this.byTile) {
      let near = false;
      for (const t of u.tiles) if (Math.abs(t.tx - tr.tx) <= REACH && Math.abs(t.tz - tr.tz) <= REACH) { near = true; break; }
      if (!near) for (const g of u.gone) {
        const gx = Math.floor(g / KEY_SPAN) - KEY_SPAN / 2, gz = (g % KEY_SPAN) - KEY_SPAN / 2;
        if (Math.abs(gx - tr.tx) <= REACH && Math.abs(gz - tr.tz) <= REACH) { near = true; break; }
      }
      if (!near) continue;
      const sl = tr.slots;
      for (let k = 0; k < sl.length; k++) if (sl[k] !== NO_SLOT) this.free.push(sl[k] - 1);
      this.byTile.delete(key);
    }
  }
}
