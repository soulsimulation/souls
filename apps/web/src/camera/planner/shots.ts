// Camera C08 (#5348, tracking #5340 §4.4, §4.5, §4.8): shots, their candidates and their scores. Plain data and
// arithmetic over a `Space` (the space map's queries): no page, no three.js, no clock.
//
// A shot is defined in the subject's own frame (§4.8): a direction relative to the subject's front (`az`: 0 in front
// of it, ±90° beside it, 180° behind), a distance, a height over the subject's ground and a lens. `frame` is the
// front the shot was committed in: its line of travel, held for the life of the shot, so `frame + az` is the world
// bearing from the subject to the camera. A travelling shot (track, lead, trail) rides with the subject at that
// bearing: the camera only translates, like a dolly. A hold stands at `anchor` and turns to keep the subject in frame.
// Changing `az` or `dist` of a running shot (a viewer's orbit or zoom, #5389) is a change of these numbers and
// nothing else.
import { CLEAR, SOFT } from '../space-map/space-map.ts';
import { HORIZON, STEP, type Subject, type SubjectKind, type Vec3 } from './subject.ts';

/** The space map's queries the planner uses (space-map.ts SpaceMap has them; a tool may give its own). */
export type Space = {
  sight(ax: number, ay: number, az: number, bx: number, by: number, bz: number): number;
  clearance(x: number, y: number, z: number, most?: number): number;
  groundAt(x: number, z: number): number;
  roomAt(x: number, y: number, z: number): number;
};

export type ShotKind = 'hold' | 'track' | 'lead' | 'trail';
export type Shot = {
  kind: ShotKind;
  /** Direction from the subject to the camera, relative to `frame` (radians; 0 is in front of the subject). */
  az: number;
  /** The subject's front when the shot was committed (radians, atan2(z, x)). */
  frame: number;
  /** Metres from the subject's centre, in the ground plane. */
  dist: number;
  /** Camera height over the subject's ground (metres). */
  height: number;
  /** Vertical field of view, degrees. */
  fov: number;
  /** A hold's camera position; null for a travelling shot. */
  anchor: Vec3 | null;
};

export const DEG = Math.PI / 180;
/** The eye-level band (§4.4): camera height over the subject's ground, and the most it looks down. */
export const BAND = { low: 1.4, high: 3, down: 20 * DEG };
/** The camera keeps this far from anything solid, and this far over the ground under it. */
export const ROOM = 0.45, OVER_GROUND = 0.5;
/** The orbit controls the camera hands back to keep it this far above level (their polar limit, 0.48π): shots stay
 *  above it so a viewer's first touch moves nothing. */
const MIN_RISE = Math.cos(0.48 * Math.PI) + 0.01;
export const wrap = (a: number) => Math.atan2(Math.sin(a), Math.cos(a));

/** Preferences by kind of subject (§10: preferences, not rules). `az`: the best angle off the front; `down`: the
 *  best look down; `fill`: the share of the frame's height the subject best takes. */
export type Prefs = { az: number; down: number; fill: number };
export const PREFS: Record<SubjectKind, Prefs> = {
  soul: { az: 40 * DEG, down: 6 * DEG, fill: 0.36 },
  // (C12: 0.3 put a carry crew 12 m off, its Souls a tenth of the frame's height)
  group: { az: 30 * DEG, down: 10 * DEG, fill: 0.44 },
  // C10: a ride is seen from its side, a little from above so the ground under it is in the picture, and whole
  // (C12: fill 0.55 stood 15 m from a sailboat, its sailor a tenth of the frame; 0.7 is 12 m)
  ride: { az: 70 * DEG, down: 12 * DEG, fill: 0.7 },
};
/** The ride profile (C10, §4.10, §10): the eye-level band does not apply. A ride's shots stand level with its middle
 *  or above it, looking down by one of `downs`; at one of `fills` times the preferred share of the frame. */
export const RIDE = { downs: [5 * DEG, 12 * DEG, 19 * DEG], fills: [1.2, 1, 0.8] };
/** A rider that shows only from above (`Subject.rider.down`): the second of its two camera heights looks down this much
 *  more, and a shot that looks down this much less than `down` does not show it. */
const INTO = 8 * DEG, UNDER = 5 * DEG;
/** A ride that stands has left a standing camera's shot once it is this far from where it stood (metres). */
const LEFT = 0.75;

/** The point of the subject the camera looks at: over its centre, a little above half its height. */
export const aimHeight = (s: Pick<Subject, 'height' | 'aim'>) => s.aim ?? 0.62 * Math.min(s.height, 2.6);
/** What the frame must hold, metres: the subject's height, or its width when that is the tighter fit. */
/** One Soul with a thing in use is framed for the Soul: the thing (a bench) counts for this much of the width at most
 *  (C12: a Soul on a bench was filmed from 24 to 37 m in an upright frame, a twentieth of its height). */
const SOLO_WIDE = 0.7;
const sizeOf = (s: Subject, aspect: number) => Math.max(s.height, (2 * (s.kind === 'soul' ? Math.min(s.radius, SOLO_WIDE) : s.radius)) / Math.max(0.4, aspect) + 0.6);
/** In an upright frame the subject takes this much more of the part that shows (C12: under a phone's Soul card the
 *  part that shows is short, and a lead stood 10 to 15 m off). */
const UPRIGHT = 1.25;
/** The distance at which the subject takes `fill` of the frame's height. */
export const distanceFor = (s: Subject, fill: number, fov: number, aspect: number) => sizeOf(s, aspect) / (2 * Math.tan((fov * DEG) / 2) * fill);

export function kindOf(az: number, moving: boolean): ShotKind {
  if (!moving) return 'hold';
  const a = Math.abs(wrap(az));
  return a <= 35 * DEG ? 'lead' : a >= 135 * DEG ? 'trail' : 'track';
}

/** Where a shot's camera stands for a subject centre (x, ground, z): the world bearing `frame + az` at `dist`. */
export function eyeOf(shot: Shot, cx: number, ground: number, cz: number, out: Vec3): Vec3 {
  if (shot.anchor) { out[0] = shot.anchor[0]; out[1] = shot.anchor[1]; out[2] = shot.anchor[2]; return out; }
  const b = shot.frame + shot.az;
  out[0] = cx + Math.cos(b) * shot.dist; out[1] = ground + shot.height; out[2] = cz + Math.sin(b) * shot.dist;
  return out;
}

const BEARINGS = 24, FILLS = [1.35, 0.9, 0.6], HEIGHTS = [1.5, 2.1, 2.8];
/** Holds a walking subject may walk past: placed round where it will be in this many seconds. */
const HOLD_AHEAD = 2, HOLD_BEARINGS = 8;

/** The candidates at a decision: 24 directions × 3 distances × 3 heights round the subject (216), in the eye-level
 *  band, as travelling shots for a moving subject and holds for a still one; and for a moving subject 24 more holds
 *  ahead of it, to walk past. */
export function candidates(s: Subject, fov: number, aspect: number): Shot[] {
  const out: Shot[] = [], pref = PREFS[s.kind], aim = aimHeight(s), [cx, cy, cz] = s.centre;
  const ride = s.kind === 'ride';
  // a ride is framed from outside it: never nearer than its own reach
  // (a rider on a ride at rest is framed to be read: on the reel the widest framing stood 11 m from a moored boat,
  // its sailor a seventh of the frame's height in a cockpit, the next boat larger in the picture)
  const dists = (ride ? RIDE.fills : s.rider ? FILLS.slice(0, 2) : FILLS).map((f) => Math.max(2.4, ride ? s.shell + 2 * ROOM : 0, distanceFor(s, pref.fill * f * (aspect < 1 && !ride ? UPRIGHT : 1), fov, aspect)));
  // (and a rider sat in an open car is looked at over the car's side: from `rider.down` above it, and a little more)
  const into = s.rider?.down ? [s.rider.down, s.rider.down + INTO] : null;
  const heights = (d: number) => into ? into.map((a) => aim + Math.tan(a) * d) : ride ? RIDE.downs.map((a) => aim + Math.max(MIN_RISE, Math.tan(a)) * d) : HEIGHTS.map((h) => Math.min(Math.max(h, aim + MIN_RISE * d), BAND.high, aim + Math.tan(BAND.down) * d)).filter((h, i, a) => h >= BAND.low && a.indexOf(h) === i);
  for (let i = 0; i < BEARINGS; i++) {
    const az = wrap((i * 2 * Math.PI) / BEARINGS);
    for (const dist of dists) for (const height of heights(dist)) {
      const shot: Shot = { kind: kindOf(az, s.moving), az, frame: s.front, dist, height, fov, anchor: null };
      if (!s.moving) shot.anchor = eyeOf(shot, cx, cy, cz, [0, 0, 0]);
      out.push(shot);
    }
  }
  if (s.moving) {
    const k = Math.round(HOLD_AHEAD / STEP) * 3, ax = s.path[k], az0 = s.path[k + 2];
    for (let i = 0; i < HOLD_BEARINGS; i++) {
      const az = wrap(((i + 0.5) * 2 * Math.PI) / HOLD_BEARINGS);
      for (const dist of dists) {
        const height = heights(dist)[0];
        if (height === undefined) continue;
        const shot: Shot = { kind: 'hold', az, frame: s.front, dist, height, fov, anchor: null };
        shot.anchor = eyeOf(shot, ax, cy, az0, [0, 0, 0]);
        out.push(shot);
      }
    }
  }
  return out;
}

/** The forecast times a shot is tested at (seconds from now) and how much each counts. */
const TIMES = [0, 0.5, 1, 1.5, 2.5, 4], COUNTS = [3, 2, 2, 1.5, 1, 0.5], COUNT_SUM = COUNTS.reduce((a, b) => a + b, 0);
/** A hold keeps a subject between these multiples of its distance, and looks down no more than BAND.down + this. */
const HOLD_RANGE = [0.45, 2.6], HOLD_DOWN = 8 * DEG;

/** `lasts` of a shot that does not fail anywhere in the forecast. */
export const NEVER = HORIZON + 1;

export type Verdict = {
  /** Meets the hard requirements now: stands in free space and sees the subject. */
  ok: boolean;
  /** 0 to 1; higher is better. `quality` leaves out how near the shot is to the view in hand. */
  score: number;
  quality: number;
  /** How well it sees the subject now (0 hidden … 1 head and body). */
  now: number;
  /** Seconds until it first fails along the forecast (NEVER when it does not). */
  lasts: number;
  /** Seconds until it first sees the subject again when it does not now (Infinity: not in the forecast). */
  clears: number;
  parts: { seen: number; lasts: number; free: number; near: number; pref: number };
};
export const WEIGHTS = { seen: 3, lasts: 3, free: 1, near: 2.5, pref: 2 };

/** Places the drawn scene contradicted the map about (planner.ts): a camera within `r` of one sees nothing there. */
export type Distrust = { x: number; y: number; z: number; r: number; until: number };

const eye: Vec3 = [0, 0, 0];

/** Score a shot for a subject (§4.5 at stage 1: visible over the forecast, free space, how long it stays valid,
 *  closeness to the view in hand, and the subject kind's preferences). `from`: where the camera is now, or null.
 *  Without `whole`, a shot that fails now is given up at once (its score is not worked out). */
export function judge(space: Space, s: Subject, shot: Shot, from: Vec3 | null, t = 0, distrust: readonly Distrust[] = [], whole = true): Verdict {
  const aim = aimHeight(s), head = Math.min(s.height, 2.6) * 0.9, pref = PREFS[s.kind], ride = s.kind === 'ride', into = s.rider?.down ?? 0;
  let seen = 0, free = 3, lasts = NEVER, clears = Infinity, now = 0, okNow = true, failed = false;
  const room = space.roomAt(s.centre[0], s.centre[1] + 1, s.centre[2]);
  for (let i = 0; i < TIMES.length; i++) {
    const at = TIMES[i], k = Math.round(at / STEP) * 3, cx = s.path[k], cz = s.path[k + 2], cy = i === 0 ? s.centre[1] : s.path[k + 1];
    eyeOf(shot, cx, cy, cz, eye);
    let good = true, v = 0;
    const flat = Math.hypot(eye[0] - cx, eye[2] - cz);
    // free space: over the ground, clear of solids, not in another room than the subject's
    const ground = space.groundAt(eye[0], eye[2]);
    if (eye[1] < ground + OVER_GROUND) { if (shot.anchor || (!ride && ground + OVER_GROUND - cy > BAND.high + 0.5)) good = false; else eye[1] = ground + OVER_GROUND; }
    // a ride is filmed from outside itself; and a camera that stands is for a ride that stands: once the ride has
    // left, the shot is over, so the travelling shot takes over as it leaves and not after it has drawn away
    if (ride && (flat < s.shell + ROOM || (shot.anchor && Math.hypot(cx - s.path[0], s.path[k + 1] - s.path[1], cz - s.path[2]) > LEFT))) good = false;
    const gap = good ? space.clearance(eye[0], eye[1], eye[2], i === 0 ? 1.5 : 0.5) : 0;
    if (gap < ROOM) good = false;
    // never inside a room the subject is not in (from outside, a doorway may still give a view in: §4.9)
    if (i === 0 && good) { const r = space.roomAt(eye[0], eye[1], eye[2]); if (r !== 0 && r !== room) good = false; }
    if (shot.anchor && (flat < HOLD_RANGE[0] * shot.dist || flat > HOLD_RANGE[1] * shot.dist || Math.atan2(eye[1] - cy - aim, flat) > (into ? into + INTO : BAND.down) + HOLD_DOWN)) good = false;
    // a rider sat in an open car: from lower than this the car's side is all there is to see
    if (into && Math.atan2(eye[1] - cy - aim, flat) < into - UNDER) good = false;
    if (good) {
      for (const d of distrust) if (d.until > t && Math.hypot(eye[0] - d.x, eye[1] - d.y, eye[2] - d.z) < d.r) good = false;
    }
    if (good) {
      // sight to the head and to the body, stopping short of the subject's own shell (the thing it uses is no wall)
      const u = flat > 1e-6 ? Math.min(0.9, s.shell / flat) : 0, tx = cx + (eye[0] - cx) * u, tz = cz + (eye[2] - cz) * u;
      const h = space.sight(eye[0], eye[1], eye[2], tx, cy + head, tz), b = space.sight(eye[0], eye[1], eye[2], tx, cy + aim * 0.8, tz);
      v = 0.6 * (h === CLEAR ? 1 : h === SOFT ? 0.5 : 0) + 0.4 * (b === CLEAR ? 1 : b === SOFT ? 0.5 : 0);
      if (i === 0) free = gap;
    }
    if (i === 0) { now = v; okNow = good && v >= 0.5; }
    if (i === 0 && !okNow && !whole) return { ok: false, score: 0, quality: 0, now, lasts: 0, clears: Infinity, parts: { seen: 0, lasts: 0, free: 0, near: 0, pref: 0 } };
    else if (!okNow && v >= 0.5 && good && clears === Infinity) clears = at;
    if ((!good || v < 0.5) && !failed) { failed = true; lasts = at; }
    seen += COUNTS[i] * v;
  }
  seen /= COUNT_SUM;
  // preferences (the terms of shot-score.ts, on plain numbers): the face, the look down, the size in frame, and
  // movement that fits the subject (§4.5): a travelling shot for a traveller, stillness for a still one
  eyeOf(shot, s.centre[0], s.centre[1], s.centre[2], eye);
  const dx = eye[0] - s.centre[0], dz = eye[2] - s.centre[2], flat = Math.hypot(dx, dz) || 1e-6;
  const off = Math.abs(wrap(Math.atan2(dz, dx) - s.front)), cos = Math.cos(off);
  // a ride has no face: its side is as good from ahead as from behind, so only the angle off its line of travel counts
  const side = off > 90 * DEG ? 180 * DEG - off : off;
  const face = ride ? 1 - Math.min(1, Math.abs(side - pref.az) / (90 * DEG))
    : Math.max((1 + cos) / 2, 0.8 * Math.sqrt(Math.max(0, 1 - cos * cos))) * (1 - 0.25 * Math.min(1, Math.abs(off - pref.az) / (90 * DEG)));
  const down = Math.atan2(eye[1] - s.centre[1] - aim, flat), level = 1 - Math.min(1, Math.abs(down - (into || pref.down)) / (20 * DEG));
  const fill = sizeOf(s, 1.6) / (2 * Math.hypot(flat, eye[1] - s.centre[1] - aim) * Math.tan((shot.fov * DEG) / 2));
  const size = 1 - Math.min(1, Math.abs(fill - pref.fill) / pref.fill);
  const fits = s.moving ? (shot.anchor ? 0.35 : 1) : shot.anchor ? 1 : 0.5;
  const prefScore = ride ? 0.4 * face + 0.25 * level + 0.2 * size + 0.15 * fits : 0.5 * face + 0.15 * level + 0.15 * size + 0.2 * fits;
  const near = from ? 1 - Math.min(1, Math.hypot(eye[0] - from[0], eye[1] - from[1], eye[2] - from[2]) / (2.5 * shot.dist)) : 0.5;
  const parts = { seen, lasts: lasts / NEVER, free: Math.min(1, Math.max(0, free) / 1.5), near, pref: prefScore };
  const w = WEIGHTS, sum = w.seen + w.lasts + w.free + w.pref;
  const quality = (w.seen * parts.seen + w.lasts * parts.lasts + w.free * parts.free + w.pref * parts.pref) / sum;
  return { ok: okNow, score: (quality * sum + w.near * near) / (sum + w.near), quality, now, lasts, clears, parts };
}
