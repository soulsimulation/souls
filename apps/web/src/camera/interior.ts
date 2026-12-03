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
// - a **small** room (no corner stands far enough from the Soul to see it: a kitchen 2.2 m by 2.7 m, a stair tower
//   whose corners its flights fill). The owner's notes at Gate A and after it:
//   - when the Soul **settles** there (sits, uses a thing), `nearView`: a close, steady hold at eye level on its face
//     side (three-quarter front first), as far off as the room gives between 0.8 and 1.4 m, with a wider lens (to
//     75°), and held: the camera only turns. A Soul that goes into a small room for a thing in it is not cut to on
//     the way: one cut, when it has settled, to that view;
//   - while it **moves about** there, in order: `doorwayView` (from just outside a door, where the drawn scene shows
//     the Soul through it), `insideView` (an eye-level hold from the best place inside, however near), and last
//     `highView` (from just over the room's ceiling with the roof hidden), which is never taken looking down more than
//     45°, under another storey, or past a thing hung from the ceiling. `?camera-small=high` on the page puts the high
//     view first, for a reel variant. Where none stands, the camera keeps the shot it has.
//   The map's half-metre cells (one span each, a thin wall a whole cell) leave almost nothing of such a room free, so
//   here a place is tested against the room's own outline and the drawn scene (`RoomPlans.look`, the planner's probe)
//   where the page gives one, and against the map only away from the walls.
//
// **Storeys.** The map holds no floor between storeys (a cell has one span), so a look up a stairwell reads clear on
// it. A room's floor between the camera and the Soul hides it here (`floorBetween`). On a flight up the Soul's room
// is the upper one once its head is through that floor (`midUp`), on a flight down the lower one once its legs are
// under it (`midDown`): the floor it goes to is cut to as the Soul comes into its sight (not as the flight starts:
// the camera then stood upstairs for seconds with nobody in sight).
//
// Which room: the room that holds the subject's centre on the map (space-map.ts `roomAt`, the rooms' own outlines: so
// imported buildings with room data are covered as generated ones are), and, a little before it is in, the room its
// forecast enters and stays in.
import { BLOCKED, CELL, DOOR, inRing, N, TILE, type Rooms, type Tile, type TileUpdate } from './space-map/space-map.ts';
import { DEG, wrap, type Shot, type Space } from './planner/shots.ts';
import { MOTION } from './executor.ts';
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
  /** Seconds a vantage stands before another room's takes over (so a hall, a stair and a landing crossed in a few
   *  seconds are not a cut each), and seconds the Soul is outside before the camera leaves. */
  gap: 3, out: 0.4,
  /** A room that gave no vantage is tried again after this long. */
  retry: 0.5,
  /** Stairs: a forecast that rises or falls `climb` m in `stay` seconds is on a flight (no cut ahead of it then). The
   *  Soul's room is the one that holds the point `mid` m over its feet; on a flight up `midUp`, down `midDown`: between
   *  two storeys 2.8 m apart it is upstairs from 1.25 m up (its head is through the floor above: later, the camera below
   *  looked up at that floor's underside for 2 s with nobody in sight) and downstairs from 1.9 m up on the way down
   *  (its legs are under that floor: later, the camera upstairs looked down at its own floor for 2 s). `climb` is
   *  under a slow stair's rise (a spiral's 0.32 m a second read as no flight at 0.4). */
  climb: 0.25, mid: 1, midUp: 1.25, midDown: 0.6,
  /** Settled: still `settle` s within `uses` m of the thing it has reserved (it sits, it uses it), or still `idle` s
   *  without one. The close view is cut to once then (keeping the limiter's spacing). It stands about `closeDists[0]` m
   *  from the Soul (tried in `closeDists`, nearer in a small room), at `closeTurns` from its front (profile only as a
   *  last resort), at `closeEye` over its feet, `leaf` from any doorway. */
  settle: 1.2, uses: 1.5, idle: 4, closeDists: [2.1, 1.8, 2.5, 1.6], closeTurns: [0, 25 * DEG, -25 * DEG, 45 * DEG, -45 * DEG, 70 * DEG, -70 * DEG], closeEye: 1.35,
  /** A hall: shorter side at least `hallSide` m and floor at least `hallArea` m². */
  hallSide: 7, hallArea: 70,
  /** A small room's views of a Soul on the move, in order of preference (C17 chooses by the reel). Doorway: stand-offs
   *  tried from the door, eye height. High: over the ceiling by `over`, as far off the Soul across the floor as looks
   *  down on its middle by `highDown` at most. */
  small: ['doorway', 'inside', 'high'] as ('doorway' | 'inside' | 'high')[], doorOut: [1.4, 2, 2.6, 3.2], doorEye: 1.55, over: 0.35, highDown: 45 * DEG,
  /** A small room's close hold: `nearDists` m from the Soul (the first is the liking, the last the least), at
   *  `nearTurns` from its front (three-quarter front first, profile last), `closeEye` over its feet, `nearWall` in from
   *  the room's walls and `nearClear` from what the map holds in the room at the lens. The Soul takes `nearFill` of the frame's height (more than all of it: head
   *  to knees), through a lens of at most `nearFov`. Nearer than `nearMin` the hold is too near and is set down again.
   *  A Soul headed for a thing in a small room is waited for `settleWait` seconds before a view on the move is taken. */
  nearDists: [1.2, 1.4, 1, 0.8], nearTurns: [35 * DEG, -35 * DEG, 15 * DEG, -15 * DEG, 55 * DEG, -55 * DEG, 0, 75 * DEG, -75 * DEG],
  nearWall: 0.3, nearClear: 0.12, nearFill: 1.3, nearFov: 75, nearMin: 0.8, settleWait: 6,
  /** The drawn scene is asked whether the camera still sees the Soul at most this often, seconds. */
  ask: 0.3,
  /** Floor sampled every `sample` m (coarser in big rooms, at most `samples` points), seen within `half` of the aim. */
  sample: 0.5, samples: 400, half: 50 * DEG,
};

/** The room table, its lookup and its cells (space-map.ts SpaceMap has them all). */
export type RoomMap = Space & {
  rooms: Rooms; roomAt(x: number, y: number, z: number): number; tileAt(tx: number, tz: number): Tile | undefined;
  watchers?: ((u: TileUpdate) => void)[];
};
/** Whether the drawn scene has a clear line between two points (the planner's probe: the page casts a ray). */
export type Look = (ax: number, ay: number, az: number, bx: number, by: number, bz: number) => boolean;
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
/** What a chosen vantage is: the shot, the lens's fill and (a close hold in a small room) its widest lens. `near` is
 *  the eye-level hold in a small room, close or as far as it gives. */
export type Vantage = { shot: Shot; fill: number; wide?: number; kind: 'corner' | 'door' | 'close' | 'near' | 'doorway' | 'high' };

/** The lens for a Soul `dist` metres away (degrees): it takes `fill` of the frame's height, between `tightFov` and
 *  `most` (`fov` without). */
export const lensFor = (dist: number, fill = INTERIOR.fill, most = INTERIOR.fov) => Math.max(INTERIOR.tightFov, Math.min(most, (2 * Math.atan(1.75 / (2 * fill * Math.max(0.6, dist)))) / DEG));

const hold = (p: Vec3, at: Vec3, fill: number, kind: Vantage['kind'], wide?: number): Vantage => {
  const dist = Math.max(wide ? 0.6 : 1, Math.hypot(p[0] - at[0], p[2] - at[2]));
  return { shot: { kind: 'hold', az: 0, frame: 0, dist, height: p[1] - at[1], fov: lensFor(Math.hypot(p[0] - at[0], p[1] - at[1] - 1, p[2] - at[2]), fill, wide), anchor: p }, fill, kind, ...(wide ? { wide } : {}) };
};
const sees = (m: Space, p: Vec3, x: number, y: number, z: number) => m.sight(p[0], p[1], p[2], x, y, z) !== BLOCKED;
/** #5840, R3: whether a camera at `a` frames a Soul at `c` clearly unlike one at `b`, by the executor's measure of a cut
 *  worth making (the planner's `clearly`): 30° round it or more, or 1.3 times the distance or more. */
export function unlike(a: Vec3, b: Vec3, c: Vec3): boolean {
  const turn = Math.abs(wrap(Math.atan2(a[2] - c[2], a[0] - c[0]) - Math.atan2(b[2] - c[2], b[0] - c[0])));
  const da = Math.hypot(a[0] - c[0], a[1] - c[1], a[2] - c[2]), db = Math.hypot(b[0] - c[0], b[1] - c[1], b[2] - c[2]);
  return turn >= MOTION.cutAngle || Math.max(da, db) >= MOTION.cutSize * Math.max(1e-3, Math.min(da, db));
}

/** Planned rooms, cached by room index; a room's plan is dropped when the tiles under it are rebuilt. */
export class RoomPlans {
  private readonly cache = new Map<number, RoomPlan | null>();
  readonly map: RoomMap;
  /** The drawn scene's word on a line of sight, where the page gives one (the planner hands its probe over). */
  look: Look | null = null;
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
    const list: { e: Vec3; score: number; seen: boolean }[] = [];
    for (const s of p.spots) {
      if (s.kind !== 'corner') continue;
      let x = s.x, z = s.z;
      const d0 = Math.hypot(x - target[0], z - target[2]);
      if (d0 > I.far) { x = target[0] + ((x - target[0]) * I.far) / d0; z = target[2] + ((z - target[2]) * I.far) / d0; }
      const d = Math.min(d0, I.far);
      if (d < least || !inRing(p.ring, x, z)) continue;
      const e: Vec3 = [x, p.y0 + Math.max(I.low, Math.min(most, I.aim + Math.tan(I.down) * d)), z];
      // (the map's word on the line to the Soul's head; where the page gives the drawn scene's, that decides below: a
      // stair's or a lamp's cell, one span from floor to top, closes lines on the map that are open)
      const seen = sees(m, e, target[0], target[1] + 1.5, target[2]);
      if (m.clearance(e[0], e[1], e[2], 1) < I.room || (!seen && !this.look)) continue;
      let score = s.floor + (sees(m, e, target[0], target[1] + 0.8, target[2]) ? 0.3 : 0) - 0.12 * Math.abs(d - ideal);
      if (entry) score += sees(m, e, entry[0], entry[1] + 1.5, entry[2]) ? 0.6 : 0;
      if (front !== null) score += 0.5 * Math.cos(Math.atan2(z - target[2], x - target[0]) - front);
      if (s.leaf < I.leaf) score -= 0.6;
      if (s.clear < I.clutter) score -= 0.4;
      list.push({ e, score, seen });
    }
    if (!list.length) return null;
    list.sort((a, b) => b.score - a.score);
    // the best corner the drawn scene agrees with, where the page gives its word (an open door leaf is not on the map:
    // one stood before a corner's lens and hid a Soul for 3 s); where it agrees with none, the map's best
    const dx = (e: Vec3) => target[0] - e[0], dz = (e: Vec3) => target[2] - e[2];
    const clear = (e: Vec3) => { const u = Math.max(0.1, 1 - 0.3 / (Math.hypot(dx(e), dz(e)) || 1)); return this.look!(e[0], e[1], e[2], e[0] + dx(e) * u, e[1] + (target[1] + 1.5 - e[1]) * u, e[2] + dz(e) * u); };
    const pick = (this.look ? list.slice(0, 6).find((c) => clear(c.e)) : null) ?? list.find((c) => c.seen);
    return pick ? hold(pick.e, target, I.fill, 'corner') : null;
  }

  /** Whether a room's floor lies between the camera at `e` and the point (x, y, z): another storey's, which the map
   *  does not hold (one span a cell), so a look up or down a stairwell reads clear on it. */
  floorBetween(e: Vec3, x: number, y: number, z: number): boolean {
    const m = this.map, t = m.tileAt(Math.floor(x / TILE), Math.floor(z / TILE));
    if (!t || Math.abs(y - e[1]) < 0.4) return false;
    const lo = Math.min(e[1], y) + 0.2, hi = Math.max(e[1], y) - 0.2;
    for (let n = 0; n < t.rooms.length; n++) {
      const i = t.rooms[n], f = m.rooms.y0[i];
      if (f <= lo || f >= hi) continue;
      const u = (f - e[1]) / (y - e[1]);
      if (inRing(m.rooms.rings[i], e[0] + (x - e[0]) * u, e[2] + (z - e[2]) * u)) return true;
    }
    return false;
  }

  /** Whether a camera at `e` shows a Soul standing at `feet`, at each of `heights` over them: no floor between, and
   *  the drawn scene's word where the page gives one (to a point `shy` short of the Soul, which is in that scene
   *  itself), else the map's. */
  shows(e: Vec3, feet: Vec3, heights: readonly number[] = [1.5]): boolean {
    const dx = feet[0] - e[0], dz = feet[2] - e[2], flat = Math.hypot(dx, dz), u = flat > 1e-6 ? Math.max(0.1, 1 - 0.3 / flat) : 0;
    for (const h of heights) {
      const y = feet[1] + h;
      if (this.floorBetween(e, feet[0], y, feet[2])) return false;
      if (this.look ? !this.look(e[0], e[1], e[2], e[0] + dx * u, e[1] + (y - e[1]) * u, e[2] + dz * u) : !sees(this.map, e, feet[0], y, feet[2])) return false;
    }
    return true;
  }

  /** The best corner for `target`; where none sees it (a place under a stair, behind a thing) and the room is not a
   *  small one, the best for the room's middle. */
  corner(i: number, target: Vec3, entry: Vec3 | null, front: number | null): Vantage | null {
    const p = this.of(i);
    return this.choose(i, target, entry, front) ?? (p && p.size !== 'tiny' ? this.choose(i, [p.cx, p.y0, p.cz], entry, null) : null);
  }

  /** Whether a lens may stand at (x, y, z) in room plan `p`: inside its outline, `nearWall` from its walls, and
   *  `nearClear` from what the map holds in the room at that height. */
  private stands(p: RoomPlan, x: number, y: number, z: number): boolean {
    const I = INTERIOR;
    if (!inRing(p.ring, x, z)) return false;
    if (toEdge(p.ring, x, z).d < I.nearWall) return false;
    if (this.map.clearance(x, y, z, 0.5) >= I.nearClear) return true;
    // something on the map at the lens: a wall's own cell (a thin wall is a whole cell there: the cell that holds the
    // room's outline) is no thing in the room; a stair, a cupboard is
    for (const [ox, oz] of [[0, 0], [I.nearClear, 0], [-I.nearClear, 0], [0, I.nearClear], [0, -I.nearClear]]) {
      const cx = (Math.floor((x + ox) / CELL) + 0.5) * CELL, cz = (Math.floor((z + oz) / CELL) + 0.5) * CELL;
      if (this.map.clearance(cx, y, cz, 0.1) <= 0 && toEdge(p.ring, cx, cz).d > CELL * 0.75) return false;
    }
    return true;
  }

  /** A small room's view of a Soul on the move there, by `INTERIOR.small`'s order (or `order`). */
  small(i: number, target: Vec3, entry: Vec3 | null, front: number | null, order = INTERIOR.small, central = false, soul: Vec3 | null = null): Vantage | null {
    for (const k of order) {
      const v = k === 'doorway' ? this.doorwayView(i, target, entry, front) : k === 'inside' ? this.insideView(i, target, entry, front, central) : this.highView(i, target, front, soul);
      if (v) return v;
    }
    return null;
  }

  /** A close, steady hold at eye level on a Soul settled at `feet` facing `front` in room `i`: on its face side
   *  (three-quarter front first, profile last), as far as the room gives between the last and the first of `nearDists`.
   *  `seated`: its head is a seated one. `from`: where the camera is now: of two like places, the one on its side of
   *  the Soul's front (a cut that stays on one side of the way it faces; and a Soul sat by a table turns its head to
   *  it, which the camera that watched it sit down is likelier to be on the side of). Null where no such place shows it. */
  nearView(i: number, feet: Vec3, front: number, seated = false, from: Vec3 | null = null): Vantage | null {
    const p = this.of(i), I = INTERIOR;
    if (!p) return null;
    const y = Math.min(feet[1] + I.closeEye, p.y1 - 0.25), list: { e: Vec3; score: number }[] = [];
    const side = from ? Math.sin(Math.atan2(from[2] - feet[2], from[0] - feet[0]) - front) : 0;
    for (const turn of I.nearTurns) for (const d of I.nearDists) {
      const x = feet[0] + Math.cos(front + turn) * d, z = feet[2] + Math.sin(front + turn) * d;
      if (!this.stands(p, x, y, z)) continue;
      const off = Math.abs(turn);
      list.push({ e: [x, y, z], score: -1.2 * Math.abs(off - I.nearTurns[0]) - 0.6 * Math.max(0, off - 50 * DEG) - 0.6 * Math.abs(d - I.nearDists[0]) + 0.3 * Math.min(0.6, toEdge(p.ring, x, z).d) + (side * turn > 0 ? 0.15 : 0) });
    }
    list.sort((a, b) => b.score - a.score);
    for (const c of list.slice(0, 14)) if (this.shows(c.e, feet, seated ? [1.2, 0.95] : [1.5, 1.15])) return hold(c.e, feet, I.nearFill, 'near', I.nearFov);
    return null;
  }

  /** An eye-level hold from the best place inside room `i` for a Soul on the move at (or headed for) `target`: as far
   *  from it as the room gives (however near, down to `nearMin`), ahead of it as it comes from `entry` or on its face
   *  side (`front`), so it comes toward the lens. `central`: the place nearest the room's middle first (a floor the
   *  Soul comes up or down to: where on it is not known). */
  insideView(i: number, target: Vec3, entry: Vec3 | null, front: number | null, central = false): Vantage | null {
    const p = this.of(i), I = INTERIOR;
    if (!p) return null;
    const y = Math.min(p.y0 + I.doorEye - 0.1, p.y1 - 0.25), list: { e: Vec3; score: number }[] = [];
    let x0 = Infinity, x1 = -Infinity, z0 = Infinity, z1 = -Infinity;
    for (let k = 0; k < p.ring.length; k += 2) { x0 = Math.min(x0, p.ring[k]); x1 = Math.max(x1, p.ring[k]); z0 = Math.min(z0, p.ring[k + 1]); z1 = Math.max(z1, p.ring[k + 1]); }
    const step = Math.max(0.25, Math.sqrt(p.area / 300)), way = entry ? Math.atan2(target[2] - entry[2], target[0] - entry[0]) : null;
    for (let x = x0 + step / 2; x < x1; x += step) for (let z = z0 + step / 2; z < z1; z += step) {
      const d = Math.hypot(x - target[0], z - target[2]);
      if (d < I.nearMin || !this.stands(p, x, y, z)) continue;
      const b = Math.atan2(z - target[2], x - target[0]);
      let score = Math.min(d, 2.5) / 2.5 - (central ? 0.5 * Math.hypot(x - p.cx, z - p.cz) : 0);
      // (far counts for more than dead ahead: the Soul goes on past where its forecast ends, and a place that was ahead
      // of it and 1.2 m off stood 0.8 m behind its head once it sat down)
      if (way !== null && Math.hypot(target[0] - entry![0], target[2] - entry![2]) > 0.5) score += 0.15 * Math.cos(b - way);
      else if (front !== null) score += 0.15 * Math.cos(b - front);
      list.push({ e: [x, y, z], score });
    }
    list.sort((a, b) => b.score - a.score);
    for (const c of list.slice(0, 14)) if (this.shows(c.e, target, [1.5, 1.1])) return hold(c.e, target, I.fill, 'near', I.nearFov);
    return null;
  }

  /** From just outside a doorway of room `i`, on the line from the Soul through the door, as near as shows it. Not
   *  the door it comes in by (`entry`), nor one behind the way it goes or faces (`front`): from there it is seen from
   *  behind, walking away. */
  doorwayView(i: number, target: Vec3, entry: Vec3 | null = null, front: number | null = null): Vantage | null {
    const p = this.of(i), m = this.map, I = INTERIOR;
    if (!p) return null;
    const doors = [...p.doors].sort((a, b) => Math.hypot(a.x - target[0], a.z - target[2]) - Math.hypot(b.x - target[0], b.z - target[2]));
    for (const d of doors) {
      if (entry && Math.hypot(d.x - entry[0], d.z - entry[2]) < 1.5) continue;
      if (front !== null && Math.cos(Math.atan2(d.z - target[2], d.x - target[0]) - front) < Math.cos(100 * DEG)) continue;
      let ux = d.x - target[0], uz = d.z - target[2];
      const l = Math.hypot(ux, uz);
      // the line from the Soul through the door, bent toward the door's own way out when it meets it at a slant
      ux = l > 1e-6 ? ux / l : -d.nx; uz = l > 1e-6 ? uz / l : -d.nz;
      if (ux * -d.nx + uz * -d.nz < 0.5) { ux = (ux - d.nx) / 2; uz = (uz - d.nz) / 2; const k = Math.hypot(ux, uz) || 1; ux /= k; uz /= k; }
      for (const out of I.doorOut) {
        const x = d.x + ux * out, z = d.z + uz * out;
        if (inRing(p.ring, x, z)) continue;
        const r = m.roomAt(x, p.y0 + 1, z), g = r ? m.rooms.y0[r] : m.groundAt(x, z), e: Vec3 = [x, g + I.doorEye, z];
        // (a doorway is marked on the map through every storey: only where the ground outside is at this room's floor)
        if (Math.abs(g - p.y0) > 0.6 || m.clearance(e[0], e[1], e[2], 1) < I.room) continue;
        // (the drawn scene's word where there is one: a door the page draws shut, or its open leaf, is not on the map)
        if (this.shows(e, target, [1.5, 0.9])) return hold(e, target, I.doorFill, 'doorway');
      }
    }
    return null;
  }

  /** From just over room `i`'s ceiling and under its roof, off the Soul across the floor (face side first). The last
   *  resort: never looking down on the Soul's middle by more than `highDown`, never under another storey (its floor
   *  would stand between), never past a thing hung from the ceiling (the drawn scene's word, from under the ceiling). */
  highView(i: number, target: Vec3, front: number | null, soul: Vec3 | null = null): Vantage | null {
    const p = this.of(i), m = this.map, I = INTERIOR;
    if (!p || p.roof - p.y1 < 2 * I.over) return null;
    const y = p.y1 + I.over, f = front ?? Math.atan2(p.cz - target[2], p.cx - target[0]), off = (y - target[1] - I.aim) / Math.tan(I.highDown);
    const t = m.tileAt(Math.floor(target[0] / TILE), Math.floor(target[2] / TILE));
    const under = (x: number, z: number) => { if (t) for (let n = 0; n < t.rooms.length; n++) { const r = t.rooms[n], f0 = m.rooms.y0[r]; if (f0 > p.y1 - 0.3 && f0 < p.roof + 0.3 && r !== i && inRing(m.rooms.rings[r], x, z)) return true; } return false; };
    if (under(target[0], target[2])) return null;
    for (const turn of [0, 0.6, -0.6, 1.2, -1.2, 1.9, -1.9, Math.PI]) {
      const x = target[0] + Math.cos(f + turn) * off, z = target[2] + Math.sin(f + turn) * off;
      if (!inRing(p.ring, x, z) || under(x, z)) continue;
      // (nor steeply on the Soul where it is now, when that is elsewhere in the room)
      if (soul && Math.abs(soul[1] - target[1]) < 0.5 && Math.hypot(x - soul[0], z - soul[2]) < off - 0.05) continue;
      // the roof and the ceiling over the camera are not drawn: the look from just under the ceiling stands in (to a
      // seated head: lower, a chair's own cell blocks the line on the map)
      const u = (y - (p.y1 - 0.1)) / (y - target[1] - 1.3), e: Vec3 = [x + (target[0] - x) * u, p.y1 - 0.1, z + (target[2] - z) * u];
      if (sees(m, e, target[0], target[1] + 1.3, target[2]) && (!this.look || this.shows(e, target, [1.3]))) return hold([x, y, z], target, I.doorFill, 'high');
    }
    return null;
  }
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
  /** The held vantage's kind, lens fill and widest lens (the planner sizes the lens with them). */
  kind: Vantage['kind'] | null = null;
  fill = INTERIOR.fill;
  wide = INTERIOR.fov;
  /** Whether the held vantage needs only the limiter's spacing, not its count a minute: the close views (one a
   *  settle) and a small room's views (the camera in the room before cannot show a Soul in a pantry). */
  get spacedOnly(): boolean { return this.kind === 'close' || this.kind === 'near' || this.kind === 'doorway' || this.kind === 'high'; }
  /** Whether the held vantage is cut to at once, like going in: a small room's view taken as the Soul went into that
   *  room (from the room before, door leaves the map does not hold hid a Soul in a kitchen for 16 s), and a vantage
   *  set down again in the same room, which has waited its turn here (a second wait at the planner cut to a corner
   *  9 s late, as the Soul left). */
  atOnce = false;
  /** Where the Soul is headed: the thing it has reserved (world-facts.ts), set by the page each frame; null for none. */
  goal: Vec3 | null = null;
  /** The order of a small room's views of a Soul on the move (the page may put the high view first: `?camera-small=high`). */
  small = INTERIOR.small;
  readonly plans: RoomPlans;
  private readonly map: RoomMap;
  private at = -Infinity; private outSince: number | null = null; private lostSince: number | null = null; private tried = -Infinity;
  private stillSince: number | null = null; private settled = false;
  /** On a flight of stairs: 1 going up, -1 going down, 0 off one. */
  private climbing = 0;
  /** The room wanted and since when (a Soul headed for a thing in a small room is waited for from then). */
  private wanted = 0; private wantedAt = 0;
  /** The drawn scene's last word on whether the held vantage shows the Soul, and when it was asked. */
  private seen = true; private askedAt = -Infinity;
  /** A hall whose ordinary shots have taken over (until the Soul is in another room). */
  private released = 0;
  /** Whether the hall the Soul is in has been handed to the ordinary shots (the planner may then leave its vantage
   *  with the Soul still indoors: everywhere else a room's vantage is left only once the Soul is out of every room). */
  get handed(): boolean { return this.released !== 0; }
  /** Whether the camera stands at `held` yet (C12: the planner may make it wait its turn at the cut limiter). */
  private used = false;

  constructor(map: RoomMap) { this.map = map; this.plans = new RoomPlans(map); }

  reset(): void { this.set(null); this.room = this.released = this.wanted = 0; this.at = this.tried = this.askedAt = -Infinity; this.outSince = this.lostSince = this.stillSince = null; this.used = this.settled = false; this.seen = true; this.climbing = 0; }
  /** The planner set the camera down at `held`. */
  took(t: number): void { this.used = true; this.at = t; }
  /** The planner took an outdoor shot (or an ordinary one in a hall). */
  left(): void { this.set(null); this.room = 0; this.outSince = this.lostSince = null; }

  private set(v: Vantage | null, atOnce = false): void {
    this.held = v?.shot ?? null; this.kind = v?.kind ?? null; this.fill = v?.fill ?? INTERIOR.fill; this.wide = v?.wide ?? INTERIOR.fov; this.atOnce = !!v && atOnce;
    this.seen = true; this.askedAt = -Infinity;
  }

  /** Where the Soul is headed in room `want`: its reserved thing when that is in the room, else the farthest point of
   *  its forecast in the room, else `door`. */
  private target(s: Subject, want: number, door: Vec3): Vec3 {
    const m = this.map, g = this.goal, p = s.path;
    if (g && m.roomAt(g[0], g[1] + 1, g[2]) === want) return [g[0], m.rooms.y0[want], g[2]];
    for (let k = Math.round(Math.min(s.known, 4) / STEP) * 3; k > 0; k -= 3) if (m.roomAt(p[k], p[k + 1] + INTERIOR.mid, p[k + 2]) === want) return [p[k], Math.max(p[k + 1], m.rooms.y0[want]), p[k + 2]];
    return door;
  }

  /** `fov`: the lens outdoors, degrees (unused: kept for the planner's call). `free`: whether the cut limiter has a cut
   *  to give (going in and out do not ask); `spaced`: whether its spacing allows one (the close view asks only that:
   *  going in and a room's vantage have often spent the minute's two). */
  update(t: number, s: Subject, space: Space, _fov: number, free: boolean, spaced = free): Shot | null {
    const I = INTERIOR, m = this.map, P = this.plans, c = s.centre, p = s.path;
    if (s.kind === 'ride') return null;
    const k1 = Math.round(I.lead / STEP) * 3, k2 = Math.round(I.stay / STEP) * 3;
    const rise = s.known >= I.lead ? p[k2 + 1] - c[1] : 0, flight = Math.abs(rise) >= I.climb;
    // which way it climbs, from the flight's start until it stands on a room's floor again
    const on = m.roomAt(c[0], c[1] + I.mid, c[2]);
    if (flight) this.climbing = Math.sign(rise); else if (!on || Math.abs(c[1] - m.rooms.y0[on]) < 0.3) this.climbing = 0;
    // the Soul's room: on a flight up, the floor above once its head is through; on a flight down, the floor below
    // once its legs are
    const now = this.climbing ? m.roomAt(c[0], c[1] + (this.climbing > 0 ? I.midUp : I.midDown), c[2]) : on;
    // ahead of it: the room its forecast has it in at `stay`, once it has left this one at `lead` (a room it only
    // crosses on the way between is passed over: one cut, to where it will be). Not on a flight of stairs: the floor it
    // goes to is cut to as it comes to it, never before (the camera stood there with nobody in sight)
    const a1 = m.roomAt(p[k1], p[k1 + 1] + I.mid, p[k1 + 2]), a2 = m.roomAt(p[k2], p[k2 + 1] + I.mid, p[k2 + 2]);
    const ahead = !flight && a1 && a2 && s.known >= I.lead && (a1 === a2 || a1 !== now) ? a2 : 0;
    const want = ahead || now;
    this.stillSince = s.moving ? null : this.stillSince ?? t;
    if (want !== this.wanted) { this.wanted = want; this.wantedAt = t; }
    if (want !== this.released) this.released = 0;
    if (!want || this.released) {
      if (!this.held) return null;
      this.outSince ??= t;
      return t - this.outSince < I.out ? this.held : null;
    }
    this.outSince = null;
    const feet: Vec3 = [c[0], c[1], c[2]], g = this.goal, uses = !!g && Math.hypot(g[0] - c[0], g[2] - c[2]) < I.uses;
    const still = !s.moving && now === want && this.stillSince !== null && t - this.stillSince >= (uses ? I.settle : I.idle);
    if (this.held && want === this.room && !this.used) return this.held;
    if (this.held && want === this.room) {
      // how far the Soul is: across the floor, or from a high view to its head (a Soul that stands up under it is near)
      const e = this.held.anchor!, off = (q: Vec3) => this.kind === 'high' ? Math.hypot(q[0] - c[0], q[1] - c[1] - 1.5, q[2] - c[2]) : Math.hypot(q[0] - c[0], q[2] - c[2]);
      const flat = off(e), near = this.kind === 'near', small = near || this.kind === 'doorway' || this.kind === 'high';
      // what the camera sees of it from there: in a small room the drawn scene's word, asked now and then (the map's
      // cells close most lines there); elsewhere the map's, never through another storey's floor, and where the map
      // says hidden the drawn scene is asked too (a stair's cell, one span, closes open lines)
      const blocked = !small && (space.sight(e[0], e[1], e[2], c[0], c[1] + 1.5, c[2]) === BLOCKED || P.floorBetween(e, c[0], c[1] + 1.5, c[2]));
      if ((small || blocked) && P.look && t - this.askedAt >= I.ask) { this.askedAt = t; this.seen = P.shows(e, feet, [uses ? 1.2 : 1.5]); }
      const hidden = P.look ? (small || blocked) && !this.seen : blocked;
      const b = Math.atan2(e[2] - c[2], e[0] - c[0]) - s.front, face = Math.abs(Math.atan2(Math.sin(b), Math.cos(b)));
      // settled: once, a close steady view from the face side (when the limiter's spacing has a cut, or the Soul is hidden)
      if (still && !this.settled && (spaced || hidden) && t - this.at >= I.gap) {
        this.settled = true;
        // (a hold that is already close on its face side stays: no cut for a like view. A room with a corner vantage
        // gets the close view about 2 m off; where that has no place, the nearer hold)
        const v = small ? (near && !hidden && flat >= I.nearMin && flat <= 2 && face <= 75 * DEG ? null : P.nearView(want, feet, s.front, uses, e)) : closeView(m, want, feet, s.front, P.of(want)?.doors) ?? (P.of(want)?.size === 'tiny' ? P.nearView(want, feet, s.front, uses, e) : null);
        // (where the near hold would stand beside the camera, at about its height: no cut, the hold in hand is it, and
        // its lens closes)
        const beside = !!v && Math.hypot(v.shot.anchor![0] - e[0], v.shot.anchor![2] - e[2]) <= (small ? 0.4 : 0.8);
        if (v && beside && v.kind === 'near' && !near && e[1] - c[1] <= 1.75) { this.kind = 'near'; this.wide = I.nearFov; return this.held; }
        // (#5840, R3: with the Soul in sight, only a view clearly unlike the one in hand is cut to; else that one stays)
        if (v && (!beside || v.kind === 'near' && !near) && (hidden || unlike(v.shot.anchor!, e, feet))) { this.set(v, true); this.at = t; this.lostSince = null; return this.held; }
      }
      if (s.moving && this.stillSince === null) this.settled = this.settled && flat < I.away && (this.kind === 'close' || near);
      // a small room's hold closes its lens on a settled Soul, slowly, and opens it again when the Soul moves off
      if (near) this.fill = still && face <= 90 * DEG ? I.nearFill : s.moving ? I.fill : this.fill;
      // the same room: set down again only when the Soul is far off, too near or out of sight, and a cut is to be had
      const poor = flat > I.away || flat < (near ? I.nearMin : I.near) || hidden;
      this.lostSince = poor ? this.lostSince ?? t : null;
      // (not on a flight of stairs: the Soul is leaving by it, and the floor it goes to is cut to in a moment)
      if (this.lostSince !== null && t - this.lostSince >= I.lost && t - this.at >= (free ? I.gap : I.again) && !flight) {
        this.lostSince = null;
        // a hall hands over to the ordinary shots
        if (P.of(want)?.size === 'hall') { this.released = want; this.set(null); return null; }
        const front = s.moving ? null : s.front;
        const again = P.choose(want, feet, null, front) ?? (!s.moving ? P.nearView(want, feet, s.front, uses, e) : null) ?? P.small(want, feet, null, s.front, this.small, false, feet);
        if (again && Math.hypot(again.shot.anchor![0] - e[0], again.shot.anchor![2] - e[2]) > (small ? 0.4 : 1) && (hidden || flat >= I.near || near || off(again.shot.anchor!) >= flat + I.step) && (hidden || unlike(again.shot.anchor!, e, feet))) { this.set(again, true); this.at = t; this.settled = !s.moving && again.kind === 'near'; }
      }
      return this.held;
    }
    // another room (or the first): its vantage for where the Soul is going, seen from the door it comes in by
    if (this.held && this.used && t - this.at < I.gap) return this.held;
    // (the shot it has: a vantage the camera stands at; one it never took, for a room the Soul has left, is dropped)
    const keep = () => { if (this.held && !this.used && now !== this.room) { this.set(null); this.room = 0; } return this.held; };
    if (t - this.tried < I.retry) return keep();
    const y0 = m.rooms.y0[want];
    // where it is, on that room's floor (on a flight its feet are still under, or over, the floor it goes to)
    let door: Vec3 = [c[0], Math.abs(c[1] - y0) > 0.3 ? y0 : c[1], c[2]];
    const storey = Math.abs(c[1] - y0) > 0.3;
    // the forecast's first place in the room
    if (now !== want) { door = [p[k2], y0, p[k2 + 2]]; for (let k = 3; k <= k2; k += 3) if (m.roomAt(p[k], p[k + 1] + I.mid, p[k + 2]) === want) { door = [p[k], Math.max(p[k + 1], y0), p[k + 2]]; break; } }
    const target = this.target(s, want, door), entry = now !== want ? door : null;
    let v = P.corner(want, target, entry, null), once = false;
    if (!v) {
      // a small room (no corner vantage). Settled there: the close hold on its face side. Headed for a thing in it: no
      // cut on the way in, one when it has settled (while the camera has a view to keep). Else a view on the move.
      once = true;
      const inRoom = !!g && m.roomAt(g[0], g[1] + 1, g[2]) === want;
      if (still && !storey) v = P.nearView(want, feet, s.front, uses, this.held && this.used ? this.held.anchor! : null);
      else if (inRoom && t - this.wantedAt < I.settleWait) return keep();
      v ??= P.small(want, target, entry, s.front, this.small, storey, now === want ? feet : null);
    }
    // nothing stands: the camera keeps the shot it has
    if (!v) { this.tried = t; return keep(); }
    this.set(v, once); this.room = want; this.at = t; this.lostSince = null; this.used = false; this.settled = still && v.kind === 'near';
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
      const d = this.plans.doorwayView(i, mid), h = this.plans.insideView(i, mid, null, null) ?? this.plans.highView(i, mid, null);
      if (d) out.fallback.doorway++;
      if (h) out.fallback.high++;
      if (out.detail.length < 8) out.detail.push({ id: this.map.rooms.ids[i], short: Math.round(p.short * 10) / 10, area: Math.round(p.area * 10) / 10, doors: p.doors.map((o) => [+o.x.toFixed(2), +o.z.toFixed(2), +o.nx.toFixed(2), +o.nz.toFixed(2)]), spots: p.spots.map((o) => [o.kind, +o.x.toFixed(2), +o.z.toFixed(2)]), doorway: !!d, high: !!h });
      if (!d && !h) { out.fallback.none++; if (out.none.length < 12) out.none.push({ id: this.map.rooms.ids[i], area: Math.round(p.area * 10) / 10, short: Math.round(p.short * 10) / 10 }); }
    }
    return out;
  }
}
