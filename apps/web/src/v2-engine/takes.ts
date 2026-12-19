// Stage 3 of the 0.131 recovery plan (#4153): the old page draws a world the new engine runs. The page does not run an
// engine: it samples recorded take chunks (mars/viewer/engine/take/replay.ts). This module turns the new engine's public
// body samples (v2/web/src/source's reader: world time in µs, positions in µm) into those chunks, so LiveWorld, its
// renderer and its camera stay as they are. Pure: no page, no socket, no clock.
//
// A chunk is TICKS ticks of DT seconds, aligned to whole multiples of TICKS of world time, as the old server's are. Each
// body is sampled at every tick between its own samples (never past its newest, as the v2 page draws it: no
// extrapolation), faces the way it moves (the old take's yaw: atan2(dz, dx)), and walks while it moves.

import { heldAt, heldEntriesAt, instrumentOf, postureOf, type Held, type Seat } from './take-bodies.ts';
import type { HeldSet, ConsumeMove } from '../../../../mars/viewer/app/engine-view/held-entry.ts';
import { GESTURES, LOOPS, SEATED_GESTURES, riseLand, consumeAt, glideOf, gestureHandAt, juggleAt, pointAimAt, gestureNow, pressAt, touchAt, otherTouchAt, takenAt, reachesCut, REACH, type Gesture, type SeatMove } from './take-gestures.ts';
import { juggleBallsOut } from '../../../../mars/viewer/engine/items/juggle-pattern.ts';
import { markOf, type Talk } from './take-speech.ts';
import { holdLineAt, onLineAt, type HoldClimb } from './take-holds.ts';

/** Seconds a tick, as the old engine's takes. */
export const DT = 0.05;
export const TICK_US = DT * 1_000_000;
/** Ticks a chunk: one second, as the old server streams them. */
export const TICKS = 20;
/** The take's quanta (mars/viewer/engine/take/types.ts): mm, mrad, cm/s. */
const POS_Q = 1000, ANG_Q = 1000, SPEED_Q = 100;
/** Slower than this (m/s) a body stands. */
const WALKING = 0.05;

/** A body sample in the world frame: world time µs, position mm; `seat` while it is in a seat or bed (take-bodies.ts),
 *  its position then the floor under the seat. #7796, #7821: `atSlot` while the world holds it at a slot's point, a
 *  standing place's and a ride's too: its position is then the slot's, with no hover. K4 (0.135): `on` while its frame moves
 *  on a course (a balloon's rider): its world position (mm) at a later time, until its next sample; `p` is where it was
 *  at `at`. */
export type WorldSample = { at: number; p: [number, number, number]; seat?: Seat; atSlot?: true; on?: (t: number) => [number, number, number] | null };
/** The world turned a standing body at world time `at` (µs), from one heading to another (radians, atan2(dz, dx)). */
export type Turn = { at: number; from: number; to: number };
/** A declared standing slot's front in its native parent frame at world time µs; null releases that authority. */
export type StandingFacing = { at: number; heading: number | null; from: number };
/** One Soul's body as the chunks need it. */
export type Body = {
  /** The take's entity id. */
  entity: string;
  /** The v2 body node it draws (an aimed gesture names its target by it). */
  node?: string;
  /** The public Soul id the page lists. */
  soul: string;
  name: string;
  /** In time order. */
  samples: WorldSample[];
  /** Heading (radians, atan2(dz, dx)) before it first moves: from its placed orientation. */
  heading: number;
  /** Each time the world turned it where it stood (its record's orientation changed in place), in time order. */
  turns?: Turn[];
  standing?: StandingFacing[];
  /** World time (µs) from which it is not drawn: the public copy can no longer place it (a frame that is not public, or
   *  it left); absent while it is drawn. */
  until?: number;
  /** What it holds, in time order (take-bodies.ts). */
  held?: Held[];
  /** Actual public held records, independent of the legacy generic prop timeline. */
  heldEntries?: readonly HeldSet[];
  /** Last begun consume observations; independent of activities and contact owners. */
  consumes?: readonly ConsumeMove[];
  /** Its gesture moves (take-gestures.ts), in start order. */
  gestures?: BeatGesture[];
  /** P5d: its sits, lies and rises as the world records them (take-gestures.ts `SeatMove`), in start order. */
  seatMoves?: readonly SeatMove[];
  /** #7453: its climbs along lines of holds, as the world records them (take-holds.ts), in start order. */
  holdClimbs?: readonly HoldClimb[];
  /** What it said, as talk lines in time order (take-speech.ts). */
  said?: Talk[];
  /** Its look as the old page records a body (BODY-v1, take-bodies.ts legacyBodyOf); absent: the default person. */
  look?: Record<string, unknown>;
};

/** K4 (0.135): a thing the take carries beside the bodies, so the camera can follow it and the page can frame a ride with
 *  it: a thing on a course (a balloon) today. `at`: its place (mm) and heading at world time t µs, null where the copy
 *  cannot place it. Drawn by the page's own layers, not by the take: its record is a `vehicle` (never a stand-in box), or
 *  a `fixture` the take draws for a kind no layer has (FIXTURES). */
export type Thing = { entity: string; label: string; def: string; at: (t: number) => { p: [number, number, number]; yaw: number } | null;
  /** Whether it is a ride (its record has a `carrier`: the page frames a rider with it). */
  carrier?: boolean };

/** A thing on a course no page library draws, by its kind's plain name: drawn by the take's own fixture views under
 *  today's def name (mars engine-view fixtures.ts: a rowing punt, its hull and oars). */
const FIXTURES: Record<string, string> = { rowing_punt: 'rowing-punt' };

export type RecordedChunk = { fromTick: number; toTick: number; take: Record<string, unknown> };

/** E205: a face's ladder the world climbs (a floor's `eden:ladder` row whose foot is given twice, `NodeRec.ways`), world
 *  mm: its link, its foot (x, z), the face it is climbed against (x, z, its last point) and its bottom and top heights.
 *  The world carries a climber straight up at the foot, then across to the face and onto the floor there. */
export type Ladder = { link: string; foot: [number, number]; face: [number, number]; y0: number; y1: number };

/** E205: the take's `on` for a climb (mars/viewer/app/engine-view/frame-gait.ts `ladderOf` reads it; kept here so the
 *  take's chunk does not load the renderer's pose code): `ladder:<link>|ax,az,hx,hz,ground,top,ex,ez`, metres, world. */
export function ladderOn(link: string, l: { axis: [number, number]; hold: [number, number]; ground: number; top: number; exit: [number, number] }): string {
  const f = (v: number) => (Math.round(v * 1000) / 1000).toString();
  return `ladder:${link}|${[...l.axis, ...l.hold, l.ground, l.top, ...l.exit].map(f).join(',')}`;
}

/** How far (mm) a body's place may be from a ladder's line and still be on it: the world writes its place on the line. */
const ON_LINE = 60;
/** How far above the row's top (mm) the climb may still rise at the foot: to the floor it lands on (a deck 0.21 m over
 *  a frame's beam level, `sim::links` `up_rungs`). */
const LAND_RISE = 400;
/** How far past the face (mm) the step across may go onto that floor. */
const PAST_FACE = 600;

/** E205: the ladders of these nodes' floors, in world mm. `world(id)`: a node's world transform (µm, [w, x, y, z]), null
 *  where the copy cannot place it. A row whose foot is not given twice (a ladder leaning along its run) is not drawn as
 *  one here. */
export function laddersOf(nodes: Iterable<{ id: string; ways?: readonly { link: string; kind: string; y0: number; y1: number; points: readonly (readonly [number, number])[] }[] }>,
  world: (id: string) => { p: readonly number[]; q: readonly number[] } | null): Ladder[] {
  const out: Ladder[] = [];
  for (const n of nodes) {
    for (const r of n.ways ?? []) {
      const pts = r.points;
      if (r.kind.split('@')[0] !== 'eden:ladder' || pts.length < 3 || pts[0][0] !== pts[1][0] || pts[0][1] !== pts[1][1]) continue;
      const w = world(n.id);
      if (!w) continue;
      const at = (x: number, y: number, z: number) => { const v = turn(w.q, [x * 1000, y * 1000, z * 1000]); return [(w.p[0] + v[0]) / 1000, (w.p[1] + v[1]) / 1000, (w.p[2] + v[2]) / 1000]; };
      const foot = at(pts[0][0], r.y0, pts[0][1]), face = at(pts[pts.length - 1][0], r.y1, pts[pts.length - 1][1]);
      out.push({ link: r.link, foot: [foot[0], foot[2]], face: [face[0], face[2]], y0: foot[1], y1: face[1] });
    }
  }
  return out;
}

/** Vector `v` turned by unit quaternion `q` ([w, x, y, z]). */
function turn(q: readonly number[], v: readonly number[]): number[] {
  const [w, x, y, z] = q, [a, b, c] = v;
  const tx = 2 * (y * c - z * b), ty = 2 * (z * a - x * c), tz = 2 * (x * b - y * a);
  return [a + w * tx + (y * tz - z * ty), b + w * ty + (z * tx - x * tz), c + w * tz + (x * ty - y * tx)];
}

/** E205: where a place (mm) is on a ladder's line, or null when it is not on it (ON_LINE): `up` how far it has climbed
 *  (mm up the foot, then across toward the face), `across` how far from the foot across, `y` its height. */
function onLine(l: Ladder, p: readonly number[]): { up: number; across: number } | null {
  const fx = l.face[0] - l.foot[0], fz = l.face[1] - l.foot[1], run = Math.hypot(fx, fz) || 1;
  const dx = p[0] - l.foot[0], dz = p[2] - l.foot[1];
  const along = (dx * fx + dz * fz) / run, off = Math.abs(dx * fz - dz * fx) / run;
  const rise = l.y1 - l.y0;
  // up the rungs at the foot
  if (Math.hypot(dx, dz) <= ON_LINE && p[1] >= l.y0 - ON_LINE && p[1] <= l.y1 + LAND_RISE) return { up: p[1] - l.y0, across: 0 };
  // across at the top, from the foot to the face and onto the floor past it
  if (off <= ON_LINE && along >= 0 && along <= run + PAST_FACE && p[1] >= l.y1 - ON_LINE && p[1] <= l.y1 + LAND_RISE) return { up: rise + along, across: along };
  return null;
}

/** E205: the link a body's place is on and how far along it, in millionths of its line (foot, up to its top, across to
 *  the face), as the world's row says it (#5304), or null when the place is on no ladder's line. */
export function ladderAt(ladders: readonly Ladder[], p: readonly number[]): { link: string; along: number } | null {
  for (const l of ladders) {
    const o = onLine(l, p);
    if (!o) continue;
    const all = l.y1 - l.y0 + Math.hypot(l.face[0] - l.foot[0], l.face[1] - l.foot[1]);
    return { link: l.link, along: Math.round(Math.max(0, Math.min(1, o.up / all)) * 1_000_000) };
  }
  return null;
}

/** One climb: a run of a body's samples on one ladder's line that went up its rungs, with what the drawing needs:
 *  `facing` the way the ladder faces (foot to face, radians, atan2(dz, dx)), `off` its last sample on the ladder (off
 *  the foot, not past the face). */
type Climb = { ladder: Ladder; from: number; to: number; off: number; facing: number; on: string };

/** How high (mm) off the ladder's bottom a body is before it is drawn on the rungs: at its foot it stands. */
const OFF_FOOT = 20;

/** Whether a place on a ladder's line is on the ladder itself: off its foot, and not past its face (on the floor). */
const onLadder = (l: Ladder, o: { up: number; across: number }) => o.up > OFF_FOOT && o.across <= Math.hypot(l.face[0] - l.foot[0], l.face[1] - l.foot[1]);

/** E205: the climbs in a body's samples. A run of samples on one ladder's line is a climb only when one of them is on
 *  its rungs (at the foot, clear of its bottom and its top): a body that walks past a foot, or stands on the floor at
 *  the face, is not climbing. The climb's top is the highest it rose at the foot; it is left at the face. */
function climbsOf(s: readonly WorldSample[], ladders: readonly Ladder[]): Climb[] {
  const out: Climb[] = [];
  if (!ladders.length) return out;
  let run: { l: Ladder; from: number; to: number; off: number; rungs: boolean; top: number } | null = null;
  const close = () => {
    if (run?.rungs) {
      const l = run.l;
      out.push({ ladder: l, from: run.from, to: run.to, off: run.off, facing: Math.atan2(l.face[1] - l.foot[1], l.face[0] - l.foot[0]),
        on: ladderOn(l.link, { axis: [l.foot[0] / 1000, l.foot[1] / 1000], hold: [l.face[0] / 1000, l.face[1] / 1000],
          ground: l.y0 / 1000, top: Math.max(l.y1, run.top) / 1000, exit: [l.face[0] / 1000, l.face[1] / 1000] }) });
    }
    run = null;
  };
  for (const x of s) {
    if (x.seat) { close(); continue; }
    const l: Ladder | undefined = run && onLine(run.l, x.p) ? run.l : ladders.find((c) => onLine(c, x.p));
    if (!l) { close(); continue; }
    if (run && run.l !== l) close();
    const o = onLine(l, x.p)!;
    run ??= { l, from: x.at, to: x.at, off: x.at, rungs: false, top: l.y0 };
    run.to = x.at;
    if (onLadder(l, o)) run.off = x.at;
    if (o.across === 0) { run.top = Math.max(run.top, x.p[1]); if (x.p[1] > l.y0 + 150 && x.p[1] < l.y1 - 150) run.rungs = true; }
  }
  close();
  return out;
}

/** The climb drawn at world time t, and which way it goes (+1 up, -1 down, 0 still): the body's place on its line now
 *  and how it moves along it. A place off the ladder's line (ON_LINE) is never drawn climbing: the drawing follows the
 *  world. */
function climbAt(climbs: readonly Climb[], s: readonly WorldSample[], t: number): { on: string; way: number } | null {
  const c = climbs.find((x) => x.from <= t && t <= x.to);
  if (!c) return null;
  const here = positionAt(s, t), o = here && onLine(c.ladder, here);
  if (!o || !onLadder(c.ladder, o)) return null;
  const was = positionAt(s, t - 100_000), next = positionAt(s, t + 100_000);
  const a = was && onLine(c.ladder, was), b = next && onLine(c.ladder, next);
  return { on: c.on, way: Math.sign((b?.up ?? o.up) - (a?.up ?? o.up)) };
}

/** The heading a climb draws at t, or null: from the run's start the body turns to face the ladder (at TURN_RATE, as a
 *  standing body turns to the world's facing), and once off it turns from there to `ordinary`, its heading as drawn
 *  without the climb, so neither stepping onto the rungs nor off them turns it in one picture. */
function climbHeading(climbs: readonly Climb[], s: readonly WorldSample[], t: number, heading: number, ordinary: number): number | null {
  let c: Climb | undefined;
  for (const x of climbs) if (x.from <= t) c = x;
  if (!c) return null;
  if (t <= c.off) {
    const from = motionAt(s, c.from, heading).heading;
    return turnFrom({ at: c.from, from, to: c.facing }, from, t);
  }
  const d = Math.abs(Math.atan2(Math.sin(ordinary - c.facing), Math.cos(ordinary - c.facing)));
  if ((t - c.off) / 1e6 * TURN_RATE >= d) return null;
  return turnFrom({ at: c.off, from: c.facing, to: ordinary }, c.facing, t);
}

/** Position (mm) at world time t, between the samples around it; the first before any, the newest after all. */
export function positionAt(s: readonly WorldSample[], t: number): [number, number, number] | null {
  if (!s.length) return null;
  if (t <= s[0].at) return s[0].p;
  const last = s[s.length - 1];
  if (t >= last.at) return last.on?.(t) ?? last.p;
  let i = 0;
  while (s[i + 1].at <= t) i++;
  const a = s[i], b = s[i + 1], f = (t - a.at) / (b.at - a.at);
  // In a frame on a course the body goes where its frame goes until its next sample.
  if (a.on) return a.on(t) ?? a.p;
  // Into or out of a seat the body changes frame: it is never slid between the two (as the v2 page keeps a track a frame).
  if (a.seat || b.seat) return a.p;
  return [a.p[0] + (b.p[0] - a.p[0]) * f, a.p[1] + (b.p[1] - a.p[1]) * f, a.p[2] + (b.p[2] - a.p[2]) * f];
}

import { carryHeading } from './carry-heading.ts'; // a native carry's facing; here, beside its one use

/** Ground speed (m/s) and heading at t: of the segment around t; heading of the last segment that moved before it.
 *  `carried`: the world's own turn for a body holding a native carry (carry-heading.ts). It is the heading, walking or
 *  standing: the world keeps a carrier turned to its hold, so a carrier drawn facing its travel lets go of the load. */
export function motionAt(s: readonly WorldSample[], t: number, heading: number, turns: readonly Turn[] = [], carried: number | null = null, moves?: readonly SeatMove[]): { speed: number; heading: number } {
  // seated, it faces out of its seat: never the way it walked up to it (its back to the seat's back)
  const sat = seatAt(s, t)?.heading;
  if (sat !== undefined) return { speed: 0, heading: sat };
  const glides = glidesOf(moves);
  if (s.length < 2 || t < s[0].at || t >= s[s.length - 1].at) return { speed: 0, heading: carried ?? turnedAt(turns, t, lastHeading(s, s.length - 1, t, heading, glides)) };
  let i = 0;
  while (s[i + 1].at <= t) i++;
  const a = s[i], b = s[i + 1];
  if (a.seat || b.seat) return { speed: 0, heading: lastHeading(s, i, t, heading, glides).heading };
  // P5d D1a: the world gliding a body onto or off a seat carries it; it does not walk, and its travel is no heading
  if (gliding(glides, t)) return { speed: 0, heading: carried ?? turnedAt(turns, t, lastHeading(s, i + 1, t, heading, glides)) };
  const d = Math.hypot(b.p[0] - a.p[0], b.p[2] - a.p[2]) / POS_Q, secs = (b.at - a.at) / 1e6;
  const speed = secs > 0 ? d / secs : 0;
  if (carried !== null) return { speed, heading: carried };
  const h = lastHeading(s, i + 1, t, heading, glides);
  return { speed, heading: speed < WALKING ? turnedAt(turns, t, h) : h.heading };
}

/** The glides of a body's seat moves (take-gestures.ts `glideOf`), world µs. */
function glidesOf(moves: readonly SeatMove[] | undefined): [number, number][] {
  const out: [number, number][] = [];
  for (const m of moves ?? []) { const g = glideOf(m); if (g) out.push(g); }
  return out;
}
/** Whether world time t is inside one of these glides. */
const gliding = (glides: readonly [number, number][], t: number) => glides.some(([a, b]) => a <= t && t < b);
/** Whether the step between samples at times a and b is a glide's (its middle inside one). */
const glided = (glides: readonly [number, number][], a: number, b: number) => gliding(glides, (a + b) / 2);

/** The activity the body is drawn with at world time t, by `chunkOf`'s rule: climbing on a line of holds (or up it,
 *  holding on), walking, its seat's posture (sit, lie, ride), the pose of the gesture playing (dance, read, jumping-jacks, …), else idle. */
export function activityAt(b: Body, t: number): string {
  // #8013: on a line of holds, or up it holding on, the body climbs (what the card says is the climb's word)
  const line = onLineAt(b.holdClimbs, t);
  if (line) return line.up ? 'climb-up' : 'climb-down';
  if (motionAt(b.samples, t, b.heading, b.turns, null, b.seatMoves).speed >= WALKING) return 'walk';
  const posture = postureOf(seatNow(b, t)), gesture = gestureNow(b.gestures, t)?.activity;
  return posture === 'sit' ? gesture && SEATED_GESTURES.has(gesture) ? gesture : posture : posture ?? gesture ?? 'idle';
}

/** The heading of the last step that moved before t, and when that step ended (µs; -Infinity: none, `fallback`). */
function lastHeading(s: readonly WorldSample[], upTo: number, t: number, fallback: number, glides: readonly [number, number][] = []): { heading: number; at: number } {
  for (let k = Math.min(upTo, s.length - 1); k > 0; k--) {
    if (s[k - 1].at > t) continue;
    if (glided(glides, s[k - 1].at, s[k].at)) continue;
    // risen from a seat it faced out of: it stands facing that way, never back the way it walked up to the seat
    if (s[k - 1].seat?.heading !== undefined && !s[k].seat) return { heading: s[k - 1].seat!.heading!, at: s[k].at };
    if (s[k - 1].seat || s[k].seat) continue;
    const dx = s[k].p[0] - s[k - 1].p[0], dz = s[k].p[2] - s[k - 1].p[2];
    if (Math.hypot(dx, dz) >= 1) return { heading: Math.atan2(dz, dx), at: s[k].at };
  }
  return { heading: fallback, at: -Infinity };
}

/** How fast the drawing turns a standing body to the facing the world set it (rad/s): half a turn in 0.6 s. */
export const TURN_RATE = Math.PI / 0.6;
/** P5d D3: a walk from rest whose travel differs from the standing facing by more than this (rad) turns into it. */
const WALK_START_TURN = 0.35;

/**
 * A standing body's heading at t: the world's facing for it once the world turned it after its last step (a walk to a
 * thing ends facing it, worldd `Bodies::face`), else the way that step went. The drawing eases from the one to the other
 * at [TURN_RATE]; the world's body turned at once.
 */
function turnedAt(turns: readonly Turn[], t: number, last: { heading: number; at: number }): number {
  let from = last.heading, to: Turn | null = null;
  for (const r of turns) {
    if (r.at > t) { if (!to && last.at === -Infinity) from = r.from; break; }
    if (r.at < last.at) continue;
    if (to) from = turnFrom(to, from, r.at);
    else if (last.at === -Infinity) from = r.from;
    to = r;
  }
  if (!to) return from;
  return turnFrom(to, from, t);
}

/** A retarget starts from the heading already drawn, including an unfinished earlier turn. */
function turnFrom(to: Turn, from: number, t: number): number {
  const d = ((to.to - from) % (2 * Math.PI) + 3 * Math.PI) % (2 * Math.PI) - Math.PI;
  const u = Math.min(1, (t - to.at) / 1e6 * TURN_RATE / Math.max(Math.abs(d), 1e-9));
  return from + d * u * u * (3 - 2 * u);
}

/** Recorded standing-slot authority, including its deterministic turn-in, independent of sampling order. */
export function standingFacingAt(records: readonly StandingFacing[] | undefined, t: number, ordinary?: number, stationary = true): number | null {
  let last: StandingFacing | undefined;
  for (const r of records ?? []) { if (r.at > t) break; last = r; }
  if (!last || last.heading !== null && !stationary) return null;
  const target = last.heading ?? ordinary;
  if (target === undefined) return null;
  const facing = turnFrom({ at: last.at, from: last.from, to: target }, last.from, t);
  // Leaving hands facing back to the ordinary motion/gesture through the same turn interpolation.
  return last.heading === null && Math.abs(Math.atan2(Math.sin(facing - target), Math.cos(facing - target))) < 1e-9 ? null : facing;
}

/** A native standing turn or slot release keeps its attained facing when walking starts. Compile from public
 * timestamps once per chunk; sampling this plan never depends on an earlier draw or the chunk's loop fallback. */
export function facingHandoffs(samples: readonly WorldSample[], heading: number, turns: readonly Turn[] = [], standing?: readonly StandingFacing[], moves?: readonly SeatMove[]): (t: number) => number | null {
  type Event = { at: number; native?: Turn; toward?: number; walking?: boolean; seat?: Seat; sit?: number };
  const events: Event[] = turns.map(native => ({ at: native.at, native }));
  const glides = glidesOf(moves);
  for (let i = 0; i + 1 < samples.length; i++) {
    const a = samples[i], b = samples[i + 1], dx = b.p[0] - a.p[0], dz = b.p[2] - a.p[2];
    const seated = !!(a.seat || b.seat), seconds = (b.at - a.at) / 1e6;
    // P5d D1a: a glide onto or off a seat is not a walk and has no travel heading
    const walking = !seated && !glided(glides, a.at, b.at) && seconds > 0 && Math.hypot(dx, dz) / POS_Q / seconds >= WALKING;
    events.push({ at: a.at, walking, seat: a.seat, ...(walking ? { toward: Math.atan2(dz, dx) } : {}) });
  }
  if (samples.length) events.push({ at: samples[samples.length - 1].at, walking: false, seat: samples[samples.length - 1].seat });
  // P5d D2: a recorded sit turns the drawing to its seat's facing from the sit's start, not at the hand-over
  const sits = new Set<number>();
  for (const m of moves ?? []) {
    if (m.kind !== 'sit') continue;
    const seat = sitSeat(samples, m);
    if (seat?.seat?.heading === undefined || seat.seat.ride) continue;
    events.push({ at: m.start, sit: seat.seat.heading }); sits.add(seat.at);
  }
  // Native facing at a movement's start is the standing left limit, before that new segment owns travel direction.
  events.sort((a, b) => a.at - b.at || Number(!a.native) - Number(!b.native) || Number(a.sit === undefined) - Number(b.sit === undefined));
  const movingAfter = new Map(events.filter(e => !e.native && e.sit === undefined).map(e => [e.at, e.walking]));
  const plan: { at: number; turn: Turn | null }[] = [];
  let moving = false, ordinary = turns[0]?.from ?? heading, turn: Turn | null = null, seated = false, seen = false;
  const differ = (a: number, b: number, by = 1e-9) => Math.abs(Math.atan2(Math.sin(a - b), Math.cos(a - b))) > by;
  for (const e of events) {
    const attained: number = turn ? turnFrom(turn, turn.from, e.at) : ordinary;
    if (e.native) {
      if (moving && movingAfter.get(e.at) !== false) continue; // travel owns a turn made during its ongoing segment
      const from: number = standingFacingAt(standing, e.at, attained) ?? attained;
      turn = { at: e.at, from, to: e.native.to }; ordinary = turn.to;
    } else if (e.sit !== undefined) {
      if (!turn || differ(turn.to, e.sit)) turn = { at: e.at, from: standingFacingAt(standing, e.at, attained) ?? attained, to: e.sit };
      ordinary = e.sit;
    } else {
      const wasMoving = moving, wasSeen = seen;
      moving = e.walking!; seen = true;
      if (e.seat) {
        const into = !seated; seated = true;
        const to = e.seat.heading;
        // A ride follows its vehicle; a body first seen seated is not turned. With no record, the turn into the seat
        // starts at the hand-over (D2); a recorded sit's began at its start and runs on.
        if (e.seat.ride || to === undefined || into && !wasSeen) turn = null;
        else if (!(turn && !differ(turn.to, to) && (!into || sits.has(e.at)))) turn = into ? { at: e.at, from: standingFacingAt(standing, e.at, attained) ?? attained, to } : null;
        ordinary = to ?? ordinary; plan.push({ at: e.at, turn }); continue;
      }
      seated = false;
      if (e.toward === undefined) continue;
      const owned = standingFacingAt(standing, e.at, attained);
      const pending = turn && differ(attained, turn.to);
      if (owned !== null || pending) {
        // A matching native target already turning before the first step retains that original phase.
        if (!turn || !pending || owned !== null && differ(owned, attained) || differ(e.toward, turn.to))
          turn = { at: e.at, from: owned ?? attained, to: e.toward };
      } else if (!wasMoving && wasSeen && differ(e.toward, attained, WALK_START_TURN)) {
        // P5d D3: a walk from rest turns into its travel over the drawing's turn, not in one tick
        turn = { at: e.at, from: attained, to: e.toward };
      } else turn = null;
      ordinary = e.toward;
    }
    plan.push({ at: e.at, turn });
  }
  return t => {
    let last: Turn | null = null;
    for (const e of plan) { if (e.at > t) break; last = e.turn; }
    return last ? turnFrom(last, last.from, t) : null;
  };
}

/** How long a let-go hand hold stays in the take after it ends, µs: the old renderer lowers both arms over it
 *  (mars/viewer/engine/social/hand-hold.ts RELEASE_SECONDS, HAND_STATE_TAIL). */
const HOLD_TAIL = 2_600_000;

/**
 * 0.134 T2 on the old page: body `b`'s hand hold at world time `t`, as the old renderer's `human.handHold` (entry 35),
 * or null. Its hands join from the held move's start (`since`, an absolute take tick) and part from its end (`release`).
 * The pair stand side by side facing one way: the one on the left holds with its right hand, the other with its left.
 */
export function holdState(b: Body, byNode: ReadonlyMap<string, Body>, t: number): { with: string; hand: 'left' | 'right'; since: number; release?: number } | null {
  let h: Gesture | undefined;
  for (const g of b.gestures ?? []) if (g.hold && g.target && g.start <= t && t < g.end + HOLD_TAIL) h = g;
  const other = h?.target ? byNode.get(h.target) : undefined;
  if (!h || !other) return null;
  const p = positionAt(b.samples, h.start), q = positionAt(other.samples, h.start);
  if (!p || !q) return null;
  const f = motionAt(b.samples, h.start, b.heading, b.turns).heading;
  // The partner to the right of the way the body faces (+z of a body facing +x) is held with the right hand.
  const right = Math.cos(f) * (q[2] - p[2]) - Math.sin(f) * (q[0] - p[0]) >= 0;
  const tick = (us: number) => Math.round(us / TICK_US);
  return { with: other.entity, hand: right ? 'right' : 'left', since: tick(h.start), ...(t >= h.end ? { release: tick(h.end) } : {}) };
}

/** The last whole chunk's end tick at or before world time `t` µs. */
export const chunkEnd = (t: number, ticks = TICKS) => Math.floor(t / TICK_US / ticks) * ticks;

/** The static part of every chunk's final state: the world clock and anything else the page reads beside entities. */
export type Frame = { rulesVersion: string; datetime: string | null; renderSceneRef?: unknown };

/**
 * The recorded chunk [fromTick, fromTick + ticks] (TICKS unless given) for these bodies, in the shape the old server streams (mars-take/4).
 * A body with no sample at or before the chunk's end is not in it, nor one the copy stopped placing before it began.
 */
export function chunkOf(bodies: readonly Body[], fromTick: number, frame: Frame, ticks = TICKS, things: readonly Thing[] = [], ladders: readonly Ladder[] = []): RecordedChunk {
  const tracks: Record<string, number[][]> = {}, changes: [number, string, string, unknown][] = [], entities: Record<string, unknown> = {};
  const events: ReturnType<typeof markOf>[] = [];
  const endUs = (fromTick + ticks) * TICK_US;
  const byNode = new Map(bodies.flatMap((b) => (b.node ? [[b.node, b] as const] : [])));
  for (const body of bodies) {
    const gestures = reachesCut(body.gestures, body.seatMoves), b = gestures === body.gestures ? body : { ...body, gestures: gestures as Body['gestures'] };
    if (!b.samples.length || b.samples[0].at > endUs || (b.until !== undefined && fromTick * TICK_US >= b.until)) continue;
    const track: number[][] = [];
    const handoffAt = facingHandoffs(b.samples, b.heading, b.turns, b.standing, b.seatMoves);
    let baseActivity: string | null | undefined;
    let activity = '', speedQ: number | null = -1, heading = b.heading, p: [number, number, number] = b.samples[0].p;
    let pressKey: string | undefined, pointKey: string | undefined, touchKey: string | undefined, otherKey: string | undefined, takenKey: string | undefined, seatMoveKey: string | undefined, spanKey: string | undefined, gestureHand: 'left' | 'right' | null | undefined;
    let juggleKey: string | undefined, onBeat: string | null | undefined, instrument: string | null | undefined;
    let heldSet: HeldSet | undefined;
    let consume: ConsumeMove | undefined;
    let seatH: number | null | undefined, prop: string | null | undefined, partner: string | null | undefined, hold: string | null | undefined, seatIn: string | null | undefined, inSlot: number | undefined;
    // E205: its climbs, drawn on the rungs (frame-gait.ts) while its place is on a ladder's line
    const climbs = climbsOf(b.samples, ladders);
    let on: string | null | undefined, way = 1, holdKey: string | undefined;
    for (let k = 0; k <= ticks; k++) {
      const t = (fromTick + k) * TICK_US;
      // #5585: the body's last chunk says so: the page beams it up from where it was last drawn (WorldFading's
      // leavingBeams). Only a body that leaves the stream has `until`; one that walks away, sits or sleeps has none.
      if (k === 0 && b.until !== undefined && b.until <= endUs) changes.push([0, b.entity, 'leaving', true]);
      p = positionAt(b.samples, t)!;
      const m = motionAt(b.samples, t, heading, b.turns, carryHeading(b.entity, t), b.seatMoves);
      const seatHere = seatNow(b, t);
      heading = m.heading;
      const walking = m.speed >= WALKING;
      // 0.134 B4: a gesture aimed at another body faces it and names it the partner (the old paired poses meet it); a
      // held hand is the old renderer's hand hold with it. An aimed gesture at a thing (B1) turns the standing body
      // toward where its target stood, unless a declared standing slot owns its front. The drawing turns; the body
      // in the world does not. A fixed slot front alone does not establish target-directed arm depiction.
      const g = walking ? null : gestureNow(b.gestures, t), other = g?.target && g.target !== b.node ? byNode.get(g.target) : undefined;
      const op = other ? positionAt(other.samples, t) : null;
      const aim: [number, number] | null = op && !g?.hold ? [op[0], op[2]] : g?.toward && !seatHere ? [g.toward[0], g.toward[1]] : null;
      const ordinary = aim && Math.hypot(aim[0] - p[0], aim[1] - p[2]) > 1 ? Math.atan2(aim[1] - p[2], aim[0] - p[0]) : heading;
      const handoff = aim ? null : handoffAt(t);
      const standing = !seatHere && carryHeading(b.entity, t) === null
        ? standingFacingAt(b.standing, t, handoff ?? ordinary, !walking) ?? handoff : null;
      // P5d D2: seated, the drawing still eases into the seat's facing
      const drawn = standing ?? (seatHere && !seatHere.ride ? handoff ?? ordinary : ordinary);
      // #6491: the partner is the world's: the body its move is aimed at (in pairs, the activity node's partner),
      // never a guess from ids. Dancers on one beat need none to stay in step: each is drawn on the world's beat (`onBeat`).
      const nextPartner = g && !g.hold && other ? other.entity : null;
      if (k < ticks && nextPartner !== (partner ?? null)) { changes.push([k, b.entity, 'partner', nextPartner]); partner = nextPartner; }
      const press = pressAt(b.gestures, t), nextPress = JSON.stringify(press);
      const point = pointAimAt(b.gestures, t), nextPoint = JSON.stringify(point);
      if (k < ticks && nextPoint !== pointKey) { changes.push([k, b.entity, 'pointAim', point]); pointKey = nextPoint; }
      if (k < ticks && nextPress !== pressKey) { changes.push([k, b.entity, 'formPress', press]); pressKey = nextPress; }
      // #8301: where the world says the moving hand touches (a diner's bowl), world metres, for the page to put it there
      const touch = touchAt(b.gestures, t), nextTouch = JSON.stringify(touch);
      if (k < ticks && nextTouch !== (touchKey ?? 'null')) { changes.push([k, b.entity, 'handAt', touch]); touchKey = nextTouch; }
      // #8653: and, while a hand reaches for a thing, where the body's other move has its hand
      const otherTouch = otherTouchAt(b.gestures, t), nextOther = JSON.stringify(otherTouch);
      if (k < ticks && nextOther !== (otherKey ?? 'null')) { changes.push([k, b.entity, 'otherAt', otherTouch]); otherKey = nextOther; }
      const taken = takenAt(b.gestures, t), nextTaken = JSON.stringify(taken);
      if (k < ticks && nextTaken !== (takenKey ?? 'null')) { changes.push([k, b.entity, 'takenAt', taken]); takenKey = nextTaken; }
      // #6028: a one-hand gesture is drawn on the arm its record names; a take whose records name none never names it.
      const hand = gestureHandAt(b.gestures, t);
      if (k < ticks && hand !== (gestureHand ?? null)) { changes.push([k, b.entity, 'gestureHand', hand]); gestureHand = hand; }
      // #8127: as a member of an activity, the move is drawn on the world's beat and not the body's own phase.
      const beat = walking ? null : onBeatAt(b.gestures, t);
      if (k < ticks && beat !== (onBeat ?? null)) { changes.push([k, b.entity, 'onBeat', beat]); onBeat = beat; }
      // #7453: on a line of holds the page draws each hand and foot where the world's record says (hold-line-pose.ts), and
      // no seat clip plays over the climb
      const holdLine = holdLineAt(b.holdClimbs, t), nextLine = holdLine ? JSON.stringify(holdLine) : null;
      if (k < ticks && nextLine !== (holdKey ?? null) && (holdLine !== null || holdKey !== undefined)) { changes.push([k, b.entity, 'holdLine', holdLine]); holdKey = nextLine ?? undefined; }
      // #8013: on the holds, and up the line holding on once climbed: the climb's activity, never its place's posture
      const onHolds = onLineAt(b.holdClimbs, t);
      // P5d D1b: the sit or rise being drawn, so the page plays its clip over the world's record (take-replay.ts)
      const move = holdLine ? null : seatMoveRec(b.seatMoves, t), nextMove = JSON.stringify(move);
      if (k < ticks && nextMove !== seatMoveKey && (move !== null || seatMoveKey !== undefined)) { changes.push([k, b.entity, 'seatMove', move]); seatMoveKey = nextMove; }
      // #5624: the newest one-off gesture, so the page draws its age and its return from the record and the clock only
      const span = gestureSpanRec(b.gestures, t), nextSpan = JSON.stringify(span);
      if (k < ticks && nextSpan !== spanKey && (span !== null || spanKey !== undefined)) { changes.push([k, b.entity, 'gestureSpan', span]); spanKey = nextSpan; }
      const held = holdState(b, byNode, t), nextHold = held ? JSON.stringify(held) : null;
      if (k < ticks && nextHold !== (hold ?? null)) { changes.push([k, b.entity, 'handHold', held]); hold = nextHold; }
      // E205: on a ladder and just off it, the drawing turns to face it and back (climbHeading)
      const climbed = climbs.length && !seatHere ? climbHeading(climbs, b.samples, t, b.heading, drawn) : null;
      track.push([k, Math.round(p[0]), Math.round(p[1]), Math.round(p[2]), Math.round((climbed ?? drawn) * ANG_Q)]);
      if (k === 0) { changes.push([0, b.entity, 'present', true], [0, b.entity, 'level', 0]); if (b.look) changes.push([0, b.entity, 'body', b.look]); }
      // #5064: a juggle is one record on the body from its start until its hands are down (juggle.ts draws the balls
      // and the hands from it and the clock); while its balls are in the air the set is not also drawn in the hand.
      const juggle = walking ? null : juggleAt(b.gestures, t), nextJuggle = juggle ? JSON.stringify(juggle) : null;
      if (k < ticks && nextJuggle !== (juggleKey ?? null) && (juggle !== null || juggleKey !== undefined)) { changes.push([k, b.entity, 'juggleV1', juggle]); juggleKey = nextJuggle ?? undefined; }
      const seat = walking ? null : seatHere, nextSeat = seat && !seat.ride ? seat.height / POS_Q : null;
      const nextProp = juggle && juggleBallsOut(juggle, fromTick + k) ? null : heldAt(b.held, t);
      if (k < ticks && nextSeat !== (seatH ?? null)) { changes.push([k, b.entity, 'seatHeight', nextSeat]); seatH = nextSeat; }
      // #6812: the thing whose slot holds the body (the world's newest sample's), by the page's id: the page draws the body
      // in that thing's drawn frame (its bob and roll), so a boat does not rock through its rider
      const nextSeatIn = seatAt(b.samples, t)?.in ?? null;
      if (k < ticks && nextSeatIn !== (seatIn ?? null) && (nextSeatIn !== null || seatIn !== undefined)) { changes.push([k, b.entity, 'seatIn', nextSeatIn]); seatIn = nextSeatIn; }
      // #5979, #7796: whether the world's newest sample holds the body at a slot's point, a seat's or a standing place's
      // (a ride's place too, #7821), which says which height its pose carries (recorded-body.ts poseLift): the slot's,
      // not its hover. The world moves it into or out of the slot in one tick and
      // the page blends the track between ticks, so this is a keyframe of 0 or 1 that the page blends the same way
      // (INTERP_FIELDS): the tick before a change holds the old value, and the drawn ground point never steps.
      const nowIn = atSlotAt(b.samples, t), nextIn = atSlotAt(b.samples, t + TICK_US);
      if (k < ticks && (nowIn !== inSlot || nextIn !== nowIn)) { changes.push([k, b.entity, 'inSlot', nowIn]); inSlot = nowIn; }
      if (k < ticks && nextProp !== prop && (nextProp !== null || prop !== undefined)) { changes.push([k, b.entity, 'prop', nextProp]); prop = nextProp; }
      const nextConsume = consumeAt(b.consumes, t);
      if (k < ticks && nextConsume !== consume) { changes.push([k, b.entity, 'consumeMove', nextConsume]); consume = nextConsume; }
      const nextHeldSet = heldEntriesAt(b.heldEntries, t);
      if (k < ticks && nextHeldSet !== heldSet) { changes.push([k, b.entity, 'heldEntries', nextHeldSet]); heldSet = nextHeldSet; }
      // A gesture plays where the body stands; seated or lying it keeps its posture (the old poses are standing ones).
      const posture = postureOf(seat);
      const nextBase = posture === 'sit' ? 'sit' : null;
      if (k < ticks && nextBase !== baseActivity) { changes.push([k, b.entity, 'baseActivity', nextBase]); baseActivity = nextBase; }
      const climb = climbs.length ? climbAt(climbs, b.samples, t) : null;
      if (climb?.way) way = climb.way;
      const nextOn = climb?.on ?? null;
      if (k < ticks && nextOn !== (on ?? null)) { changes.push([k, b.entity, 'on', nextOn]); on = nextOn; }
      const nextActivity = climb ? way > 0 ? 'climb-up' : 'climb-down' : onHolds ? onHolds.up ? 'climb-up' : 'climb-down' : walking ? 'walk' : posture === 'sit' ? g?.activity && SEATED_GESTURES.has(g.activity) ? g.activity : posture : posture ?? g?.activity ?? 'idle';
      if (nextActivity !== activity && k < ticks) { changes.push([k, b.entity, 'activity', nextActivity]); activity = nextActivity; }
      // #8134: playing music, the instrument is the one it sits at, or the one in its hand (the music pose draws it).
      // A card player's cards are the hand the world puts in its hand (#8219), drawn from heldEntries like any held thing.
      const nextInstrument = nextActivity === 'play-music' ? instrumentOf(seat?.of) ?? instrumentOf(prop ?? undefined) : null;
      if (k < ticks && nextInstrument !== (instrument ?? null) && (nextInstrument !== null || instrument !== undefined)) { changes.push([k, b.entity, 'instrument', nextInstrument]); instrument = nextInstrument; }
      const q = walking ? Math.round(m.speed * SPEED_Q) : null;
      if (k < ticks && (q === null ? speedQ !== null : speedQ === null || Math.abs(q - speedQ) > 2)) { changes.push([k, b.entity, 'speed', q]); speedQ = q; }
    }
    tracks[b.entity] = thin(track);
    for (const l of b.said ?? []) if (l.tick >= fromTick && l.tick < fromTick + ticks) events.push(markOf(l, fromTick));
    entities[b.entity] = {
      id: b.entity, def: 'human', kind: 'human', label: b.name, ...(b.look ? { body: b.look } : {}),
      pose: { p: [p[0] / POS_Q, p[1] / POS_Q, p[2] / POS_Q], yaw: heading },
      provenance: { origin: 'simulation', confidence: 'hypothetical' },
      human: { activity: activity || 'idle', level: 0, soul: b.soul, ...(speedQ !== null && speedQ >= 0 ? { speed: speedQ / SPEED_Q } : {}),
        ...(seatH ? { seatHeight: seatH } : {}), ...(prop ? { prop } : {}), ...(on ? { on } : {}) },
    };
  }
  for (const th of things) {
    const track: number[][] = [];
    let last: { p: [number, number, number]; yaw: number } | null = null;
    for (let k = 0; k <= ticks; k++) {
      const here = th.at((fromTick + k) * TICK_US);
      if (!here) continue;
      last = here;
      track.push([k, Math.round(here.p[0]), Math.round(here.p[1]), Math.round(here.p[2]), Math.round(here.yaw * ANG_Q)]);
    }
    if (!last) continue;
    tracks[th.entity] = thin(track);
    changes.push([0, th.entity, 'present', true]);
    const p: [number, number, number] = [last.p[0] / POS_Q, last.p[1] / POS_Q, last.p[2] / POS_Q];
    const fixture = FIXTURES[th.def];
    entities[th.entity] = { id: th.entity, def: fixture ?? th.def, kind: fixture ? 'fixture' : 'vehicle', label: th.label, pose: { p, yaw: last.yaw },
      provenance: { origin: 'simulation', confidence: 'hypothetical' }, ...(th.carrier ? { carrier: { contract: 'carrier-state/1', home: p } } : {}) };
  }
  changes.sort((a, b) => a[0] - b[0]);
  events.sort((a, b) => a.t - b.t);
  const id = `v2-${fromTick}`;
  return {
    fromTick, toTick: fromTick + ticks,
    take: {
      schema: 'mars-take/4', id, baselineStateHash: `v2-state-${fromTick}`, finalStateHash: `v2-state-${fromTick + ticks}`,
      rulesVersion: frame.rulesVersion, ...(frame.renderSceneRef ? { renderSceneRef: frame.renderSceneRef } : {}),
      dt: DT, startTick: fromTick, ticks: ticks, keyframeEvery: ticks,
      tracks, changes, events, removed: [], entities0: {},
      finalState: { tick: fromTick + ticks, entities, regions: {}, env: { datetime: frame.datetime } },
    },
  };
}

/** P5d: a recorded sit's seat, the body's first seated sample from its start to a tick after its contact. */
function sitSeat(s: readonly WorldSample[], m: SeatMove): WorldSample | null {
  for (const x of s) {
    if (x.at < m.start) continue;
    if (x.at > m.contact + TICK_US) break;
    if (x.seat) return x;
  }
  return null;
}

/**
 * The seat the body is drawn in at t (P5d D1b): its sample's, except that a recorded sit is drawn seated (its clip
 * playing) from the sit's start, in the seat it reaches, once that seat's sample is here; and a recorded rise is drawn
 * risen (its clip playing) from the rise's start, while the body is still in its seat.
 */
function seatNow(b: Pick<Body, 'samples' | 'seatMoves'>, t: number): Seat | null {
  let m: SeatMove | undefined;
  for (const x of b.seatMoves ?? []) { if (x.start > t) break; m = x; }
  // a move stays live to a tick past its contact: the world's hand-over sample (into the seat, or onto the floor) may
  // come a tick after the record's contact, and the drawing must not flicker back for that tick
  const live = m && t <= m.contact + TICK_US && (m.cut === undefined || t < m.cut);
  const seat = seatAt(b.samples, t);
  // a rise out of a bed (a lying slot) keeps today's timing: the early change is for the seat clips (D1b)
  if (live && m!.kind === 'rise') return seat?.lie ? seat : null;
  if (seat || !live || m!.kind !== 'sit') return seat;
  return sitSeat(b.samples, m!)?.seat ?? null;
}

/** P5d: the newest seat move begun by t as the take records it (world µs): `land` is where its clip ends, the rise's
 *  landing (the world's, else C + RISE_GLIDE) or the sit's end. */
function seatMoveRec(moves: readonly SeatMove[] | undefined, t: number): { kind: SeatMove['kind']; start: number; contact: number; land: number; cut?: number } | null {
  let m: SeatMove | undefined;
  for (const x of moves ?? []) { if (x.start > t) break; m = x; }
  if (!m) return null;
  return { kind: m.kind, start: m.start, contact: m.contact, land: m.kind === 'rise' ? riseLand(m) : m.end, ...(m.cut !== undefined && m.cut <= t ? { cut: m.cut } : {}) };
}

/** #5624: how long a one-off gesture's record stays in the take after its end, µs: its return to rest
 *  (activity-poses.ts GESTURE_RETURN, 0.5 s). */
export const GESTURE_SPAN_TAIL = 500_000;
const ONE_OFF: ReadonlySet<string> = new Set(Object.values(GESTURES).filter((a) => !LOOPS.has(a)));
/** #5624: the newest one-off gesture begun by t (a drawn move that does not loop), world µs: its activity, its start and
 *  its end (cut where it was interrupted), from its start until GESTURE_SPAN_TAIL after its end; else null. Pure. */
export function gestureSpanRec(gestures: readonly Gesture[] | undefined, t: number): { activity: string; start: number; end: number } | null {
  let g: Gesture | undefined;
  for (const x of gestures ?? []) if (x.start <= t && x.activity && !x.hold && ONE_OFF.has(x.activity)) g = x;
  return g && t < g.end + GESTURE_SPAN_TAIL ? { activity: g.activity!, start: g.start, end: g.end } : null;
}

/** #8127: a gesture the world starts on its own beat, because the body does it as a member of an activity (`onBeat`);
 *  `recorded`: the end its record gave, before it was held to the beat (`heldToBeat`). */
export type BeatGesture = Gesture & { onBeat?: true; recorded?: number };
/** #8127: the world's beat in world µs: 120 a minute from world time 0 (`Tempo::per_minute(0, 0, 120)`, replica). The
 *  stream names no tempo; a member's move starts only on a tick that crossed a whole beat (worldd `answers.rs`). */
export const BEAT_US = 500_000;
/** #8127: a member's move held to the next whole beat after its record's end, the soonest the world can start it again:
 *  so a member between two repeats (jumping jacks: 4.2 s a set, one every 4.5 s) goes on in step with the others instead
 *  of dropping to rest for the rest of the beat. The record's own end is kept: a run that ends before it (the body
 *  left) cuts the move there, as for any other. */
export function heldToBeat(g: Gesture): BeatGesture {
  return { ...g, onBeat: true, recorded: g.end, end: Math.ceil(g.end / BEAT_US) * BEAT_US };
}
/** #8127: how long past its end a member's move is still said to be on the beat, µs: past the crossfade out of it, and
 *  the beat at most until the world repeats it. */
const ON_BEAT_TAIL = 1_000_000;
/** #8127: the activity of the newest move begun by t, when the body does it on the world's beat as a member of an
 *  activity (bridge.ts marks it), until ON_BEAT_TAIL after its end; else null. Pure. */
export function onBeatAt(gestures: readonly BeatGesture[] | undefined, t: number): string | null {
  let g: BeatGesture | undefined;
  // #8653: a reach (the page's own, around a take or a put) is no move of the world's: the other hand goes on with its own,
  // on the beat as before. Named for the reach, that hand's motion was drawn at another moment of its turn, and jumped
  for (const x of gestures ?? []) if (x.start <= t && x.activity && x.activity !== REACH) g = x;
  return g?.onBeat && t < g.end + ON_BEAT_TAIL ? g.activity : null;
}

/** #5979, #7796, #7821: 1 when the newest sample at or before t holds the body at a slot's point (a seat's, a bed's, a
 *  standing place's or a ride's), else 0. */
function atSlotAt(s: readonly WorldSample[], t: number): number {
  let x: WorldSample | undefined;
  for (const y of s) { if (y.at > t) break; x = y; }
  return x && (x.atSlot || x.seat) ? 1 : 0;
}

/** The seat of the newest sample at or before t (none before the first). */
function seatAt(s: readonly WorldSample[], t: number): Seat | null {
  let seat: Seat | null = null;
  for (const x of s) { if (x.at > t) break; seat = x.seat ?? null; }
  return seat;
}

/** Drops samples equal to both neighbours (a body standing still), keeping the first and the last. */
function thin(track: number[][]): number[][] {
  const same = (a: number[], b: number[]) => a[1] === b[1] && a[2] === b[2] && a[3] === b[3] && a[4] === b[4];
  return track.filter((x, i) => i === 0 || i === track.length - 1 || !same(track[i - 1], x) || !same(x, track[i + 1]));
}
