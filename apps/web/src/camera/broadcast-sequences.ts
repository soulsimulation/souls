// #6509 (the default since #7010; `?shots=timetable` turns it off): Broadcast's programme by sequences of scales and moves, in place of
// broadcast-programme.ts's timetable. WorldDirector chooses what to show (a Soul,
// several Souls); this decides how that choice is covered, shot by shot, and when a shot may change:
// - #6509: every beat names a scale (W the whole group or place, M Souls at 25 to 60% of the frame's height, C head and
//   shoulders) and a movement (still, or one of broadcast-moves.ts's pan, push-in and pull-out), and a sequence moves
//   between scales. A story of Souls together (a scene: C19's GroupFinder holds them as a group for `age` seconds) is
//   covered by the scene sequence (`SEQUENCES.sequence`): establish (W, pull-out), a medium across the group (M, pan),
//   a close on whoever speaks or acts now (C, push-in, held to the end of a spoken line), a cutaway (a listener's close,
//   else an onlooker's), a medium of that Soul from another angle; then the close again on whoever speaks now. When the
//   story ends while it is filmed, a pull-out wide (`closing`), then the choice is spent. One Soul is covered by the
//   event sequence (`event`): a medium on the Soul (the planner travels with a walker), a close when it acts, the Soul
//   with the thing it uses. A step whose facts do not hold (no one to film, Souls just left, a third shot at one scale
//   in a row) is skipped, never waited for. Lengths are drawn from the seed within each step's range;
// - one cut rule for everything: a beat with another lead (#7069: or between a move round a story and the planner)
//   waits until `cut` seconds after the last cut on screen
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

export { inView } from './broadcast-programme.ts';
import { D, ease, headInView, Moves, MOVES, soulInView, turned, type Ask, type MoveIn, type MoveKind, type MoveOut, type Running } from './broadcast-moves.ts';
import type { Vec3 } from './planner/subject.ts';
import { overWide } from './broadcast-wides.ts';

/** `returning` (#6507): these Souls were on screen in the director's memory and are back. */
export type ProgrammeChoice = { key: string; focus: string; members: readonly string[]; returning?: true;
  /** 1: Souls together (a conversation, a pair, an activity): it is never spent (#6883). */
  tier?: number | null;
  /** #6510: the story it films; `things`, the things it is about (a Soul and a thing: tier 2). */
  story?: { things: readonly string[] } | null };

/** #6509: what the stage knows of the Souls this frame. `speaking`: who speaks now, and when the line began (seconds,
 *  the caller's clock); `acting`: when each Soul's drawn gesture began (the latest is who acts now); `mine` (#6508): the
 *  viewer's own Souls; `onlookers`: Souls within `near` m of the scene, not of it, nearest first; `prior`: the last two
 *  shots on screen, oldest first (#6507 bound 3); `ended`: the choice's story is over. */
export type ProgrammeTalk = { speaking?: ReadonlyMap<string, number>; acting?: ReadonlyMap<string, number>; mine?: ReadonlySet<string>;
  onlookers?: readonly string[]; prior?: readonly { scale: string | null; move?: string }[]; ended?: boolean;
  /** #6577: how far apart the scene's Souls stand, the widest two (metres). */
  width?: number };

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
/** `round` (#6577): a move round the story made by the group tracker (broadcast-tracking.ts), not by the planner. */
export type Movement = 'still' | 'pan' | 'push-in' | 'pull-out' | 'round';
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

export const SEQUENCES = {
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
  /** #6577: the establish beat is a move round the story (the group tracker's orbit, dolly, crane or push, `moves`) for
   *  Souls together (tier 1) of `members` or more, or of two more than `width` m apart; at most once a visit to a story,
   *  and never right after a shot that was one (#6507 bound 3). It runs `len` seconds from the move's first frame; when
   *  the tracker has no clear move it is refused and the establish is the planner's wide with a pull-out. */
  round: { members: 3, width: 3, len: [6, 10] as const, moves: ['orbit', 'dolly', 'crane-up', 'push'] as readonly string[] },
  /** #6509: the event sequence (one Soul): a medium (the planner travels with a walker), a close when it acts, then the
   *  Soul with the thing it uses, wide (#6977). The close is taken only on an act, `settle` seconds or more into a beat
   *  (#7010: a Soul acting already when it is chosen has it too, once, after its first medium's `settle`).
   *  #6510: a story of a Soul and a thing goes on to the thing after the medium, act or not, and ends on the place the
   *  change lit or opened (a still wide from another angle: the thing's beat is the pull-out), once. */
  event: [
    { why: 'soul', scale: 'M', move: 'still', on: 'soul', len: [8, 14] },
    { why: 'act', scale: 'C', move: 'push-in', on: 'soul', len: [6, 10] },
    // (#6977: wide, the Soul in its place: at M it was the sequence's first shot again)
    { why: 'thing', scale: 'W', move: 'pull-out', on: 'soul', len: [8, 14], fresh: true },
    { why: 'place', scale: 'W', move: 'still', on: 'soul', len: [5, 8], fresh: true },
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
  /** #7739 (the reel's repeat index): within one choice, a step that would film the same lead at the same scale within
   *  this long is passed over for the next; with none left the shot on screen holds (seconds). */
  repeat: 180,
};


/** #6883: a set of Souls as one key (sorted ids). */
const souls = (ids: readonly string[]) => [...ids].sort().join(',');

/** What a body is drawn doing that is no gesture (follow-page.ts `PLAIN`). */
const PLAIN = /^(idle|stand|walk|jog|run|turn)/;

/** A number in [0, 1) from the seed and some text (the same seed films alike). */
function unit(seed: number, text: string): number {
  let h = (2166136261 ^ seed) | 0;
  for (let i = 0; i < text.length; i++) h = Math.imul(h ^ text.charCodeAt(i), 16777619);
  h = Math.imul(h ^ (h >>> 15), 0x2c1b3c6d); h ^= h >>> 12; h = Math.imul(h ^ (h >>> 7), 0x297a2d39); h ^= h >>> 15;
  return (h >>> 0) / 4294967296;
}

/** `step`: the step of its sequence (`seq`) it is; `at`: when it began; `line`: a close held through a spoken line;
 *  `begun` (#6577): a move round the story has shown its first frame. */
type Held = Beat & { key: string; until: number; n: number; step: number; at: number; order: readonly string[]; seq: 'scene' | 'event'; group?: true; line?: true; begun?: true };

export class Sequences {
  /** The moves with a scale asked (`Lens`), for the stage. */
  lens(): Lens { return new Lens(); }
  /** What each Soul of the scene was drawn doing last frame, and since when it acts (seconds). */
  private readonly doing = new Map<string, string>(); private readonly acting = new Map<string, number>();
  /** What the stage reads of the Souls this frame (`ProgrammeTalk`): who acts now (a drawn gesture begun), who speaks,
   *  Souls within `near` m of the scene's centre `at` and not of it (read only when asked), and whether the story is over. */
  facts(entities: Readonly<Record<string, { p: readonly number[]; activity?: unknown } | undefined>>, group: ProgrammeGroup | null, at: readonly number[] | null, focus: string, now: number,
    speaking: ReadonlyMap<string, number>, prior: readonly { scale: string | null; move?: string }[], mine: ReadonlySet<string> | undefined, ended: boolean): ProgrammeTalk {
    for (const id of group?.members ?? [focus]) {
      const act = entities[id]?.activity, doing = typeof act === 'string' ? act : '';
      if (doing !== this.doing.get(id)) { this.doing.set(id, doing); if (doing && !PLAIN.test(doing)) this.acting.set(id, now); else this.acting.delete(id); }
    }
    const near = (): string[] => {
      if (!at || !group) return [];
      const out: [string, number][] = [];
      for (const [id, e] of Object.entries(entities)) {
        if (!e || group.members.includes(id) || !e.activity) continue;
        const d = Math.hypot(e.p[0] - at[0], e.p[2] - at[1]);
        if (d <= SEQUENCES.near) out.push([id, d]);
      }
      return out.sort((x, y) => x[1] - y[1]).map(([id]) => id);
    };
    const ps = (group?.members ?? []).map((id) => entities[id]?.p).filter((p): p is readonly number[] => !!p);
    let width = 0;
    for (let i = 0; i < ps.length; i++) for (let j = i + 1; j < ps.length; j++) width = Math.max(width, Math.hypot(ps[i][0] - ps[j][0], ps[i][2] - ps[j][2]));
    return { speaking, acting: this.acting, mine, prior, ended, width, get onlookers() { return near(); } };
  }
  /** #6507 bounds 2 and 4 for a step (`freshOpening`). */
  opens(prev: Beat | null, next: Beat, choice: ProgrammeChoice, prevKey: string | null): boolean { return freshOpening(prev, next, choice, prevKey); }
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
  /** #7739: when each scene (else choice) last filmed each lead at each scale (`scene|lead|scale`, seconds). */
  private readonly made = new Map<string, number>();
  private repeats(key: string, lead: string, scale: Scale, t: number): boolean { return t - (this.made.get(`${key}|${lead}|${scale}`) ?? -Infinity) < SEQUENCES.repeat; }
  /** #6510: the choice whose place beat was filmed (once a choice). */
  private placed: string | null = null;
  /** #6509: what the stage knew of the Souls at the last call. */
  private talk: ProgrammeTalk = {};
  private readonly seed: number;
  constructor(seed = 0) { this.seed = seed | 0; }

  /** #6577: the story whose visit has had its move round it (null: none this visit). */
  private roundKey: string | null = null;

  /** The running beat, or null. */
  get beat(): Beat | null { return this.cur; }
  /** #6577: the move round the story has shown its first frame: the beat runs its length from now. */
  begun(t: number): void {
    const c = this.cur;
    if (c?.move !== 'round' || c.begun) return;
    this.cur = { ...c, until: c.until + (t - c.at), at: t, begun: true };
  }
  /** #6577: the tracker has no clear move round the story: the establish is the planner's wide with a pull-out. */
  refuse(): void {
    const c = this.cur;
    if (c?.move === 'round') this.cur = { ...c, move: SEQUENCES.sequence[0].move };
  }
  /** Broadcast left the planner (a town view, a ride, the old path): the next beat is made at once. */
  reset(): void { this.cur = null; }

  /** The beat for this frame. `lastCutAt`: when the planner last cut (`Pose.cut`); `stuckFor`: seconds its reason has
   *  been `stuck`; `drawn`: whether a lead (a body, or a group's id) is still there; `big`: the groups standing now
   *  (#5708: those of `SEQUENCES.big` Souls or more are filmed whole now and then); `talk` (#6509): who speaks and acts. */
  next(t: number, choice: ProgrammeChoice, group: ProgrammeGroup | null, lastCutAt: number, stuckFor: number, drawn: (id: string) => boolean = () => true,
    big: readonly ProgrammeGroup[] = [], talk: ProgrammeTalk = {}): Beat | Reject {
    if (stuckFor >= SEQUENCES.stuck) { this.cur = null; return { why: 'stuck' }; }
    this.talk = talk;
    if (this.roundKey !== null && this.roundKey !== choice.key) this.roundKey = null; // (another story: the visit is over)
    const cur = this.cur;
    // (#5708: the shot on screen runs from the last cut, or from when the programme started: a start is a cut too)
    if (!cur) this.startedAt = t;
    const last = Math.max(lastCutAt, this.startedAt);
    // #6509: a close held through a spoken line is left for nothing until the line ends, its Soul leaves or `line` passes
    // (#6510: except for a Soul and a thing (tier 2) the director has chosen: it takes Souls together at their close)
    if (cur && (cur.key === choice.key || choice.tier !== 2) && this.speaks(cur, t, drawn)) return this.shown(cur, t);
    // #5708: a group of three or more filmed whole runs its scene beat's length; one not shown whole for `whole` seconds
    // is cut to from a running shot once it has had `shot` seconds (a new choice is shown first)
    if (cur?.group && t < cur.until && drawn(cur.lead)) return this.shown(cur, t);
    const due = big.find((g) => g.age >= SEQUENCES.age && g.members.length >= SEQUENCES.big && t - this.lastWhole(g) >= SEQUENCES.whole && !this.back(souls(g.members), t));
    // (#7010: and never into a beat just begun: it waits for the beat's end, or `shot` seconds of it; a close or a thing
    // begun by a move a moment before was left after a third of a second, one more shot that was no shot)
    if (due && cur && t - last >= SEQUENCES.shot && (t >= cur.until || t - cur.at >= SEQUENCES.shot)) {
      const wide = this.lastShown(due, t) === -Infinity;
      this.sceneMembers.set(due.id, due.members);
      // (it stands for the sequence's medium: a choice whose own group it is goes on to its close)
      // (#7010: and it is that medium, across the group, once the group has had its wide: a wide each time was a fifth
      // of the wides while Souls act, most of them still)
      // (#7010, the bands: unless it would be the third medium in a row (#6507 bound 3): then it is the group's wide)
      this.cur = { ...this.held(t, choice, SEQUENCES.sequence[wide || this.threes('M') ? 0 : 1], 1, 0, 'scene', due.id, due.id, due.cast, 'scene'), wide, why: 'whole', until: t + this.length(SEQUENCES.scene, due.id, 0), group: true };
      return this.shown(this.cur, t);
    }
    let want = this.want(t, choice, group, drawn);
    if (!want) { const on = this.talk.ended ? null : this.stay(t, choice, drawn); if (!on) { this.cur = null; return { why: 'spent' }; } return on; }
    // #5708: the framing on screen has run `hold` seconds since the last cut: the next beat of the sequence, or the same
    // Soul again, as a fresh cut (at most one try a `hold`: a planner that finds no other framing is not asked each frame)
    if (cur && drawn(cur.lead) && t - Math.max(last, this.forcedAt) >= SEQUENCES.hold) {
      if (want === cur) want = (cur.seq === 'scene' && group && cur.scene === group.id ? this.after(t, cur, choice, group, drawn) : null) ?? { ...cur, n: cur.n + 1, until: t + this.length(this.range(cur), cur.scene ?? cur.lead, cur.n + 1) };
      this.forcedAt = t; this.cur = { ...want, at: t, fresh: true };
      return this.shown(this.cur, t);
    }
    // #6883: within one choice, a beat that would bring back Souls left less than `again` seconds ago is not made: the
    // choice has nothing new left (its first beat is the director's to choose, and its bounds are the same)
    if (cur && want !== cur && cur.key === choice.key && this.back(this.souls(want), t)) { const on = this.stay(t, choice, drawn); if (!on) { this.cur = null; return { why: 'spent' }; } return on; }
    // (#7069: and a beat that goes from a move round the story to the planner, or back, is a cut too: the tracker's
    // path and the planner's are two cameras. A move round cut into, left 0.2 to 4 s later for the closing wide or the
    // establish again, was two cuts under 6 s apart on the reel)
    const cuts = !!cur && want !== cur && (want.lead !== cur.lead || (want.move === 'round') !== (cur.move === 'round'));
    if (cur && cuts && t - lastCutAt < SEQUENCES.cut && drawn(cur.lead)) return this.shown(cur, t);
    this.cur = want;
    return this.shown(want, t);
  }

  /** #6509: a close held through a spoken line: its Soul is drawn and speaks, and the close has not run `line` s. */
  private speaks(b: Held, t: number, drawn: (id: string) => boolean): boolean {
    return !!b.line && drawn(b.lead) && !!this.talk.speaking?.has(b.lead) && t - b.at < SEQUENCES.line;
  }

  /** #6883: Souls together are not left while they last: the Soul on screen again (#6509: closer, or from a fresh angle
   *  when it was close; a scene from a fresh angle). Staying is no return. null: not tier 1, or nothing on screen. */
  private stay(t: number, choice: ProgrammeChoice, drawn: (id: string) => boolean): Held | null {
    const cur = this.cur;
    if (choice.tier !== 1 || !cur || cur.key !== choice.key || !drawn(cur.lead)) return null;
    // (#7010: a stay runs its length: asked again each frame, it went from close to angle and back, frame by frame)
    if (cur.why === 'stay' && t < cur.until) return this.shown(cur, t);
    const [establish, medium, close, , angle] = SEQUENCES.sequence;
    // (#7010, the bands: a scene that stays is its medium again, or its wide where that would be the third medium in a
    // row, #6507 bound 3)
    const step = cur.kind === 'scene' ? (this.threes('M') ? establish : medium) : cur.scale === 'C' ? angle : close;
    this.cur = { ...this.held(t, choice, step, cur.step, cur.n + 1, cur.kind, cur.lead, cur.scene, cur.order, cur.seq), why: 'stay', ...(cur.kind === 'scene' || step.fresh ? { fresh: true as const } : {}) };
    return this.shown(this.cur, t);
  }

  private shown(b: Held, t: number): Held {
    if (b.move === 'round') this.roundKey = b.key;
    if (b.scene) this.shownAt.set(b.scene, t);
    if (b.kind === 'scene' && b.scene) this.wholeAt.set(b.scene, t);
    this.onAt.set(this.souls(b), t);
    this.made.set(`${b.scene ?? b.key}|${b.lead}|${b.scale}`, b.at); // (#7739: from when it began, as the reel counts)
    return b;
  }

  /** #6883: the Souls a beat shows, as one key: a scene's group members, else its lead. */
  private souls(b: Beat): string { return b.kind === 'scene' && b.scene ? souls(this.sceneMembers.get(b.scene) ?? [b.lead]) : b.lead; }
  /** #6883: whether filming `set` now would bring Souls back: not the Souls on screen, and on screen within `again`. */
  private back(set: string, t: number): boolean {
    for (const [k, at] of this.onAt) if (t - at > SEQUENCES.again) this.onAt.delete(k);
    if (this.cur && this.souls(this.cur) === set) return false;
    const at = this.onAt.get(set);
    return at !== undefined && t - at < SEQUENCES.again;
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
      if (t - at > SEQUENCES.rewide) { this.shownAt.delete(id); this.sceneMembers.delete(id); this.wholeAt.delete(id); continue; }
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
    return (b.seq === 'event' ? SEQUENCES.event : SEQUENCES.sequence)[b.step]?.len ?? SEQUENCES.scene;
  }

  /** A beat made from a step. */
  private held(t: number, choice: ProgrammeChoice, step: Step, i: number, n: number, kind: Beat['kind'], lead: string, scene: string | null, order: readonly string[], seq: Held['seq']): Held {
    // (#6513: a wide step over the wides' cap, broadcast-wides.ts, is taken at M; a move round the story as a pan)
    if (step.scale === 'W' && overWide()) step = { ...step, scale: 'M', move: step.move === 'round' ? 'pan' : step.move };
    return { kind, lead, wide: false, scene, why: step.why, scale: step.scale, move: step.move, on: step.on, ...(step.fresh ? { fresh: true as const } : {}),
      key: choice.key, until: t + this.length(step.len, scene ?? lead, n), n, step: i, at: t, order, seq, ...(step.line ? { line: true as const } : {}) };
  }

  private want(t: number, choice: ProgrammeChoice, group: ProgrammeGroup | null, drawn: (id: string) => boolean): Held | null {
    const cur = this.cur;
    const isScene = !!group && choice.members.length > 1 && group.age >= SEQUENCES.age && choice.members.filter((id) => group.members.includes(id)).length >= 2;
    if (!isScene || !group) {
      if (cur && cur.kind === 'soul' && cur.lead === choice.focus) { cur.key = choice.key; return this.event(t, cur, choice); }
      // (#7010, the bands: a Soul acting when it is chosen opens on its close where its medium would be the third in a
      // row (#6507 bound 3): each choice of one Soul began on a medium, six in a row on the reel)
      const close = this.threes('M') && !this.threes('C') && this.talk.acting?.has(choice.focus);
      return this.held(t, choice, SEQUENCES.event[close ? 1 : 0], close ? 1 : 0, 0, 'soul', choice.focus, null, [], 'event');
    }
    // (#7010: the scene on screen chosen under another key, the same Souls as another story of theirs, goes on with its
    // sequence, as one Soul's does: opened again, each change of key began its close anew, 30 s on one face)
    if (cur && cur.key !== choice.key && cur.scene === group.id && cur.seq === 'scene' && cur.why !== 'whole' && cur.why !== 'closing') cur.key = choice.key;
    // (#7010: and the closing wide on screen runs its length under whichever key its Souls are chosen: a key that came
    // for one frame opened the scene anew and the closing began again, three records of one wide)
    if (cur && cur.key !== choice.key && cur.why === 'closing' && cur.scene === group.id && t < cur.until && drawn(cur.lead)) return cur;
    if (!cur || cur.key !== choice.key || cur.scene !== group.id || cur.seq !== 'scene') {
      // a new scene: its members in order, the choice's focus first (else the most active), then the rest of the cast
      // from a seeded place, so the order differs from session to session
      const first = group.members.includes(choice.focus) ? choice.focus : group.cast[0] ?? group.members[0];
      const rest = group.cast.filter((id) => id !== first), k = rest.length ? Math.floor(unit(this.seed, group.id + '@order') * rest.length) : 0;
      const order = [first, ...rest.slice(k), ...rest.slice(0, k)];
      const wide = this.lastShown(group, t) === -Infinity;
      this.sceneMembers.set(group.id, group.members);
      // (#6577: a move round the story, when `rounds` holds)
      const step = this.rounds(choice) ? { ...SEQUENCES.sequence[0], move: 'round' as const, len: SEQUENCES.round.len } : SEQUENCES.sequence[0];
      const opening: Held = { ...this.held(t, choice, step, 0, 0, 'scene', group.id, group.id, order, 'scene'), wide, why: wide ? 'establish' : 'establish-again' };
      // #6977: a scene shown within `rewide` is not established again (its wide and medium would be the ones shown):
      // the story goes on with its close on whoever speaks or acts now, where one may be filmed
      if (wide) return opening;
      // (#7010: and where no face may be filmed, every member just on screen, it opens again on its medium across the
      // group: it has had its wide, and each return from one Soul's shot was one more wide while Souls act)
      return this.after(t, { ...opening, step: 1 }, choice, group, drawn)
        // (the bands: unless that medium would be the third in a row, #6507 bound 3: then its wide)
        ?? (step.move === 'round' || this.threes('M') ? opening : { ...this.held(t, choice, SEQUENCES.sequence[1], 1, 0, 'scene', group.id, group.id, order, 'scene'), why: 'establish-again' });
    }
    // #6509: the story is over: a pull-out wide, then the choice is spent
    if (this.talk.ended) {
      if (cur.why === 'closing') return t < cur.until && drawn(cur.lead) ? cur : null;
      if (cur.kind !== 'scene' && this.back(souls(group.members), t)) return null;
      return { ...this.held(t, choice, SEQUENCES.closing, -1, cur.n + 1, 'scene', group.id, group.id, cur.order, 'scene') };
    }
    if (t < cur.until && drawn(cur.lead)) return cur;
    return this.after(t, cur, choice, group, drawn);
  }

  /** #6509: the event sequence of one Soul: a medium; a close once it acts (`settle` s into a beat at the earliest);
   *  after the close, the Soul with the thing it uses. */
  private event(t: number, cur: Held, choice: ProgrammeChoice): Held {
    const [, act, thing, place] = SEQUENCES.event, things = !!choice.story?.things.length && cur.seq === 'event';
    if (cur.seq === 'event' && cur.step === 1) return t < cur.until ? cur : this.held(t, choice, thing, 2, cur.n + 1, 'soul', cur.lead, null, [], 'event');
    // #6510: a Soul and a thing: the thing after the Soul's medium, then the place, once for the choice
    if (things && cur.step === 0 && t >= cur.until) return this.held(t, choice, thing, 2, cur.n + 1, 'soul', cur.lead, null, [], 'event');
    if (things && cur.step === 2 && t >= cur.until && this.placed !== choice.key && !this.threes(place.scale)) {
      this.placed = choice.key;
      return this.held(t, choice, place, 3, cur.n + 1, 'soul', cur.lead, null, [], 'event');
    }
    if (cur.seq === 'event' && cur.step === 3) return cur;
    // (#7010: a Soul already acting when it is chosen has its close too, once, after its medium's `settle`: the close
    // waited for a gesture begun during the beat, so a Soul chosen while it danced or played was a medium throughout)
    const acted = this.talk.acting?.get(cur.lead);
    if (acted !== undefined && (acted >= cur.at || (cur.seq === 'event' && cur.step === 0)) && t - cur.at >= SEQUENCES.settle && !this.threes(act.scale)) return this.held(t, choice, act, 1, cur.n + 1, 'soul', cur.lead, null, [], 'event');
    return cur;
  }

  /** #6577: whether this visit's establish is a move round the story (`SEQUENCES.round`). */
  private rounds(choice: ProgrammeChoice): boolean {
    const r = SEQUENCES.round, n = choice.members.length;
    if (choice.tier !== 1 || this.roundKey === choice.key) return false;
    if (n < r.members && !(n === 2 && (this.talk.width ?? 0) > r.width)) return false;
    return !r.moves.includes(this.talk.prior?.at(-1)?.move ?? '');
  }

  /** #6507 bound 3: a third shot in a row at one scale. */
  private threes(scale: Scale): boolean {
    const prior = (this.talk.prior ?? []).slice(-2);
    return prior.length === 2 && prior.every((r) => r.scale === scale);
  }

  /** The beat after `cur` in its scene's sequence: the next step whose facts hold (from `loop` after the last); null when
   *  none does. #6883: never Souls left less than `again` seconds ago. */
  private after(t: number, cur: Held, choice: ProgrammeChoice, group: ProgrammeGroup, drawn: (id: string) => boolean): Held | null {
    const seq = SEQUENCES.sequence;
    let i = cur.step;
    for (let k = 0; k < seq.length; k++) {
      i = i + 1 >= seq.length ? SEQUENCES.loop : i + 1;
      const step = seq[i];
      if (this.threes(step.scale)) continue;
      if (step.on === 'group') {
        if (cur.kind !== 'scene' && this.back(souls(group.members), t)) continue;
        if (this.repeats(group.id, group.id, step.scale, t)) continue; // (#7739)
        return this.held(t, choice, step, i, cur.n + 1, 'scene', group.id, group.id, cur.order, 'scene');
      }
      // (#7010: an onlooker is cut to only when a member can be filmed after it: with every member just on screen (#6883)
      // the story could not be returned to, and its sequence went on round the onlooker; and the angle is of a Soul of
      // the story, never of the onlooker)
      const lead = step.on === 'speaker' ? this.speaker(cur, group, drawn, t) : step.on === 'listener' ? this.listener(cur, group, drawn, t) ?? (this.free(cur, group, drawn, t) ? this.onlooker(group, drawn, t) : null)
        : step.on === 'onlooker' ? this.onlooker(group, drawn, t) : cur.kind === 'scene' || !group.members.includes(cur.lead) ? null : cur.lead;
      // (a sequence moves between scales: never the Soul on screen again at its scale)
      if (!lead || !drawn(lead) || (lead !== cur.lead && this.back(lead, t)) || (lead === cur.lead && step.scale === cur.scale) || this.repeats(group.id, lead, step.scale, t)) continue;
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
    const mine = cur.step < SEQUENCES.loop ? ids.find((id) => this.talk.mine?.has(id)) : undefined;
    return newest(this.talk.speaking) ?? mine ?? newest(this.talk.acting) ?? this.turn(cur, ids.filter((id) => id === cur.lead || !this.back(id, t)), null);
  }

  /** #6509: a listener: another member than the one on screen and the one speaking, the next in the scene's order. */
  private listener(cur: Held, group: ProgrammeGroup, drawn: (id: string) => boolean, t: number): string | null {
    const ids = group.members.filter((id) => drawn(id) && id !== cur.lead && !this.talk.speaking?.has(id) && !this.back(id, t));
    return this.turn(cur, ids.length ? ids : group.members.filter((id) => drawn(id) && id !== cur.lead && !this.back(id, t)), cur.lead);
  }

  /** #7010: whether a member other than the Soul on screen may be filmed now (drawn, not on screen within `again`). */
  private free(cur: Held, group: ProgrammeGroup, drawn: (id: string) => boolean, t: number): boolean {
    return group.members.some((id) => id !== cur.lead && drawn(id) && !this.back(id, t));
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

/** #6509: the share of the frame's height the shot's first Soul fills at W (at most), M and C (the rundown's measure: W
 *  under 25%, M 25 to 60%, C above), and where a push-in into a close starts; a wide's lens at least and at most (shares
 *  of the planner's: wider); the lens's bounds; how long a change of scale with no cut takes (seconds); a body's height (metres); a close's narrowest lens (#6939: nearer, not narrower). */
// (#7010: `close` 0.45, from 0.5: where the planner has no near shot and holds 7 m off, half its lens filled 60% of the
// frame, on the line between M and C, and such a close measured either by chance)
// (#7926: `upright`: in an upright frame the shot's first Soul fills at least this share of the frame's height)
export const SCALES = { W: 0.2, M: 0.42, C: 0.8, Cfrom: 0.62, wide: 1.2, widest: 1.6, min: 0.2, max: 1.6, reframe: 1.5, body: 1.75, close: 0.45, upright: 0.2 };

/** #6509: Broadcast's moves with a scale asked on every beat (broadcast-moves.ts's `Moves`, `ask`): the lens is set so the
 *  shot's first Soul fills the share of the frame's height the scale asks, never cropping a Soul of the shot, and the
 *  asked move is made on the cut that opens the beat; a beat with no cut reaches its lens by a gentle zoom. */
export class Lens extends Moves {
  /** #6509: a beat that asks a scale and a movement. */
  protected override asked(m: MoveIn, a: Ask): MoveOut {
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
      // (#7010: a push-in into a close starts where its Soul fills `Cfrom`, wherever the camera stands this frame: begun
      // from a fixed lens, a planner that drew back during it left the Soul at half the frame, a medium, for seconds)
      if (x >= 1) this.zoom = null; else { k = (z.share ? this.fill(m, z.share, look, SCALES.close) : z.from) * (1 - ease(x)) + k * ease(x); move = z.move; }
    }
    // a lens that would crop a Soul of the shot opens until it does not (gently, but on a cut at once)
    // (#7926: in an upright frame, never wider than the lens at which the shot's first Soul fills `upright` of the
    // frame's height: a group too wide for a phone's narrow frame is cropped at its sides, not shown a few pixels tall)
    const readable = m.aspect < 1 && m.souls.length ? this.fill(m, SCALES.upright, look) : SCALES.max;
    k = Math.min(k, readable);
    const most = Math.min(readable, pose.cut || this.lens === null ? SCALES.max : Math.min(SCALES.max, Math.max(k, this.lens + 0.02)));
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
      const from = a.scale === 'C' ? this.fill(m, SCALES.Cfrom, pose.look, SCALES.close) : k / 0.85;
      if (from > k && from <= SCALES.max) this.zoom = { from, at: t, for: MOVES.push, move: 'push-in', ...(a.scale === 'C' ? { share: SCALES.Cfrom } : {}) };
    }
  }

  /** #6509: the lens (a share of the planner's) at which the shot's first Soul fills what `a.scale` asks; a wide's own. */
  private aim(m: MoveIn, a: Ask, look: Vec3): number {
    if (a.scale === 'W') return m.wide ? 1 : Math.min(SCALES.widest, Math.max(SCALES.wide, this.fill(m, SCALES.W, look)));
    return a.scale === 'C' ? this.fill(m, SCALES.C, look, SCALES.close) : this.fill(m, SCALES.M, look);
  }
  /** `least`: the narrowest lens (#6939: a close is reached by a nearer camera, its lens never under `SCALES.close`). */
  private fill(m: MoveIn, share: number, look: Vec3, least = SCALES.min): number {
    const p = m.souls[0], { eye, fov } = m.pose;
    if (!p) return 1;
    let fx = look[0] - eye[0], fy = look[1] - eye[1], fz = look[2] - eye[2];
    const fl = Math.hypot(fx, fy, fz) || 1; fx /= fl; fy /= fl; fz /= fl;
    const z = (p[0] - eye[0]) * fx + (p[1] + SCALES.body / 2 - eye[1]) * fy + (p[2] - eye[2]) * fz;
    if (z <= 0.5) return 1;
    const k = (2 * Math.atan(SCALES.body / (2 * z * share))) / (fov * D);
    return Math.min(SCALES.max, Math.max(least, k));
  }
  /** #6509: every Soul of the shot in the picture at lens `k` (a close: its Soul's head and chest). */
  private seen(m: MoveIn, a: Ask, look: Vec3, k: number): boolean {
    const { eye, fov } = m.pose;
    if (!m.souls.length) return true;
    return a.scale === 'C' ? headInView(eye, look, fov * k, m.aspect, m.souls[0]) : m.souls.every((p) => soulInView(eye, look, fov * k, m.aspect, p));
  }

}
