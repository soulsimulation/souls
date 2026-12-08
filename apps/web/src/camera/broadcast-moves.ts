// #5765 (after C21, part B): Broadcast's pans and gentle zooms, on top of the planner's pose (`?broadcast=new` only;
// Follow never runs this). Three moves, at most one a shot:
// - a pan: on the cut that opens a scene beat (not its high wide), the camera starts on the member farthest to one
//   side and turns slowly to the planner's own framing of the whole scene, carrying the eye across the group;
// - a pull-out: the same cut, when the group gives no pan: the lens opens from a little closer to the planner's own,
//   revealing the place round the scene;
// - a push-in: during a Soul's shot (a Soul beat, or a member closer), when that Soul starts speaking or acting, the
//   lens closes gently, stops before it would crop the Soul, and opens again if the Soul moves out of it.
// Why they are safe: none moves the eye. The planner keeps its place (never inside something solid, never under the
// ground); a pan only turns the camera where it stands and a zoom only changes the lens. A pan and a pull-out begin
// on a cut the planner makes anyway, and every other frame changes the view by a small, steady step: no new cuts.
// A move starts only when its subject is in the picture, and a push-in gives way before the Soul leaves it.
// #6507 (bound 3): the programme asks for variety (`want`): after two still shots the next shot opens with a move (a
// push-in from its first frame, on any beat: it starts at the planner's own lens, so it needs no cut), never the move
// type of the shot before, and after two shots at the medium scale a cut to a Soul opens closer (CLOSE).
// #6509: a beat of the programme asks a scale and a movement (`ask`). The lens is set so the shot's first Soul fills
// the share of the frame's height the scale asks (`SCALES`, the rundown's measure), never cropping a Soul of the shot
// (a close keeps its Soul's head and chest), and the asked move is made on the cut that opens the beat: a pan across a
// scene, a pull-out (to the wide lens for W), a push-in (into the close for C). A beat that opens with no cut (the same
// framing, another scale) reaches its lens by a gentle zoom from the lens on screen, so nothing jumps.
// Plain logic over plain data: no page, no three.js, no clock of its own (the caller's `t`).
import type { Vec3 } from './planner/subject.ts';

export type MoveKind = 'pan' | 'push-in' | 'pull-out';

export const MOVES = {
  /** The lens a zoom reaches (a push-in) or starts from (a pull-out), as a share of the planner's (0.8: 20% closer). */
  zoom: 0.8,
  /** Seconds a push-in and a pull-out take. */
  push: 4, pull: 5,
  /** A pan's sweep (degrees) must be at least `panMin` to read as a pan and at most `panMax` to stay gentle; it takes
   *  at least `panFor` seconds and turns at most `panSpeed` degrees a second. */
  panMin: 8, panMax: 40, panFor: 7, panSpeed: 5,
  /** A pan or pull-out starts only on a cut within this many seconds of its beat's start. */
  late: 1.5,
  /** A push-in starts at least this long after the last cut, on a cue no older than `cue` seconds. */
  settle: 2, cue: 3,
};
/** #6509: a beat's asked scale and movement (broadcast-programme.ts `Beat`). */
export type Ask = { scale: 'W' | 'M' | 'C'; move: 'still' | MoveKind };
/** #6509: the share of the frame's height the shot's first Soul fills at W (at most), M and C (the rundown's measure: W
 *  under 25%, M 25 to 60%, C above), and where a push-in into a close starts; a wide's lens at least and at most (shares
 *  of the planner's: wider); the lens's bounds; how long a change of scale with no cut takes (seconds); a body's height (metres). */
export const SCALES = { W: 0.2, M: 0.42, C: 0.8, Cfrom: 0.62, wide: 1.2, widest: 1.6, min: 0.2, max: 1.6, reframe: 1.5, body: 1.75 };
/** #6507: a close opening: the lens a cut to a Soul starts at and closes to (shares of the planner's). */
export const CLOSE = { from: 0.7, to: 0.55 };
/** #6507: a close shot keeps the Soul's head and chest in the picture (its feet may leave it: that is what close is). */
function headInView(eye: readonly number[], look: readonly number[], fov: number, aspect: number, p: readonly number[]): boolean {
  return onScreen(eye, look, fov, aspect, [p[0], p[1] + 1.75, p[2]], 0.9) && onScreen(eye, look, fov, aspect, [p[0], p[1] + 1.2, p[2]], 0.9);
}
/** #6507 bound 3: what the shot that opens now should be, from the two shots before it: `move` it moves from its first
 *  frame; `not` the move it must not repeat; `close` it opens closer than medium. */
export type Want = { move: boolean; not: string | null; close: boolean };
/** #6507 bound 3: the want from the last two shots (oldest first; `move` 'still' for none, `scale` A/W/M/C or null). */
export function want(prior: readonly { move: string; scale: string | null }[]): Want {
  const last = prior.slice(-2);
  return { move: last.length === 2 && last.every((r) => r.move === 'still'), not: last.at(-1)?.move && last.at(-1)!.move !== 'still' ? last.at(-1)!.move : null,
    close: last.length === 2 && last.every((r) => r.scale === 'M') };
}

/** The planner's pose this frame, as the stage has it. */
export type MovePose = { eye: Vec3; look: Vec3; fov: number; cut: boolean };
export type MoveIn = {
  t: number; pose: MovePose; aspect: number;
  /** The running beat (the same object while it runs), its kind and whether it opens on the scene's high wide. */
  beat: object; kind: 'soul' | 'scene' | 'member'; wide: boolean;
  /** Where the shot's Souls stand (feet): the lead's alone for a Soul's shot, every member's for a scene. */
  souls: readonly (readonly number[])[];
  /** The shot's Soul started speaking or acting this frame (a Soul's shot only). */
  cue: boolean;
  /** #6507: what the programme asks of a shot that opens this frame (bound 3). */
  want?: Want;
  /** #6509: the beat's scale and movement; `souls[0]` is the Soul the scale is measured on. */
  ask?: Ask;
};
export type MoveOut = { eye: Vec3; look: Vec3; fov: number; move: MoveKind | null };

type Running =
  | { kind: 'pan'; from: number; turn: number; for: number }
  | { kind: 'pull-out'; from: number; start: number }
  | { kind: 'push-in'; scale: number; last: number; to: number; close?: true };

const D = Math.PI / 180;
const ease = (x: number) => (x <= 0 ? 0 : x >= 1 ? 1 : x * x * (3 - 2 * x));

/** Whether the point `q` is in the picture from `eye` looking at `look`, with a lens of `fov` degrees (vertical). */
export function onScreen(eye: readonly number[], look: readonly number[], fov: number, aspect: number, q: readonly number[], margin = 0.95): boolean {
  let fx = look[0] - eye[0], fy = look[1] - eye[1], fz = look[2] - eye[2];
  const fl = Math.hypot(fx, fy, fz) || 1; fx /= fl; fy /= fl; fz /= fl;
  let rx = -fz, rz = fx; const rl = Math.hypot(rx, rz) || 1; rx /= rl; rz /= rl;
  const ux = -rz * fy, uy = rz * fx - rx * fz, uz = rx * fy;
  const hx = q[0] - eye[0], hy = q[1] - eye[1], hz = q[2] - eye[2];
  const z = hx * fx + hy * fy + hz * fz;
  if (z <= 0.3) return false;
  const half = Math.tan((fov * D) / 2);
  return Math.abs((hx * rx + hz * rz) / (z * half * aspect)) <= margin && Math.abs((hx * ux + hy * uy + hz * uz) / (z * half)) <= margin;
}

/** A Soul standing at `p` is in the picture: its head and its feet. */
export function soulInView(eye: readonly number[], look: readonly number[], fov: number, aspect: number, p: readonly number[]): boolean {
  return onScreen(eye, look, fov, aspect, [p[0], p[1] + 1.7, p[2]]) && onScreen(eye, look, fov, aspect, [p[0], p[1] + 0.1, p[2]]);
}

/** `look` turned round the vertical through `eye` by `a` radians. */
function turned(eye: Vec3, look: Vec3, a: number): Vec3 {
  const x = look[0] - eye[0], z = look[2] - eye[2], c = Math.cos(a), s = Math.sin(a);
  return [eye[0] + x * c - z * s, look[1], eye[2] + x * s + z * c];
}

/** The bearing of `p` (at chest height) from `eye`, against the bearing of `look`, in radians (-pi, pi]. */
function bearing(eye: Vec3, look: Vec3, p: readonly number[]): number {
  const a = Math.atan2(p[2] - eye[2], p[0] - eye[0]) - Math.atan2(look[2] - eye[2], look[0] - eye[0]);
  return Math.atan2(Math.sin(a), Math.cos(a));
}

export class Moves {
  private run: Running | null = null;
  private beat: object | null = null; private beatAt = -Infinity;
  private lastCut = -Infinity; private cueAt = -Infinity;
  /** Whether this shot (since the last cut) has had its move. */
  private spent = false;

  /** Broadcast left the planner: nothing carries over. */
  reset(): void { this.run = null; this.beat = null; this.spent = false; this.cueAt = -Infinity; this.lens = null; this.zoom = null; this.toward = 0; }
  /** #6509: the lens shown last frame (a share of the planner's; null: none yet) and a change of lens running. */
  private lens: number | null = null;
  private zoom: { from: number; at: number; for: number; move: MoveKind } | null = null;
  /** #6509: how far the look has turned to the centre of a closer scale (0 to 1), and the last frame's time. */
  private toward = 0; private lastT = 0;

  /** The move on screen, or null. */
  get move(): MoveKind | null { return this.run?.kind ?? null; }

  apply(m: MoveIn): MoveOut {
    if (m.ask) return this.asked(m, m.ask);
    const { t, pose } = m;
    if (m.beat !== this.beat) { this.beat = m.beat; this.beatAt = t; this.cueAt = -Infinity; }
    if (pose.cut) { this.lastCut = t; this.run = null; this.spent = false; }
    if (m.cue) this.cueAt = t;
    if (!this.run && !this.spent && m.want && t === this.beatAt && this.opening(m, m.want)) return this.shape(m);
    if (!this.run && !this.spent) this.start(m);
    return this.shape(m);
  }

  /** #6509: a beat that asks a scale and a movement. */
  private asked(m: MoveIn, a: Ask): MoveOut {
    const { t, pose } = m;
    if (pose.cut) this.lastCut = t;
    if (m.beat !== this.beat) { this.beat = m.beat; this.beatAt = t; this.begin(m, a); }
    else if (pose.cut && t - this.beatAt <= MOVES.late && !this.run && !this.zoom) this.begin(m, a);
    const eye: Vec3 = [pose.eye[0], pose.eye[1], pose.eye[2]];
    let look: Vec3 = [pose.look[0], pose.look[1], pose.look[2]], move: MoveKind | null = null;
    const r = this.run;
    if (r?.kind === 'pan') {
      const x = (t - r.from) / r.for;
      if (x >= 1) this.run = null; else { look = turned(eye, pose.look, r.turn * (1 - ease(x))); move = 'pan'; }
    }
    // the camera turns where it stands to centre what a closer scale is about (the planner composes for its own lens:
    // a Soul off centre would leave the frame as the lens closes); gently, but on a cut at once
    const centre = this.centre(m, a), want = centre && this.run?.kind !== 'pan' ? 1 : 0;
    const dt = Math.max(0, Math.min(0.1, t - this.lastT)); this.lastT = t;
    this.toward = pose.cut || this.lens === null ? want : this.toward + Math.max(-dt / SCALES.reframe, Math.min(dt / SCALES.reframe, want - this.toward));
    if (centre && this.toward > 0) { const w = ease(this.toward); look = [look[0] + (centre[0] - look[0]) * w, look[1] + (centre[1] - look[1]) * w, look[2] + (centre[2] - look[2]) * w]; }
    // the lens the scale asks, reached from where a change began
    let k = this.aim(m, a, look);
    const z = this.zoom;
    if (z) {
      const x = (t - z.at) / z.for;
      if (x >= 1) this.zoom = null; else { k = z.from + (k - z.from) * ease(x); move = z.move; }
    }
    // a lens that would crop a Soul of the shot opens until it does not (gently, but on a cut at once)
    const most = pose.cut || this.lens === null ? SCALES.max : Math.min(SCALES.max, Math.max(k, this.lens + 0.02));
    for (let i = 0; i < 20 && k < most && !this.seen(m, a, look, k); i++) k = Math.min(most, k + 0.025);
    this.lens = k;
    return { eye, look, fov: pose.fov * k, move };
  }

  /** #6509: the point a closer scale centres: a Soul's head and chest (C), its middle (M), the middle of a group
   *  (M); null for a wide (the planner's own composition). */
  private centre(m: MoveIn, a: Ask): Vec3 | null {
    if (a.scale === 'W' || !m.souls.length) return null;
    if (m.souls.length === 1 || a.scale === 'C') { const p = m.souls[0]; return [p[0], p[1] + (a.scale === 'C' ? 1.4 : 0.95), p[2]]; }
    const n = m.souls.length, c: Vec3 = [0, 0.9, 0];
    for (const p of m.souls) { c[0] += p[0] / n; c[1] += p[1] / n; c[2] += p[2] / n; }
    return c;
  }

  /** #6509: the beat opens: on a cut, its asked move (never the move of the shot before, #6507 bound 3); with no cut, a
   *  zoom from the lens on screen to the scale asked. */
  private begin(m: MoveIn, a: Ask): void {
    const { t, pose } = m;
    this.run = null; this.zoom = null; this.spent = true;
    const k = this.aim(m, a, pose.look);
    if (!pose.cut && this.lens !== null) {
      if (Math.abs(this.lens - k) > 0.02) this.zoom = { from: this.lens, at: t, for: SCALES.reframe, move: k < this.lens ? 'push-in' : 'pull-out' };
      return;
    }
    const not = m.want?.not ?? null;
    let move = a.move === not ? 'still' : a.move;
    if (move === 'pan') {
      if (m.kind === 'scene' && !m.wide && m.souls.length >= 2) { this.start(m, not); this.spent = true; if ((this.run as Running | null)?.kind === 'pan') return; this.run = null; }
      move = not === 'pull-out' ? 'still' : 'pull-out';
    }
    if (m.wide) return;
    if (move === 'pull-out') {
      const from = a.scale === 'W' ? 1 : k * 0.85;
      if (from < k && this.seen(m, a, pose.look, from)) this.zoom = { from, at: t, for: MOVES.pull, move: 'pull-out' };
    } else if (move === 'push-in') {
      const from = a.scale === 'C' ? this.fill(m, SCALES.Cfrom, pose.look) : k / 0.85;
      if (from > k && from <= SCALES.max) this.zoom = { from, at: t, for: MOVES.push, move: 'push-in' };
    }
  }

  /** #6509: the lens (a share of the planner's) at which the shot's first Soul fills what `a.scale` asks; a wide's own. */
  private aim(m: MoveIn, a: Ask, look: Vec3): number {
    if (a.scale === 'W') return m.wide ? 1 : Math.min(SCALES.widest, Math.max(SCALES.wide, this.fill(m, SCALES.W, look)));
    return this.fill(m, a.scale === 'C' ? SCALES.C : SCALES.M, look);
  }
  private fill(m: MoveIn, share: number, look: Vec3): number {
    const p = m.souls[0], { eye, fov } = m.pose;
    if (!p) return 1;
    let fx = look[0] - eye[0], fy = look[1] - eye[1], fz = look[2] - eye[2];
    const fl = Math.hypot(fx, fy, fz) || 1; fx /= fl; fy /= fl; fz /= fl;
    const z = (p[0] - eye[0]) * fx + (p[1] + SCALES.body / 2 - eye[1]) * fy + (p[2] - eye[2]) * fz;
    if (z <= 0.5) return 1;
    const k = (2 * Math.atan(SCALES.body / (2 * z * share))) / (fov * D);
    return Math.min(SCALES.max, Math.max(SCALES.min, k));
  }
  /** #6509: every Soul of the shot in the picture at lens `k` (a close: its Soul's head and chest). */
  private seen(m: MoveIn, a: Ask, look: Vec3, k: number): boolean {
    const { eye, fov } = m.pose;
    if (!m.souls.length) return true;
    return a.scale === 'C' ? headInView(eye, look, fov * k, m.aspect, m.souls[0]) : m.souls.every((p) => soulInView(eye, look, fov * k, m.aspect, p));
  }

  /** #6507 bound 3: a shot opening this frame moves from its first frame when asked (a scene's pan or pull-out on a cut,
   *  else a push-in), never as the shot before did, and opens closer when asked; whether a move began. */
  private opening(m: MoveIn, w: Want): boolean {
    const { t, pose } = m;
    if (w.close && pose.cut && m.kind !== 'scene' && w.not !== 'push-in' && m.souls.length === 1 && headInView(pose.eye, pose.look, pose.fov * CLOSE.from, m.aspect, m.souls[0])) {
      this.spent = true; this.run = { kind: 'push-in', scale: CLOSE.from, last: t, to: CLOSE.to, close: true }; return true;
    }
    if (!w.move) return false;
    if (m.kind === 'scene' && pose.cut && !m.wide) { this.start(m, w.not); if (this.run) return true; this.spent = false; }
    if (w.not === 'push-in' || !m.souls.length || !m.souls.every((p) => soulInView(pose.eye, pose.look, pose.fov, m.aspect, p))) return false;
    this.spent = true; this.run = { kind: 'push-in', scale: 1, last: t, to: MOVES.zoom }; return true;
  }

  private start(m: MoveIn, not: string | null = m.want?.not ?? null): void {
    const { t, pose } = m;
    if (m.kind === 'scene') {
      // on the cut that opens a scene beat; its high wide is the planner's own move down
      if (!pose.cut || m.wide || t - this.beatAt > MOVES.late || m.souls.length < 2) return;
      this.spent = true;
      // the member farthest to one side, from where the camera stands
      let far = 0;
      for (const p of m.souls) { const b = bearing(pose.eye, pose.look, [p[0], p[1] + 1.2, p[2]]); if (Math.abs(b) > Math.abs(far)) far = b; }
      const deg = Math.abs(far) / D;
      if (deg >= MOVES.panMin && deg <= MOVES.panMax && not !== 'pan') {
        // that member must be in the picture where the pan starts
        const p = m.souls.find((s) => Math.abs(bearing(pose.eye, pose.look, [s[0], s[1] + 1.2, s[2]]) - far) < 1e-9)!;
        if (soulInView(pose.eye, turned(pose.eye, pose.look, far), pose.fov, m.aspect, p)) {
          this.run = { kind: 'pan', from: t, turn: far, for: Math.max(MOVES.panFor, deg / MOVES.panSpeed) };
          return;
        }
      }
      // no pan: a pull-out, from the closest lens that keeps every member in the picture (#6507: not after a pull-out)
      if (not === 'pull-out') return;
      for (let k = MOVES.zoom; k <= 0.9 + 1e-9; k += 0.05) {
        if (m.souls.every((p) => soulInView(pose.eye, pose.look, pose.fov * k, m.aspect, p))) { this.run = { kind: 'pull-out', from: t, start: k }; return; }
      }
      return;
    }
    // a Soul's shot: a push-in when it starts speaking or acting, once it has settled after the cut
    if (t - this.cueAt > MOVES.cue || t - this.lastCut < MOVES.settle || m.souls.length !== 1) return;
    if (!soulInView(pose.eye, pose.look, pose.fov, m.aspect, m.souls[0])) return;
    this.spent = true;
    this.run = { kind: 'push-in', scale: 1, last: t, to: MOVES.zoom };
  }

  private shape(m: MoveIn): MoveOut {
    const { t, pose } = m, r = this.run;
    const eye: Vec3 = [pose.eye[0], pose.eye[1], pose.eye[2]];
    if (!r) return { eye, look: [pose.look[0], pose.look[1], pose.look[2]], fov: pose.fov, move: null };
    if (r.kind === 'pan') {
      const x = (t - r.from) / r.for;
      if (x >= 1) { this.run = null; return { eye, look: [pose.look[0], pose.look[1], pose.look[2]], fov: pose.fov, move: null }; }
      return { eye, look: turned(eye, pose.look, r.turn * (1 - ease(x))), fov: pose.fov, move: 'pan' };
    }
    if (r.kind === 'pull-out') {
      const x = (t - r.from) / MOVES.pull;
      if (x >= 1) { this.run = null; return { eye, look: [pose.look[0], pose.look[1], pose.look[2]], fov: pose.fov, move: null }; }
      return { eye, look: [pose.look[0], pose.look[1], pose.look[2]], fov: pose.fov * (r.start + (1 - r.start) * ease(x)), move: 'pull-out' };
    }
    // push-in: the lens closes at a steady rate while the Soul stays in the picture, stops where the next step would
    // crop it, and opens four times as fast once the Soul is cropped (the planner's own lens frames it whole); it holds
    // until the next cut
    const dt = Math.max(0, Math.min(0.1, t - r.last)), rate = (1 - MOVES.zoom) / MOVES.push;
    r.last = t;
    // (#6507: every Soul of the shot stays in the picture; a close opening goes deeper, to its own `to`)
    const seen = (k: number) => m.souls.length > 0 && m.souls.every((p) => (r.close ? headInView : soulInView)(eye, pose.look, pose.fov * k, m.aspect, p));
    const next = Math.max(r.to, r.scale - rate * dt);
    if (seen(next)) r.scale = next;
    else if (!seen(r.scale)) r.scale = Math.min(1, r.scale + 4 * rate * dt);
    return { eye, look: [pose.look[0], pose.look[1], pose.look[2]], fov: pose.fov * r.scale, move: 'push-in' };
  }
}
