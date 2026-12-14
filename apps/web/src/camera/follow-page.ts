// Camera C08 (#5348): the page's side of the new Follow (`?camera=new`). A thin adapter: it feeds the planner
// (planner/planner.ts, which knows nothing of the page) what the page holds, and puts the planner's answer on the
// three.js camera. Its own chunk: nothing of it loads without the flag.
//
// What it feeds:
// - the followed body's place now, and its future from the chunks the page already holds (the page plays about 0.6 s
//   behind what it has received: bridge.ts PLAY_DELAY and BEHIND_US), as `[s, x, y, z]` every 0.1 s;
// - from world-facts.ts (C05): its partners in a joint activity or a conversation, as members that count less the
//   farther they stand; the thing it has reserved and reached, as a thing in use; and the ride that holds it
//   (rides.ts, C10): framed whole or by its cabin, with its future from its course's places, and never a wall; a
//   ride at rest is framed for its rider; on a ride the planner's time is the world's as the page plays it;
// - the space map (C06), built in its worker from the same stream;
// - a probe of the drawn scene (WorldRenderedVisibility), which the planner asks a few times a second;
// - the rooms' outlines (C11, interior.ts): indoors the camera stands at the room's vantage, with a wider lens
//   (`pose.fov`, which the page draws with while the planner holds the camera);
// - the safe area (C09): the part of the canvas no panel covers, which the executor (executor.ts) composes in.
//
// LiveWorld.tsx hands it the camera each frame while Follow runs and the viewer's hand is off: it then skips the old
// follow motion, WorldFollow.resolve and the ground clamp. A drag or a zoom takes the camera back at once (LiveWorld
// stops calling `frame`); when the old Follow would couple again, the planner starts from the view the viewer left.
import * as THREE from 'three';
import { WorldRenderedVisibility } from '../WorldRenderedVisibility.ts';
import { entityOf } from '../v2-engine/bridge.ts';
import type { PartRec, SnapshotRec } from '../v2-engine/source/source.ts';
import { startSpaceMap, type SpaceMapClient } from './space-map/client.ts';
import { takeCameraStream } from './stream-tap.ts';
import { WorldFacts } from './world-facts.ts';
import { setLinkEnds } from '../gen-mesh/link-ends.ts';
import { safeArea } from './executor.ts';
import { Interior } from './interior.ts';
import { FollowPlanner, type Pose } from './planner/planner.ts';
import type { MemberIn, SubjectIn, ThingIn, Vec3 } from './planner/subject.ts';
import type { GroupActivity, GroupIn } from './planner/subject-group.ts';
import { ShownClock } from './shown-clock.ts';
import { Carried, OwnSpace, RidePlaces, rideSight, rideSpeed, rideSubject, type Own } from './rides.ts';
import { ViewRoses } from './space-map/rose.ts';
import { rotate } from './space-map/inputs.ts';
import type { Box, Pose as Placed } from './world-facts.ts';

export type Entity = { p: readonly number[]; yaw?: number; activity?: unknown };
/** What a body is drawn doing that is no beat: standing and getting about. */
const PLAIN = /^(idle|stand|walk|jog|run|turn)/;
/** A thing counts as in use within this far of the body (metres); farther, a reserved thing is where it is going. */
const IN_USE = 2.5;
/** Where a thing's middle stands in the world, from its pose and its box (mm in its own frame). */
function middle(pose: Placed | null, box: Box | null): Vec3 | null {
  if (!pose) return null;
  const r = box ? rotate(pose.q, [box.cx / 1000, 0, box.cz / 1000]) : [0, 0, 0];
  return [pose.p[0] + r[0], pose.p[1], pose.p[2] + r[2]];
}
/** A seed from text (the reel films a scene alike twice: the same world and seed break ties the same way). */
function seedOf(text: string): number { let h = 2166136261; for (let i = 0; i < text.length; i++) h = Math.imul(h ^ text.charCodeAt(i), 16777619); return h | 0; }
/** Seconds over which a travelling ride's place from its rider follows what its course says (C12). */
const RIDE_EASE = 1.5;
/** A chunk as the page keeps it: ticks, and a take whose tracks hold `[tick from the take's start, x mm, y mm, z mm, …]`. */
export type ChunkLike = { fromTick: number; toTick: number; take: { startTick: number; tracks: Record<string, number[][]> } };
export type FollowFrame = {
  /** The followed body's entity id, and every entity drawn this frame. */
  id: string;
  entities: Record<string, Entity | undefined>;
  /** The page's chunks, the tick it shows, seconds a tick, and real seconds since the last frame (a slow frame is not
   *  shortened: the Soul walked on meanwhile, and the camera rides with it). */
  chunks: readonly ChunkLike[]; tick: number; dt: number; step: number;
  camera: THREE.PerspectiveCamera;
  /** The orbit pivot (the look point), moved with the camera. */
  target: THREE.Vector3;
  fov: number; aspect: number;
  /** The canvas in CSS pixels and what covers its edges (on a phone, the Soul card): the camera composes in the rest. */
  box?: { width: number; height: number; insets?: { top?: number; right?: number; bottom?: number; left?: number } };
  roots: readonly THREE.Object3D[];
  /** #5365: the page plays the past (a rewind, a moment's link, a `?track=` range). The Soul's place and its next steps
   *  come from the chunks being played, the space map and the rooms are the page's now; the world's facts of a moment
   *  (activities, partners, reserved things, rides, conversations) are of the present and are not used: the Soul is
   *  filmed alone, by where it is and where it walks. */
  past?: boolean;
};
/** What `plan` needs of a frame: all but the camera, which the caller sets (C21: Broadcast sets its own). */
export type PlanFrame = Omit<FollowFrame, 'camera' | 'target'>;

/** A partner counts fully within NEAR metres of the followed body and not at all past FAR. */
const NEAR = 3, FAR = 6;
const FUTURE_STEP = 0.1, FUTURE_MOST = 1.5;
/** #7906: other bodies within this many metres of the followed one are told to the planner (the widest Follow shot
 *  stands about 22 m off). */
const OTHERS_NEAR = 25;
/** Bodies within FUTURE_NEAR metres of the place a group finder is told of are given their future (`groupsIn`). */
const FUTURE_NEAR = 12;

/** Where `entity` is at `tick`, from the chunk that holds it; null when no chunk does. */
function trackAt(chunks: readonly ChunkLike[], entity: string, tick: number, out: Vec3): Vec3 | null {
  for (let i = chunks.length - 1; i >= 0; i--) {
    const c = chunks[i];
    if (tick < c.fromTick || tick > c.toTick) continue;
    const tr = c.take.tracks?.[entity];
    if (!tr?.length) return null;
    const k = tick - c.take.startTick;
    let lo = 0, hi = tr.length - 1;
    if (k <= tr[0][0]) hi = 0; else if (k >= tr[hi][0]) lo = hi;
    while (hi - lo > 1) { const mid = (lo + hi) >> 1; if (tr[mid][0] <= k) lo = mid; else hi = mid; }
    const a = tr[lo], b = tr[hi], u = b[0] > a[0] ? Math.min(1, Math.max(0, (k - a[0]) / (b[0] - a[0]))) : 0;
    out[0] = (a[1] + (b[1] - a[1]) * u) / 1000; out[1] = (a[2] + (b[2] - a[2]) * u) / 1000; out[2] = (a[3] + (b[3] - a[3]) * u) / 1000;
    return out;
  }
  return null;
}

/** The body's future from the page's chunks: flat `[s, x, y, z]` every 0.1 s, as far as the chunks reach. */
export function futureOf(chunks: readonly ChunkLike[], entity: string, tick: number, dt: number): number[] {
  const out: number[] = [], p: Vec3 = [0, 0, 0];
  for (let s = FUTURE_STEP; s <= FUTURE_MOST + 1e-9; s += FUTURE_STEP) {
    if (!trackAt(chunks, entity, tick + s / dt, p)) break;
    out.push(s, p[0], p[1], p[2]);
  }
  return out;
}

/** What the stream has said, kept for the page's life (a remounted view finds it as it left it). */
export type Shared = { facts: WorldFacts; space: SpaceMapClient; nodeOf: Map<string, string>; places: RidePlaces };
let shared: Shared | null = null;
function world(): Shared {
  if (shared) return shared;
  const w: Shared = shared = { facts: new WorldFacts(), space: startSpaceMap(), nodeOf: new Map(), places: new RidePlaces() };
  // #6484: the soundscape hears a tune row that names a link at that link's ends (sound.ts playTunes)
  setLinkEnds({ ends: (thing, link) => w.facts.ends(thing, link), holders: (thing) => w.facts.holders(thing), at: (body) => w.facts.at(body), sounders: () => w.facts.sounders(), looks: (thing) => w.facts.looks(thing), entity: (body) => entityOf(body) });
  takeCameraStream((m, fresh) => {
    if (fresh) { w.facts = new WorldFacts(); w.nodeOf.clear(); w.places.clear(); }
    if (m.t !== 'snapshot') w.places.keep((m.p as { courses?: Record<string, number[]> }).courses);
    if (m.t === 'pointer') return;
    const nodes = m.t === 'snapshot' ? (m.s as SnapshotRec).nodes : (m.p as PartRec).nodes;
    for (const n of nodes) if (n.soul || /:(humanoid|body)$/.test(n.kind.split('@')[0])) w.nodeOf.set(entityOf(n.id), n.id);
    if (m.t === 'snapshot') w.facts.snapshot(m.s as SnapshotRec); else w.facts.part(m.p as PartRec);
    w.space.feed(m);
  });
  return w;
}

/** Whether the page draws a rider sat in an open car (WorldRideCars): a cabin of a ride (bridge.ts: an entity named
 *  `…#cabin-<slot>`) stands where the rider is. A rider the page draws elsewhere than its seat is in no car. */
function inCar(entities: Record<string, Entity | undefined>, me: Entity): boolean {
  for (const id in entities) {
    if (!id.includes('#cabin-')) continue;
    const e = entities[id];
    if (e && Math.hypot(e.p[0] - me.p[0], e.p[2] - me.p[2]) < 1 && Math.abs(e.p[1] - me.p[1]) < 1.5) return true;
  }
  return false;
}

/** A body's node id from its entity id on the page: `entityOf(node)`, with a letter added when the page gave the body
 *  a default look (take-bodies.ts entityWithLook). */
export const nodeFor = (w: Shared, entity: string) => w.nodeOf.get(entity) ?? w.nodeOf.get(entity.replace(/_[abc]$/, '')) ?? null;
/** The entity the page draws for a body's node, among those drawn this frame. */
function entityFor(entities: Record<string, Entity | undefined>, node: string): string | null {
  const base = entityOf(node);
  for (const id of [base, `${base}_a`, `${base}_b`, `${base}_c`]) if (entities[id]) return id;
  return null;
}

/** C19, C21: what a group finder (planner/subject-group.ts) is given of the drawn world: the bodies the stream knows as
 *  bodies, by entity id (`active` when drawn doing something), those within FUTURE_NEAR of `near` with their future;
 *  and the published activities, their members put in the page's entity ids (the world names bodies by node). In the
 *  past (#5365) no activities: they are the present's; `active` is the drawn body's own, of the past, and stays. */
export function groupsIn(w: Shared, entities: Record<string, Entity | undefined>, chunks: readonly ChunkLike[], tick: number, dt: number, near: readonly number[] | null, past = false): GroupIn {
  const bodies: MemberIn[] = [], acts = new Map<string, GroupActivity>();
  for (const id in entities) {
    const e = entities[id], node = e ? nodeFor(w, id) : null;
    if (!e || !node) continue;
    const close = !!near && Math.hypot(e.p[0] - near[0], e.p[2] - near[2]) <= FUTURE_NEAR;
    bodies.push({ id, p: [e.p[0], e.p[1], e.p[2]], facing: e.yaw ?? null, ...(typeof e.activity === 'string' && !PLAIN.test(e.activity) ? { active: 1 } : {}), ...(close ? { future: futureOf(chunks, id, tick, dt) } : {}) });
    if (!past) for (const a of w.facts.of(node)?.activities ?? []) if (!acts.has(a.id)) acts.set(a.id, { id: a.id, name: a.name, started: a.started, members: a.members.map((m) => ({ body: entityFor(entities, m.body) ?? '', role: m.role })).filter((m) => m.body) });
  }
  return { bodies, activities: [...acts.values()] };
}

/** #5365: whether the planner films this frame of the page's Follow: a Follow of a Soul the viewer's hand is off, with
 *  no flight, shot track, `?shot` or `?eyes` holding the camera. Live or past alike: in the past the planner films
 *  the Soul alone (`FollowFrame.past`). */
export function plannerFilms(o: { following: boolean; viewing: string; focus: boolean; soul: boolean; flight: boolean; shot: boolean; eyes: boolean }): boolean {
  return o.following && o.viewing === 'follow' && o.focus && o.soul && !o.flight && !o.shot && !o.eyes;
}

/** #5389: who has the camera after a drag or a zoom in a Follow the planner films. With the switch (`?steer=1`,
 *  stream-tap.ts `steerFollow`) the planner keeps it and the hand steers it (`NewFollow.steer`); without it the old
 *  Follow carries the viewer's view, as before. A Follow the planner does not film is the old Follow's either way. */
export function handTakes(o: { steer: boolean; plannerFilms: boolean }): 'planner' | 'old' {
  return o.steer && o.plannerFilms ? 'planner' : 'old';
}

type Offset = { x: number; y: number; z: number };
/** #5389: what one gesture asks of the shot, from the camera's offset from its look point before and after it: the turn
 *  round the look point (radians, on the ground) and the change of the camera's distance on the ground. A zoom scales
 *  the whole offset, so the ground distance scales with it; a tilt (a drag up or down) keeps the offset's length and
 *  asks no change of distance, though it moves the camera nearer or farther on the ground. */
export function handOf(before: Offset, after: Offset): { daz: number; ddist: number } {
  const turn = Math.atan2(after.z, after.x) - Math.atan2(before.z, before.x), long = Math.hypot(before.x, before.y, before.z);
  return { daz: Math.atan2(Math.sin(turn), Math.cos(turn)), ddist: long > 0 ? Math.hypot(before.x, before.z) * (Math.hypot(after.x, after.y, after.z) / long - 1) : 0 };
}

export class NewFollow {
  readonly world = world();
  readonly planner: FollowPlanner;
  /** The last frame's answer, for the camera log and a readout. */
  pose: Pose | null = null;
  private readonly visibility = new WorldRenderedVisibility();
  private roots: readonly THREE.Object3D[] = [];
  private preparedAt = -Infinity; private preparedRoots = -1;
  private t = 0;
  private live = false;
  /** The space map without the ride the subject is on, and that ride's bounds this frame (rides.ts). */
  /** (#6511: Broadcast's found views ask its rose for an aerial's side, `space.backdrop`) */
  readonly space: OwnSpace;
  private own: Own[] = [];
  /** What of the ride a look at the subject may pass through in the drawn scene: all of it, or at rest the rider's place. */
  private through: Own[] = [];
  private rideOf = ''; private readonly rideOff: Vec3 = [0, 0, 0];
  private readonly carried = new Carried(); private readonly clock = new ShownClock();
  /** This frame's step on the world's clock as the page plays it (`ShownClock`). */
  private played = 0;
  private id = '';
  /** The scene's sun (the light that casts shadows), looked for once a second: toward it, a unit vector. */
  private sunLight: THREE.Object3D | null = null; private sunAt = -Infinity; private readonly sun: Vec3 = [0, 0, 0];
  private sunDir(): Vec3 | null {
    if (this.t - this.sunAt >= 1) {
      this.sunAt = this.t;
      let top: THREE.Object3D | null = this.roots[0] ?? null;
      while (top?.parent) top = top.parent;
      this.sunLight = top?.children.find((c) => (c as THREE.DirectionalLight).isDirectionalLight && c.castShadow) ?? null;
    }
    const l = this.sunLight as THREE.DirectionalLight | null;
    if (!l || !(l.intensity > 0.05)) return null;
    const dx = l.position.x - l.target.position.x, dy = l.position.y - l.target.position.y, dz = l.position.z - l.target.position.z, len = Math.hypot(dx, dy, dz);
    if (!(len > 1e-6)) return null;
    this.sun[0] = dx / len; this.sun[1] = dy / len; this.sun[2] = dz / len;
    return this.sun;
  }
  /** The planner's own time: ms in all, frames, and the worst frame. */
  private spent = 0; private frames = 0; private worst = 0;

  /** Rooms and their vantages (interior.ts); told each frame where the followed Soul is headed. */
  readonly interior: Interior;

  constructor() {
    this.space = new OwnSpace(this.world.space.map, new ViewRoses(this.world.space.map));
    this.interior = new Interior(this.world.space.map);
    // C16: the small-room fallbacks' order, for the reel (`?camera-small=high` puts the high view first)
    if (typeof location !== 'undefined' && new URLSearchParams(location.search).get('camera-small') === 'high') this.interior.small = ['high', 'doorway'];
    // ties are broken by a seed (C15): the world's address, or `?camera-seed=` to film another way
    const seed = seedOf(new URLSearchParams(location.search).get('camera-seed') ?? location.pathname);
    this.planner = new FollowPlanner(this.space, (ax, ay, az, bx, by, bz) => {
      try {
        // the drawn scene's list of meshes is gathered at most once a second (it walks the whole scene)
        if (this.t - this.preparedAt >= 1 || this.roots.length !== this.preparedRoots) { this.visibility.prepare(this.roots); this.preparedAt = this.t; this.preparedRoots = this.roots.length; }
        // the ride itself never blocks (rides.ts): all of it, or at rest what is at the rider's own place and what is thin
        return rideSight((a, b) => this.visibility.reach(a, b), this.own, this.through, [ax, ay, az], [bx, by, bz]);
      } catch { return true; }
    }, this.interior, seed);
    // (C21: Broadcast makes a second one; the readout stays Follow's)
    const g = window as unknown as { __soulsNewFollow?: unknown };
    g.__soulsNewFollow ??= this;
  }

  /** The viewer took the camera, or Follow ended: the next `frame` starts again from the view it finds. */
  release(): void { if (this.live) { this.live = false; this.planner.reset(); this.pose = null; this.clock.reset(); } }

  /** #5389: a drag or a zoom while the planner films: the bearing round the subject turns by `daz` (radians) and the
   *  distance changes by `ddist` (metres); the planner keeps the camera (planner.ts `steer`). False when it is not
   *  filming. */
  steer(daz: number, ddist: number): boolean { return this.live && this.planner.steer(daz, ddist); }

  /** The subject: the followed body, its near partners, and what it rides or uses (world-facts.ts). */
  subject(f: PlanFrame): SubjectIn | null {
    const me = f.entities[f.id];
    if (!me) return null;
    const lead: MemberIn = { id: f.id, p: [me.p[0], me.p[1], me.p[2]], facing: me.yaw ?? null, future: futureOf(f.chunks, f.id, f.tick, f.dt) };
    // (C15, the owner on 29 Nov: Follow stays on one Soul. Its partners are its company, kept in frame where that
    // costs it nothing, and never part of the subject.)
    const members: MemberIn[] = [lead], things: ThingIn[] = [], company: MemberIn[] = [];
    let goal: Vec3 | null = null;
    const act = typeof me.activity === 'string' && !PLAIN.test(me.activity) ? me.activity : '';
    let doing = act;
    // #5365: in the past the world's facts are of the present: none of them, and the Soul is filmed alone
    const w = this.world, node = nodeFor(w, f.id), facts = node && !f.past ? w.facts.of(node) : null;
    let kind: SubjectIn['kind'] = 'soul', carrier: SubjectIn['carrier'], rider: SubjectIn['rider'];
    this.own = []; this.through = [];
    this.interior.goal = facts?.reserved?.pose?.p ?? null;
    if (node && facts) {
      for (const other of w.facts.partners(node)) {
        const id = entityFor(f.entities, other), e = id ? f.entities[id] : null;
        if (!id || !e) continue;
        const d = Math.hypot(e.p[0] - me.p[0], e.p[2] - me.p[2]), weight = Math.max(0, Math.min(1, (FAR - d) / (FAR - NEAR)));
        if (weight > 0) company.push({ id, p: [e.p[0], e.p[1], e.p[2]], weight, facing: e.yaw ?? null });
      }
      doing = [act, ...facts.activities.filter((a) => a.started).map((a) => a.id), facts.conversation?.id ?? ''].filter(Boolean).join(' ');
      const fu = lead.future!, n = fu.length, still = n < 4 || Math.hypot(fu[n - 3] - lead.p[0], fu[n - 1] - lead.p[2]) < 0.2;
      if (facts.ride?.moving) {
        // a ride (C10): known from the tree; world time is the shown tick's
        const now = f.tick * f.dt, r = rideSubject(facts.ride, w.places.held, now * 1e6, lead.p, this.carried.update(facts.ride.id, now, lead.p, lead.future, rideSpeed(facts.ride, w.places.held, now * 1e6)), inCar(f.entities, me));
        // C12: a ride that travels is placed by its rider as the page draws it, plus where the course has the ride
        // from its rider, eased: the course's places come a part at a time, and when one came late the ride's centre
        // stood and then jumped, the camera with it (the balloon's jolts and zigzags against its rider on the reel)
        const c = r.carrier;
        if (c?.future) {
          const fresh = this.rideOf !== facts.ride.id; this.rideOf = facts.ride.id;
          for (let i = 0; i < 3; i++) {
            const d = c.p[i] - lead.p[i]; this.rideOff[i] = fresh ? d : this.rideOff[i] + (d - this.rideOff[i]) * Math.min(1, this.played / RIDE_EASE);
            const shift = lead.p[i] + this.rideOff[i] - c.p[i]; c.p[i] += shift;
            for (let k = 1 + i; k < c.future.length; k += 4) (c.future as number[])[k] += shift;
            const o = r.own[r.own.length - 1]; if (i === 0) o.x += shift; else if (i === 2) o.z += shift; else { o.y0 += shift; o.y1 += shift; }
          }
        } else this.rideOf = '';
        // at rest the subject is the rider, a Soul with its place on the ride as the thing it uses
        if (!r.rest) kind = 'ride';
        rider = r.rider;
        carrier = r.carrier; this.through = this.own = r.own; if (r.near) this.through = r.near; things.push(...(r.things ?? []));
      } else {
        // the thing that holds it, or the one it reserved and has come to: a thing in use, framed where it stands
        // (C15); a reserved thing it is still walking to is where it is going
        const held = facts.ride ?? facts.reserved, at = held ? middle(held.pose, held.box) : null, box = held?.box ?? null;
        const near = !at || Math.hypot(at[0] - lead.p[0], at[2] - lead.p[2]) <= IN_USE;
        if (box && near && (facts.ride || still)) things.push({ id: held!.id, p: at ? [at[0], lead.p[1], at[2]] : lead.p, radius: Math.min(1.5, Math.hypot(box.hx, box.hz) / 1000), height: Math.max(0.5, (box.y1 - box.y0) / 1000) });
        else if (!facts.ride && at && !near) goal = at;
      }
    }
    this.space.own = this.own;
    // #7906: the other bodies standing near, company included, so the camera frames the Soul with no one in front of
    // it (a ride is framed whole, its riders aboard it)
    const others: Vec3[] = [];
    if (kind !== 'ride') for (const id in f.entities) {
      const e = f.entities[id];
      if (id === f.id || !e || !nodeFor(w, id) || Math.hypot(e.p[0] - me.p[0], e.p[2] - me.p[2]) > OTHERS_NEAR) continue;
      others.push([e.p[0], e.p[1], e.p[2]]);
    }
    return { kind, members, things, company, others, goal, doing, ...(carrier ? { carrier } : {}), ...(rider ? { rider } : {}) };
  }

  /** For a check or a proof: the running shot, what changed it so far, and what the world says of the followed body. */
  readout(): Record<string, unknown> {
    const w = this.world, node = nodeFor(w, this.id), facts = node ? w.facts.of(node) : null, p = this.planner, eye = this.pose?.eye;
    return {
      shot: this.pose?.shot ?? null, reason: this.pose?.reason ?? null, successor: !!p.next,
      // (#5389: the viewer's hand, and whether the running shot is still the one it chose)
      hand: p.hand ? { az: p.hand.az, dist: p.hand.dist, holds: p.handHolds } : null, changes: { ...p.stats.changes }, moves: { ...p.stats.moves }, scored: p.stats.scored, decisions: p.stats.decisions,
      frameMs: this.frames ? this.spent / this.frames : 0, worstMs: this.worst, probes: this.visibility.work,
      facts, partners: node ? w.facts.partners(node) : [],
      map: { tiles: w.space.map.tiles.size, updates: w.space.stats.updates, room: eye ? w.space.map.roomAt(eye[0], eye[1], eye[2]) : 0 },
    };
  }

  /** The camera's step for this frame, on the shown world's clock: once a frame, before `subject`. */
  advance(f: PlanFrame): void { this.played = this.clock.step(f.tick * f.dt, f.step); }

  /** C21 fix round: a cut Broadcast showed `ago` seconds before this frame (its one cut clock): the planner's own cuts
   *  keep their spacing from it (planner.ts `noteCut`). */
  noteCut(ago: number): void { this.planner.noteCut(this.t - Math.max(0, ago)); }
  /** #7980: the view from `eye` is covered near the lens: the planner takes the subject from elsewhere. */
  screened(eye: Vec3): void { this.planner.screened(this.t, eye); }
  /** #7991: the places the subject filmed now is not filmed from (FollowPlanner.avoiding). */
  avoiding(places: readonly Vec3[]): void { this.planner.avoiding(places); }

  /** C21: a scene's turn (Broadcast) has no ride bounds and no room goal (`subject` sets both as a side effect). */
  asScene(): void { this.space.own = []; this.interior.goal = null; }

  /** The planner's answer for this frame from the camera at `eye`, looking at `look`; nothing is set on the page. */
  plan(f: PlanFrame, input: SubjectIn, eye: Vec3, look: Vec3): Pose {
    this.roots = f.roots;
    // the camera's time is the world's as the page plays it: it moves, and stands, as the subject is drawn to (#7588)
    const step = this.played;
    this.t += step; this.live = true;
    this.id = f.id;
    const t0 = performance.now();
    const pose = this.pose = this.planner.update(this.t, step, input, { eye, look, fov: f.fov, aspect: f.aspect, safe: f.box ? safeArea(f.box.width, f.box.height, f.box.insets) : null, sun: this.sunDir() });
    const ms = performance.now() - t0; this.spent += ms; this.frames++; this.worst = Math.max(this.worst, ms);
    return pose;
  }

  /** One frame: plan, and set the camera and the pivot. False when the followed body is not drawn (nothing is set). */
  frame(f: FollowFrame): boolean {
    this.advance(f);
    const input = this.subject(f);
    if (!input) { this.release(); return false; }
    const eye = f.camera.position, look = f.target;
    const pose = this.plan(f, input, [eye.x, eye.y, eye.z], [look.x, look.y, look.z]);
    eye.set(pose.eye[0], pose.eye[1], pose.eye[2]); look.set(pose.look[0], pose.look[1], pose.look[2]);
    f.camera.up.set(0, 1, 0); f.camera.lookAt(look);
    return true;
  }
}
