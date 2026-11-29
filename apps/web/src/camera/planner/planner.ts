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
// - **The rig** (executor.ts, C09), every frame, with no search: the camera rides with the subject at the shot's
//   bearing, distance and height, and a new shot is blended to, or cut to when it is far or the way is not clear.
//   It also holds the cut limiter, which `mayCut` asks.
//
// The map proposes; the drawn scene confirms (§4.3): `probe`, when given, casts a ray in the real scene. The running
// shot is probed at every decision and a successor before it is taken; a place the scene contradicts is not trusted
// for a while.
import { Rig, visibleLens, type Safe } from '../executor.ts';
import { SubjectModel, type Subject, type SubjectIn, type Vec3 } from './subject.ts';
import { INTERIOR, lensFor, type Interior } from '../interior.ts';
import { BAND, candidates, DEG, eyeOf, judge, kindOf, NEVER, ROOM, wrap, type Distrust, type Shot, type Space, type Verdict } from './shots.ts';

/** The camera as the page has it. `safe`: the part of the frame no panel covers (-1 to 1 across and up; the whole
 *  frame without), which the subject is sized for and composed in. */
export type View = { eye: Vec3; look: Vec3; fov: number; aspect: number; safe?: Safe | null };
export type Reason = 'start' | 'ahead' | 'better' | 'wait' | 'ease' | 'replan' | 'cut' | 'stuck' | 'enter' | 'exit';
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
  /** Blind for this long, whatever was tried meanwhile, is answered by a cut (C12). */
  blind: 3,
  /** A better successor takes over only by this much score, held for `steady` seconds, from a shot this old. */
  margin: 0.04, steady: 0.9, age: 4,
  /** Behind the subject: more than `back` off its front, for `behind` seconds. */
  back: 120 * DEG, behind: 4,
  /** Ease: within this bearing and share of the distance, at the same height. Re-plan: within this bearing. */
  ease: 35 * DEG, easeDist: 0.25, replan: 100 * DEG,
  /** A cut changes the bearing by at least this (§4.8). How often one may be made, and how the camera moves, is the
   *  executor's (executor.ts MOTION). */
  cutAngle: 30 * DEG,
  /** Getting on a ride, or a ride that starts: the shot taken stands at most this far over the camera (metres),
   *  unless it is cut to. */
  board: 1.5,
  /** A place the drawn scene contradicted is not trusted for this long, within this radius. */
  distrust: 8, distrustRadius: 1.5,
};

const tmp: Vec3 = [0, 0, 0], tmp2: Vec3 = [0, 0, 0];

export class FollowPlanner {
  /** The running shot and its successor (null before the first frame, or when nothing else stands). */
  shot: Shot | null = null;
  next: Shot | null = null;
  reason: Reason = 'start';
  /** The last decision's verdicts, for tests and readouts. */
  current: Verdict | null = null;
  following: Verdict | null = null;
  private readonly rig = new Rig();
  /** Counts for a readout: decisions, changes of shot by reason and by how the rig made them (blend, cut, slow),
   *  candidates scored at the last decision. */
  readonly stats = { decisions: 0, scored: 0, changes: {} as Record<string, number>, moves: this.rig.counts };
  private readonly space: Space;
  private readonly probe: Probe | null;
  private readonly model = new SubjectModel();
  private subject: Subject | null = null;
  private kind = '';
  private decideAt = -Infinity; private since = 0; private failAt = Infinity;
  private threatened: number | null = null; private waiting = false; private blindSince: number | null = null;
  private betterSince: number | null = null;
  private behindSince: number | null = null;
  private unconfirmed = 0;
  private distrust: Distrust[] = [];
  private pendingCut = false;
  private pending: { s: Subject; view: View; from: Vec3; shots: Shot[]; at: number; out: { shot: Shot; v: Verdict }[] } | null = null;

  /** Going indoors (C11, interior.ts): the room's vantage while the subject is in a room, and that shot while it runs. */
  private readonly interior: Interior | null;
  private room: Shot | null = null;
  private lens = 45;

  constructor(space: Space, probe: Probe | null = null, interior: Interior | null = null) { this.space = space; this.probe = probe; this.interior = interior; }

  reset(): void {
    this.shot = this.next = null; this.pending = null; this.room = null; this.interior?.reset(); this.model.reset(); this.rig.reset(); this.subject = null; this.decideAt = -Infinity;
    this.failAt = Infinity; this.threatened = null; this.waiting = false; this.betterSince = null; this.behindSince = null; this.unconfirmed = 0; this.distrust = []; this.blindSince = null;
  }

  /** One frame. `t` seconds on a steady clock, `dt` since the last frame; `view` is the camera as the page has it. */
  update(t: number, dt: number, input: SubjectIn, view: View): Pose {
    const s = this.subject = this.model.update(t, dt, input), lens = visibleLens(view);
    // getting on or off a ride is another subject (C10): the shot is chosen afresh, and the rig eases to it from where the camera is
    const changed = !!this.shot && !s.jumped && s.kind !== this.kind && (s.kind === 'ride' || this.kind === 'ride');
    this.kind = s.kind;
    const indoors = this.indoors(t, dt, s, view);
    if (indoors) return indoors;
    if (!this.shot || s.jumped || changed) this.pending = null;
    if (changed) this.board(t, s, view);
    else if (!this.shot || s.jumped) this.begin(t, s, view, s.jumped && !!this.shot);
    else if (this.next && t >= this.failAt - TUNING.ahead && this.following && this.following.lasts > TUNING.ahead) this.take(t, this.next, 'ahead');
    // a decision is spread over a few frames: SLICE candidates a frame, then the choice (on the subject as it was
    // when the decision began, a tenth of a second before)
    if (!this.pending && t >= this.decideAt) { this.decideAt = t + TUNING.decide; this.pending = { s, view, from: [this.rig.eye[0], this.rig.eye[1], this.rig.eye[2]], shots: candidates(s, lens.fov, lens.aspect), at: 0, out: [] }; }
    else if (this.pending) {
      const p = this.pending, end = Math.min(p.shots.length, p.at + TUNING.slice);
      for (; p.at < end; p.at++) { const v = judge(this.space, p.s, p.shots[p.at], p.from, t, this.distrust, false); if (v.ok) p.out.push({ shot: p.shots[p.at], v }); }
      if (p.at >= p.shots.length) { this.pending = null; this.stats.scored = p.shots.length; this.decide(t, p.s, p.out.sort((a, b) => b.v.score - a.v.score)); }
    }
    const shot = this.shot!;
    const set = this.pendingCut; this.pendingCut = false;
    if (set) this.rig.cut(t, shot, s);
    const lead = input.members[0], feet: Vec3 = [lead.p[0], lead.p[1], lead.p[2]], head: Vec3 = [feet[0], feet[1] + 0.93 * (lead.height ?? 1.75), feet[2]];
    const { eye, look, change } = this.rig.step(t, dt, shot, s, this.space, view, head, feet);
    const cut = set || change === 'cut';
    return { eye, look, fov: view.fov, cut, shot: shot.anchor ? 'hold' : kindOf(shot.frame + shot.az - s.front, s.moving), reason: this.waiting ? 'wait' : this.reason, high: s.kind === 'ride' && eye[1] - s.centre[1] > BAND.high };
  }

  /** Indoors (C11): the room's vantage is the shot, taken by a cut whatever the limiter says (going in is a cut's first
   *  case; it is recorded, so the cuts after it wait their turn), and nothing is decided while it runs. When the
   *  subject has left, the best outdoor shot is cut to, as soon as one stands. Null when the ordinary planner runs. */
  private indoors(t: number, dt: number, s: Subject, view: View): Pose | null {
    const I = this.interior;
    if (!I) return null;
    if (s.jumped) { I.reset(); this.room = null; }
    const want = I.update(t, s, this.space, view.fov, this.rig.cuts.available(t));
    if (!want && !this.room) return null;
    // C12: going in or out waits for the limiter while the camera still sees the Soul from where it is (through the
    // doorway, from the room before); once the Soul is out of its sight the cut is made whatever the limiter says
    const e = this.rig.eye, wait = !this.rig.cuts.available(t) && this.space.sight(e[0], e[1], e[2], s.centre[0], s.centre[1] + 1.5, s.centre[2]) !== 1;
    if (want && want !== this.room && wait) { if (!this.room) return null; }
    else if (want && want !== this.room) {
      this.room = this.shot = want; this.next = null; this.pending = null; this.reason = 'enter'; this.since = t; this.failAt = Infinity;
      this.threatened = null; this.waiting = false; this.betterSince = null; this.behindSince = null; this.unconfirmed = 0;
      this.count('enter'); this.rig.cut(t, want, s); this.pendingCut = true; I.took(t);
    } else if (!want && !wait && t >= this.decideAt) {
      this.decideAt = t + TUNING.decide;
      const best = this.confirmed(t, s, this.scored(t, s, view, this.rig.eye));
      if (best) { this.room = null; I.left(); this.take(t, best.shot, 'exit'); return null; }
    }
    const shot = this.room!, cut = this.pendingCut; this.pendingCut = false;
    const lead = s.centre, feet: Vec3 = [lead[0], lead[1], lead[2]], head: Vec3 = [lead[0], lead[1] + 0.93 * Math.min(s.height, 1.75), lead[2]];
    // the lens follows the Soul's distance, slowly (never on the frame of a cut: the vantage's own lens is set there)
    const far = Math.hypot(shot.anchor![0] - lead[0], shot.anchor![2] - lead[2]), goal = lensFor(far);
    if (cut) this.lens = shot.fov; else this.lens += Math.max(-INTERIOR.zoom * dt, Math.min(INTERIOR.zoom * dt, goal - this.lens));
    const { eye, look } = this.rig.step(t, dt, shot, s, this.space, { ...view, fov: this.lens }, head, feet);
    return { eye, look, fov: this.lens, cut, shot: 'room', reason: this.reason, high: false };
  }

  private scored(t: number, s: Subject, view: View, from: Vec3): { shot: Shot; v: Verdict }[] {
    const lens = visibleLens(view), list = candidates(s, lens.fov, lens.aspect).map((shot) => ({ shot, v: judge(this.space, s, shot, from, t, this.distrust) }));
    this.stats.scored = list.length;
    return list.filter((c) => c.v.ok).sort((a, b) => b.v.score - a.v.score);
  }

  /** The first shot: the best from where the page's camera already is, eased into; a cut when that is far off. */
  private begin(t: number, s: Subject, view: View, jumped: boolean): void {
    this.rig.reset(); this.rig.adopt(view.eye, view.look);
    const list = this.scored(t, s, view, view.eye), best = this.confirmed(t, s, list);
    const fallback: Shot = { kind: 'hold', az: 0, frame: s.front, dist: Math.hypot(view.eye[0] - s.centre[0], view.eye[2] - s.centre[2]), height: view.eye[1] - s.centre[1], fov: view.fov, anchor: [view.eye[0], view.eye[1], view.eye[2]] };
    this.shot = best?.shot ?? fallback; this.next = null; this.reason = best ? 'start' : 'stuck'; this.since = t; this.failAt = Infinity;
    this.threatened = null; this.waiting = false; this.betterSince = null;
    const far = Math.hypot(view.eye[0] - s.centre[0], view.eye[1] - s.centre[1], view.eye[2] - s.centre[2]);
    if (best && (jumped || far > 4 * best.shot.dist + 10 || !(far > 0.5))) this.pendingCut = true;
    this.count(this.reason);
  }

  /** Getting on or off a ride, or a ride that starts or stops (C10): the shot is chosen afresh. It is never taken by
   *  a climb: a shot more than `board` over the camera is cut to when a cut may be made (boarding may cut), else the
   *  best the camera reaches without that rise is eased to; only where neither stands does it rise, as slowly as the
   *  rig moves. (On the reel a Soul getting on a carousel took the camera 2 m up in 2 s to the ride's high view.) */
  private board(t: number, s: Subject, view: View): void {
    const list = this.scored(t, s, view, this.rig.eye), over = (c: Shot) => eyeOf(c, s.centre[0], s.centre[1], s.centre[2], tmp2)[1] - this.rig.eye[1];
    const best = this.confirmed(t, s, list);
    if (!best) return;
    if (over(best.shot) <= TUNING.board) return this.take(t, best.shot, 'start');
    if (this.rig.cuts.urgent(t)) return this.take(t, best.shot, 'cut');
    this.take(t, (this.confirmed(t, s, list, (c) => over(c.shot) <= TUNING.board) ?? best).shot, 'start');
  }

  private count(reason: string): void { this.stats.changes[reason] = (this.stats.changes[reason] ?? 0) + 1; }

  private take(t: number, shot: Shot, reason: Reason): void {
    this.shot = shot; this.reason = reason; this.since = t; this.failAt = Infinity; this.next = null; this.following = null;
    this.betterSince = null; this.threatened = null; this.waiting = false; this.unconfirmed = 0; this.pending = null;
    if (reason === 'cut' || reason === 'exit') this.pendingCut = true;
    this.count(reason);
  }

  /** Whether the forecast has the subject in a room within a second and a half (with rooms to go into: C11). */
  private entering(s: Subject): boolean {
    if (!this.interior) return false;
    for (const i of [2, 4, 6]) if (this.space.roomAt(s.path[i * 3], s.path[i * 3 + 1] + 1, s.path[i * 3 + 2]) !== 0) return true;
    return false;
  }

  private mayCut(t: number): boolean {
    return this.rig.cuts.available(t);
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
  private wayClear(to: Vec3, arc = true): boolean {
    const a = this.rig.eye, sp = this.space;
    if (sp.sight(a[0], a[1], a[2], to[0], to[1], to[2]) === 1) return false;
    const mx = (a[0] + to[0]) / 2, my = (a[1] + to[1]) / 2, mz = (a[2] + to[2]) / 2;
    if (sp.clearance(mx, my, mz, 1) < ROOM) return false;
    // and the arc the rig would ride round the subject (executor.ts `change` tests the same four places): a shot is
    // within reach only when that is clear too, so a smooth change never asks for a move through what stands between
    const c = this.subject?.centre;
    if (!c || !arc) return true; // (a hold is slid to in a straight line)
    const b0 = Math.atan2(a[2] - c[2], a[0] - c[0]), d0 = Math.hypot(a[0] - c[0], a[2] - c[2]), b1 = Math.atan2(to[2] - c[2], to[0] - c[0]), d1 = Math.hypot(to[0] - c[0], to[2] - c[2]);
    if (d0 < 1e-3 || d1 < 1e-3) return true;
    const db = wrap(b1 - b0);
    let px = a[0], py = a[1], pz = a[2];
    for (let i = 1; i <= 4; i++) {
      const u = i / 4, b = b0 + db * u, d = d0 + (d1 - d0) * u, x = c[0] + Math.cos(b) * d, y = a[1] + (to[1] - a[1]) * u, z = c[2] + Math.sin(b) * d;
      if (sp.sight(px, py, pz, x, y, z) === 1 || (i < 4 && sp.clearance(x, y, z, 1) < ROOM)) return false;
      px = x; py = y; pz = z;
    }
    return true;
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
    const reach = list.slice(0, 48).filter((c) => turnTo(c.shot) <= T.replan && this.wayClear(eyeOf(c.shot, s.centre[0], s.centre[1], s.centre[2], tmp2), !c.shot.anchor));
    const heir = reach[0] ?? list[0] ?? null;
    this.next = heir?.shot ?? null; this.following = heir?.v ?? null;

    // a cut sets the camera down anywhere, so it is chosen by the shot itself, never by how near it is to the view in
    // hand (C12: a cut in Eden's streets went to a hold 15 m off, beside the old view, and lost the Soul for 8 s)
    const best = cutNow || cur.lasts <= T.ahead || this.behindSince !== null ? [...list].sort((a, b) => b.v.quality - a.v.quality) : list;
    if (!cutNow) this.blindSince = null;
    if (cutNow) {
      // the ladder (§4.7): wait, ease, re-plan, cut. Every rung keeps the camera at its height or lower.
      this.threatened ??= t; this.betterSince = null; this.blindSince ??= t;
      const waited = t - this.threatened;
      if (waited < T.wait && (cur.ok ? waited < 1 : cur.clears <= T.wait)) { this.waiting = true; return; }
      this.waiting = false;
      // (a ride's shots are high on purpose, §10: among them any height may answer)
      const level = (c: Shot) => s.kind === 'ride' || eyeOf(c, s.centre[0], s.centre[1], s.centre[2], tmp2)[1] - s.centre[1] <= height + 0.05;
      // blind through one answer after another for `blind` seconds: a cut, as soon as the spacing allows one
      if (t - this.blindSince >= T.blind && this.rig.cuts.urgent(t)) { const cut = this.confirmed(t, s, best, (c) => level(c.shot)); if (cut) return this.take(t, cut.shot, 'cut'); }
      const ease = this.confirmed(t, s, list, (c) => !c.shot.anchor === !shot.anchor && Math.abs(c.shot.height - shot.height) < 0.05 && Math.abs(c.shot.dist - shot.dist) <= T.easeDist * shot.dist && turnTo(c.shot) <= T.ease);
      if (ease) return this.take(t, ease.shot, 'ease');
      const replan = this.confirmed(t, s, list, (c) => level(c.shot) && turnTo(c.shot) <= T.replan && this.wayClear(eyeOf(c.shot, s.centre[0], s.centre[1], s.centre[2], tmp2), !c.shot.anchor));
      if (replan) return this.take(t, replan.shot, 'replan');
      if (this.mayCut(t)) {
        const cut = this.confirmed(t, s, best, (c) => level(c.shot) && turnTo(c.shot) >= T.cutAngle);
        if (cut) return this.take(t, cut.shot, 'cut');
      }
      // (C12: any shot at all only by a clear way; where there is none, a cut once the spacing allows, and until then
      // the camera stands and watches: it never moves through what stands between)
      const any = this.confirmed(t, s, list, (c) => level(c.shot) && this.wayClear(eyeOf(c.shot, s.centre[0], s.centre[1], s.centre[2], tmp2), !c.shot.anchor));
      if (any) return this.take(t, any.shot, 'replan');
      if (this.rig.cuts.urgent(t)) { const cut = this.confirmed(t, s, best, (c) => level(c.shot)); if (cut) return this.take(t, cut.shot, 'cut'); }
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
      // (C12: not when the Soul is about to go into a room: the cut inside is coming, and this one fell 1.2 s before it)
      if (this.mayCut(t) && !this.entering(s)) {
        const cut = this.confirmed(t, s, best, (c) => c.v.lasts > cur.lasts + 1 && turnTo(c.shot) >= T.cutAngle);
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
      const cut = this.confirmed(t, s, best, (c) => c.v.quality > cur.quality + margin && off(c.shot) <= T.back && turnTo(c.shot) >= T.cutAngle && c.v.lasts >= cur.lasts);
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
