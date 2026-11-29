// Camera C11 (#5351) and C16 (#5356), tracking #5340 §4.9: going indoors. When the followed Soul goes into a room the
// camera is set down inside it, by a cut, at one steady place (a vantage), and turns to follow from there; it never
// passes through a wall to get in. When the Soul leaves, the planner cuts back to an outdoor shot.
// Plain data over the space map's room table and cells: no page, no three.js, no clock.
//
// Vantages (C16), computed once per room and cached (`RoomPlans`; a room is planned again when the map's tiles under it
// are rebuilt, as an edit of its building does):
// - **corners**: each corner of the room's own outline, set in from both walls, under the ceiling;
// - **doors**: the room's doorways (the map's DOOR cells along its outline), and a spot just outside each, looking in.
//   (Windows are not on the map, so there are no window spots.)
// Each is scored once on the share of the room's floor it sees within a lens's width (`Spot.floor`).
//
// Which vantage (`RoomPlans.choose`): the one that sees where the Soul is going (the thing it has reserved, when the
// page says and that thing is in the room: `Interior.goal`; else the farthest point of its forecast in the room) and
// the door it comes in by, from the side it will face, with the floor share, the distance and no door leaf or furniture
// at the lens. Entering cuts to it before the Soul is in, so the Soul walks into the shot. Inside, the camera only turns
// and changes its lens slowly; it is set down somewhere else only by a cut, and only when the Soul has stayed hidden
// (or too far, or too near) for `lost` seconds, or once when it settles (below).
//
// **A closer indoor view** (the owner's notes at Gate A): when the Soul settles in a room (still for `settle` s: it
// sits, or uses a thing), the camera is cut once to `closeView`: about 2 m from the Soul, at eye level, on its face side
// (within 45° of the way it faces), with a tighter lens (`fill` `close`), and held there steadily until the Soul moves
// out of its sight. `closeView(map, room, feet, front)` is exported: C15 and C17 may offer the same shot elsewhere.
//
// Sizes of room (by the shorter side of its outline and its floor area, measured on Eden: see the PR):
// - a **hall** (`hall`): the entry vantage is cut to as in any room, and once it loses the Soul the ordinary shots
//   take over inside (the planner's own scoring, with the walls on the map);
// - a **tiny** room (no corner stands far enough from the Soul to see it): one of two fallbacks, in the order of
//   `INTERIOR.small` (C17 picks the order by the reel; `?camera-small=high` on the page puts the high view first):
//   `doorwayView`, from just outside the door the Soul is nearest, standing back as little as sees it, with a tighter
//   lens than a corner's; or `highView`, from inside the building's footprint just over the room's ceiling and under
//   its roof, looking down at about 55° (the page hides a generated building's roof and the storeys over the camera when
//   the camera is in its footprint, gen-mesh/building.mesh.ts; an imported model's roof is not hidden there), only where
//   no storey stands over the room (there it would film that floor's underside).
//   Where neither stands, the camera stays where it is until an ordinary shot sees the Soul.
//
// Which room: the room that holds the subject's centre on the map (space-map.ts `roomAt`, the rooms' own outlines: so
// imported buildings with room data are covered as generated ones are), and, a little before it is in, the room its
// forecast enters and stays in.
import { BLOCKED, CELL, DOOR, inRing, N, TILE, type Rooms, type Tile, type TileUpdate } from './space-map/space-map.ts';
import { DEG, type Shot, type Space } from './planner/shots.ts';
import { STEP, type Subject, type Vec3 } from './planner/subject.ts';

export const INTERIOR = {
  /** The cut inside is made when the forecast has the Soul in the room in `lead` seconds and still at `stay`. */
  lead: 0.75, stay: 1.25,
  /** A corner vantage: metres in from each wall (a fifth of the room's shorter side, between `tight` and `inset`; then
   *  `more` again where that has no room), under the ceiling by `under`, at most `height` over the floor and at least
   *  `low`; and no higher than looks down on the Soul's middle (`aim` over its feet) by `down`. */
  inset: 0.7, tight: 0.45, more: 0.5, under: 0.35, height: 2.3, low: 1.5, aim: 1.1, down: 20 * DEG,
  /** The camera needs `room` metres round it on the map, and stands at least `least` from the Soul (`leastSmall` in a
   *  room whose shorter side is under `smallSide` m), ideally `ideal` (at most a share of the room's diagonal). */
  room: 0.3, least: 1.8, leastSmall: 1.4, smallSide: 3.2, ideal: 4.5,
  /** A corner within `leaf` m of a doorway has the door's leaf in its foreground; `clutter`: less room than this at a
   *  Soul's middle height at the lens is furniture in the foreground. */
  leaf: 1.1, clutter: 0.45,
  /** The lens widens to at most `fov` degrees, so that a Soul takes about `fill` of the frame's height (`closeFill` in a
   *  close view, `doorFill` through a doorway); never tighter than `tightFov`, at most `zoom` degrees a second. */
  fov: 70, fill: 0.3, closeFill: 0.6, doorFill: 0.5, tightFov: 24, zoom: 5,
  /** In a large room the camera stands at most this far from the door. It is set down again in the same room when the
   *  Soul has been more than `away` from it, nearer than `near`, or out of its sight, for `lost` seconds: when the
   *  limiter has a cut, or the vantage has stood for `again` seconds. A Soul too near is answered only by a place at
   *  least `step` farther from it. */
  far: 8, away: 12, near: 1.4, step: 0.5, lost: 1.5, again: 8,
  /** Seconds a vantage stands before another room's takes over, and seconds the Soul is outside before the camera leaves. */
  gap: 2, out: 0.4,
  /** A room that gave no vantage is tried again after this long. */
  retry: 0.5,
  /** Stairs: a forecast that rises or falls `climb` m in `stay` seconds is on a flight; the floor it goes to is the
   *  nearest room that way over or under its end, within `storey` m. */
  climb: 0.4, storey: 4.5,
  /** Settled: still `settle` s within `uses` m of the thing it has reserved (it sits, it uses it), or still `idle` s
   *  without one. The close view is cut to once then (keeping the limiter's spacing). It stands about `closeDists[0]` m
   *  from the Soul (tried in `closeDists`, nearer in a small room), at `closeTurns` from its front (profile only as a
   *  last resort), at `closeEye` over its feet, `leaf` from any doorway. */
  settle: 1.2, uses: 1.5, idle: 4, closeDists: [2.1, 1.8, 2.5, 1.6], closeTurns: [0, 25 * DEG, -25 * DEG, 45 * DEG, -45 * DEG, 70 * DEG, -70 * DEG], closeEye: 1.35,
  /** A hall: shorter side at least `hallSide` m and floor at least `hallArea` m². */
  hallSide: 7, hallArea: 70,
  /** Small-room fallbacks, in order of preference (C17 chooses by the reel). Doorway: stand-offs tried from the door, eye
   *  height. High: over the ceiling by `over` (at most half way to the roof), `highOff` m off the Soul across the floor. */
  small: ['doorway', 'high'] as ('doorway' | 'high')[], doorOut: [1.4, 2, 2.6, 3.2], doorEye: 1.55, over: 0.35, highOff: 1.3,
  /** Floor sampled every `sample` m (coarser in big rooms, at most `samples` points), seen within `half` of the aim. */
  sample: 0.5, samples: 400, half: 50 * DEG,
};

/** The room table, its lookup and its cells (space-map.ts SpaceMap has them all). */
export type RoomMap = Space & {
  rooms: Rooms; roomAt(x: number, y: number, z: number): number; tileAt(tx: number, tz: number): Tile | undefined;
  watchers?: ((u: TileUpdate) => void)[];
};
/** A doorway of a room: its middle and the way into the room. */
export type Door = { x: number; z: number; nx: number; nz: number };
/** A vantage: where (x, z; its height is set for the Soul when chosen), of what kind, the share of floor it sees, the
 *  room round it and how near a doorway it stands. */
export type Spot = { x: number; z: number; kind: 'corner' | 'door'; floor: number; clear: number; leaf: number };
export type RoomPlan = {
  ring: Float64Array; y0: number; y1: number; roof: number;
  /** Middle, area (m²), shorter side of the outline's box (m). */
  cx: number; cz: number; area: number; short: number;
  size: 'tiny' | 'room' | 'hall';
  doors: Door[]; spots: Spot[];
};
/** What a chosen vantage is: the shot, and the lens's fill. */
export type Vantage = { shot: Shot; fill: number; kind: 'corner' | 'door' | 'close' | 'doorway' | 'high' };

/** The lens for a Soul `dist` metres away (degrees): it takes `fill` of the frame's height, between `tightFov` and `fov`. */
export const lensFor = (dist: number, fill = INTERIOR.fill) => Math.max(INTERIOR.tightFov, Math.min(INTERIOR.fov, (2 * Math.atan(1.75 / (2 * fill * Math.max(1, dist)))) / DEG));

const hold = (p: Vec3, at: Vec3, fill: number, kind: Vantage['kind']): Vantage => {
  const dist = Math.max(1, Math.hypot(p[0] - at[0], p[2] - at[2]));
  return { shot: { kind: 'hold', az: 0, frame: 0, dist, height: p[1] - at[1], fov: lensFor(Math.hypot(p[0] - at[0], p[1] - at[1] - 1, p[2] - at[2]), fill), anchor: p }, fill, kind };
};
const sees = (m: Space, p: Vec3, x: number, y: number, z: number) => m.sight(p[0], p[1], p[2], x, y, z) !== BLOCKED;

/** Planned rooms, cached by room index; a room's plan is dropped when the tiles under it are rebuilt. */
export class RoomPlans {
  private readonly cache = new Map<number, RoomPlan | null>();
  readonly map: RoomMap;
  constructor(map: RoomMap) {
    this.map = map;
    map.watchers?.push((u) => {
      if (u.rooms) { this.cache.clear(); return; }
      for (const [i, p] of this.cache) if (!p || u.tiles.some((t) => p.ring.length && overlaps(p.ring, t.tx, t.tz))) this.cache.delete(i);
    });
  }
  /** The plan of room `i` (null without a usable outline). */
  of(i: number): RoomPlan | null {
    let p = this.cache.get(i);
    if (p === undefined || (p && p.ring !== this.map.rooms.rings[i])) { p = planRoom(this.map, i); this.cache.set(i, p); }
    return p;
  }

  /** The best vantage in room `i` for a Soul headed for `target` (feet), coming in by `entry` (or null), facing `front`
   *  (radians, or null). Null when no corner or door spot of the room sees it from far enough (a tiny room). */
  choose(i: number, target: Vec3, entry: Vec3 | null, front: number | null): Vantage | null {
    const p = this.of(i);
    if (!p) return null;
    const I = INTERIOR, m = this.map, most = Math.min(I.height, p.y1 - p.y0 - I.under);
    const least = p.short < I.smallSide ? I.leastSmall : I.least, ideal = Math.max(least, Math.min(I.ideal, 0.6 * Math.hypot(p.short, p.area / Math.max(1, p.short))));
    let best: Vantage | null = null, top = -Infinity;
    for (const s of p.spots) {
      if (s.kind !== 'corner') continue;
      let x = s.x, z = s.z;
      const d0 = Math.hypot(x - target[0], z - target[2]);
      if (d0 > I.far) { x = target[0] + ((x - target[0]) * I.far) / d0; z = target[2] + ((z - target[2]) * I.far) / d0; }
      const d = Math.min(d0, I.far);
      if (d < least || !inRing(p.ring, x, z)) continue;
      const e: Vec3 = [x, p.y0 + Math.max(I.low, Math.min(most, I.aim + Math.tan(I.down) * d)), z];
      if (m.clearance(e[0], e[1], e[2], 1) < I.room || !sees(m, e, target[0], target[1] + 1.5, target[2])) continue;
      let score = s.floor + (sees(m, e, target[0], target[1] + 0.8, target[2]) ? 0.3 : 0) - 0.12 * Math.abs(d - ideal);
      if (entry) score += sees(m, e, entry[0], entry[1] + 1.5, entry[2]) ? 0.6 : 0;
      if (front !== null) score += 0.5 * Math.cos(Math.atan2(z - target[2], x - target[0]) - front);
      if (s.leaf < I.leaf) score -= 0.6;
      if (s.clear < I.clutter) score -= 0.4;
      if (score > top) { top = score; best = hold(e, target, I.fill, 'corner'); }
    }
    return best;
  }

  /** A small room's fallback, by `INTERIOR.small`'s order (or `order`). */
  fallback(i: number, target: Vec3, front: number | null, order = INTERIOR.small): Vantage | null {
    for (const k of order) { const v = k === 'doorway' ? this.doorwayView(i, target) : this.highView(i, target, front); if (v) return v; }
    return null;
  }

  /** From just outside a doorway of room `i`, on the line from the Soul through the door, as near as sees it. */
  doorwayView(i: number, target: Vec3): Vantage | null {
    const p = this.of(i), m = this.map, I = INTERIOR;
    if (!p) return null;
    const doors = [...p.doors].sort((a, b) => Math.hypot(a.x - target[0], a.z - target[2]) - Math.hypot(b.x - target[0], b.z - target[2]));
    for (const d of doors) {
      let ux = d.x - target[0], uz = d.z - target[2];
      const l = Math.hypot(ux, uz);
      // the line from the Soul through the door, bent toward the door's own way out when it meets it at a slant
      ux = l > 1e-6 ? ux / l : -d.nx; uz = l > 1e-6 ? uz / l : -d.nz;
      if (ux * -d.nx + uz * -d.nz < 0.5) { ux = (ux - d.nx) / 2; uz = (uz - d.nz) / 2; const k = Math.hypot(ux, uz) || 1; ux /= k; uz /= k; }
      for (const out of I.doorOut) {
        const x = d.x + ux * out, z = d.z + uz * out;
        if (inRing(p.ring, x, z)) continue;
        const r = m.roomAt(x, p.y0 + 1, z), g = r ? m.rooms.y0[r] : m.groundAt(x, z), e: Vec3 = [x, g + I.doorEye, z];
        if (m.clearance(e[0], e[1], e[2], 1) < I.room) continue;
        if (sees(m, e, target[0], target[1] + 1.5, target[2]) && sees(m, e, target[0], target[1] + 0.9, target[2])) return hold(e, target, I.doorFill, 'doorway');
      }
    }
    return null;
  }

  /** From just over room `i`'s ceiling and under its roof, off the Soul across the floor (face side first). */
  highView(i: number, target: Vec3, front: number | null): Vantage | null {
    const p = this.of(i), m = this.map, I = INTERIOR;
    if (!p || p.roof - p.y1 < 2 * I.over) return null;
    const y = p.y1 + I.over, f = front ?? Math.atan2(p.cz - target[2], p.cx - target[0]);
    for (const turn of [0, 0.6, -0.6, 1.2, -1.2, 1.9, -1.9, Math.PI]) {
      for (const off of [I.highOff, I.highOff * 0.7]) {
        const x = target[0] + Math.cos(f + turn) * off, z = target[2] + Math.sin(f + turn) * off;
        if (!inRing(p.ring, x, z) || storeyOver(m, i, x, z)) continue;
        // the roof and the ceiling over the camera are not drawn: the map's look from just under the ceiling stands in
        if (sees(m, [x, p.y1 - 0.1, z], target[0], target[1] + 0.9, target[2])) return hold([x, y, z], target, I.doorFill, 'high');
      }
    }
    return null;
  }
}

/** Whether another room stands over room `i` at (x, z), up to its roof: a high view there would look at its floor's
 *  underside (the page hides the roof, not a storey over the camera's own: the tower on the reel). */
function storeyOver(m: RoomMap, i: number, x: number, z: number): boolean {
  const t = m.tileAt(Math.floor(x / TILE), Math.floor(z / TILE));
  if (!t) return false;
  for (let n = 0; n < t.rooms.length; n++) {
    const j = t.rooms[n];
    if (j !== i && m.rooms.y0[j] > m.rooms.y0[i] + 0.5 && m.rooms.y0[j] < m.rooms.roof[i] + 0.5 && inRing(m.rooms.rings[j], x, z)) return true;
  }
  return false;
}

/** A close, steady view of a Soul at `feet` in room `i` facing `front`: about 2 m off, at eye level, on its face side,
 *  inside the room with room round it, seeing its head and middle. Null where none stands (a crowded or tiny corner). */
export function closeView(map: RoomMap, i: number, feet: Vec3, front: number, doors: readonly Door[] = []): Vantage | null {
  const I = INTERIOR, ring = map.rooms.rings[i];
  if (!ring || ring.length < 6) return null;
  const y = Math.min(feet[1] + I.closeEye, map.rooms.y1[i] - 0.25);
  let best: Vantage | null = null, top = -Infinity;
  for (const turn of I.closeTurns) for (const d of I.closeDists) {
    const x = feet[0] + Math.cos(front + turn) * d, z = feet[2] + Math.sin(front + turn) * d, e: Vec3 = [x, y, z];
    if (!inRing(ring, x, z) || doors.some((o) => Math.hypot(o.x - x, o.z - z) < I.leaf)) continue;
    const gap = map.clearance(x, y, z, 1);
    if (gap < 0.35 || map.clearance(x, feet[1] + 0.8, z, 1) < 0.25) continue;
    if (!sees(map, e, feet[0], feet[1] + 1.2, feet[2]) || !sees(map, e, feet[0], feet[1] + 0.7, feet[2])) continue;
    const score = -Math.abs(turn) - 0.5 * Math.abs(d - I.closeDists[0]) + Math.min(gap, 0.6);
    if (score > top) { top = score; best = hold(e, feet, I.closeFill, 'close'); }
  }
  return best;
}

function overlaps(ring: Float64Array, tx: number, tz: number): boolean {
  let x0 = Infinity, x1 = -Infinity, z0 = Infinity, z1 = -Infinity;
  for (let k = 0; k < ring.length; k += 2) { x0 = Math.min(x0, ring[k]); x1 = Math.max(x1, ring[k]); z0 = Math.min(z0, ring[k + 1]); z1 = Math.max(z1, ring[k + 1]); }
  return x1 >= tx * TILE - 1 && x0 <= (tx + 1) * TILE + 1 && z1 >= tz * TILE - 1 && z0 <= (tz + 1) * TILE + 1;
}

/** Distance from (x, z) to the ring's outline. */
function toEdge(ring: Float64Array, x: number, z: number): { d: number; k: number } {
  let d = Infinity, at = 0;
  for (let k = 0, n = ring.length; k < n; k += 2) {
    const ax = ring[k], az = ring[k + 1], bx = ring[(k + 2) % n], bz = ring[(k + 3) % n], dx = bx - ax, dz = bz - az, l2 = dx * dx + dz * dz;
    const u = l2 > 0 ? Math.max(0, Math.min(1, ((x - ax) * dx + (z - az) * dz) / l2)) : 0, e = Math.hypot(ax + dx * u - x, az + dz * u - z);
    if (e < d) { d = e; at = k; }
  }
  return { d, k: at };
}

/** Plans room `i`: its doorways, its corner and door spots, and the share of floor each sees. */
export function planRoom(m: RoomMap, i: number): RoomPlan | null {
  const I = INTERIOR, ring = m.rooms.rings[i], n = ring ? ring.length / 2 : 0;
  if (n < 3) return null;
  const y0 = m.rooms.y0[i], y1 = m.rooms.y1[i], roof = m.rooms.roof[i], most = Math.min(I.height, y1 - y0 - I.under);
  let x0 = Infinity, x1 = -Infinity, z0 = Infinity, z1 = -Infinity, area = 0;
  for (let k = 0; k < n; k++) {
    const x = ring[2 * k], z = ring[2 * k + 1], nx = ring[(2 * k + 2) % (2 * n)], nz = ring[(2 * k + 3) % (2 * n)];
    x0 = Math.min(x0, x); x1 = Math.max(x1, x); z0 = Math.min(z0, z); z1 = Math.max(z1, z); area += x * nz - nx * z;
  }
  area = Math.abs(area) / 2;
  const short = Math.min(x1 - x0, z1 - z0);
  // the floor, sampled
  const step = Math.max(I.sample, Math.sqrt(area / I.samples)), floor: number[] = [];
  for (let x = x0 + step / 2; x < x1; x += step) for (let z = z0 + step / 2; z < z1; z += step) if (inRing(ring, x, z)) floor.push(x, z);
  let cx = 0, cz = 0;
  for (let k = 0; k < floor.length; k += 2) { cx += floor[k]; cz += floor[k + 1]; }
  if (floor.length) { cx /= floor.length / 2; cz /= floor.length / 2; } else { cx = (x0 + x1) / 2; cz = (z0 + z1) / 2; }
  // doorways: the map's DOOR cells within a cell of the outline, gathered into doors
  const cells: number[] = [];
  for (let x = Math.floor((x0 - 1) / CELL) * CELL + CELL / 2; x < x1 + 1; x += CELL) for (let z = Math.floor((z0 - 1) / CELL) * CELL + CELL / 2; z < z1 + 1; z += CELL) {
    const tx = Math.floor(x / TILE), tz = Math.floor(z / TILE), t = m.tileAt(tx, tz);
    if (!t) continue;
    const ci = Math.floor((x - tx * TILE) / CELL), cj = Math.floor((z - tz * TILE) / CELL);
    if (t.flags[cj * N + ci] & DOOR && toEdge(ring, x, z).d <= CELL * 1.5) cells.push(x, z);
  }
  const doors: Door[] = [], used = new Uint8Array(cells.length / 2);
  for (let a = 0; a < cells.length / 2; a++) {
    if (used[a]) continue;
    let sx = 0, sz = 0, c = 0;
    for (let b = a; b < cells.length / 2; b++) if (!used[b] && Math.hypot(cells[2 * b] - cells[2 * a], cells[2 * b + 1] - cells[2 * a + 1]) < 1.6) { used[b] = 1; sx += cells[2 * b]; sz += cells[2 * b + 1]; c++; }
    const x = sx / c, z = sz / c, k = toEdge(ring, x, z).k, ex = ring[(k + 2) % (2 * n)] - ring[k], ez = ring[(k + 3) % (2 * n)] - ring[k + 1], l = Math.hypot(ex, ez) || 1;
    let nx = -ez / l, nz = ex / l;
    if (!inRing(ring, x + nx * 0.6, z + nz * 0.6)) { nx = -nx; nz = -nz; }
    if (inRing(ring, x + nx * 0.6, z + nz * 0.6)) doors.push({ x, z, nx, nz });
  }
  // spots: inset corners, then a spot outside each door
  const spots: Spot[] = [], first = Math.max(I.tight, Math.min(I.inset, 0.2 * short));
  const leafOf = (x: number, z: number) => doors.reduce((d, o) => Math.min(d, Math.hypot(o.x - x, o.z - z)), Infinity);
  for (let k = 0; k < n; k++) {
    const vx = ring[2 * k], vz = ring[2 * k + 1];
    const ax = ring[2 * ((k + n - 1) % n)] - vx, az = ring[2 * ((k + n - 1) % n) + 1] - vz, bx = ring[2 * ((k + 1) % n)] - vx, bz = ring[2 * ((k + 1) % n) + 1] - vz;
    const la = Math.hypot(ax, az), lb = Math.hypot(bx, bz);
    if (la < 1e-6 || lb < 1e-6) continue;
    const ux = ax / la + bx / lb, uz = az / la + bz / lb;
    for (const inset of [first, first + I.more]) {
      const x = vx + ux * inset, z = vz + uz * inset, y = y0 + Math.max(I.low, most);
      if (!inRing(ring, x, z)) continue;
      const clear = m.clearance(x, y, z, 1);
      if (clear < I.room) continue;
      spots.push({ x, z, kind: 'corner', floor: seen(m, floor, x, y, z, cx - x, cz - z, y0), clear: Math.min(clear, m.clearance(x, y0 + 0.9, z, 1)), leaf: leafOf(x, z) });
      break;
    }
  }
  for (const d of doors) {
    for (const out of I.doorOut) {
      const x = d.x - d.nx * out, z = d.z - d.nz * out, y = y0 + I.doorEye;
      if (inRing(ring, x, z) || m.clearance(x, y, z, 1) < I.room) continue;
      spots.push({ x, z, kind: 'door', floor: seen(m, floor, x, y, z, d.nx, d.nz, y0), clear: m.clearance(x, y0 + 0.9, z, 1), leaf: out });
      break;
    }
  }
  const size = short >= I.hallSide && area >= I.hallArea ? 'hall' : 'room';
  const plan: RoomPlan = { ring, y0, y1, roof, cx, cz, area, short, size, doors, spots };
  // tiny: no corner stands `leastSmall` from the room's middle (where a Soul sits or stands in it)
  if (!spots.some((s) => s.kind === 'corner' && Math.hypot(s.x - cx, s.z - cz) >= I.leastSmall)) plan.size = 'tiny';
  return plan;
}

/** The share of the floor samples seen from (x, y, z) within `half` of the direction (ax, az), at a Soul's middle height. */
function seen(m: Space, floor: number[], x: number, y: number, z: number, ax: number, az: number, y0: number): number {
  const n = floor.length / 2;
  if (!n) return 0;
  const aim = Math.atan2(az, ax);
  let c = 0;
  for (let k = 0; k < floor.length; k += 2) {
    const dx = floor[k] - x, dz = floor[k + 1] - z;
    if (Math.hypot(dx, dz) < 0.8) continue;
    let a = Math.atan2(dz, dx) - aim;
    a = Math.atan2(Math.sin(a), Math.cos(a));
    if (Math.abs(a) <= INTERIOR.half && m.sight(x, y, z, floor[k], y0 + 0.9, floor[k + 1]) !== BLOCKED) c++;
  }
  return c / n;
}

/** Says, each frame, which vantage the camera should be at: the same shot object while one stands, another when the
 *  camera is to be set down somewhere new, null when the Soul is out of doors (or its room gives no vantage, or a hall
 *  has handed over to the ordinary shots). */
export class Interior {
  /** The vantage in hand and its room (kept until the planner says it has left: `left`). */
  held: Shot | null = null;
  room = 0;
  /** The held vantage's kind and lens fill (the planner sizes the lens with it). */
  kind: Vantage['kind'] | null = null;
  fill = INTERIOR.fill;
  /** Whether the held vantage needs only the limiter's spacing, not its count a minute: the close view (one a settle)
   *  and a tiny room's fallbacks (the camera in the room before cannot show a Soul in a pantry). */
  get spacedOnly(): boolean { return this.kind === 'close' || this.kind === 'doorway' || this.kind === 'high'; }
  /** Where the Soul is headed: the thing it has reserved (world-facts.ts), set by the page each frame; null for none. */
  goal: Vec3 | null = null;
  /** The small-room fallbacks' order (the page may put the high view first: `?camera-small=high`). */
  small = INTERIOR.small;
  readonly plans: RoomPlans;
  private readonly map: RoomMap;
  private at = -Infinity; private outSince: number | null = null; private lostSince: number | null = null; private tried = -Infinity;
  private stillSince: number | null = null; private settled = false;
  /** A hall whose ordinary shots have taken over (until the Soul is in another room). */
  private released = 0;
  /** Whether the camera stands at `held` yet (C12: the planner may make it wait its turn at the cut limiter). */
  private used = false;

  constructor(map: RoomMap) { this.map = map; this.plans = new RoomPlans(map); }

  reset(): void { this.set(null); this.room = this.released = 0; this.at = this.tried = -Infinity; this.outSince = this.lostSince = this.stillSince = null; this.used = this.settled = false; }
  /** The planner set the camera down at `held`. */
  took(t: number): void { this.used = true; this.at = t; }
  /** The planner took an outdoor shot (or an ordinary one in a hall). */
  left(): void { this.set(null); this.room = 0; this.outSince = this.lostSince = null; }

  private set(v: Vantage | null): void { this.held = v?.shot ?? null; this.kind = v?.kind ?? null; this.fill = v?.fill ?? INTERIOR.fill; }

  /** The room over (`dir` 1) or under (-1) the point (x, z) from height y: the nearest floor that way whose outline
   *  holds it, within `storey` m, other than `not`. */
  private floorTo(x: number, y: number, z: number, dir: number, not: number): number {
    const m = this.map, t = m.tileAt(Math.floor(x / TILE), Math.floor(z / TILE));
    if (!t) return 0;
    let best = 0, gap = Infinity;
    for (let n = 0; n < t.rooms.length; n++) {
      const i = t.rooms[n], d = (m.rooms.y0[i] - y) * dir;
      if (i !== not && d > 0.5 && d < INTERIOR.storey && d < gap && inRing(m.rooms.rings[i], x, z)) { best = i; gap = d; }
    }
    return best;
  }

  /** Where the Soul is headed in room `want`: its reserved thing when that is in the room, else the farthest point of
   *  its forecast in the room, else `door`. */
  private target(s: Subject, want: number, door: Vec3): Vec3 {
    const m = this.map, g = this.goal, p = s.path;
    if (g && m.roomAt(g[0], g[1] + 1, g[2]) === want) return [g[0], m.rooms.y0[want], g[2]];
    for (let k = Math.round(Math.min(s.known, 4) / STEP) * 3; k > 0; k -= 3) if (m.roomAt(p[k], p[k + 1] + 1, p[k + 2]) === want) return [p[k], p[k + 1], p[k + 2]];
    return door;
  }

  /** The vantage for room `want`: the best corner, else (a tiny room) a fallback. */
  private pick(want: number, target: Vec3, entry: Vec3 | null, front: number | null): Vantage | null {
    return this.plans.choose(want, target, entry, front) ?? this.plans.fallback(want, target, front, this.small);
  }

  /** `fov`: the lens outdoors, degrees (unused: kept for the planner's call). `free`: whether the cut limiter has a cut
   *  to give (going in and out do not ask); `spaced`: whether its spacing allows one (the close view asks only that:
   *  going in and a room's vantage have often spent the minute's two). */
  update(t: number, s: Subject, space: Space, _fov: number, free: boolean, spaced = free): Shot | null {
    const I = INTERIOR, m = this.map, c = s.centre, p = s.path;
    if (s.kind === 'ride') return null;
    const now = m.roomAt(c[0], c[1] + 1, c[2]);
    const k1 = Math.round(I.lead / STEP) * 3, k2 = Math.round(I.stay / STEP) * 3;
    const a1 = m.roomAt(p[k1], p[k1 + 1] + 1, p[k1 + 2]), ahead = a1 && s.known >= I.lead && a1 === m.roomAt(p[k2], p[k2 + 1] + 1, p[k2 + 2]) ? a1 : 0;
    // a flight of stairs (C16, the owner's note): as the forecast starts to climb or descend, the room on the floor it
    // goes to, over or under where the forecast ends, so the cut is made as the flight starts and the Soul comes up (or
    // down) into the shot
    const rise = s.known >= I.lead ? p[k2 + 1] - c[1] : 0;
    const flight = Math.abs(rise) >= I.climb ? this.floorTo(p[k2], c[1], p[k2 + 2], Math.sign(rise), now) : 0;
    const want = flight || ahead || now;
    this.stillSince = s.moving ? null : this.stillSince ?? t;
    if (want !== this.released) this.released = 0;
    if (!want || this.released) {
      if (!this.held) return null;
      this.outSince ??= t;
      return t - this.outSince < I.out ? this.held : null;
    }
    this.outSince = null;
    if (this.held && want === this.room && !this.used) return this.held;
    if (this.held && want === this.room) {
      // how far the Soul is: across the floor, or from a high view to its head (a Soul that stands up under it is near)
      const e = this.held.anchor!, off = (q: Vec3) => this.kind === 'high' ? Math.hypot(q[0] - c[0], q[1] - c[1] - 1.5, q[2] - c[2]) : Math.hypot(q[0] - c[0], q[2] - c[2]);
      const flat = off(e), feet: Vec3 = [c[0], c[1], c[2]];
      // settled: once, a close steady view from the face side (when the limiter has a cut)
      const g = this.goal, uses = !!g && Math.hypot(g[0] - c[0], g[2] - c[2]) < I.uses;
      if (!s.moving && !this.settled && now === want && this.stillSince !== null && t - this.stillSince >= (uses ? I.settle : I.idle) && spaced && t - this.at >= I.gap) {
        this.settled = true;
        const v = closeView(m, want, feet, s.front, this.plans.of(want)?.doors);
        if (v && Math.hypot(v.shot.anchor![0] - e[0], v.shot.anchor![2] - e[2]) > 0.8) { this.set(v); this.at = t; this.lostSince = null; return this.held; }
      }
      if (s.moving && this.stillSince === null) this.settled = this.settled && flat < I.away && this.kind === 'close';
      // the same room: set down again only when the Soul is far off, too near or out of sight, and a cut is to be had
      const poor = flat > I.away || flat < I.near || space.sight(e[0], e[1], e[2], c[0], c[1] + 1.5, c[2]) === BLOCKED;
      this.lostSince = poor ? this.lostSince ?? t : null;
      if (this.lostSince !== null && t - this.lostSince >= I.lost && t - this.at >= (free ? I.gap : I.again)) {
        this.lostSince = null;
        // a hall hands over to the ordinary shots
        if (this.plans.of(want)?.size === 'hall') { this.released = want; this.set(null); return null; }
        const again = this.pick(want, feet, null, s.moving ? null : s.front);
        if (again && Math.hypot(again.shot.anchor![0] - e[0], again.shot.anchor![2] - e[2]) > 1 && (flat >= I.near || off(again.shot.anchor!) >= flat + I.step)) { this.set(again); this.at = t; this.settled = false; }
      }
      return this.held;
    }
    // another room (or the first): its vantage for where the Soul is going, seen from the door it comes in by
    if (this.held && this.used && t - this.at < I.gap) return this.held;
    if (t - this.tried < I.retry) return this.held && now === this.room ? this.held : null;
    let door: Vec3 = [c[0], c[1], c[2]];
    // the forecast's first place in the room; on a flight, over or under where it ends, on that floor
    if (now !== want) { door = [p[k2], m.rooms.y0[want], p[k2 + 2]]; for (let k = 3; k <= k2; k += 3) if (m.roomAt(p[k], p[k + 1] + 1, p[k + 2]) === want) { door = [p[k], p[k + 1], p[k + 2]]; break; } }
    const v = this.pick(want, this.target(s, want, door), now !== want ? door : null, null);
    if (!v) { this.tried = t; return this.held && now === this.room ? this.held : null; }
    this.set(v); this.room = want; this.at = t; this.lostSince = null; this.used = false; this.settled = false;
    return this.held;
  }

  /** For a check or a proof: each room on the map, its size, and whether it has a corner vantage that sees half its
   *  floor or more (`usable`), else which fallback stands for a Soul at its middle. */
  survey() {
    const out = { rooms: 0, usable: 0, tiny: 0, halls: 0, doors: 0, fallback: { doorway: 0, high: 0, none: 0 }, none: [] as { id: string; area: number; short: number }[], detail: [] as unknown[] };
    for (let i = 1; i < this.map.rooms.rings.length; i++) {
      const p = this.plans.of(i);
      if (!p) continue;
      out.rooms++; out.doors += p.doors.length;
      if (p.size === 'hall') out.halls++;
      if (p.size === 'tiny') out.tiny++;
      const mid: Vec3 = [p.cx, p.y0, p.cz];
      if (p.size !== 'tiny' && this.plans.choose(i, mid, null, null)) { out.usable++; continue; }
      const d = this.plans.doorwayView(i, mid), h = this.plans.highView(i, mid, null);
      if (d) out.fallback.doorway++;
      if (h) out.fallback.high++;
      if (out.detail.length < 8) out.detail.push({ id: this.map.rooms.ids[i], short: Math.round(p.short * 10) / 10, area: Math.round(p.area * 10) / 10, doors: p.doors.map((o) => [+o.x.toFixed(2), +o.z.toFixed(2), +o.nx.toFixed(2), +o.nz.toFixed(2)]), spots: p.spots.map((o) => [o.kind, +o.x.toFixed(2), +o.z.toFixed(2)]), doorway: !!d, high: !!h });
      if (!d && !h) { out.fallback.none++; if (out.none.length < 12) out.none.push({ id: this.map.rooms.ids[i], area: Math.round(p.area * 10) / 10, short: Math.round(p.short * 10) / 10 }); }
    }
    return out;
  }
}
