// Camera C09 (#5349, tracking #5340 §4.4 "slack", §4.8): the executor, the motion layer under the Follow planner
// (planner/planner.ts). The planner says which shot; this says how the camera gets there and where it looks. No
// search and no decisions about shots. Plain arithmetic over plain data: no page, no three.js, no clock.
//
// - **Where the camera stands.** It rides on a carrier that follows the subject's centre through a soft spring, so
//   a start, a stop or a turn of the subject reaches the camera a moment later and rounder (slack in place). A
//   travelling shot is a bearing, a distance and a height round the carrier; a hold is a place.
// - **A change of shot** is a blend or a cut (§4.8). A blend takes each of those numbers from where it is, at the
//   speed and acceleration it has, to the new shot's, at rest, in one curve (a quintic) of BLEND seconds: long
//   enough to keep under the speed and acceleration limits, never under 1.5 s. When that needs more than 3 s (the
//   views are not near), or the way between them is not clear on the map, the change is a hard cut, if the limiter
//   has one to give; when it has none the camera makes the same move slowly ("slow").
// - **The cut limiter** (Follow): at most two a minute, at least 8 s apart. The planner asks it before choosing a
//   cut (`cuts.available`), and every cut is recorded here, whoever chose it.
// - **Where it looks** is eased apart from where it stands. The look is a yaw and a pitch. The subject may drift
//   inside a soft zone round the middle of the safe area (the part of the frame no panel covers: on a phone, the
//   part above the Soul card) before the look answers; outside it, the look follows through a spring under a speed
//   and an acceleration limit. The followed body's head is kept inside the safe area: by the eased look where that
//   is enough, and at once where it is not.
import { springStep } from '../camera-spring.ts';
import { aimHeight, DEG, eyeOf, OVER_GROUND, ROOM, sideOf, wrap, type Shot, type Space } from './planner/shots.ts';
import type { Subject, Vec3 } from './planner/subject.ts';

/** The part of the frame nothing covers, in the frame's own units: -1 to 1 across and up. */
export type Safe = { left: number; right: number; bottom: number; top: number };
/** The camera's lens as the page draws it: vertical field of view (degrees) and aspect of the whole frame. */
export type Lens = { fov: number; aspect: number; safe?: Safe | null };
export type Change = 'blend' | 'cut' | 'slow';

const WHOLE: Safe = { left: -1, right: 1, bottom: -1, top: 1 };
const safeOf = (lens: Lens): Safe => { const s = lens.safe; return s && s.right - s.left > 0.1 && s.top - s.bottom > 0.1 ? s : WHOLE; };

/** The safe area of a canvas `width` by `height` (CSS pixels) with panels covering its edges; null when nothing shows. */
export function safeArea(width: number, height: number, insets?: { top?: number; right?: number; bottom?: number; left?: number } | null): Safe | null {
  if (!(width > 0 && height > 0)) return null;
  const edge = (v: number | undefined, most: number) => Math.min(most, Math.max(0, Number.isFinite(v) ? v! : 0));
  const safe = { left: (2 * edge(insets?.left, width)) / width - 1, right: 1 - (2 * edge(insets?.right, width)) / width, bottom: (2 * edge(insets?.bottom, height)) / height - 1, top: 1 - (2 * edge(insets?.top, height)) / height };
  return safe.right - safe.left > 0.1 && safe.top - safe.bottom > 0.1 ? safe : null;
}

/** The lens of the safe area alone: what the planner sizes its shots for, so the subject fits the part that shows. */
export function visibleLens(lens: Lens): { fov: number; aspect: number } {
  const s = safeOf(lens), w = (s.right - s.left) / 2, h = (s.top - s.bottom) / 2;
  return { fov: (2 * Math.atan(Math.tan((lens.fov * DEG) / 2) * h)) / DEG, aspect: (lens.aspect * w) / h };
}

export const MOTION = {
  /** A blend's length, seconds: least and most. A change that needs longer under the limits is not "near". */
  blendMin: 1.5, blendMax: 4,
  /** Peak speeds of a move: turning round the subject (rad/s) and along that arc (m/s), in distance, in height,
   *  and to a hold's place (m/s). */
  turn: 30 * DEG, arc: 2.8, reach: 2, rise: 0.8, slide: 4, // (C17: 38° and 4 m/s took a camera 10 m off a walker round it at 5 to 9 m/s, a whip)
  /** …and in distance and to a hold's place while the subject is aboard a ride (m/s): by its rider a camera that
   *  closes or opens half a metre in 0.3 s is the jolt the reel counts, the "juts in and out" of rides. */
  aboard: 1.2, aboardRise: 0.5,
  /** Peak accelerations of a move: the same five, a second. */
  turnAccel: 60 * DEG, arcAccel: 3, reachAccel: 3, riseAccel: 1.2, slideAccel: 3,
  /** A slow move (a cut was the answer and none was to be had) takes at most this long. */
  slowMost: 8,
  /** Cuts in Follow (§4.8): seconds apart, most in a minute. */
  cutGap: 8, cutsPerMinute: 2,
  /** A cut the executor chooses (in place of a far move): only when none was made for this long, so the planner
   *  keeps one for a view that fails; and only for this change of bearing, or of size, at least. */
  cutQuiet: 30, cutAngle: 30 * DEG, cutSize: 1.3,
  /** The carrier's spring period, seconds: how softly the camera's place follows the subject's. */
  carry: 1.0, // (C12: 0.7 copied a walker's every sidestep into the camera's path: the reversals the scorecard counts)
  /** …and on a ride (C12): the camera moves as the ride does. With the soft spring it fell 2 m under a climbing balloon
   *  and caught up when the climb ended, and swayed against its rider all the way. */
  carryRide: 0.3,
  /** Slack: the share of the safe area's half width and half height the subject may drift from its middle. */
  slackX: 0.14, slackY: 0.1,
  /** The whole body is kept this far inside the safe area where it fits (the head where it does not); the head is
   *  put back at once when it is nearer the edge than `edge`. Units of the frame's half size. */
  inside: 0.08, edge: 0.03,
  /** Lead room (C15, §3): a subject that travels across the frame sits this share of the safe area's half width
   *  back from its middle, on the side it comes from, in full at `leadSpeed` m/s across; eased over `leadEase` s. */
  lead: 0.2, leadSpeed: 1, leadEase: 1.2,
  /** A shot's own slow move (`Shot.over`: an arc, a push, the way down from a high wide) may sink this fast at its
   *  peak (m/s): a move down from a wide is no climb. Up, it keeps `rise`. */
  overRise: 1.6,
  /** The look: spring period (s), most speed (rad/s) and acceleration (rad/s²). */
  lookPeriod: 0.8, lookSpeed: 90 * DEG, lookAccel: 150 * DEG,
  /** The period is for a frame at least this wide (the tangent of its half width); a narrower one has a shorter
   *  period in proportion, down to `lookQuick` of it. */
  lookWide: 0.4, lookQuick: 0.45,
};

/** The cut measure (§4.8): two eyes on one subject `c` frame it clearly unlike each other when their bearings round it
 *  differ by MOTION.cutAngle or more, or their distances by a factor of MOTION.cutSize or more. The planner's fresh shot
 *  and Broadcast's bound 4 (#6507) both use it. */
export function clearlyUnlike(c: readonly number[], a: readonly number[], b: readonly number[]): boolean {
  const w = (x: number) => Math.atan2(Math.sin(x), Math.cos(x));
  const turn = Math.abs(w(Math.atan2(a[2] - c[2], a[0] - c[0]) - Math.atan2(b[2] - c[2], b[0] - c[0])));
  const da = Math.hypot(a[0] - c[0], a[1] - c[1], a[2] - c[2]), db = Math.hypot(b[0] - c[0], b[1] - c[1], b[2] - c[2]);
  return turn >= MOTION.cutAngle || Math.max(da, db) >= MOTION.cutSize * Math.max(1e-3, Math.min(da, db));
}

/** Follow's cuts (§4.8): at most `cutsPerMinute` in any minute, at least `cutGap` seconds apart. One history for
 *  the camera's life: starting again does not hand out new cuts. */
export class CutLimiter {
  private at: number[] = [];
  /** Whether a cut may be made at `t`; with `quiet`, only when none was made in the last `quiet` seconds. */
  available(t: number, quiet = 0): boolean {
    this.at = this.at.filter((c) => c > t - 60 && c <= t);
    const last = this.at[this.at.length - 1];
    return this.at.length < MOTION.cutsPerMinute && (last === undefined || (t - last >= MOTION.cutGap && t - last >= quiet));
  }
  /** Whether a cut may be made at `t` for a view that has no clear way to its next (C12): the spacing holds, the
   *  count a minute does not, since the other answers are a camera that stays blind or one that goes through a wall. */
  urgent(t: number): boolean { const last = this.at[this.at.length - 1]; return last === undefined || t < last || t - last >= MOTION.cutGap; }
  record(t: number): void { this.at.push(t); }
  /** C21 fix round: a cut made elsewhere at `t` (Broadcast's one cut clock), counted unless one within half a second
   *  of it is already counted (the same cut, seen twice). */
  seen(t: number): void { if (!this.at.some((c) => Math.abs(c - t) < 0.5)) { this.at.push(t); this.at.sort((a, b) => a - b); } }
}

/** Seconds a change of `by` needs to keep under a peak speed and a peak acceleration on the blend's curve (which
 *  peaks at 1.875 times its mean speed, and at 5.77 · by / T² in acceleration). */
const needs = (by: number, speed: number, accel: number) => Math.max((1.875 * Math.abs(by)) / speed, Math.sqrt((5.7735 * Math.abs(by)) / accel));

/** One eased number: it goes from where it is, at the speed and acceleration it has, to a goal, at rest, in a given
 *  time, along the quintic that fits those six values. Told to go elsewhere on the way, it goes on from its state,
 *  so its place, speed and acceleration never step. */
class Eased {
  x = 0; v = 0; a = 0;
  private c3 = 0; private c4 = 0; private c5 = 0; private x0 = 0; private v0 = 0; private a0 = 0;
  private T = 0; private at = 0; private goal = 0;
  set(x: number, v = 0): void { this.x = this.goal = x; this.v = v; this.a = 0; this.T = 0; }
  go(goal: number, T: number): void {
    const D = goal - this.x, v = this.v, a = this.a;
    this.goal = goal;
    if (Math.abs(D) < 1e-9 && Math.abs(v) < 1e-9 && Math.abs(a) < 1e-9) { this.T = 0; this.x = goal; this.v = this.a = 0; return; }
    this.x0 = this.x; this.v0 = v; this.a0 = a; this.T = T; this.at = 0;
    this.c3 = (20 * D - 12 * v * T - 3 * a * T * T) / (2 * T ** 3);
    this.c4 = (-30 * D + 16 * v * T + 3 * a * T * T) / (2 * T ** 4);
    this.c5 = (12 * D - 6 * v * T - a * T * T) / (2 * T ** 5);
  }
  step(dt: number): void {
    if (!(this.T > 0)) return;
    const t = this.at = Math.min(this.T, this.at + dt);
    if (t >= this.T) { this.x = this.goal; this.v = this.a = 0; this.T = 0; return; }
    const { c3, c4, c5 } = this;
    this.x = this.x0 + t * (this.v0 + t * (this.a0 / 2 + t * (c3 + t * (c4 + t * c5))));
    this.v = this.v0 + t * (this.a0 + t * (3 * c3 + t * (4 * c4 + t * 5 * c5)));
    this.a = this.a0 + t * (6 * c3 + t * (12 * c4 + t * 20 * c5));
  }
}

const clamp = (v: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, v));
/** A head's radius, metres (the scorecard's). */
const HEAD = 0.13;
const tmp: Vec3 = [0, 0, 0];

/** The rig: where the camera is and where it looks, and how both get to where the shot wants them. */
export class Rig {
  eye: Vec3 = [0, 0, 0];
  vel: Vec3 = [0, 0, 0];
  readonly cuts = new CutLimiter();
  /** Changes of shot so far, by how they were made; and looks set at once to keep the head in. */
  readonly counts = { start: 0, blend: 0, cut: 0, slow: 0, headKept: 0 };
  private mode: 'none' | 'travel' | 'hold' = 'none';
  private running: Shot | null = null;
  // travelling: bearing, distance and height round the carrier
  private readonly b = new Eased(); private readonly d = new Eased(); private readonly h = new Eased();
  // holding: the place, before the lift over the ground
  private readonly p = [new Eased(), new Eased(), new Eased()];
  // the carrier: the subject's centre through a spring
  private k: Vec3 = [0, 0, 0]; private kv: Vec3 = [0, 0, 0]; private hasK = false;
  private lift = 0; private vlift = 0;
  private aim = 0; private vaim = 0;
  private yaw = 0; private pitch = 0; private vyaw = 0; private vpitch = 0; private looking = false;
  private lead = 0;
  /** The line of action (the planner sets it each frame): a cut the executor chooses itself does not cross it. */
  line: number | null = null;
  /** Set by the planner while a cut is about to come from elsewhere (a room's, a beat's): the executor makes none of
   *  its own meanwhile, and moves slowly instead. */
  calm = false;

  reset(): void { this.mode = 'none'; this.running = null; this.hasK = false; this.looking = false; this.lift = this.vlift = 0; this.lead = 0; }

  /** Start from a camera that is already somewhere (the page's view when Follow begins), looking at `look`. */
  adopt(eye: Vec3, look?: Vec3): void {
    this.eye = [eye[0], eye[1], eye[2]]; this.vel = [0, 0, 0]; this.mode = 'none';
    const dx = look ? look[0] - eye[0] : 0, dy = look ? look[1] - eye[1] : 0, dz = look ? look[2] - eye[2] : 0, flat = Math.hypot(dx, dz);
    if (flat > 1e-6) { this.yaw = Math.atan2(dz, dx); this.pitch = Math.atan2(dy, flat); this.vyaw = this.vpitch = 0; this.looking = true; }
  }

  /** The carrier where it rides in a steady walk: behind the centre by the spring's lag. */
  private settle(s: Subject): void {
    const lag = (s.kind === 'ride' ? MOTION.carryRide : MOTION.carry) / Math.PI, c = s.centre;
    this.k = [c[0] - s.vel[0] * lag, c[1], c[2] - s.vel[1] * lag]; this.kv = [s.vel[0], 0, s.vel[1]]; this.hasK = true;
  }

  /** Set the camera down in `shot` at once: a cut, recorded with the limiter. The first shot after `reset` (Follow
   *  begins, or the subject was found somewhere else) is a start, not a cut between shots: the limiter does not count it. */
  cut(t: number, shot: Shot, s: Subject): void {
    if (this.running) { this.cuts.record(t); this.counts.cut++; } else this.counts.start++;
    this.settle(s);
    eyeOf(shot, this.k[0], this.k[1], this.k[2], this.eye);
    this.vel = shot.anchor ? [0, 0, 0] : [this.kv[0], 0, this.kv[2]];
    this.mode = 'none'; this.lift = this.vlift = 0; this.looking = false;
    this.begin(shot, 0);
  }

  /** #5389: the viewer's hand changed the running shot (a drag or a zoom in Follow): its numbers are set at once, with
   *  no blend, so the next frame shows the view the hand made. It is no cut: the limiter does not count it. */
  steer(shot: Shot): void { this.begin(shot, 0); }

  /** Bearing, distance and height of the camera round the carrier as it was `dt` ago, and their speeds (this
   *  frame's step then carries the camera on from there, with no step in its speed). */
  private toTravel(dt: number): void {
    const k = this.k, kv = this.kv;
    const rx = this.eye[0] - (k[0] - kv[0] * dt), rz = this.eye[2] - (k[2] - kv[2] * dt), d = Math.hypot(rx, rz) || 1e-3;
    const vx = this.vel[0] - kv[0], vz = this.vel[2] - kv[2];
    this.b.set(Math.atan2(rz, rx), (rx * vz - rz * vx) / (d * d)); this.d.set(d, (rx * vx + rz * vz) / d);
    this.h.set(this.eye[1] - this.lift - (k[1] - kv[1] * dt), this.vel[1] - kv[1]);
    this.mode = 'travel';
  }

  /** Point the numbers at `shot`, to arrive in `T` seconds (0: they are there already, after a cut). */
  private begin(shot: Shot, T: number, dt = 0): void {
    this.running = shot;
    if (shot.anchor) {
      if (this.mode !== 'hold') { this.p[0].set(this.eye[0], this.vel[0]); this.p[1].set(this.eye[1] - this.lift, this.vel[1]); this.p[2].set(this.eye[2], this.vel[2]); this.mode = 'hold'; }
      for (let i = 0; i < 3; i++) if (T > 0) this.p[i].go(shot.anchor[i], T); else this.p[i].set(shot.anchor[i]);
    } else {
      if (this.mode !== 'travel') this.toTravel(dt);
      const want = shot.frame + shot.az;
      if (T > 0) { this.b.go(this.b.x + wrap(want - this.b.x), T); this.d.go(shot.dist, T); this.h.go(shot.height, T); }
      else { this.b.set(want); this.d.set(shot.dist); this.h.set(shot.height); }
    }
  }

  /** A new shot: blend to it when it is near and the way is clear on the map; else cut, when a cut is to be had;
   *  else make the move slowly. */
  private change(t: number, dt: number, shot: Shot, s: Subject, space: Space): Change {
    const M = MOTION, k = this.k, e = this.eye, to = eyeOf(shot, k[0], k[1], k[2], tmp);
    const b0 = Math.atan2(e[2] - k[2], e[0] - k[0]), d0 = Math.hypot(e[0] - k[0], e[2] - k[2]), h0 = e[1] - k[1];
    const b1 = Math.atan2(to[2] - k[2], to[0] - k[0]), d1 = Math.hypot(to[0] - k[0], to[2] - k[2]), h1 = to[1] - k[1];
    const db = d0 > 1e-3 && d1 > 1e-3 ? wrap(b1 - b0) : 0;
    let T: number, slow: number, clear = true;
    const crosses = sideOf(this.line, b0) * sideOf(this.line, b1) < 0;
    // a ride's shots stand at any height (no eye-level band), so aboard a ride every move keeps the rise limit, a slide
    // to a standing camera and a slow move too (a slide went 3 m up in 2 s to a carousel's high view, a forced climb);
    // and it comes nearer or draws back gently, however long that takes
    const aboard = s.kind === 'ride' || !!s.rider, up = aboard ? needs(to[1] - e[1], M.aboardRise, M.riseAccel) : 0;
    if (shot.anchor) {
      const far = Math.hypot(to[0] - e[0], to[1] - e[1], to[2] - e[2]);
      T = slow = Math.max(up, needs(far, aboard ? M.aboard : M.slide, M.slideAccel));
      clear = space.sight(e[0], e[1], e[2], to[0], to[1], to[2]) !== 1 && space.clearance((e[0] + to[0]) / 2, (e[1] + to[1]) / 2, (e[2] + to[2]) / 2, 1) >= ROOM;
    } else {
      const mid = Math.max(1, (d0 + d1) / 2);
      slow = Math.max(needs(db, Math.min(M.turn, M.arc / mid), Math.min(M.turnAccel, M.arcAccel / mid)), needs(d1 - d0, aboard ? M.aboard : M.reach, M.reachAccel), needs(h1 - h0, h1 < h0 ? M.overRise : M.rise, M.riseAccel));
      T = Math.max(slow, needs(h1 - h0, M.rise, M.riseAccel));
      // the way: the arc the blend rides, at four places, each with room and in sight of the one before
      let px = e[0], py = e[1], pz = e[2];
      for (let i = 1; i <= 4 && clear; i++) {
        const u = i / 4, b = b0 + db * u, d = d0 + (d1 - d0) * u, x = k[0] + Math.cos(b) * d, y = k[1] + h0 + (h1 - h0) * u, z = k[2] + Math.sin(b) * d;
        clear = space.sight(px, py, pz, x, y, z) !== 1 && (i === 4 || space.clearance(x, y, z, 1) >= ROOM);
        px = x; py = y; pz = z;
      }
    }
    // a shot's own slow move (C15): as long as the shot says, longer where the limits ask it; only by a clear way
    if (shot.over && clear) { this.begin(shot, Math.max(shot.over, slow), dt); this.counts.blend++; return 'blend'; }
    if (T <= M.blendMax && clear) { this.begin(shot, Math.max(M.blendMin, T), dt); this.counts.blend++; return 'blend'; }
    const size = d0 > 1e-3 ? Math.max(d1 / d0, d0 / Math.max(d1, 1e-3)) : Infinity;
    // (C15: a cut of the executor's own keeps to its side of the line of action; across it the camera moves, slowly)
    if ((Math.abs(db) >= M.cutAngle || size >= M.cutSize) && (!this.running || (this.cuts.available(t, M.cutQuiet) && !crosses && !this.calm))) { this.cut(t, shot, s); return 'cut'; }
    // the way is not clear on the map and the limiter has no cut to give: a cut all the same, once the spacing allows
    // (C12: the slow move went through buildings in Eden's streets)
    if (!clear && this.running && this.cuts.urgent(t)) { this.cut(t, shot, s); return 'cut'; }
    this.begin(shot, clamp(T, M.blendMin, aboard ? Math.max(M.slowMost, T) : M.slowMost), dt); this.counts.slow++;
    return 'slow';
  }

  /** One frame. `head` and `feet` are the followed body's. `change` says how a new shot was taken up, when one was. */
  step(t: number, dt: number, shot: Shot, s: Subject, space: Space, lens: Lens, head: Vec3, feet: Vec3): { eye: Vec3; look: Vec3; change: Change | null } {
    const c = s.centre, M = MOTION;
    if (!this.hasK) this.settle(s);
    else for (let i = 0; i < 3; i++) { const r = springStep(this.k[i], this.kv[i], c[i], s.kind === 'ride' ? M.carryRide : M.carry, dt); this.k[i] = r.x; this.kv[i] = r.v; }
    const change = shot !== this.running ? this.change(t, dt, shot, s, space) : null;
    const before: Vec3 = [this.eye[0], this.eye[1], this.eye[2]], k = this.k;
    if (this.mode === 'hold') {
      for (let i = 0; i < 3; i++) { this.p[i].step(dt); this.eye[i] = this.p[i].x; }
    } else {
      this.b.step(dt); this.d.step(dt); this.h.step(dt);
      this.eye[0] = k[0] + Math.cos(this.b.x) * this.d.x; this.eye[1] = k[1] + this.h.x; this.eye[2] = k[2] + Math.sin(this.b.x) * this.d.x;
    }
    // never under the ground: the lift over it eases in and out
    const need = Math.max(0, space.groundAt(this.eye[0], this.eye[2]) + OVER_GROUND - this.eye[1]);
    const l = springStep(this.lift, this.vlift, need, 0.8, dt); this.lift = Math.max(l.x, need - 0.3); this.vlift = l.v;
    this.eye[1] += this.lift;
    if (change !== 'cut' && dt > 0) for (let i = 0; i < 3; i++) this.vel[i] = (this.eye[i] - before[i]) / dt;
    const aim = aimHeight(s);
    if (!this.looking) { this.aim = aim; this.vaim = 0; }
    else { const a = springStep(this.aim, this.vaim, aim, 1.2, dt); this.aim = a.x; this.vaim = a.v; }
    // lead room: the subject sits back from the middle by how fast it crosses the frame; and a shot may set it low
    const across = (-s.vel[0] * Math.sin(this.yaw) + s.vel[1] * Math.cos(this.yaw)) / M.leadSpeed, wantLead = this.looking && s.moving && s.kind !== 'ride' ? -M.lead * clamp(across, -1, 1) : 0;
    this.lead += (wantLead - this.lead) * (1 - Math.exp(-dt / M.leadEase));
    const look = this.frame(dt, [c[0], c[1] + this.aim, c[2]], head, feet, lens, this.lead, shot.drop ?? 0);
    return { eye: [this.eye[0], this.eye[1], this.eye[2]], look, change };
  }

  /** Where `p` shows in the frame under the look as it is: across and up, -1 to 1 (NaN behind the camera). */
  private shows(p: Vec3, tx: number, ty: number, out: [number, number]): [number, number] {
    const e = this.eye, cy = Math.cos(this.yaw), sy = Math.sin(this.yaw), cp = Math.cos(this.pitch), sp = Math.sin(this.pitch);
    const dx = p[0] - e[0], dy = p[1] - e[1], dz = p[2] - e[2], z = dx * cp * cy + dy * sp + dz * cp * sy;
    if (!(z > 1e-3)) { out[0] = out[1] = NaN; return out; }
    out[0] = (-dx * sy + dz * cy) / (z * tx); out[1] = (-dx * cy * sp + dy * cp - dz * sy * sp) / (z * ty);
    return out;
  }

  /** The look for this frame: slack round the middle of the safe area, the body kept inside it, eased. */
  private frame(dt: number, focus: Vec3, head: Vec3, feet: Vec3, lens: Lens, across = 0, up = 0): Vec3 {
    const M = MOTION, e = this.eye, safe = safeOf(lens), ty = Math.tan((lens.fov * DEG) / 2), tx = ty * lens.aspect;
    const hw = (safe.right - safe.left) / 2, hh = (safe.top - safe.bottom) / 2, mx = (safe.left + safe.right) / 2 + across * hw, my = (safe.bottom + safe.top) / 2 + up * hh;
    const far = Math.hypot(focus[0] - e[0], focus[1] - e[1], focus[2] - e[2]) || 1;
    const fresh = !this.looking;
    if (fresh) { this.yaw = Math.atan2(focus[2] - e[2], focus[0] - e[0]); this.pitch = Math.asin(clamp((focus[1] - e[1]) / far, -1, 1)); this.vyaw = this.vpitch = 0; this.looking = true; }
    const f = this.shows(focus, tx, ty, [0, 0]), hd = this.shows(head, tx, ty, [0, 0]), ft = this.shows(feet, tx, ty, [0, 0]);
    if (Number.isNaN(f[0])) { this.yaw = Math.atan2(focus[2] - e[2], focus[0] - e[0]); this.pitch = Math.asin(clamp((focus[1] - e[1]) / far, -1, 1)); this.vyaw = this.vpitch = 0; return [focus[0], focus[1], focus[2]]; }
    // where the focus should show: where it is, if that is inside the slack (the middle, on a fresh look); then
    // moved as little as keeps the body (head, focus and feet; the head and the focus when all three cannot) inside
    const place = (now: number, mid: number, slack: number, lo: number, hi: number, a: number, b: number) => {
      let want = fresh ? mid : clamp(now, mid - slack, mid + slack);
      const fit = (min: number, max: number) => { const l = lo - min, h = hi - max; if (l > h) return false; want = clamp(want, l, h); return true; };
      const oa = Number.isNaN(a) ? 0 : a - now, ob = Number.isNaN(b) ? 0 : b - now;
      if (!fit(Math.min(0, oa, ob), Math.max(0, oa, ob)) && !fit(Math.min(0, oa), Math.max(0, oa))) want = clamp(want, lo - oa, hi - oa);
      return want;
    };
    // (with lead room asked for, the slack across narrows: else the subject rests at the slack's edge, in the middle)
    const wx = place(f[0], mx, M.slackX * hw * (1 - 0.7 * Math.min(1, Math.abs(across) / M.lead)), safe.left + M.inside, safe.right - M.inside, hd[0], ft[0]);
    const wy = place(f[1], my, M.slackY * hh, safe.bottom + M.inside, safe.top - M.inside, hd[1], ft[1]);
    // the turn of the look that puts the focus there
    const gy = Math.atan(f[0] * tx) - Math.atan(wx * tx), gp = Math.atan(f[1] * ty) - Math.atan(wy * ty);
    if (fresh) { this.yaw += gy; this.pitch += gp; }
    else if (dt > 0) {
      // a spring to the goal, under the limits; in steps of 1/120 s so a slow frame eases the same way
      // (C15: in a narrow frame the look follows quicker. An upright phone is 22° across: with the period of a wide
      // frame, a Soul walking past 4 m off, or the camera coming round it, trailed to the frame's edge and out.)
      const w = (2 * Math.PI) / (M.lookPeriod * clamp(tx / M.lookWide, M.lookQuick, 1)), n = Math.max(1, Math.ceil(dt * 120)), h = dt / n;
      let ry = gy, rp = gp;
      for (let i = 0; i < n; i++) {
        this.vyaw = clamp(this.vyaw + clamp(w * w * ry - 2 * w * this.vyaw, -M.lookAccel, M.lookAccel) * h, -M.lookSpeed, M.lookSpeed);
        this.vpitch = clamp(this.vpitch + clamp(w * w * rp - 2 * w * this.vpitch, -M.lookAccel, M.lookAccel) * h, -M.lookSpeed, M.lookSpeed);
        this.yaw += this.vyaw * h; this.pitch += this.vpitch * h; ry -= this.vyaw * h; rp -= this.vpitch * h;
      }
    }
    // the head is never outside: where the eased look leaves it nearer the edge than `edge`, the look goes at once
    const now = this.shows(head, tx, ty, hd);
    if (!Number.isNaN(now[0])) {
      // (C15: the edge is kept from the head's rim, not its middle: in an upright frame a head 5 m off is a seventh of
      // the half width across, and with its middle 0.03 inside the edge it was half out of the picture)
      const hz = Math.hypot(head[0] - e[0], head[1] - e[1], head[2] - e[2]) || 1, rx = Math.min(0.3, HEAD / (hz * tx)), ry = Math.min(0.3, HEAD / (hz * ty));
      const kx = clamp(now[0], Math.min(mx, safe.left + M.edge + rx), Math.max(mx, safe.right - M.edge - rx)), ky = clamp(now[1], Math.min(my, safe.bottom + M.edge + ry), Math.max(my, safe.top - M.edge - ry));
      if (kx !== now[0] || ky !== now[1]) { this.yaw += Math.atan(now[0] * tx) - Math.atan(kx * tx); this.pitch += Math.atan(now[1] * ty) - Math.atan(ky * ty); if (!fresh) this.counts.headKept++; }
    }
    this.pitch = clamp(this.pitch, -1.5, 1.5); this.yaw = wrap(this.yaw);
    const cp = Math.cos(this.pitch);
    return [e[0] + cp * Math.cos(this.yaw) * far, e[1] + Math.sin(this.pitch) * far, e[2] + cp * Math.sin(this.yaw) * far];
  }
}
