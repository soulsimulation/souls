// Camera C21 (#5361): Broadcast's side of the planner (`?broadcast=new`). WorldBroadcast and WorldDirector choose what
// to show; this films a choice with the new Follow's planner, beat by beat (broadcast-programme.ts):
// - its own NewFollow (follow-page.ts), so Follow's planner is never touched; every subject is set down `direct` (no
//   opening high wide of Follow's own: in Broadcast every change of subject is a cut);
// - C19's GroupFinder over the drawn bodies: a choice whose members stand together as a group is filmed as a scene
//   (`Group.input`, its high wide on a first visit), one member closer (Follow's own subject for that Soul, with the
//   scene, so the camera keeps its side of the line), and the scene again;
// - the planner's own cuts count in the cut rule; a choice the planner is stuck on for 5 s is rejected.
// It is in the lazy camera chunk: nothing of it loads without the flag.
import type { Pose } from './planner/planner.ts';
import type { SubjectIn, Vec3 } from './planner/subject.ts';
import { GroupFinder, type Group } from './planner/subject-group.ts';
import { NewFollow, groupsIn, nodeFor, type Entity, type PlanFrame } from './follow-page.ts';
import { freshOpening, inView, Programme, Trajectories, type Beat, type ProgrammeChoice } from './broadcast-programme.ts';
import type { Beat as Step, Scale, Sequences } from './broadcast-sequences.ts';
import { Moves, want, type MoveKind } from './broadcast-moves.ts';
import { stories, type Story } from './broadcast-interest.ts';
import type { Events, EventBody } from './broadcast-events.ts';

/** `souls` (#6883): the Souls the shot films. `scale` (#6509, the sequences only): the scale its beat asked. `move`:
 *  the stage's own move on the planner's pose, else (#6512) the planner's arc or push round a still subject, asked by the
 *  stage and taken this beat. */
export type StageShot = { pose: Pose; beat: Beat | Step; lead: string; move: MoveKind | 'arc' | 'push' | null; souls: string[]; scale?: Scale };
/** #6577: a beat that is a move round the story (`move: 'round'`): reported, not planned; the caller films it with the
 *  group tracker (broadcast-tracking.ts), or refuses it (`refuse`). `souls`: the scene's Souls drawn, its focus first. */
export type StageRound = { round: Step; lead: string; souls: string[] };
/** What a body is drawn doing that is no beat (follow-page.ts `PLAIN`): a change to anything else is a Soul acting. */
const PLAIN = /^(idle|stand|walk|jog|run|turn)/;
/** #6510: what a walking body is drawn doing. */
const WALKING = /^(mars:)?(walk|jog|run|stroll)/;
/** Which kinds of beat the planner films (WorldBroadcast's ROUTE): a Soul's (`soul`) and a scene's (`scene`, its
 *  member beats too). A kind sent back films on the old path. */
export type StageRoute = (kind: 'soul' | 'scene') => boolean;

export class BroadcastStage {
  readonly follow = new NewFollow();
  private readonly finder = new GroupFinder();
  private readonly programme: Programme | Sequences;
  /** The finder's steady clock (seconds of frames shown), and the groups of the last update. */
  private t = 0; private groups: Group[] = [];
  /** The last cut of Broadcast's one clock already told to the planner (wall seconds), and since when the planner has
   *  been stuck (null: not stuck). */
  private noted = -Infinity; private stuckSince: number | null = null;
  /** Off the planner (a town view, a ride, the old path, nothing): the next shot starts afresh. */
  private away = true;
  /** The beat on screen, for the cut log. */
  beat: Beat | Step | null = null;
  /** #5765: the pans and gentle zooms on top of the planner's pose; the planner's own last pose (it is handed back
   *  its own view, not the moved one) and the one shown; the lead, and whether it was acting or speaking last frame. */
  private readonly moves: Moves;
  private planned: Pose | null = null; private moved: Pose | null = null;
  private cueLead: string | null = null; private wasActing = false; private wasSpeaking = false;
  /** #6577: the last beat was a move round the story: the next planned beat starts from the planner's own last view. */
  private rounded = false;
  /** The frame (the caller's `now`) last played. */
  private frameAt = NaN;
  /** #6512: the trajectories asked of the planner, beat by beat. */
  private readonly traj: Trajectories;

  /** `sequences` (#6509, unless `?shots=timetable`): a choice is covered by sequences of scales and moves
   *  (broadcast-sequences.ts), not the programme's timetable. */
  constructor(seed: number, sequences?: Sequences) { this.traj = new Trajectories(seed); this.programme = sequences ?? new Programme(seed); this.moves = sequences?.lens() ?? new Moves(); }
  /** #6507: the choice the last beat filmed. */
  private shownKey: string | null = null;
  /** #6510: the choice whose close beat was filmed (a close, or the closing wide), while it stays on screen. */
  private closedKey: string | null = null;
  /** #6510: whether the choice `key` on screen has had its close beat. */
  closedOn(key: string): boolean { return this.closedKey === key && this.shownKey === key; }

  /** #6506: the last call's stories (null before the first). */
  private told: Story[] | null = null;
  /** #6506: what Souls are doing together now (broadcast-interest.ts), from the published activities `groupsIn` reads
   *  and the drawn bodies; called at the director's rate, filming or not. No planning, no rays. In the past (#5365) the
   *  published activities are the present's: no story from them, only what is drawn. */
  stories(entities: Record<string, Entity | undefined>, tick: number, dt: number, speaking: ReadonlyMap<string, { at: number }>, now: number, past = false): Story[] {
    const w = this.follow.world, g = groupsIn(w, entities, [], tick, dt, null, past);
    this.told = stories({ activities: g.activities ?? [], bodies: g.bodies, speaking, now, before: this.told });
    // #6510: a Soul and a thing (tier 2), a thing alone (tier 4), from what the world says changed; none in the past
    const since = this.changed; this.changed = w.facts.version;
    // (the events load on the first call, with `?director=stories`: they are in a chunk of their own)
    if (!this.events && !this.loading) this.loading = import('./broadcast-events.ts').then((m) => { this.events = new m.Events(); }, () => {});
    if (past || since === null || !this.events) return this.tellAll = this.told;
    const bodies: EventBody[] = g.bodies.map((b) => {
      const node = nodeFor(w, b.id), r = node ? w.facts.of(node)?.reserved ?? null : null, act = entities[b.id]?.activity;
      return { id: b.id, p: b.p, walking: typeof act === 'string' && WALKING.test(act), reserved: r ? { id: r.id, p: r.pose?.p ?? null } : null };
    });
    return this.tellAll = [...this.told, ...this.events.update({ changes: w.facts.changesSince(since), bodies, now })];
  }
  /** #6510: the eventful Souls, and the facts' version at the last call (null before the first: what is there then is
   *  no change). */
  private events: Events | null = null;
  private loading: Promise<void> | null = null;
  private changed: number | null = null;
  /** Every story of the last call, of each tier. */
  private tellAll: Story[] | null = null;

  /** Broadcast shows something else: the planner lets go, and the next choice starts with no beat to finish. */
  leave(): void {
    if (this.away) return;
    this.away = true; this.follow.release(); this.programme.reset(); this.stuckSince = null; this.beat = null;
    this.moves.reset(); this.planned = this.moved = null; this.cueLead = null; this.shownKey = null; this.rounded = false; this.traj.reset();
  }

  /** #6577: the move round the story showed its first frame (its beat runs from now); or there is none clear (the
   *  establish is the planner's wide, from the next frame). */
  begun(now: number): void { if ('begun' in this.programme) this.programme.begun(now); }
  refuse(): void { if ('refuse' in this.programme) this.programme.refuse(); }
  /** #7980: the shot on screen, seen from `eye`, is covered near the lens (broadcast-empty.ts `cover`): its place, and the
   *  planner's own place for it, are given up; the planner films the same subject from another. */
  screened(eye: Vec3): void { if (this.away) return; this.follow.screened(eye); if (this.planned) this.follow.screened(this.planned.eye); }
  /** #7991: the places a shot of a subject was left from for a reason about the camera's place (broadcast-empty.ts
   *  `cover`, `near`, `hidden`, `wall`), each until its time (wall seconds). They outlive a leave: the next time the
   *  subject is chosen the planner films it from another place, or rejects it and the director takes another. */
  private screens: { subject: string; eye: Vec3; until: number }[] = [];
  screen(subject: string, eye: Vec3, until: number): void { this.screens.push({ subject, eye: [eye[0], eye[1], eye[2]], until }); if (this.screens.length > 32) this.screens.shift(); }

  /** Whether the planner filmed the last frame (false after `leave`). */
  get filming(): boolean { return !this.away; }

  /** This frame's shot of `choice` from the camera at `eye`/`look`; 'reject' when the planner cannot film it; null
   *  when the planner does not film it this frame (its lead is not drawn, or its kind goes the old way). `lastCutAt`:
   *  Broadcast's one cut clock, the last cut on screen whatever path made it (wall seconds). `speaking`: the bodies
   *  speaking now, and when each line began (#5765: a Soul who starts is pushed in on; #6509: the close goes to the
   *  newest line). `prior`: the last two shots on screen. `mine` (#6508): the viewer's own Souls. `story`: the key of
   *  the story the choice films (#6506), when it has one: a story no longer told is over. */
  shot(choice: ProgrammeChoice, f: PlanFrame, eye: Vec3, look: Vec3, now: number, lastCutAt: number, route: StageRoute, speaking: ReadonlyMap<string, number> = new Map(),
    prior: readonly { move: string; scale: string | null }[] = [], mine?: ReadonlySet<string>, story?: string): StageShot | StageRound | 'reject' | null {
    // #5765: the planner is handed its own last view, not the one a pan or zoom made of it (#6577: nor the one a move
    // round a story made)
    if (this.planned && this.moved && ((same(eye, this.moved.eye) && same(look, this.moved.look)) || this.rounded)) { eye = this.planned.eye; look = this.planned.look; }
    if (this.away) { this.follow.release(); this.programme.reset(); this.away = false; }
    this.screens = this.screens.filter((x) => x.until > now);
    this.follow.avoiding(this.screens.filter((x) => x.subject === choice.focus).map((x) => x.eye));
    // every cut on screen counts in the planner's own limiter too (a start after a change of lead is not counted there)
    if (lastCutAt > this.noted) { this.noted = lastCutAt; this.follow.noteCut(now - lastCutAt); }
    // (#6577: asked again in the same frame, after a move round a story was refused: the frame is not played twice)
    const again = now === this.frameAt; this.frameAt = now;
    const focus = f.entities[choice.focus];
    if (!again) {
      this.follow.advance(f);
      this.t += f.step;
      this.groups = this.finder.update(this.t, f.step, groupsIn(this.follow.world, f.entities, f.chunks, f.tick, f.dt, focus?.p ?? null, f.past));
    }
    const g = [choice.focus, ...choice.members].map((id) => this.finder.of(id)).find((x) => !!x) ?? null;
    const group = g ? { id: g.id, age: this.t - g.since, cast: g.cast, members: g.members.map((m) => m.id) } : null;
    const pose = this.follow.pose;
    this.stuckSince = pose?.reason === 'stuck' ? this.stuckSince ?? now : null;
    const drawn = (id: string) => !!f.entities[id] || this.groups.some((x) => x.id === id);
    // #5708: the groups of three or more Souls, filmed whole now and then whatever the choice
    const big = this.groups.filter((x) => x.members.length >= 3).map((x) => ({ id: x.id, age: this.t - x.since, cast: x.cast, members: x.members.map((m) => m.id) }));
    // #6509: what the sequences read of the Souls (none for the programme)
    const seq = 'facts' in this.programme ? this.programme : null;
    const talk = seq?.facts(f.entities, group, group ? this.groups.find((x) => x.id === group.id)?.scene.at ?? null : null, choice.focus, now, speaking, prior, mine,
      !!story && this.tellAll !== null && !this.tellAll.some((s) => s.key === story));
    const b = this.programme.next(now, choice, group, lastCutAt, this.stuckSince === null ? 0 : now - this.stuckSince, drawn, big, talk);
    if (!('kind' in b)) { this.leave(); return 'reject'; }
    if (!route(b.kind === 'soul' ? 'soul' : 'scene')) { this.leave(); return null; }
    const scene = b.scene ? this.groups.find((x) => x.id === b.scene) ?? null : null;
    if ('move' in b && b.move === 'round' && scene) {
      // #6577: the tracker films it; the planner is not asked
      this.beat = b; this.shownKey = choice.key; this.rounded = true;
      const ids = scene.members.map((m) => m.id).filter((id) => !!f.entities[id]).sort((x, y) => +(y === choice.focus) - +(x === choice.focus));
      return { round: b as Step, lead: choice.focus, souls: ids };
    }
    this.rounded = false;
    let input: SubjectIn | null;
    if (b.kind === 'scene') {
      if (scene) { this.follow.asScene(); input = { ...scene.input, direct: true, scene: { ...scene.scene, ...(b.wide ? { wide: true } : {}) } }; }
      else input = null;
    } else {
      const own = this.follow.subject({ ...f, id: b.lead });
      input = own ? { ...own, direct: true, ...(b.kind === 'member' && scene ? { scene: scene.scene } : {}) } : null;
    }
    if (!input) { this.leave(); return null; }
    // no jump cuts: when every Soul of the subject is in the picture already, a new lead is cut to only for a clear
    // change of framing (planner.ts `same`)
    // (#5708: a fresh beat, made because the framing was held too long, is a cut to a clearly different one: on its
    // first frame only)
    const souls = input.members.filter((m) => !!f.entities[m.id]);
    const asked = 'scale' in b ? b as Step : null;
    const opens = asked ? seq!.opens(this.beat && 'scale' in this.beat ? this.beat : null, asked, choice, this.shownKey) : freshOpening(this.beat, b, choice, this.shownKey);
    // #6939: a close is filmed from near (the planner's close shot), not from afar with a narrower lens: asked while
    // its beat runs, and chosen afresh on its first frame
    const close = asked?.scale === 'C' && b.kind !== 'scene';
    if (close) input.close = true;
    if ((b.fresh || opens || close) && b !== this.beat) input.fresh = true;
    else if (souls.length && souls.every((m) => inView(eye, look, f.fov, f.aspect, m.p))) input.same = true;
    // #6512: the trajectory asked of the planner (a walker's travelling shot, an arc round a still subject), and its answer
    const lead = input.members[0], doing = lead ? f.entities[lead.id]?.activity : null;
    const ask = this.traj.ask(b, asked, input, this.follow.planner.last, typeof doing === 'string' && WALKING.test(doing), eye, now, prior, this.follow.space);
    if (ask) input.prefer = ask;
    const out = this.follow.plan({ ...f, id: b.lead }, input, eye, look);
    this.traj.answer(this.follow.planner.preferred);
    this.beat = b; this.shownKey = choice.key;
    // (#6510: a close of the sequences, or their closing wide; on the programme, a member filmed closer)
    if ('scale' in b ? b.scale === 'C' || b.why === 'closing' : b.kind === 'member') this.closedKey = choice.key;
    // #5765: the Souls of the shot, and whether its Soul started speaking or acting this frame
    // (#6509: the Soul the scale is measured on first: a scene's focus, as the rundown records it)
    const ids = b.kind === 'scene' ? input.members.map((m) => m.id).sort((x, y) => +(y === choice.focus) - +(x === choice.focus)) : [b.lead];
    const at = ids.map((id) => f.entities[id]?.p).filter((p): p is readonly number[] => !!p);
    const act = f.entities[b.lead]?.activity, acting = typeof act === 'string' && !PLAIN.test(act), talking = speaking.has(b.lead);
    const cue = b.kind !== 'scene' && this.cueLead === b.lead && ((acting && !this.wasActing) || (talking && !this.wasSpeaking));
    this.cueLead = b.kind === 'scene' ? null : b.lead; this.wasActing = acting; this.wasSpeaking = talking;
    const m = this.moves.apply({ t: now, pose: out, aspect: f.aspect, beat: b, kind: b.kind, wide: b.wide, souls: at, cue, want: want(prior), ...(asked ? { ask: { scale: asked.scale, move: asked.move === 'round' ? 'pull-out' : asked.move } } : {}) });
    this.planned = out;
    // (#6939: an asked scale holds its lens and look after its move ends: without one the page fell back to the
    // planner's own lens, and no close measured C)
    this.moved = m.move || asked ? { ...out, eye: m.eye, look: m.look, fov: m.fov } : out;
    // #6883: the Souls the shot films (a scene: its group's members, the choice's focus first), for the rundown
    const shows = b.kind === 'scene' ? ids.filter((id) => !!f.entities[id]).sort((x, y) => +(y === choice.focus) - +(x === choice.focus)) : [b.lead];
    return { pose: this.moved, beat: b, lead: b.kind === 'scene' ? choice.focus : b.lead, move: m.move ?? this.traj.took, souls: shows, ...(asked ? { scale: asked.scale } : {}) };
  }
}

const same = (a: readonly number[], b: readonly number[]) => a[0] === b[0] && a[1] === b[1] && a[2] === b[2];

/** #6509: the sequences' programme (unless `?shots=timetable`), loaded apart: the camera chunk stays as it was. */
export const sequences = async (seed: number): Promise<Sequences> => new (await import('./broadcast-sequences.ts')).Sequences(seed);
