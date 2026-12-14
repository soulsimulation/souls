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
//
// C15 (#5355) adds the composition: the preference's terms and their weights per kind of subject (`PROFILES`), the
// close shot, the high wide and the big-sky wide as candidates the planner offers at their moments (`Scene`), and a
// shot's own slow move (`over`: an arc, a push). A camera may sit under soft cover (a canopy): the rose's room for a
// camera ends there, but the rose only scores the background here; where a camera may stand is `clearance` and `sight`.
import { CLEAR, SOFT } from '../space-map/space-map.ts';
import { HORIZON, STEP, type Subject, type SubjectKind, type Vec3 } from './subject.ts';

/** The space map's queries the planner uses (space-map.ts SpaceMap has them; a tool may give its own). */
export type Space = {
  sight(ax: number, ay: number, az: number, bx: number, by: number, bz: number): number;
  clearance(x: number, y: number, z: number, most?: number): number;
  groundAt(x: number, z: number): number;
  roomAt(x: number, y: number, z: number): number;
  /** C15, optional (the view rose, space-map/rose.ts): for a subject standing at (x, z) seen from `bearing` (the
   *  direction from it to the camera, atan2(z, x)), into `out`: metres a camera can sit back that way, metres of
   *  background behind the subject, and the skyline behind it in degrees above level. False when it cannot say. */
  backdrop?(x: number, z: number, bearing: number, out: number[]): boolean;
  /** …and metres of `path` (flat x, y, z …) a camera `distance` off to that side can travel alongside. */
  trackRoom?(path: ArrayLike<number>, side: 'left' | 'right', distance: number): number;
};

/** `close`: a near shot of a still subject from in front, at a beat (C15, the owner's close-ups). `wide`: a high wide
 *  chosen on purpose, to open on a subject (§4.4, §10). Both stand, like a hold. */
export type ShotKind = 'hold' | 'track' | 'lead' | 'trail' | 'close' | 'wide';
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
  /** C15: the camera goes to this shot by a slow move of its own, this many seconds long (an arc round a still
   *  subject, a push in or out, at a beat), where the way is clear. Unset: an ordinary blend or cut. */
  over?: number;
  move?: 'arc' | 'push';
  /** Where the subject sits in the part of the frame that shows, in its half heights from the middle (negative: low
   *  in the frame, under a big sky, which puts the horizon off-centre). Unset: the middle. */
  drop?: number;
  /** A high view chosen on purpose (the scorecard's `high`). */
  high?: boolean;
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
  // (C15: 0.36 left the Soul "rather small" in most of Gate A's blind notes)
  soul: { az: 40 * DEG, down: 6 * DEG, fill: 0.42 },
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

/** C15. The close shot (the owner at Gate A: "close-ups, sometimes"): a still subject fills `fill` of the part of the
 *  frame that shows (the whole body stays in it: the scorecard's size band ends at 0.8), from `azs` off the way it
 *  faces (three-quarter front, or head-on where the sides are walled; with company from a little wider, past the
 *  partner's shoulder), never nearer than `least`.
 *  It is steady or it is not taken: the camera stands with `room` clear round it, and sees head and body with nothing
 *  in the line, soft cover included, now and through the forecast. */
export const CLOSE = { fill: 0.68, least: 2.2, azs: [0, 20 * DEG, 35 * DEG, 50 * DEG], pair: [35 * DEG, 50 * DEG, 65 * DEG], heights: [1.45, 1.8], room: 0.9, range: [0.6, 1.5] };
/** The high wide (§4.4): `fill` of the frame, looking down `down`, between `near` and `far` metres off. */
export const WIDE = { fill: 0.15, down: 21 * DEG, near: 9, far: 22, bearings: 8 };
/** C19, a scene (`Scene.scene`): its high wide fills `wideFill` of the frame, as far as `wideFar` metres off; a scene
 *  whose radius is over `big` metres (a court) is big: it opens on the high wide and stays on it. */
export const SCENE = { wideFill: 0.22, wideFar: 30, big: 6 };
/** The big-sky wide (the issue: "empty worlds use their freedom: big skies, horizon off-centre"): far and low, the
 *  subject low in the frame so the horizon sits near the lower third. Offered where the rose shows an open skyline
 *  (`sky` degrees at most) and a deep background (`deep` metres at least). */
export const VISTA = { fill: 0.21, height: 1.5, drop: -0.42, sky: 6, deep: 40, bearings: 12 };
/** A known destination (the reserved thing, a ride) is shown from behind once it is this near, and ahead within `cone`. */
// (C17: 10 m, 8 before: the arc round a walker is slower now, and from 8 m the camera came behind as the Soul arrived)
export const GOAL = { near: 10, cone: 35 * DEG };

/** What the planner knows at a decision beyond the subject (C15): what scores the terms that are not the subject's own. */
export type Scene = {
  /** Toward the sun, a unit vector; null or unset at night or when it is not known. */
  sun?: Vec3 | null;
  /** Which of the special shots are offered now: the close shot (a beat, and none for a while), the high wide (an
   *  opening), the big-sky wide. */
  close?: boolean; wide?: boolean; vista?: boolean;
  /** Seconds since the latest beat that began something (Infinity: none). */
  beat?: number;
  /** The running shot's type and the one before it (`typeOf`), for variety. */
  recent?: readonly string[];
  /** The side of the line of action the camera is on now: -1, 1, or 0 (on it, or there is none). */
  side?: number;
  /** The seeded favourite side (1 or -1): breaks a tie between mirror shots the same way every time for a seed. */
  favour?: number;
  /** The subject is walking up to a destination the world named (`arriving`), and has not been for long: the
   *  planner's word, since only it knows for how long. */
  arriving?: boolean;
  /** Metres of the path ahead with room for a camera beside it, left and right, and the path's length. */
  room?: { left: number; right: number; length: number } | null;
  /** C19: the subject is a group filmed as a scene (`SubjectIn.scene`): its own profile and high wide. */
  scene?: boolean;
  /** #5389: the viewer's hand in Follow: the bearing round the subject it chose (relative to the subject's front,
   *  radians) and the distance (metres). A shot near both is ranked highest (`HAND`). */
  hand?: { az: number; dist: number } | null;
};
const PLAIN: Scene = {};

/** The side of an undirected line (radians) a bearing is on: -1, 1, or 0 within 20° of the line. */
export function sideOf(line: number | null, bearing: number): number {
  if (line === null) return 0;
  const axis = ((line % Math.PI) + Math.PI) % Math.PI, v = Math.sin(bearing - axis);
  return Math.abs(v) < Math.sin(20 * DEG) ? 0 : Math.sign(v);
}
/** C19: the side of a line that turns (a scene's), against the way along it `ref` it was first read: `sideOf` reads
 *  the line modulo 180°, so its sides swap as the line passes 0°; this does not. `ref` becomes the line's nearest
 *  representative (pass it back next time). */
export function sideAlong(line: number, ref: number, bearing: number): { side: number; ref: number } {
  const a = line + Math.round((ref - line) / Math.PI) * Math.PI, v = Math.sin(bearing - a);
  return { side: Math.abs(v) < Math.sin(20 * DEG) ? 0 : Math.sign(v), ref: a };
}
/** A shot's type, for variety: what it is, or where it stands round its subject and how near. */
export function typeOf(s: Subject, shot: Shot, cx = s.centre[0], cz = s.centre[2]): string {
  if (shot.kind === 'close' || shot.kind === 'wide') return shot.kind;
  if (shot.drop) return 'vista';
  const off = Math.abs(wrap((shot.anchor ? Math.atan2(shot.anchor[2] - cz, shot.anchor[0] - cx) : shot.frame + shot.az) - s.front));
  // (a camera that stands while its subject walks is one type wherever it stands: the subject's front turns, it does not)
  return shot.anchor && s.moving ? 'hold' : off <= 60 * DEG ? 'front' : off <= 120 * DEG ? 'side' : 'behind';
}
/** How much of a face shows from `off` radians off its front (C15, §3): three-quarter front best, then front,
 *  profile, back. */
const FACE = [0, 0.84, 35, 1, 50, 1, 90, 0.6, 135, 0.22, 180, 0.06];
export function faceOf(off: number): number {
  const d = Math.abs(wrap(off)) / DEG;
  for (let i = 2; i < FACE.length; i += 2) if (d <= FACE[i]) return FACE[i - 1] + ((FACE[i + 1] - FACE[i - 1]) * (d - FACE[i - 2])) / (FACE[i] - FACE[i - 2]);
  return FACE[FACE.length - 1];
}
/** A face counts as showing up to this far off its front. */
const SHOWS = 105 * DEG;
/** How well a thing in use shows beside the body, by the angle at the body between the camera and the thing: in the
 *  foreground it covers the body, behind the body it is covered, beside it both show. */
const BESIDE = [0, 0.3, 55, 1, 115, 1, 180, 0.5];
const besideOf = (a: number) => { const d = Math.abs(wrap(a)) / DEG; for (let i = 2; i < BESIDE.length; i += 2) if (d <= BESIDE[i]) return BESIDE[i - 1] + ((BESIDE[i + 1] - BESIDE[i - 1]) * (d - BESIDE[i - 2])) / (BESIDE[i] - BESIDE[i - 2]); return 0.5; };

/** C15: the weights of the preference's terms, by kind of subject (the issue's profiles): a ground walker, a still
 *  activity, a pair or more, a ride. A term with nothing to say at a decision (no thing in use, no line of action, no
 *  rose) is left out and the rest count for the whole. */
export type Terms = { face: number; level: number; size: number; fits: number; back: number; thing: number; variety: number; dir: number; company: number };
export const PROFILES: Record<'walker' | 'still' | 'pair' | 'ride' | 'scene', Terms> = {
  walker: { face: 0.28, level: 0.08, size: 0.16, fits: 0.18, back: 0.16, thing: 0.3, variety: 0.1, dir: 0.06, company: 0.05 },
  still: { face: 0.32, level: 0.08, size: 0.16, fits: 0.2, back: 0.16, thing: 0.1, variety: 0.08, dir: 0, company: 0.09 },
  pair: { face: 0.34, level: 0.08, size: 0.14, fits: 0.18, back: 0.14, thing: 0.08, variety: 0.08, dir: 0.06, company: 0.06 },
  ride: { face: 0.34, level: 0.2, size: 0.16, fits: 0.12, back: 0.14, thing: 0, variety: 0.04, dir: 0, company: 0 },
  // C19: a group filmed as a scene: how many faces show above all, and the side of its line
  scene: { face: 0.36, level: 0.08, size: 0.16, fits: 0.2, back: 0.12, thing: 0, variety: 0.06, dir: 0.1, company: 0 },
};

/** The point of the subject the camera looks at: over its centre, a little above half its height. */
export const aimHeight = (s: Pick<Subject, 'height' | 'aim'>) => s.aim ?? 0.62 * Math.min(s.height, 2.6);
/** What the frame must hold, metres: the subject's height, or its width when that is the tighter fit. */
/** One Soul with a thing in use is framed for the Soul: the thing (a bench) counts for this much of the width at most
 *  (C12: a Soul on a bench was filmed from 24 to 37 m in an upright frame, a twentieth of its height). */
const SOLO_WIDE = 0.7;
/** #7926: in an upright frame (a phone held upright) the width a subject spans is framed only up to `span` times its
 *  height: a group spread across the ground is not fitted whole into the narrow frame (that left a phone's Souls a
 *  twelfth of its height in a lawn), and its eye heights keep to the lower `heights` of the band: closer and lower. */
export const UPRIGHT_FRAME = { span: 1.6, heights: 2 };
const sizeOf = (s: Subject, aspect: number) => {
  const wide = (2 * (s.kind === 'soul' ? Math.min(s.radius, SOLO_WIDE) : s.radius)) / Math.max(0.4, aspect) + 0.6;
  return Math.max(s.height, aspect < 1 ? Math.min(wide, UPRIGHT_FRAME.span * s.height) : wide);
};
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

// (C15: the far framing was 0.6 of the preferred size, which is what "the Soul is small" was; the big-sky wide is
// the far shot now, on purpose)
const BEARINGS = 24, FILLS = [1.35, 1, 0.72], HEIGHTS = [1.5, 2.1, 2.8];
/** A rider on a ride at rest (C15: among its own ride's sails a moored sailor was a head behind canvas from 5.5 m):
 *  nearer framings, and the nearest that shows it wins. */
const RIDER_FILLS = [1.6, 1.25, 0.9], RIDER_FILL = 0.5;
/** A subject that moves without going anywhere (a tennis player, a dancer: `Subject.roam`) is held from round the
 *  middle of where it has been. */
const ROAM_BEARINGS = 12;
/** Holds a walking subject may walk past: placed round where it will be in this many seconds. */
const HOLD_AHEAD = 2, HOLD_BEARINGS = 8;

/** The candidates at a decision: 24 directions × 3 distances × 3 heights round the subject (216), in the eye-level
 *  band, as travelling shots for a moving subject and holds for a still one; and for a moving subject 24 more holds
 *  ahead of it, to walk past. */
export function candidates(s: Subject, fov: number, aspect: number, ctx: Scene = PLAIN): Shot[] {
  const out: Shot[] = [], pref = PREFS[s.kind], aim = aimHeight(s), [cx, cy, cz] = s.centre;
  const ride = s.kind === 'ride';
  // a ride is framed from outside it: never nearer than its own reach
  // (a rider on a ride at rest is framed to be read: on the reel the widest framing stood 11 m from a moored boat,
  // its sailor a seventh of the frame's height in a cockpit, the next boat larger in the picture)
  const dists = (ride ? RIDE.fills : s.rider ? RIDER_FILLS : FILLS).map((f) => Math.max(2.4, ride ? s.shell + 2 * ROOM : 0, distanceFor(s, pref.fill * f * (aspect < 1 && !ride ? UPRIGHT : 1), fov, aspect)));
  // (and a rider sat in an open car is looked at over the car's side: from `rider.down` above it, and a little more)
  const into = s.rider?.down ? [s.rider.down, s.rider.down + INTO] : null;
  const heights = (d: number) => into ? into.map((a) => aim + Math.tan(a) * d) : ride ? RIDE.downs.map((a) => aim + Math.max(MIN_RISE, Math.tan(a)) * d) : (aspect < 1 ? HEIGHTS.slice(0, UPRIGHT_FRAME.heights) : HEIGHTS).map((h) => Math.min(Math.max(h, aim + MIN_RISE * d), BAND.high, aim + Math.tan(BAND.down) * d)).filter((h, i, a) => h >= BAND.low && a.indexOf(h) === i);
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
    if (s.roam) for (let i = 0; i < ROAM_BEARINGS; i++) {
      const az = wrap((i * 2 * Math.PI) / ROAM_BEARINGS);
      for (const d of dists.slice(1)) {
        const dist = d + s.roam[3], height = heights(dist)[0];
        if (height === undefined) continue;
        const shot: Shot = { kind: 'hold', az, frame: s.front, dist, height, fov, anchor: null };
        shot.anchor = eyeOf(shot, s.roam[0], cy, s.roam[2], [0, 0, 0]);
        out.push(shot);
      }
    }
  }
  if (ride || s.rider) return out;
  const up = aspect < 1 ? UPRIGHT : 1, place = (shot: Shot, x = cx, z = cz) => { shot.anchor = eyeOf(shot, x, cy, z, [0, 0, 0]); out.push(shot); };
  // the close shot: from in front of a still subject, both sides
  if (ctx.close && !s.moving) {
    const dist = Math.max(CLOSE.least, distanceFor(s, Math.min(0.8, CLOSE.fill * up), fov, aspect));
    for (const a of s.kind === 'group' || s.company.length ? CLOSE.pair : CLOSE.azs) for (const sign of a ? [1, -1] : [1]) for (const h of CLOSE.heights) {
      const height = Math.min(Math.max(h, aim + MIN_RISE * dist), BAND.high);
      place({ kind: 'close', az: sign * a, frame: s.front, dist, height, fov, anchor: null });
    }
  }
  // the high wide: round the subject, or round where it will be in two seconds
  if (ctx.wide) {
    const k = s.moving ? Math.round(HOLD_AHEAD / STEP) * 3 : 0, dist = Math.min(ctx.scene ? SCENE.wideFar : WIDE.far, Math.max(WIDE.near, distanceFor(s, ctx.scene ? SCENE.wideFill : WIDE.fill, fov, aspect)));
    for (let i = 0; i < WIDE.bearings; i++) place({ kind: 'wide', az: wrap(((i + 0.5) * 2 * Math.PI) / WIDE.bearings), frame: s.front, dist, height: aim + Math.tan(WIDE.down) * dist, fov, anchor: null, high: true }, s.path[k], s.path[k + 2]);
  }
  // the big-sky wide: far and low, the subject low in the frame
  if (ctx.vista) {
    const dist = distanceFor(s, VISTA.fill * up, fov, aspect);
    for (let i = 0; i < VISTA.bearings; i++) {
      const az = wrap(((i + 0.5) * 2 * Math.PI) / VISTA.bearings), shot: Shot = { kind: kindOf(az, s.moving), az, frame: s.front, dist, height: Math.max(VISTA.height, aim + MIN_RISE * dist), fov, anchor: null, drop: VISTA.drop };
      if (s.moving) out.push(shot); else place(shot);
    }
  }
  return out;
}

/** The forecast times a shot is tested at (seconds from now) and how much each counts. */
const TIMES = [0, 0.5, 1, 1.5, 2.5, 4], COUNTS = [3, 2, 2, 1.5, 1, 0.5], COUNT_SUM = COUNTS.reduce((a, b) => a + b, 0);
/** A hold keeps a subject between these multiples of its distance, and looks down no more than BAND.down + this. */
// (C15: 2.6 let a Soul walk off to a third of its size before a hold gave it up)
const HOLD_RANGE = [0.45, 2.1], HOLD_DOWN = 8 * DEG, HOLD_UNDER = 0.9;

/** The last of `TIMES` at which a sight line that is cut may begin to be taken for something passing (1.5 s): for
 *  two samples running before it, for one at it. */
const PASSING = 3;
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
  /** #7906: another body stands between the camera and the subject now (`inFront`). */
  blocked: boolean;
  /** Seconds until it first fails along the forecast (NEVER when it does not). */
  lasts: number;
  /** Seconds until it first sees the subject again when it does not now (Infinity: not in the forecast). */
  clears: number;
  parts: { seen: number; lasts: number; free: number; near: number; pref: number };
  /** The preference's own terms (C15), each 0 to 1; null where a term had nothing to say. */
  terms?: { [K in keyof Terms]: number | null };
};
// (C15: the preference carries the composition now: face, thing in use, background, movement, variety; 2 before)
export const WEIGHTS = { seen: 3, lasts: 3, free: 1, near: 2.5, pref: 3.2 };

/** Places the drawn scene contradicted the map about (planner.ts): a camera within `r` of one sees nothing there. */
export type Distrust = { x: number; y: number; z: number; r: number; until: number };

const eye: Vec3 = [0, 0, 0], rose = [0, 0, 0];
const TERMS = ['face', 'level', 'size', 'fits', 'back', 'thing', 'variety', 'dir', 'company'] as const;
/** #5389: how much a shot near the viewer's hand gains, in score and quality, and how near counts: a bearing within
 *  `az` of the hand's and a distance within a factor of `dist` (both fall to nothing there). The gain is larger than
 *  any margin a better shot needs, so the hand's shot is kept while it works, and one near it is taken when it fails. */
export const HAND = { gain: 0.3, az: 60 * DEG, dist: 2 };
/** How near a camera at `bearing` (world, from the subject) and `flat` metres is to the hand's choice: 0 to 1. */
export function nearHand(s: Pick<Subject, 'front'>, hand: { az: number; dist: number }, bearing: number, flat: number): number {
  return (1 - Math.min(1, Math.abs(wrap(bearing - s.front - hand.az)) / HAND.az)) * (1 - Math.min(1, Math.abs(Math.log(flat / hand.dist)) / Math.log(HAND.dist)));
}
/** A beat is fresh for this many seconds: a close shot, an arc or a push fits the moment while it is. */
export const BEAT = 8;
/** Whether the subject is walking up to a destination the world named: near, and ahead of it. */
export const arriving = (s: Subject) => !!s.goal && s.moving && s.goalDist <= GOAL.near && s.goalDist > 0.8 && Math.abs(wrap(Math.atan2(s.goal[2] - s.centre[2], s.goal[0] - s.centre[0]) - s.front)) <= GOAL.cone;

/** #7906: another body as the camera takes it: a standing column this wide (radius) and tall, metres. */
export const BODY = { radius: 0.3, height: 1.8 };
/** Whether another body (`Subject.others`) stands in the line from the eye (ex, ey, ez) to a point of the subject
 *  (tx, ty, tz): nearer the eye than that point, its column within `BODY.radius` of the line across the ground, and
 *  the line no higher than the column's top where it passes. */
export function inFront(s: Pick<Subject, 'others'>, ex: number, ey: number, ez: number, tx: number, ty: number, tz: number): boolean {
  const o = s.others, dx = tx - ex, dz = tz - ez, len2 = dx * dx + dz * dz;
  if (!o?.length || len2 < 1e-9) return false;
  for (let i = 0; i < o.length; i += 3) {
    const u = ((o[i] - ex) * dx + (o[i + 2] - ez) * dz) / len2;
    if (u <= 0 || u >= 1) continue;
    if (Math.hypot(ex + dx * u - o[i], ez + dz * u - o[i + 2]) >= BODY.radius) continue;
    if (ey + (ty - ey) * u <= o[i + 1] + BODY.height) return true;
  }
  return false;
}

/** Score a shot for a subject (§4.5): visible over the forecast, free space, how long it stays valid, closeness to
 *  the view in hand, and the preference (C15: face, look down, size, movement that fits, background, thing in use,
 *  variety, side of the line of action, company; weighted by `PROFILES`). `from`: where the camera is now, or null.
 *  Without `whole`, a shot that fails now is given up at once (its score is not worked out). `ctx`: what the planner
 *  knows at this decision (`Scene`); without it the terms that need it say nothing. */
export function judge(space: Space, s: Subject, shot: Shot, from: Vec3 | null, t = 0, distrust: readonly Distrust[] = [], whole = true, ctx: Scene = PLAIN): Verdict {
  const aim = aimHeight(s), head = Math.min(s.height, 2.6) * 0.9, pref = PREFS[s.kind], ride = s.kind === 'ride', into = s.rider?.down ?? 0;
  const close = shot.kind === 'close', wide = shot.kind === 'wide', range = close ? CLOSE.range : HOLD_RANGE, most = wide ? WIDE.down : into ? into + INTO : BAND.down;
  let seen = 0, free = 3, lasts = NEVER, clears = Infinity, now = 0, okNow = true, failed = false, later = 0, passing = -1, blocked = false;
  const room = space.roomAt(s.centre[0], s.centre[1] + 1, s.centre[2]);
  for (let i = 0; i < TIMES.length; i++) {
    // (a subject that goes nowhere will not be where a straight line has it: past what is known of its future, a
    // standing camera is judged against the middle of where it has been)
    const at = TIMES[i], k = Math.round(at / STEP) * 3, mid = shot.anchor && s.roam && at > s.known ? s.roam : null;
    const cx = mid ? mid[0] : s.path[k], cz = mid ? mid[2] : s.path[k + 2], cy = i === 0 ? s.centre[1] : s.path[k + 1];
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
    if (gap < (close && i === 0 ? CLOSE.room : ROOM)) good = false;
    // never inside a room the subject is not in (from outside, a doorway may still give a view in: §4.9)
    // (C15: nor will a travelling camera be: one that leads its subject to a door would go in ahead of it)
    if (good) { const r = space.roomAt(eye[0], eye[1], eye[2]); if (r !== 0 && r !== (i === 0 ? room : space.roomAt(cx, cy + 1, cz))) good = false; }
    if (shot.anchor && (flat < range[0] * shot.dist || flat > range[1] * shot.dist || Math.atan2(eye[1] - cy - aim, flat) > most + HOLD_DOWN)) good = false;
    // (C15: nor from below it. A camera that stands while its subject walks uphill ends under its feet, looking up:
    // the shot is over once the camera is less than `HOLD_UNDER` over the subject's ground.)
    if (shot.anchor && !ride && !into && eye[1] - cy < HOLD_UNDER) good = false;
    if (i === 4) later = flat;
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
      // #7906: another body standing between the camera and the subject's head or body is seen through as soft cover
      // is: never a failure (in a crowd every shot may have someone in front), but a shot with no one in front is better
      const cover = inFront(s, eye[0], eye[1], eye[2], tx, cy + head, tz) || inFront(s, eye[0], eye[1], eye[2], tx, cy + aim * 0.8, tz);
      if (cover) v = Math.min(v, 0.5);
      if (i === 0) blocked = cover;
      if (i === 0) free = gap;
      // a close shot is steady or it is not taken: nothing in the line, soft cover included
      if (close && v < 1) { v = 0; good = false; }
    }
    if (i === 0) { now = v; okNow = good && v >= 0.5; }
    if (i === 0 && !okNow && !whole) return { ok: false, score: 0, quality: 0, now, blocked: false, lasts: 0, clears: Infinity, parts: { seen: 0, lasts: 0, free: 0, near: 0, pref: 0 } };
    else if (!okNow && v >= 0.5 && good && clears === Infinity) clears = at;
    // (C17: a thing that only crosses the line for a moment is no failure of the shot. A sight line cut at one of the
    // near samples (or two: the map draws a post half a metre wide) and clear again after is a post or a trunk going
    // by: handed on from for that, a camera beside a walker stepped 15° round it at each lamp post and back at the
    // next decision. `PASSING`.)
    if (passing >= 0) { if (good && v >= 0.5) passing = -1; else if (!failed && (!good || i - passing >= (passing < PASSING ? 2 : 1))) { failed = true; lasts = TIMES[passing]; } }
    if ((!good || v < 0.5) && !failed && passing < 0) { if (good && i > 0 && i <= PASSING && i + 1 < TIMES.length) passing = i; else { failed = true; lasts = at; } }
    seen += COUNTS[i] * v;
  }
  seen /= COUNT_SUM;
  // preferences (§4.5, C15), each term 0 to 1: the face, the look down, the size in frame, movement that fits the
  // moment, the background, the thing in use, variety, and the side of the line of action
  eyeOf(shot, s.centre[0], s.centre[1], s.centre[2], eye);
  const dx = eye[0] - s.centre[0], dz = eye[2] - s.centre[2], flat = Math.hypot(dx, dz) || 1e-6, bearing = Math.atan2(dz, dx);
  const off = Math.abs(wrap(bearing - s.front));
  const profile = PROFILES[ride ? 'ride' : s.kind === 'group' ? (ctx.scene ? 'scene' : 'pair') : s.moving ? 'walker' : 'still'];
  // a ride has no face: its side is as good from ahead as from behind, so only the angle off its line of travel counts
  const side = off > 90 * DEG ? 180 * DEG - off : off;
  let face: number;
  if (ride || !s.faces.length) face = ride ? 1 - Math.min(1, Math.abs(side - pref.az) / (90 * DEG)) : faceOf(off);
  else {
    // every face that shows counts, the followed one double (§4.5: "for a group, how many faces show")
    let sum = 0, shows = 0, w = 0;
    for (let i = 0; i < s.faces.length; i += 4) {
      const o = Math.abs(wrap(Math.atan2(eye[2] - s.faces[i + 1], eye[0] - s.faces[i]) - s.faces[i + 2])), wi = s.faces[i + 3];
      sum += wi * faceOf(o); if (o <= SHOWS) shows += wi; w += wi;
    }
    face = s.faces.length > 4 ? (sum / w) * (0.55 + (0.45 * shows) / w) : sum / w;
  }
  const down = Math.atan2(eye[1] - s.centre[1] - aim, flat), level = 1 - Math.min(1, Math.abs(down - (wide ? WIDE.down : into || pref.down)) / (20 * DEG));
  // size: too small costs more than too large; a standing camera is also judged by where the subject will be
  const want = close ? CLOSE.fill : wide ? (ctx.scene ? SCENE.wideFill : WIDE.fill) : shot.drop ? VISTA.fill : s.rider ? RIDER_FILL : pref.fill;
  const fillAt = (d: number) => sizeOf(s, 1.6) / (2 * Math.hypot(d, eye[1] - s.centre[1] - aim) * Math.tan((shot.fov * DEG) / 2));
  const sized = (f: number) => 1 - Math.min(1, (f < want ? 1.3 * (want - f) : 0.6 * (f - want)) / want);
  const size = shot.anchor && s.moving && later > 0 ? 0.5 * sized(fillAt(flat)) + 0.5 * sized(fillAt(later)) : sized(fillAt(flat));
  // the background, from the rose (§4.3): depth, sky, no wall close behind; and the sun not in the lens
  let back: number | null = null;
  if (space.backdrop?.(s.centre[0], s.centre[2], bearing, rose)) {
    const deep = rose[1] <= 2 ? 0 : Math.min(1, Math.sqrt((rose[1] - 2) / 30)), sky = 1 - Math.min(1, Math.max(0, rose[2] - 4) / 24);
    back = room !== 0 ? deep : 0.5 * deep + 0.5 * sky;
    // the big-sky wide is for an open skyline and a far background, and nowhere else
    if (shot.drop && (rose[2] > VISTA.sky || rose[1] < VISTA.deep)) back = 0;
  } else if (shot.drop) back = 0;
  const sun = ctx.sun;
  if (sun && sun[1] > Math.sin(8 * DEG) && room === 0) {
    // the view's direction is from the camera to the subject: the sun in the frame is the worst, the sun behind the camera the best
    const vx = -dx, vy = s.centre[1] + aim - eye[1], vz = -dz, vl = Math.hypot(vx, vy, vz) || 1, toSun = Math.acos(Math.max(-1, Math.min(1, (vx * sun[0] + vy * sun[1] + vz * sun[2]) / vl)));
    const lit = toSun < (shot.fov / 2 + 10) * DEG ? 0 : 0.5 + 0.5 * Math.min(1, (toSun - (shot.fov / 2 + 10) * DEG) / (90 * DEG));
    back = back === null ? lit : 0.75 * back + 0.25 * lit;
  }
  // movement that fits the moment (§4.5): a travelling shot for a traveller (beside it only where the way ahead has
  // room on that side), stillness for a still subject and for one that goes nowhere. At a beat a close shot fits
  // best, and at an opening a high wide that has a view; a moment later neither does.
  const beside = side > 60 * DEG, lane = ctx.room && beside ? (Math.sin(wrap(bearing - s.front)) > 0 ? ctx.room.right : ctx.room.left) / Math.max(1, ctx.room.length) : 1;
  const plain = s.moving ? (shot.anchor ? (s.roam ? 1 : 0.4) : s.roam ? 0.35 : 0.55 + 0.45 * Math.min(1, lane)) : shot.anchor ? 1 : 0.5;
  const fits = wide ? (ctx.wide ? ((back ?? 0.6) >= 0.55 ? 1 : 0.5) : 0.2) : close ? (!s.moving && (ctx.beat ?? Infinity) < BEAT ? 1 : 0.2) : plain * (ctx.close || ctx.wide ? 0.6 : 1);
  // the thing in use beside the body; and a destination near ahead is shown from behind the walker (in front or
  // behind, the owner's note: behind when a known destination is near and worth showing)
  let thing: number | null = null, faceW = profile.face, thingW = profile.thing;
  if (s.roam) faceW *= 0.4; // (its front turns about: where its face is now says little about the next seconds)
  if (ctx.arriving && s.goal) { thing = Math.min(1, Math.max(0, (Math.abs(wrap(bearing - Math.atan2(s.goal![2] - s.centre[2], s.goal![0] - s.centre[0]))) - 70 * DEG) / (70 * DEG))); faceW *= 0.3; }
  else if (s.props.length && !s.moving) {
    let sum = 0;
    for (let i = 0; i < s.props.length; i += 3) sum += besideOf(Math.atan2(eye[2] - s.faces[1], eye[0] - s.faces[0]) - Math.atan2(s.props[i + 1] - s.faces[1], s.props[i] - s.faces[0]));
    thing = sum / (s.props.length / 3); thingW = PROFILES.still.thing;
  }
  // variety: not the running shot's type again, nor the one before it
  const type = ctx.recent ? typeOf(s, shot) : '', variety = !ctx.recent ? null : type === ctx.recent[0] ? 0.25 : type === ctx.recent[1] ? 0.6 : 1;
  // the side of the line of action the camera is on stays the same (screen direction)
  const sd = ctx.side ? sideOf(s.line, bearing) : 0, dir = !ctx.side || s.line === null ? null : sd === ctx.side ? 1 : sd === 0 ? 0.8 : 0.3;
  // its company (the owner, 29 Nov: a partner may be kept in frame where it costs the followed Soul nothing): a
  // partner inside the frame counts, more with its face showing; one that stands in the line to the Soul counts nothing
  let company: number | null = null;
  if (s.company.length) {
    const half = Math.atan(Math.tan((shot.fov * DEG) / 2) * 1.6), lx = s.faces.length ? s.faces[0] : s.centre[0], lz = s.faces.length ? s.faces[1] : s.centre[2];
    const toLead = Math.atan2(lz - eye[2], lx - eye[0]), far = Math.hypot(lx - eye[0], lz - eye[2]);
    let sum = 0, w = 0;
    for (let i = 0; i < s.company.length; i += 4) {
      const px = s.company[i], pz = s.company[i + 1], d = Math.hypot(px - eye[0], pz - eye[2]) || 1e-6, a = Math.abs(wrap(Math.atan2(pz - eye[2], px - eye[0]) - toLead)), wi = s.company[i + 3];
      const covers = d < far && a < Math.atan(0.5 / d), inside = Math.min(1, Math.max(0, (1.1 * half - a) / (0.3 * half)));
      const f = Number.isNaN(s.company[i + 2]) ? 0.8 : faceOf(Math.atan2(eye[2] - pz, eye[0] - px) - s.company[i + 2]);
      sum += wi * (covers ? 0 : inside * (0.6 + 0.4 * f)); w += wi;
    }
    company = sum / w;
  }
  const terms = { face, level, size, fits, back, thing, variety, dir, company };
  let prefScore = 0, weight = 0;
  for (const k of TERMS) { const v = terms[k]; if (v === null) continue; const w = k === 'face' ? faceW : k === 'thing' ? thingW : profile[k]; prefScore += w * v; weight += w; }
  prefScore /= weight || 1;
  // the seeded tie-break: of two mirror shots, the favourite side's
  if (ctx.favour) prefScore = Math.min(1, prefScore + 0.01 * (Math.sin(wrap(bearing - s.front)) * ctx.favour > 0 ? 1 : 0));
  const near = from ? 1 - Math.min(1, Math.hypot(eye[0] - from[0], eye[1] - from[1], eye[2] - from[2]) / (2.5 * shot.dist)) : 0.5;
  // (a close shot has its own, harder, word on the room round it: past that it is not marked down for being near things)
  const parts = { seen, lasts: lasts / NEVER, free: close ? 1 : Math.min(1, Math.max(0, free) / 1.5), near, pref: prefScore };
  const w = WEIGHTS, sum = w.seen + w.lasts + w.free + w.pref;
  // (#5389: the viewer's hand, in Follow: a shot near it is ranked highest)
  const lean = ctx.hand ? HAND.gain * nearHand(s, ctx.hand, bearing, flat) : 0;
  const quality = (w.seen * parts.seen + w.lasts * parts.lasts + w.free * parts.free + w.pref * parts.pref) / sum + lean;
  return { ok: okNow, score: (quality * sum + w.near * near) / (sum + w.near), quality, now, blocked, lasts, clears, parts, terms };
}
