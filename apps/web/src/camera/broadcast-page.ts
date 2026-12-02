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
import { NewFollow, groupsIn, type PlanFrame } from './follow-page.ts';
import { inView, Programme, type Beat, type ProgrammeChoice } from './broadcast-programme.ts';

export type StageShot = { pose: Pose; beat: Beat; lead: string };
/** Which kinds of beat the planner films (WorldBroadcast's ROUTE): a Soul's (`soul`) and a scene's (`scene`, its
 *  member beats too). A kind sent back films on the old path. */
export type StageRoute = (kind: 'soul' | 'scene') => boolean;

export class BroadcastStage {
  readonly follow = new NewFollow();
  private readonly finder = new GroupFinder();
  private readonly programme: Programme;
  /** The finder's steady clock (seconds of frames shown), and the groups of the last update. */
  private t = 0; private groups: Group[] = [];
  /** The last cut of Broadcast's one clock already told to the planner (wall seconds), and since when the planner has
   *  been stuck (null: not stuck). */
  private noted = -Infinity; private stuckSince: number | null = null;
  /** Off the planner (a town view, a ride, the old path, nothing): the next shot starts afresh. */
  private away = true;
  /** The beat on screen, for the cut log. */
  beat: Beat | null = null;

  constructor(seed: number) { this.programme = new Programme(seed); }

  /** Broadcast shows something else: the planner lets go, and the next choice starts with no beat to finish. */
  leave(): void {
    if (this.away) return;
    this.away = true; this.follow.release(); this.programme.reset(); this.stuckSince = null; this.beat = null;
  }

  /** Whether the planner filmed the last frame (false after `leave`). */
  get filming(): boolean { return !this.away; }

  /** This frame's shot of `choice` from the camera at `eye`/`look`; 'reject' when the planner cannot film it; null
   *  when the planner does not film it this frame (its lead is not drawn, or its kind goes the old way). `lastCutAt`:
   *  Broadcast's one cut clock, the last cut on screen whatever path made it (wall seconds). */
  shot(choice: ProgrammeChoice, f: PlanFrame, eye: Vec3, look: Vec3, now: number, lastCutAt: number, route: StageRoute): StageShot | 'reject' | null {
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
    const b = this.programme.next(now, choice, group, lastCutAt, this.stuckSince === null ? 0 : now - this.stuckSince, drawn, big);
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
    if (b.fresh && b !== this.beat) input.fresh = true;
    else if (souls.length && souls.every((m) => inView(eye, look, f.fov, f.aspect, m.p))) input.same = true;
    const out = this.follow.plan({ ...f, id: b.lead }, input, eye, look);
    this.beat = b;
    return { pose: out, beat: b, lead: b.kind === 'scene' ? choice.focus : b.lead };
  }
}
