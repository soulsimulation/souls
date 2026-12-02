// Camera C10 (#5350, tracking #5340 §4.10): a ride as part of the subject. From what the world says of the thing that
// holds the followed body (world-facts.ts `Ride`: known from the tree, with its size from its solids) and the places
// of its course that the stream reader posts (v2-engine/course-samples.ts), this gives the planner:
//
// - what to frame: a thing that travels (a balloon, a boat) or a small ride that stands while its seats turn (a
//   carousel) is framed whole, round the ride's own centre, which moves as its course says; on a large ride that
//   stands (a big wheel, a cable car line) the subject is the rider's cabin, which the camera travels with; and while
//   the ride is at rest (a boat at its pontoon, a carousel before it turns) the subject is its rider, with the ride
//   as the place it is in: the whole ride is the framing for when it travels (`Carried` says which);
// - the ride's future, from its course's places as far as the page holds them;
// - the ride's own bounds, so neither the map nor the drawn scene counts it as a wall (`OwnSpace`, `ownHit`);
// - the camera's clock on a ride (`RideClock`): the world's time as the page plays it.
//
// Plain data: no page, no three.js.
import { DIRS, type ViewRoses } from './space-map/rose.ts';
import { keepPlaces, placeAt, seatKey } from '../v2-engine/course-samples.ts';
import { rotate } from './space-map/inputs.ts';
import { BLOCKED, CLEAR, SOFT } from './space-map/space-map.ts';
import type { Space } from './planner/shots.ts';
import { HORIZON, type SubjectIn, type ThingIn, type Vec3 } from './planner/subject.ts';
import type { Ride } from './world-facts.ts';

/** A ride that stands is framed whole when its solids reach no farther than this from its middle (metres); a larger
 *  one (a big wheel, a cable car line) is filmed cabin by cabin. */
export const WHOLE = 9;
/** A cabin, as a subject: its reach round its rider and its height (metres). */
export const CABIN = { radius: 1.6, height: 2.6 };
/** A rider's standing height (metres): what a ride at rest is framed by. */
const RIDER = 1.75;
/** A drawn ride is wider than its solids (a balloon's envelope over its basket): at least this share of its height. */
const WIDE = 0.4;
const FUTURE_STEP = 0.1;
/** A rider farther than this beyond its ride's own reach is filmed by its cabin (metres). */
const AWAY = 1.5;

/** A vertical cylinder of the ride's own: centre, radius, and the heights it spans. */
export type Own = { x: number; z: number; r: number; y0: number; y1: number };

/** The courses' places the stream has posted, by node id and by seat key: flat `[t µs, x, y, z µm, …]`. */
export class RidePlaces {
  readonly held = new Map<string, number[]>();
  /** Places of a part or a pointer; those more than a minute before the newest are dropped. */
  keep(more: Record<string, number[]> | undefined): void {
    if (!more) return;
    let newest = -Infinity;
    for (const flat of Object.values(more)) if (flat.length >= 4) newest = Math.max(newest, flat[flat.length - 4]);
    keepPlaces(this.held, more, newest - 60_000_000);
  }
  clear(): void { this.held.clear(); }
}

/** The camera's clock on a ride: the world's time as the page plays it, not the frames' own. The page's clock runs
 *  unevenly (it stops at the end of the part it holds when the next one is late, then runs fast to catch up), and what
 *  it draws moves with it: a rider's place is exact in that time. A camera eased in real time kept gliding while its
 *  rider stood, and was caught up again: at a balloon's 6 m/s, half a metre to and fro against the rider about once a
 *  second (the balloon's zigzags on the reel). On this clock the camera stands when the ride does. */
export class RideClock {
  private at: number | null = null;
  /** `world`: the shown moment, seconds; `real`: seconds since the last frame. The step the camera takes on a ride:
   *  the world's, or the frame's own when the world's time was moved (a seek, a tab that was hidden). Call every frame. */
  step(world: number, real: number): number {
    const d = this.at === null ? real : world - this.at;
    this.at = world;
    return d >= 0 && d <= 0.5 ? d : real;
  }
  reset(): void { this.at = null; }
}

/** A ride carries its rider from this speed (m/s), and is at rest again below `REST[0]` for `REST[1]` seconds (a
 *  moored boat rocks; a ride that slows at a turn is still under way). */
const CARRIES = 0.3, REST = [0.15, 1];
/** How fast the ride moves at `now` (world µs), m/s, from its course's places, or its rider's seat's where the ride
 *  stands and its seats go round: over the 0.3 s before and the half second after, as far as the places reach. Null
 *  when the page holds no places of it yet. */
export function rideSpeed(ride: Ride, places: ReadonlyMap<string, number[]>, now: number): number | null {
  const flat = ride.course ? places.get(ride.id) : ride.seat && ride.slot !== null ? places.get(seatKey(ride.id, ride.slot)) : undefined;
  if (!flat || flat.length < 8) return null;
  const a = Math.max(flat[0], Math.min(now - 300_000, flat[flat.length - 4] - 300_000)), b = Math.min(flat[flat.length - 4], Math.max(now + 500_000, a + 300_000));
  if (!(b - a >= 100_000)) return null;
  const p = placeAt(flat, a)!, q = placeAt(flat, b)!;
  return Math.hypot(q[0] - p[0], q[1] - p[1], q[2] - p[2]) / (b - a);
}

/** Whether the ride carries its rider now: by the ride's own speed where the page holds its places (`rideSpeed`: a
 *  Soul walking to its seat on a standing carousel is not carried), else from the rider's own places: the future the
 *  page holds of it, or how far it went since it was last asked. */
export class Carried {
  private ride = ''; private from: Vec3 = [0, 0, 0]; private at = 0; private on = false; private slow: number | null = null;
  /** `t`: world time, seconds; `p`: the rider's feet; `future`: flat `[s, x, y, z, …]` from now, when the page has it;
   *  `known`: the ride's own speed, when it is known. */
  update(ride: string, t: number, p: Vec3, future?: ArrayLike<number>, known: number | null = null): boolean {
    if (ride !== this.ride || t < this.at) { this.ride = ride; this.from = [p[0], p[1], p[2]]; this.at = t; this.on = false; this.slow = null; }
    let speed: number | null = known;
    const n = future?.length ?? 0;
    if (speed !== null) { /* the ride's own word */ }
    else if (future && n >= 4 && future[n - 4] >= 0.2) speed = Math.hypot(future[n - 3] - p[0], future[n - 2] - p[1], future[n - 1] - p[2]) / future[n - 4];
    else if (t - this.at >= 0.2) speed = Math.hypot(p[0] - this.from[0], p[1] - this.from[1], p[2] - this.from[2]) / (t - this.at);
    if (t - this.at >= 0.2) { this.from = [p[0], p[1], p[2]]; this.at = t; }
    if (speed === null) return this.on;
    if (speed >= CARRIES) { this.on = true; this.slow = null; }
    else if (this.on && speed < REST[0]) { this.slow ??= t; if (t - this.slow >= REST[1]) this.on = false; }
    else this.slow = null;
    return this.on;
  }
}

/** `rest`: the ride is at rest and the subject is its rider (a Soul, with `things` as what it uses); `near` is then
 *  the rider's own place on the ride, the only part of the ride a look at the rider may pass through. */
export type RideSubject = Pick<SubjectIn, 'carrier' | 'things' | 'rider'> & { own: Own[]; whole: boolean; rest?: boolean; near?: Own[] };
/** A rider sat in an open car with sides to its shoulders (the page draws one round a seat that moves with its cabin:
 *  a cable car's cabin, a boat's cockpit) shows only the top of its head over the side from eye level. From this far
 *  above, its head and shoulders show. Whether a rider is drawn in a car is the page's to say (`car`). */
export const CAR_DOWN = (30 * Math.PI) / 180;
/** …and at rest (C17: from 30° a moored sailor was a head behind its cockpit's side on the reel, the boat's own sail
 *  beside it; the old camera's view from 50° showed head and shoulders). */
export const CAR_REST = (42 * Math.PI) / 180;

/** The ride part of a subject. `ride`: what holds the followed body; `now`: world time, µs; `at`: the body's feet;
 *  `carried`: whether the ride is carrying it now (`Carried`; a ride at rest is framed for its rider); `car`: whether
 *  the rider is drawn sat in an open car (it is then looked at from above the car's side). */
export function rideSubject(ride: Ride, places: ReadonlyMap<string, number[]>, now: number, at: Vec3, carried = true, car = false): RideSubject {
  const box = ride.box, k = 1 / 1000;
  const radius = box ? Math.hypot(box.hx, box.hz) * k : 1.5, height = box ? Math.max(0.5, (box.y1 - box.y0) * k) : 2, base = box ? box.y0 * k : 0;
  const wide = Math.max(radius, WIDE * height);
  // the box's middle from the ride's own origin, in the world
  const mid = ride.pose && box ? rotate(ride.pose.q, [box.cx * k, 0, box.cz * k]) : [0, 0, 0];
  const home: Own | null = ride.pose ? { x: ride.pose.p[0] + mid[0], z: ride.pose.p[2] + mid[2], r: wide, y0: ride.pose.p[1] + base, y1: ride.pose.p[1] + base + height } : null;
  const own: Own[] = home ? [home] : [];
  const course = ride.course ? places.get(ride.id) : undefined, frame = ride.frame;
  if (course && frame && course.length >= 4) {
    // it travels: its centre is where its course has it, and its future is its course as far as the page holds it
    const where = (t: number): Vec3 => { const c = placeAt(course, t)!, r = rotate(frame.q, [c[0] / 1e6, c[1] / 1e6, c[2] / 1e6]); return [frame.p[0] + r[0] + mid[0], frame.p[1] + r[1] + base, frame.p[2] + r[2] + mid[2]]; };
    const p = where(now), future: number[] = [], last = course[course.length - 4];
    for (let s = FUTURE_STEP; s <= HORIZON + 1e-9 && now + s * 1e6 <= last; s += FUTURE_STEP) future.push(s, ...where(now + s * 1e6));
    own.push({ x: p[0], z: p[2], r: wide, y0: p[1], y1: p[1] + height });
    if (!carried) return rider(ride, at, own, car);
    return { carrier: { p, future }, things: [{ id: ride.id, p, radius, height }], own, whole: true };
  }
  if (ride.course) {
    // its places have not come yet: it is where its rider is
    own.push({ x: at[0], z: at[2], r: wide, y0: at[1] - 1, y1: at[1] + height });
    if (!carried) return rider(ride, at, own, car);
    return { things: [{ id: ride.id, p: at, radius: Math.min(radius, 8), height }], own, whole: false };
  }
  if (!carried) return rider(ride, at, own, car);
  // (C12: only while the rider is on it: a cable car's cabin is a child of its station, which is small, and stood 60 m
  // from it on the reel, so the camera framed the empty station with the Soul behind it)
  if (home && radius <= WHOLE && Math.hypot(at[0] - home.x, at[2] - home.z) <= radius + AWAY) return { carrier: { p: [home.x, home.y0, home.z] }, things: [{ id: ride.id, p: [home.x, home.y0, home.z], radius, height }], own, whole: true };
  const cabin: ThingIn = { id: ride.slot === null ? ride.id : seatKey(ride.id, ride.slot), p: at, radius: CABIN.radius, height: CABIN.height };
  return { things: [cabin], own, whole: false, ...(car ? { rider: { down: CAR_DOWN } } : {}) };
}

/** A ride at rest: its rider is the subject, framed as a Soul is (near enough to read, from a side that shows it),
 *  and the ride is what it uses: the rider's own place on it, no taller than the rider, so the ride's size sets no
 *  distance. The map still counts none of the ride as a wall (`own`), but the drawn scene must show the rider: only
 *  what is at the rider's own place (`near`) may stand in the line, so a view through the boat's own sail is no view. */
function rider(ride: Ride, at: Vec3, own: Own[], car: boolean): RideSubject {
  const place: ThingIn = { id: ride.slot === null ? ride.id : seatKey(ride.id, ride.slot), p: at, radius: CABIN.radius, height: RIDER };
  return { things: [place], own, near: [{ x: at[0], z: at[2], r: CABIN.radius, y0: at[1] - 1, y1: at[1] + CABIN.height }], whole: false, rest: true, rider: { down: car ? CAR_REST : 0 } };
}

/** Whether point (x, y, z) is inside one of the ride's own bounds, grown by `pad`. */
export function ownHit(own: readonly Own[], x: number, y: number, z: number, pad = 0.5): boolean {
  for (const o of own) if (y >= o.y0 - pad && y <= o.y1 + pad && Math.hypot(x - o.x, z - o.z) <= o.r + pad) return true;
  return false;
}

/** Whether the drawn scene shows the point `b` from `a`, for a subject on a ride. `reach` gives the distance to the
 *  first thing drawn on the line (Infinity: nothing). What is met inside `through` never hides. Of the rest of the
 *  ride (`own`, when `through` is only the rider's place) what is wide hides, a sail or a wall, and what is thin does
 *  not: a pole or a rope stands in one line and not in the one a hand's breadth beside it. (On the reel a camera that
 *  counted a carousel's poles as cover crept round its rider, a step every few seconds, and found another pole.) */
export function rideSight(reach: (a: Vec3, b: Vec3) => number, own: readonly Own[], through: readonly Own[], a: Vec3, b: Vec3): boolean {
  const met = (a: Vec3, b: Vec3): Vec3 | null => { const d = reach(a, b); if (d === Infinity) return null; const u = d / (Math.hypot(b[0] - a[0], b[1] - a[1], b[2] - a[2]) || 1); return [a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u, a[2] + (b[2] - a[2]) * u]; };
  const p = met(a, b);
  if (!p || ownHit(through, p[0], p[1], p[2])) return true;
  if (through === own || !ownHit(own, p[0], p[1], p[2])) return false;
  const dx = b[0] - a[0], dz = b[2] - a[2], l = Math.hypot(dx, dz) || 1, ox = (-dz / l) * THIN, oz = (dx / l) * THIN;
  const q = met([a[0] + ox, a[1], a[2] + oz], [b[0] + ox, b[1], b[2] + oz]);
  return !q || ownHit(through, q[0], q[1], q[2]);
}
const THIN = 0.3;

/** The space map with the ride's own solids taken out (§4.10: the ride is never a wall): a sight line is tested only
 *  outside the ride's bounds, and a point whose nearest solid may be the ride's own is free. Set `own` each frame. */
const FAR = [140, 200, 280, 380, 500];
export class OwnSpace implements Space {
  own: readonly Own[] = [];
  private readonly space: Space;
  /** The view rose (C15), when the page has one: the background of a shot and the room beside a path. */
  private readonly roses: ViewRoses | null;
  constructor(space: Space, roses: ViewRoses | null = null) { this.space = space; this.roses = roses; }
  backdrop(x: number, z: number, bearing: number, out: number[]): boolean {
    const r = this.roses;
    if (!r) return false;
    // the rose's directions go clockwise from north (-z); a bearing is atan2(z, x)
    const h = r.rose(x, z), d = ((Math.round(Math.atan2(Math.cos(bearing), -Math.sin(bearing)) / ((2 * Math.PI) / DIRS)) % DIRS) + DIRS) % DIRS;
    out[0] = r.back(h, d); out[1] = r.deep(h, d); out[2] = Math.max(r.sky(h, d), this.farSky(x, z, d));
    return true;
  }
  /** The skyline past the rose's reach (it marches 100 m): the ground's own rise at FAR metres behind the subject,
   *  degrees above level, for each of the rose's directions, kept for the cell the subject stands in. Hills and
   *  mountains half a kilometre off are what closes the sky in an open world. */
  private far = new Float32Array(DIRS); private farAt = '';
  private farSky(x: number, z: number, d: number): number {
    const key = `${Math.floor(x / 2)} ${Math.floor(z / 2)}`;
    if (key !== this.farAt) {
      this.farAt = key;
      const eye = this.space.groundAt(x, z) + 1.6;
      for (let k = 0; k < DIRS; k++) {
        // behind the subject, seen from direction k, is direction k + 8
        const a = ((k + DIRS / 2) * 2 * Math.PI) / DIRS, dx = Math.sin(a), dz = -Math.cos(a);
        let top = 0;
        for (const far of FAR) top = Math.max(top, Math.atan2(this.space.groundAt(x + dx * far, z + dz * far) - eye, far));
        this.far[k] = (top * 180) / Math.PI;
      }
    }
    return this.far[d];
  }
  trackRoom(path: ArrayLike<number>, side: 'left' | 'right', distance: number): number { return this.roses ? this.roses.trackRoom(path, side, distance) : Infinity; }
  groundAt(x: number, z: number): number { return this.space.groundAt(x, z); }
  roomAt(x: number, y: number, z: number): number { return this.space.roomAt(x, y, z); }
  clearance(x: number, y: number, z: number, most = 8): number {
    const c = this.space.clearance(x, y, z, most);
    if (c >= most) return c;
    for (const o of this.own) if (Math.hypot(x - o.x, z - o.z) <= o.r + c + 0.75) return most;
    return c;
  }
  sight(ax: number, ay: number, az: number, bx: number, by: number, bz: number): number {
    const whole = this.space.sight(ax, ay, az, bx, by, bz);
    if (whole === CLEAR || !this.own.length) return whole;
    // the stretches of the line outside every bound of the ride (as shares of its length)
    let spans: [number, number][] = [[0, 1]];
    const dx = bx - ax, dz = bz - az, len2 = dx * dx + dz * dz;
    for (const o of this.own) {
      const r = o.r + 0.75, fx = ax - o.x, fz = az - o.z;
      let t0: number, t1: number;
      if (len2 < 1e-9) { if (fx * fx + fz * fz > r * r) continue; t0 = 0; t1 = 1; }
      else {
        const b = (fx * dx + fz * dz) / len2, c = (fx * fx + fz * fz - r * r) / len2, d = b * b - c;
        if (d <= 0) continue;
        t0 = -b - Math.sqrt(d); t1 = -b + Math.sqrt(d);
      }
      spans = spans.flatMap(([u, v]): [number, number][] => t1 <= u || t0 >= v ? [[u, v]] : [[u, Math.min(v, t0)], [Math.max(u, t1), v]]).filter(([u, v]) => v - u > 1e-3);
    }
    let worst = CLEAR;
    for (const [u, v] of spans) {
      const s = this.space.sight(ax + dx * u, ay + (by - ay) * u, az + dz * u, ax + dx * v, ay + (by - ay) * v, az + dz * v);
      if (s === BLOCKED) return BLOCKED;
      if (s === SOFT) worst = SOFT;
    }
    return worst;
  }
}
