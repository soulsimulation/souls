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
import { NewFollow, groupsIn, type Entity, type PlanFrame } from './follow-page.ts';
import { freshOpening, inView, Programme, type Beat, type ProgrammeChoice } from './broadcast-programme.ts';
import { freshOpening as freshStep, Sequences, SEQUENCES, type Beat as Step, type Scale } from './broadcast-sequences.ts';
import { Moves, want, type MoveKind } from './broadcast-moves.ts';
import { stories, type Story } from './broadcast-interest.ts';

/** `souls` (#6883): the Souls the shot films. `scale` (#6509, `?shots=sequences` only): the scale its beat asked. */
export type StageShot = { pose: Pose; beat: Beat | Step; lead: string; move: MoveKind | null; souls: string[]; scale?: Scale };
/** What a body is drawn doing that is no beat (follow-page.ts `PLAIN`): a change to anything else is a Soul acting. */
const PLAIN = /^(idle|stand|walk|jog|run|turn)/;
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
  private readonly moves = new Moves();
  private planned: Pose | null = null; private moved: Pose | null = null;
  private cueLead: string | null = null; private wasActing = false; private wasSpeaking = false;
  /** #6509: what each Soul of the choice's scene was drawn doing last frame, and since when it acts (seconds). */
  private readonly doing = new Map<string, string>(); private readonly acting = new Map<string, number>();

  /** `sequences` (#6509, `?shots=sequences`): a choice is covered by sequences of scales and moves
   *  (broadcast-sequences.ts), not the programme's timetable. */
  constructor(seed: number, sequences = false) { this.programme = sequences ? new Sequences(seed) : new Programme(seed); }
  /** #6507: the choice the last beat filmed. */
  private shownKey: string | null = null;

  /** #6506: the last call's stories (null before the first). */
  private told: Story[] | null = null;
  /** #6506: what Souls are doing together now (broadcast-interest.ts), from the published activities `groupsIn` reads
   *  and the drawn bodies; called at the director's rate, filming or not. No planning, no rays. */
  stories(entities: Record<string, Entity | undefined>, tick: number, dt: number, speaking: ReadonlyMap<string, { at: number }>, now: number): Story[] {
    const g = groupsIn(this.follow.world, entities, [], tick, dt, null);
    return this.told = stories({ activities: g.activities ?? [], bodies: g.bodies, speaking, now, before: this.told });
  }

  /** Broadcast shows something else: the planner lets go, and the next choice starts with no beat to finish. */
  leave(): void {
    if (this.away) return;
    this.away = true; this.follow.release(); this.programme.reset(); this.stuckSince = null; this.beat = null;
    this.moves.reset(); this.planned = this.moved = null; this.cueLead = null; this.shownKey = null; this.doing.clear(); this.acting.clear();
  }

  /** Whether the planner filmed the last frame (false after `leave`). */
  get filming(): boolean { return !this.away; }

  /** This frame's shot of `choice` from the camera at `eye`/`look`; 'reject' when the planner cannot film it; null
   *  when the planner does not film it this frame (its lead is not drawn, or its kind goes the old way). `lastCutAt`:
   *  Broadcast's one cut clock, the last cut on screen whatever path made it (wall seconds). `speaking`: the bodies
   *  speaking now, and when each line began (#5765: a Soul who starts is pushed in on; #6509: the close goes to the
   *  newest line). `prior`: the last two shots on screen. `mine` (#6508): the viewer's own Souls. `story`: the key of
   *  the story the choice films (#6506), when it has one: a story no longer told is over. */
  shot(choice: ProgrammeChoice, f: PlanFrame, eye: Vec3, look: Vec3, now: number, lastCutAt: number, route: StageRoute, speaking: ReadonlyMap<string, number> = new Map(),
    prior: readonly { move: string; scale: string | null }[] = [], mine?: ReadonlySet<string>, story?: string): StageShot | 'reject' | null {
    // #5765: the planner is handed its own last view, not the one a pan or zoom made of it
    if (this.planned && this.moved && same(eye, this.moved.eye) && same(look, this.moved.look)) { eye = this.planned.eye; look = this.planned.look; }
    if (this.away) { this.follow.release(); this.programme.reset(); this.away = false; }
    // every cut on screen counts in the planner's own limiter too (a start after a change of lead is not counted there)
    if (lastCutAt > this.noted) { this.noted = lastCutAt; this.follow.noteCut(now - lastCutAt); }
    this.follow.advance(f);
    this.t += f.step;
    const focus = f.entities[choice.focus];
    this.groups = this.finder.update(this.t, f.step, groupsIn(this.follow.world, f.entities, f.chunks, f.tick, f.dt, focus?.p ?? null));
    const g = [choice.focus, ...choice.members].map((id) => this.finder.of(id)).find((x) => !!x) ?? null;
    const group = g ? { id: g.id, age: this.t - g.since, cast: g.cast, members: g.members.map((m) => m.id) } : null;
    const pose = this.follow.pose;
    this.stuckSince = pose?.reason === 'stuck' ? this.stuckSince ?? now : null;
    const drawn = (id: string) => !!f.entities[id] || this.groups.some((x) => x.id === id);
    // #5708: the groups of three or more Souls, filmed whole now and then whatever the choice
    const big = this.groups.filter((x) => x.members.length >= 3).map((x) => ({ id: x.id, age: this.t - x.since, cast: x.cast, members: x.members.map((m) => m.id) }));
    // #6509: who acts now (a drawn gesture begun), Souls near the scene not of it, and whether the story is over
    for (const id of group?.members ?? [choice.focus]) {
      const act = f.entities[id]?.activity, was = this.doing.get(id), doing = typeof act === 'string' ? act : '';
      if (doing !== was) { this.doing.set(id, doing); if (doing && !PLAIN.test(doing)) this.acting.set(id, now); else this.acting.delete(id); }
    }
    const onlookers = () => {
      const c = group ? this.groups.find((x) => x.id === group.id)?.scene.at : null;
      if (!c || !group) return [];
      const near: [string, number][] = [];
      for (const [id, e] of Object.entries(f.entities)) {
        if (!e || group.members.includes(id) || !e.activity) continue;
        const d = Math.hypot(e.p[0] - c[0], e.p[2] - c[1]);
        if (d <= SEQUENCES.near) near.push([id, d]);
      }
      return near.sort((x, y) => x[1] - y[1]).map(([id]) => id);
    };
    const ended = !!story && this.told !== null && !this.told.some((s) => s.key === story);
    const talk = { speaking, acting: this.acting, mine, prior, ended, get onlookers() { return onlookers(); } };
    const b = this.programme.next(now, choice, group, lastCutAt, this.stuckSince === null ? 0 : now - this.stuckSince, drawn, big, talk);
    if (!('kind' in b)) { this.leave(); return 'reject'; }
    if (!route(b.kind === 'soul' ? 'soul' : 'scene')) { this.leave(); return null; }
    const scene = b.scene ? this.groups.find((x) => x.id === b.scene) ?? null : null;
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
    const opens = asked ? freshStep(this.beat && 'scale' in this.beat ? this.beat : null, asked, choice, this.shownKey) : freshOpening(this.beat, b, choice, this.shownKey);
    if ((b.fresh || opens) && b !== this.beat) input.fresh = true;
    else if (souls.length && souls.every((m) => inView(eye, look, f.fov, f.aspect, m.p))) input.same = true;
    const out = this.follow.plan({ ...f, id: b.lead }, input, eye, look);
    this.beat = b; this.shownKey = choice.key;
    // #5765: the Souls of the shot, and whether its Soul started speaking or acting this frame
    // (#6509: the Soul the scale is measured on first: a scene's focus, as the rundown records it)
    const ids = b.kind === 'scene' ? input.members.map((m) => m.id).sort((x, y) => +(y === choice.focus) - +(x === choice.focus)) : [b.lead];
    const at = ids.map((id) => f.entities[id]?.p).filter((p): p is readonly number[] => !!p);
    const act = f.entities[b.lead]?.activity, acting = typeof act === 'string' && !PLAIN.test(act), talking = speaking.has(b.lead);
    const cue = b.kind !== 'scene' && this.cueLead === b.lead && ((acting && !this.wasActing) || (talking && !this.wasSpeaking));
    this.cueLead = b.kind === 'scene' ? null : b.lead; this.wasActing = acting; this.wasSpeaking = talking;
    const m = this.moves.apply({ t: now, pose: out, aspect: f.aspect, beat: b, kind: b.kind, wide: b.wide, souls: at, cue, want: want(prior), ...(asked ? { ask: { scale: asked.scale, move: asked.move } } : {}) });
    this.planned = out;
    this.moved = m.move ? { ...out, eye: m.eye, look: m.look, fov: m.fov } : out;
    // #6883: the Souls the shot films (a scene: its group's members, the choice's focus first), for the rundown
    const shows = b.kind === 'scene' ? ids.filter((id) => !!f.entities[id]).sort((x, y) => +(y === choice.focus) - +(x === choice.focus)) : [b.lead];
    return { pose: this.moved, beat: b, lead: b.kind === 'scene' ? choice.focus : b.lead, move: m.move, souls: shows, ...(asked ? { scale: asked.scale } : {}) };
  }
}

const same = (a: readonly number[], b: readonly number[]) => a[0] === b[0] && a[1] === b[1] && a[2] === b[2];
