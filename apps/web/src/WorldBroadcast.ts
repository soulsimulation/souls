import * as THREE from 'three';
import {WorldRenderedVisibility} from './WorldRenderedVisibility.ts';
import { arrivalOver } from './arrival-marks.ts';
import { Director } from '../../../mars/viewer/cinematography/director.ts';
import type { Observation } from '../../../mars/viewer/cinematography/types.ts';
import type { SampledEntity } from '../../../mars/viewer/engine/take/replay.ts';
import type { Entity } from '../../../mars/viewer/engine/world/types.ts';
import type { SpatialScene } from '../../../mars/viewer/engine/spatial/types.ts';
import { floaterBody } from '../../../mars/viewer/engine/bodies/body.ts';
import type { CameraPose, SubjectPose } from '../../../mars/viewer/engine/camera/shots.ts';
import { WorldDirector, MIN_CUT, placeOf, type DirectorChoice, type Landmark } from './WorldDirector.ts';
import { WORLD_PLACE_VIEWS, REGION_PLACE_VIEWS } from './WorldPlaces.ts';
import { WorldTour, type TourView } from './WorldTour.ts';
import { speakingNow } from './dialogue-speaking.ts';
import { BALLOON } from './WorldBalloonRide.ts';
import { liftHorizon } from './broadcast-horizon.ts';
import { Tracker, tracked } from './broadcast-tracking.ts';
import { newBroadcast, storiesFirst } from './camera/stream-tap.ts';
import type { BroadcastStage } from './camera/broadcast-page.ts';
import { retryImport } from './retry-import.ts';
import type { ChunkLike } from './camera/follow-page.ts';
import type { Vec3 } from './camera/planner/subject.ts';

/** C21 (#5361, `?broadcast=new`): which kinds of choice the new planner films; `old` sends a kind back to the old
 *  path in one line. Rides and town views stay on their own shots (the owner likes them). */
const ROUTE = { soul: 'new', scene: 'new', ride: 'old', view: 'old' } as const;
/** The lens the planner composes Broadcast's shots for (the page's own, LiveWorld's logicalFov). */
const PLANNER_FOV = 45;
/** What the camera log is told of a planner shot (camera/log.ts `mark`). */
export type PlannedMark = { shot: string; reason: string; high: boolean; cut: boolean };

export type WorldCameraMode = 'broadcast' | 'manual' | 'follow';
export type CarrierPose = { p: readonly number[]; yaw: number };
/** A body standing in a carrier's basket (within its footprint, at its floor) rides it. */
export function ridingCarrier(p: readonly number[], carriers: readonly CarrierPose[]): CarrierPose | null {
  const { length, width, height } = BALLOON.basket, reach = Math.hypot(length, width) / 2 + .15;
  for (const c of carriers) if (Math.hypot(p[0] - c.p[0], p[2] - c.p[2]) <= reach && p[1] > c.p[1] - .4 && p[1] < c.p[1] + height) return c;
  return null;
}
/** The carrier's visual envelope for sizing a shot: basket corners and the lower envelope (its 3.8 m ring, 7.2 m up). */
export function carrierFraming(c: CarrierPose): [number, number, number][] {
  const { basket: { length, width, height } } = BALLOON, [x, y, z] = c.p, cs = Math.cos(c.yaw), sn = Math.sin(c.yaw), belly = 7.2, radius = 3.8;
  const at = (f: number, r: number, h: number): [number, number, number] => [x + f * cs - r * sn, y + h, z + f * sn + r * cs];
  const out: [number, number, number][] = [];
  for (const [f, r] of [[1, 1], [1, -1], [-1, 1], [-1, -1]] as const) out.push(at(f * length / 2, r * width / 2, 0), at(f * length / 2, r * width / 2, height));
  for (const [f, r] of [[1, 0], [-1, 0], [0, 1], [0, -1]] as const) out.push(at(f * radius, r * radius, belly));
  return out;
}
/** V1 (3.2 walk): a rider's shot. The director framed basket + envelope from its elevated "context" ray, ~19 m above the
 * basket at dpr 2, so the envelope hid the rider; and once the envelope blocked its own pose it stopped tracking and the
 * balloon drifted out of a frozen frame. A ridden carrier gets its own side-on shot instead: the eye a little above the
 * basket floor (under the envelope mouth), RIDER_DISTANCE out, looking at the basket and lower envelope. It holds for
 * any carrier (Eden 2026's native ride and god balloons alike) because it uses only the carrier's pose. */
export const RIDER_EYE_MAX = 4, RIDER_EYE = 3.6, RIDER_DISTANCE = 14, RIDER_AIM = 3;
export function riderPose(c: CarrierPose, azimuth: number): CameraPose {
  const [x, y, z] = c.p;
  return { position: [x + Math.cos(azimuth) * RIDER_DISTANCE, y + RIDER_EYE, z + Math.sin(azimuth) * RIDER_DISTANCE], target: [x, y + RIDER_AIM, z], fov: 45 };
}
/** The side of the basket: perpendicular to the carrier's heading, then the other side, then the diagonals and ends. */
export const riderAzimuths = (yaw: number) => [.5, -.5, .25, -.25, .75, -.75, 0, 1].map(k => yaw + k * Math.PI);
/** The ride shot drifts slowly round the basket (radians per second) so a long ride is not a still. */
const RIDER_DRIFT = .03;
/** Rendered rays a frame may spend on a pending shot decision (beyond the
 * held shot's own tracking); one search step may finish past it. */
const DECISION_RAYS = 100;

/** VF1: Broadcast's opening and "nothing is happening" views: authored establishing views of Eden's town
 * (water-dominated views such as the lake and pier are left out). The first is the opening shot. */
const EDEN_LANDMARKS: readonly Landmark[] = (['commons', 'homes', 'market', 'bandstand', 'library', 'courtyard', 'farm', 'amphitheatre', 'domequarter', 'rooftops', 'kiosks', 'teahouse'] as const)
  .map(id => ({ id, label: WORLD_PLACE_VIEWS[id].label, p: WORLD_PLACE_VIEWS[id].p, target: WORLD_PLACE_VIEWS[id].target }));
/** VF5: the idle tour's views: Eden's town places (not the interior previews) and every Regions district. */
const TOUR_VIEWS: readonly TourView[] = [
  ...Object.entries(WORLD_PLACE_VIEWS).filter(([id]) => !['libraryroom', 'homecourtyard', 'roofseating', 'presentation', 'classroom'].includes(id)).map(([id, v]) => ({ id, label: v.label, p: v.p, target: v.target })),
  ...Object.entries(REGION_PLACE_VIEWS).map(([id, v]) => ({ id, label: v.label, p: v.p, target: v.target })),
];
/** 0.135: the scene a world drawn from its stream gives the director when it has no old scene (every world made on the new
 *  engine): the open ground's rectangle at ground level, with no solids of its own. What blocks or hides a shot there is
 *  the drawn scenery (the terrain, buildings and things the entity layer draws: WorldRenderedVisibility). The same
 *  object for the same rectangle, so the director sees one scene, not a new one each frame. */
let openGround: { key: string; scene: SpatialScene } | null = null;
export function openGroundScene(extent: readonly [number, number, number, number] | null): SpatialScene | null {
  if (!extent || !(extent[0] < extent[2] && extent[1] < extent[3])) return null;
  const key = extent.join(',');
  if (openGround?.key !== key) openGround = { key, scene: { bounds: [extent[0], extent[1], extent[2], extent[3]], levels: [{ id: 0, y: 0, label: 'ground' }], surfaces: [], obstacles: [], links: [] } };
  return openGround.scene;
}
/** A subject drawn smaller than this fraction of the frame height is "lost in the scenery". */
const MIN_SUBJECT_FRACTION = .045;
const EMPTY_SECONDS = 1.5;
/** DIRECTOR2: what took the director off its rhythm (resets, solver rejections), for the cut logger; last 50. */
/** DIRECTOR2: a speck framing is left after EMPTY_SECONDS, but not before the shot has had MIN_CUT on screen (leaving a
 *  shot cut to 2 s ago made a cut pair under MIN_CUT); until then the camera stays on it. */
export const leaveSpeck = (smallFor: number, shotAge: number) => smallFor >= EMPTY_SECONDS && shotAge >= MIN_CUT;
const broadcastLog = (ev: string, key: string) => { const l = ((globalThis as unknown as { __soulsBroadcastLog?: { t: number; ev: string; key: string }[] }).__soulsBroadcastLog ??= []); l.push({ t: Date.now() / 1000, ev, key }); if (l.length > 50) l.shift(); };
const projector = new THREE.PerspectiveCamera(), projected = new THREE.Vector3();
/** How much of the frame height a standing body at `p` fills from `pose` (0 when behind or outside the frame). */
export function subjectFraction(pose: CameraPose, aspect: number, p: readonly number[], height: number): number {
  projector.fov = pose.fov; projector.aspect = aspect; projector.near = .1; projector.far = 2000; projector.updateProjectionMatrix();
  projector.position.fromArray(pose.position as number[]); projector.lookAt(pose.target[0], pose.target[1], pose.target[2]); projector.updateMatrixWorld();
  const feet = projected.set(p[0], p[1], p[2]).project(projector).clone(), head = projected.set(p[0], p[1] + height, p[2]).project(projector);
  if (feet.z > 1 || head.z > 1 || Math.abs(head.x) > 1 || Math.abs(feet.x) > 1 || Math.min(head.y, feet.y) > 1 || Math.max(head.y, feet.y) < -1) return 0;
  return Math.abs(head.y - feet.y) / 2;
}

/** #6505: Broadcast's rundown, `window.__soulsRundown`: one record per framing, the last RUNDOWN_KEEP, always kept (a few
 *  numbers a shot) for the camera reel's yardstick (tools/camera-reel/score.mjs `scoreRundown`). Times are wall seconds
 *  (`Date.now() / 1000`); a record closes when the next opens, so records cover the time Broadcast films with no gap.
 *  `cut`: the record began with a cut. `souls`: the page's ids of the bodies the shot is of, its subject first (empty for
 *  a town view). `scale` is measured once, SCALE_AFTER s after the record opens (or when it closes, if sooner): `A` a
 *  town view or a camera AERIAL_ABOVE m or more over the subject, else by the subject's share of the frame height, `W`
 *  under 25%, `M` 25 to 60%, `C` above. `tier` and `why` (#6506) come from the choice when it has them (1: Souls
 *  together). `mine` (#6508): the choice filmed has a Soul of the viewer's among its members (for the tests and the reel
 *  only; nothing about the viewer leaves the page). */
export type RundownScale = 'A' | 'W' | 'M' | 'C';
export type RundownRecord = { t0: number; t1: number; cut: boolean; key: string; tier: number | null; why: string; souls: string[]; things: string[];
  scale: RundownScale | null; move: string; mine?: boolean; eye0: number[]; look0: number[]; eye1: number[]; look1: number[] };
/** The framing on screen: which path filmed it (a change of path is a cut), its identity, and what the record keeps. */
export type Framing = { path: 'planner' | 'view' | 'ride' | 'track' | 'old'; id: string; cut: boolean; key: string; why: string; souls: readonly string[]; move: string; tier?: number | null; mine?: boolean };
export const RUNDOWN_KEEP = 400, SCALE_AFTER = 2, AERIAL_ABOVE = 25;
/** A shot's scale from its pose and its first subject (`subject` null: a town view, or a subject not in the frame data). */
export function shotScale(pose: CameraPose, aspect: number, subject: { p: readonly number[]; height: number } | null): RundownScale {
  if (!subject || pose.position[1] - subject.p[1] >= AERIAL_ABOVE) return 'A';
  const f = subjectFraction(pose, aspect, subject.p, subject.height);
  return f < .25 ? 'W' : f <= .6 ? 'M' : 'C';
}
const at2 = (v: readonly number[]) => v.map(x => Math.round(x * 100) / 100);
/** Keeps the rundown: a framing whose identity holds (and that the path does not cut) extends the open record; anything
 *  else closes it and opens the next. Old-path and ride framings cut whenever they change; the planner, the tracker and
 *  the town views say whether they cut. */
export class Rundown {
  constructor(readonly list: RundownRecord[]) {}
  private open: { path: Framing['path']; id: string; pose: CameraPose; framing: Framing } | null = null;
  /** The framing of the open record (a held shot extends it). */
  get current(): Framing | null { return this.open ? { ...this.open.framing, cut: false } : null; }
  /** Extends or opens a record; the record it closed (#6507: the director's memory is filled from it), or null. */
  note(f: Framing, pose: CameraPose, now: number, scale: (pose: CameraPose, soul: string | null) => RundownScale): RundownRecord | null {
    const r = this.list.at(-1), o = this.open;
    if (r && o && o.id === f.id && o.path === f.path && !f.cut) {
      r.t1 = now; r.eye1 = at2(pose.position); r.look1 = at2(pose.target); o.pose = pose;
      if (r.scale === null && now - r.t0 >= SCALE_AFTER) r.scale = scale(pose, r.souls[0] ?? null);
      return null;
    }
    if (r && o) { r.t1 = now; if (r.scale === null) r.scale = scale(o.pose, r.souls[0] ?? null); }
    const cut = !o || f.cut || o.path !== f.path || f.path === 'ride' || f.path === 'old';
    this.list.push({ t0: now, t1: now, cut, key: f.key, tier: f.tier ?? null, why: f.why, souls: [...f.souls], things: [], scale: null, move: f.move, ...(f.mine ? { mine: true } : {}),
      eye0: at2(pose.position), look0: at2(pose.target), eye1: at2(pose.position), look1: at2(pose.target) });
    if (this.list.length > RUNDOWN_KEEP) this.list.shift();
    this.open = { path: f.path, id: f.id, pose, framing: f };
    return r && o ? r : null;
  }
}
const rundownList = () => ((globalThis as unknown as { __soulsRundown?: RundownRecord[] }).__soulsRundown ??= []);
/** The camera's cost per frame is kept for this many frames; with `?camera-log=1` (the reel) a five-minute take whole. */
const costKeep = () => typeof location !== 'undefined' && new URLSearchParams(location.search).get('camera-log') === '1' ? 20_000 : 600;

/** A presentation-only camera over the same public take frame the viewer draws.
 * Recorded activities nominate shots; selection/private intention never does.
 * It uses the existing safety/readability director, rather than a second mover. */
export class WorldBroadcast {
  constructor() {
    broadcastLog('mount', '');
    this.rundown = new Rundown(rundownList());
    // C21: under the flag the planner films Souls and scenes (its own lazy chunk); until it loads, the old path does
    if (newBroadcast()) {
      const seed = Date.now();
      this.picker = new WorldDirector(seed, { cast: true, stories: this.storiesFirst });
      void retryImport('Broadcast camera',()=>import('./camera/broadcast-page.ts')).then(m => { this.stage = new m.BroadcastStage(seed); }).catch(() => {});
    }
  }
  /** C21: Broadcast's planner, under the flag once its chunk has loaded; and the Soul it films this frame. */
  private stage: BroadcastStage | null = null;
  private staged: string | null = null;
  /** #6505: the rundown, and the framing this frame's shot is (set where `direct` returns a shot). */
  private rundown: Rundown;
  private framing: Framing | null = null;
  private readonly costKeep = costKeep();
  /** #6506: `?director=stories` (off by default): the director's stories and its tier-1 floor. */
  private readonly storiesFirst = storiesFirst();
  /** #5765: the bodies speaking at the last pick (the stage pushes in on a Soul who starts). */
  private speaking: ReadonlySet<string> = new Set();
  /** #6508: the bodies of the viewer's own Souls drawn at the last pick (empty: the plain programme). */
  private mine: ReadonlySet<string> = new Set();
  private rendered=new WorldRenderedVisibility();
  // Rendered occluders also bound indoor framing: clearance around the camera
  // and the reach of a blocked sightline (see feasibleShots' enclosed pass).
  private director = new Director('clear',Object.assign((pose:CameraPose,ids:readonly string[],subjects:Record<string,SubjectPose>)=>this.rendered.score(pose,ids,subjects),
    {clear:(p:readonly number[],radius:number)=>this.rendered.clear(p,radius),
     seen:(pose:CameraPose,ids:readonly string[],subjects:Record<string,SubjectPose>)=>this.rendered.seen(pose,ids,subjects),
     around:(p:readonly number[],far:number,walls?:number)=>this.rendered.around(p,far,walls),reach:(a:readonly number[],b:readonly number[])=>this.rendered.reach(a,b),
     foreground:(pose:CameraPose,aspect:number)=>this.rendered.foreground(pose,aspect)}));
  private lastTick = -Infinity;
  private lastDecisionWall = -Infinity;
  private signature = '';
  private semanticVersion = 0;
  private picker = new WorldDirector();
  private tour = new WorldTour(TOUR_VIEWS);
  private choice: DirectorChoice | null = null;
  private lastPick = -Infinity;
  private emptySince: number | null = null;
  private cutAt = -Infinity;
  private ride: { azimuth: number; checked: number } | null = null;
  /** C21: the planner's beat last frame, for the cut log. */
  private lastBeat: { kind: string; lead: string; wide: boolean } | null = null;
  /** C21 fix round (under the flag only): the one cut clock, the wall second of the last cut on screen whatever path
   *  made it (the planner's own, a change of choice on the old path, a switch between the planner and the old path);
   *  the director, the programme and the planner's limiter all keep their spacing from it. And whether the last frame
   *  was the planner's (null before any), and the choice it showed. */
  private cutClock = -Infinity;
  private wasPlanned: boolean | null = null;
  private shownKey: string | null = null;
  /** #2202 (B2): moving tracking shots on gatherings and activity (broadcast-tracking.ts). */
  private tracker = new Tracker();
  private trackPrepared = -Infinity;
  /** The pose last put on screen (before the horizon lift), held while a tracking shot is planned. */
  private shown: CameraPose | null = null;
  /** P7f: the view the arrival camera already shows (arrival-shot.ts: the phone's poster, LiveWorld's first frames), or null.
   *  The first tour shot is then that view's opening push from k = 0 (WorldTour.openingMove), even when the arrival is
   *  already over (the phone holds the broadcast until its world is filled in), so it starts exactly where the camera is.
   *  Cleared by the first shot of any kind. */
  opening: string | null = null;
  /** Set by the viewer: Soul → entity (for who is speaking) and whether Eden's town views apply. */
  hints?: () => { soulEntity(soulId: string): string | null; eden: boolean; daylight?: number | null;
    /** R4-LIVE: a god world's own establishing views (its named buildings, plazas, landmarks); Eden's when `eden`. */
    views?: readonly TourView[];
    /** V1: where the world's ride carriers are this frame (basket floor centre and yaw): Eden's balloon, a god's balloons. */
    carriers?: readonly CarrierPose[];
    /** C21: the page's chunks, for the planner's forecast of where bodies are going. */
    chunks?: readonly ChunkLike[];
    /** #6508: the bodies of the viewer's own Souls in this world (none: the plain programme). */
    mine?: () => readonly string[] };
  private godViews: { key: string; tour: WorldTour; views: readonly TourView[]; landmarks: readonly Landmark[] } | null = null;
  /** The establishing views of this world: Eden's town, a god world's own landmarks, or none. */
  private viewsOf(hints: ReturnType<NonNullable<WorldBroadcast['hints']>> | undefined): { tour: WorldTour; views: readonly TourView[]; landmarks: readonly Landmark[] } | null {
    if (!hints) return null;
    if (hints.eden) return { tour: this.tour, views: TOUR_VIEWS, landmarks: EDEN_LANDMARKS };
    if (!hints.views?.length) return null;
    const key = JSON.stringify(hints.views.map(v => [v.id, v.p, v.target]));
    if (this.godViews?.key !== key) this.godViews = { key, tour: new WorldTour(hints.views), views: hints.views, landmarks: hints.views.map(v => ({ id: v.id, label: v.label, p: v.p, target: v.target })) };
    return this.godViews;
  }

  /** Phone arrival: the opening view was on screen under the lifted card already; the first shot with Souls goes to them
   *  (WorldDirector.openingShown). */
  openingShown() { this.picker.openingShown = true; }

  /** #892: the body the current shot is about (its focus), or null for a landmark or no shot. */
  get subject(): string | null { return this.staged ?? (this.choice?.kind === 'subjects' ? this.choice.focus : null); }

  reset() {
    broadcastLog('reset', this.choice?.key ?? '');
    this.director.reset('live-world');this.rendered.reset();
    this.lastTick = this.lastDecisionWall = -Infinity;
    this.signature = '';
    this.semanticVersion = 0;
    this.stage?.leave(); this.staged = null;
    this.picker.reset(); this.tour.reset(); this.godViews?.tour.reset(); this.choice = null; this.lastPick = -Infinity; this.emptySince = null; this.ride = null; this.tracker.reset(); this.trackPrepared = -Infinity; this.shown = null;
  }

  /** The shot for this frame, its aim lifted toward the horizon (C1, broadcast-horizon.ts). */
  sample(frame: Record<string, SampledEntity>, records: Record<string, Entity>, scene: SpatialScene | null,
    tick: number, dt: number, aspect: number, wallSeconds: number, movementDt: number,renderRoots:readonly THREE.Object3D[]=[] ) {
    const started = performance.now();
    this.staged = null; this.framing = null;
    const shot = this.direct(frame, records, scene, tick, dt, aspect, wallSeconds, movementDt, renderRoots);
    // (`direct` sets the framing; read it back through its declared type, not the null it was cleared to above)
    const framing = this.framing as Framing | null;
    if (framing && this.mine.size && this.choice?.kind === 'subjects' && this.choice.members.some(id => this.mine.has(id))) this.framing = { ...framing, mine: true };
    if (!shot || !('planned' in shot)) this.stage?.leave();
    if (this.stage && shot?.pose) {
      // C21 fix round: one cut clock for every path
      const planned = 'planned' in shot, key = this.choice?.key ?? null;
      const cut = planned ? !!shot.planned?.cut : key !== this.shownKey;
      if (this.wasPlanned !== null && (cut || planned !== this.wasPlanned)) { this.cutClock = wallSeconds; this.picker.noteCut(wallSeconds); }
      this.wasPlanned = planned; this.shownKey = key;
    }
    this.shown = shot?.pose ?? null;
    const closed = shot?.pose && this.framing ? this.rundown.note(this.framing, shot.pose, Date.now() / 1000, (pose, id) => {
      const e = id ? frame[id] : null;
      return shotScale(pose, aspect, e ? { p: e.p, height: e.activity === 'sit' ? 1.35 : 1.75 } : null);
    }) : null;
    // #6507: the director remembers each shot as the rundown closes it (on its own clock: wall seconds)
    if (closed) { const k = wallSeconds - Date.now() / 1000, p = closed.souls[0] ? frame[closed.souls[0]]?.p : undefined;
      this.picker.remember({ key: closed.key, souls: closed.souls, t0: closed.t0 + k, t1: closed.t1 + k, scale: closed.scale, move: closed.move,
        view: closed.key.startsWith('view:') ? closed.key.slice(5) : null, place: p ? placeOf(p) : null, tier: closed.tier, ...(closed.mine ? { mine: true } : {}) }); }
    // #2202: the camera's own cost per frame (ms), last 600 frames (#6505: 20,000 with ?camera-log=1), for the cost
    // budget (docs/design/auto-camera.md §5).
    const cost = ((globalThis as unknown as { __soulsBroadcastCost?: number[] }).__soulsBroadcastCost ??= []); cost.push(performance.now() - started); if (cost.length > this.costKeep) cost.shift();
    // (a planner pose is the planner's own composition: no lift)
    return shot?.pose && !('planned' in shot) ? { ...shot, pose: { ...shot.pose, target: liftHorizon(shot.pose.position, shot.pose.target) } } : shot;
  }
  private direct(frame: Record<string, SampledEntity>, records: Record<string, Entity>, scene: SpatialScene | null,
    tick: number, dt: number, aspect: number, wallSeconds: number, movementDt: number,renderRoots:readonly THREE.Object3D[]=[] ) {
    if (!scene || !Number.isFinite(tick) || !Number.isFinite(dt) || dt <= 0) return null;
    if (tick < this.lastTick) this.reset(); // seek/epoch, never blend old and new scenes
    const people = Object.keys(frame).filter(id => records[id]?.kind === 'human').sort();
    if (!people.length) { // nobody here at all: the town tour (Eden), else nothing to direct
      const hints = this.hints?.(), v = this.viewsOf(hints);this.lastTick = tick;
      return v ? this.tourShot(wallSeconds, hints?.daylight ?? null, v.views.find(x => x.id === this.opening) ?? null, renderRoots, v.tour) : null;
    }
    // VF1: WorldDirector decides what is worth watching and for how long (4x a second; cheap, no rays).
    if (wallSeconds - this.lastPick >= .25 || !this.choice) {
      this.lastPick = wallSeconds;
      // DIRECTOR2: speakingNow.since is on the performance.now() clock; the director's `now` is wall seconds.
      const hints = this.hints?.(), speaking = new Map<string, { thread: string; at: number }>(), perfNow = performance.now();
      if (hints) for (const [soulId, sp] of speakingNow) { const id = hints.soulEntity(soulId); if (id && frame[id]) speaking.set(id, { thread: sp.thread, at: wallSeconds - (perfNow - sp.since) / 1000 }); }
      const before = this.choice?.key;
      const carriers = hints?.carriers ?? [];
      if (this.stage) this.speaking = new Set(speaking.keys());
      // #6506: what Souls are doing together, from the world's published facts (none until the stage has loaded)
      const stories = this.storiesFirst ? this.stage?.stories(frame, tick, dt, speaking, wallSeconds) ?? [] : [];
      this.mine = new Set((hints?.mine?.() ?? []).filter(id => frame[id] && records[id]?.kind === 'human'));
      this.choice = this.picker.choose({ mine: this.mine, bodies: people.map(id => ({ id, p: frame[id].p, activity: frame[id].activity, riding: records[id]?.body?.family !== 'floater' && !!ridingCarrier(frame[id].p, carriers) })), speaking, now: wallSeconds, landmarks: this.viewsOf(hints)?.landmarks ?? [], daylight: hints?.daylight ?? null, stories });
      if (this.choice?.key !== before) { this.cutAt = wallSeconds; const cuts = ((globalThis as unknown as { __soulsBroadcastCuts?: { t: number; key: string; label: string }[] }).__soulsBroadcastCuts ??= []); cuts.push({ t: Date.now() / 1000, key: this.choice?.key ?? '', label: this.choice?.label ?? '' }); if (cuts.length > 400) cuts.shift(); this.emptySince = null; if (this.choice?.kind === 'landmark' || before?.startsWith('landmark:')) this.director.reset('live-world'); }
    }
    const choice = this.choice;
    if (!choice) return null;
    if (choice.kind === 'landmark') { // nothing interesting: the cinematic town tour (now and then where the people are)
      this.lastTick = tick;
      const hints = this.hints?.(), v = this.viewsOf(hints);
      if (!v) { this.choice = null; return null; }
      const prefer = v.views.find(x => x.id === choice.landmark.id) ?? null;
      return this.tourShot(wallSeconds, hints?.daylight ?? null, prefer, renderRoots, v.tour);
    }
    this.opening = null;
    const { focus, phase } = choice, members = choice.members.filter(id => frame[id]);
    const ridden = frame[focus] && records[focus]?.body?.family !== 'floater' ? ridingCarrier(frame[focus].p, this.hints?.().carriers ?? []) : null;
    // (C21 fix round: while the planner films, a Soul getting on a ride is a switch to the old path, a cut: it waits
    // MIN_CUT after the last cut on screen, and the planner films the rider meanwhile)
    if (ridden && !(this.stage?.filming && wallSeconds - this.cutClock < MIN_CUT)) { this.lastTick = tick; this.signature = '';
      this.framing = { path: 'ride', id: choice.key, cut: false, key: choice.key, why: 'ride', tier: choice.tier ?? null, souls: [focus], move: 'drift' };
      return { pose: this.riderShot(ridden, frame[focus].p, wallSeconds, movementDt, renderRoots), shot: `${choice.label}:ride-side` }; }
    this.ride = null;
    if (this.stage) {
      // C21: the planner films the choice (camera/broadcast-page.ts); null falls through to the old path
      const view = this.shown, p = frame[focus]?.p ?? [0, 0, 0];
      const eye: Vec3 = view ? [view.position[0], view.position[1], view.position[2]] : [p[0] + 12, p[1] + 6, p[2] + 12];
      const look: Vec3 = view ? [view.target[0], view.target[1], view.target[2]] : [p[0], p[1] + 1, p[2]];
      const out = this.stage.shot(choice, { id: focus, entities: frame, chunks: this.hints?.().chunks ?? [], tick, dt, step: movementDt, fov: PLANNER_FOV, aspect, roots: renderRoots }, eye, look, wallSeconds, this.cutClock, kind => ROUTE[kind] === 'new', this.speaking, this.rundown.list.slice(-2));
      if (out === 'reject') { broadcastLog('reject', choice.key); this.picker.reject(choice.key, wallSeconds); this.lastPick = -Infinity; }
      else if (out) {
        this.lastTick = tick; this.signature = ''; this.tracker.reset(); this.staged = out.lead;
        const b = out.beat, last = this.lastBeat;
        if (!last || last.lead !== b.lead || last.kind !== b.kind || last.wide !== b.wide) {
          const cuts = ((globalThis as unknown as { __soulsBroadcastCuts?: Record<string, unknown>[] }).__soulsBroadcastCuts ??= []);
          cuts.push({ t: Date.now() / 1000, key: choice.key, label: choice.label, beat: b.kind, lead: b.lead, wide: b.wide, why: b.why }); if (cuts.length > 400) cuts.shift();
        }
        this.lastBeat = b;
        const q = out.pose;
        this.framing = { path: 'planner', id: `${choice.key}|${b.kind}|${b.lead}|${b.wide}`, cut: !!q.cut, key: choice.key, why: choice.why ?? b.why, tier: choice.tier ?? null,
          souls: b.kind === 'scene' || b.wide ? [out.lead, ...members.filter(id => id !== out.lead)] : [out.lead],
          move: out.move ?? (q.shot === 'track' || q.shot === 'lead' || q.shot === 'trail' ? q.shot : 'still') };
        return { pose: { position: [q.eye[0], q.eye[1], q.eye[2]], target: [q.look[0], q.look[1], q.look[2]], fov: q.fov } as CameraPose, shot: `${choice.label}:${b.kind}:${q.shot}${out.move ? '+' + out.move : ''}`, planned: { shot: q.shot, reason: q.reason, high: q.high, cut: q.cut } as PlannedMark };
      }
    }
    this.lastBeat = null;
    const at = members.map(id => frame[id].p), centre = [0, 1, 2].map(i => at.reduce((a, p) => a + p[i], 0) / (at.length || 1));
    const crowd = people.filter(id => Math.hypot(frame[id].p[0] - centre[0], frame[id].p[2] - centre[2]) < 6).length;
    if (members.length && tracked(choice, crowd)) {
      const spread = Math.max(...at.map(p => Math.hypot(p[0] - centre[0], p[2] - centre[2])));
      // The drawn scenery is re-gathered at the decision rate (10 Hz), not every frame; one evaluate per frame.
      if (wallSeconds - this.trackPrepared >= .1 || wallSeconds < this.trackPrepared) { this.rendered.prepare(renderRoots); this.trackPrepared = wallSeconds; }
      const moving = this.rendered.evaluate(() => this.tracker.pose(choice.key, centre, spread, wallSeconds,
        { clear: p => this.rendered.clear(p, .8), reach: (a, b) => this.rendered.reach(a, b) }));
      // While the first move is planned (a few frames), the shot that was on screen holds; then the move cuts in.
      if (moving === 'pending' && this.shown) { this.lastTick = tick; this.signature = ''; this.framing = this.rundownHeld(); return { pose: this.shown, shot: `${choice.label}:track-planning` }; }
      if (moving && moving !== 'pending') { this.lastTick = tick; this.signature = '';
        this.framing = { path: 'track', id: choice.key, cut: moving.cut, key: choice.key, why: choice.why ?? choice.label, tier: choice.tier ?? null, souls: [focus, ...members.filter(id => id !== focus)], move: moving.type };
        return { pose: moving.pose, shot: `${choice.label}:track-${moving.type}` }; }
    } else this.tracker.reset();
    // Conversations prefer the two-shot; everything else uses the readable "clear" program.
    this.director.policy = choice.twoShot ? 'restrained' : 'clear';
    const signature = JSON.stringify([phase, focus, members, aspect]);
    const changed = signature !== this.signature;
    if (changed) { this.semanticVersion++; this.signature = signature; }
    const subjects: Observation['subjects'] = {};
    const carriers = this.hints?.().carriers ?? [];
    let carrier: CarrierPose | null;
    for (const id of people) {
      const e = frame[id], body = records[id].body;
      if (body?.family === 'floater') {
        const b = floaterBody(body), y = e.p[1] + b.hoverHeight;
        subjects[id] = { p: [...e.p], yaw: e.yaw, height: b.hoverHeight + b.radius * 2,
          points: [[e.p[0], y, e.p[2]], [e.p[0], y + b.radius, e.p[2]]] };
      } else if (carrier = ridingCarrier(e.p, carriers)) {
        // V1 (3.2 walk): a rider framed like a pedestrian put the camera ~4 m off and the basket filled the frame.
        // Frame the carrier (basket and envelope) instead; the rider's head and torso stay the visibility probes.
        subjects[id] = { p: [...e.p], yaw: e.yaw, height: 1.75, kind: 'human',
          points: [[e.p[0], e.p[1] + 1.05, e.p[2]], [e.p[0], e.p[1] + 1.65, e.p[2]]],
          framingPoints: carrierFraming(carrier) };
      } else {
        const height = e.activity === 'sit' ? 1.35 : 1.75;
        subjects[id] = { p: [...e.p], yaw: e.yaw, height, kind: 'human',
          points: [[e.p[0], e.p[1] + height * .6, e.p[2]], [e.p[0], e.p[1] + height - .1, e.p[2]]],
          // Frame soles/hair and gesture width; face/torso remain the visibility probes.
          framingPoints: [[e.p[0], e.p[1]-.06, e.p[2]], [e.p[0], e.p[1]+height+.1, e.p[2]],
            [e.p[0]-.35, e.p[1]+height*.5, e.p[2]], [e.p[0]+.35, e.p[1]+height*.5, e.p[2]]] };
      }
    }
    const observation: Observation = {
      schema: 'mars-camera-observation/1', session: 'live-world', tick, time: tick * dt, aspect,
      semanticVersion: this.semanticVersion, geometryVersion: 0, eventCursor: this.semanticVersion,
      subjects, scene, activity: { phase, focus, members, departing: [],
        ...(phase === 'presenting' ? { speaker: focus, presenter: focus } : {}) },
    };
    // A decision is due 10x a second (or at once on a new activity). Its
    // candidate search is spread over display frames (DECISION_RAYS of
    // rendered rays per frame) while the held shot keeps tracking; the
    // choice is re-validated on the frame it is applied (Director.advance).
    const decide = changed || wallSeconds - this.lastDecisionWall >= .1;
    if(decide&&(changed||!this.director.searching))this.rendered.prepare(renderRoots);
    const budget=this.rendered.work+DECISION_RAYS;
    const result = this.rendered.evaluate(()=>this.director.advance(observation, movementDt, decide, changed, ()=>this.rendered.work<budget));
    if (decide) this.lastDecisionWall = wallSeconds;
    this.lastTick = tick;
    // A framing in which the subject is only a speck (a swimmer far out on the lake, a Soul behind a hill) is
    // not a shot: after a moment the director looks elsewhere.
    if (result?.pose && subjects[focus]) {
      const small = subjectFraction(result.pose, aspect, subjects[focus].p, subjects[focus].height ?? 1.75) < MIN_SUBJECT_FRACTION;
      if (!small) this.emptySince = null;
      else if (leaveSpeck(wallSeconds - (this.emptySince ??= wallSeconds), wallSeconds - this.cutAt)) { broadcastLog('reject', choice.key); this.picker.reject(choice.key, wallSeconds); this.lastPick = -Infinity; this.emptySince = null; }
    }
    this.framing = { path: 'old', id: choice.key, cut: false, key: choice.key, why: choice.why ?? choice.label, tier: choice.tier ?? null, souls: [focus, ...members.filter(id => id !== focus)], move: 'still' };
    return result ? { ...result, shot: `${choice.label}:${result.shot ?? ''}` } : result;
  }
  /** #6505: the shot held while a tracking move is planned is the framing already open (no record of its own). */
  private rundownHeld(): Framing | null { return this.rundown.current; }
  /** The ride shot (see riderPose): a clear side is picked on entry and re-checked once a second against the drawn
   * scenery (hills, trees, buildings near a low basket); a blocked side cuts to the next clear one. */
  private riderShot(c: CarrierPose, rider: readonly number[], wallSeconds: number, step: number, renderRoots: readonly THREE.Object3D[]): CameraPose {
    const head = [rider[0], rider[1] + 1.6, rider[2]];
    let prepared = false;
    const clear = (azimuth: number) => { if (!prepared) { this.rendered.prepare(renderRoots); prepared = true; }
      const eye = riderPose(c, azimuth).position, length = Math.hypot(eye[0] - head[0], eye[1] - head[1], eye[2] - head[2]);
      return this.rendered.evaluate(() => this.rendered.clear(eye, .8) && this.rendered.reach(eye, head) >= length - .6); };
    if (!this.ride) this.ride = { azimuth: riderAzimuths(c.yaw).find(clear) ?? riderAzimuths(c.yaw)[0], checked: wallSeconds };
    else {
      this.ride.azimuth += RIDER_DRIFT * Math.max(0, Math.min(.1, step));
      if (wallSeconds - this.ride.checked >= 1) { this.ride.checked = wallSeconds;
        if (!clear(this.ride.azimuth)) this.ride.azimuth = riderAzimuths(this.ride.azimuth - Math.PI / 2).find(clear) ?? this.ride.azimuth; }
    }
    return riderPose(c, this.ride.azimuth);
  }
  /** A tour pose; a new move is checked once against the drawn scenery (clear path, target in sight). */
  private tourShot(wallSeconds: number, daylight: number | null, prefer: TourView | null, renderRoots: readonly THREE.Object3D[], tour: WorldTour = this.tour) {
    let prepared = false;
    const ready = () => { if (!prepared) { this.rendered.prepare(renderRoots); prepared = true; } };
    const opening = this.opening !== null && prefer?.id === this.opening; this.opening = null;
    const pose = tour.pose(wallSeconds, { daylight, prefer, quick: opening || !arrivalOver(),
      clear: p => { ready(); return this.rendered.evaluate(() => this.rendered.clear(p, .8)); },
      sight: (a, b) => { ready(); const length = Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]); return this.rendered.evaluate(() => this.rendered.reach(a, b)) >= Math.min(length * .6, 25); },
      open: p => { ready(); return this.rendered.evaluate(() => this.rendered.reach(p, [p[0], p[1] + 40, p[2]])) >= 39; } });
    this.framing = { path: 'view', id: pose.id, cut: pose.cut, key: 'view:' + pose.id.slice(pose.id.indexOf(':') + 1), why: 'view', souls: [], move: pose.id.slice(0, pose.id.indexOf(':')) };
    return { pose: { position: pose.position, target: pose.target, fov: pose.fov }, shot: 'tour:' + pose.id };
  }
}

/** Same one-second camera response on 30/60/120Hz displays. */
export const followWeight = (seconds: number) => 1 - Math.exp(-6 * Math.max(0, Math.min(.1, seconds)));
