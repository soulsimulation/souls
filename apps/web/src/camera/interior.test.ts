import { test } from 'node:test';
import assert from 'node:assert/strict';
import { SpaceMap } from './space-map/space-map.ts';
import { SpaceWorkerState } from './space-map/space-map.worker.ts';
import type { MapNode } from './space-map/inputs.ts';
import { closeView, Interior, INTERIOR, planRoom, RoomPlans, unlike } from './interior.ts';
import { FollowPlanner, type Pose, type View } from './planner/planner.ts';
import type { SubjectIn, Vec3 } from './planner/subject.ts';

const Q = 2 ** 30;
const node = (id: string, kind: string, at: Vec3, extra: Partial<MapNode> = {}): MapNode =>
  ({ id, kind, parent: null, slot: null, pos: [at[0] * 1e6, at[1] * 1e6, at[2] * 1e6], rot: [Q, 0, 0, 0], ...extra });
const wall = (id: string, x: number, z: number, hx: number, hz: number) => node(id, 'eden:wall', [x, 0, z], { solids: [[0, 0, hx * 1000, hz * 1000, 0, 0, 2600, 1, 0]] });
/** A room 6 m by 5 m, x 0..6 and z 0..5, walled, its door in the west wall at z 1 to 2 (with `kitchen`, a room
 *  2.4 m by 2 m beyond its east wall, x 6.2..8.6, z 0..2, through a door at z 0.5 to 1.5; `table`, a box in its
 *  north-east corner). */
function house(kitchen = false, table = false): SpaceMap {
  const st = new SpaceWorkerState(), map = new SpaceMap(), east = kitchen ? [wall('e1', 6.1, 0.15, 0.1, 0.35), wall('e2', 6.1, 3.35, 0.1, 1.85)] : [wall('e', 6.1, 2.5, 0.1, 2.7)];
  const more = kitchen ? [node('k', 'eden:room', [0, 0, 0], { outline: [[6200, 0], [8600, 0], [8600, 2000], [6200, 2000]], fields: { 9: 2600 } }),
    wall('kn', 7.4, -0.1, 1.3, 0.1), wall('ks', 7.4, 2.1, 1.3, 0.1), wall('ke', 8.7, 1, 0.1, 1.2)] : [];
  const u = st.receive({ t: 'snapshot', s: { nodes: [node('world', 'souls:world', [0, 0, 0]),
    node('r', 'eden:room', [0, 0, 0], { outline: [[0, 0], [6000, 0], [6000, 5000], [0, 5000]], fields: { 9: 2600 } }),
    node('doors', 'eden:house', [0, 0, 0], { doorways: [[0, 1500, 90000, 1000, 2100], ...(kitchen ? [[6100, 1000, 90000, 1000, 2100]] : [])] }),
    ...(table ? [node('table', 'eden:table', [5.2, 0, 0.8], { solids: [[0, 0, 600, 600, 0, 0, 900, 1, 0]] })] : []),
    wall('n', 3, -0.1, 3.2, 0.1), wall('s', 3, 5.1, 3.2, 0.1), ...east, wall('w1', -0.1, 0.5, 0.1, 0.5), wall('w2', -0.1, 3.5, 0.1, 1.5), ...more], removed: [] } });
  if (u) map.apply(u);
  return map;
}
/** In by the door, across the room, a wait, and out again. */
const POINTS: [number, number][] = [[-10, 1.5], [4, 1.5], [4, 3.5], [4, 1.5], [-10, 1.5]];
function walk(t: number): Vec3 {
  let d = Math.max(0, t < 16 ? t : Math.max(16, t - 6)) * 1.4;
  for (let i = 0; i + 1 < POINTS.length; i++) {
    const [ax, az] = POINTS[i], [bx, bz] = POINTS[i + 1], len = Math.hypot(bx - ax, bz - az);
    if (d <= len) return [ax + ((bx - ax) * d) / len, 0, az + ((bz - az) * d) / len];
    d -= len;
  }
  return [-10, 0, 1.5];
}
function input(t: number): SubjectIn {
  const future: number[] = [];
  for (let s = 0.1; s <= 1 + 1e-9; s += 0.1) future.push(s, ...walk(t + s));
  return { kind: 'soul', members: [{ id: 'a', p: walk(t), future }] };
}

test('a room is planned once: its doorway, inset corners and a spot outside the door, each with the floor it sees', () => {
  const map = house(), r = map.roomAt(3, 1, 3), plans = new RoomPlans(map), p = plans.of(r)!;
  assert.equal(planRoom(map, r)!.size, 'room');
  assert.equal(p.doors.length, 1);
  assert.ok(Math.abs(p.doors[0].x) < 0.3 && Math.abs(p.doors[0].z - 1.5) < 0.3 && p.doors[0].nx > 0.9, JSON.stringify(p.doors));
  const corners = p.spots.filter((s) => s.kind === 'corner'), door = p.spots.find((s) => s.kind === 'door')!;
  assert.equal(corners.length, 4);
  for (const c of corners) assert.ok(c.floor > 0.3 && c.floor <= 1 && c.x > 0 && c.x < 6 && c.z > 0 && c.z < 5, JSON.stringify(c));
  assert.ok(door.x < 0 && door.floor > 0.2, JSON.stringify(door));
  assert.equal(plans.of(r), p);
  // an edit under the room plans it again
  map.apply({ tiles: [...map.tiles.values()], gone: [] });
  assert.notEqual(plans.of(r), p);
});

test('the vantage is chosen for where the Soul is going and the side it will face, sees the door, and keeps the door leaf out', () => {
  const map = house(), plans = new RoomPlans(map), r = map.roomAt(3, 1, 3), entry: [number, number, number] = [0.3, 0, 1.5];
  for (const [seat, front] of [[[4.5, 0, 4], Math.PI], [[1.5, 0, 4], 0]] as const) {
    const v = plans.choose(r, [...seat], entry, front)!, e = v.shot.anchor!;
    assert.ok(e[1] < 2.6 - INTERIOR.under + 1e-6 && e[1] >= INTERIOR.low, `${e}`);
    assert.ok(Math.hypot(e[0] - entry[0], e[2] - entry[2]) > INTERIOR.leaf, `door leaf: ${e}`);
    // on the side the Soul faces (Math.PI: toward the door's wall; 0: toward the east wall)
    assert.ok(Math.cos(Math.atan2(e[2] - seat[2], e[0] - seat[0]) - front) > 0, `${seat} ${front}: ${e}`);
    assert.ok(v.shot.fov > 45 && v.shot.fov <= INTERIOR.fov);
  }
});

test('a small room has no corner vantage; on the move its views are through its doorway, an eye-level hold inside, and last a high view', () => {
  const map = house(true), plans = new RoomPlans(map), k = map.roomAt(7.4, 1, 1), seat: [number, number, number] = [8, 0, 1.2];
  assert.equal(plans.of(k)!.size, 'tiny');
  assert.equal(plans.choose(k, seat, null, null), null);
  const d = plans.doorwayView(k, seat)!, n = plans.insideView(k, seat, null, Math.PI)!;
  assert.equal(d.kind, 'doorway');
  assert.ok(d.shot.anchor![0] < 6.1 && map.roomAt(d.shot.anchor![0], 1, d.shot.anchor![2]) === map.roomAt(3, 1, 3), `${d.shot.anchor}`);
  // inside: at eye level, in the room, as far from the Soul as the room gives, on its face side
  const e = n.shot.anchor!;
  assert.equal(n.kind, 'near');
  assert.ok(map.roomAt(e[0], 1, e[2]) === k && e[1] > 1.3 && e[1] < 1.6 && e[0] < 8 && Math.hypot(e[0] - 8, e[2] - 1.2) >= INTERIOR.nearMin, `${e}`);
  // the high view never looks down on the Soul by more than 45°: in a room this small it stands only where that fits
  const h = plans.highView(k, seat, Math.PI);
  if (h) { const q = h.shot.anchor!; assert.ok(Math.atan2(q[1] - INTERIOR.aim, Math.hypot(q[0] - 8, q[2] - 1.2)) <= INTERIOR.highDown + 1e-6, `${q}`); }
  assert.equal(plans.small(k, seat, null, null)!.kind, 'doorway');
  assert.equal(plans.small(k, seat, null, Math.PI, ['inside', 'doorway'])!.kind, 'near');
  // the drawn scene's word counts where the page gives one: a door it draws shut leaves the hold inside
  plans.look = (ax) => ax > 6.2;
  assert.equal(plans.small(k, seat, null, Math.PI)!.kind, 'near');
});

test('settled in a small room, the Soul gets a close hold at eye level on its face side, 0.8 to 1.4 m off', () => {
  const map = house(true), plans = new RoomPlans(map), k = map.roomAt(7.4, 1, 1);
  for (const [seat, front] of [[[7.8, 0, 1], Math.PI], [[7, 0, 0.6], Math.PI / 2], [[7.4, 0, 1.5], -Math.PI / 2]] as const) {
    const v = plans.nearView(k, [...seat], front, true)!, e = v.shot.anchor!, d = Math.hypot(e[0] - seat[0], e[2] - seat[2]);
    assert.equal(v.kind, 'near');
    assert.ok(map.roomAt(e[0], 1, e[2]) === k && Math.abs(e[1] - INTERIOR.closeEye) < 1e-6, `${e}`);
    assert.ok(d >= 0.8 - 1e-6 && d <= 1.4 + 1e-6, `${seat}: ${d}`);
    assert.ok(Math.cos(Math.atan2(e[2] - seat[2], e[0] - seat[0]) - front) >= Math.cos(75 * Math.PI / 180) - 1e-6, `face side: ${seat} ${e}`);
    assert.ok(v.shot.fov > 45 && v.shot.fov <= INTERIOR.nearFov, `${v.shot.fov}`);
  }
});

test('a Soul that goes into a small room for a thing in it is cut to once, when it has settled: the close hold, and held', () => {
  const map = house(true), interior = new Interior(map), planner = new FollowPlanner(map, null, interior), dt = 1 / 60;
  interior.goal = [7.8, 0, 1];
  // in by the west door, across the room, through the kitchen door to its seat at (7.8, 1), facing back west
  const pts: [number, number][] = [[-10, 1.5], [5, 1], [7.8, 1]];
  const at = (t: number): Vec3 => { let d = t * 1.4; for (let i = 0; i + 1 < pts.length; i++) { const [ax, az] = pts[i], [bx, bz] = pts[i + 1], l = Math.hypot(bx - ax, bz - az); if (d <= l) return [ax + ((bx - ax) * d) / l, 0, az + ((bz - az) * d) / l]; d -= l; } return [7.8, 0, 1]; };
  const inp = (t: number): SubjectIn => { const f: number[] = []; for (let s = 0.1; s <= 1 + 1e-9; s += 0.1) f.push(s, ...at(t + s)); return { kind: 'soul', members: [{ id: 'a', p: at(t), future: f, facing: Math.PI }] }; };
  let view: View = { eye: [-14, 2, 6], look: [-10, 1, 1.5], fov: 45, aspect: 16 / 9 };
  const cuts: { t: number; eye: Vec3; shot: string }[] = [];
  let last: Pose | null = null;
  for (let i = 0; i < 30 * 60; i++) {
    const t = i * dt, pose = planner.update(t, dt, inp(t), view);
    if (pose.cut) cuts.push({ t, eye: pose.eye, shot: pose.shot });
    assert.ok(pose.shot !== 'room-high', `a high view at ${t.toFixed(2)}`);
    view = { ...view, eye: pose.eye, look: pose.look }; last = pose;
  }
  // going into the house, then one cut in the kitchen
  const inKitchen = cuts.filter((c) => c.eye[0] > 6.2);
  assert.equal(inKitchen.length, 1, JSON.stringify(cuts));
  const e = inKitchen[0].eye, d = Math.hypot(e[0] - 7.8, e[2] - 1);
  assert.equal(inKitchen[0].shot, 'room-near');
  assert.ok(inKitchen[0].t > 12.7 && inKitchen[0].t < 15, `${inKitchen[0].t}`);
  assert.ok(Math.abs(e[1] - INTERIOR.closeEye) < 1e-6 && d >= 0.8 - 1e-6 && d <= 1.4 + 1e-6 && e[0] < 7.8, `${e}`);
  assert.deepEqual(last!.eye.map((n) => +n.toFixed(3)), e.map((n) => +n.toFixed(3)));
  assert.ok(last!.fov > 45 && last!.fov <= INTERIOR.nearFov);
});

test('a Soul that walks into a small room and stops is held at eye level from its face side, close, with no high view', () => {
  const map = house(true), planner = new FollowPlanner(map, null, new Interior(map)), dt = 1 / 60;
  // in by the west door, through the kitchen door, to a stop at (7.2, 1) facing on east (no thing reserved)
  const pts: [number, number][] = [[-10, 1.5], [5, 1], [7.2, 1]];
  const at = (t: number): Vec3 => { let d = t * 1.4; for (let i = 0; i + 1 < pts.length; i++) { const [ax, az] = pts[i], [bx, bz] = pts[i + 1], l = Math.hypot(bx - ax, bz - az); if (d <= l) return [ax + ((bx - ax) * d) / l, 0, az + ((bz - az) * d) / l]; d -= l; } return [7.2, 0, 1]; };
  const inp = (t: number): SubjectIn => { const f: number[] = []; for (let s = 0.1; s <= 1 + 1e-9; s += 0.1) f.push(s, ...at(t + s)); return { kind: 'soul', members: [{ id: 'a', p: at(t), future: f, facing: 0 }] }; };
  let view: View = { eye: [-14, 2, 6], look: [-10, 1, 1.5], fov: 45, aspect: 16 / 9 };
  const cuts: { t: number; eye: Vec3; shot: string }[] = [];
  let last: Pose | null = null;
  for (let i = 0; i < 34 * 60; i++) {
    const t = i * dt, pose = planner.update(t, dt, inp(t), view);
    if (pose.cut) cuts.push({ t, eye: pose.eye, shot: pose.shot });
    assert.ok(pose.shot !== 'room-high', `a high view at ${t.toFixed(2)}`);
    view = { ...view, eye: pose.eye, look: pose.look }; last = pose;
  }
  // into the kitchen, and at most once more when it has settled; never two cuts under the limiter's 8 s there
  const inKitchen = cuts.filter((c) => c.eye[0] > 6.2);
  assert.ok(inKitchen.length >= 1 && inKitchen.length <= 2, JSON.stringify(cuts));
  if (inKitchen.length === 2) assert.ok(inKitchen[1].t - inKitchen[0].t >= 8 - 1e-6, JSON.stringify(cuts));
  const e = last!.eye, d = Math.hypot(e[0] - 7.2, e[2] - 1);
  assert.equal(last!.shot, 'room-near');
  assert.ok(e[0] > 7.2 && e[1] > 1.3 && e[1] <= 1.75 && d >= INTERIOR.nearMin - 1e-6 && d <= 2, `${e}`);
  assert.ok(last!.fov < 70 && last!.fov >= 45, `${last!.fov}`);
});

test('another storey hides: its floor between the camera and the Soul is not seen through; on a flight the room changes as the Soul comes into the next floor\'s sight', () => {
  const st = new SpaceWorkerState(), map = new SpaceMap(), ring = [[0, 0], [6000, 0], [6000, 5000], [0, 5000]];
  map.apply(st.receive({ t: 'snapshot', s: { nodes: [node('world', 'souls:world', [0, 0, 0]), node('r', 'eden:room', [0, 0, 0], { outline: ring, fields: { 9: 2600 } }), node('r2', 'eden:room', [0, 2.9, 0], { outline: ring, fields: { 9: 2600 } })], removed: [] } })!);
  const plans = new RoomPlans(map), low = map.roomAt(3, 1, 3), up = map.roomAt(3, 4, 3);
  assert.ok(low && up && low !== up);
  // the map itself sees through (it holds no floor between storeys)
  assert.equal(map.sight(3, 1.5, 3, 4, 4.4, 4), 0);
  assert.equal(plans.floorBetween([3, 1.5, 3], 4, 4.4, 4), true);
  assert.equal(plans.shows([3, 1.5, 3], [4, 2.9, 4]), false);
  assert.equal(plans.shows([3, 1.5, 3], [4, 0, 4]), true);
  assert.equal(plans.shows([3, 4.4, 3], [4, 2.9, 4]), true);
  // on a flight up: the floor above once the head is through it (here from 1.35 m up); on a flight down: the floor below
  // once the legs are under it (here from 2 m up)
  assert.equal(map.roomAt(3, 1.25 + INTERIOR.midUp, 3), low);
  assert.equal(map.roomAt(3, 1.45 + INTERIOR.midUp, 3), up);
  assert.equal(map.roomAt(3, 2.1 + INTERIOR.midDown, 3), up);
  assert.equal(map.roomAt(3, 1.9 + INTERIOR.midDown, 3), low);
});

test('the close view stands on the face side at eye level, about 2 m off, clear of the table', () => {
  const map = house(false, true), r = map.roomAt(3, 1, 3);
  const v = closeView(map, r, [3, 0, 2.5], Math.PI / 2)!, e = v.shot.anchor!;
  assert.equal(v.kind, 'close');
  assert.ok(e[2] > 2.5 + 1.4 && Math.abs(Math.hypot(e[0] - 3, e[2] - 2.5) - 2.1) < 0.5 && Math.abs(e[1] - INTERIOR.closeEye) < 1e-6, `${e}`);
  // the Soul takes more of the frame than from the room's vantage
  assert.ok(share(v.shot, [3, 0, 2.5]) > 1.5 * share(new RoomPlans(map).choose(r, [3, 0, 2.5], null, null)!.shot, [3, 0, 2.5]));
  // by the table, facing it: the place in front of the Soul is beyond the table, or nothing stands
  const w = closeView(map, r, [4.2, 0, 1.2], 0);
  if (w) assert.ok(map.clearance(w.shot.anchor![0], 0.8, w.shot.anchor![2], 1) >= 0.25);
});
/** The share of the frame's height a 1.75 m Soul at `at` takes from shot `v`. */
const share = (v: { anchor?: Vec3 | null; fov: number }, at: Vec3) => 1.75 / (2 * Math.hypot(v.anchor![0] - at[0], v.anchor![1] - at[1] - 0.9, v.anchor![2] - at[2]) * Math.tan((v.fov * Math.PI) / 360));

test('settled, the Soul is given one close view from its face side, by a cut, and the camera holds it', () => {
  const map = house(), planner = new FollowPlanner(map, null, new Interior(map)), dt = 1 / 60;
  // in by the door to (3, 2.5), facing +z, and still from about 11 s to 30 s
  const at = (t: number): Vec3 => { const d = Math.min(t, 11) * 1.4; return d < 13 ? [-10 + d, 0, 1.5] : [3, 0, Math.min(2.5, 1.5 + (d - 13))]; };
  const inp = (t: number): SubjectIn => { const f: number[] = []; for (let s = 0.1; s <= 1 + 1e-9; s += 0.1) f.push(s, ...at(t + s)); return { kind: 'soul', members: [{ id: 'a', p: at(t), future: f, facing: Math.PI / 2 }] }; };
  let view: View = { eye: [-14, 2, 6], look: [-10, 1, 1.5], fov: 45, aspect: 16 / 9 };
  const cuts: { t: number; eye: Vec3 }[] = [];
  let last: Pose | null = null;
  for (let i = 0; i < 30 * 60; i++) {
    const t = i * dt, pose = planner.update(t, dt, inp(t), view);
    if (pose.cut) cuts.push({ t, eye: pose.eye });
    view = { ...view, eye: pose.eye, look: pose.look }; last = pose;
  }
  const close = cuts.filter((c) => c.t > 11);
  assert.equal(close.length, 1, JSON.stringify(cuts));
  const e = close[0].eye;
  assert.ok(e[2] > 3.5 && Math.hypot(e[0] - 3, e[2] - 2.5) < 3, `${e}`);
  assert.deepEqual(last!.eye.map((n) => +n.toFixed(3)), e.map((n) => +n.toFixed(3)));
});

test('going in and out are cuts; the camera stands in the room while the Soul is in it and never crosses a wall', () => {
  const map = house(), planner = new FollowPlanner(map, null, new Interior(map)), dt = 1 / 60;
  let view: View = { eye: [-14, 2, 6], look: [-10, 1, 1.5], fov: 45, aspect: 16 / 9 };
  const frames: (Pose & { t: number; p: Vec3 })[] = [];
  for (let i = 0; i < 40 * 60; i++) {
    const t = i * dt, pose = planner.update(t, dt, input(t), view);
    frames.push({ ...pose, t, p: walk(t) });
    view = { ...view, eye: pose.eye, look: pose.look };
  }
  const inRoom = (p: Vec3) => p[0] > 0 && p[0] < 6 && p[2] > 0 && p[2] < 5, cuts: number[] = [];
  for (let i = 1; i < frames.length; i++) {
    const f = frames[i], g = frames[i - 1];
    // a camera that changes sides of the wall does so only on a cut
    if (inRoom(f.eye) !== inRoom(g.eye)) assert.ok(f.cut, `crossed a wall without a cut at ${f.t.toFixed(2)}`);
    if (f.cut) cuts.push(f.t);
    // while the Soul is in the room the camera is too, or waits its turn at the limiter with the Soul in its sight (C12)
    const waits = cuts.length > 0 && f.t - cuts.at(-1)! < 8 && map.sight(f.eye[0], f.eye[1], f.eye[2], f.p[0], 1.5, f.p[2]) !== 1;
    if (inRoom(f.p) && inRoom(g.p) && !waits) { assert.ok(inRoom(f.eye), `outside at ${f.t.toFixed(2)}`); assert.equal(f.shot, 'room'); assert.ok(f.fov <= INTERIOR.fov && f.fov >= INTERIOR.tightFov); }
  }
  const sides = frames.filter((f, i) => i && inRoom(f.eye) !== inRoom(frames[i - 1].eye));
  assert.equal(sides.length, 2);
  // no two cuts nearer than the limiter's 8 s, unless the Soul was out of the camera's sight
  assert.ok(cuts.length >= 2);
  assert.equal(frames.at(-1)!.fov, 45);
  assert.deepEqual([planner.stats.changes.enter, planner.stats.changes.exit], [1, 1]);
});

test('a hall hands over to the ordinary shots while the Soul is still in it (C16), though a room\'s vantage is otherwise left only out of every room (C15)', () => {
  // a hall 24 m by 10 m, its door in the west wall; the Soul walks its length and stands at the far end
  const st = new SpaceWorkerState(), map = new SpaceMap();
  const u = st.receive({ t: 'snapshot', s: { nodes: [node('world', 'souls:world', [0, 0, 0]),
    node('r', 'eden:room', [0, 0, 0], { outline: [[0, 0], [24000, 0], [24000, 10000], [0, 10000]], fields: { 9: 4000 } }),
    node('doors', 'eden:house', [0, 0, 0], { doorways: [[0, 5000, 90000, 1000, 2100]] }),
    wall('n', 12, -0.1, 12.2, 0.1), wall('s', 12, 10.1, 12.2, 0.1), wall('e', 24.1, 5, 0.1, 5.2), wall('w1', -0.1, 2.25, 0.1, 2.25), wall('w2', -0.1, 7.75, 0.1, 2.25)], removed: [] } });
  if (u) map.apply(u);
  const at = (t: number): Vec3 => [Math.min(22, -8 + t * 1.4), 0, 5];
  const inp = (t: number): SubjectIn => { const future: number[] = []; for (let s = 0.1; s <= 1 + 1e-9; s += 0.1) future.push(s, ...at(t + s)); return { kind: 'soul', members: [{ id: 'a', p: at(t), future }] }; };
  const interior = new Interior(map), planner = new FollowPlanner(map, null, interior), dt = 1 / 60;
  assert.equal(interior.plans.of(map.roomAt(12, 1, 5))?.size, 'hall');
  let view: View = { eye: [-12, 2, 9], look: [-8, 1, 5], fov: 45, aspect: 16 / 9 }, last: Pose | null = null, room = 0;
  for (let i = 0; i < 45 * 60; i++) {
    const t = i * dt, pose = planner.update(t, dt, inp(t), view);
    if (pose.shot.startsWith('room')) room++;
    view = { ...view, eye: pose.eye, look: pose.look }; last = pose;
  }
  assert.ok(room > 60, 'the hall\'s vantage was taken as the Soul went in');
  assert.equal(planner.stats.changes.exit, 1, 'handed over once, in the hall');
  assert.ok(!last!.shot.startsWith('room'), last!.shot);
  const e = last!.eye;
  assert.ok(e[0] > 0 && e[0] < 24 && e[2] > 0 && e[2] < 10 && Math.hypot(e[0] - 22, e[2] - 5) < 12, `an ordinary shot inside the hall, near the Soul: ${e}`);
});

// #5840: rooms and stairs: no going in, room or out cut within 6 s of the last cut while the camera sees the Soul (R1),
// one out of sight 2 s is cut to all the same (R2), no cut to a like view (R3), one cut a walk (R4).
/** `n` rooms 4.8 m by 5 m in a row along x (room i from x 5i), each entered by a door in its west wall at z 2 to 3. */
function row(n: number): SpaceMap {
  const st = new SpaceWorkerState(), map = new SpaceMap(), nodes: MapNode[] = [node('world', 'souls:world', [0, 0, 0])], doors: number[][] = [];
  for (let i = 0; i < n; i++) {
    const x0 = i * 5;
    nodes.push(node('r' + i, 'eden:room', [0, 0, 0], { outline: [[x0 * 1000, 0], [(x0 + 4.8) * 1000, 0], [(x0 + 4.8) * 1000, 5000], [x0 * 1000, 5000]], fields: { 9: 2600 } }), wall('wa' + i, x0 - 0.1, 1, 0.1, 1), wall('wb' + i, x0 - 0.1, 4, 0.1, 1));
    doors.push([(x0 - 0.1) * 1000, 2500, 90000, 1000, 2100]);
  }
  nodes.push(wall('e', n * 5 - 0.1, 2.5, 0.1, 2.7), wall('n', n * 2.5, -0.1, n * 2.5 + 0.2, 0.1), wall('s', n * 2.5, 5.1, n * 2.5 + 0.2, 0.1), node('doors', 'eden:house', [0, 0, 0], { doorways: doors }));
  const u = st.receive({ t: 'snapshot', s: { nodes, removed: [] } });
  if (u) map.apply(u);
  return map;
}
/** A room 6 m by 5 m (door in the west wall at z 1 to 2) with a small room south of it, x 3..5.6, z -2.2..-0.2, through
 *  a doorway 1.4 m wide at x 3.6 to 5 that the room's vantage sees through. */
function alcove(): SpaceMap {
  const st = new SpaceWorkerState(), map = new SpaceMap();
  const u = st.receive({ t: 'snapshot', s: { nodes: [node('world', 'souls:world', [0, 0, 0]), node('r', 'eden:room', [0, 0, 0], { outline: [[0, 0], [6000, 0], [6000, 5000], [0, 5000]], fields: { 9: 2600 } }),
    node('a', 'eden:room', [0, 0, 0], { outline: [[3000, -2200], [5600, -2200], [5600, -200], [3000, -200]], fields: { 9: 2600 } }),
    node('doors', 'eden:house', [0, 0, 0], { doorways: [[0, 1500, 90000, 1000, 2100], [4300, -100, 0, 1400, 2100]] }),
    wall('n1', 1.7, -0.1, 1.9, 0.1), wall('n2', 5.6, -0.1, 0.6, 0.1), wall('s', 3, 5.1, 3.2, 0.1), wall('e', 6.1, 2.5, 0.1, 2.7), wall('w1', -0.1, 0.5, 0.1, 0.5), wall('w2', -0.1, 3.5, 0.1, 1.5),
    wall('aw', 2.9, -1.2, 0.1, 1.1), wall('ae', 5.7, -1.2, 0.1, 1.1), wall('as', 4.3, -2.3, 1.5, 0.1)], removed: [] } });
  if (u) map.apply(u);
  return map;
}
const route = (pts: [number, number][], speed = 1.4) => (t: number): Vec3 => {
  let d = Math.max(0, t) * speed;
  for (let i = 0; i + 1 < pts.length; i++) { const [ax, az] = pts[i], [bx, bz] = pts[i + 1], l = Math.hypot(bx - ax, bz - az); if (d <= l) return [ax + ((bx - ax) * d) / l, 0, az + ((bz - az) * d) / l]; d -= l; }
  const [x, z] = pts[pts.length - 1];
  return [x, 0, z];
};
/** Follow a Soul on `at` for `seconds`: the cuts (time, reason), the longest the map hid its head from the camera, and
 *  the planner's changes. */
function follow(map: SpaceMap, at: (t: number) => Vec3, seconds: number, start: Vec3, probe: ((ax: number, ay: number, az: number, bx: number, by: number, bz: number) => boolean) | null = null, facing?: number) {
  const planner = new FollowPlanner(map, probe, new Interior(map)), dt = 1 / 60, cuts: { t: number; reason: string }[] = [];
  let view: View = { eye: start, look: at(0), fov: 45, aspect: 16 / 9 }, hid = 0, blind = 0;
  for (let i = 0; i < seconds * 60; i++) {
    const t = i * dt, f: number[] = [];
    for (let s = 0.1; s <= 1 + 1e-9; s += 0.1) f.push(s, ...at(t + s));
    const pose = planner.update(t, dt, { kind: 'soul', members: [{ id: 'a', p: at(t), future: f, ...(facing === undefined ? {} : { facing }) }] }, view), p = at(t);
    hid = map.sight(pose.eye[0], pose.eye[1], pose.eye[2], p[0], 1.5, p[2]) === 1 ? hid + dt : 0; blind = Math.max(blind, hid);
    if (pose.cut) cuts.push({ t, reason: pose.reason });
    view = { ...view, eye: pose.eye, look: pose.look };
  }
  return { cuts, blind, changes: planner.stats.changes };
}

test('#5840: a Soul going through three rooms in 10 s gets at most two cuts, and is never out of sight over 2.3 s', () => {
  // in by the first room's door at about 5.7 s, through the second at 9.3 s, into the third at 12.9 s, and still there
  const { cuts, blind } = follow(row(3), route([[-8, 2.5], [13, 2.5]]), 22, [-12, 2, 6]);
  const first = cuts.find((c) => c.reason === 'enter')!;
  assert.ok(first, JSON.stringify(cuts));
  assert.ok(cuts.filter((c) => c.t >= first.t && c.t < first.t + 10).length <= 2, JSON.stringify(cuts));
  for (let i = 1; i < cuts.length; i++) assert.ok(cuts[i].t - cuts[i - 1].t >= 2, JSON.stringify(cuts));
  // R2: a cut held back while the camera sees the Soul is made once it has not seen it for 2 s
  assert.ok(blind <= 2.3, `out of sight ${blind.toFixed(2)} s`);
});

test('#5840: a Soul out of sight within 6 s of a cut is cut to within 2.3 s of being lost (a small room through a wall)', () => {
  // into the house and on through the kitchen door 3.8 s after the cut inside: the room's vantage cannot see the kitchen
  const { cuts, blind } = follow(house(true), route([[-10, 1.5], [0.5, 1.5], [5, 1], [7.4, 1]], 2), 20, [-14, 2, 6], null, 0);
  const enters = cuts.filter((c) => c.reason === 'enter');
  assert.equal(enters.length, 2, JSON.stringify(cuts));
  assert.ok(enters[1].t - enters[0].t < 6, JSON.stringify(cuts));
  assert.ok(blind <= 2.3, `out of sight ${blind.toFixed(2)} s`);
});

test('#5840: a small room entered 3 s after a cut: seen through its doorway, no cut before 6 s; hidden, cut 2 s after it is lost', () => {
  const at = route([[-10, 1.5], [0.5, 1.5], [4.3, 1], [4.4, -1.2]], 2.6), start: Vec3 = [-14, 2, 6];
  // seen: the room's vantage looks through the wide doorway at the Soul in the small room
  const seen = follow(alcove(), at, 20, start, () => true, -Math.PI / 2), [a, b] = seen.cuts.filter((c) => c.reason === 'enter');
  assert.ok(a && b && b.t - a.t >= 6 - 1e-6, JSON.stringify(seen.cuts));
  assert.equal(seen.blind, 0);
  // hidden: the drawn scene shows nothing past the doorway (here a door it draws shut). The Soul's centre is past it from
  // about 6.1 s (a hair later than its feet, at 5.99 s): the cut is made 2 s on, before the 6 s are up
  const shut = follow(alcove(), at, 20, start, (_ax, _ay, az, _bx, _by, bz) => !(bz < -0.25 && az > -0.1), -Math.PI / 2), [c, d] = shut.cuts.filter((x) => x.reason === 'enter');
  assert.ok(c && d && d.t - c.t < 6 && d.t > 7.9 && d.t < 8.4, JSON.stringify(shut.cuts));
});

test('#5840: a view is clearly unlike another at 30° round the Soul or 1.3 times the distance, and not under both', () => {
  const c: Vec3 = [0, 0, 0], at = (deg: number, d: number): Vec3 => [Math.cos(deg * Math.PI / 180) * d, 1.5, Math.sin(deg * Math.PI / 180) * d];
  assert.equal(unlike(at(0, 3), at(25, 3.4), c), false);
  assert.equal(unlike(at(0, 3), at(-29, 2.6), c), false);
  assert.equal(unlike(at(0, 3), at(31, 3), c), true);
  assert.equal(unlike(at(0, 3), at(0, 4.2), c), true);
});

test('#5840: an outdoor walk round a house, never going in, is filmed as before: no room cut, the same one cut at the same time', () => {
  const { cuts, changes } = follow(house(), route([[-8, -3], [8, -3], [8, 8], [-4, 8]]), 34, [-12, 2, -6]);
  // main at 30a18b27b: one cut, at 20.95 s, and these changes
  assert.deepEqual(cuts.map((c) => [+c.t.toFixed(2), c.reason]), [[20.95, 'cut']]);
  assert.deepEqual(changes, { start: 1, better: 3, cut: 1 });
});
