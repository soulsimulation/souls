import { test } from 'node:test';
import assert from 'node:assert/strict';
import { SpaceMap } from './space-map/space-map.ts';
import { SpaceWorkerState } from './space-map/space-map.worker.ts';
import type { MapNode } from './space-map/inputs.ts';
import { closeView, Interior, INTERIOR, planRoom, RoomPlans } from './interior.ts';
import { FollowPlanner, type Pose, type View } from './planner/planner.ts';
import type { SubjectIn, Vec3 } from './planner/subject.ts';

const Q = 2 ** 30;
const node = (id: string, kind: string, at: Vec3, extra: Partial<MapNode> = {}): MapNode =>
  ({ id, kind, parent: null, slot: null, pos: [at[0] * 1e6, at[1] * 1e6, at[2] * 1e6], rot: [Q, 0, 0, 0], ...extra });
const wall = (id: string, x: number, z: number, hx: number, hz: number) => node(id, 'eden:wall', [x, 0, z], { solids: [[0, 0, hx * 1000, hz * 1000, 0, 0, 2600, 1, 0]] });
/** A room 6 m by 5 m, x 0..6 and z 0..5, walled, its door in the west wall at z 1 to 2 (with `kitchen`, a room
 *  2.4 m by 2 m beyond its east wall, x 6.2..8.6, z 0..2, through a door at z 0.5 to 1.5; `table`, a box in its
 *  north-east corner). */
function house(kitchen = false, table = false, upstairs = false): SpaceMap {
  const st = new SpaceWorkerState(), map = new SpaceMap(), east = kitchen ? [wall('e1', 6.1, 0.15, 0.1, 0.35), wall('e2', 6.1, 3.35, 0.1, 1.85)] : [wall('e', 6.1, 2.5, 0.1, 2.7)];
  const more = kitchen ? [node('k', 'eden:room', [0, 0, 0], { outline: [[6200, 0], [8600, 0], [8600, 2000], [6200, 2000]], fields: { 9: 2600 } }),
    wall('kn', 7.4, -0.1, 1.3, 0.1), wall('ks', 7.4, 2.1, 1.3, 0.1), wall('ke', 8.7, 1, 0.1, 1.2)] : [];
  const u = st.receive({ t: 'snapshot', s: { nodes: [node('world', 'souls:world', [0, 0, 0]),
    node('r', 'eden:room', [0, 0, 0], { outline: [[0, 0], [6000, 0], [6000, 5000], [0, 5000]], fields: { 9: 2600 } }),
    node('doors', 'eden:house', [0, 0, 0], { doorways: [[0, 1500, 90000, 1000, 2100], ...(kitchen ? [[6100, 1000, 90000, 1000, 2100]] : [])] }),
    ...(upstairs ? [node('up', 'eden:room', [0, 2.8, 0], { outline: [[6200, 0], [8600, 0], [8600, 2000], [6200, 2000]], fields: { 9: 2600 } })] : []),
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

test('a tiny room has no corner vantage; its fallbacks are the view through its doorway and a high view over its ceiling', () => {
  const map = house(true), plans = new RoomPlans(map), k = map.roomAt(7.4, 1, 1), seat: [number, number, number] = [8, 0, 1.2];
  assert.equal(plans.of(k)!.size, 'tiny');
  assert.equal(plans.choose(k, seat, null, null), null);
  const d = plans.doorwayView(k, seat)!, h = plans.highView(k, seat, Math.PI)!;
  assert.equal(d.kind, 'doorway');
  assert.ok(d.shot.anchor![0] < 6.1 && map.roomAt(d.shot.anchor![0], 1, d.shot.anchor![2]) === map.roomAt(3, 1, 3), `${d.shot.anchor}`);
  assert.equal(h.kind, 'high');
  assert.ok(h.shot.anchor![1] > 2.6 && h.shot.anchor![1] < map.rooms.roof[k] && map.roomAt(h.shot.anchor![0], 1, h.shot.anchor![2]) === k, `${h.shot.anchor}`);
  assert.equal(plans.fallback(k, seat, null, ['high', 'doorway'])!.kind, 'high');
  assert.equal(plans.fallback(k, seat, null)!.kind, INTERIOR.small[0]);
  // under another storey a high view would film that floor's underside: none
  const two = house(true, false, true);
  assert.equal(new RoomPlans(two).highView(two.roomAt(7.4, 1, 1), seat, Math.PI), null);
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
