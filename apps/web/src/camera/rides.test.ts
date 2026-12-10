// Camera C10 (#5350): rides as subjects. The ride part of a subject from the world's facts and its course's places
// (as course-samples.ts posts them), the space map without the ride's own solids, and the planner on a balloon.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { coursePlaces, seatKey, type CourseAt } from '../v2-engine/course-samples.ts';
import { BLOCKED, CLEAR, SpaceMap } from './space-map/space-map.ts';
import { SpaceWorkerState } from './space-map/space-map.worker.ts';
import type { MapNode } from './space-map/inputs.ts';
import { FollowPlanner, type Pose, type View } from './planner/planner.ts';
import { BAND, DEG } from './planner/shots.ts';
import type { SubjectIn, Vec3 } from './planner/subject.ts';
import { ShownClock } from './shown-clock.ts';
import { CABIN, CAR_DOWN, CAR_REST, Carried, OwnSpace, ownHit, RidePlaces, rideSight, rideSpeed, rideSubject } from './rides.ts';
import type { Ride } from './world-facts.ts';

const Q = 2 ** 30;
const node = (id: string, kind: string, at: Vec3, extra: Partial<MapNode> = {}): MapNode =>
  ({ id, kind, parent: null, slot: null, pos: [at[0] * 1e6, at[1] * 1e6, at[2] * 1e6], rot: [Q, 0, 0, 0], ...extra });
const box = (id: string, x: number, z: number, hx: number, hz: number, h: number) => node(id, 'eden:wall', [x, 0, z], { solids: [[0, 0, hx * 1000, hz * 1000, 0, 0, h * 1000, 1, 0]] });
function mapOf(...nodes: MapNode[]): SpaceMap {
  const st = new SpaceWorkerState(), map = new SpaceMap();
  const u = st.receive({ t: 'snapshot', s: { nodes: [node('world', 'souls:world', [0, 0, 0]), ...nodes], removed: [] } });
  if (u) map.apply(u);
  return map;
}
const I = { p: [0, 0, 0] as Vec3, q: [1, 0, 0, 0] as [number, number, number, number] };
const ride = (id: string, hx: number, hz: number, h: number, more: Partial<Ride>): Ride =>
  ({ id, kind: `core/${id}@1`, slot: 0, moving: true, course: false, seat: false, box: { cx: 0, cz: 0, hx: hx * 1000, hz: hz * 1000, y0: 0, y1: h * 1000 }, pose: I, frame: I, ...more });
/** A course as the replica reads it: metres at seconds → µm at µs. */
const courseOf = (f: (t: number) => Vec3): CourseAt => (_c, t) => f(Number(t) / 1e6).map((v) => BigInt(Math.round(v * 1e6))).concat([0n, 0n, 0n]);
const ease = (u: number) => (u <= 0 ? 0 : u >= 1 ? 1 : u * u * (3 - 2 * u));
/** A balloon: `off` seconds on the ground, then up to 40 m in 20 s, drifting east 6 s after lift-off. */
const balloonAt = (t: number, off = 6): Vec3 => [2 * Math.max(0, t - off - 6) * ease((t - off - 6) / 5), 40 * ease((t - off) / 20), 0];

test('a thing on a course is framed whole round its own centre, with its future from its places', () => {
  const places = new RidePlaces();
  places.keep(coursePlaces(courseOf(balloonAt), [{ id: 'balloon', course: new Uint8Array(1) }], 0, 11_000_000));
  const r = rideSubject(ride('balloon', 2, 2, 24, { course: true }), places.held, 10_000_000, [0.5, balloonAt(10)[1] + 1, 0]);
  assert.ok(r.whole && r.carrier);
  assert.deepEqual(r.carrier.p.map((v) => +v.toFixed(3)), balloonAt(10).map((v) => +v.toFixed(3)), 'where its course has it now');
  const f = r.carrier.future!;
  assert.equal(f.length, 40, 'a second of future: as far as the places reach');
  assert.ok(Math.abs(f[f.length - 2] - balloonAt(11)[1]) < 1e-3, 'the climb is in the forecast');
  assert.equal(r.things![0].height, 24);
  // its bounds: where it was placed (where the map has its solids) and where it is now, wide as a drawn balloon
  assert.equal(r.own.length, 2);
  assert.ok(ownHit(r.own, 6, balloonAt(10)[1] + 10, 0) && !ownHit(r.own, 12, balloonAt(10)[1] + 10, 0));
});

test('a small ride that stands is framed whole and still; on a large one the subject is the cabin', () => {
  const none = new Map<string, number[]>();
  const carousel = rideSubject(ride('carousel', 3.2, 3.2, 4, { seat: true, slot: 2 }), none, 0, [3.5, 0.6, 0]);
  assert.ok(carousel.whole);
  assert.deepEqual(carousel.carrier, { p: [0, 0, 0] });
  const wheel = rideSubject(ride('wheel', 15, 1.2, 32, { seat: true, slot: 5 }), none, 0, [15, 17, 0]);
  assert.ok(!wheel.whole && !wheel.carrier);
  assert.deepEqual(wheel.things, [{ id: seatKey('wheel', 5), p: [15, 17, 0], radius: CABIN.radius, height: CABIN.height }]);
});

test("the ride's own solids are no wall in the map; another wall still is", () => {
  const map = mapOf(box('wheel', 0, 0, 15, 1.2, 32), box('wall', 0, -22, 10, 0.3, 6)), space = new OwnSpace(map);
  assert.equal(map.sight(0, 3, 8, 0, 3, -4), BLOCKED, 'the map alone: the wheel stands in the way');
  space.own = rideSubject(ride('wheel', 15, 1.2, 32, { seat: true }), new Map(), 0, [0, 2, 0]).own;
  assert.equal(space.sight(0, 3, 8, 0, 3, -4), CLEAR, 'through the ride');
  assert.equal(space.sight(0, 3, 8, 0, 3, -28), BLOCKED, 'the wall behind it still blocks');
  assert.ok(map.clearance(0, 3, 2, 1.5) < 1.5 && space.clearance(0, 3, 2, 1.5) === 1.5, 'beside the ride is free space');
  assert.ok(space.clearance(0, 3, -21.5, 1.5) < 0.5, 'beside the other wall is not');
});

type Frame = Pose & { t: number; p: Vec3; c: Vec3 };
/** The planner at 60 frames a second on a balloon ride: a Soul walks up, is aboard from `board` seconds, and the
 *  stream posts the course's places a part at a time, 0.8 s ahead of what is shown. */
function fly(seconds: number, board: number): { frames: Frame[]; planner: FollowPlanner } {
  const facts = ride('balloon', 2, 2, 24, { course: true }), where = (t: number) => balloonAt(t, board + 6), at = courseOf(where);
  const space = new OwnSpace(mapOf(box('balloon', 0, 0, 2, 2, 24), box('house', -14, -14, 5, 5, 6))), planner = new FollowPlanner(space), places = new RidePlaces();
  const rider = (t: number): Vec3 => t < board ? [Math.min(-0.5, -0.5 - 1.4 * (board - 1 - t)), 0, 0.3] : [where(t)[0] + 0.5, where(t)[1] + 1, 0.3];
  const frames: Frame[] = [], dt = 1 / 60;
  let view: View = { eye: [-9, 5, 8], look: [0, 1, 0], fov: 45, aspect: 16 / 9 }, posted = -1;
  for (let i = 0; i < seconds * 60; i++) {
    const t = i * dt, p = rider(t), future: number[] = [];
    if (t - posted >= 0.25) { places.keep(coursePlaces(at, [{ id: 'balloon', course: new Uint8Array(1) }], Math.max(0, posted + 0.8) * 1e6, (t + 0.8) * 1e6)); posted = t; }
    for (let s = 0.1; s <= 0.801; s += 0.1) future.push(s, ...rider(t + s));
    let input: SubjectIn = { kind: 'soul', members: [{ id: 'a', p, future }] };
    space.own = [];
    if (t >= board) { const r = rideSubject(facts, places.held, t * 1e6, p); space.own = r.own; input = { kind: 'ride', members: input.members, things: r.things, carrier: r.carrier }; }
    const pose = planner.update(t, dt, input, view);
    frames.push({ ...pose, t, p, c: where(t) });
    view = { ...view, eye: pose.eye, look: pose.look };
  }
  return { frames, planner };
}
const flat = (f: Frame) => Math.hypot(f.eye[0] - f.c[0], f.eye[2] - f.c[2]);
const down = (f: Frame) => Math.atan2(f.eye[1] - f.look[1], Math.hypot(f.eye[0] - f.look[0], f.eye[2] - f.look[2]));

test('a balloon ride: the camera draws back, then travels with the balloon from outside it, level or above, steadily', () => {
  const { frames } = fly(42, 5);
  // boarding is a far change of size: the executor (C09) may answer it with its one cut to the wide shot; none after
  const cuts = frames.filter((f) => f.cut);
  assert.ok(cuts.length <= 1 && cuts.every((f) => f.t >= 5 && f.t < 7), `no cut but at boarding (${cuts.map((f) => f.t.toFixed(1)).join(', ')})`);
  let jolt = 0;
  for (let i = 2; i < frames.length; i++) {
    const a = frames[i - 2], b = frames[i - 1], c = frames[i];
    if (b.cut || c.cut) continue;
    jolt = Math.max(jolt, Math.hypot(...[0, 1, 2].map((k) => (c.eye[k] - b.eye[k]) * 60 - (b.eye[k] - a.eye[k]) * 60)));
  }
  assert.ok(jolt < 0.5, `no step in the camera's velocity (largest ${jolt.toFixed(2)} m/s)`);
  // in flight (the balloon leaves the ground at 11 s; the camera has drawn back by 24 s)
  const flight = frames.filter((f) => f.t >= 24);
  const ds = flight.map(flat);
  assert.ok(Math.min(...ds) > 7.3, `outside the ride (nearest ${Math.min(...ds).toFixed(1)} m)`);
  assert.ok(Math.max(...ds) - Math.min(...ds) < 0.5, `no jutting in and out: the distance holds (${Math.min(...ds).toFixed(2)} to ${Math.max(...ds).toFixed(2)} m)`);
  for (const f of flight) {
    assert.ok(f.eye[1] >= f.c[1] + 7 - 0.5, `level with the ride's middle or above at ${f.t.toFixed(1)} s`);
    assert.ok(down(f) > 2 * DEG && down(f) < 25 * DEG, `looks slightly down at ${f.t.toFixed(1)} s (${(down(f) / DEG).toFixed(0)}°)`);
  }
  assert.ok(flight.at(-1)!.eye[1] > 40 && flight.every((f) => f.high), 'it climbed with the balloon, far over the eye-level band, on purpose');
  assert.ok(flight.at(-1)!.eye[1] - flight.at(-1)!.c[1] > BAND.high);
  // the rider stays inside the frame all the way, boarding included (the look point rises as the camera draws back)
  for (const f of frames.filter((x) => x.t >= 5)) {
    const d = Math.hypot(f.eye[0] - f.p[0], f.eye[1] - f.p[1] - 1.6, f.eye[2] - f.p[2]), toHead = Math.atan2(f.p[1] + 1.6 - f.eye[1], Math.hypot(f.eye[0] - f.p[0], f.eye[2] - f.p[2]));
    assert.ok(d > 0 && Math.abs(toHead + down(f)) < 0.8 * 22.5 * DEG, `head well inside the frame at ${f.t.toFixed(1)} s`);
  }
});

test('take-off is handed over as the balloon leaves, not after it has drawn away', () => {
  const { frames, planner } = fly(14, 0);
  const first = frames.find((f) => f.shot !== 'hold');
  assert.ok(first && first.c[1] < 0.75, `a travelling shot before the balloon is 0.75 m up (at ${first?.t.toFixed(1)} s, ${first?.c[1].toFixed(2)} m)`);
  assert.ok((planner.stats.changes.ahead ?? 0) >= 1 && !planner.stats.changes.cut && !planner.stats.changes.stuck);
});

// ---- the follow-up to C10: the camera's clock on a ride, a ride at rest framed for its rider, no climb at boarding

/** The planner as follow-page.ts feeds it: the ride subject by what `Carried` says (at rest: the rider, a Soul), and on
 *  a ride the camera's time from `ShownClock`. `world(i)`: the moment the page shows at frame i (60 frames a second);
 *  `rider(t)`: the body's feet at a world time; `board`: aboard from then; `places`: the course's places, if any. */
function film(o: { frames: number; facts: Ride; rider: (t: number) => Vec3; board?: number; world?: (i: number) => number; course?: (t: number) => Vec3; space?: OwnSpace; facing?: number; real?: boolean; view?: View; spent?: number; car?: boolean }): Frame[] {
  const space = o.space ?? new OwnSpace(new SpaceMap()), planner = new FollowPlanner(space), places = new RidePlaces(), carried = new Carried(), clock = new ShownClock();
  const world = o.world ?? ((i: number) => i / 60), out: Frame[] = [], dt = 1 / 60;
  if (o.course) places.keep(coursePlaces(courseOf(o.course), [{ id: o.facts.id, course: new Uint8Array(1) }], 0, (world(o.frames) + 1) * 1e6));
  let view: View = o.view ?? { eye: [-6, 2, 6], look: [0, 1, 0], fov: 45, aspect: 16 / 9 }, t = 0;
  for (let i = 0; i < o.frames; i++) {
    const now = world(i), p = o.rider(now), future: number[] = [], played = clock.step(now, dt);
    for (let s = 0.1; s <= 0.601; s += 0.1) future.push(s, ...o.rider(now + s));
    let input: SubjectIn = { kind: 'soul', members: [{ id: 'a', p, future, facing: o.facing ?? null }] };
    space.own = [];
    if (now >= (o.board ?? 0)) {
      const r = rideSubject(o.facts, places.held, now * 1e6, p, carried.update(o.facts.id, now, p, future, rideSpeed(o.facts, places.held, now * 1e6)), o.car);
      space.own = r.own; input = { kind: r.rest ? 'soul' : 'ride', members: input.members, things: r.things, ...(r.carrier ? { carrier: r.carrier } : {}), ...(r.rider ? { rider: r.rider } : {}) };
    }
    const step = input.kind === 'ride' && !o.real ? played : dt;
    t += step;
    // (a cut made at `spent` seconds, for whatever reason: the limiter has none to give for 8 s)
    if (o.spent !== undefined && i === Math.round(o.spent * 60)) (planner as unknown as { rig: { cuts: { record(t: number): void } } }).rig.cuts.record(t);
    const pose = planner.update(t, step, input, view);
    out.push({ ...pose, t: i * dt, p, c: o.course ? o.course(now) : p });
    view = { ...view, eye: pose.eye, look: pose.look };
  }
  return out;
}
/** The most the camera's distance to its rider changed within 0.3 s with no cut (the reel's jolt is 0.5 m). */
function jolt(frames: Frame[]): number {
  const far = (f: Frame) => Math.hypot(f.eye[0] - f.p[0], f.eye[1] - f.p[1] - 1, f.eye[2] - f.p[2]);
  let most = 0;
  for (let i = 0; i < frames.length; i++) for (let j = i - 1; j >= 0 && j > i - 18 && !frames[j + 1].cut; j--) most = Math.max(most, Math.abs(far(frames[i]) - far(frames[j])));
  return most;
}
/** The most the camera rose over its rider within any two seconds with no cut in them (the reel's forced climb is 2 m). */
function climb(frames: Frame[]): number {
  let most = 0;
  for (let i = 0; i < frames.length; i++) {
    for (let j = i - 1; j >= 0 && j >= i - 120 && !frames[j + 1].cut; j--) most = Math.max(most, (frames[i].eye[1] - frames[i].p[1]) - (frames[j].eye[1] - frames[j].p[1]));
  }
  return most;
}
const size = (f: Frame, tall = 1.62) => tall / (2 * Math.tan((45 * DEG) / 2) * Math.hypot(f.eye[0] - f.p[0], f.eye[1] - f.p[1] - 1, f.eye[2] - f.p[2]));

test("the camera's clock on a ride is the world's as the page plays it: the page's clock stalls and catches up, the camera keeps its place by the rider", () => {
  // a balloon drifting at 6 m/s, 60 m up; the page's clock stands 0.15 s at the end of every half-second part, then runs double
  const drift = (t: number): Vec3 => [6 * t, 60, 0], rider = (t: number): Vec3 => [6 * t + 0.5, 61, 0.3];
  const world = (i: number) => { const t = i / 60, part = Math.floor(t / 0.5), u = t - part * 0.5; return part * 0.5 + (u < 0.15 ? 0 : ((u - 0.15) * 0.5) / 0.35); };
  const sway = (real: boolean) => {
    const frames = film({ frames: 20 * 60, facts: ride('balloon', 2, 2, 6, { course: true }), rider, course: drift, world, real, view: { eye: [-4, 64, -9], look: [0.5, 62, 0.3], fov: 45, aspect: 16 / 9 } }).filter((f) => f.t >= 8);
    const along = frames.map((f) => f.eye[0] - f.p[0]);
    return Math.max(...along) - Math.min(...along);
  };
  assert.ok(sway(false) < 0.05, `on the world's clock the camera stays by its rider (it moves ${sway(false).toFixed(3)} m against it)`);
  assert.ok(sway(true) > 0.3, `on the frames' clock it sways against the rider (${sway(true).toFixed(2)} m): what the reel counted`);
  const clock = new ShownClock();
  assert.equal(clock.step(10, 0.016), 0.016, 'the first frame takes its own step');
  assert.equal(clock.step(10, 0.016), 0, 'the world stood: so does the camera');
  assert.ok(Math.abs(clock.step(10.04, 0.016) - 0.04) < 1e-9, 'the world caught up: so does the camera');
  assert.equal(clock.step(500, 0.016), 0.016, "a moved clock (a seek) is not a step: the frame's own");
});

test('a climbing balloon keeps the camera at its height by the ride: it does not hang low until the climb ends', () => {
  // on the ground 6 s, then straight up at 6 m/s for 10 s, then it stands in the air
  const up = (t: number): Vec3 => [0, 6 * Math.min(10, Math.max(0, t - 6)), 0], rider = (t: number): Vec3 => [0.5, up(t)[1] + 1, 0.3];
  const frames = film({ frames: 26 * 60, facts: ride('balloon', 2, 2, 6, { course: true }), rider, course: up, view: { eye: [-5, 2, -7], look: [0.5, 1, 0.3], fov: 45, aspect: 16 / 9 } });
  const over = (t: number) => { const f = frames[Math.round(t * 60)]; return f.eye[1] - f.c[1]; };
  assert.ok(Math.abs(over(13) - over(25)) < 1, `as high over the ride in the climb as after it (${over(13).toFixed(2)} m and ${over(25).toFixed(2)} m)`);
  assert.ok(climb(frames) < 2, `the end of the climb is no forced climb (${climb(frames).toFixed(2)} m in 2 s)`);
});

test('Carried: a ride carries its rider from 0.3 m/s, and is at rest again after a second under 0.15 m/s', () => {
  const c = new Carried();
  assert.equal(c.update('boat', 0, [0, 0, 0], [0.5, 0.02, 0, 0]), false, 'a moored boat rocks');
  assert.equal(c.update('boat', 0.1, [0, 0, 0], [0.5, 0.5, 0, 0]), true, 'its future has it leave: carried before it shows');
  assert.equal(c.update('boat', 0.2, [0.1, 0, 0], [0.5, 0.11, 0, 0]), true, 'slow for a moment: still under way');
  assert.equal(c.update('boat', 1.3, [0.1, 0, 0], [0.5, 0.11, 0, 0]), false, 'at rest again');
  // without a future: from how far it went
  assert.equal(c.update('wheel', 5, [0, 0, 0]), false);
  assert.equal(c.update('wheel', 5.25, [0, 0.3, 0]), true);
  // the ride's own speed, where the page holds its places, is the word: a Soul walking to its seat is not carried
  assert.equal(c.update('carousel', 9, [0, 0, 0], [0.5, 0.7, 0, 0], 0), false);
  assert.equal(c.update('carousel', 9.1, [0, 0, 0], [0.5, 0, 0, 0], 1.6), true);
});

test("rideSpeed: a ride's speed from its course's places, a standing ride's from its rider's seat's", () => {
  const places = new RidePlaces(), turn = (t: number): Vec3 => t < 10 ? [3, 0.6, 0] : [3 * Math.cos((t - 10) * 0.5), 0.6, 3 * Math.sin((t - 10) * 0.5)];
  places.keep(coursePlaces(courseOf((t) => [2 * Math.max(0, t - 5), 0, 0]), [{ id: 'boat', course: new Uint8Array(1) }], 0, 12e6));
  places.keep(coursePlaces(courseOf(turn), [{ id: 'carousel', seats: { 2: new Uint8Array(1) } }], 0, 20e6));
  const boat = ride('boat', 4, 1.3, 9, { course: true }), carousel = ride('carousel', 3.2, 3.2, 4, { seat: true, slot: 2 });
  assert.equal(rideSpeed(boat, places.held, 2e6), 0, 'moored');
  assert.ok(Math.abs(rideSpeed(boat, places.held, 8e6)! - 2) < 1e-6, 'under way at 2 m/s');
  assert.ok(rideSpeed(boat, places.held, 4.8e6)! > 0, 'its leaving is seen half a second before');
  assert.equal(rideSpeed(carousel, places.held, 5e6), 0, 'the carousel stands');
  assert.ok(Math.abs(rideSpeed(carousel, places.held, 15e6)! - 1.5) < 0.02, 'it turns: the horse goes at 1.5 m/s');
  assert.equal(rideSpeed(ride('wheel', 15, 1.2, 32, { seat: true, slot: 1 }), places.held, 5e6), null, 'no places of it: not known');
});

test('rideSight: at rest only what is at the rider\'s place and what is thin lets a look through; a sail hides', () => {
  const own = [{ x: 0, z: 0, r: 5, y0: 0, y1: 9 }], near = [{ x: -2, z: 0, r: 1.6, y0: 0, y1: 3 }], a: Vec3 = [-2, 2, 8], b: Vec3 = [-2, 1.6, 1.9];
  const scene = (walls: { z: number; x0: number; x1: number }[]) => (p: Vec3, q: Vec3) => {
    let best = Infinity;
    for (const w of walls) { const u = (w.z - p[2]) / (q[2] - p[2]); if (u > 0 && u < 1) { const x = p[0] + (q[0] - p[0]) * u; if (x >= w.x0 && x <= w.x1) best = Math.min(best, u * Math.hypot(q[0] - p[0], q[1] - p[1], q[2] - p[2])); } }
    return best;
  };
  assert.ok(rideSight(scene([]), own, near, a, b), 'nothing between');
  assert.ok(rideSight(scene([{ z: 4, x0: -2.05, x1: -1.95 }]), own, near, a, b), "a shroud of the boat's own between: thin, no cover");
  assert.ok(!rideSight(scene([{ z: 4, x0: -4, x1: 1 }]), own, near, a, b), "the boat's own sail between: the rider is hidden");
  assert.ok(rideSight(scene([{ z: 4, x0: -4, x1: 1 }]), own, own, a, b), 'under way the whole ride is the subject: none of it hides');
  assert.ok(!rideSight(scene([{ z: 7, x0: -2.05, x1: -1.95 }]), own, near, a, b), "a post that is not the ride's hides, as before");
  assert.ok(rideSight(scene([{ z: 1.95, x0: -4, x1: 1 }]), own, near, a, [-2, 1.6, 1.0]), "what is at the rider's own place (the cockpit's side) does not");
});

test('a ride at rest is framed for its rider: near, from a side that shows the rider; whole when it travels', () => {
  // a sailboat at its pontoon, 8 m long with a 9 m mast; the sailor sits aft facing +x; it leaves at 14 s at 2 m/s
  const boat = ride('boat', 4, 1.3, 9, { course: true }), leave = 14;
  const at = (t: number): Vec3 => [2 * Math.max(0, t - leave) * ease((t - leave) / 3), 0, 0], rider = (t: number): Vec3 => [at(t)[0] - 2, 0.6, 0.2];
  const r = rideSubject(boat, new Map(), 0, rider(0), false);
  assert.ok(r.rest && !r.carrier && !r.whole, 'at rest the subject is the rider');
  assert.deepEqual(r.things!.map((x) => [x.radius, x.height]), [[CABIN.radius, 1.75]], "the rider's own place, no taller than the rider: the mast sets no distance");
  assert.ok(ownHit(r.near!, -2, 1.5, 0.5) && !ownHit(r.near!, 1.5, 4, 0), "a look may pass through the rider's place, not through the sail");
  assert.ok(ownHit(r.own, 1.5, 4, 0), 'the map still counts none of the boat as a wall');
  const frames = film({ frames: 30 * 60, facts: boat, rider, course: at, facing: 0, view: { eye: [-14, 4, 12], look: [-2, 1, 0], fov: 45, aspect: 16 / 9 } });
  const moored = frames.filter((f) => f.t >= 6 && f.t < leave - 1), away = frames.filter((f) => f.t >= 26);
  for (const f of moored) {
    assert.ok(size(f) >= 0.12, `the rider is ${size(f).toFixed(2)} of the frame's height at ${f.t.toFixed(1)} s`);
    if (f.t >= 10) assert.ok(Math.abs(Math.atan2(f.eye[2] - f.p[2], f.eye[0] - f.p[0])) <= 120 * DEG, `not from behind the rider at ${f.t.toFixed(1)} s`);
    assert.ok(f.eye[1] - f.p[1] <= BAND.high + 0.01 && !f.high, 'at eye level');
  }
  // (the view Follow began from is 18 m off: the widest framing, 9.8 m, would be the nearest to it)
  assert.ok(Math.min(...moored.map((f) => size(f))) > 0.25, `near enough to read (${Math.min(...moored.map((f) => size(f))).toFixed(2)})`);
  for (const f of away) assert.ok(Math.hypot(f.eye[0] - f.c[0], f.eye[2] - f.c[2]) > 4 + 0.9, `under way it is framed whole, from outside it, at ${f.t.toFixed(1)} s`);
  assert.ok(climb(frames) < 2, `leaving is no forced climb (${climb(frames).toFixed(2)} m in 2 s)`);
  // with no cut to be had as the boat leaves (one was made a second before), the camera draws back to the whole
  // boat gently: by its rider it never opens half a metre in 0.3 s (the reel's jolt)
  const slow = film({ frames: 30 * 60, facts: boat, rider, course: at, facing: 0, view: { eye: [-14, 4, 12], look: [-2, 1, 0], fov: 45, aspect: 16 / 9 }, spent: 12.5 }).filter((f) => f.t >= 1);
  assert.ok(!slow.some((f) => f.cut) && Math.hypot(slow.at(-1)!.eye[0] - slow.at(-1)!.c[0], slow.at(-1)!.eye[2] - slow.at(-1)!.c[2]) > 4 + 0.9, 'no cut, and it is framed whole in the end');
  assert.ok(jolt(slow) < 0.5, `no jolt by the rider (${jolt(slow).toFixed(2)} m in 0.3 s)`);
});

test('a rider the page draws sat in an open car is looked at from above the car\'s side, and getting in is no forced climb', () => {
  // a cable car's cabin standing 30 m out from its station; a Soul walks up, and from 5 s sits in it, 0.35 m lower
  const station = ride('station', 2, 2, 5, { seat: true, slot: 1 }), board = 5;
  const rider = (t: number): Vec3 => t < board ? [30 - 1.4 * (board - t), 0, 0] : [30, -0.35, 0];
  assert.deepEqual(rideSubject(station, new Map(), 0, rider(9), false, true).rider, { down: CAR_REST }, 'at rest, and in a car: from higher still');
  assert.deepEqual(rideSubject(station, new Map(), 0, rider(9), true, true).rider, { down: CAR_DOWN }, 'and when its cabin travels');
  assert.deepEqual(rideSubject(station, new Map(), 0, rider(9), false).rider, { down: 0 }, 'drawn in no car (a basket, a horse): eye level');
  const run = (spent?: number) => film({ frames: 30 * 60, facts: station, rider, board, facing: 0, view: { eye: [20, 2, 6], look: [24, 1, 0], fov: 45, aspect: 16 / 9 }, spent, car: true });
  for (const frames of [run(), run(4)]) {
    const down = (f: Frame) => Math.atan2(f.eye[1] - f.p[1] - 1, Math.hypot(f.eye[0] - f.p[0], f.eye[2] - f.p[2])) / DEG;
    for (const f of frames.filter((x) => x.t >= 22)) {
      assert.ok(down(f) > 25 && down(f) < 45 && f.high, `looks into the car from above at ${f.t.toFixed(1)} s (${down(f).toFixed(0)}°)`);
      assert.ok(size(f, 1.2) >= 0.12, `the seated rider is ${size(f, 1.2).toFixed(2)} of the frame's height`);
      assert.ok(Math.abs(Math.atan2(f.eye[2] - f.p[2], f.eye[0] - f.p[0])) <= 120 * DEG, 'not from behind it');
    }
    assert.ok(climb(frames) < 2, `getting in is no forced climb (${climb(frames).toFixed(2)} m in 2 s)`);
    assert.ok(jolt(frames.filter((f) => f.t >= board + 0.5)) < 0.5, `and no jolt (${jolt(frames.filter((f) => f.t >= board + 0.5)).toFixed(2)} m in 0.3 s)`);
  }
});

test('getting on a ride is never a forced climb: a turning carousel is taken up by a cut, or with no cut to be had by a rise no faster than the rig moves', () => {
  // a carousel 8 m across under a 6 m canopy that turns once in 12 s; a Soul walks up and is on a horse (3 m out, 0.6 m up) from 5 s
  const carousel = ride('carousel', 4, 4, 6, { seat: true, slot: 2 }), board = 5;
  const rider = (t: number): Vec3 => t < board ? [-3 - 1.4 * (board - t), 0, 0] : [-3 * Math.cos(((t - board) * 2 * Math.PI) / 12), 0.6, -3 * Math.sin(((t - board) * 2 * Math.PI) / 12)];
  const run = (spent?: number) => film({ frames: 24 * 60, facts: carousel, rider, board, space: new OwnSpace(mapOf(box('carousel', 0, 0, 4, 4, 6))), view: { eye: [-14, 2, 6], look: [-10, 1, 0], fov: 45, aspect: 16 / 9 }, spent });
  const free = run(), cuts = free.filter((f) => f.cut);
  assert.ok(free.some((f) => f.t > board + 6 && f.shot === 'hold' && Math.hypot(f.eye[0], f.eye[2]) > 4), 'the turning carousel is framed whole, from outside it');
  assert.ok(climb(free) < 2, `no forced climb at boarding (${climb(free).toFixed(2)} m in 2 s)`);
  assert.ok(cuts.length <= 1 && cuts.every((f) => f.t >= board - 0.7 && f.t < board + 2), `at most the one cut, at boarding (${cuts.map((f) => f.t.toFixed(1)).join(', ')})`);
  // a cut was made a second before (the limiter has none to give): the camera goes up to the ride's view slowly
  const spent = run(4);
  assert.ok(!spent.some((f) => f.cut), 'no cut');
  assert.ok(climb(spent) < 2, `no forced climb with the cuts spent (${climb(spent).toFixed(2)} m in 2 s)`);
  assert.ok(spent.some((f) => f.t > board + 6 && f.shot === 'hold' && Math.hypot(f.eye[0], f.eye[2]) > 4), 'and the carousel is still framed whole');
});
