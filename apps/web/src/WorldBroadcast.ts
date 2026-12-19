import * as THREE from 'three';
import {WorldRenderedVisibility} from './WorldRenderedVisibility.ts';
import { arrivalOver } from './arrival-marks.ts';
import type { SampledEntity } from '../../../mars/viewer/engine/take/replay.ts';
import type { Entity } from '../../../mars/viewer/engine/world/types.ts';
import type { SpatialScene } from '../../../mars/viewer/engine/spatial/types.ts';
import type { CameraPose } from '../../../mars/viewer/engine/camera/shots.ts';
import { WorldDirector, MIN_CUT, placeOf, landmarkPose, type DirectorChoice, type Landmark } from './WorldDirector.ts';
import { WORLD_PLACE_VIEWS, REGION_PLACE_VIEWS } from './WorldPlaces.ts';
import { WorldTour, openingMove, type TourView } from './WorldTour.ts';
import { speakingNow, speaksNow } from './dialogue-speaking.ts';
import { BALLOON } from './WorldBalloonRide.ts';
import { liftHorizon } from './broadcast-horizon.ts';
import { sequencesOn, storiesFirst } from './camera/stream-tap.ts';
import type { BroadcastStage, StageRound } from './camera/broadcast-page.ts';
import { Tracker } from './broadcast-tracking.ts';
import type { Sequences } from './camera/broadcast-sequences.ts';
import { errorText, retryImport } from './retry-import.ts';
import type { ChunkLike } from './camera/follow-page.ts';
import type { Vec3 } from './camera/planner/subject.ts';
import type { Backdrop, FoundView } from './camera/broadcast-views.ts';
import { COVER_AREA, COVER_GRID, EMPTY_GRID, EMPTY, emptyWhy, EmptyWatch, FramePace, bodyPoints, coverShare, type EmptyWhy } from './broadcast-empty.ts';
/** #6511: the found views' module (its own chunk). */
type ViewsModule = typeof import('./camera/broadcast-views.ts');

/** C21 (#5361): which kinds of choice the planner films. Souls and scenes are the planner's (#5366: Broadcast has no
 *  other path for them); rides and town views stay on their own shots (the owner likes them). */
const ROUTE = { soul: 'new', scene: 'new', ride: 'old', view: 'old' } as const;
/** The lens the planner composes Broadcast's shots for (the page's own, LiveWorld's logicalFov). */
const PLANNER_FOV = 45;
/** #6511: how far (m) a found view (an aerial over Souls who walk on) moves before its kept tour is remade. */
const VIEW_MOVED = 15;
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
/** V1 (3.2 walk): a rider's shot. A ridden carrier gets its own side-on shot: the eye a little above the
 * basket floor (under the envelope mouth), RIDER_DISTANCE out, looking at the basket and lower envelope. It holds for
 * any carrier (Eden 2026's native ride and god balloons alike) because it uses only the carrier's pose. */
export const RIDER_EYE_MAX = 4, RIDER_EYE = 3.6, RIDER_DISTANCE = 14, RIDER_AIM = 3;
export function riderPose(c: CarrierPose, azimuth: number): CameraPose {
  const [x, y, z] = c.p;
  return { position: [x + Math.cos(azimuth) * RIDER_DISTANCE, y + RIDER_EYE, z + Math.sin(azimuth) * RIDER_DISTANCE], target: [x, y + RIDER_AIM, z], fov: 45 };
}
/** The side of the basket: perpendicular to the carrier's heading, then the other side, then the diagonals and ends. */
export const riderAzimuths = (yaw: number) => [.5, -.5, .25, -.25, .75, -.75, 0, 1].map(k => yaw + k * Math.PI);
/** #6977: the side a ride shot opens on. Each time the ride is shown again it starts from the next side of
 *  `riderAzimuths` after the one it last opened on (`from`), so coming back to a ride is not the same shot again; the
 *  first clear side from there. `next` is where the following entry starts. */
export function rideEntry(yaw: number, from: number, clear: (azimuth: number) => boolean): { azimuth: number; next: number } {
  const sides = riderAzimuths(yaw), n = sides.length;
  for (let k = 0; k < n; k++) { const i = (from + k) % n; if (clear(sides[i])) return { azimuth: sides[i], next: (i + 1) % n }; }
  return { azimuth: sides[from % n], next: (from + 1) % n };
}
/** The ride shot drifts slowly round the basket (radians per second) so a long ride is not a still. */
const RIDER_DRIFT = .03;
/** #5366: a choice nothing has filmed for this long (the planner's part not loaded, or it answers null) is rejected. */
export const STAGE_WAIT = 3;
/** #6577: how long a move round a story may be planned (the view on screen held meanwhile) before it is refused (s). */
export const ROUND_WAIT = 1;
/** #5366: how long the planner's part waits before its one more try to load. */
const STAGE_RETRY_MS = 5000;
/** The planner's part (camera/broadcast-page.ts, its own lazy chunk); a test hands its own. */
export type StageLoader = { views?: () => Promise<ViewsModule>; load?: () => Promise<{ BroadcastStage: new (seed: number, sequences?: Sequences) => BroadcastStage;
  /** #6509: the sequences only (not `?shots=timetable`). */
  sequences?: (seed: number) => Promise<Sequences> }>; retryMs?: number };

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
/** DIRECTOR2: what took the director off its rhythm (resets, rejections, the planner's part failing), for the cut
 *  logger; last 50. */
const broadcastLog = (ev: string, key: string) => { const l = ((globalThis as unknown as { __soulsBroadcastLog?: { t: number; ev: string; key: string }[] }).__soulsBroadcastLog ??= []); l.push({ t: Date.now() / 1000, ev, key }); if (l.length > 50) l.shift(); };
const projector = new THREE.PerspectiveCamera(), projected = new THREE.Vector3();
/** How much of the frame height a standing body at `p` fills from `pose` (0 when behind or outside the frame). */
/** #7924: whether a point is inside the frame of `pose` (in front of the lens, within its edges). */
export function inFrame(pose: CameraPose, aspect: number, p: readonly number[]): boolean {
  projector.fov = pose.fov; projector.aspect = aspect; projector.near = .1; projector.far = 2000; projector.updateProjectionMatrix();
  projector.position.fromArray(pose.position as number[]); projector.lookAt(pose.target[0], pose.target[1], pose.target[2]); projector.updateMatrixWorld();
  const q = projected.set(p[0], p[1], p[2]).project(projector);
  return q.z < 1 && Math.abs(q.x) <= 1 && Math.abs(q.y) <= 1;
}
/** #7964: the share of the frame's height a body standing at `p`, `height` tall, spans from `pose` when some of it (feet,
 *  middle or head) is inside the frame; 0 when none is, or it is behind the lens. */
export function spanInFrame(pose: CameraPose, aspect: number, p: readonly number[], height: number): number {
  projector.fov = pose.fov; projector.aspect = aspect; projector.near = .1; projector.far = 2000; projector.updateProjectionMatrix();
  projector.position.fromArray(pose.position as number[]); projector.lookAt(pose.target[0], pose.target[1], pose.target[2]); projector.updateMatrixWorld();
  const at = [0, .5, 1].map(k => projected.set(p[0], p[1] + height * k, p[2]).project(projector).clone());
  if (at[0].z > 1 || at[2].z > 1 || !at.some(q => Math.abs(q.x) <= 1 && Math.abs(q.y) <= 1)) return 0;
  return Math.abs(at[2].y - at[0].y) / 2;
}
/** #7924: `?empty=keep`: the shot with nothing to see is measured, not left (a capture's before arm); `?empty=off`: not
 *  measured at all (the check's cost, against the page without it). */
const emptyMode = () => typeof location === 'undefined' ? 'on' : new URLSearchParams(location.search).get('empty') ?? 'on';
/** #7926: how much of the frame's height a standing body at `p` spans from `pose`, cropped or not (0 behind the lens). */
export function heightShare(pose: CameraPose, aspect: number, p: readonly number[], height: number): number {
  projector.fov = pose.fov; projector.aspect = aspect; projector.near = .1; projector.far = 2000; projector.updateProjectionMatrix();
  projector.position.fromArray(pose.position as number[]); projector.lookAt(pose.target[0], pose.target[1], pose.target[2]); projector.updateMatrixWorld();
  const feet = projected.set(p[0], p[1], p[2]).project(projector).clone(), head = projected.set(p[0], p[1] + height, p[2]).project(projector);
  return feet.z > 1 || head.z > 1 ? 0 : Math.abs(head.y - feet.y) / 2;
}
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
 *  together). `ask` (#6509): the scale the programme asked, beside the one measured. `beat` (#7010): the programme's
 *  step that asked the shot (`establish`, `whole`, `medium`, `close`, ...), so wides can be counted by rule. `mine` (#6508): the choice
 *  filmed has a Soul of the viewer's among its members (for the tests and the reel only; nothing about the viewer leaves
 *  the page). */
export type RundownScale = 'A' | 'W' | 'M' | 'C';
export type RundownRecord = { t0: number; t1: number; cut: boolean; key: string; tier: number | null; why: string; souls: string[]; things: string[];
  scale: RundownScale | null; ask?: RundownScale; beat?: string; move: string; mine?: boolean; eye0: number[]; look0: number[]; eye1: number[]; look1: number[] };
/** The framing on screen: which path filmed it (a change of path is a cut), its identity, and what the record keeps. */
export type Framing = { path: 'planner' | 'view' | 'ride' | 'track'; id: string; cut: boolean; key: string; why: string; souls: readonly string[]; move: string; tier?: number | null; mine?: boolean;
  /** #6509: the scale the programme asked (the planner's shots only). */
  ask?: RundownScale;
  /** #7010: the programme's step that asked the shot. */
  beat?: string;
  /** #6577: the scale it is recorded at, not measured (a move round a story: W, or A from AERIAL_ABOVE m up). */
  scale?: RundownScale };
export const RUNDOWN_KEEP = 400, SCALE_AFTER = 2, AERIAL_ABOVE = 25;
/** A shot's scale from its pose and its first subject (`subject` null: a town view, or a subject not in the frame data). */
export function shotScale(pose: CameraPose, aspect: number, subject: { p: readonly number[]; height: number } | null): RundownScale {
  if (!subject || pose.position[1] - subject.p[1] >= AERIAL_ABOVE) return 'A';
  const f = subjectFraction(pose, aspect, subject.p, subject.height);
  return f < .25 ? 'W' : f <= .6 ? 'M' : 'C';
}
const at2 = (v: readonly number[]) => v.map(x => Math.round(x * 100) / 100);
/** Keeps the rundown: a framing whose identity holds (and that the path does not cut) extends the open record; anything
 *  else closes it and opens the next. A ride framing cuts whenever it changes; the planner and the town views say
 *  whether they cut. */
export class Rundown {
  readonly list: RundownRecord[];
  constructor(list: RundownRecord[]) { this.list = list; }
  private open: { path: Framing['path']; id: string; pose: CameraPose; framing: Framing } | null = null;
  /** The framing of the open record (a held shot extends it). */
  get current(): Framing | null { return this.open ? { ...this.open.framing, cut: false } : null; }
  /** Extends or opens a record; the record it closed (#6507: the director's memory is filled from it), or null. */
  note(f: Framing, pose: CameraPose, now: number, scale: (pose: CameraPose, soul: string | null) => RundownScale): RundownRecord | null {
    const r = this.list.at(-1), o = this.open;
    if (r && o && o.id === f.id && o.path === f.path && !f.cut) {
      r.t1 = now; r.eye1 = at2(pose.position); r.look1 = at2(pose.target); o.pose = pose;
      if (r.scale === null && now - r.t0 >= SCALE_AFTER) r.scale = f.scale ?? scale(pose, r.souls[0] ?? null);
      return null;
    }
    if (r && o) { r.t1 = now; if (r.scale === null) r.scale = o.framing.scale ?? scale(o.pose, r.souls[0] ?? null); }
    const cut = !o || f.cut || o.path !== f.path || f.path === 'ride';
    this.list.push({ t0: now, t1: now, cut, key: f.key, tier: f.tier ?? null, why: f.why, souls: [...f.souls], things: [], scale: f.scale ?? null, ...(f.ask ? { ask: f.ask } : {}), ...(f.beat ? { beat: f.beat } : {}), move: f.move, ...(f.mine ? { mine: true } : {}),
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
 * WorldDirector chooses; the planner (camera/broadcast-page.ts) films Souls and scenes; rides and town views have their
 * own shots. Nothing else films. */
export class WorldBroadcast {
  /** `seed`: the director's, the planner's and the town tour's draws (#6515: a take that names Broadcast passes its range's first tick,
   *  so the same take gives the same cuts twice); a page's own Broadcast is seeded by its load time. */
  constructor(loader: StageLoader = {}, seed: number = Date.now()) {
    broadcastLog('mount', '');
    this.rundown = new Rundown(rundownList());
    this.picker = new WorldDirector(seed, { cast: true, stories: this.storiesFirst });
    this.tracker = new Tracker(seed);
    this.tour = new WorldTour(TOUR_VIEWS, seed);  // #8653: it took the clock, so one seed still gave other town views each time
    // C21: the planner is its own lazy chunk; #5366: tried once more after STAGE_RETRY_MS, a second failure reported
    // once, and Broadcast goes on with views and rides
    const load = loader.load ?? (() => import('./camera/broadcast-page.ts'));
    void retryImport('Broadcast camera', () => load().then(async m => new m.BroadcastStage(seed, sequencesOn() && m.sequences ? await m.sequences(seed) : undefined)), loader.retryMs ?? STAGE_RETRY_MS)
      .then(s => { this.stage = s; })
      .catch((e: unknown) => { broadcastLog('stage-failed', errorText(e)); console.warn(`Broadcast: the camera planner did not load (${errorText(e)}); showing views and rides only`); });
    // #6511: the found views (areas where Souls are, the world itself) are their own chunk; until it loads, the named views
    void (loader.views ?? (() => import('./camera/broadcast-views.ts')))().then(m => { this.viewsModule = m; }).catch((e: unknown) => broadcastLog('views-failed', errorText(e)));
  }
  /** #6511: the found views' module once loaded; what was drawn at the last pick (its Souls, scene, roots and clock); and
   *  the found views made from it (remade once a second), with the tour that films them where nothing is named. */
  private viewsModule: ViewsModule | null = null;
  private drawn: { bodies: { p: readonly number[] }[]; scene: SpatialScene; roots: readonly THREE.Object3D[]; now: number } | null = null;
  private found: { at: number; base: string; views: readonly FoundView[]; merged: { tour: WorldTour; views: readonly TourView[]; landmarks: readonly Landmark[] } } | null = null;
  private foundTour: WorldTour | null = null;
  private mapBuilt: { updates: number; things: { p: [number, number, number]; top: number }[] } | null = null;
  /** #6511: a bridge films its one view (the tour would draw its own two times in three). */
  /** #6511: a tour of each view the director chose, kept, so a view shown again opens on another move (the tour never
   *  makes the same move type twice running) from a side drawn again; remade, between shots only, when the view has
   *  moved VIEW_MOVED metres (an aerial follows its Souls). */
  private viewTours = new Map<string, { at: readonly number[]; tour: WorldTour }>();
  /** (the `since` of the view choice on screen: its tour is kept through the shot) */
  private viewOn: number | null = null;
  /** C21: Broadcast's planner once its chunk has loaded; and the Soul it films this frame. */
  private stage: BroadcastStage | null = null;
  private staged: string | null = null;
  /** #6505: the rundown, and the framing this frame's shot is (set where `direct` returns a shot). */
  private rundown: Rundown;
  private framing: Framing | null = null;
  private readonly costKeep = costKeep();
  /** #6506: `?director=stories` (off by default): the director's stories and its tier-1 floor. */
  private readonly storiesFirst = storiesFirst();
  /** #5765: the bodies speaking at the last pick (the stage pushes in on a Soul who starts). */
  private speaking: ReadonlyMap<string, number> = new Map();
  /** #6508: the bodies of the viewer's own Souls drawn at the last pick (empty: the plain programme). */
  private mine: ReadonlySet<string> = new Set();
  /** The drawn scenery, for the ride shot's and the town views' checks. */
  private rendered=new WorldRenderedVisibility();
  /** #6577: the group tracker, for the establish beat that is a move round a story; the beat it films (and since when,
   *  whether its move has shown), and when the drawn scenery was last gathered for it (10 Hz). */
  private tracker: Tracker;
  private round: { key: string; since: number; begun: boolean } | null = null;
  private trackPrepared = -Infinity;
  private lastTick = -Infinity;
  private picker: WorldDirector;
  private tour: WorldTour;
  private choice: DirectorChoice | null = null;
  private lastPick = -Infinity;
  private ride: { azimuth: number; checked: number } | null = null;
  /** #6977: where the next ride shot starts in `riderAzimuths` (rideEntry). */
  private rideSide = 0;
  /** C21: the planner's beat last frame, for the cut log. */
  private lastBeat: { kind: string; lead: string; wide: boolean } | null = null;
  /** C21 fix round: the one cut clock, the wall second of the last cut on screen whatever made it (the planner's own,
   *  a switch between the planner and a ride or a view); the director, the programme and the planner's limiter all
   *  keep their spacing from it. And whether the last frame was the planner's (null before any), and the choice it
   *  showed. */
  private cutClock = -Infinity;
  private wasPlanned: boolean | null = null;
  /** The epoch's seconds less Broadcast's clock, taken once: the rundown's records are stamped with their frame's time. */
  private epoch: number | null = null;
  private shownKey: string | null = null;
  /** The pose last put on screen, before the horizon lift (the planner starts from it) and as shown (a hold keeps it). */
  private shown: CameraPose | null = null;
  private onScreen: CameraPose | null = null;
  /** #5366: since when nothing has filmed this choice (the planner not loaded, or answering null), wall seconds. */
  private blank: { key: string; since: number } | null = null;
  /** #7069: the choice the stage (or STAGE_WAIT) refused: held on screen, not filmed again, until the director leaves it
   *  (at once when nothing was cut on screen for it, else MIN_CUT after that cut). */
  private refused: string | null = null;
  /** #7926: when the lead's share of the frame was last measured (wall seconds). */
  private sharedAt = -Infinity;
  /** #7924: how long the shot on screen has had nothing to see (broadcast-empty.ts). */
  private readonly empty = new EmptyWatch();
  private emptyPrepared = -Infinity; private emptyRoots = 0;
  /** #7964: the Souls drawn this frame (their page ids), for whether any is in view. */
  private people: readonly string[] = [];
  /** #7924: the page's frame times: the check runs only while it keeps time. */
  private readonly pace = new FramePace();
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
    /** #5365: the page plays the past: the planner films what is drawn, without the present's facts. */
    past?: boolean;
    /** #6508: the bodies of the viewer's own Souls in this world (none: the plain programme). */
    mine?: () => readonly string[] };
  private godViews: { key: string; tour: WorldTour; views: readonly TourView[]; landmarks: readonly Landmark[] } | null = null;
  /** The establishing views of this world: Eden's town, a god world's own landmarks, or none. */
  private viewsOf(hints: ReturnType<NonNullable<WorldBroadcast['hints']>> | undefined): { tour: WorldTour; views: readonly TourView[]; landmarks: readonly Landmark[] } | null {
    if (!hints) return null;
    return this.withFound(hints, this.namedOf(hints));
  }
  /** The world's named views: Eden's town, a god world's own landmarks, or none. */
  private namedOf(hints: NonNullable<ReturnType<NonNullable<WorldBroadcast['hints']>>>): { tour: WorldTour; views: readonly TourView[]; landmarks: readonly Landmark[] } | null {
    if (hints.eden) return { tour: this.tour, views: TOUR_VIEWS, landmarks: EDEN_LANDMARKS };
    if (!hints.views?.length) return null;
    const key = JSON.stringify(hints.views.map(v => [v.id, v.p, v.target]));
    if (this.godViews?.key !== key) this.godViews = { key, tour: new WorldTour(hints.views), views: hints.views, landmarks: hints.views.map(v => ({ id: v.id, label: v.label, p: v.p, target: v.target })) };
    return this.godViews;
  }
  /** #6511 (camera/broadcast-views.ts): the named views and the found ones, an aerial over each cluster of Souls and,
   *  where nothing is named, the world itself; remade once a second from what was drawn, each found view checked
   *  against the drawn scene before it is offered (its first and last pose, as `tourShot` checks a move). The tour keeps
   *  its memory across a remake (WorldTour.setViews); a move running keeps the view it began with. Until the module has
   *  loaded, the named views alone. */
  private withFound(hints: NonNullable<ReturnType<NonNullable<WorldBroadcast['hints']>>>, named: { tour: WorldTour; views: readonly TourView[]; landmarks: readonly Landmark[] } | null) {
    const m = this.viewsModule, d = this.drawn;
    if (!m || !d) return named;
    const base = named ? named.views.map(v => v.id).join('|') : '';
    if (this.found && this.found.base === base && d.now - this.found.at < 1 && d.now >= this.found.at) return this.found.merged;
    const sun = d.roots.length ? m.sunOf(d.roots as unknown as Parameters<ViewsModule['sunOf']>[0]) : null, built = m.builtOf(d.scene);
    const follow = this.stage?.follow as { space?: { backdrop?: Backdrop }; world?: { space?: { map?: { tiles?: Map<number, Parameters<ViewsModule['builtFromMap']>[0] extends Iterable<infer T> ? T : never> }; stats?: { updates: number } } } } | undefined;
    const space = follow?.space, backdrop = space?.backdrop ? space.backdrop.bind(space) : null, client = follow?.world?.space;
    // (where things are built: the drawn scene's obstacles, else the space map's, remade when the map changes)
    if (!built.things.length && client?.map?.tiles && client.stats) { if (this.mapBuilt?.updates !== client.stats.updates) this.mapBuilt = { updates: client.stats.updates, things: m.builtFromMap(client.map.tiles.values()) }; built.things = this.mapBuilt.things; }
    if (!built.built && built.things.length) { const xs = built.things.map(t => t.p[0]), zs = built.things.map(t => t.p[2]); built.bounds = [Math.min(...xs) - 4, Math.min(...zs) - 4, Math.max(...xs) + 4, Math.max(...zs) + 4]; built.built = built.things.length; }
    const all = m.viewsFor({ named: named?.views ?? [], bodies: d.bodies, bounds: built.bounds, built: built.built, things: built.things, daylight: hints.daylight ?? null, sun, backdrop,
      ground: (x, z) => { const s = d.scene.surfaces.find(f => f.level === 0 && Math.abs(f.obb.c[0] - x) <= f.obb.half[0] + 1e-6 && Math.abs(f.obb.c[1] - z) <= f.obb.half[1] + 1e-6); return s ? s.y : null; } });
    let prepared = false;
    const ok = (v: FoundView) => { if (!d.roots.length) return true; if (!prepared) { this.rendered.prepare(d.roots); prepared = true; }
      const end = openingMove(v).at(1);
      return this.rendered.evaluate(() => this.rendered.clear(v.p, .8) && this.rendered.clear(end.position, .8) && this.rendered.reach(v.p, v.target) >= Math.min(Math.hypot(v.p[0] - v.target[0], v.p[1] - v.target[1], v.p[2] - v.target[2]) * .6, 25)); };
    const found = all.filter(v => v.kind !== 'named' && ok(v));
    const rank = new Map(all.map(v => [v.id, v.rank]));
    const landmarks: Landmark[] = [...(named?.landmarks ?? []).map(l => ({ ...l, rank: rank.get(l.id) ?? m.nightRank(l) })), ...found.map(v => ({ id: v.id, label: v.label, p: v.p, target: v.target, rank: v.rank }))];
    const views = [...(named?.views ?? []), ...found];
    let tour = named?.tour ?? null;
    if (!tour) { if (!found.length) { this.found = null; return null; } tour = this.foundTour ??= new WorldTour(views); }
    tour.setViews(views);
    this.found = { at: d.now, base, views: found, merged: { tour, views, landmarks } };
    return this.found.merged;
  }

  /** Phone arrival: the opening view was on screen under the lifted card already; the first shot with Souls goes to them
   *  (WorldDirector.openingShown). */
  openingShown() { this.picker.openingShown = true; }

  /** #892: the body the current shot is about (its focus), or null for a landmark or no shot. */
  get subject(): string | null { return this.staged ?? (this.choice?.kind === 'subjects' ? this.choice.focus : null); }

  reset() {
    broadcastLog('reset', this.choice?.key ?? '');
    this.rendered.reset();
    this.lastTick = -Infinity;
    this.stage?.leave(); this.staged = null;
    this.picker.reset(); this.tour.reset(); this.godViews?.tour.reset(); this.foundTour?.reset(); this.viewTours.clear(); this.viewOn = null; this.found = null; this.choice = null; this.lastPick = -Infinity; this.ride = null; this.rideSide = 0; this.shown = this.onScreen = null; this.blank = null; this.refused = null;
    this.tracker.reset(); this.empty.reset(); this.emptyPrepared = -Infinity; this.round = null; this.trackPrepared = -Infinity;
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
    const held = !!shot && 'held' in shot;
    // (#6577: a move round a story is the stage's beat, filmed by the tracker)
    if (!shot || !('planned' in shot) && !held && !('round' in shot)) this.stage?.leave();
    if (this.stage && shot?.pose && !held) {
      // C21 fix round: one cut clock for every path (a hold is no cut; #7069: a view's own cut to its next move is one)
      const planned = 'planned' in shot, key = this.choice?.key ?? null;
      const cut = planned ? !!shot.planned?.cut : key !== this.shownKey || !!framing?.cut;
      if (this.wasPlanned !== null && (cut || planned !== this.wasPlanned)) { this.cutClock = wallSeconds; this.picker.noteCut(wallSeconds); }
      this.wasPlanned = planned; this.shownKey = key;
    }
    if (!held) this.shown = shot?.pose ?? null;
    // (#6506 A5: a record is stamped with its frame's time, the clock its cuts are decided on, on the epoch's scale: stamped
    // when the frame's work was done, two cuts MIN_CUT apart read 5.99 s apart on the reel)
    this.epoch ??= Date.now() / 1000 - wallSeconds;
    const closed = shot?.pose && this.framing ? this.rundown.note(this.framing, shot.pose, wallSeconds + this.epoch, (pose, id) => {
      const e = id ? frame[id] : null;
      return shotScale(pose, aspect, e ? { p: e.p, height: e.activity === 'sit' ? 1.35 : 1.75 } : null);
    }) : null;
    // #6507: the director remembers each shot as the rundown closes it (on its own clock: wall seconds)
    if (closed) { const k = -this.epoch, p = closed.souls[0] ? frame[closed.souls[0]]?.p : undefined;
      this.picker.remember({ key: closed.key, souls: closed.souls, t0: closed.t0 + k, t1: closed.t1 + k, scale: closed.scale, move: closed.move,
        view: closed.key.startsWith('view:') ? closed.key.slice(5) : null, place: p ? placeOf(p) : null, tier: closed.tier, ...(closed.mine ? { mine: true } : {}) }); }
    // #2202: the camera's own cost per frame (ms), last 600 frames (#6505: 20,000 with ?camera-log=1, for the reel).
    const cost = ((globalThis as unknown as { __soulsBroadcastCost?: number[] }).__soulsBroadcastCost ??= []); cost.push(performance.now() - started); if (cost.length > this.costKeep) cost.shift();
    // (a planner pose is the planner's own composition, and a hold is the pose already shown: no lift)
    const out = shot?.pose && !('planned' in shot) && !held ? { ...shot, pose: { ...shot.pose, target: liftHorizon(shot.pose.position, shot.pose.target) } } : shot;
    this.onScreen = out?.pose ?? null;
    // #7926: the share of the frame's height the shot's first Soul fills, twice a second (`__soulsBroadcastShare`, last 600)
    const lead = this.framing?.souls[0], e = lead ? frame[lead] : undefined;
    if (out?.pose && e && wallSeconds - this.sharedAt >= .5) { this.sharedAt = wallSeconds;
      const l = ((globalThis as unknown as { __soulsBroadcastShare?: { t: number; key: string; beat: string; aspect: number; share: number }[] }).__soulsBroadcastShare ??= []);
      l.push({ t: Date.now() / 1000, key: this.framing!.key, beat: this.framing!.beat ?? this.framing!.path, aspect: Math.round(aspect * 100) / 100, share: Math.round(heightShare(out.pose, aspect, e.p, e.activity === 'sit' ? 1.35 : 1.75) * 1000) / 1000 }); if (l.length > 600) l.shift(); }
    // (#7924: only while the page keeps time; its state in `__soulsBroadcastEmptyGate`)
    const paced = this.pace.frame(wallSeconds);
    (globalThis as unknown as { __soulsBroadcastEmptyGate?: unknown }).__soulsBroadcastEmptyGate = { paced, p95Ms: Math.round(this.pace.p95 * 1000) };
    // (#7964: a page that does not keep time still measures where the Souls are on the frame, with no ray: an empty wide
    // costs it nothing to leave)
    if (out?.pose && this.framing && emptyMode() !== 'off' && this.empty.due(wallSeconds)) {
      const t = performance.now(); this.watchEmpty(out.pose, this.framing, frame, aspect, wallSeconds, paced ? renderRoots : []);
      // (#7924: the check's own cost per frame it works on, ms, last 600)
      const c = ((globalThis as unknown as { __soulsBroadcastEmptyCost?: number[] }).__soulsBroadcastEmptyCost ??= []); c.push(performance.now() - t); if (c.length > 600) c.shift();
    }
    return out;
  }
  /** #7924: the shot on screen measured on the drawn scene (broadcast-empty.ts); one with nothing to see for EMPTY.hold
   *  s is left at once: the director rejects its choice and draws the next, with no MIN_CUT hold on a blank frame. */
  private watchEmpty(pose: CameraPose, framing: Framing, frame: Record<string, SampledEntity>, aspect: number, now: number, roots: readonly THREE.Object3D[]) {
    // (#7964: with nobody in the world a view is all there is)
    if (!this.people.length) return;
    // (cost, #7924: the drawn meshes are gathered again at most once a second, on a frame of their own; a measure is
    // then one query (one bounds pass, its dear part) for its 15 rays and the lines to the lead's body and the Souls in
    // view, on the matrices of the frame last drawn, not a fresh walk of the whole scene. A shot of Souls asks only what
    // is near the lens: its rays end at EMPTY.near; a view's reach for a facade. With no roots (a page that does not keep
    // time) only where the Souls fall on the frame is measured.)
    const rays = roots.length > 0;
    if (rays && (now - this.emptyPrepared >= 1 || now < this.emptyPrepared || roots.length !== this.emptyRoots)) { this.rendered.prepare(roots); this.emptyPrepared = now; this.emptyRoots = roots.length; return; }
    const tall = (b: SampledEntity) => b.activity === 'sit' ? 1.35 : 1.75;
    const body = (x: string, b: SampledEntity) => ({ [x]: { p: [b.p[0], b.p[1], b.p[2]] as [number, number, number], yaw: 0, points: bodyPoints(b.p, tall(b), pose.position) } });
    const sighted = (x: string, b: SampledEntity) => this.rendered.seen(pose, [x], body(x, b)) >= EMPTY.clear;
    // (#7964: the Souls a viewer can make out on the frame, the largest first; the first few are looked for on the scene)
    const framed = this.people.flatMap(x => { const b = frame[x], s = b ? spanInFrame(pose, aspect, b.p, tall(b)) : 0; return b && s >= EMPTY.least ? [{ x, b, s }] : []; }).sort((a, b) => b.s - a.s);
    const id = framing.souls[0] ?? null, e = id ? frame[id] : undefined;
    const head = e ? [e.p[0], e.p[1] + tall(e) * .92, e.p[2]] as [number, number, number] : null;
    // (#7980: what stands between the lens and the subject is measured against the subject's own distance; a shot of
    // Souls casts its rays that far, no further than EMPTY.near short of it)
    const subject = e ? Math.hypot(e.p[0] - pose.position[0], e.p[1] + tall(e) * .6 - pose.position[1], e.p[2] - pose.position[2]) : Math.hypot(pose.target[0] - pose.position[0], pose.target[1] - pose.position[1], pose.target[2] - pose.position[2]);
    const far = framing.souls.length ? Math.max(EMPTY.near, EMPTY.short * subject) + .05 : EMPTY.wall + 1;
    // (#7991: the share of the frame's area covered, on the finer COVER_GRID, only once the depth grid meets a near, facing
    // solid in a shot of Souls: most frames meet none and cast no more rays)
    const [depths, lead, souls, cover] = !rays ? [[], null, framed.length > 0, 0] as const : this.rendered.drawn(() => {
      const d = this.rendered.depths(pose, aspect, EMPTY_GRID, far);
      return [d, !id ? null : !!e && !!head && inFrame(pose, aspect, head) && sighted(id, e), framed.slice(0, EMPTY.look).some(f => sighted(f.x, f.b)),
        framing.souls.length && coverShare(d, subject) > 0 ? coverShare(this.rendered.depths(pose, aspect, COVER_GRID, far), subject, COVER_AREA) : 0] as const;
    });
    const look = Math.hypot(pose.target[0] - pose.position[0], pose.target[1] - pose.position[1], pose.target[2] - pose.position[2]);
    const why: EmptyWhy | null = emptyWhy(depths, look, lead, souls, subject, cover);
    // #7980: a shot of the planner's covered near the lens: the planner is asked for another place for the same subject
    // at once (the shot is left below if it is still covered EMPTY.hold s on)
    if (why === 'cover' && framing.path === 'planner' && emptyMode() !== 'keep') this.stage?.screened?.([pose.position[0], pose.position[1], pose.position[2]]);
    const log = ((globalThis as unknown as { __soulsBroadcastEmpty?: { t: number; key: string; why: string; cover: number }[] }).__soulsBroadcastEmpty ??= []);
    log.push({ t: Date.now() / 1000, key: framing.key, why: why ?? '', cover: Math.round(cover * 100) / 100 }); if (log.length > 4000) log.shift();
    if (!this.empty.update(now, framing.key, why) || emptyMode() === 'keep') return;
    const key = this.choice?.key;
    if (!key) return;
    // (#7964: a frame with no Soul in view was left: the next shots go to Souls, not to another view)
    // (#7991: a leave for the camera's place gives that place up for the subject for a while: chosen again, it is filmed
    // from elsewhere)
    if (why !== 'none' && framing.path === 'planner' && id) this.stage?.screen?.(id, [pose.position[0], pose.position[1], pose.position[2]], now + EMPTY.rest);
    broadcastLog('empty', `${key} ${why}`); this.picker.reject(key, now, true); if (why === 'none') this.picker.restViews(now); this.lastPick = -Infinity; this.refused = key; this.stage?.leave(); this.empty.reset();
  }
  private direct(frame: Record<string, SampledEntity>, records: Record<string, Entity>, scene: SpatialScene | null,
    tick: number, dt: number, aspect: number, wallSeconds: number, movementDt: number,renderRoots:readonly THREE.Object3D[]=[] ) {
    if (!scene || !Number.isFinite(tick) || !Number.isFinite(dt) || dt <= 0) return null;
    if (tick < this.lastTick) this.reset(); // seek/epoch, never blend old and new scenes
    const people = Object.keys(frame).filter(id => records[id]?.kind === 'human').sort(); this.people = people;
    this.drawn = { bodies: people.map(id => ({ p: frame[id].p })), scene, roots: renderRoots, now: wallSeconds };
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
      // (#7010: the stage is told who speaks now, a line whose pop-up is still up; the last line of each Soul is kept for
      // good, so a close "held to the end of the line" was held its full 30 s on anyone who had ever spoken)
      if (this.stage) { const said = new Map<string, number>();
        if (hints) for (const [soulId, sp] of speakingNow) { const id = hints.soulEntity(soulId); if (id && frame[id] && speaksNow(sp, perfNow)) said.set(id, wallSeconds - (perfNow - sp.since) / 1000); }
        this.speaking = said; }
      // #6506: what Souls are doing together, from the world's published facts (none until the stage has loaded)
      const stories = this.storiesFirst ? this.stage?.stories(frame, tick, dt, speaking, wallSeconds, !!hints?.past) ?? [] : [];
      this.mine = new Set((hints?.mine?.() ?? []).filter(id => frame[id] && records[id]?.kind === 'human'));
      this.choice = this.picker.choose({ mine: this.mine, bodies: people.map(id => ({ id, p: frame[id].p, activity: frame[id].activity, riding: records[id]?.body?.family !== 'floater' && !!ridingCarrier(frame[id].p, carriers) })), speaking, now: wallSeconds, landmarks: this.viewsOf(hints)?.landmarks ?? [], daylight: hints?.daylight ?? null, stories,
        ...(this.stage && this.choice?.kind === 'subjects' && this.stage.closedOn?.(this.choice.key) ? { closed: true } : {}) });
      if (this.choice?.key !== this.refused) this.refused = null;
      if (this.choice?.key !== before) { const cuts = ((globalThis as unknown as { __soulsBroadcastCuts?: { t: number; key: string; label: string }[] }).__soulsBroadcastCuts ??= []); cuts.push({ t: Date.now() / 1000, key: this.choice?.key ?? '', label: this.choice?.label ?? '' }); if (cuts.length > 400) cuts.shift(); }
    }
    const choice = this.choice;
    if (!choice) return null;
    if (choice.kind === 'landmark' && choice.key.startsWith('thing:')) { // #6510: a thing alone, from the page's camera for it
      this.lastTick = tick; this.opening = null; this.blank = null;
      const at = landmarkPose(choice.landmark, wallSeconds - choice.since);
      this.framing = { path: 'view', id: choice.key, cut: this.shownKey !== choice.key, key: choice.key, why: 'thing', tier: 4, souls: [], move: 'drift' };
      return { pose: { position: at.position, target: at.target, fov: at.fov } as CameraPose, shot: 'thing:' + choice.landmark.id };
    }
    if (choice.kind === 'landmark') { // nothing interesting: the cinematic town tour (now and then where the people are)
      this.lastTick = tick;
      const hints = this.hints?.(), v = this.viewsOf(hints);
      if (!v) { this.choice = null; return null; }
      const prefer = v.views.find(x => x.id === choice.landmark.id) ?? null;
      // #6511: a bridge, and with the director's stories on any view, films the director's view (the tour's moves of it),
      // not one the tour draws instead: the director keeps the views' rhythm and that none repeats in the quiet world
      if ((choice.bridge || this.storiesFirst) && prefer) {
        const kept = this.viewTours.get(prefer.id), on = this.viewOn === choice.since;
        const moved = !kept || Math.hypot(kept.at[0] - prefer.target[0], kept.at[2] - prefer.target[2]) > VIEW_MOVED;
        const t = kept && (on || !moved) ? kept.tour : new WorldTour([prefer], Math.floor(wallSeconds * 1000));
        if (kept?.tour !== t) this.viewTours.set(prefer.id, { at: prefer.target, tour: t });
        this.viewOn = choice.since;
        return this.tourShot(wallSeconds, hints?.daylight ?? null, prefer, renderRoots, t); }
      return this.tourShot(wallSeconds, hints?.daylight ?? null, prefer, renderRoots, v.tour);
    }
    // (#7069: a refused choice the director still holds, the cut on screen too recent to leave: the view on screen holds)
    if (this.refused === choice.key && this.onScreen) { this.lastTick = tick; this.framing = this.rundownHeld(); return { pose: this.onScreen, shot: `${choice.label}:refused`, held: true as const }; }
    const { focus } = choice, members = choice.members.filter(id => frame[id]);
    const ridden = frame[focus] && records[focus]?.body?.family !== 'floater' ? ridingCarrier(frame[focus].p, this.hints?.().carriers ?? []) : null;
    // (C21 fix round: while the planner films, a Soul getting on a ride is a switch to the ride shot, a cut: it waits
    // MIN_CUT after the last cut on screen, and the planner films the rider meanwhile)
    if (ridden && !(this.stage?.filming && wallSeconds - this.cutClock < MIN_CUT)) { this.lastTick = tick; this.opening = null; this.blank = null;
      this.framing = { path: 'ride', id: choice.key, cut: false, key: choice.key, why: 'ride', tier: choice.tier ?? null, souls: [focus], move: 'drift' };
      return { pose: this.riderShot(ridden, frame[focus].p, wallSeconds, movementDt, renderRoots), shot: `${choice.label}:ride-side` }; }
    this.ride = null;
    if (this.stage) {
      // C21: the planner films the choice (camera/broadcast-page.ts); null holds the view on screen (below)
      const view = this.shown, p = frame[focus]?.p ?? [0, 0, 0];
      const eye: Vec3 = view ? [view.position[0], view.position[1], view.position[2]] : [p[0] + 12, p[1] + 6, p[2] + 12];
      const look: Vec3 = view ? [view.target[0], view.target[1], view.target[2]] : [p[0], p[1] + 1, p[2]];
      const film = () => this.stage!.shot(choice, { id: focus, entities: frame, chunks: this.hints?.().chunks ?? [], past: !!this.hints?.().past, tick, dt, step: movementDt, fov: PLANNER_FOV, aspect, roots: renderRoots }, eye, look, wallSeconds, this.cutClock, kind => ROUTE[kind] === 'new', this.speaking, this.rundown.list.slice(-2), this.mine, choice.story?.key);
      let out = film();
      if (out && out !== 'reject' && 'round' in out) {
        // #6577: a move round the story; none clear: refused, and the stage gives its wide this frame
        const moving = this.roundShot(choice, out, frame, tick, wallSeconds, renderRoots);
        if (moving) return moving;
        this.stage.refuse(); this.round = null; this.tracker.reset();
        out = film();
      }
      if (out === 'reject') { broadcastLog('reject', choice.key); this.picker.reject(choice.key, wallSeconds); this.lastPick = -Infinity; this.refused = choice.key; }
      else if (out && !('round' in out)) {
        if (this.round) { this.round = null; this.tracker.reset(); }
        this.lastTick = tick; this.opening = null; this.blank = null; this.staged = out.lead;
        const b = out.beat, last = this.lastBeat;
        if (!last || last.lead !== b.lead || last.kind !== b.kind || last.wide !== b.wide) {
          const cuts = ((globalThis as unknown as { __soulsBroadcastCuts?: Record<string, unknown>[] }).__soulsBroadcastCuts ??= []);
          cuts.push({ t: Date.now() / 1000, key: choice.key, label: choice.label, beat: b.kind, lead: b.lead, wide: b.wide, why: b.why }); if (cuts.length > 400) cuts.shift();
        }
        // #6883: a fresh beat (a new framing of the Souls on screen, glided to) restarts the director's hold count: before,
        // only cuts did, so Souls together were cut away from at HOLD_LIMIT and, tier 1, came straight back (a return)
        if (b.fresh && b !== last) this.picker.noteFresh(wallSeconds);
        this.lastBeat = b;
        const q = out.pose;
        this.framing = { path: 'planner', id: `${choice.key}|${b.kind}|${b.lead}|${b.wide}${out.scale ? '|' + out.scale : ''}`, cut: !!q.cut, key: choice.key, why: choice.why ?? b.why, tier: choice.tier ?? null, ask: out.scale, beat: b.why,
          souls: out.souls.length ? out.souls : [out.lead],
          move: out.move ?? (q.shot === 'track' || q.shot === 'lead' || q.shot === 'trail' ? q.shot : 'still') };
        return { pose: { position: [q.eye[0], q.eye[1], q.eye[2]], target: [q.look[0], q.look[1], q.look[2]], fov: q.fov } as CameraPose, shot: `${choice.label}:${b.kind}:${q.shot}${out.move ? '+' + out.move : ''}`, planned: { shot: q.shot, reason: q.reason, high: q.high, cut: q.cut } as PlannedMark };
      }
    }
    this.lastBeat = null; this.lastTick = tick;
    // #5366: nothing films this choice this frame (the planner not loaded yet, failed, or answering null): the view on
    // screen holds; with none, the opening town view. A choice nothing has filmed for STAGE_WAIT s is rejected, as a
    // planner rejection is, and the next is drawn.
    if (this.blank?.key !== choice.key) this.blank = { key: choice.key, since: wallSeconds };
    else if (wallSeconds - this.blank.since >= STAGE_WAIT) { broadcastLog('reject', choice.key); this.picker.reject(choice.key, wallSeconds); this.lastPick = -Infinity; this.blank = null; this.refused = choice.key; }
    if (this.onScreen) { this.framing = this.rundownHeld(); return { pose: this.onScreen, shot: `${choice.label}:hold`, held: true as const }; }
    const hints = this.hints?.(), v = this.viewsOf(hints);
    return v ? this.tourShot(wallSeconds, hints?.daylight ?? null, v.views.find(x => x.id === this.opening) ?? null, renderRoots, v.tour) : null;
  }
  /** #6577: the establish beat as a move round the story, by the group tracker over the drawn scenery (gathered at 10 Hz,
   *  one evaluate a frame). While its first move is planned the view on screen holds, for at most ROUND_WAIT s; null: no
   *  clear move (refused), or the tracker cut away mid-beat (a second cut; held until MIN_CUT after the first). */
  private roundShot(choice: DirectorChoice & { kind: 'subjects' }, r: StageRound, frame: Record<string, SampledEntity>, tick: number, now: number, roots: readonly THREE.Object3D[]) {
    if (this.round?.key !== choice.key) { this.round = { key: choice.key, since: now, begun: false }; this.tracker.reset(); }
    const at = r.souls.flatMap(id => frame[id] ? [frame[id].p] : []);
    if (!at.length) return null;
    const centre = [0, 1, 2].map(i => at.reduce((a, p) => a + p[i], 0) / at.length), spread = Math.max(...at.map(p => Math.hypot(p[0] - centre[0], p[2] - centre[2])));
    if (now - this.trackPrepared >= .1 || now < this.trackPrepared) { this.rendered.prepare(roots); this.trackPrepared = now; }
    const moving = this.rendered.evaluate(() => this.tracker.pose(choice.key, centre, spread, now, { clear: p => this.rendered.clear(p, .8), reach: (a, b) => this.rendered.reach(a, b) }));
    if (moving === 'pending') {
      // (a move round that has begun and plans its next one, after the tracker's retry, holds its last frame until a cut
      // is allowed on Broadcast's one clock, as a move that stops mid-beat does: handed to the planner at once, it cut
      // 3.8 s after the round's own cut on the reel)
      if (this.round.begun) {
        if (this.onScreen && now - this.cutClock < MIN_CUT) { this.framing = this.rundownHeld(); return { pose: this.onScreen, shot: `${choice.label}:round-held`, held: true as const }; }
        return null;
      }
      if (now - this.round.since >= ROUND_WAIT || !this.onScreen) return null;
      this.framing = this.rundownHeld();
      return { pose: this.onScreen, shot: `${choice.label}:round-planning`, held: true as const };
    }
    if (!moving || (moving.cut && this.round.begun)) {
      // (a move that stops mid-beat holds its last frame until a cut is allowed on Broadcast's one clock)
      if (this.round.begun && this.onScreen && now - this.cutClock < MIN_CUT) { this.framing = this.rundownHeld(); return { pose: this.onScreen, shot: `${choice.label}:round-held`, held: true as const }; }
      return null;
    }
    if (!this.round.begun) { this.round.begun = true; this.stage?.begun(now); }
    this.lastTick = tick; this.opening = null; this.blank = null; this.staged = r.lead;
    const first = frame[r.souls[0]]?.p;
    this.framing = { path: 'track', id: `${choice.key}|round`, cut: moving.cut, key: choice.key, why: choice.why ?? r.round.why, tier: choice.tier ?? null, souls: r.souls, move: moving.type, ask: 'W', beat: r.round.why,
      scale: first && moving.pose.position[1] - first[1] >= AERIAL_ABOVE ? 'A' : 'W' };
    return { pose: moving.pose, shot: `${choice.label}:round-${moving.type}`, round: true as const };
  }
  /** #6505: a held view is the framing already open (no record of its own). */
  private rundownHeld(): Framing | null { return this.rundown.current; }
  /** The ride shot (see riderPose): a clear side is picked on entry and re-checked once a second against the drawn
   * scenery (hills, trees, buildings near a low basket); a blocked side cuts to the next clear one. */
  private riderShot(c: CarrierPose, rider: readonly number[], wallSeconds: number, step: number, renderRoots: readonly THREE.Object3D[]): CameraPose {
    const head = [rider[0], rider[1] + 1.6, rider[2]];
    let prepared = false;
    const clear = (azimuth: number) => { if (!prepared) { this.rendered.prepare(renderRoots); prepared = true; }
      const eye = riderPose(c, azimuth).position, length = Math.hypot(eye[0] - head[0], eye[1] - head[1], eye[2] - head[2]);
      return this.rendered.evaluate(() => this.rendered.clear(eye, .8) && this.rendered.reach(eye, head) >= length - .6); };
    if (!this.ride) { const e = rideEntry(c.yaw, this.rideSide, clear); this.rideSide = e.next; this.ride = { azimuth: e.azimuth, checked: wallSeconds }; }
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
