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
// C15 (#5355): a change of shot the camera chooses is for a natural moment (a turn, a start, a stop, a beat, a
// destination coming near) or for a shot that has had a long time; the shots that are for a moment only (close, high
// wide, big-sky wide) are offered through `Scene` and taken here on purpose; a cut keeps to its side of the line of
// action; ties are broken by a seed.
//
// C19 (#5359): a subject that carries `SubjectIn.scene` (a group from subject-group.ts, or one of its members filmed
// closer) is filmed as a scene: the camera takes one side of the scene's line and keeps it across a change of subject
// within the scene (`sceneSide`), a scene may open on a high wide (a big one stays there), and a group is held, not
// re-framed at each start and stop. Nothing here runs without `scene`: Follow of one Soul does not change.
//
// The map proposes; the drawn scene confirms (§4.3): `probe`, when given, casts a ray in the real scene. The running
// shot is probed at every decision and a successor before it is taken; a place the scene contradicts is not trusted
// for a while.
import { MOTION, Rig, visibleLens, type Safe } from '../executor.ts';
import { SAMPLES, STEP, SubjectModel, type SceneIn, type Subject, type SubjectIn, type Vec3 } from './subject.ts';
import { INTERIOR, lensFor, type Interior } from '../interior.ts';
import { BLOCKED } from '../space-map/space-map.ts';
import { arriving, BAND, BEAT, candidates, DEG, eyeOf, judge, kindOf, NEVER, ROOM, SCENE, sideAlong, sideOf, typeOf, wrap, type Distrust, type Scene, type Shot, type Space, type Verdict } from './shots.ts';

/** The camera as the page has it. `safe`: the part of the frame no panel covers (-1 to 1 across and up; the whole
 *  frame without), which the subject is sized for and composed in. */
export type View = {
  eye: Vec3; look: Vec3; fov: number; aspect: number; safe?: Safe | null;
  /** Toward the sun, a unit vector, by day (C15: the sun is kept out of the lens); null or unset when not known. */
  sun?: Vec3 | null;
};
export type Reason = 'start' | 'ahead' | 'better' | 'wait' | 'ease' | 'replan' | 'cut' | 'stuck' | 'enter' | 'exit' | 'recover';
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
  /** A standing camera is in its subject's way when the forecast brings the subject, or its company moving with
   *  it, this near the camera (metres). (#5835: 2.2 before; on Eden's street the Soul walked past a hold 2.4 m from
   *  the lens, her torso filling the frame.) */
  inWay: 3.2,
  /** #5835, a walker's lane: no hold is taken ahead of her and under this many metres beside her line, or this near
   *  where the forecast has her; and a move round her keeps this much room. */
  lane: 3.2, laneRoom: 0.8,
  /** Recovery (C17): the subject lost for this long with no rung of the ladder taken; seconds between two recovery
   *  cuts; and how far behind the subject the last resort travels, metres. */
  lost: 2, recoverGap: 8, recoverTrail: 3.5,
  /** A cut view is waited out when the forecast clears it within this (§4.7). */
  wait: 1.5,
  /** Blind for this long, whatever was tried meanwhile, is answered by a cut (C12). */
  blind: 3,
  /** A better successor takes over only by this much score, held for `steady` seconds, from a shot this old. */
  // (C15: a change is for a natural moment. `margin` is for the middle of a stretch; `marginMoment` for a beat, a
  // destination coming near, a first shot, and a shot older than `long` (walking) or `longStill`; `marginTurn` for
  // the `moment` seconds after a turn, a start or a stop: a moment allows a change, it does not ask for one, and a
  // jogger that turned about every few seconds had a new shot at every turn.)
  // (C17, round a walker: `margin` and `marginTurn` 0.12 and `marginWalk` in place of `marginMoment`: on a 40 s walk
  // through a town the camera changed its shot ten times, and each change is a move round the walker. A still
  // subject and a ride keep what they had: `marginCalm`, in the middle of a stretch and at a moment.)
  margin: 0.12, marginCalm: [0.07, 0.04], marginMoment: 0.02, marginWalk: 0.05, marginTurn: 0.12, steady: 0.9, age: 5, ageMoment: 2, moment: 6, long: 14, longStill: 24,
  /** Round a still subject, beats or no (a talker nods and gestures all the time), moves of the camera's own choosing
   *  are this far apart; a close shot is the exception. */
  stillGap: 8,
  /** After a turn-back the camera is behind its subject at once: it tires of that this soon. */
  turned: 1.5,
  /** A cut from behind to the face is worth it for a view that lasts this long (C15: in a street with turns no view
   *  from in front lasts the whole forecast, and the camera stayed behind for 8 s with a cut to give). */
  faceLasts: 2.5,
  /** The body covered in the drawn scene for this long is tired of as a view from behind is; a shot taken for that
   *  has `coveredAge` seconds before the next is (where nothing shows the body, the camera does not hunt). */
  covered: 1.5, coveredAge: 5,
  /** A view from behind for a destination coming near is held this long at most (the scorecard's "behind" is 6 s). */
  arrive: 6.5,
  /** The close shot (C15): the subject has stood this long; none in the `closeRest` seconds after one. */
  settle: 1.2, closeRest: 30, closeTurn: 130 * DEG, closeHold: 6,
  /** The big-sky wide: on a walk this long, none in the `vistaRest` seconds after one. */
  vistaWalk: 12, vistaShot: 8, vistaRest: 45, vistaLong: 10, vistaTurn: 40 * DEG,
  /** Slow moves (`Shot.over`), seconds: a push in or out, an arc at a beat or on a long hold, the way down from a
   *  high wide. A high wide is held for `wideHold`. */
  push: 5, arc: 7, round: 3.5, descend: 6, wideHold: 4,
  /** A blend round a walker is tested for a clear way over this long (the executor's blends take 1.5 to 4 s). */
  blend: 3,
  /** Behind the subject: more than `back` off its front, for `behind` seconds (`behindWalk` for a walker, #5835: where
   *  the camera's eye is, not only where its shot stands). */
  back: 120 * DEG, behind: 4, behindWalk: 2,
  /** Ease: within this bearing and share of the distance, at the same height. Re-plan: within this bearing. */
  ease: 35 * DEG, easeDist: 0.25, replan: 100 * DEG,
  /** A cut changes the bearing by at least this (§4.8). How often one may be made, and how the camera moves, is the
   *  executor's (executor.ts MOTION). */
  cutAngle: 30 * DEG,
  /** A place the drawn scene contradicted is not trusted for this long, within this radius. */
  distrust: 8, distrustRadius: 1.5,
  /** C19, a scene: its high wide is held this long (a big scene's for as long as it lasts), and a better shot takes
   *  over a group's only by `sceneHold` (`marginMoment` once the shot is old): a group is held, not re-framed. */
  sceneWide: 6, sceneHold: 0.15,
};

const tmp: Vec3 = [0, 0, 0], tmp2: Vec3 = [0, 0, 0];

/** #5835: a Soul that walks somewhere on its own feet (not a ride or a rider, not one that goes nowhere): the street
 *  rules below are for it only. */
const walking = (s: Subject) => s.moving && s.kind !== 'ride' && !s.rider && !s.roam;
/** #5835 R1: a walker's way is no place for a standing camera: a hold ahead of her and under `lane` metres beside her
 *  line, or within `lane` of where the forecast has her (she walked up to one on Eden's street and past it 2.4 m off). */
function inLane(s: Subject, shot: Shot): boolean {
  if (shot.kind !== 'hold' || !shot.anchor) return false;
  const a = shot.anchor, dx = a[0] - s.centre[0], dz = a[2] - s.centre[2], c = Math.cos(s.front), n = Math.sin(s.front);
  if (dx * c + dz * n > 0 && Math.abs(dz * c - dx * n) < TUNING.lane) return true;
  for (let k = 0; k < SAMPLES * 3; k += 3) if (Math.hypot(a[0] - s.path[k], a[2] - s.path[k + 2]) < TUNING.lane) return true;
  return false;
}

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
  private pending: { s: Subject; view: View; from: Vec3; shots: Shot[]; at: number; out: { shot: Shot; v: Verdict }[]; ctx: Scene } | null = null;
  /** C15: the running shot's type and the one before it; when the last close shot and big-sky wide were taken; and
   *  whether the camera is still on its way down from a high wide. */
  private types: string[] = [];
  private lastClose = -Infinity; private lastVista = -Infinity; private fromWide = false;
  private lastRecover = -Infinity; private resort = false;
  private readonly seed: number; private side = 0;
  private arrivingSince: number | null = null; private roamSince: number | null = null; private coveredSince: number | null = null;
  /** C19: this frame's scene (`SubjectIn.scene`), its id, and the side of its line the camera took (-1, 1; 0 before
   *  one is taken). The side outlives a change of subject within the scene; a new scene id clears it. */
  private sceneIn: SceneIn | null = null; private sceneId: string | null = null; private sceneSide = 0; private sceneRef = 0;
  /** C21: this frame's subject was set down by Broadcast (`SubjectIn.direct`): no opening high wide of its own. */
  private direct = false;
  /** C21 fix round: this frame's subject has all its Souls in the picture (`SubjectIn.same`, with `direct` only). */
  private same = false;
  /** #5708: this frame asks for a fresh shot, clearly unlike the view in hand, moved to (`SubjectIn.fresh`, with `direct`). */
  private fresh = false;
  /** #5771: this frame's new lead is the scene on screen, one of its members, or Souls already in the picture (`direct`
   *  only): a new angle on what is shown, so the camera moves to it and never cuts. */
  private glide = false;

  /** Going indoors (C11, interior.ts): the room's vantage while the subject is in a room, and that shot while it runs. */
  private readonly interior: Interior | null;
  private room: Shot | null = null;
  private lens = 45;

  /** `seed`: any number; the same seed breaks ties the same way (the owner's note on in front or behind: seeded, so a
   *  scene filmed twice is filmed alike). The interior is handed the probe: the drawn scene's word on a vantage (C16). */
  constructor(space: Space, probe: Probe | null = null, interior: Interior | null = null, seed = 0) { this.space = space; this.probe = probe; this.interior = interior; this.seed = seed | 0; if (interior && probe) interior.plans.look = probe; }

  reset(): void {
    this.shot = this.next = null; this.pending = null; this.room = null; this.interior?.reset(); this.model.reset(); this.rig.reset(); this.subject = null; this.decideAt = -Infinity;
    this.failAt = Infinity; this.threatened = null; this.waiting = false; this.betterSince = null; this.behindSince = null; this.unconfirmed = 0; this.distrust = []; this.blindSince = null;
    this.types = []; this.lastClose = this.lastVista = this.lastRecover = -Infinity; this.resort = false; this.fromWide = false; this.side = 0; this.arrivingSince = this.roamSince = this.coveredSince = null;
    this.sceneIn = null; this.sceneId = null; this.sceneSide = 0;
  }

  /** C19: the side of the scene's line a shot's camera stands on, seen from the scene's centre (0 without a line). */
  private sceneSideOf(s: Subject, shot: Shot): number {
    const sc = this.sceneIn;
    if (!sc || sc.line === null) return 0;
    const e = eyeOf(shot, s.centre[0], s.centre[1], s.centre[2], tmp2);
    return sideAlong(sc.line, this.sceneSide ? this.sceneRef : sc.line, Math.atan2(e[2] - sc.at[1], e[0] - sc.at[0])).side;
  }
  /** C19: a shot on the far side of the scene's line from the one the camera took. */
  private crosses(s: Subject, shot: Shot): boolean { return !!this.sceneSide && this.sceneSideOf(s, shot) === -this.sceneSide; }

  /** What a decision knows beyond the subject (shots.ts `Scene`). `opening`: the camera is being set down afresh. */
  private scene(t: number, s: Subject, view: View, opening = false): Scene {
    const T = TUNING, e = this.rig.eye, plain = s.kind === 'soul' && !s.rider, shot = this.shot;
    if (!this.side) {
      // the favourite side, from the seed and where the subject was first seen (to 8 m)
      let h = (this.seed ^ Math.imul(Math.round(s.centre[0] / 8), 73856093) ^ Math.imul(Math.round(s.centre[2] / 8), 19349663)) | 0;
      h = Math.imul(h ^ (h >>> 15), 0x2c1b3c6d); h ^= h >>> 12;
      this.side = h & 1 ? 1 : -1;
    }
    let room: Scene['room'] = null;
    if (s.moving && plain && this.space.trackRoom) {
      let length = 0;
      for (let i = 3; i < s.path.length; i += 3) length += Math.hypot(s.path[i] - s.path[i - 3], s.path[i + 2] - s.path[i - 1]);
      const d = shot && !shot.anchor ? shot.dist : 5;
      room = { left: this.space.trackRoom(s.path, 'left', d), right: this.space.trackRoom(s.path, 'right', d), length };
    }
    // (a close shot has `closeHold` seconds once the camera has come to it: after that it no longer fits the moment,
    // whatever began meanwhile)
    // walking up to a destination: for as long as a walk of that length takes and no longer (a reservation the world
    // still holds from before, with the Soul passing by its thing, is not an arrival)
    this.arrivingSince = arriving(s) ? this.arrivingSince ?? t : null;
    const arrive = this.arrivingSince !== null && t - this.arrivingSince <= T.arrive;
    const beat = s.beatKind === 'begin' && !(shot?.kind === 'close' && t - this.since > (shot.over ?? 0) + T.closeHold) ? t - s.beat : Infinity;
    return {
      sun: view.sun ?? null, beat, room, favour: this.side, arriving: arrive,
      close: plain && !opening && !s.moving && s.stood >= T.settle && beat <= BEAT && t - this.lastClose >= T.closeRest && shot?.kind !== 'close' && !shot?.high,
      wide: this.sceneIn ? opening && (!!this.sceneIn.wide || s.radius > SCENE.big) : plain && opening && !this.direct,
      ...(this.sceneIn && s.kind === 'group' ? { scene: true } : {}),
      vista: plain && !opening && s.moving && s.walked >= T.vistaWalk && !!shot && !shot.drop && t - this.since >= T.vistaShot && t - this.lastVista >= T.vistaRest,
      ...(this.types.length && !opening ? { recent: this.types } : {}),
      side: shot && !opening ? sideOf(s.line, Math.atan2(e[2] - s.centre[2], e[0] - s.centre[0])) : 0,
    };
  }

  /** One frame. `t` seconds on a steady clock, `dt` since the last frame; `view` is the camera as the page has it. */
  update(t: number, dt: number, input: SubjectIn, view: View): Pose {
    // C19: the scene this subject belongs to; a new one (or none) forgets the side of the last one's line
    this.sceneIn = input.scene ?? null; this.direct = !!input.direct; this.same = this.direct && !!input.same; this.fresh = this.direct && !!input.fresh;
    // (#5771: the scene on screen stays the scene: a beat from it to one of its members, or back, is no change of scene)
    this.glide = this.direct && (this.same || this.fresh || (!!this.sceneIn && this.sceneIn.id === this.sceneId));
    if ((this.sceneIn?.id ?? null) !== this.sceneId) { this.sceneId = this.sceneIn?.id ?? null; this.sceneSide = 0; }
    // (the line turns as its members move: the side is read against the way along it the camera took its side)
    if (this.sceneSide && this.sceneIn?.line != null) this.sceneRef = sideAlong(this.sceneIn.line, this.sceneRef, 0).ref;
    const s = this.subject = this.model.update(t, dt, input), lens = visibleLens(view);
    // getting on or off a ride is another subject (C10): the shot is chosen afresh, and the rig eases to it from where the camera is
    const changed = !!this.shot && !s.jumped && s.kind !== this.kind && (s.kind === 'ride' || this.kind === 'ride');
    this.kind = s.kind;
    const indoors = this.indoors(t, dt, s, view);
    if (indoors) return indoors;
    if (!this.shot || s.jumped || changed || this.fresh) this.pending = null;
    this.rig.line = s.line;
    // (C15: no cut of the executor's own with the Soul about to go into a room, or walking up to its destination: the
    // cut inside, or the beat, is coming, and two cuts fell 1.2 s apart at a church door)
    this.rig.calm = this.entering(s, true) || this.arrivingSince !== null;
    if (changed) { const best = this.confirmed(t, s, this.scored(t, s, view, this.rig.eye)); if (best) this.take(t, best.shot, 'start'); }
    else if (!this.shot || s.jumped || this.fresh) this.begin(t, s, view, (s.jumped && !!this.shot) || this.fresh);
    else if (this.next && t >= this.failAt - TUNING.ahead && this.following && this.following.lasts > TUNING.ahead) this.take(t, this.next, 'ahead');
    // a decision is spread over a few frames: SLICE candidates a frame, then the choice (on the subject as it was
    // when the decision began, a tenth of a second before)
    if (!this.pending && t >= this.decideAt) { this.decideAt = t + TUNING.decide; const ctx = this.scene(t, s, view); this.pending = { s, view, from: [this.rig.eye[0], this.rig.eye[1], this.rig.eye[2]], shots: candidates(s, lens.fov, lens.aspect, ctx), at: 0, out: [], ctx }; }
    else if (this.pending) {
      const p = this.pending, end = Math.min(p.shots.length, p.at + TUNING.slice);
      for (; p.at < end; p.at++) { const v = judge(this.space, p.s, p.shots[p.at], p.from, t, this.distrust, false, p.ctx); if (v.ok) p.out.push({ shot: p.shots[p.at], v }); }
      if (p.at >= p.shots.length) { this.pending = null; this.stats.scored = p.shots.length; this.decide(t, p.s, p.out.sort((a, b) => b.v.score - a.v.score), p.ctx); }
    }
    const shot = this.shot!;
    // C19: the camera takes the side of the scene's line its first shot off the line stands on, and keeps it (a high
    // wide is above the scene, and the way down from it chooses; a big scene's high wide is its shot, and takes it)
    if (this.sceneIn && this.sceneIn.line !== null && !this.sceneSide && (!shot.high || s.radius > SCENE.big)) { this.sceneSide = this.sceneSideOf(s, shot); this.sceneRef = this.sceneIn.line; }
    const set = this.pendingCut; this.pendingCut = false;
    if (set) this.rig.cut(t, shot, s);
    // (#5771: in Broadcast a better shot of the same subject is the camera's own choice: the rig moves to it, slowly
    // where it is far, and cuts only where the way there is blocked. Follow keeps the rig's cut in place of a far move:
    // aboard a ride or up a slope the slow move hangs low or climbs, rides.test.ts and the recovery tests)
    if (this.reason === 'better' && this.direct) this.rig.calm = true;
    const lead = input.members[0], feet: Vec3 = [lead.p[0], lead.p[1], lead.p[2]], head: Vec3 = [feet[0], feet[1] + 0.93 * (lead.height ?? 1.75), feet[2]];
    const { eye, look, change } = this.rig.step(t, dt, shot, s, this.space, view, head, feet);
    const cut = set || change === 'cut', above = eye[1] - s.centre[1] > BAND.high;
    if (shot.high) this.fromWide = true; else if (!above) this.fromWide = false;
    // the shot as it reads now: its own slow move while that runs (an arc, a push), a close shot, a high wide, else
    // a hold or how the travelling shot stands to its subject
    const name = shot.over && shot.move && t - this.since < shot.over ? shot.move : shot.kind === 'close' || shot.kind === 'wide' ? shot.kind : shot.anchor ? 'hold' : kindOf(shot.frame + shot.az - s.front, s.moving);
    return { eye, look, fov: view.fov, cut, shot: name, reason: this.waiting ? 'wait' : this.reason, high: above && (s.kind === 'ride' || !!s.rider?.down || this.fromWide) };
  }

  /** Indoors (C11): the room's vantage is the shot, taken by a cut whatever the limiter says (going in is a cut's first
   *  case; it is recorded, so the cuts after it wait their turn), and nothing is decided while it runs. When the
   *  subject has left, the best outdoor shot is cut to, as soon as one stands. Null when the ordinary planner runs. */
  private indoors(t: number, dt: number, s: Subject, view: View): Pose | null {
    const I = this.interior;
    if (!I) return null;
    if (s.jumped) { I.reset(); this.room = null; }
    const want = I.update(t, s, this.space, view.fov, this.rig.cuts.available(t), this.rig.cuts.urgent(t));
    if (!want && !this.room) return null;
    // C12: going in or out waits for the limiter while the camera still sees the Soul from where it is (through the
    // doorway, from the room before); once the Soul is out of its sight the cut is made whatever the limiter says.
    // (C16: nor through another storey's floor, which the map does not hold.)
    // C16: a settled Soul's close view keeps only the limiter's spacing; a small room's view taken as the Soul went in is
    // cut to at once, like going in (from the room before, door leaves the map does not hold hid a Soul in a kitchen for 16 s)
    const e = this.rig.eye, small = I.atOnce;
    const wait = !small && !(I.spacedOnly ? this.rig.cuts.urgent(t) : this.rig.cuts.available(t)) && this.space.sight(e[0], e[1], e[2], s.centre[0], s.centre[1] + 1.5, s.centre[2]) !== 1 && !I.plans.floorBetween(e, s.centre[0], s.centre[1] + 1.5, s.centre[2]) && (!want || want === this.room || this.real(s, e));
    if (want && want !== this.room && wait) { if (!this.room) return null; }
    else if (want && want !== this.room) {
      this.room = this.shot = want; this.next = null; this.pending = null; this.reason = 'enter'; this.since = t; this.failAt = Infinity;
      this.threatened = null; this.waiting = false; this.betterSince = null; this.behindSince = null; this.unconfirmed = 0;
      this.count('enter'); this.rig.cut(t, want, s); this.pendingCut = true; I.took(t);
    } else if (!want && !wait && t >= this.decideAt && (I.handed || this.space.roomAt(s.centre[0], s.centre[1] + 1, s.centre[2]) === 0 && !this.entering(s, true))) {
      // (C15: only once the Soul is out of every room, and not on its way into the next: a doorway between two rooms
      // is in neither. The nearer framings of this task fit inside a living room and stand in a doorway, and an
      // ordinary shot taken there lost the Soul in the next room; rooms are the vantages' own, C16.)
      // (The one room left with the Soul in it: a hall whose vantage has lost it and which C16 hands to the ordinary
      // shots; without that the camera stood at the lost vantage for as long as the Soul was in the hall.)
      this.decideAt = t + TUNING.decide;
      const best = this.confirmed(t, s, this.scored(t, s, view, this.rig.eye));
      if (best) { this.room = null; I.left(); this.take(t, best.shot, 'exit'); return null; }
    }
    const shot = this.room!, cut = this.pendingCut; this.pendingCut = false;
    const lead = s.centre, feet: Vec3 = [lead[0], lead[1], lead[2]], head: Vec3 = [lead[0], lead[1] + 0.93 * Math.min(s.height, 1.75), lead[2]];
    // the lens follows the Soul's distance, slowly (never on the frame of a cut: the vantage's own lens is set there)
    const far = Math.hypot(shot.anchor![0] - lead[0], shot.anchor![2] - lead[2]), goal = lensFor(far, I.fill, I.wide);
    if (cut) this.lens = shot.fov; else this.lens += Math.max(-INTERIOR.zoom * dt, Math.min(INTERIOR.zoom * dt, goal - this.lens));
    const { eye, look } = this.rig.step(t, dt, shot, s, this.space, { ...view, fov: this.lens }, head, feet);
    return { eye, look, fov: this.lens, cut, shot: I.kind && I.kind !== 'corner' && I.kind !== 'door' ? `room-${I.kind}` : 'room', reason: this.reason, high: false };
  }

  private scored(t: number, s: Subject, view: View, from: Vec3, opening = false): { shot: Shot; v: Verdict }[] {
    const lens = visibleLens(view), ctx = this.scene(t, s, view, opening), list = candidates(s, lens.fov, lens.aspect, ctx).map((shot) => ({ shot, v: judge(this.space, s, shot, from, t, this.distrust, true, ctx) }));
    this.stats.scored = list.length;
    // (a close shot and a big-sky wide are taken on purpose, at their moment, by a decision: never as a first shot)
    // (C19: and never from the far side of a scene's line; #5835: nor a hold in a walker's way)
    const lane = walking(s);
    return list.filter((c) => c.v.ok && c.shot.kind !== 'close' && !c.shot.drop && !this.crosses(s, c.shot) && !(lane && inLane(s, c.shot))).sort((a, b) => b.v.score - a.v.score);
  }

  /** The first shot: the best from where the page's camera already is, eased into; a cut when that is far off. */
  private begin(t: number, s: Subject, view: View, jumped: boolean): void {
    // (#5771: a new angle on what is on screen is a move from the shot in hand: the rig keeps running it, so it moves
    // to the new shot and makes no cut of its own, unless the way there is blocked: the hard rules keep that cut)
    const glide = jumped && this.glide && !!this.shot;
    if (!glide) this.rig.reset();
    this.rig.adopt(view.eye, view.look);
    if (glide) this.rig.calm = true;
    // an opening (C15): the camera is set down afresh, so a high wide may open on the subject, where it has a view
    // (C19: a scene that asks for a high wide, or a big one, opens on the best high wide there is)
    const far = Math.hypot(view.eye[0] - s.centre[0], view.eye[1] - s.centre[1], view.eye[2] - s.centre[2]), opening = !glide && (jumped || far > 34 || !(far > 0.5) || !!this.sceneIn?.wide);
    this.shot = null; this.types = [];
    const list = this.scored(t, s, view, view.eye, opening), establish = !!this.sceneIn && opening && (!!this.sceneIn.wide || s.radius > SCENE.big);
    // (it is cut to, so it is chosen by the shot itself, not by how near it is to the view in hand)
    const pick = (l: typeof list) => (establish ? this.confirmed(t, s, [...l].sort((a, b) => b.v.quality - a.v.quality), (c) => !!c.shot.high) : null) ?? this.confirmed(t, s, l);
    // (#5708: a fresh shot is the best of those that frame the subject clearly unlike the view in hand, where one stands)
    const best = (this.fresh ? pick(list.filter((c) => this.clearly(s, c.shot, view.eye))) : null) ?? pick(list);
    const fallback: Shot = { kind: 'hold', az: 0, frame: s.front, dist: Math.hypot(view.eye[0] - s.centre[0], view.eye[2] - s.centre[2]), height: view.eye[1] - s.centre[1], fov: view.fov, anchor: [view.eye[0], view.eye[1], view.eye[2]] };
    this.shot = best?.shot ?? fallback; this.next = null; this.reason = best ? 'start' : 'stuck'; this.since = t; this.failAt = Infinity;
    this.threatened = null; this.waiting = false; this.betterSince = null;
    this.types = [typeOf(s, this.shot)];
    // (#5771: a cut only for a new subject or scene; a glide is a move, whatever the framing it goes to, unless no clear
    // way leads there: then the hard rule, no view through what stands between, keeps the cut)
    if (best && (glide ? !(far > 0.5) || !this.wayClear(eyeOf(best.shot, s.centre[0], s.centre[1], s.centre[2], tmp2), !best.shot.anchor) : jumped || far > 4 * best.shot.dist + 10 || !(far > 0.5) || (opening && best.shot.high))) this.pendingCut = true;
    this.count(this.reason);
  }

  /** C21 fix round: whether `shot` frames the subject clearly differently from a camera at `eye`, by the executor's
   *  own measure of a cut worth making: its bearing round the subject differs by MOTION.cutAngle or more, or its
   *  distance by a factor of MOTION.cutSize or more. */
  private clearly(s: Subject, shot: Shot, eye: Vec3): boolean {
    const c = s.centre, e = eyeOf(shot, c[0], c[1], c[2], [0, 0, 0]);
    const turn = Math.abs(wrap(Math.atan2(e[2] - c[2], e[0] - c[0]) - Math.atan2(eye[2] - c[2], eye[0] - c[0])));
    const a = Math.hypot(e[0] - c[0], e[1] - c[1], e[2] - c[2]), b = Math.hypot(eye[0] - c[0], eye[1] - c[1], eye[2] - c[2]);
    return turn >= MOTION.cutAngle || Math.max(a, b) >= MOTION.cutSize * Math.max(1e-3, Math.min(a, b));
  }

  /** C21 fix round: a cut Broadcast made at `t` (this planner's clock) on another path, or one the rig did not record
   *  (a start after a change of subject): the rig's limiter counts it, so the planner's own cuts keep their spacing
   *  from every cut on screen. */
  noteCut(t: number): void { this.rig.cuts.seen(t); }

  private count(reason: string): void { this.stats.changes[reason] = (this.stats.changes[reason] ?? 0) + 1; }

  private take(t: number, shot: Shot, reason: Reason): void {
    if (this.subject) this.types = [typeOf(this.subject, shot), ...this.types].slice(0, 2);
    if (shot.kind === 'close') this.lastClose = t;
    if (shot.drop) this.lastVista = t;
    this.shot = shot; this.reason = reason; this.since = t; this.failAt = Infinity; this.next = null; this.following = null; this.resort = false;
    this.betterSince = null; this.threatened = null; this.waiting = false; this.unconfirmed = 0; this.pending = null;
    if (reason === 'cut' || reason === 'exit' || reason === 'recover') this.pendingCut = true;
    this.count(reason);  }

  /** Whether the forecast has the subject in a room within two and a half seconds (with rooms to go into: C11; C16:
   *  a second and a half let a cut fall 1.6 s before the one inside a tower, whose stair delays that one); `soon`:
   *  within three seconds (C15: no decision of the planner's own, and a calm rig, that near a room). */
  private entering(s: Subject, soon = false): boolean {
    if (!this.interior) return false;
    for (const i of soon ? [2, 4, 6, 8, 10, 12] : [2, 4, 6, 8, 10]) if (this.space.roomAt(s.path[i * 3], s.path[i * 3 + 1] + 1, s.path[i * 3 + 2]) !== 0) return true;
    return false;
  }

  private mayCut(t: number): boolean {
    return this.rig.cuts.available(t);
  }

  /** Whether the drawn scene sees the subject's head from `eye` (true without a probe). */
  private real(s: Subject, eye: Vec3, body = false, head = true): boolean {
    if (!this.probe) return true;
    const cx = s.centre[0], cz = s.centre[2], flat = Math.hypot(eye[0] - cx, eye[2] - cz), u = flat > 1e-6 ? Math.min(0.9, s.shell / flat) : 0;
    const x = cx + (eye[0] - cx) * u, z = cz + (eye[2] - cz) * u;
    // (C15, `body`: a shot the camera chooses for its looks must show the body too: a load carried in front of it, a
    // counter, a neighbour stand in the drawn scene and not on the map)
    return (!head || this.probe(eye[0], eye[1], eye[2], x, s.centre[1] + Math.min(s.height, 2.6) * 0.9, z)) && (!body || this.probe(eye[0], eye[1], eye[2], x, s.centre[1] + 0.6 * Math.min(s.height, 1.75), z));
  }

  private doubt(t: number, eye: Vec3): void {
    this.distrust = this.distrust.filter((d) => d.until > t);
    this.distrust.push({ x: eye[0], y: eye[1], z: eye[2], r: TUNING.distrustRadius, until: t + TUNING.distrust });
  }

  /** The best of `list` the drawn scene agrees with (at most three are probed). */
  private confirmed(t: number, s: Subject, list: { shot: Shot; v: Verdict }[], keep?: (c: { shot: Shot; v: Verdict }) => boolean, body = false): { shot: Shot; v: Verdict } | null {
    let tried = 0;
    for (const c of list) {
      if (keep && !keep(c)) continue;
      if (this.real(s, eyeOf(c.shot, s.centre[0], s.centre[1], s.centre[2], tmp), body)) return c;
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

  /** Whether a slow move of `over` seconds round a walking subject to `to` stays clear on the map all its way: the
   *  arc is ridden while the subject walks on, so each place on it is tested where the forecast has the subject then.
   *  (#5835 R5, `lane`, round a walker: `laneRoom` of room, and the walker's head in sight from each place on the arc:
   *  on Eden's street a swing from behind to the front passed a lamp post and a trunk under a metre from the lens.) */
  private roundClear(s: Subject, to: Shot, over: number, lane = false): boolean {
    const a = this.rig.eye, c = s.centre, sp = this.space, room = lane ? TUNING.laneRoom : ROOM, head = Math.min(s.height, 2.6) * 0.9;
    const b0 = Math.atan2(a[2] - c[2], a[0] - c[0]), d0 = Math.hypot(a[0] - c[0], a[2] - c[2]), h0 = a[1] - c[1], db = wrap(to.frame + to.az - b0);
    let px = a[0], py = a[1], pz = a[2];
    for (let i = 1; i <= 6; i++) {
      const u = i / 6, k = Math.min(SAMPLES - 1, Math.round((u * over) / STEP)) * 3, e = u * u * (3 - 2 * u), b = b0 + db * e, d = d0 + (to.dist - d0) * e;
      const x = s.path[k] + Math.cos(b) * d, y = s.path[k + 1] + h0 + (to.height - h0) * e, z = s.path[k + 2] + Math.sin(b) * d;
      if (sp.clearance(x, y, z, 1) < room || sp.sight(px, py, pz, x, y, z) === BLOCKED) return false;
      if (lane && sp.sight(x, y, z, s.path[k], s.path[k + 1] + head, s.path[k + 2]) === BLOCKED) return false;
      px = x; py = y; pz = z;
    }
    return true;
  }

  private decide(t: number, s: Subject, all: { shot: Shot; v: Verdict }[], ctx: Scene): void {
    const T = TUNING, shot = this.shot!, eye = this.rig.eye;
    // (C19: never a shot from the far side of a scene's line)
    if (this.sceneSide) all = all.filter((c) => !this.crosses(s, c.shot));
    // #5835: the street rules (R1 to R5) are for a walker, filmed from the eye-level band
    const lane = walking(s) && !shot.high;
    // a close shot is only ever taken on purpose, at its moment (below): never as a successor or an answer to a cut view
    // (#5835 R1: nor a hold in a walker's way)
    const list = all.filter((c) => c.shot.kind !== 'close' && !(lane && inLane(s, c.shot)));
    this.stats.decisions++;
    const cur = this.current = judge(this.space, s, shot, eye, t, this.distrust, true, ctx);
    // (C17: a camera that stands, or is on its way to where it will stand, is judged where it is too. The shot is judged
    // at its own place, and a camera still on a slow arc to it stood in the way of a crew that set off with its load:
    // a box and the back of a head filled the frame. Where the forecast brings the subject, or one of its company
    // moving with it, within `inWay` metres of the camera, the shot is about to fail, and is handed on from as any is.)
    if (shot.anchor && s.moving && s.kind !== 'ride') {
      for (let k = 1; k * STEP <= T.ahead + 1e-9 && cur.lasts > k * STEP; k++) {
        const mx = s.path[k * 3] - s.centre[0], mz = s.path[k * 3 + 2] - s.centre[2];
        let near = Math.hypot(s.centre[0] + mx - eye[0], s.centre[2] + mz - eye[2]);
        for (let i = 0; i < s.company.length; i += 4) near = Math.min(near, Math.hypot(s.company[i] + mx - eye[0], s.company[i + 1] + mz - eye[2]));
        if (near < T.inWay) cur.lasts = k * STEP;
      }
      // (#5835 R2: and a walker heading for the camera, judged from where the camera is: it lasts until she is `inWay`
      // from it, at her pace, past the forecast's second and a half)
      if (lane) {
        const dx = eye[0] - s.centre[0], dz = eye[2] - s.centre[2], along = dx * Math.cos(s.front) + dz * Math.sin(s.front), beside = Math.abs(dz * Math.cos(s.front) - dx * Math.sin(s.front));
        if (along > 0 && beside < T.inWay) cur.lasts = Math.min(cur.lasts, Math.max(0, (along - Math.sqrt(T.inWay ** 2 - beside ** 2)) / Math.max(s.speed, 0.5)));
      }
    }
    // the drawn scene's word on the running shot, where the camera is now
    let cutNow = !cur.ok;
    // (C17: the last resort of a recovery was taken with nothing confirmed, so it is not given up for that: it runs on
    // the map's word until the drawn scene shows the subject again)
    if (this.resort && this.real(s, eye)) this.resort = false;
    if (!cutNow && this.probe && !this.resort) {
      if (this.real(s, eye)) this.unconfirmed = 0;
      else if (++this.unconfirmed >= 2) { cutNow = true; this.doubt(t, eye); }
    }
    const bearing = Math.atan2(eye[2] - s.centre[2], eye[0] - s.centre[0]), height = eye[1] - s.centre[1];
    const turnTo = (c: Shot) => Math.abs(wrap(Math.atan2(eyeOf(c, s.centre[0], s.centre[1], s.centre[2], tmp2)[2] - s.centre[2], tmp2[0] - s.centre[0]) - bearing));
    const off = (c: Shot) => Math.abs(wrap(Math.atan2(eyeOf(c, s.centre[0], s.centre[1], s.centre[2], tmp2)[2] - s.centre[2], tmp2[0] - s.centre[0]) - s.front));
    const age = t - this.since;
    // #5835 R4: behind a walker is read where the camera's eye is, as well as where its shot stands (a hold she has
    // walked past is behind her while the shot's own place still reads as beside), and it is kept up to date before any
    // early return below (a hand-over restarted it: the camera stayed behind her for 7 s on Eden's street)
    if (lane) this.behindSince = !ctx.arriving && (Math.abs(wrap(bearing - s.front)) > T.back || off(shot) > T.back) ? this.behindSince ?? t : null;
    // the successor: the best shot the camera can reach by a smooth move (else the best there is), kept fresh here
    // (the 48 best are looked at: a shot further down the list is not worth a move)
    // (C15: and, round a walker, a move it can make while the walker walks on: the blend's arc where the forecast
    // has the subject then, since a way that is clear now may cut a corner two seconds on)
    const reach = list.slice(0, 48).filter((c) => turnTo(c.shot) <= T.replan && this.wayClear(eyeOf(c.shot, s.centre[0], s.centre[1], s.centre[2], tmp2), !c.shot.anchor) && (c.shot.anchor || !s.moving || this.roundClear(s, c.shot, T.blend, lane)));
    // (#5835 R3: round a walker the successor keeps her face: the first within reach that is not behind her)
    const heir = (lane ? reach.find((c) => off(c.shot) <= T.back) : undefined) ?? reach[0] ?? list[0] ?? null;
    this.next = heir?.shot ?? null; this.following = heir?.v ?? null;

    // a cut sets the camera down anywhere, so it is chosen by the shot itself, never by how near it is to the view in
    // hand (C12: a cut in Eden's streets went to a hold 15 m off, beside the old view, and lost the Soul for 8 s)
    const best = cutNow || cur.lasts <= T.ahead || this.behindSince !== null || shot.high ? [...list].sort((a, b) => b.v.quality - a.v.quality) : list;
    // C15, the 180° rule: a cut keeps to the camera's side of the line of action. A cut that answers a view that is
    // cut or about to be takes the other side only when nothing stands on this one.
    const here = sideOf(s.line, bearing), stays = (c: Shot) => here * sideOf(s.line, Math.atan2(eyeOf(c, s.centre[0], s.centre[1], s.centre[2], tmp2)[2] - s.centre[2], tmp2[0] - s.centre[0])) >= 0;
    const cutTo = (keep: (c: { shot: Shot; v: Verdict }) => boolean) => this.confirmed(t, s, best, (c) => keep(c) && stays(c.shot)) ?? this.confirmed(t, s, best, keep);
    if (!cutNow) this.blindSince = null;
    if (cutNow) {
      // the ladder (§4.7): wait, ease, re-plan, cut. Every rung keeps the camera at its height or lower.
      this.threatened ??= t; this.betterSince = null; this.blindSince ??= t;
      const waited = t - this.threatened;
      if (waited < T.wait && (cur.ok ? waited < 1 : cur.clears <= T.wait)) { this.waiting = true; return; }
      this.waiting = false;
      // (a ride's shots are high on purpose, §10: among them any height may answer; so are those of a rider that
      // shows only from above)
      const level = (c: Shot) => s.kind === 'ride' || !!s.rider?.down || eyeOf(c, s.centre[0], s.centre[1], s.centre[2], tmp2)[1] - s.centre[1] <= height + 0.05;
      // blind through one answer after another for `blind` seconds: a cut, as soon as the spacing allows one
      if (t - this.blindSince >= T.blind && this.rig.cuts.urgent(t)) { const cut = cutTo((c) => level(c.shot)); if (cut) return this.take(t, cut.shot, 'cut'); }
      const ease = this.confirmed(t, s, list, (c) => !c.shot.anchor === !shot.anchor && Math.abs(c.shot.height - shot.height) < 0.05 && Math.abs(c.shot.dist - shot.dist) <= T.easeDist * shot.dist && turnTo(c.shot) <= T.ease);
      if (ease) return this.take(t, ease.shot, 'ease');
      const replan = this.confirmed(t, s, list, (c) => level(c.shot) && turnTo(c.shot) <= T.replan && this.wayClear(eyeOf(c.shot, s.centre[0], s.centre[1], s.centre[2], tmp2), !c.shot.anchor));
      if (replan) return this.take(t, replan.shot, 'replan');
      if (this.mayCut(t)) {
        const cut = cutTo((c) => level(c.shot) && turnTo(c.shot) >= T.cutAngle);
        if (cut) return this.take(t, cut.shot, 'cut');
      }
      // (C12: any shot at all only by a clear way; where there is none, a cut once the spacing allows, and until then
      // the camera stands and watches: it never moves through what stands between)
      const any = this.confirmed(t, s, list, (c) => level(c.shot) && this.wayClear(eyeOf(c.shot, s.centre[0], s.centre[1], s.centre[2], tmp2), !c.shot.anchor));
      if (any) return this.take(t, any.shot, 'replan');
      if (this.rig.cuts.urgent(t)) { const cut = cutTo((c) => level(c.shot)); if (cut) return this.take(t, cut.shot, 'cut'); }
      // C17, recovery: Follow does not stand while its Soul leaves. Every rung above keeps the camera at its height
      // over the subject's ground or lower, so once the subject has climbed above a camera that lost it (a dune, a
      // ramp) no shot is "level" and nothing above can answer: on the reel the camera stood for 18 s while its Soul
      // walked 22 m off. Lost for `lost` seconds with nothing taken, the camera is set down by a cut in the best shot
      // the drawn scene confirms, at that shot's own height (set down, never climbed to), whatever the count of
      // cuts a minute, `recoverGap` seconds after the last such cut at the earliest. Where nothing is confirmed, it
      // is set down behind the subject on the ground it has just walked, travelling with it, if the map has that
      // place free and in sight. The log's reason is `recover`.
      if (t - this.blindSince >= T.lost && t - this.lastRecover >= T.recoverGap) {
        const cut = cutTo(() => true);
        const trail: Shot = { kind: 'trail', az: Math.PI, frame: s.front, dist: T.recoverTrail, height: BAND.low + 0.1, fov: shot.fov, anchor: null };
        const to = cut?.shot ?? (s.moving && judge(this.space, s, trail, null, t, [], true, ctx).ok ? trail : null);
        if (to) { this.lastRecover = t; this.take(t, to, 'recover'); this.resort = !cut; return; }
      }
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
    // a high wide has its time and then the camera comes down to the best shot there is, by a slow move of its own
    // where the way is clear (the executor cuts where it is not)
    if (shot.high) {
      // (C19: a scene's high wide is held `sceneWide`; a big scene's is held for as long as it stands)
      if (age < (ctx.scene ? T.sceneWide : T.wideHold) && cur.lasts > T.ahead) return;
      if (ctx.scene && s.radius > SCENE.big && cur.lasts > T.ahead) return;
      const to = this.confirmed(t, s, best, (c) => !c.shot.high);
      if (to) return this.take(t, { ...to.shot, over: T.descend, move: 'push' }, 'better');
    }
    // before the running shot fails: hand over to the successor, now
    if (cur.lasts <= T.ahead) {
      // (#5835 R3: round a walker, a hand-over keeps her face where a shot within reach does: on Eden's street a hold
      // handed over to the nearest shot, behind her, whatever its face)
      const smooth = (lane ? this.confirmed(t, s, reach, (c) => c.v.lasts > cur.lasts + 1 && off(c.shot) <= T.back) : null) ?? this.confirmed(t, s, reach, (c) => c.v.lasts > cur.lasts + 1);
      if (smooth) return this.take(t, smooth.shot, 'ahead');
      // (C12: not when the Soul is about to go into a room: the cut inside is coming, and this one fell 1.2 s before it)
      if (this.mayCut(t) && !this.entering(s)) {
        const cut = cutTo((c) => c.v.lasts > cur.lasts + 1 && turnTo(c.shot) >= T.cutAngle);
        if (cut) return this.take(t, cut.shot, 'cut');
      }
      // (#5835 R2: a hold a walker is about to walk up to, with no successor and no cut: the camera sets off with her
      // from where it is, at its own bearing and height, and at least `lane` metres off)
      if (lane && shot.anchor) {
        const az = wrap(bearing - s.front);
        return this.take(t, { kind: kindOf(az, true), az, frame: s.front, dist: Math.max(T.lane, Math.hypot(eye[0] - s.centre[0], eye[2] - s.centre[2])), height, fov: shot.fov, anchor: null }, 'ahead');
      }
      return;
    }
    // a clearly better shot, for long enough, from a shot that has had its time. Here nearness only breaks ties: what
    // counts is the shot itself, so a camera left behind its subject's back comes round in its own time.
    // A view from behind is for a moment (§4.4: trail, sparingly): once the camera has been behind its subject for
    // `behind` seconds, any shot that shows more of the face is better enough, and where no move leads to one (a
    // corridor: the way round is through the walls) a cut does.
    // (C15, in front or behind: a view from behind is right while the Soul walks up to a destination the world named)
    // (behind is where the running shot stands, so a move that is coming round to the front is not tired of on its way)
    // (nor is a subject that goes nowhere: its front turns about, and no side of it stays its back)
    // (#5835 R4: a walker's is kept above, by the eye as well)
    const behind = lane ? this.behindSince !== null : s.kind !== 'ride' && !ctx.arriving && !s.roam && off(shot) > T.back;
    if (!lane) this.behindSince = behind ? this.behindSince ?? t : null;
    // (C15: and so is a view in which the drawn scene covers the body while the head shows: a load carried in front of
    // it, a counter, a neighbour. The camera looks for a shot that shows it, in its own time.)
    // (asked of the drawn scene once a second: a ray there is the dearest thing a decision does)
    if (this.probe && this.stats.decisions % 3 === 0) this.coveredSince = !this.real(s, eye, true, false) ? this.coveredSince ?? t : null;
    const covered = this.coveredSince !== null && t - this.coveredSince >= T.covered;
    // (#5835 R4: a walker tires of it in `behindWalk` seconds, unless the camera is on its way to a shot that is not
    // behind her and has not had the time that way takes)
    const behindTired = behind && t - (this.behindSince ?? t) >= (t - s.moment < 2 * T.turned ? T.turned : lane ? T.behindWalk : T.behind) && !(lane && off(shot) <= T.back && age < (shot.over ?? T.blend));
    const tired = covered || behindTired;
    // C15: a change of shot is for a natural moment (a turn, a start, a stop, a beat) or for a shot that has had a long
    // time; in the middle of a stretch only a clearly better shot takes over. A close shot, and any slow move, is
    // left to finish.
    // (a destination coming near is a moment too; a subject that goes nowhere turns all the time, and has none)
    this.roamSince = s.roam ? this.roamSince ?? t : null;
    const still = !s.moving && s.kind !== 'ride', beat = t - s.beat <= BEAT;
    // a moment stands until the camera has used it, or `moment` seconds have gone
    const since = (at: number | null) => at !== null && t - at <= T.moment && this.since < at;
    const came = since(this.arrivingSince) || since(this.roamSince);
    // (C19: a group filmed as a scene starts and stops all the time: those are no moments for it)
    const moment = (!s.roam && !ctx.scene && since(s.moment)) || (still && beat) || came;
    // (the first shot is the best from where the page's camera happened to be: the camera settles from it at once)
    const settling = this.reason === 'start' || this.reason === 'exit';
    const walker = s.moving && s.kind !== 'ride' && !s.rider;
    const old = !(s.roam && shot.anchor) && age >= (shot.kind === 'close' ? (shot.over ?? 0) + T.closeHold : shot.drop ? T.vistaLong : s.moving ? T.long : T.longStill);
    // (what a still subject and a ride have, and what the big-sky wide has round a walker too: drawing back to it and
    // coming in again is no move round the walker, and with the walker's margins it was no longer taken on a long walk)
    const calm = settling || old || came || (still && moment) ? T.marginMoment : moment ? T.marginCalm[1] : T.marginCalm[0];
    const margin = covered ? -0.03 : tired ? 0.01 : ctx.scene ? (old ? T.marginMoment : T.sceneHold) : walker ? (settling || old || came ? T.marginWalk : moment ? T.marginTurn : T.margin) : calm;
    if (!tired && shot.over && age < shot.over + 1) { this.betterSince = null; return; }
    // a close shot is steady or it is not taken: it must stand through the whole forecast, with nothing in the line
    // (and the big-sky wide is drawn back to from near where the camera is, never cut to)
    const fit = (c: { shot: Shot; v: Verdict }) => (c.shot.kind !== 'close' || (c.v.lasts >= NEVER && c.v.parts.seen > 0.999)) && (!c.shot.drop || turnTo(c.shot) <= T.vistaTurn);
    const closes = ctx.close ? all.filter((c) => c.shot.kind === 'close' && turnTo(c.shot) <= T.closeTurn && this.wayClear(eyeOf(c.shot, s.centre[0], s.centre[1], s.centre[2], tmp2), false)) : [];
    let better: { shot: Shot; v: Verdict } | null = null;
    // (at a moment for a change the shots looked at are also the best there are, not only those nearest the view in
    // hand: from behind its subject, or with a destination coming near, the nearest are all on the wrong side)
    const reachable = (c: { shot: Shot; v: Verdict }) => turnTo(c.shot) <= T.replan && this.wayClear(eyeOf(c.shot, s.centre[0], s.centre[1], s.centre[2], tmp2), !c.shot.anchor) && (!!c.shot.anchor || !s.moving || this.roundClear(s, c.shot, T.blend, lane));
    const within = tired || moment || old || settling ? [...reach, ...[...list].sort((a, b) => b.v.quality - a.v.quality).slice(0, 48).filter((c) => !reach.includes(c) && reachable(c))] : reach;
    for (const c of [...within, ...closes]) if (fit(c) && c.v.quality > cur.quality + (c.shot.drop && !covered && !tired ? Math.min(margin, calm) : margin) && (!behindTired || off(c.shot) <= T.back) && (!better || c.v.quality + 0.05 * c.v.parts.near > better.v.quality + 0.05 * better.v.parts.near)) better = c;
    // (#5771: in Broadcast a new angle on the same subject is a move or nothing, so where no move leads to the face the
    // camera stays behind. Follow keeps this cut: without it the move it makes later on a slope climbs, C17)
    const faceCut = (): boolean => {
      if (!behindTired || this.direct || !this.mayCut(t)) return false;
      // (this cut is the camera's own choice, so it never crosses the line; straight behind, the camera is on it)
      const cut = this.confirmed(t, s, best, (c) => fit(c) && c.v.quality > cur.quality + margin && off(c.shot) <= T.back && turnTo(c.shot) >= T.cutAngle && c.v.lasts >= Math.min(cur.lasts, T.faceLasts) && stays(c.shot));
      if (cut) this.take(t, cut.shot, 'cut');
      return !!cut;
    };
    if (!better && faceCut()) return;
    if (!better) { this.betterSince = null; return; }
    this.betterSince ??= t;
    // (#5835 R4: a walker the camera is tired of being behind has no age to wait out)
    if (t - this.betterSince >= T.steady && age >= (behindTired && lane ? 0 : behindTired || settling || came ? 1.5 : covered ? T.coveredAge : moment && !still ? T.ageMoment : still && beat ? (better.shot.kind === 'close' || shot.kind === 'close' ? 1.5 : T.stillGap) : T.age)) {
      const c = this.confirmed(t, s, [better], undefined, true);
      if (!c) return;
      // how the camera goes there. To and from a close shot, and at a beat or on a long hold of a still subject: by a
      // slow move of its own, an arc round it or a push in or out (§4.4). Anything else is the executor's blend.
      // Round a walker the camera comes by an arc of its own too, where the executor would spend a cut on a far move.
      // (a change that hardly moves the camera, as from a travelling shot to a hold where it stands, is no move at all)
      const turn = turnTo(c.shot), far = Math.hypot(eyeOf(c.shot, s.centre[0], s.centre[1], s.centre[2], tmp2)[0] - eye[0], tmp2[1] - eye[1], tmp2[2] - eye[2]);
      const slow = far < 0.6 ? false : still ? c.shot.kind === 'close' || shot.kind === 'close' || beat || old : s.kind !== 'ride' && (!!c.shot.drop || !!shot.drop || turn > T.ease || Math.abs(c.shot.height - (eye[1] - s.centre[1])) > 1);
      // (#5835 R5: where the way round a walker the camera is tired of being behind is not clear, the face is cut to)
      if (slow && !still && !this.roundClear(s, c.shot, T.round, lane)) { if (lane) faceCut(); return; }
      this.take(t, slow ? { ...c.shot, over: !still && !c.shot.drop && !shot.drop ? T.round : turn > 15 * DEG ? T.arc : T.push, move: turn > 15 * DEG ? 'arc' : 'push' } : c.shot, 'better');
    }
  }

  /** The eye-level band the shots are chosen in (for a readout). */
  static readonly band = BAND;
}
