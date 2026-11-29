// Camera C10 (#5350, tracking #5340 §4.10): a ride as part of the subject. From what the world says of the thing that
// holds the followed body (world-facts.ts `Ride`: known from the tree, with its size from its solids) and the places
// of its course that the stream reader posts (v2-engine/course-samples.ts), this gives the planner:
//
// - what to frame: a thing that travels (a balloon, a boat) or a small ride that stands while its seats turn (a
//   carousel) is framed whole, round the ride's own centre, which moves as its course says; on a large ride that
//   stands (a big wheel, a cable car line) the subject is the rider's cabin, which the camera travels with;
// - the ride's future, from its course's places as far as the page holds them;
// - the ride's own bounds, so neither the map nor the drawn scene counts it as a wall (`OwnSpace`, `ownHit`).
//
// Plain data: no page, no three.js.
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

export type RideSubject = Pick<SubjectIn, 'carrier' | 'things'> & { own: Own[]; whole: boolean };

/** The ride part of a subject. `ride`: what holds the followed body; `now`: world time, µs; `at`: the body's feet. */
export function rideSubject(ride: Ride, places: ReadonlyMap<string, number[]>, now: number, at: Vec3): RideSubject {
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
    return { carrier: { p, future }, things: [{ id: ride.id, p, radius, height }], own, whole: true };
  }
  if (ride.course) {
    // its places have not come yet: it is where its rider is
    own.push({ x: at[0], z: at[2], r: wide, y0: at[1] - 1, y1: at[1] + height });
    return { things: [{ id: ride.id, p: at, radius: Math.min(radius, 8), height }], own, whole: false };
  }
  // (C12: only while the rider is on it: a cable car's cabin is a child of its station, which is small, and stood 60 m
  // from it on the reel, so the camera framed the empty station with the Soul behind it)
  if (home && radius <= WHOLE && Math.hypot(at[0] - home.x, at[2] - home.z) <= radius + AWAY) return { carrier: { p: [home.x, home.y0, home.z] }, things: [{ id: ride.id, p: [home.x, home.y0, home.z], radius, height }], own, whole: true };
  const cabin: ThingIn = { id: ride.slot === null ? ride.id : seatKey(ride.id, ride.slot), p: at, radius: CABIN.radius, height: CABIN.height };
  return { things: [cabin], own, whole: false };
}

/** Whether point (x, y, z) is inside one of the ride's own bounds, grown by `pad`. */
export function ownHit(own: readonly Own[], x: number, y: number, z: number, pad = 0.5): boolean {
  for (const o of own) if (y >= o.y0 - pad && y <= o.y1 + pad && Math.hypot(x - o.x, z - o.z) <= o.r + pad) return true;
  return false;
}

/** The space map with the ride's own solids taken out (§4.10: the ride is never a wall): a sight line is tested only
 *  outside the ride's bounds, and a point whose nearest solid may be the ride's own is free. Set `own` each frame. */
export class OwnSpace implements Space {
  own: readonly Own[] = [];
  private readonly space: Space;
  constructor(space: Space) { this.space = space; }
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
