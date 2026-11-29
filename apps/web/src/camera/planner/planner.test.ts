import { test } from 'node:test';
import assert from 'node:assert/strict';
import { BLOCKED, SpaceMap } from '../space-map/space-map.ts';
import { SpaceWorkerState } from '../space-map/space-map.worker.ts';
import type { MapNode } from '../space-map/inputs.ts';
import { FollowPlanner, type Pose, type View } from './planner.ts';
import { BAND, candidates, DEG, judge, kindOf } from './shots.ts';
import { SubjectModel, type SubjectIn, type Vec3 } from './subject.ts';

const Q = 2 ** 30;
const node = (id: string, kind: string, at: Vec3, extra: Partial<MapNode> = {}): MapNode =>
  ({ id, kind, parent: null, slot: null, pos: [at[0] * 1e6, at[1] * 1e6, at[2] * 1e6], rot: [Q, 0, 0, 0], ...extra });
/** A box: half sizes hx, hz, height h, centred at (x, z). */
const box = (id: string, x: number, z: number, hx: number, hz: number, h: number) => node(id, 'eden:wall', [x, 0, z], { solids: [[0, 0, hx * 1000, hz * 1000, 0, 0, h * 1000, 1, 0]] });
function mapOf(...nodes: MapNode[]): SpaceMap {
  const st = new SpaceWorkerState(), map = new SpaceMap();
  const u = st.receive({ t: 'snapshot', s: { nodes: [node('world', 'souls:world', [0, 0, 0]), ...nodes], removed: [] } });
  if (u) map.apply(u);
  return map;
}

type Walk = (t: number) => Vec3;
/** A walk along waypoints at `speed` m/s, standing at the last. */
function along(points: [number, number][], speed = 1.4): Walk {
  return (t) => {
    let d = Math.max(0, t) * speed;
    for (let i = 0; i + 1 < points.length; i++) {
      const [ax, az] = points[i], [bx, bz] = points[i + 1], len = Math.hypot(bx - ax, bz - az);
      if (d <= len) return [ax + ((bx - ax) * d) / len, 0, az + ((bz - az) * d) / len];
      d -= len;
    }
    const [x, z] = points[points.length - 1];
    return [x, 0, z];
  };
}
/** What the page gives: where the body is, and a second of its future in tenths. */
function input(walk: Walk, t: number, known = 1): SubjectIn {
  const future: number[] = [];
  for (let s = 0.1; s <= known + 1e-9; s += 0.1) future.push(s, ...walk(t + s));
  return { kind: 'soul', members: [{ id: 'a', p: walk(t), future }] };
}

type Frame = Pose & { t: number; p: Vec3 };
/** Run the planner at 60 frames a second; the view handed in is the last pose it gave. */
function run(space: SpaceMap, walk: Walk, seconds: number, start: View, planner = new FollowPlanner(space)): { frames: Frame[]; planner: FollowPlanner } {
  const frames: Frame[] = [], dt = 1 / 60;
  let view = start;
  for (let i = 0; i < seconds * 60; i++) {
    const t = i * dt, pose = planner.update(t, dt, input(walk, t), view);
    frames.push({ ...pose, t, p: walk(t) });
    view = { ...view, eye: pose.eye, look: pose.look };
  }
  return { frames, planner };
}
const VIEW: View = { eye: [-6, 4, 6], look: [0, 1, 0], fov: 45, aspect: 16 / 9 };
const settled = (frames: Frame[], from = 6) => frames.filter((f) => f.t >= from);
const heightOver = (f: Frame) => f.eye[1] - f.p[1];
const down = (f: Frame) => Math.atan2(f.eye[1] - f.look[1], Math.hypot(f.eye[0] - f.look[0], f.eye[2] - f.look[2]));
/** The largest step in the camera's velocity between frames, m/s: a jolt a viewer would see. */
function jolt(frames: Frame[]): number {
  let worst = 0;
  for (let i = 2; i < frames.length; i++) {
    if (frames[i].cut || frames[i - 1].cut) continue;
    const a = frames[i - 2].eye, b = frames[i - 1].eye, c = frames[i].eye;
    worst = Math.max(worst, Math.hypot(c[0] - 2 * b[0] + a[0], c[1] - 2 * b[1] + a[1], c[2] - 2 * b[2] + a[2]) * 60);
  }
  return worst;
}
/** The most the camera's height over the subject gains within any two seconds (the scorecard's forced climb is 2 m). */
function climb(frames: Frame[]): number {
  let worst = 0;
  for (let i = 0; i < frames.length; i++) {
    let low = Infinity;
    for (let j = Math.max(0, i - 120); j <= i; j++) { if (frames[j].cut) low = Infinity; low = Math.min(low, heightOver(frames[j])); }
    worst = Math.max(worst, heightOver(frames[i]) - low);
  }
  return worst;
}

test('the subject: a smoothed centre, the front it travels along, a turn seen before it shows', () => {
  const walk = along([[0, 0], [10, 0], [10, 20]]), model = new SubjectModel();
  let s = model.update(0, 1 / 60, input(walk, 0));
  for (let i = 1; i <= 60 * 6; i++) s = model.update(i / 60, 1 / 60, input(walk, i / 60));
  assert.ok(s.moving && Math.abs(s.speed - 1.4) < 0.05, `speed ${s.speed}`);
  assert.ok(Math.abs(s.front) < 0.05, 'walking east, the front is east');
  assert.ok(Math.abs(s.known - 1) < 1e-6);
  // 0.5 s before the corner (at 7.14 s) the front has begun to turn south, and the forecast bends
  for (let i = 60 * 6 + 1; i <= Math.round(60 * 6.85); i++) s = model.update(i / 60, 1 / 60, input(walk, i / 60));
  assert.ok(s.front > 0.2, `front ${s.front} turns before the body does`);
  assert.ok(s.path[(4 / 0.25) * 3 + 2] > 2, 'the forecast goes on round the corner');
  const jump = model.update(7, 1 / 60, { kind: 'soul', members: [{ id: 'a', p: [200, 0, 0] }] });
  assert.ok(jump.jumped);
});

test('a still subject with a thing in use: the thing is in its size, a still front comes from its facing', () => {
  const model = new SubjectModel();
  const s = model.update(0, 1 / 60, { kind: 'soul', members: [{ id: 'a', p: [0, 0, 0], facing: 1 }], things: [{ id: 'bench', p: [0.5, 0, 0], radius: 1, height: 0.9 }] });
  assert.equal(s.moving, false); assert.equal(s.front, 1);
  assert.ok(s.radius >= 1.5 && s.shell > s.radius);
});

test('about 200 candidates, all in the eye-level band', () => {
  const s = new SubjectModel().update(0, 1 / 60, input(along([[0, 0], [50, 0]]), 0));
  const still = candidates({ ...s, moving: false }, 45, 16 / 9), moving = candidates({ ...s, moving: true }, 45, 16 / 9);
  assert.ok(still.length >= 180 && still.length <= 260, `${still.length}`);
  assert.ok(moving.length >= 200 && moving.length <= 260, `${moving.length}`);
  for (const c of [...still, ...moving]) {
    assert.ok(c.height >= BAND.low - 1e-9 && c.height <= BAND.high + 1e-9, `height ${c.height}`);
    assert.ok(Math.atan2(c.height - 0.62 * 1.75, c.dist) <= BAND.down + 1e-9, 'looks down at most 20 degrees');
  }
  assert.deepEqual([...new Set(moving.map((c) => c.kind))].sort(), ['hold', 'lead', 'track', 'trail']);
  assert.ok(still.every((c) => c.kind === 'hold' && c.anchor));
  assert.equal(kindOf(170 * DEG, true), 'trail');
});

test('open ground: it commits to one travelling shot in the band and stays with it', () => {
  const { frames, planner } = run(mapOf(), along([[0, 0], [80, 0]]), 30, VIEW);
  const late = settled(frames);
  for (const f of late) {
    assert.ok(heightOver(f) >= BAND.low - 0.05 && heightOver(f) <= BAND.high + 0.05, `height ${heightOver(f)} at ${f.t}`);
    assert.ok(down(f) <= BAND.down + 0.02, `down ${down(f) / DEG}`);
  }
  assert.equal(frames.filter((f) => f.cut).length, 0);
  assert.ok(Object.values(planner.stats.changes).reduce((a, b) => a + b, 0) <= 2, JSON.stringify(planner.stats.changes));
  assert.ok(['track', 'lead'].includes(late.at(-1)!.shot), late.at(-1)!.shot);
  // it rides with the walker: the offset from the subject holds still
  const off = (f: Frame) => [f.eye[0] - f.p[0], f.eye[2] - f.p[2]];
  const a = off(late[late.length - 600]), b = off(late.at(-1)!);
  assert.ok(Math.hypot(a[0] - b[0], a[1] - b[1]) < 0.1);
  assert.ok(planner.next, 'a successor is held while the shot runs');
  assert.ok(planner.stats.scored >= 200);
});

test('walking with turns: no cut, no jolt, no climb, and the walker stays in sight', () => {
  const space = mapOf(), walk = along([[0, 0], [12, 0], [12, 14], [-6, 14], [-6, 30], [10, 40]]);
  const { frames } = run(space, walk, 45, VIEW);
  assert.equal(frames.filter((f) => f.cut).length, 0);
  assert.ok(jolt(frames) < 0.35, `jolt ${jolt(frames)}`);
  assert.ok(climb(frames) < 1, `climb ${climb(frames)}`);
  for (const f of settled(frames)) {
    const d = Math.hypot(f.eye[0] - f.p[0], f.eye[2] - f.p[2]);
    assert.ok(d > 2 && d < 16, `distance ${d} at ${f.t}`);
    assert.ok(down(f) <= BAND.down + 0.03);
  }
});

test('a building ahead on the camera side: the shot changes before the view is cut, and never by rising', () => {
  // the walker goes east along z = 0; a long building stands south of the path (z from 2 to 12), where a camera on the
  // south side would have to pass through it
  const space = mapOf(box('hall', 40, 7, 12, 5, 8)), walk = along([[0, 0], [80, 0]]);
  const start: View = { eye: [-2, 2, 7], look: [0, 1, 0], fov: 45, aspect: 16 / 9 };
  const { frames, planner } = run(space, walk, 45, start);
  let hidden = 0;
  for (const f of settled(frames, 3)) {
    if (space.sight(f.eye[0], f.eye[1], f.eye[2], f.p[0], f.p[1] + 1.55, f.p[2]) === BLOCKED) hidden++;
    assert.ok(space.clearance(f.eye[0], f.eye[1], f.eye[2], 2) > 0.2, `inside something at ${f.t}`);
  }
  assert.equal(hidden, 0, 'the walker is never hidden');
  assert.ok(climb(frames) < 1, `climb ${climb(frames)}`);
  assert.ok(jolt(frames) < 0.35, `jolt ${jolt(frames)}`);
  assert.ok((planner.stats.changes.ahead ?? 0) + (planner.stats.changes.better ?? 0) >= 1, JSON.stringify(planner.stats.changes));
  assert.ok((planner.stats.changes.cut ?? 0) <= 2, 'cuts stay within two a minute');
});

test('a post in the way: the view is waited out, the camera does not move for it', () => {
  // a thin post between a side-on camera and the path: the walker passes behind it for a moment
  const space = mapOf(box('post', 30, 3, 0.25, 0.25, 4)), walk = along([[0, 0], [80, 0]]);
  const { frames, planner } = run(space, walk, 40, { eye: [0, 2, 7], look: [0, 1, 0], fov: 45, aspect: 16 / 9 });
  assert.equal(planner.stats.changes.cut ?? 0, 0);
  assert.equal(planner.stats.changes.ease ?? 0, 0);
  assert.ok(climb(frames) < 0.5);
});

test('the ladder under a cut view takes no higher camera', () => {
  // a wall drops between the camera and a still subject (the drawn scene says so; the map does not know)
  const space = mapOf();
  let blocked = false;
  // (C15: the camera comes round to the subject's front first, so the wall drops wherever it has come to stand)
  let at: Vec3 = [0, 0, 0];
  const cutOff = (x: number, z: number) => Math.hypot(x - at[0], z - at[2]) < 2.5;
  const planner = new FollowPlanner(space, (ax, _ay, az) => !(blocked && cutOff(ax, az)));
  const stand: Walk = () => [0, 0, 0];
  const first = run(space, stand, 8, { eye: [0, 2, 6], look: [0, 1, 0], fov: 45, aspect: 16 / 9 }, planner).frames;
  const before = first.at(-1)!;
  assert.equal(before.shot, 'hold');
  blocked = true; at = before.eye;
  const frames: Frame[] = [];
  let view: View = { eye: before.eye, look: before.look, fov: 45, aspect: 16 / 9 };
  for (let i = 0; i < 60 * 12; i++) {
    const t = 8 + i / 60, pose = planner.update(t, 1 / 60, input(stand, t), view);
    frames.push({ ...pose, t, p: [0, 0, 0] }); view = { ...view, eye: pose.eye, look: pose.look };
  }
  const end = frames.at(-1)!;
  assert.ok(!cutOff(end.eye[0], end.eye[2]), `it left the cut view: ${end.eye}`);
  assert.ok(Math.max(...frames.map(heightOver)) <= heightOver(before) + 0.06, 'never higher than it was');
  assert.ok(frames.some((f) => f.reason === 'wait'), 'it waited first');
  const c = planner.stats.changes;
  assert.ok((c.ease ?? 0) + (c.replan ?? 0) + (c.cut ?? 0) >= 1, JSON.stringify(c));
});

test('a still subject is held: the camera comes to rest', () => {
  const { frames } = run(mapOf(), () => [3, 0, 3], 20, VIEW);
  const a = frames[frames.length - 300], b = frames.at(-1)!;
  assert.equal(b.shot, 'hold');
  assert.ok(Math.hypot(a.eye[0] - b.eye[0], a.eye[1] - b.eye[1], a.eye[2] - b.eye[2]) < 0.02);
});

test('a subject found somewhere else is a cut, and cuts keep their distance', () => {
  const space = mapOf(), planner = new FollowPlanner(space);
  let view = VIEW, cuts = 0;
  for (let i = 0; i < 60 * 20; i++) {
    const t = i / 60, p: Vec3 = t < 10 ? [0, 0, 0] : [300, 0, 300];
    const pose = planner.update(t, 1 / 60, { kind: 'soul', members: [{ id: 'a', p }] }, view);
    // the executor (C09) may also cut to a far shot of the standing subject; only the jump is looked at here
    if (pose.cut && Math.abs(t - 10) < 0.05) { cuts++; assert.ok(Math.hypot(pose.eye[0] - 300, pose.eye[2] - 300) < 20); }
    view = { ...view, eye: pose.eye, look: pose.look };
  }
  assert.equal(cuts, 1);
});

test('a shot is judged over the forecast: one that will pass through a wall lasts less than one that will not', () => {
  const space = mapOf(box('hall', 8, 7, 4, 5, 8));
  const s = new SubjectModel().update(0, 1 / 60, input(along([[0, 0], [80, 0]]), 0));
  const moving = { ...s, moving: true, front: 0 };
  const south = judge(space, moving, { kind: 'track', az: 90 * DEG, frame: 0, dist: 5, height: 2, fov: 45, anchor: null }, null);
  const north = judge(space, moving, { kind: 'track', az: -90 * DEG, frame: 0, dist: 5, height: 2, fov: 45, anchor: null }, null);
  assert.ok(south.ok && north.ok);
  assert.ok(south.lasts < north.lasts && south.score < north.score, `${south.lasts} ${north.lasts}`);
});

test('a corridor between two close walls: the camera goes along it, in front or behind, and does not rise', () => {
  // walls 3 m apart and 4 m tall from x = 15 to x = 55; the walker comes in from open ground with the camera beside it
  const space = mapOf(box('north', 35, -1.6, 20, 0.1, 4), box('south', 35, 1.6, 20, 0.1, 4)), walk = along([[0, 0], [70, 0]]);
  const { frames, planner } = run(space, walk, 36, { eye: [0, 2, 6], look: [0, 1, 0], fov: 45, aspect: 16 / 9 });
  const inside = frames.filter((f) => f.p[0] > 22 && f.p[0] < 50);
  assert.ok(inside.length > 600);
  for (const f of inside) {
    assert.ok(['lead', 'trail'].includes(f.shot), `${f.shot} at ${f.t}`);
    assert.ok(Math.abs(f.eye[2]) < 1.3, `camera in the corridor, z ${f.eye[2]} at ${f.t}`);
    assert.ok(heightOver(f) <= BAND.high + 0.05 && down(f) <= BAND.down + 0.03);
    assert.notEqual(space.sight(f.eye[0], f.eye[1], f.eye[2], f.p[0], f.p[1] + 1.55, f.p[2]), BLOCKED, `hidden at ${f.t}`);
  }
  assert.ok(climb(frames) < 1, `climb ${climb(frames)}`);
  // it does not sit behind the walker's back all the way: at most one cut, to the view from in front
  assert.ok((planner.stats.changes.cut ?? 0) <= 1);
  assert.equal(inside.at(-1)!.shot, 'lead', 'by the end of the corridor it shows the face');
});

test('a wall on the camera side: the camera goes to the open side, at its height', () => {
  // one wall south of the path from x = 15 on, 1.6 m from it; the camera starts on the south side
  const space = mapOf(box('south', 45, 1.6, 30, 0.1, 4)), walk = along([[0, 0], [70, 0]]);
  const { frames } = run(space, walk, 36, { eye: [0, 2, 6], look: [0, 1, 0], fov: 45, aspect: 16 / 9 });
  const beside = frames.filter((f) => f.p[0] > 24 && f.p[0] < 50);
  for (const f of beside) {
    assert.ok(f.eye[2] < 1.5, `camera not behind the wall, z ${f.eye[2]} at ${f.t}`);
    assert.notEqual(space.sight(f.eye[0], f.eye[1], f.eye[2], f.p[0], f.p[1] + 1.55, f.p[2]), BLOCKED, `hidden at ${f.t}`);
  }
  assert.ok(beside.at(-1)!.eye[2] < -1, `it ends on the open side: z ${beside.at(-1)!.eye[2]}`);
  assert.ok(climb(frames) < 1, `climb ${climb(frames)}`);
  assert.ok(Math.max(...frames.filter((f) => f.t > 8).map(heightOver)) <= BAND.high + 0.05);
});
