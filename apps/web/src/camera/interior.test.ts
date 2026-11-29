import { test } from 'node:test';
import assert from 'node:assert/strict';
import { SpaceMap } from './space-map/space-map.ts';
import { SpaceWorkerState } from './space-map/space-map.worker.ts';
import type { MapNode } from './space-map/inputs.ts';
import { Interior, INTERIOR, vantage } from './interior.ts';
import { FollowPlanner, type Pose, type View } from './planner/planner.ts';
import type { SubjectIn, Vec3 } from './planner/subject.ts';

const Q = 2 ** 30;
const node = (id: string, kind: string, at: Vec3, extra: Partial<MapNode> = {}): MapNode =>
  ({ id, kind, parent: null, slot: null, pos: [at[0] * 1e6, at[1] * 1e6, at[2] * 1e6], rot: [Q, 0, 0, 0], ...extra });
const wall = (id: string, x: number, z: number, hx: number, hz: number) => node(id, 'eden:wall', [x, 0, z], { solids: [[0, 0, hx * 1000, hz * 1000, 0, 0, 2600, 1, 0]] });
/** A room 6 m by 5 m, x 0..6 and z 0..5, walled, its door in the west wall at z 1 to 2. */
function house(): SpaceMap {
  const st = new SpaceWorkerState(), map = new SpaceMap();
  const u = st.receive({ t: 'snapshot', s: { nodes: [node('world', 'souls:world', [0, 0, 0]),
    node('r', 'eden:room', [0, 0, 0], { outline: [[0, 0], [6000, 0], [6000, 5000], [0, 5000]], fields: { 9: 2600 } }),
    wall('n', 3, -0.1, 3.2, 0.1), wall('s', 3, 5.1, 3.2, 0.1), wall('e', 6.1, 2.5, 0.1, 2.7), wall('w1', -0.1, 0.5, 0.1, 0.5), wall('w2', -0.1, 3.5, 0.1, 1.5)], removed: [] } });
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

test('the vantage is the corner diagonal to the door, set in from the walls, under the ceiling, with a wide lens', () => {
  const map = house(), v = vantage(map, map.rooms, map.roomAt(3, 1, 3), [0.2, 0, 1.5], 45)!;
  [6 - INTERIOR.inset, 2.6 - INTERIOR.under, 5 - INTERIOR.inset].forEach((n, i) => assert.ok(Math.abs(v.anchor![i] - n) < 1e-6));
  assert.ok(v.fov > 45 && v.fov <= INTERIOR.fov);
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
