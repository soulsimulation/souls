// Camera C21 (#5361): Broadcast's programme, the beats within one choice. WorldDirector chooses what to show (a Soul,
// several Souls); this decides how that choice is covered, shot by shot, and when a shot may change:
// - #6509: every beat names a scale (W the whole group or place, M Souls at 25 to 60% of the frame's height, C head and
//   shoulders) and a movement (still, or one of broadcast-moves.ts's pan, push-in and pull-out), and a sequence moves
//   between scales. A story of Souls together (a scene: C19's GroupFinder holds them as a group for `age` seconds) is
//   covered by the scene sequence (`PROGRAMME.sequence`): establish (W, pull-out), a medium across the group (M, pan),
//   a close on whoever speaks or acts now (C, push-in, held to the end of a spoken line), a cutaway (a listener's close,
//   else an onlooker's), a medium of that Soul from another angle; then the close again on whoever speaks now. When the
//   story ends while it is filmed, a pull-out wide (`closing`), then the choice is spent. One Soul is covered by the
//   event sequence (`event`): a medium on the Soul (the planner travels with a walker), a close when it acts, the Soul
//   with the thing it uses. A step whose facts do not hold (no one to film, Souls just left, a third shot at one scale
//   in a row) is skipped, never waited for. Lengths are drawn from the seed within each step's range;
// - one cut rule for everything: a beat with another lead waits until `cut` seconds after the last cut on screen
//   (Broadcast's one cut clock: the planner's cuts, the director's, a switch to or from the old path), unless the old
//   lead is gone; and a close held through a spoken line is not left, for anything, until the line ends, its Soul
//   leaves, or `line` seconds pass;
// - a choice the planner has been `stuck` on for `stuck` seconds is answered `{ why: 'stuck' }`: the caller rejects it;
// - #5708: no framing is held past `hold` seconds after the last cut: the next beat (of the sequence, or the same Soul
//   from another angle) is `fresh`, a clearly different framing (#5771: within one scene, or of the same Soul, the
//   planner moves to it: a cut is for a new subject or scene); and a group of three or more Souls is filmed whole (its
//   scene) at least every `whole` seconds while it stands, whatever the choice;
// - #6883: never back to Souls just left. A beat's Souls (a scene: its group's members; else its lead) that left the
//   screen less than `again` seconds ago are not filmed again by a sequence, the whole rule or a choice's next beat,
//   and a choice with nothing new left is answered `{ why: 'spent' }` (the caller rejects it, and the director, whose
//   memory holds the same bound, chooses something else); a choice of Souls together (tier 1) is never spent while it
//   lasts: the Soul on screen goes on, closer or from a fresh angle.
// Plain logic over plain data: no page, no three.js, no clock of its own (the caller's `t`).

/** `returning` (#6507): these Souls were on screen in the director's memory and are back. */
export type ProgrammeChoice = { key: string; focus: string; members: readonly string[]; returning?: true;
  /** 1: Souls together (a conversation, a pair, an activity): it is never spent (#6883). */
  tier?: number | null };

/** #6509: what the stage knows of the Souls this frame. `speaking`: who speaks now, and when the line began (seconds,
 *  the caller's clock); `acting`: when each Soul's drawn gesture began (the latest is who acts now); `mine` (#6508): the
 *  viewer's own Souls; `onlookers`: Souls within `near` m of the scene, not of it, nearest first; `prior`: the last two
 *  shots on screen, oldest first (#6507 bound 3); `ended`: the choice's story is over. */
export type ProgrammeTalk = { speaking?: ReadonlyMap<string, number>; acting?: ReadonlyMap<string, number>; mine?: ReadonlySet<string>;
  onlookers?: readonly string[]; prior?: readonly { scale: string | null }[]; ended?: boolean };

/** #6507 bounds 2 and 4: a beat opens on a framing clearly unlike the one in hand (the planner's `fresh`, measured by
 *  the executor's cut test, `clearlyUnlike`) when it films the same lead at the same scale as the beat before it (no new
 *  subject; #6509: a change of scale on one Soul is the lens's), or when it is the first beat of a choice whose Souls
 *  are returning (it never opens as it was left). */
export function freshOpening(prev: Beat | null, next: Beat, choice: ProgrammeChoice, prevKey: string | null): boolean {
  if (next === prev) return false;
  if (prev && next.lead === prev.lead && next.kind === prev.kind && next.scale === prev.scale && prevKey === choice.key) return true;
  return !!choice.returning && prevKey !== choice.key;
}
/** The group (planner/subject-group.ts) that holds the choice's members: its id, how long it has stood (seconds), its
 *  cast (the most active first) and its members. */
export type ProgrammeGroup = { id: string; age: number; cast: readonly string[]; members: readonly string[] };
/** #6509: a shot's scale, and its movement (`still`: the planner's hold; the others are broadcast-moves.ts's). */
export type Scale = 'W' | 'M' | 'C';
export type Movement = 'still' | 'pan' | 'push-in' | 'pull-out';
/** Whom a step films: the group whole, the member speaking or acting now, a listener (another member), an onlooker,
 *  the Soul on screen from another angle, or the choice's one Soul. */
export type On = 'group' | 'speaker' | 'listener' | 'onlooker' | 'same' | 'soul';
/** One step of a sequence: its name (the cut log's `why`), scale, movement, whom it films and how long (seconds, drawn
 *  from the seed within the range). `line`: a close held while its Soul speaks; `fresh`: another angle on the Soul. */
export type Step = { why: string; scale: Scale; move: Movement; on: On; len: readonly [number, number]; line?: true; fresh?: true };
/** One shot: on one Soul (`soul`), a scene (`scene`, `lead` the group's id, `wide` to open on its high wide), or a
 *  member of a scene, or a Soul near it, filmed closer (`member`). `scene`: the group's id for a scene or a member beat.
 *  `why`: what began it, for the cut log. `scale`, `move`, `on` (#6509): what the step asks of the stage. */
export type Beat = { kind: 'soul' | 'scene' | 'member'; lead: string; wide: boolean; scene: string | null; why: string;
  scale: Scale; move: Movement; on: On;
  /** #5708: made because the framing on screen was held `hold` seconds: the planner moves to a clearly different one. */
  fresh?: true };
export type Reject = { why: 'stuck' | 'spent' };

export const PROGRAMME = {
  /** A group is a scene once it has stood this long (seconds). */
  age: 3,
  /** A scene shown within this many seconds does not open on its wide again. */
  rewide: 120,
  /** The whole rule's scene beats last a seeded time within this range (seconds). */
  scene: [10, 14] as const,
  /** #6509: the scene sequence, from its first step; after the last it goes on from step `loop`. */
  sequence: [
    { why: 'establish', scale: 'W', move: 'pull-out', on: 'group', len: [6, 10] },
    { why: 'medium', scale: 'M', move: 'pan', on: 'group', len: [8, 14] },
    { why: 'close', scale: 'C', move: 'push-in', on: 'speaker', len: [6, 10], line: true },
    { why: 'cutaway', scale: 'C', move: 'still', on: 'listener', len: [4, 6] },
    { why: 'angle', scale: 'M', move: 'still', on: 'same', len: [8, 14], fresh: true },
  ] as readonly Step[],
  loop: 2,
  /** #6509: the story ended while it is filmed: a pull-out wide, then the choice is spent. */
  closing: { why: 'closing', scale: 'W', move: 'pull-out', on: 'group', len: [6, 10] } as Step,
  /** #6509: the event sequence (one Soul): a medium (the planner travels with a walker), a close when it acts, then the
   *  Soul with the thing it uses. The close is taken only on an act, `settle` seconds or more into a beat. */
  event: [
    { why: 'soul', scale: 'M', move: 'still', on: 'soul', len: [8, 14] },
    { why: 'act', scale: 'C', move: 'push-in', on: 'soul', len: [6, 10] },
    { why: 'thing', scale: 'M', move: 'still', on: 'soul', len: [8, 14] },
  ] as readonly Step[],
  settle: 2,
  /** #6509: a close held through a spoken line ends this long after it began, line or not (seconds; the owner: no
   *  framing held longer than 30 s). */
  line: 30,
  /** #6509: an onlooker stands within this many metres of the scene (the stage looks). */
  near: 10,
  /** Never a change of lead within this long after the last cut on screen, whatever path made it (seconds). */
  cut: 6,
  /** The whole rule cuts in once the shot on screen has run this long since the last cut (seconds). */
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

/** `step`: the step of its sequence (`seq`) it is; `at`: when it began; `line`: a close held through a spoken line. */
type Held = Beat & { key: string; until: number; n: number; step: number; at: number; order: readonly string[]; seq: 'scene' | 'event'; group?: true; line?: true };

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
  /** #6509: what the stage knew of the Souls at the last call. */
  private talk: ProgrammeTalk = {};
  private readonly seed: number;
  constructor(seed = 0) { this.seed = seed | 0; }

  /** The running beat, or null. */
  get beat(): Beat | null { return this.cur; }
  /** Broadcast left the planner (a town view, a ride, the old path): the next beat is made at once. */
  reset(): void { this.cur = null; }

  /** The beat for this frame. `lastCutAt`: when the planner last cut (`Pose.cut`); `stuckFor`: seconds its reason has
   *  been `stuck`; `drawn`: whether a lead (a body, or a group's id) is still there; `big`: the groups standing now
   *  (#5708: those of `PROGRAMME.big` Souls or more are filmed whole now and then); `talk` (#6509): who speaks and acts. */
  next(t: number, choice: ProgrammeChoice, group: ProgrammeGroup | null, lastCutAt: number, stuckFor: number, drawn: (id: string) => boolean = () => true,
    big: readonly ProgrammeGroup[] = [], talk: ProgrammeTalk = {}): Beat | Reject {
    if (stuckFor >= PROGRAMME.stuck) { this.cur = null; return { why: 'stuck' }; }
    this.talk = talk;
    const cur = this.cur;
    // (#5708: the shot on screen runs from the last cut, or from when the programme started: a start is a cut too)
    if (!cur) this.startedAt = t;
    const last = Math.max(lastCutAt, this.startedAt);
    // #6509: a close held through a spoken line is left for nothing until the line ends, its Soul leaves or `line` passes
    if (cur && this.speaks(cur, t, drawn)) return this.shown(cur, t);
    // #5708: a group of three or more filmed whole runs its scene beat's length; one not shown whole for `whole` seconds
    // is cut to from a running shot once it has had `shot` seconds (a new choice is shown first)
    if (cur?.group && t < cur.until && drawn(cur.lead)) return this.shown(cur, t);
    const due = big.find((g) => g.age >= PROGRAMME.age && g.members.length >= PROGRAMME.big && t - this.lastWhole(g) >= PROGRAMME.whole && !this.back(souls(g.members), t));
    if (due && cur && t - last >= PROGRAMME.shot) {
      const wide = this.lastShown(due, t) === -Infinity;
      this.sceneMembers.set(due.id, due.members);
      // (it stands for the sequence's medium: a choice whose own group it is goes on to its close)
      this.cur = { ...this.held(t, choice, PROGRAMME.sequence[0], 1, 0, 'scene', due.id, due.id, due.cast, 'scene'), wide, why: 'whole', until: t + this.length(PROGRAMME.scene, due.id, 0), group: true };
      return this.shown(this.cur, t);
    }
    let want = this.want(t, choice, group, drawn);
    if (!want) { const on = this.talk.ended ? null : this.stay(t, choice, drawn); if (!on) { this.cur = null; return { why: 'spent' }; } return on; }
    // #5708: the framing on screen has run `hold` seconds since the last cut: the next beat of the sequence, or the same
    // Soul again, as a fresh cut (at most one try a `hold`: a planner that finds no other framing is not asked each frame)
    if (cur && drawn(cur.lead) && t - Math.max(last, this.forcedAt) >= PROGRAMME.hold) {
      if (want === cur) want = (cur.seq === 'scene' && group && cur.scene === group.id ? this.after(t, cur, choice, group, drawn) : null) ?? { ...cur, n: cur.n + 1, until: t + this.length(this.range(cur), cur.scene ?? cur.lead, cur.n + 1) };
      this.forcedAt = t; this.cur = { ...want, at: t, fresh: true };
      return this.shown(this.cur, t);
    }
    // #6883: within one choice, a beat that would bring back Souls left less than `again` seconds ago is not made: the
    // choice has nothing new left (its first beat is the director's to choose, and its bounds are the same)
    if (cur && want !== cur && cur.key === choice.key && this.back(this.souls(want), t)) { const on = this.stay(t, choice, drawn); if (!on) { this.cur = null; return { why: 'spent' }; } return on; }
    if (cur && want !== cur && want.lead !== cur.lead && t - lastCutAt < PROGRAMME.cut && drawn(cur.lead)) return this.shown(cur, t);
    this.cur = want;
    return this.shown(want, t);
  }

  /** #6509: a close held through a spoken line: its Soul is drawn and speaks, and the close has not run `line` s. */
  private speaks(b: Held, t: number, drawn: (id: string) => boolean): boolean {
    return !!b.line && drawn(b.lead) && !!this.talk.speaking?.has(b.lead) && t - b.at < PROGRAMME.line;
  }

  /** #6883: Souls together are not left while they last: the Soul on screen again (#6509: closer, or from a fresh angle
   *  when it was close; a scene from a fresh angle). Staying is no return. null: not tier 1, or nothing on screen. */
  private stay(t: number, choice: ProgrammeChoice, drawn: (id: string) => boolean): Held | null {
    const cur = this.cur;
    if (choice.tier !== 1 || !cur || cur.key !== choice.key || !drawn(cur.lead)) return null;
    const [, medium, close, , angle] = PROGRAMME.sequence;
    const step = cur.kind === 'scene' ? medium : cur.scale === 'C' ? angle : close;
    this.cur = { ...this.held(t, choice, step, cur.step, cur.n + 1, cur.kind, cur.lead, cur.scene, cur.order, cur.seq), why: 'stay', ...(cur.kind === 'scene' || step.fresh ? { fresh: true as const } : {}) };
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

  private length(range: readonly [number, number], id: string, n: number): number {
    const [lo, hi] = range;
    return lo + (hi - lo) * unit(this.seed, `${id}#${n}`);
  }
  private range(b: Held): readonly [number, number] {
    return (b.seq === 'event' ? PROGRAMME.event : PROGRAMME.sequence)[b.step]?.len ?? PROGRAMME.scene;
  }

  /** A beat made from a step. */
  private held(t: number, choice: ProgrammeChoice, step: Step, i: number, n: number, kind: Beat['kind'], lead: string, scene: string | null, order: readonly string[], seq: Held['seq']): Held {
    return { kind, lead, wide: false, scene, why: step.why, scale: step.scale, move: step.move, on: step.on, ...(step.fresh ? { fresh: true as const } : {}),
      key: choice.key, until: t + this.length(step.len, scene ?? lead, n), n, step: i, at: t, order, seq, ...(step.line ? { line: true as const } : {}) };
  }

  private want(t: number, choice: ProgrammeChoice, group: ProgrammeGroup | null, drawn: (id: string) => boolean): Held | null {
    const cur = this.cur;
    const isScene = !!group && choice.members.length > 1 && group.age >= PROGRAMME.age && choice.members.filter((id) => group.members.includes(id)).length >= 2;
    if (!isScene || !group) {
      if (cur && cur.kind === 'soul' && cur.lead === choice.focus) { cur.key = choice.key; return this.event(t, cur, choice); }
      return this.held(t, choice, PROGRAMME.event[0], 0, 0, 'soul', choice.focus, null, [], 'event');
    }
    if (!cur || cur.key !== choice.key || cur.scene !== group.id || cur.seq !== 'scene') {
      // a new scene: its members in order, the choice's focus first (else the most active), then the rest of the cast
      // from a seeded place, so the order differs from session to session
      const first = group.members.includes(choice.focus) ? choice.focus : group.cast[0] ?? group.members[0];
      const rest = group.cast.filter((id) => id !== first), k = rest.length ? Math.floor(unit(this.seed, group.id + '@order') * rest.length) : 0;
      const order = [first, ...rest.slice(k), ...rest.slice(0, k)];
      const wide = this.lastShown(group, t) === -Infinity;
      this.sceneMembers.set(group.id, group.members);
      return { ...this.held(t, choice, PROGRAMME.sequence[0], 0, 0, 'scene', group.id, group.id, order, 'scene'), wide, why: wide ? 'establish' : 'establish-again' };
    }
    // #6509: the story is over: a pull-out wide, then the choice is spent
    if (this.talk.ended) {
      if (cur.why === 'closing') return t < cur.until && drawn(cur.lead) ? cur : null;
      if (cur.kind !== 'scene' && this.back(souls(group.members), t)) return null;
      return { ...this.held(t, choice, PROGRAMME.closing, -1, cur.n + 1, 'scene', group.id, group.id, cur.order, 'scene') };
    }
    if (t < cur.until && drawn(cur.lead)) return cur;
    return this.after(t, cur, choice, group, drawn);
  }

  /** #6509: the event sequence of one Soul: a medium; a close once it acts (`settle` s into a beat at the earliest);
   *  after the close, the Soul with the thing it uses. */
  private event(t: number, cur: Held, choice: ProgrammeChoice): Held {
    const [, act, thing] = PROGRAMME.event;
    if (cur.seq === 'event' && cur.step === 1) return t < cur.until ? cur : this.held(t, choice, thing, 2, cur.n + 1, 'soul', cur.lead, null, [], 'event');
    const acted = this.talk.acting?.get(cur.lead);
    if (acted !== undefined && acted >= cur.at && t - cur.at >= PROGRAMME.settle && !this.threes(act.scale)) return this.held(t, choice, act, 1, cur.n + 1, 'soul', cur.lead, null, [], 'event');
    return cur;
  }

  /** #6507 bound 3: a third shot in a row at one scale. */
  private threes(scale: Scale): boolean {
    const prior = (this.talk.prior ?? []).slice(-2);
    return prior.length === 2 && prior.every((r) => r.scale === scale);
  }

  /** The beat after `cur` in its scene's sequence: the next step whose facts hold (from `loop` after the last); null when
   *  none does. #6883: never Souls left less than `again` seconds ago. */
  private after(t: number, cur: Held, choice: ProgrammeChoice, group: ProgrammeGroup, drawn: (id: string) => boolean): Held | null {
    const seq = PROGRAMME.sequence;
    let i = cur.step;
    for (let k = 0; k < seq.length; k++) {
      i = i + 1 >= seq.length ? PROGRAMME.loop : i + 1;
      const step = seq[i];
      if (this.threes(step.scale)) continue;
      if (step.on === 'group') {
        if (cur.kind !== 'scene' && this.back(souls(group.members), t)) continue;
        return this.held(t, choice, step, i, cur.n + 1, 'scene', group.id, group.id, cur.order, 'scene');
      }
      const lead = step.on === 'speaker' ? this.speaker(cur, group, drawn, t) : step.on === 'listener' ? this.listener(cur, group, drawn, t) ?? this.onlooker(group, drawn, t)
        : step.on === 'onlooker' ? this.onlooker(group, drawn, t) : cur.kind === 'scene' ? null : cur.lead;
      // (a sequence moves between scales: never the Soul on screen again at its scale)
      if (!lead || !drawn(lead) || (lead !== cur.lead && this.back(lead, t)) || (lead === cur.lead && step.scale === cur.scale)) continue;
      return this.held(t, choice, step, i, cur.n + 1, 'member', lead, group.id, cur.order, 'scene');
    }
    return null;
  }

  /** #6509: who speaks or acts now: the member with the newest line; else, for the sequence's first close, one of the
   *  viewer's own Souls (#6508); else the member whose drawn gesture began last; else the next in the scene's order. */
  private speaker(cur: Held, group: ProgrammeGroup, drawn: (id: string) => boolean, t: number): string | null {
    const ids = group.members.filter((id) => drawn(id));
    const newest = (at?: ReadonlyMap<string, number>) => {
      let best: string | null = null, when = -Infinity;
      for (const id of ids) { const a = at?.get(id); if (a !== undefined && a > when) { best = id; when = a; } }
      return best;
    };
    const mine = cur.step < PROGRAMME.loop ? ids.find((id) => this.talk.mine?.has(id)) : undefined;
    return newest(this.talk.speaking) ?? mine ?? newest(this.talk.acting) ?? this.turn(cur, ids.filter((id) => id === cur.lead || !this.back(id, t)), null);
  }

  /** #6509: a listener: another member than the one on screen and the one speaking, the next in the scene's order. */
  private listener(cur: Held, group: ProgrammeGroup, drawn: (id: string) => boolean, t: number): string | null {
    const ids = group.members.filter((id) => drawn(id) && id !== cur.lead && !this.talk.speaking?.has(id) && !this.back(id, t));
    return this.turn(cur, ids.length ? ids : group.members.filter((id) => drawn(id) && id !== cur.lead && !this.back(id, t)), cur.lead);
  }

  /** #6509: an onlooker: a Soul within `near` m of the scene and not of it, not just left (the stage lists them). */
  private onlooker(group: ProgrammeGroup, drawn: (id: string) => boolean, t: number): string | null {
    return this.talk.onlookers?.find((id) => drawn(id) && !group.members.includes(id) && !this.back(id, t)) ?? null;
  }

  /** The first of `ids` in the scene's order, from after `from` (else from the sequence's turn). */
  private turn(cur: Held, ids: readonly string[], from: string | null): string | null {
    if (!ids.length) return null;
    const order = [...cur.order, ...ids.filter((id) => !cur.order.includes(id))];
    const k = from && order.includes(from) ? order.indexOf(from) + 1 : Math.floor(cur.n / 2);
    for (let i = 0; i < order.length; i++) { const id = order[(k + i) % order.length]; if (ids.includes(id)) return id; }
    return ids[0];
  }
}
