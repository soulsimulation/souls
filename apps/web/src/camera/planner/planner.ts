// Camera C08 (#5348, tracking #5340 §4.1, §4.5 to §4.8, §10): the Follow planner. It commits to a shot, moves only
// as that shot moves, and always holds a successor, so a change of shot begins before the running one fails.
// Plain TypeScript over plain data: no page, no three.js, no clock (the caller passes time in), so a tool can run it
// outside a browser. The page's side is follow-page.ts.
//
//   const planner = new FollowPlanner(space);            // space: the space map's queries (shots.ts Space)
//   const out = planner.update(t, dt, subjectIn, view);  // every frame: { eye, look, fov, cut, shot, reason, high }
//
// Three parts, each small:
//
// - **The subject** (subject.ts): centre, size, front and a forecast from the second of future the page holds.
// - **Decisions**, a few a second, spread thin: about 240 candidates are scored on the space map (shots.ts `judge`),
//   40 a frame, then the running shot, and the best candidate is kept as the successor (`next`). The shot changes when
//   the forecast says the running one fails within AHEAD seconds ("ahead"), when the successor has been clearly
//   better for a while ("better"), or down the ladder when the view is cut now: wait, ease sideways at the same
//   height, re-plan a smooth move, cut. Nothing on the ladder rises: a threatened view never picks a higher camera.
// - **The rig**, every frame, with no search: the camera rides with the subject's smoothed centre at the shot's
//   bearing, distance and height. A change of shot only changes those three goals; each eases to its goal under a
//   speed limit and a spring, so every change is a slow arc and nothing marks where the decision fell. A hold
//   springs to its anchor. A cut sets the camera down in the new shot at once.
//
// The map proposes; the drawn scene confirms (§4.3): `probe`, when given, casts a ray in the real scene. The running
// shot is probed at every decision and a successor before it is taken; a place the scene contradicts is not trusted
// for a while.
import { springAngle, springStep } from '../../camera-spring.ts';
import { SubjectModel, type Subject, type SubjectIn, type Vec3 } from './subject.ts';
import { aimHeight, BAND, candidates, DEG, eyeOf, judge, kindOf, NEVER, OVER_GROUND, ROOM, wrap, type Distrust, type Shot, type Space, type Verdict } from './shots.ts';

export type View = { eye: Vec3; look: Vec3; fov: number; aspect: number };
export type Reason = 'start' | 'ahead' | 'better' | 'wait' | 'ease' | 'replan' | 'cut' | 'stuck';
export type Pose = {
  eye: Vec3; look: Vec3; fov: number;
  /** True on the frame the camera was set down somewhere new. */
  cut: boolean;
  /** The running shot's kind as it reads now (a track whose subject turned away from it is a trail). */
  shot: string;
  /** Why the running shot was taken, or `wait` while a cut view is waited out. */
  reason: Reason;
  /** A high view chosen on purpose: a ride filmed from above the eye-level band (C10). */
  high: boolean;
};
/** Whether the drawn scene has a clear line from a to b (the page casts a ray; a tool may answer from its own scene). */
export type Probe = (ax: number, ay: number, az: number, bx: number, by: number, bz: number) => boolean;

export const TUNING = {
  /** Seconds between decisions. */
  decide: 0.3,
  /** Candidates scored a frame while a decision is being made. */
  slice: 40,
  /** A shot forecast to fail within this many seconds hands over now. */
  ahead: 1.5,
  /** A cut view is waited out when the forecast clears it within this (§4.7). */
  wait: 1.5,
  /** A better successor takes over only by this much score, held for `steady` seconds, from a shot this old. */
  margin: 0.04, steady: 0.9, age: 4,
  /** Behind the subject: more than `back` off its front, for `behind` seconds. */
  back: 120 * DEG, behind: 4,
  /** Ease: within this bearing and share of the distance, at the same height. Re-plan: within this bearing. */
  ease: 35 * DEG, easeDist: 0.25, replan: 100 * DEG,
  /** Cuts (§4.8): seconds apart, most in a minute, least change of bearing. */
  cutGap: 8, cutsPerMinute: 2, cutAngle: 30 * DEG,
  /** Rig speed limits: metres a second along an arc and in distance, in height; degrees a second at most. */
  arc: 3, turn: 22 * DEG, reach: 1.6, rise: 0.45, slide: 3,
  /** Rig spring periods, seconds. */
  period: 1.6, risePeriod: 2.2,
  /** A place the drawn scene contradicted is not trusted for this long, within this radius. */
  distrust: 8, distrustRadius: 1.5,
};

const tmp: Vec3 = [0, 0, 0], tmp2: Vec3 = [0, 0, 0];

/** The rig: where the camera is, and how it gets to where the shot wants it. No search, no decisions. */
class Rig {
  eye: Vec3 = [0, 0, 0];
  vel: Vec3 = [0, 0, 0];
  private mode: 'none' | 'travel' | 'hold' = 'none';
  // travelling: bearing, distance and height round the subject's centre; each has a goal that moves at a limited
  // speed and a spring that follows it
  private b = 0; private d = 0; private h = 0; private vb = 0; private vd = 0; private vh = 0; private gb = 0; private gd = 0; private gh = 0;
  // holding: a goal that slides to the anchor, and a spring per axis
  private g: Vec3 = [0, 0, 0];
  private lift = 0; private vlift = 0;
  private aim = 0; private vaim = 0; private aimSet = false;
  private centre: Vec3 = [0, 0, 0]; private cvel: Vec3 = [0, 0, 0]; private hasCentre = false;

  reset(): void { this.mode = 'none'; this.hasCentre = false; this.aimSet = false; this.lift = this.vlift = 0; }

  /** Start from a camera that is already somewhere (the page's view when Follow begins). */
  adopt(eye: Vec3): void { this.eye = [eye[0], eye[1], eye[2]]; this.vel = [0, 0, 0]; this.mode = 'none'; }

  /** Set the camera down in `shot` at once. */
  cut(shot: Shot, s: Subject): void {
    eyeOf(shot, s.centre[0], s.centre[1], s.centre[2], this.eye);
    this.vel = shot.anchor ? [0, 0, 0] : [s.vel[0], 0, s.vel[1]];
    this.mode = 'none'; this.lift = this.vlift = 0; this.aimSet = false;
  }

  /** Take up the travelling numbers from where the camera is and how it moves, relative to the centre as it was
   *  `dt` ago (this frame's step then carries the camera on from there, with no step in its speed). */
  private toTravel(c: Vec3, dt: number): void {
    const rx = this.eye[0] - (c[0] - this.cvel[0] * dt), rz = this.eye[2] - (c[2] - this.cvel[2] * dt), d = Math.hypot(rx, rz) || 1e-3;
    const vx = this.vel[0] - this.cvel[0], vz = this.vel[2] - this.cvel[2];
    this.b = this.gb = Math.atan2(rz, rx); this.d = this.gd = d; this.h = this.gh = this.eye[1] - this.lift - (c[1] - this.cvel[1] * dt);
    this.vd = (rx * vx + rz * vz) / d; this.vb = (rx * vz - rz * vx) / (d * d); this.vh = this.vel[1] - this.cvel[1];
    this.mode = 'travel';
  }

  step(dt: number, shot: Shot, s: Subject, space: Space): { eye: Vec3; look: Vec3 } {
    const c = s.centre, T = TUNING;
    if (this.hasCentre && dt > 0) for (let i = 0; i < 3; i++) this.cvel[i] = (c[i] - this.centre[i]) / dt;
    else this.cvel = [s.vel[0], 0, s.vel[1]];
    this.centre = [c[0], c[1], c[2]]; this.hasCentre = true;
    const before: Vec3 = [this.eye[0], this.eye[1], this.eye[2]];
    if (shot.anchor) {
      if (this.mode !== 'hold') { this.g = [this.eye[0], this.eye[1] - this.lift, this.eye[2]]; this.mode = 'hold'; }
      const gx = shot.anchor[0] - this.g[0], gy = shot.anchor[1] - this.g[1], gz = shot.anchor[2] - this.g[2], far = Math.hypot(gx, gy, gz), go = Math.min(far, T.slide * dt);
      if (far > 1e-6) { this.g[0] += (gx / far) * go; this.g[1] += (gy / far) * go; this.g[2] += (gz / far) * go; }
      this.eye[1] -= this.lift;
      for (let i = 0; i < 3; i++) { const r = springStep(this.eye[i], this.vel[i], this.g[i], T.period, dt); this.eye[i] = r.x; this.vel[i] = r.v; }
    } else {
      if (this.mode !== 'travel') this.toTravel(c, dt);
      const turn = Math.min(T.turn, T.arc / Math.max(1, this.d)) * dt, want = shot.frame + shot.az;
      this.gb += Math.max(-turn, Math.min(turn, wrap(want - this.gb)));
      this.gd += Math.max(-T.reach * dt, Math.min(T.reach * dt, shot.dist - this.gd));
      this.gh += Math.max(-T.rise * dt, Math.min(T.rise * dt, shot.height - this.gh));
      let r = springAngle(this.b, this.vb, this.gb, T.period, dt); this.b = r.x; this.vb = r.v;
      r = springStep(this.d, this.vd, this.gd, T.period, dt); this.d = r.x; this.vd = r.v;
      r = springStep(this.h, this.vh, this.gh, T.risePeriod, dt); this.h = r.x; this.vh = r.v;
      this.eye[0] = c[0] + Math.cos(this.b) * this.d; this.eye[1] = c[1] + this.h; this.eye[2] = c[2] + Math.sin(this.b) * this.d;
    }
    // never under the ground: the lift over it eases in and out
    const need = Math.max(0, space.groundAt(this.eye[0], this.eye[2]) + OVER_GROUND - this.eye[1]);
    const l = springStep(this.lift, this.vlift, need, 0.8, dt); this.lift = Math.max(l.x, need - 0.3); this.vlift = l.v;
    this.eye[1] += this.lift;
    if (!shot.anchor && dt > 0) for (let i = 0; i < 3; i++) this.vel[i] = (this.eye[i] - before[i]) / dt;
    const aim = aimHeight(s);
    if (!this.aimSet) { this.aim = aim; this.vaim = 0; this.aimSet = true; }
    else { const a = springStep(this.aim, this.vaim, aim, 1.2, dt); this.aim = a.x; this.vaim = a.v; }
    return { eye: [this.eye[0], this.eye[1], this.eye[2]], look: [c[0], c[1] + this.aim, c[2]] };
  }
}

export class FollowPlanner {
  /** The running shot and its successor (null before the first frame, or when nothing else stands). */
  shot: Shot | null = null;
  next: Shot | null = null;
  reason: Reason = 'start';
  /** The last decision's verdicts, for tests and readouts. */
  current: Verdict | null = null;
  following: Verdict | null = null;
  /** Counts for a readout: decisions, changes of shot by reason, candidates scored at the last decision. */
  readonly stats = { decisions: 0, scored: 0, changes: {} as Record<string, number> };
  private readonly space: Space;
  private readonly probe: Probe | null;
  private readonly model = new SubjectModel();
  private readonly rig = new Rig();
  private subject: Subject | null = null;
  private kind = '';
  private decideAt = -Infinity; private since = 0; private failAt = Infinity;
  private threatened: number | null = null; private waiting = false;
  private betterSince: number | null = null;
  private behindSince: number | null = null;
  private cuts: number[] = [];
  private unconfirmed = 0;
  private distrust: Distrust[] = [];
  private pendingCut = false;
  private pending: { s: Subject; view: View; from: Vec3; shots: Shot[]; at: number; out: { shot: Shot; v: Verdict }[] } | null = null;

  constructor(space: Space, probe: Probe | null = null) { this.space = space; this.probe = probe; }

  reset(): void {
    this.shot = this.next = null; this.pending = null; this.model.reset(); this.rig.reset(); this.subject = null; this.decideAt = -Infinity;
    this.failAt = Infinity; this.threatened = null; this.waiting = false; this.betterSince = null; this.behindSince = null; this.unconfirmed = 0; this.distrust = [];
  }

  /** One frame. `t` seconds on a steady clock, `dt` since the last frame; `view` is the camera as the page has it. */
  update(t: number, dt: number, input: SubjectIn, view: View): Pose {
    const s = this.subject = this.model.update(t, dt, input);
    // getting on or off a ride is another subject (C10): the shot is chosen afresh, and the rig eases to it from where the camera is
    const changed = !!this.shot && !s.jumped && s.kind !== this.kind && (s.kind === 'ride' || this.kind === 'ride');
    this.kind = s.kind;
    if (!this.shot || s.jumped || changed) this.pending = null;
    if (changed) { const best = this.confirmed(t, s, this.scored(t, s, view, this.rig.eye)); if (best) this.take(t, best.shot, 'start'); }
    else if (!this.shot || s.jumped) this.begin(t, s, view, s.jumped && !!this.shot);
    else if (this.next && t >= this.failAt - TUNING.ahead && this.following && this.following.lasts > TUNING.ahead) this.take(t, this.next, 'ahead');
    // a decision is spread over a few frames: SLICE candidates a frame, then the choice (on the subject as it was
    // when the decision began, a tenth of a second before)
    if (!this.pending && t >= this.decideAt) { this.decideAt = t + TUNING.decide; this.pending = { s, view, from: [this.rig.eye[0], this.rig.eye[1], this.rig.eye[2]], shots: candidates(s, view.fov, view.aspect), at: 0, out: [] }; }
    else if (this.pending) {
      const p = this.pending, end = Math.min(p.shots.length, p.at + TUNING.slice);
      for (; p.at < end; p.at++) { const v = judge(this.space, p.s, p.shots[p.at], p.from, t, this.distrust, false); if (v.ok) p.out.push({ shot: p.shots[p.at], v }); }
      if (p.at >= p.shots.length) { this.pending = null; this.stats.scored = p.shots.length; this.decide(t, p.s, p.out.sort((a, b) => b.v.score - a.v.score)); }
    }
    const shot = this.shot!;
    const cut = this.pendingCut; this.pendingCut = false;
    if (cut) this.rig.cut(shot, s);
    const { eye, look } = this.rig.step(dt, shot, s, this.space);
    return { eye, look, fov: view.fov, cut, shot: shot.anchor ? 'hold' : kindOf(shot.frame + shot.az - s.front, s.moving), reason: this.waiting ? 'wait' : this.reason, high: s.kind === 'ride' && eye[1] - s.centre[1] > BAND.high };
  }

  private scored(t: number, s: Subject, view: View, from: Vec3): { shot: Shot; v: Verdict }[] {
    const list = candidates(s, view.fov, view.aspect).map((shot) => ({ shot, v: judge(this.space, s, shot, from, t, this.distrust) }));
    this.stats.scored = list.length;
    return list.filter((c) => c.v.ok).sort((a, b) => b.v.score - a.v.score);
  }

  /** The first shot: the best from where the page's camera already is, eased into; a cut when that is far off. */
  private begin(t: number, s: Subject, view: View, jumped: boolean): void {
    this.rig.reset(); this.rig.adopt(view.eye);
    const list = this.scored(t, s, view, view.eye), best = this.confirmed(t, s, list);
    const fallback: Shot = { kind: 'hold', az: 0, frame: s.front, dist: Math.hypot(view.eye[0] - s.centre[0], view.eye[2] - s.centre[2]), height: view.eye[1] - s.centre[1], fov: view.fov, anchor: [view.eye[0], view.eye[1], view.eye[2]] };
    this.shot = best?.shot ?? fallback; this.next = null; this.reason = best ? 'start' : 'stuck'; this.since = t; this.failAt = Infinity;
    this.threatened = null; this.waiting = false; this.betterSince = null;
    const far = Math.hypot(view.eye[0] - s.centre[0], view.eye[1] - s.centre[1], view.eye[2] - s.centre[2]);
    if (best && (jumped || far > 4 * best.shot.dist + 10 || !(far > 0.5))) { this.pendingCut = true; this.cuts.push(t); }
    this.count(this.reason);
  }

  private count(reason: string): void { this.stats.changes[reason] = (this.stats.changes[reason] ?? 0) + 1; }

  private take(t: number, shot: Shot, reason: Reason): void {
    this.shot = shot; this.reason = reason; this.since = t; this.failAt = Infinity; this.next = null; this.following = null;
    this.betterSince = null; this.threatened = null; this.waiting = false; this.unconfirmed = 0; this.pending = null;
    if (reason === 'cut') { this.pendingCut = true; this.cuts.push(t); }
    this.count(reason);
  }

  private mayCut(t: number): boolean {
    this.cuts = this.cuts.filter((c) => c > t - 60);
    return this.cuts.length < TUNING.cutsPerMinute && (this.cuts.length === 0 || t - this.cuts[this.cuts.length - 1] >= TUNING.cutGap);
  }

  /** Whether the drawn scene sees the subject's head from `eye` (true without a probe). */
  private real(s: Subject, eye: Vec3): boolean {
    if (!this.probe) return true;
    const cx = s.centre[0], cz = s.centre[2], flat = Math.hypot(eye[0] - cx, eye[2] - cz), u = flat > 1e-6 ? Math.min(0.9, s.shell / flat) : 0;
    return this.probe(eye[0], eye[1], eye[2], cx + (eye[0] - cx) * u, s.centre[1] + Math.min(s.height, 2.6) * 0.9, cz + (eye[2] - cz) * u);
  }

  private doubt(t: number, eye: Vec3): void {
    this.distrust = this.distrust.filter((d) => d.until > t);
    this.distrust.push({ x: eye[0], y: eye[1], z: eye[2], r: TUNING.distrustRadius, until: t + TUNING.distrust });
  }

  /** The best of `list` the drawn scene agrees with (at most three are probed). */
  private confirmed(t: number, s: Subject, list: { shot: Shot; v: Verdict }[], keep?: (c: { shot: Shot; v: Verdict }) => boolean): { shot: Shot; v: Verdict } | null {
    let tried = 0;
    for (const c of list) {
      if (keep && !keep(c)) continue;
      if (this.real(s, eyeOf(c.shot, s.centre[0], s.centre[1], s.centre[2], tmp))) return c;
      this.doubt(t, tmp);
      if (++tried >= 3) return null;
    }
    return null;
  }

  /** Whether the camera can go from where it is to `to` without passing through something (the map's word). */
  private wayClear(to: Vec3): boolean {
    const a = this.rig.eye, sp = this.space;
    if (sp.sight(a[0], a[1], a[2], to[0], to[1], to[2]) === 1) return false;
    const mx = (a[0] + to[0]) / 2, my = (a[1] + to[1]) / 2, mz = (a[2] + to[2]) / 2;
    return sp.clearance(mx, my, mz, 1) >= ROOM;
  }

  private decide(t: number, s: Subject, list: { shot: Shot; v: Verdict }[]): void {
    const T = TUNING, shot = this.shot!, eye = this.rig.eye;
    this.stats.decisions++;
    const cur = this.current = judge(this.space, s, shot, eye, t, this.distrust);
    // the drawn scene's word on the running shot, where the camera is now
    let cutNow = !cur.ok;
    if (!cutNow && this.probe) {
      if (this.real(s, eye)) this.unconfirmed = 0;
      else if (++this.unconfirmed >= 2) { cutNow = true; this.doubt(t, eye); }
    }
    const bearing = Math.atan2(eye[2] - s.centre[2], eye[0] - s.centre[0]), height = eye[1] - s.centre[1];
    const turnTo = (c: Shot) => Math.abs(wrap(Math.atan2(eyeOf(c, s.centre[0], s.centre[1], s.centre[2], tmp2)[2] - s.centre[2], tmp2[0] - s.centre[0]) - bearing));
    // the successor: the best shot the camera can reach by a smooth move (else the best there is), kept fresh here
    // (the 48 best are looked at: a shot further down the list is not worth a move)
    const reach = list.slice(0, 48).filter((c) => turnTo(c.shot) <= T.replan && this.wayClear(eyeOf(c.shot, s.centre[0], s.centre[1], s.centre[2], tmp2)));
    const heir = reach[0] ?? list[0] ?? null;
    this.next = heir?.shot ?? null; this.following = heir?.v ?? null;

    if (cutNow) {
      // the ladder (§4.7): wait, ease, re-plan, cut. Every rung keeps the camera at its height or lower.
      this.threatened ??= t; this.betterSince = null;
      const waited = t - this.threatened;
      if (waited < T.wait && (cur.ok ? waited < 1 : cur.clears <= T.wait)) { this.waiting = true; return; }
      this.waiting = false;
      // (a ride's shots are high on purpose, §10: among them any height may answer)
      const level = (c: Shot) => s.kind === 'ride' || eyeOf(c, s.centre[0], s.centre[1], s.centre[2], tmp2)[1] - s.centre[1] <= height + 0.05;
      const ease = this.confirmed(t, s, list, (c) => !c.shot.anchor === !shot.anchor && Math.abs(c.shot.height - shot.height) < 0.05 && Math.abs(c.shot.dist - shot.dist) <= T.easeDist * shot.dist && turnTo(c.shot) <= T.ease);
      if (ease) return this.take(t, ease.shot, 'ease');
      const replan = this.confirmed(t, s, list, (c) => level(c.shot) && turnTo(c.shot) <= T.replan && this.wayClear(eyeOf(c.shot, s.centre[0], s.centre[1], s.centre[2], tmp2)));
      if (replan) return this.take(t, replan.shot, 'replan');
      if (this.mayCut(t)) {
        const cut = this.confirmed(t, s, list, (c) => level(c.shot) && turnTo(c.shot) >= T.cutAngle);
        if (cut) return this.take(t, cut.shot, 'cut');
      }
      const any = this.confirmed(t, s, list, (c) => level(c.shot));
      if (any) return this.take(t, any.shot, 'replan');
      // nothing stands (a Soul gone indoors, before C11's vantages): a travelling camera stops where it is and
      // watches from there, never riding on through a wall
      if (!shot.anchor) { this.take(t, { kind: 'hold', az: wrap(bearing - s.front), frame: s.front, dist: Math.max(2.4, Math.hypot(eye[0] - s.centre[0], eye[2] - s.centre[2])), height, fov: shot.fov, anchor: [eye[0], eye[1], eye[2]] }, 'stuck'); this.threatened = t; }
      else this.reason = 'stuck';
      return;
    }
    this.threatened = null; this.waiting = false;
    if (this.reason === 'stuck') this.reason = 'start';
    this.failAt = cur.lasts < NEVER ? t + cur.lasts : Infinity;
    if (!list.length) return;
    // before the running shot fails: hand over to the successor, now
    if (cur.lasts <= T.ahead) {
      const smooth = this.confirmed(t, s, reach, (c) => c.v.lasts > cur.lasts + 1);
      if (smooth) return this.take(t, smooth.shot, 'ahead');
      if (this.mayCut(t)) {
        const cut = this.confirmed(t, s, list, (c) => c.v.lasts > cur.lasts + 1 && turnTo(c.shot) >= T.cutAngle);
        if (cut) return this.take(t, cut.shot, 'cut');
      }
      return;
    }
    // a clearly better shot, for long enough, from a shot that has had its time. Here nearness only breaks ties: what
    // counts is the shot itself, so a camera left behind its subject's back comes round in its own time.
    // A view from behind is for a moment (§4.4: trail, sparingly): once the camera has been behind its subject for
    // `behind` seconds, any shot that shows more of the face is better enough, and where no move leads to one (a
    // corridor: the way round is through the walls) a cut does.
    const off = (c: Shot) => Math.abs(wrap(Math.atan2(eyeOf(c, s.centre[0], s.centre[1], s.centre[2], tmp2)[2] - s.centre[2], tmp2[0] - s.centre[0]) - s.front));
    const behind = s.kind !== 'ride' && Math.abs(wrap(bearing - s.front)) > T.back;
    this.behindSince = behind ? this.behindSince ?? t : null;
    const tired = behind && t - this.behindSince! >= T.behind, margin = tired ? 0.01 : T.margin;
    let better: { shot: Shot; v: Verdict } | null = null;
    for (const c of reach) if (c.v.quality > cur.quality + margin && (!tired || off(c.shot) <= T.back) && (!better || c.v.quality + 0.15 * c.v.parts.near > better.v.quality + 0.15 * better.v.parts.near)) better = c;
    if (!better && tired && this.mayCut(t)) {
      const cut = this.confirmed(t, s, list, (c) => c.v.quality > cur.quality + margin && off(c.shot) <= T.back && turnTo(c.shot) >= T.cutAngle && c.v.lasts >= cur.lasts);
      if (cut) return this.take(t, cut.shot, 'cut');
    }
    if (!better) { this.betterSince = null; return; }
    this.betterSince ??= t;
    if (t - this.betterSince >= T.steady && t - this.since >= (tired ? 2 : T.age)) {
      const c = this.confirmed(t, s, [better]);
      if (c) this.take(t, c.shot, 'better');
    }
  }

  /** The eye-level band the shots are chosen in (for a readout). */
  static readonly band = BAND;
}
