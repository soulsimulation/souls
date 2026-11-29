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
import { CABIN, OwnSpace, ownHit, RidePlaces, rideSubject } from './rides.ts';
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
