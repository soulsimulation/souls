// Camera C21 (#5361): Broadcast's programme, the beats within one choice. WorldDirector chooses what to show (a Soul,
// several Souls); this decides how that choice is covered, shot by shot, and when a shot may change:
// - one Soul (or Souls not yet a group, C19's GroupFinder, for SCENE_AGE seconds): a plain Soul beat on the focus;
// - a scene of several Souls: the scene (wide, unless it was shown in the last `rewide` seconds), then one member
//   closer, then the scene again, then the next member of the cast, ... Lengths are drawn from the seed within ranges,
//   so it is no fixed beat; a pair (a hug: a few seconds) is the scene only;
// - one cut rule for everything: a beat with another lead waits until `cut` seconds after the last cut on screen
//   (Broadcast's one cut clock: the planner's cuts, the director's, a switch to or from the old path), and a beat of
//   the scene's own timetable until `shot` seconds, unless the old lead is gone;
// - a choice the planner has been `stuck` on for `stuck` seconds is answered `{ why: 'stuck' }`: the caller rejects it;
// - #5708: no framing is held past `hold` seconds after the last cut: the next beat (a member closer, the scene again,
//   or the same Soul from another angle) is `fresh`, a clearly different framing (#5771: within one scene, or of the
//   same Soul, the planner moves to it: a cut is for a new subject or scene); and a group of three or more
//   Souls is filmed whole (its scene) at least every `whole` seconds while it stands, whatever the choice;
// - #6883: never back to Souls just left. A beat's Souls (a scene: its group's members; else its lead) that left the
//   screen less than `again` seconds ago are not filmed again by the timetable, the whole rule or a choice's next beat:
//   the timetable goes on to a member not yet shown, and a choice with nothing new left is answered `{ why: 'spent' }`
//   (the caller rejects it, and the director, whose memory holds the same bound, chooses something else); a choice
//   of Souls together (tier 1) is never spent while it lasts: the shot on screen goes on from a fresh angle.
// - #6512: the trajectory each shot asks of the planner (`Trajectories`): a walker's travelling shot where the view
//   rose shows room beside its next stretch, an arc round a still subject on a medium beat, with the rhythm.
// Plain logic over plain data: no page, no three.js, no clock of its own (the caller's `t`).
import type { Prefer, Subject, SubjectIn } from './planner/subject.ts';
import type { Preferred } from './planner/planner.ts';

/** `returning` (#6507): these Souls were on screen in the director's memory and are back. */
export type ProgrammeChoice = { key: string; focus: string; members: readonly string[]; returning?: true;
  /** 1: Souls together (a conversation, a pair, an activity): it is never spent (#6883). */
  tier?: number | null };

/** #6507 bounds 2 and 4: a beat opens on a framing clearly unlike the one in hand (the planner's `fresh`, measured by
 *  the executor's cut test, `clearlyUnlike`) when it films the same lead as the beat before it (no new subject), or when
 *  it is the first beat of a choice whose Souls are returning (it never opens as it was left). */
export function freshOpening(prev: Beat | null, next: Beat, choice: ProgrammeChoice, prevKey: string | null): boolean {
  if (next === prev) return false;
  if (prev && next.lead === prev.lead && next.kind === prev.kind && prevKey === choice.key) return true;
  return !!choice.returning && prevKey !== choice.key;
}
/** The group (planner/subject-group.ts) that holds the choice's members: its id, how long it has stood (seconds), its
 *  cast (the most active first) and its members. */
export type ProgrammeGroup = { id: string; age: number; cast: readonly string[]; members: readonly string[] };
/** One shot: on one Soul (`soul`), a scene (`scene`, `lead` the group's id, `wide` to open on its high wide), or a
 *  member of a scene filmed closer (`member`). `scene`: the group's id for a scene or a member beat. `why`: what began
 *  it, for the cut log. */
export type Beat = { kind: 'soul' | 'scene' | 'member'; lead: string; wide: boolean; scene: string | null; why: string;
  /** #5708: made because the framing on screen was held `hold` seconds: the planner moves to a clearly different one. */
  fresh?: true };
export type Reject = { why: 'stuck' | 'spent' };

export const PROGRAMME = {
  /** A group is a scene once it has stood this long (seconds). */
  age: 3,
  /** A scene shown within this many seconds does not open on its wide again. */
  rewide: 120,
  /** Scene beats and member beats last a seeded time within these ranges (seconds). */
  scene: [10, 14] as const, member: [8, 12] as const,
  /** Never a change of lead within this long after the last cut on screen, whatever path made it (seconds). */
  cut: 6,
  /** A beat of the programme's own (the next one in a scene's timetable) waits until the shot on screen has run this
   *  long since the last cut (seconds): the low end of the 10 to 30 s wanted (the MVP's median on busy Eden was 6 to
   *  8 s). A new choice keeps `cut`; a lead that is gone is left at once. */
  shot: 10,
  /** The planner stuck this long rejects the choice (seconds). */
  stuck: 5,
  /** #5708 (the owner: no framing held longer than 30 s): a shot that has run this long since the last cut gives way
   *  to a fresh beat, another framing (seconds; the margin is the planner's few frames to decide). */
  hold: 25,
  /** #5708: a group of at least `big` Souls is filmed whole at least every `whole` seconds while it stands (the owner:
   *  once a minute). */
  whole: 40, big: 3,
  /** #6883 (#6507 bound 1): Souls that left the screen are not filmed again within this long (seconds). */
  again: 120,
};

/** Whether a Soul standing at `p` is in the picture from `eye` looking at `look` (vertical `fov` degrees, `aspect`):
 *  its head inside the frame and within 20 m (the reel's own count of Souls shown, without the occlusion test). The
 *  stage asks it of every Soul of a new subject: all of them in the picture already means it is reached by a move,
 *  never a cut (planner.ts `same`, #5771). */
export function inView(eye: readonly number[], look: readonly number[], fov: number, aspect: number, p: readonly number[]): boolean {
  const hx = p[0] - eye[0], hy = p[1] + 1.6 - eye[1], hz = p[2] - eye[2];
  if (Math.hypot(hx, hy, hz) > 20) return false;
  let fx = look[0] - eye[0], fy = look[1] - eye[1], fz = look[2] - eye[2];
  const fl = Math.hypot(fx, fy, fz) || 1; fx /= fl; fy /= fl; fz /= fl;
  // right = forward x up (0, 1, 0); up' = right x forward
  let rx = -fz, rz = fx; const rl = Math.hypot(rx, rz) || 1; rx /= rl; rz /= rl;
  const ux = -rz * fy, uy = rz * fx - rx * fz, uz = rx * fy;
  const z = hx * fx + hy * fy + hz * fz;
  if (z <= 0.3) return false;
  const half = Math.tan((fov * Math.PI) / 360);
  return Math.abs((hx * rx + hz * rz) / (z * half * aspect)) <= 1 && Math.abs((hx * ux + hy * uy + hz * uz) / (z * half)) <= 1;
}

/** #6883: a set of Souls as one key (sorted ids). */
const souls = (ids: readonly string[]) => [...ids].sort().join(',');

/** A number in [0, 1) from the seed and some text (the same seed films alike). */
function unit(seed: number, text: string): number {
  let h = (2166136261 ^ seed) | 0;
  for (let i = 0; i < text.length; i++) h = Math.imul(h ^ text.charCodeAt(i), 16777619);
  h = Math.imul(h ^ (h >>> 15), 0x2c1b3c6d); h ^= h >>> 12; h = Math.imul(h ^ (h >>> 7), 0x297a2d39); h ^= h >>> 15;
  return (h >>> 0) / 4294967296;
}

type Held = Beat & { key: string; until: number; n: number; order: readonly string[]; group?: true };

export class Programme {
  private cur: Held | null = null;
  /** When each scene was last on screen (seconds), kept across choices and town views, and its members: a group that
   *  breaks up and forms again gets a new id, and two of the same Souls make it the scene already shown. */
  private readonly shownAt = new Map<string, number>();
  private readonly sceneMembers = new Map<string, readonly string[]>();
  /** #5708: when a scene beat last showed each group whole (seconds), and when the last fresh beat was made. */
  private readonly wholeAt = new Map<string, number>();
  private forcedAt = -Infinity; private startedAt = -Infinity;
  /** #6883: when each set of Souls (`souls`) was last on screen (seconds); kept `again` seconds. */
  private readonly onAt = new Map<string, number>();
  private readonly seed: number;
  constructor(seed = 0) { this.seed = seed | 0; }

  /** The running beat, or null. */
  get beat(): Beat | null { return this.cur; }
  /** Broadcast left the planner (a town view, a ride, the old path): the next beat is made at once. */
  reset(): void { this.cur = null; }

  /** The beat for this frame. `lastCutAt`: when the planner last cut (`Pose.cut`); `stuckFor`: seconds its reason has
   *  been `stuck`; `drawn`: whether a lead (a body, or a group's id) is still there; `big`: the groups standing now
   *  (#5708: those of `PROGRAMME.big` Souls or more are filmed whole now and then). */
  next(t: number, choice: ProgrammeChoice, group: ProgrammeGroup | null, lastCutAt: number, stuckFor: number, drawn: (id: string) => boolean = () => true, big: readonly ProgrammeGroup[] = []): Beat | Reject {
    if (stuckFor >= PROGRAMME.stuck) { this.cur = null; return { why: 'stuck' }; }
    const cur = this.cur;
    // (#5708: the shot on screen runs from the last cut, or from when the programme started: a start is a cut too)
    if (!cur) this.startedAt = t;
    const last = Math.max(lastCutAt, this.startedAt);
    // #5708: a group of three or more filmed whole runs its scene beat's length; one not shown whole for `whole` seconds
    // is cut to from a running shot once it has had `shot` seconds (a new choice is shown first)
    if (cur?.group && t < cur.until && drawn(cur.lead)) return this.shown(cur, t);
    const due = big.find((g) => g.age >= PROGRAMME.age && g.members.length >= PROGRAMME.big && t - this.lastWhole(g) >= PROGRAMME.whole && !this.back(souls(g.members), t));
    if (due && cur && t - last >= PROGRAMME.shot) {
      const wide = this.lastShown(due, t) === -Infinity;
      this.sceneMembers.set(due.id, due.members);
      this.cur = { kind: 'scene', lead: due.id, wide, scene: due.id, why: 'whole', key: choice.key, until: t + this.length('scene', due.id, 0), n: 0, order: due.cast, group: true };
      return this.shown(this.cur, t);
    }
    let want = this.want(t, choice, group, drawn);
    if (!want) { const on = this.stay(t, choice, drawn); if (!on) { this.cur = null; return { why: 'spent' }; } return on; }
    // #5708: the framing on screen has run `hold` seconds since the last cut: the next beat of the scene, or the same
    // Soul again, as a fresh cut (at most one try a `hold`: a planner that finds no other framing is not asked each frame)
    if (cur && drawn(cur.lead) && t - Math.max(last, this.forcedAt) >= PROGRAMME.hold) {
      if (want === cur) want = cur.scene && group && cur.scene === group.id ? this.after(t, cur, choice, group, drawn) ?? { ...cur, until: t + this.length('scene', cur.scene, cur.n + 1) } : { ...cur };
      this.forcedAt = t; this.cur = { ...want, fresh: true };
      return this.shown(this.cur, t);
    }
    // #6883: within one choice, a beat that would bring back Souls left less than `again` seconds ago is not made: the
    // choice has nothing new left (its first beat is the director's to choose, and its bounds are the same)
    if ((cur && want !== cur && cur.key === choice.key && this.back(this.souls(want), t))) { const on = this.stay(t, choice, drawn); if (!on) { this.cur = null; return { why: 'spent' }; } return on; }
    const own = !!cur && want.key === cur.key && want.scene !== null && want.scene === cur.scene;
    if (cur && want !== cur && want.lead !== cur.lead && t - lastCutAt < (own ? PROGRAMME.shot : PROGRAMME.cut) && drawn(cur.lead)) return this.shown(cur, t);
    this.cur = want;
    return this.shown(want, t);
  }

  /** #6883: Souls together are not left while they last: the shot on screen again, from a fresh angle (staying is no
   *  return). null: not tier 1, or nothing of it on screen. */
  private stay(t: number, choice: ProgrammeChoice, drawn: (id: string) => boolean): Held | null {
    const cur = this.cur;
    if (choice.tier !== 1 || !cur || cur.key !== choice.key || !drawn(cur.lead)) return null;
    this.cur = { ...cur, n: cur.n + 1, until: t + this.length(cur.kind === 'member' ? 'member' : 'scene', cur.scene ?? cur.lead, cur.n + 1), fresh: true };
    return this.shown(this.cur, t);
  }

  private shown(b: Held, t: number): Held {
    if (b.scene) this.shownAt.set(b.scene, t);
    if (b.kind === 'scene' && b.scene) this.wholeAt.set(b.scene, t);
    this.onAt.set(this.souls(b), t);
    return b;
  }

  /** #6883: the Souls a beat shows, as one key: a scene's group members, else its lead. */
  private souls(b: Beat): string { return b.kind === 'scene' && b.scene ? souls(this.sceneMembers.get(b.scene) ?? [b.lead]) : b.lead; }
  /** #6883: whether filming `set` now would bring Souls back: not the Souls on screen, and on screen within `again`. */
  private back(set: string, t: number): boolean {
    for (const [k, at] of this.onAt) if (t - at > PROGRAMME.again) this.onAt.delete(k);
    if (this.cur && this.souls(this.cur) === set) return false;
    const at = this.onAt.get(set);
    return at !== undefined && t - at < PROGRAMME.again;
  }

  /** #6883: whether scene `id` (on screen) is this group: the same id, or the same Souls. */
  private sameScene(id: string, group: ProgrammeGroup): boolean {
    return id === group.id || souls(this.sceneMembers.get(id) ?? []) === souls(group.members);
  }

  /** #5708: when a scene beat last showed this group whole: its own id, or a group that then held all its members. */
  private lastWhole(group: ProgrammeGroup): number {
    let last = -Infinity;
    for (const [id, at] of this.wholeAt) {
      const was = this.sceneMembers.get(id) ?? [];
      if (at > last && (id === group.id || group.members.every((m) => was.includes(m)))) last = at;
    }
    return last;
  }

  /** When this group, or one with at least two of its members, was last on screen (-Infinity: never, or longer ago
   *  than `rewide`; those are let go, so the record stays small over a long session). */
  private lastShown(group: ProgrammeGroup, t: number): number {
    let last = -Infinity;
    for (const [id, at] of this.shownAt) {
      if (t - at > PROGRAMME.rewide) { this.shownAt.delete(id); this.sceneMembers.delete(id); this.wholeAt.delete(id); continue; }
      const was = this.sceneMembers.get(id) ?? [];
      if (at > last && (id === group.id || was.filter((m) => group.members.includes(m)).length >= 2)) last = at;
    }
    return last;
  }

  private length(kind: 'scene' | 'member', scene: string, n: number): number {
    const [lo, hi] = PROGRAMME[kind];
    return lo + (hi - lo) * unit(this.seed, `${scene}#${n}`);
  }

  private want(t: number, choice: ProgrammeChoice, group: ProgrammeGroup | null, drawn: (id: string) => boolean): Held | null {
    const cur = this.cur;
    const isScene = !!group && choice.members.length > 1 && group.age >= PROGRAMME.age && choice.members.filter((id) => group.members.includes(id)).length >= 2;
    if (!isScene || !group) {
      if (cur && cur.kind === 'soul' && cur.lead === choice.focus) { cur.key = choice.key; return cur; }
      return { kind: 'soul', lead: choice.focus, wide: false, scene: null, why: 'soul', key: choice.key, until: Infinity, n: 0, order: [] };
    }
    const pair = choice.key.startsWith('pair:');
    // #6883: the same Souls chosen again under another name (a conversation becomes a dance, a dance an activity) while
    // their scene is on screen: its timetable goes on where it is. Opening it again would show the scene its member beat
    // just left (scene, member, scene: a return).
    if (cur && cur.key !== choice.key && cur.scene && this.sameScene(cur.scene, group) && drawn(cur.lead)) {
      this.sceneMembers.set(group.id, group.members);
      cur.key = choice.key; cur.scene = group.id; if (cur.kind === 'scene') cur.lead = group.id;
      return cur;
    }
    if (!cur || cur.key !== choice.key || cur.scene !== group.id) {
      // a new scene: its members in order, the choice's focus first (else the most active), then the rest of the cast
      // from a seeded place, so the order differs from session to session
      const first = group.members.includes(choice.focus) ? choice.focus : group.cast[0] ?? group.members[0];
      const rest = group.cast.filter((id) => id !== first), k = rest.length ? Math.floor(unit(this.seed, group.id + '@order') * rest.length) : 0;
      const order = [first, ...rest.slice(k), ...rest.slice(0, k)];
      const wide = this.lastShown(group, t) === -Infinity;
      this.sceneMembers.set(group.id, group.members);
      // #6883: a scene whose Souls left the screen less than `again` ago does not open on them all again: from the
      // member on screen when there is one (its beat goes on as the scene's), else from the first member not just shown;
      // the timetable then goes on through the others. Only with none left is the scene opened (the director's call).
      if (this.back(souls(group.members), t)) {
        if (cur && cur.kind !== 'scene' && group.members.includes(cur.lead) && drawn(cur.lead)) {
          Object.assign(cur, { kind: 'member', scene: group.id, key: choice.key, order, wide: false, until: Number.isFinite(cur.until) ? cur.until : t + this.length('member', group.id, cur.n + 1) });
          return cur;
        }
        const lead = order.find((id) => group.members.includes(id) && drawn(id) && !this.back(id, t));
        if (lead) return { kind: 'member', lead, wide: false, scene: group.id, why: 'closer', key: choice.key, until: t + this.length('member', group.id, 1), n: 1, order };
      }
      return { kind: 'scene', lead: group.id, wide, scene: group.id, why: wide ? 'scene' : 'scene-again', key: choice.key, until: pair ? Infinity : t + this.length('scene', group.id, 0), n: 0, order };
    }
    if (t < cur.until && drawn(cur.lead)) return cur;
    return this.after(t, cur, choice, group, drawn);
  }

  /** The beat after `cur` in its scene's timetable: the next member closer (in turn through the order, skipping one no
   *  longer drawn), else the scene again. #6883: never Souls left less than `again` seconds ago (a member already shown,
   *  the scene after a member); null when nothing else is left. */
  private after(t: number, cur: Held, choice: ProgrammeChoice, group: ProgrammeGroup, drawn: (id: string) => boolean): Held | null {
    const n = cur.n + 1, base = { key: choice.key, n, order: cur.order, scene: group.id, wide: false };
    const turn = Math.floor(cur.n / 2);
    for (let i = 0; i < cur.order.length; i++) {
      const id = cur.order[(turn + i) % cur.order.length];
      if (id !== cur.lead && group.members.includes(id) && drawn(id) && !this.back(id, t)) return { ...base, kind: 'member', lead: id, why: 'closer', until: t + this.length('member', group.id, n) };
    }
    if (!this.back(souls(group.members), t)) return { ...base, kind: 'scene', lead: group.id, why: 'back', until: t + this.length('scene', group.id, n) };
    return null;
  }
}

/** #6512: the trajectories Broadcast asks of the planner. A walker's travelling shot needs room beside it for the next
 *  `stretch` metres (and on to its reserved thing), a camera `distance` m off; a still subject's arc is for a medium beat
 *  of `medium` seconds or more. */
export const TRAJECTORY = { stretch: 12, distance: 5, medium: 10 };
/** #6512: what the stage knows when a shot's trajectory is chosen. `room`: whether the view rose shows room beside the
 *  walker for the stretch, left and right of its line of travel (null: it is not walking); `on`: the side the camera is
 *  on now; `medium`, `length`: the beat is a medium one, and how long it runs (seconds); `prior`: the last two shots on
 *  screen (oldest first); `draw`: a number in [0, 1) from the seed. */
export type TrajectoryIn = { room: { left: boolean; right: boolean } | null; still: boolean; on: 'left' | 'right'; medium: boolean; length: number;
  prior: readonly { move: string }[]; draw: number };
/** #6512, with the rhythm (#6507 bound 3: never more than two still shots in a row, no move type twice in a row): the
 *  trajectory a shot is asked to make (the planner's `SubjectIn.prefer`), or null for the planner's own. A walker with
 *  room beside it: a travelling shot, `track`, `lead` or `trail` (a track twice as likely), never the move of the shot
 *  before, on the side with room (the camera's own side where both have it); with none: a lead (an alley). A still
 *  subject on a medium beat of `medium` seconds or more, or after two still shots: an arc round it, or a push in after
 *  an arc. */
export function trajectory(o: TrajectoryIn): { kind?: 'track' | 'lead' | 'trail'; side?: 'left' | 'right'; move?: 'arc' | 'push' } | null {
  const last = o.prior.at(-1)?.move ?? null, stills = o.prior.length >= 2 && o.prior.slice(-2).every((r) => r.move === 'still');
  if (o.room) {
    if (!o.room.left && !o.room.right) return last === 'lead' ? null : { kind: 'lead' };
    const side = o.room[o.on] ? o.on : o.room.left ? 'left' : 'right';
    const kinds = (['track', 'lead', 'trail'] as const).filter((k) => k !== last), weights = kinds.map((k) => (k === 'track' ? 2 : 1));
    let x = o.draw * weights.reduce((a, b) => a + b, 0), i = 0;
    while (i < kinds.length - 1 && x >= weights[i]) x -= weights[i++];
    return { kind: kinds[i], side };
  }
  if (o.still && ((o.medium && o.length >= TRAJECTORY.medium) || stills)) return { move: last === 'arc' ? 'push' : 'arc' };
  return null;
}

/** #6512: Broadcast's stage's part (broadcast-page.ts): the trajectory each frame asks of the planner, chosen once a beat
 *  from the planner's own last view of the subject (its forecast: no prediction of the stage's own) and the rhythm
 *  (`trajectory`). A walker: a travelling shot while the view rose shows room beside its next stretch (looked at twice
 *  a second); when the room ends, the planner's own shot. A still subject on a medium beat (on the programme, any beat
 *  but a high wide): an arc, asked until the planner takes it or says why not. None on a close, a high wide or a ride. */
export class Trajectories {
  /** The beat, when it began, the ask (undefined: not chosen yet) and for what (a walker, or a still subject: a Soul
   *  that starts or stops walking mid-beat is asked afresh), when the room was last looked at, the move taken. */
  private cur: { beat: object; at: number; ask: Prefer | null | undefined; walker: boolean; roomAt: number; took: 'arc' | 'push' | null; done: boolean } | null = null;
  private readonly seed: number;
  constructor(seed = 0) { this.seed = seed | 0; }
  reset(): void { this.cur = null; }
  /** The move the planner took for this beat's ask (null: none). */
  get took(): 'arc' | 'push' | null { return this.cur?.took ?? null; }

  /** This frame's ask. `beat`: the running beat (a new object is a new beat; `until` its end, when it has one);
   *  `step`: the scale and movement it asks (sequences), or null: none but a medium still shot is given a trajectory
   *  (a beat that moves already is not moved twice); `last`: the planner's subject as the last frame had it;
   *  `walking`: the lead is drawn walking (for the first frame of a new lead, before the planner has seen it); `eye`:
   *  the camera; `prior`: the last two shots on screen; `space`: the view rose's `trackRoom`. */
  ask(beat: object & { wide?: boolean }, step: { scale: string; move: string } | null, input: SubjectIn, last: Subject | null, walking: boolean, eye: readonly number[], now: number,
    prior: readonly { move: string }[], space: { trackRoom?(path: ArrayLike<number>, side: 'left' | 'right', distance: number): number }): Prefer | null {
    if (!this.cur || this.cur.beat !== beat) this.cur = { beat, at: now, ask: undefined, walker: false, roomAt: -Infinity, took: null, done: false };
    const tr = this.cur, lead = input.members[0];
    if (tr.done || !lead || beat.wide || input.close || input.rider || input.carrier || input.kind === 'ride' || (step && (step.scale !== 'M' || step.move !== 'still'))) return null;
    const s = last && last.id === lead.id ? last : null, moving = s ? s.moving : walking;
    if (tr.ask !== undefined && tr.walker !== moving) { tr.ask = undefined; tr.roomAt = -Infinity; }
    tr.walker = moving;
    // (on the first frame of a new lead the planner has not seen it yet: its stretch is then the page's own known
    // future of it, the planner's input, straight on past its end as the planner's forecast goes)
    const w = s ?? (moving ? known(input) : null);
    const on = w && Math.sin(Math.atan2(eye[2] - w.path[2], eye[0] - w.path[0]) - w.front) > 0 ? 'right' as const : 'left' as const;
    const until = (beat as { until?: number }).until ?? Infinity, base = { on, medium: true, length: until - tr.at, prior, draw: unit(this.seed, `${lead.id}@${tr.at}`) };
    if (moving) {
      if (!w || input.kind !== 'soul' || !space.trackRoom || now - tr.roomAt < 0.5) return tr.ask ?? null;
      tr.roomAt = now;
      const room = stretchRoom(w, space.trackRoom.bind(space));
      if (tr.ask === undefined) tr.ask = trajectory({ ...base, room, still: false });
      else if (tr.ask?.side && !room[tr.ask.side]) { tr.ask = null; tr.done = true; }
      return tr.ask ?? null;
    }
    if (tr.ask === undefined) tr.ask = trajectory({ ...base, room: null, still: true });
    return tr.ask?.move ? tr.ask : null;
  }

  /** The planner's answer this frame (`FollowPlanner.preferred`): a move taken or refused ends the asking. */
  answer(said: Preferred | null): void {
    const tr = this.cur;
    if (!tr || !tr.ask?.move || !said?.move || said.why === 'wait') return;
    tr.done = true; if (said.taken) tr.took = said.move;
  }
}

/** #6512: a walker's stretch from the page's own known future of it (`MemberIn.future`) and its goal: what the planner
 *  is given, before it has a forecast of its own. Null when it holds no way of travel. */
function known(input: SubjectIn): Pick<Subject, 'path' | 'goal' | 'goalDist' | 'front'> | null {
  const m = input.members[0], f = m.future ?? [], path = [m.p[0], m.p[1], m.p[2]];
  for (let i = 0; i + 3 < f.length; i += 4) path.push(f[i + 1], f[i + 2], f[i + 3]);
  const n = path.length - 3, dx = path[n] - path[0], dz = path[n + 2] - path[2];
  if (Math.hypot(dx, dz) < 0.2) return null;
  const goal = input.goal ?? null;
  return { path: Float64Array.from(path), goal, goalDist: goal ? Math.hypot(goal[0] - m.p[0], goal[2] - m.p[2]) : Infinity, front: Math.atan2(dz, dx) };
}

/** #6512: whether the view rose shows room for a camera TRAJECTORY.distance m beside the walker's next stretch, left
 *  and right of its line of travel: its forecast (the planner's), then straight on, or on to its reserved thing when
 *  that is near, to TRAJECTORY.stretch m (to the thing, when it is farther). */
export function stretchRoom(s: Pick<Subject, 'path' | 'goal' | 'goalDist' | 'front'>, trackRoom: (path: ArrayLike<number>, side: 'left' | 'right', distance: number) => number): { left: boolean; right: boolean } {
  const p = s.path, out: number[] = [p[0], p[1], p[2]], g = s.goal && s.goalDist <= 2 * TRAJECTORY.stretch ? s.goal : null, far = g ? Math.max(TRAJECTORY.stretch, s.goalDist) : TRAJECTORY.stretch;
  let along = 0;
  for (let i = 3; i + 2 < p.length && along < far; i += 3) { along += Math.hypot(p[i] - p[i - 3], p[i + 2] - p[i - 1]); out.push(p[i], p[i + 1], p[i + 2]); }
  if (along < far) {
    const n = out.length - 3, dx = g ? g[0] - out[n] : Math.cos(s.front), dz = g ? g[2] - out[n + 2] : Math.sin(s.front), d = Math.hypot(dx, dz);
    if (d > 0.5) { out.push(out[n] + (dx / d) * (far - along), out[n + 1], out[n + 2] + (dz / d) * (far - along)); along = far; }
  }
  const need = along - 0.5;
  return { left: trackRoom(out, 'left', TRAJECTORY.distance) >= need, right: trackRoom(out, 'right', TRAJECTORY.distance) >= need };
}
