// Camera C11 (#5351, tracking #5340 §2 item 7, §4.9): going indoors. When the followed Soul goes into a room the
// camera is set down inside it, by a cut, at one steady place (a vantage), and turns to follow from there with a wider
// lens; it never passes through a wall to get in. When the Soul leaves, the planner cuts back to an outdoor shot.
// Plain data over the space map's room table: no page, no three.js, no clock.
//
// The first version of a vantage (C16 replaces it with scored ones per room): the corner of the room's outline
// diagonal to the door used (the corner farthest from where the Soul comes in that sees that place), set in from both
// walls, under the ceiling. A room too small for a camera to stand back in has no vantage: the camera stays where it
// is (the last room's vantage, looking through the doorway where it can) until an ordinary shot sees the Soul. In a hall the camera stands on the way to that corner, no farther than `far` from the
// door, and is set down again, by a cut the limiter allows, when the Soul has gone far from it or out of its sight.
//
// Which room: the room that holds the subject's centre on the map (space-map.ts `roomAt`, the rooms' own outlines),
// and, a little before it is in, the room its forecast enters and stays in: so the Soul walks into the shot.
import { BLOCKED, inRing, type Rooms } from './space-map/space-map.ts';
import { DEG, type Shot, type Space } from './planner/shots.ts';
import { STEP, type Subject, type Vec3 } from './planner/subject.ts';

export const INTERIOR = {
  /** The cut inside is made when the forecast has the Soul in the room in `lead` seconds and still at `stay`. */
  lead: 0.75, stay: 1.25,
  /** The vantage: metres in from each wall at its corner (a fifth of the room's shorter side, between `tight` and
   *  `inset`: a small room needs every step back it has; then `more` again where that has no room), under the
   *  ceiling by `under`, at most `height` over the floor and at least `low`; and no higher than looks down on the
   *  Soul's middle (`aim` over its feet) by `down`, so a small room is filmed from eye level, not from over its head. */
  inset: 0.7, tight: 0.45, more: 0.5, under: 0.35, height: 2.3, low: 1.5, aim: 1.1, down: 20 * DEG,
  /** The camera needs this much room round it on the map, and stands at least `least` from the Soul's place: a room
   *  with no such corner (a pantry, a shed) has no vantage, and is filmed from where the camera already is. */
  room: 0.3, least: 1.8,
  /** The lens widens to at most `fov` degrees, so that a Soul at the door takes about `fill` of the frame's height. */
  fov: 70, fill: 0.3,
  /** While a vantage stands the lens follows the Soul's distance, slowly (C12: a Soul watched through a doorway from
   *  the next room was a tenth of the frame): never tighter than `tight` degrees, at most `zoom` degrees a second. */
  tightFov: 24, zoom: 5,
  /** In a large room the camera stands at most this far from the door. It is set down again in the same room when
   *  the Soul has been more than `away` from it, nearer than `near`, or out of its sight, for `lost` seconds: when the
   *  limiter has a cut, or the vantage has stood for `again` seconds (the limiter's own spacing). A Soul too near is
   *  answered only by a place at least `step` farther from it. */
  far: 8, away: 12, near: 1.4, step: 0.5, lost: 1.5, again: 8,
  /** Seconds a vantage stands before another room's takes over, and seconds the Soul is outside before the camera leaves. */
  gap: 2, out: 0.4,
  /** A room that gave no vantage is tried again after this long. */
  retry: 0.5,
};

/** The room table and its lookup (space-map.ts SpaceMap has both). */
export type RoomMap = { rooms: Rooms; roomAt(x: number, y: number, z: number): number };

/** The vantage of room `i` for a Soul at `at` (its feet: the door it comes in by, or where it stands): a hold. Null
 *  when the room has no usable outline or no corner with room for a camera. */
export function vantage(space: Space, rooms: Rooms, i: number, at: Vec3, fov: number): Shot | null {
  const I = INTERIOR, ring = rooms.rings[i], n = ring ? ring.length / 2 : 0;
  if (n < 3) return null;
  const y0 = rooms.y0[i], most = Math.min(I.height, rooms.y1[i] - y0 - I.under);
  let x0 = Infinity, x1 = -Infinity, z0 = Infinity, z1 = -Infinity;
  for (let k = 0; k < n; k++) { x0 = Math.min(x0, ring[2 * k]); x1 = Math.max(x1, ring[2 * k]); z0 = Math.min(z0, ring[2 * k + 1]); z1 = Math.max(z1, ring[2 * k + 1]); }
  const first = Math.max(I.tight, Math.min(I.inset, 0.2 * Math.min(x1 - x0, z1 - z0)));
  let best: Vec3 | null = null, top = -Infinity;
  for (let k = 0; k < n; k++) {
    const vx = ring[2 * k], vz = ring[2 * k + 1];
    const ax = ring[2 * ((k + n - 1) % n)] - vx, az = ring[2 * ((k + n - 1) % n) + 1] - vz, bx = ring[2 * ((k + 1) % n)] - vx, bz = ring[2 * ((k + 1) % n) + 1] - vz;
    const la = Math.hypot(ax, az), lb = Math.hypot(bx, bz);
    if (la < 1e-6 || lb < 1e-6) continue;
    // into the room along both walls of the corner: `inset` from each where they meet at a right angle
    const ux = ax / la + bx / lb, uz = az / la + bz / lb;
    for (const inset of [first, first + I.more]) {
      let px = vx + ux * inset, pz = vz + uz * inset;
      const d = Math.hypot(px - at[0], pz - at[2]);
      if (d > I.far) { px = at[0] + ((px - at[0]) * I.far) / d; pz = at[2] + ((pz - at[2]) * I.far) / d; }
      if (!inRing(ring, px, pz) || Math.hypot(px - at[0], pz - at[2]) < I.least) continue;
      const y = y0 + Math.max(I.low, Math.min(most, I.aim + Math.tan(I.down) * Math.min(d, I.far)));
      const gap = space.clearance(px, y, pz, 1);
      if (gap < I.room) continue;
      const sees = space.sight(px, y, pz, at[0], at[1] + 1.5, at[2]) !== BLOCKED;
      const score = (sees ? 100 : 0) + Math.min(d, I.far) + Math.min(gap, 0.6);
      if (score > top) { top = score; best = [px, y, pz]; }
      break;
    }
  }
  if (!best) return null;
  const dist = Math.max(1, Math.hypot(best[0] - at[0], best[2] - at[2]));
  const wide = (2 * Math.atan(1.75 / (2 * I.fill * dist))) / DEG;
  return { kind: 'hold', az: 0, frame: 0, dist, height: best[1] - at[1], fov: Math.max(fov, Math.min(I.fov, wide)), anchor: best };
}

/** Says, each frame, which vantage the camera should be at: the same shot object while one stands, another when the
 *  camera is to be set down somewhere new, null when the Soul is out of doors (or its room gives no vantage). */
/** The lens for a Soul `dist` metres from a vantage (degrees): it takes `fill` of the frame's height, between `tightFov` and `fov`. */
export const lensFor = (dist: number) => Math.max(INTERIOR.tightFov, Math.min(INTERIOR.fov, (2 * Math.atan(1.75 / (2 * INTERIOR.fill * Math.max(1, dist)))) / DEG));

export class Interior {
  /** The vantage in hand and its room (kept until the planner says it has left: `left`). */
  held: Shot | null = null;
  room = 0;
  private readonly map: RoomMap;
  private at = -Infinity; private outSince: number | null = null; private lostSince: number | null = null; private tried = -Infinity;
  /** Whether the camera stands at `held` yet (C12: the planner may make it wait its turn at the cut limiter). */
  private used = false;

  constructor(map: RoomMap) { this.map = map; }

  reset(): void { this.held = null; this.room = 0; this.at = this.tried = -Infinity; this.outSince = this.lostSince = null; this.used = false; }
  /** The planner set the camera down at `held`. */
  took(t: number): void { this.used = true; this.at = t; }
  /** The planner took an outdoor shot. */
  left(): void { this.held = null; this.room = 0; this.outSince = this.lostSince = null; }

  /** `fov`: the lens outdoors, degrees. `free`: whether the cut limiter has a cut to give (going in and out do not ask). */
  update(t: number, s: Subject, space: Space, fov: number, free: boolean): Shot | null {
    const I = INTERIOR, m = this.map, c = s.centre, p = s.path;
    if (s.kind === 'ride') return null;
    const now = m.roomAt(c[0], c[1] + 1, c[2]);
    const k1 = Math.round(I.lead / STEP) * 3, k2 = Math.round(I.stay / STEP) * 3;
    const a1 = m.roomAt(p[k1], p[k1 + 1] + 1, p[k1 + 2]), ahead = a1 && s.known >= I.lead && a1 === m.roomAt(p[k2], p[k2 + 1] + 1, p[k2 + 2]) ? a1 : 0;
    const want = ahead || now;
    if (!want) {
      if (!this.held) return null;
      this.outSince ??= t;
      return t - this.outSince < I.out ? this.held : null;
    }
    this.outSince = null;
    if (this.held && want === this.room && !this.used) return this.held;
    if (this.held && want === this.room) {
      // the same room: set down again only when the Soul is far off, too near or out of sight, and a cut is to be had
      const e = this.held.anchor!, flat = Math.hypot(e[0] - c[0], e[2] - c[2]);
      const poor = flat > I.away || flat < I.near || space.sight(e[0], e[1], e[2], c[0], c[1] + 1.5, c[2]) === BLOCKED;
      this.lostSince = poor ? this.lostSince ?? t : null;
      if (this.lostSince !== null && t - this.lostSince >= I.lost && t - this.at >= (free ? I.gap : I.again)) {
        const again = vantage(space, m.rooms, want, [c[0], c[1], c[2]], fov);
        if (again && Math.hypot(again.anchor![0] - e[0], again.anchor![2] - e[2]) > 1 && (flat >= I.near || Math.hypot(again.anchor![0] - c[0], again.anchor![2] - c[2]) >= flat + I.step)) { this.held = again; this.at = t; }
        this.lostSince = null;
      }
      return this.held;
    }
    // another room (or the first): its vantage for the place the Soul comes in by
    if (this.held && this.used && t - this.at < I.gap) return this.held;
    if (t - this.tried < I.retry) return this.held && now === this.room ? this.held : null;
    let door: Vec3 = [c[0], c[1], c[2]];
    if (now !== want) for (let k = 3; k <= k2; k += 3) if (m.roomAt(p[k], p[k + 1] + 1, p[k + 2]) === want) { door = [p[k], p[k + 1], p[k + 2]]; break; }
    const shot = vantage(space, m.rooms, want, door, fov);
    if (!shot) { this.tried = t; return this.held && now === this.room ? this.held : null; }
    this.held = shot; this.room = want; this.at = t; this.lostSince = null; this.used = false;
    return shot;
  }
}
