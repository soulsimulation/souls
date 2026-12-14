import { test } from 'node:test';
import assert from 'node:assert/strict';
import { BLOCKED, SpaceMap } from '../space-map/space-map.ts';
import { SpaceWorkerState } from '../space-map/space-map.worker.ts';
import type { MapNode } from '../space-map/inputs.ts';
import { FollowPlanner, opensWide, TUNING, type Pose, type View } from './planner.ts';
import { ViewRoses } from '../space-map/rose.ts';
import { OwnSpace } from '../rides.ts';
import { BAND, candidates, CLOSE, DEG, faceOf, inFront, judge, kindOf, sideAlong, sideOf, wrap, type Space } from './shots.ts';
import { SubjectModel, type MemberIn, type SubjectIn, type Vec3 } from './subject.ts';
import { GroupFinder, type Group, type GroupActivity } from './subject-group.ts';
import { trajectory, Trajectories } from '../broadcast-programme.ts';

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
function input(walk: Walk, t: number, known = 1, extra: Partial<SubjectIn> = {}): SubjectIn {
  const future: number[] = [];
  for (let s = 0.1; s <= known + 1e-9; s += 0.1) future.push(s, ...walk(t + s));
  return { kind: 'soul', members: [{ id: 'a', p: walk(t), future, facing: 0 }], ...extra };
}

type Frame = Pose & { t: number; p: Vec3 };
/** #5837: a planner whose Follow of `a` starts at a moment whose opening takes the high wide, or one that does not. */
function opener(space: Space, wide: boolean, own = false): FollowPlanner {
  const planner = new FollowPlanner(space);
  let at = 0;
  while (opensWide('a', at) !== wide) at++;
  planner.viewer = { at, own };
  return planner;
}
/** Run the planner at 60 frames a second; the view handed in is the last pose it gave. */
function run(space: Space, walk: Walk, seconds: number, start: View, planner = new FollowPlanner(space), extra: (t: number) => Partial<SubjectIn> = () => ({})): { frames: Frame[]; planner: FollowPlanner } {
  const frames: Frame[] = [], dt = 1 / 60;
  let view = start;
  for (let i = 0; i < seconds * 60; i++) {
    const t = i * dt, pose = planner.update(t, dt, input(walk, t, 1, extra(t)), view);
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
  assert.equal(c.recover, undefined, 'a rung of the ladder answered: no recovery cut');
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

// --- C15 (#5355): full shot scoring ----------------------------------------------------------------------------------

/** The map with its view rose, as the page gives it to the planner. */
const rosed = (map: SpaceMap) => new OwnSpace(map, new ViewRoses(map));
test('a post that only crosses the line for a moment is no failure of the shot; a wall that stays in it is', () => {
  // C17: the walker goes east at 1.4 m/s with a camera travelling 5 m south of it; the line between them sweeps east
  const s = { ...new SubjectModel().update(0, 1 / 60, input(along([[0, 0], [80, 0]]), 0)), moving: true, front: 0 };
  const track = { kind: 'track' as const, az: 90 * DEG, frame: 0, dist: 5, height: 1.5, fov: 45, anchor: null };
  const open = judge(mapOf(), s, track, null);
  // a post where the line is half a second on, and nowhere else
  const post = judge(mapOf(box('post', 0.7, 2.5, 0.1, 0.1, 4)), s, track, null);
  assert.ok(post.ok && post.lasts === open.lasts, `a post going by: lasts ${post.lasts}, open ground ${open.lasts}`);
  assert.ok(post.parts.seen < open.parts.seen, 'the moment it covers the walker still counts against the shot');
  // a wall along the same line from there on
  const wall = judge(mapOf(box('wall', 2.2, 2.5, 1.6, 0.1, 4)), s, track, null);
  assert.ok(wall.ok && wall.lasts === 0.5, `a wall that stays: lasts ${wall.lasts}`);
});

test('a walk past a row of lamp posts: the camera does not step round each one', () => {
  // C17: posts every 4 m, 2.5 m south of the walker's line; the camera starts on that side
  const posts = Array.from({ length: 14 }, (_, i) => box(`post${i}`, 6 + 4 * i, 2.5, 0.1, 0.1, 4));
  const space = mapOf(...posts), walk = along([[0, 0], [80, 0]]);
  const { frames, planner } = run(space, walk, 40, { eye: [-2, 2, 7], look: [0, 1, 0], fov: 45, aspect: 16 / 9 });
  const c = planner.stats.changes, moves = (c.ahead ?? 0) + (c.ease ?? 0) + (c.replan ?? 0) + (c.cut ?? 0);
  assert.ok(moves <= 2, `changes of shot for the posts: ${JSON.stringify(c)}`);
  assert.ok(jolt(frames) < 0.35, `jolt ${jolt(frames)}`);
});

test('a camera on a slow arc to where it will stand gets out of the way of a Soul that sets off towards it', () => {
  // C17: the Soul stands for 4 s and the camera comes to rest in front of it. The camera is then sent on a 7 s arc to
  // a place a quarter turn round the Soul (as at a beat), and the Soul walks at where the camera is now, a partner
  // 1.8 m ahead of it (a load between them). The shot's own place is never in their way; the camera on its way to it is.
  const space = mapOf(), planner = new FollowPlanner(space), dt = 1 / 60;
  let view = VIEW, eye: Vec3 = [0, 0, 0], dir: Vec3 = [1, 0, 0], nearest = Infinity;
  const at = (t: number): Vec3 => { const g = Math.max(0, t - 4.5) * 1.2; return [dir[0] * g, 0, dir[2] * g]; };
  for (let i = 0; i < 12 * 60; i++) {
    const t = i * dt, p = at(t), future: number[] = [];
    for (let k = 0.1; k <= 1 + 1e-9; k += 0.1) future.push(k, ...at(t + k));
    if (i === 4 * 60) {
      const d = Math.hypot(eye[0], eye[2]); dir = [eye[0] / d, 0, eye[2] / d];
      planner.shot = { kind: 'hold', az: 0, frame: 0, dist: d, height: 1.5, fov: 45, anchor: [-dir[2] * d, 1.5, dir[0] * d], over: 7, move: 'arc' };
    }
    const pose = planner.update(t, dt, { kind: 'soul', members: [{ id: 'a', p, future, facing: Math.atan2(dir[2], dir[0]) }], company: [{ id: 'b', p: [p[0] + dir[0] * 1.8, 0, p[2] + dir[2] * 1.8], facing: 0, weight: 1 }] }, view);
    eye = pose.eye; view = { ...view, eye: pose.eye, look: pose.look };
    if (t > 4.5) for (const q of [p, [p[0] + dir[0] * 1.8, 0, p[2] + dir[2] * 1.8]]) nearest = Math.min(nearest, Math.hypot(eye[0] - q[0], eye[2] - q[2]));
  }
  assert.ok(nearest > 2, `nearest the Soul or its partner came to the camera: ${nearest.toFixed(2)} m`);
});

// C17: recovery. A slope the Soul climbs: the ground rises 0.7 m a metre from x = 4, and a line of sight that dips
// under it is cut. The Soul stands, then walks up it; a camera left at the bottom loses it under the brow.
const slope = (x: number) => Math.max(0, 0.7 * (x - 4));
function hill(): Space {
  const flat = mapOf();
  return {
    clearance: (x, y, z, most) => (y < slope(x) ? 0 : flat.clearance(x, y, z, most)), roomAt: () => 0, groundAt: (x) => slope(x),
    sight(ax, ay, az, bx, by, bz) { for (let i = 1; i < 16; i++) { const u = i / 16; if (ay + (by - ay) * u < slope(ax + (bx - ax) * u) - 0.05) return BLOCKED; } return flat.sight(ax, ay, az, bx, by, bz); },
  };
}
const climb1: Walk = (t) => { const x = Math.max(0, t - 6) * 1.4; return [x, slope(x), 0]; };
/** Runs the climb. For its first 14 s the drawn scene shows the Soul from nowhere (`gate.open` false: it passes
 *  behind something the map does not hold), so no hand-over is confirmed and the camera is left standing at the foot;
 *  by then the Soul is 19 m off and 10 m above it, and the slope hides it. Gives the longest time the slope hides the Soul from the
 *  camera, and the farthest the Soul gets. */
function lostOnTheHill(planner: FollowPlanner, space: Space, gate: { open: boolean }, shut = 20, seconds = 30) {
  let view: View = { eye: [-4, 1.5, 3], look: [0, 1, 0], fov: 45, aspect: 16 / 9 }, lost = 0, longest = 0, far = 0;
  const dt = 1 / 60, frames: Frame[] = [];
  for (let i = 0; i < seconds * 60; i++) {
    const t = i * dt, p = climb1(t);
    gate.open = !(t >= 6 && t < shut);
    const pose = planner.update(t, dt, input(climb1, t), view);
    view = { ...view, eye: pose.eye, look: pose.look }; frames.push({ ...pose, t, p });
    if (t < 6) continue;
    const hid = space.sight(pose.eye[0], pose.eye[1], pose.eye[2], p[0], p[1] + 1.5, p[2]) === BLOCKED;
    lost = hid ? lost + dt : 0; longest = Math.max(longest, lost); far = Math.max(far, Math.hypot(pose.eye[0] - p[0], pose.eye[2] - p[2]));
  }
  return { longest, far, frames };
}

test('recovery: a camera that has lost a Soul climbing above it is set down by a cut where it sees it, within 2 s or so', () => {
  const space = hill(), gate = { open: true }, planner = new FollowPlanner(space, () => gate.open), r = lostOnTheHill(planner, space, gate);
  assert.ok(r.longest < 3.2, `the Soul was out of sight for ${r.longest.toFixed(1)} s in a row`);
  assert.ok(r.far < 14, `the Soul got ${r.far.toFixed(1)} m away`);
  assert.ok((planner.stats.changes.recover ?? 0) >= 1, JSON.stringify(planner.stats.changes));
  assert.ok(r.frames.some((f) => f.reason === 'recover' && f.cut), 'the recovery is a cut, not a climb');
  assert.ok(climb(r.frames) < 1, `no climb: ${climb(r.frames)}`);
});

test('recovery: it does not wait for the cuts-a-minute limit, and with nothing confirmed it travels behind the Soul on the ground it walked', () => {
  // two cuts already made this minute: the ladder's own cuts are refused, the recovery is not
  const space = hill(), gate = { open: true }, spent = new FollowPlanner(space, () => gate.open);
  const rig = (spent as unknown as { rig: { cuts: { record(t: number): void } } }).rig; rig.cuts.record(1); rig.cuts.record(5.9);
  const a = lostOnTheHill(spent, space, gate);
  assert.ok(a.far < 14 && (spent.stats.changes.recover ?? 0) >= 1, `the Soul got ${a.far.toFixed(1)} m away, ${JSON.stringify(spent.stats.changes)}`);
  // the drawn scene confirms nothing at all: the last resort, a camera travelling behind the Soul
  const never = { open: true }, blind = new FollowPlanner(space, () => never.open), b = lostOnTheHill(blind, space, never, 1e9);
  assert.ok((blind.stats.changes.recover ?? 0) >= 1 && b.far < 14, `${JSON.stringify(blind.stats.changes)}, ${b.far.toFixed(1)} m`);
  assert.ok(b.frames.filter((f) => f.t > 16).every((f) => space.clearance(f.eye[0], f.eye[1], f.eye[2], 1) > 0.2), 'never in the ground');
});

test('recovery, the confirmed cut alone: the drawn scene shows the Soul only from higher than the stuck camera, and the last resort is not free', () => {
  // The slope again, with a hedge over the Soul's own track: no line of sight from within a metre of it (z = 0), so a
  // camera travelling behind the Soul on that track sees nothing and the last resort cannot act. The drawn scene
  // confirms nothing until 20 s (`open`), then only views from more than a metre higher than the camera stands.
  const base = hill(), space: Space = { ...base, sight: (ax, ay, az, bx, by, bz) => (Math.abs(az) < 1 ? BLOCKED : base.sight(ax, ay, az, bx, by, bz)) };
  let open = false, floor = Infinity, shut = 20, reopen = Infinity;
  const planner = new FollowPlanner(space, (_ax, ay) => open && ay > floor + 1);
  // two cuts already made this minute: the ladder's own cuts are refused
  const rig = (planner as unknown as { rig: { cuts: { record(t: number): void } } }).rig; rig.cuts.record(1); rig.cuts.record(5.9);
  const P = planner as unknown as { resort: boolean; subject: Parameters<typeof judge>[1] };
  const dt = 1 / 60, frames: Frame[] = [], recoveries: { t: number; eye: Vec3; resort: boolean; trailFree: boolean; side: number; sideBefore: number }[] = [];
  let view: View = { eye: [-4, 1.5, 3], look: [0, 1, 0], fov: 45, aspect: 16 / 9 };
  for (let i = 0; i < 44 * 60; i++) {
    const t = i * dt, p = climb1(Math.min(t, 24)), before = view.eye;
    open = (t >= shut && t < 23) || t >= reopen; if (t < shut) floor = view.eye[1];
    if (Math.abs(t - 23) < dt / 2) reopen = 26; // lost again 3 s after the first recovery, for 3 s
    const pose = planner.update(t, dt, input((u) => climb1(Math.min(u, 24)), t), view);
    view = { ...view, eye: pose.eye, look: pose.look }; frames.push({ ...pose, t, p });
    if (pose.reason === 'recover' && pose.cut) {
      const s = P.subject, trail = { kind: 'trail' as const, az: Math.PI, frame: s.front, dist: 3.5, height: 1.5, fov: 45, anchor: null };
      const side = (e: Vec3) => sideOf(s.line, Math.atan2(e[2] - s.centre[2], e[0] - s.centre[0]));
      recoveries.push({ t, eye: pose.eye, resort: P.resort, trailFree: judge(space, s, trail, null).ok, side: side(pose.eye), sideBefore: side(before) });
    }
  }
  const first = recoveries[0];
  assert.ok(first, 'a recovery cut was made');
  assert.ok(first.t >= shut && first.t <= shut + 1, `as soon as a shot is confirmed (the Soul had been lost since about 6.5 s): at ${first?.t.toFixed(1)} s`);
  assert.equal(first.resort, false, 'the confirmed shot, not the last resort');
  assert.equal(first.trailFree, false, 'the last resort was not free: it could not have acted');
  assert.ok(first.eye[1] > floor + 1, `set down at the shot's own height, higher than it stood: ${first.eye[1].toFixed(1)} m against ${floor.toFixed(1)} m`);
  assert.ok(first.side * first.sideBefore >= 0, `on its side of the line of action: ${first.sideBefore} then ${first.side}`);
  assert.ok(climb(frames) < 1, `set down, not climbed to: ${climb(frames)}`);
  // lost again 3 s later: no second recovery cut inside 8 s of the first
  for (const r of recoveries.slice(1)) assert.ok(r.t - first.t >= 8 - 1e-6, `the next recovery cut is ${(r.t - first.t).toFixed(1)} s after the first`);
});

const still: Walk = () => [0, 0, 0];
/** The subject as the model has it after standing (or walking) for `seconds`. */
function subjectOf(walk: Walk, seconds: number, extra: (t: number) => Partial<SubjectIn> = () => ({})) {
  const m = new SubjectModel();
  let s = m.update(0, 1 / 60, input(walk, 0, 1, extra(0)));
  for (let i = 1; i < seconds * 60; i++) s = m.update(i / 60, 1 / 60, input(walk, i / 60, 1, extra(i / 60)));
  return s;
}
const bearingOf = (f: Frame) => Math.atan2(f.eye[2] - f.p[2], f.eye[0] - f.p[0]);
const hold = (s: ReturnType<typeof subjectOf>, deg: number, dist = 5) => ({ kind: 'hold' as const, az: deg * DEG, frame: s.front, dist, height: 1.5, fov: 45, anchor: [s.centre[0] + Math.cos(s.front + deg * DEG) * dist, 1.5, s.centre[2] + Math.sin(s.front + deg * DEG) * dist] as Vec3 });

test('the face: three-quarter front, then front, profile, back', () => {
  assert.ok(faceOf(40 * DEG) > faceOf(0) && faceOf(0) > faceOf(90 * DEG) && faceOf(90 * DEG) > faceOf(180 * DEG));
  const s = subjectOf(still, 2), q = (deg: number) => judge(mapOf(), s, hold(s, deg), null).terms!.face!;
  assert.ok(q(40) > q(0) && q(0) > q(90) && q(90) > q(180));
});

test('the background, from the rose: a wall close behind loses to depth and sky; the sun is kept out of the lens', () => {
  // a wall 2 m south of the subject: seen from the north it is the background, seen from the south the open field is
  const space = rosed(mapOf(box('wall', 0, 2.5, 8, 0.5, 6))), s = subjectOf(still, 2);
  const north = judge(space, s, hold(s, -90), null).terms!.back!, east = judge(space, s, hold(s, 0), null).terms!.back!;
  assert.ok(north < 0.2 && east > 0.9, `${north} ${east}`);
  // the sun low in the east, behind the subject for a camera in the west looking east: in the lens
  const open = rosed(mapOf()), sun: Vec3 = [Math.cos(20 * DEG), Math.sin(20 * DEG), 0];
  const into = judge(open, s, hold(s, 180), null, 0, [], true, { sun }).terms!.back!, lit = judge(open, s, hold(s, 0), null, 0, [], true, { sun }).terms!.back!;
  assert.ok(into < lit - 0.2, `${into} ${lit}`);
});

test('a thing in use shows beside the body: not in front of it, not behind it', () => {
  // a table 1 m in front of a still Soul (it faces +x)
  const s = subjectOf(still, 2, () => ({ things: [{ id: 'table', p: [1, 0, 0], radius: 0.5, height: 0.8 }] }));
  const q = (deg: number) => judge(mapOf(), s, hold(s, deg, 6), null).terms!.thing!;
  assert.ok(q(75) > q(0) && q(75) > q(180), `${q(75)} ${q(0)} ${q(180)}`);
});

test('company is never the subject: it is kept in frame where that costs the followed Soul nothing', () => {
  const alone = subjectOf(still, 2), s = subjectOf(still, 2, () => ({ company: [{ id: 'b', p: [1.4, 0, 0], facing: Math.PI, weight: 1 }] }));
  assert.deepEqual(s.centre, alone.centre); assert.equal(s.radius, alone.radius); assert.equal(s.height, alone.height);
  assert.ok(s.line !== null && Math.abs(Math.sin(s.line)) < 1e-6, 'the line of action runs to the partner');
  const q = (deg: number) => judge(mapOf(), s, hold(s, deg), null).terms!.company!;
  // head-on the partner stands in the line to the Soul; from the side both show
  assert.equal(q(0), 0); assert.ok(q(70) > 0.6, `${q(70)}`);
  // and the candidates are the followed Soul's own: as many, as near, as without company
  assert.deepEqual(candidates(s, 45, 16 / 9).map((c) => c.dist), candidates(alone, 45, 16 / 9).map((c) => c.dist));
});

test('a close shot at a beat: pushed in to from in front, steady, left again; none without a beat', () => {
  const space = rosed(mapOf()), beat = (t: number): Partial<SubjectIn> => ({ things: t > 8 ? [{ id: 'bench', p: [0, 0, 0.3], radius: 0.8, height: 0.9 }] : [] });
  const start: View = { eye: [5, 1.6, 3], look: [0, 1, 0], fov: 45, aspect: 16 / 9 };
  const { frames } = run(space, still, 40, start, new FollowPlanner(space), beat);
  const close = frames.filter((f) => f.shot === 'close');
  assert.ok(close.length > 4 * 60 && close.length < 14 * 60, `a close shot for ${close.length / 60} s`);
  assert.ok(close[0].t > 8 && close[0].t < 8 + 12, `it began at ${close[0].t}`);
  for (const f of close) {
    const d = Math.hypot(f.eye[0], f.eye[2]);
    assert.ok(d >= CLOSE.least - 0.05 && d < 3.6, `distance ${d}`);
    assert.ok(Math.abs(wrap(bearingOf(f))) <= 66 * DEG, `from in front: ${bearingOf(f) / DEG}`);
    assert.ok(heightOver(f) >= BAND.low - 0.05 && heightOver(f) <= BAND.high);
  }
  // steady: it stands still, and nothing on the way in or out is a cut or a jolt
  const a = close[0], b = close.at(-1)!;
  assert.ok(Math.hypot(a.eye[0] - b.eye[0], a.eye[1] - b.eye[1], a.eye[2] - b.eye[2]) < 0.05);
  assert.equal(frames.filter((f) => f.cut).length, 0);
  assert.ok(jolt(frames) < 0.35, `jolt ${jolt(frames)}`);
  assert.ok(frames.some((f) => f.shot === 'push' || f.shot === 'arc'), 'it is reached by a slow move of its own');
  assert.notEqual(frames.at(-1)!.shot, 'close');
  // and with no beat there is none
  assert.ok(!run(space, still, 40, start).frames.some((f) => f.shot === 'close'));
});

test('no close shot where it could not be steady: between close walls, or while the subject moves', () => {
  // a passage 1.2 m wide: no camera has the room a close shot asks
  const space = rosed(mapOf(box('n', 0, -1.1, 12, 0.5, 4), box('s', 0, 1.1, 12, 0.5, 4))), s = subjectOf(still, 3);
  for (const c of candidates(s, 45, 16 / 9, { close: true }).filter((c) => c.kind === 'close')) assert.ok(!judge(space, s, c, null, 0, [], true, { close: true, beat: 1 }).ok);
  const walker = subjectOf(along([[0, 0], [40, 0]]), 3);
  assert.equal(candidates(walker, 45, 16 / 9, { close: true }).filter((c) => c.kind === 'close').length, 0);
});

test('in front or behind: three-quarter front on a walk, behind as a destination comes near', () => {
  const space = rosed(mapOf()), walk = along([[0, 0], [30, 0]]);
  const { frames } = run(space, walk, 21, VIEW, new FollowPlanner(space), () => ({ goal: [30, 0, 0.5] }));
  const off = (f: Frame) => Math.abs(wrap(bearingOf(f))) / DEG;
  // the long walk: from the front quarter
  for (const f of frames.filter((f) => f.t > 8 && f.t < 14)) assert.ok(off(f) < 80, `in front on the walk: ${off(f)} at ${f.t}`);
  // the last metres: from behind, the destination ahead in the picture
  assert.ok(off(frames.find((f) => f.t >= 20.5)!) > 120, `behind at the end: ${off(frames.find((f) => f.t >= 20.5)!)}`);
  assert.equal(frames.filter((f) => f.cut).length, 0);
});

test('the same seed films the same way; ties are broken by the seed, not by chance', () => {
  const space = rosed(mapOf()), walk = along([[0, 0], [60, 0]]), from: View = { eye: [-8, 2, 0], look: [0, 1, 0], fov: 45, aspect: 16 / 9 };
  const sideAt = (seed: number) => Math.sign(Math.sin(bearingOf(run(space, walk, 14, from, new FollowPlanner(space, null, null, seed)).frames.at(-1)!)));
  assert.equal(sideAt(7), sideAt(7));
  assert.ok(new Set([1, 2, 3, 4, 5, 6, 7, 8].map(sideAt)).size === 2, 'some seeds take the left, some the right');
});

test('a subject that goes nowhere is held, not copied', () => {
  const pts: [number, number][] = [];
  for (let i = 0; i < 24; i++) pts.push([i % 2 ? 4 : 0, (i % 3) - 1]);
  const space = rosed(mapOf()), { frames } = run(space, along(pts, 2.2), 36, VIEW);
  const late = frames.filter((f) => f.t > 20);
  assert.ok(late.filter((f) => f.shot === 'hold').length > 0.8 * late.length, 'a standing camera for most of it');
});

test('the high wide opens on a subject where it has a view, comes down by a move, and is no answer to a cut view', () => {
  const space = rosed(mapOf()), far: View = { eye: [-80, 30, 60], look: [0, 1, 0], fov: 45, aspect: 16 / 9 };
  const { frames } = run(space, along([[0, 0], [60, 0]]), 20, far, opener(space, true));
  assert.equal(frames[0].shot, 'wide'); assert.ok(frames[0].high && heightOver(frames[0]) > BAND.high);
  assert.ok(down(frames[0]) < 25 * DEG, 'a wide, not an overhead view');
  assert.equal(frames.filter((f) => f.cut && f.t > 0).length, 0, 'it comes down by a move of its own');
  assert.ok(heightOver(frames.at(-1)!) <= BAND.high + 0.05 && !frames.at(-1)!.high);
  assert.ok(climb(frames) < 0.5, `climb ${climb(frames)}`);
  // between walls there is no view to open on
  const street = rosed(mapOf(box('n', 20, -3, 40, 0.5, 9), box('s', 20, 3, 40, 0.5, 9)));
  assert.notEqual(run(street, along([[0, 0], [60, 0]]), 2, far, opener(street, true)).frames[0].shot, 'wide');
  // and it is never among the candidates of an ordinary decision
  assert.ok(!candidates(subjectOf(still, 2), 45, 16 / 9, {}).some((c) => c.high));
});

test('about one Follow opening in three takes the high wide, the same for the same body and moment (#5837)', () => {
  const space = rosed(mapOf()), far: View = { eye: [-80, 30, 60], look: [0, 1, 0], fov: 45, aspect: 16 / 9 }, walk = along([[0, 0], [60, 0]]);
  const open = (id: string, at: number, seed = 0) => {
    const planner = new FollowPlanner(space, null, null, seed), i = input(walk, 0);
    planner.viewer = { at, own: false };
    return planner.update(7, 1 / 60, { ...i, members: [{ ...i.members[0], id }] }, far);
  };
  const all = Array.from({ length: 30 }, (_, i) => ({ id: `a${i % 5}`, at: 1000 + 37 * i })), poses = all.map((o) => open(o.id, o.at));
  const wides = poses.filter((p) => p.shot === 'wide');
  assert.ok(wides.length >= 5 && wides.length <= 15, `${wides.length} of 30`);
  for (const p of poses) {
    assert.ok(p.cut, 'an opening is cut to');
    assert.equal(p.high, p.shot === 'wide');
    if (p.shot !== 'wide') assert.ok(p.eye[1] <= BAND.high + 0.05 && Math.hypot(p.eye[0], p.eye[2]) < 12, `eye level and near: ${p.eye}`);
  }
  // another page (its own seed, another clock, a frame later in the same second) opens the same way
  all.forEach((o, i) => assert.equal(open(o.id, o.at + 0.4, i + 1).shot === 'wide', poses[i].shot === 'wide'));
});

test('the first Follow of your own Soul never opens on the high wide; later ones are as any other (#5837)', () => {
  const space = rosed(mapOf()), far: View = { eye: [-80, 30, 60], look: [0, 1, 0], fov: 45, aspect: 16 / 9 }, i = input(along([[0, 0], [60, 0]]), 0);
  for (let at = 0; at < 60; at++) {
    const planner = new FollowPlanner(space), follow = (id: string, own: boolean, x = 0) => { planner.viewer = { at, own }; return planner.update(0, 1 / 60, { ...i, members: [{ ...i.members[0], id, p: [x, 0, 0], future: [] }] }, far); };
    const first = follow('mine', true);
    assert.ok(first.shot !== 'wide' && !first.high && first.cut, `second ${at}: ${first.shot}`);
    // carried far off in the same Follow: still its first
    assert.notEqual(follow('mine', true, 300).shot, 'wide');
    planner.reset();
    assert.equal(follow('mine', true).shot === 'wide', opensWide('mine', at), 'the second Follow');
    planner.reset();
    assert.equal(follow('other', false).shot === 'wide', opensWide('other', at), "another's Soul");
    planner.reset();
    assert.notEqual(follow('mine2', true).shot, 'wide', 'the first Follow of a second Soul of yours');
  }
});

test('the choice of opening is Follow\'s alone: a scene and Broadcast\'s set-down open as they did (#5837)', () => {
  const space = rosed(mapOf()), far: View = { eye: [-80, 30, 60], look: [0, 1, 0], fov: 45, aspect: 16 / 9 }, walk = along([[0, 0], [60, 0]]);
  for (let at = 0; at < 12; at++) {
    const at0 = () => { const planner = new FollowPlanner(space); planner.viewer = { at, own: true }; return planner; };
    assert.equal(filmScene(space, circle, 0.1, VIEW, { wide: true, planner: at0() }).frames[0].shot, 'wide');
    assert.notEqual(run(space, walk, 0.1, far, at0(), () => ({ direct: true })).frames[0].shot, 'wide');
  }
  assert.equal(TUNING.wideOneIn, 3);
});

test('the line of action has two sides, whichever way along it the subject goes', () => {
  assert.equal(sideOf(null, 1), 0);
  assert.equal(sideOf(0, 90 * DEG), sideOf(Math.PI, 90 * DEG));
  assert.equal(sideOf(0, 90 * DEG), -sideOf(0, -90 * DEG));
  assert.equal(sideOf(0, 10 * DEG), 0);
});

test('the skyline counts past the rose\'s reach: a ridge 300 m off closes the sky behind the subject', () => {
  // ground 512 m across, flat but for a ridge 80 m high from x = 320 m on
  const h = new Int32Array(65 * 65);
  for (let j = 0; j < 65; j++) for (let i = 40; i < 65; i++) h[j * 65 + i] = 80000;
  const map = mapOf(node('g', 'eden:ground', [0, 0, 0], { tileSize: 512000, tiles: [[0, 0, new Uint8Array(h.buffer), new Uint8Array(65 * 65)]] } as Partial<MapNode>));
  const space = rosed(map), out = [0, 0, 0];
  // a camera to the west looks east, at the ridge; a camera to the east looks west, at open ground
  assert.ok(space.backdrop(10, 200, Math.PI, out)); assert.ok(out[2] > 10 && out[2] < 20, `skyline ${out[2]}`);
  assert.ok(space.backdrop(10, 200, 0, out)); assert.ok(out[2] < 1, `skyline ${out[2]}`);
});

// C19 (#5359): groups filmed as scenes. A cast run through the group finder, its group handed to the planner.
type Player = { id: string; at: (t: number) => Vec3; facing?: (t: number) => number | null; active?: number };
type SceneFrame = Pose & { t: number; at: [number, number]; line: number | null; front: number; group: Group };
/** Runs `cast` (one published activity) for `seconds` at 60 frames a second; each frame the planner films what
 *  `pick` makes of the group (default: the group, opening wide when `wide`). */
function filmScene(space: Space, cast: readonly Player[], seconds: number, start: View, { wide = false, planner = new FollowPlanner(space), pick }: { wide?: boolean; planner?: FollowPlanner; pick?: (t: number, g: Group, members: MemberIn[]) => SubjectIn | null } = {}) {
  const finder = new GroupFinder(), frames: SceneFrame[] = [], dt = 1 / 60;
  const act: GroupActivity = { id: 'act:scene', name: null, started: true, members: cast.map((c) => ({ body: c.id })) };
  let view = start;
  for (let i = 0; i < seconds * 60; i++) {
    const t = i * dt, members: MemberIn[] = cast.map((c) => {
      const future: number[] = [];
      for (let s = 0.1; s <= 1 + 1e-9; s += 0.1) future.push(s, ...c.at(t + s));
      return { id: c.id, p: c.at(t), future, facing: c.facing?.(t) ?? null, ...(c.active ? { active: c.active } : {}) };
    });
    const g = finder.update(t, dt, { bodies: members, activities: [act] })[0];
    assert.ok(g, `t=${t.toFixed(2)}: a group`);
    const subject = pick?.(t, g, members) ?? { ...g.input, scene: { ...g.scene, ...(wide ? { wide: true } : {}) } };
    const pose = planner.update(t, dt, subject, view);
    frames.push({ ...pose, t, at: g.scene.at, line: g.line, front: g.subject.front, group: g });
    view = { ...view, eye: pose.eye, look: pose.look };
  }
  return { frames, planner };
}
const sceneBearing = (f: SceneFrame) => Math.atan2(f.eye[2] - f.at[1], f.eye[0] - f.at[0]);
const changesAfterStart = (p: FollowPlanner) => Object.entries(p.stats.changes).reduce((a, [k, n]) => a + (k === 'start' ? n - 1 : n), 0);
/** Four round a fire (bearings 60° to 240°, 2 m out, facing in): the open side is at 330°. */
const circle: Player[] = [60, 120, 180, 240].map((deg, k) => ({ id: 'r' + k, at: (t: number): Vec3 => [10 + 2 * Math.cos(deg * DEG) + 0.03 * Math.sin(t * 2 + k), 0, 6 + 2 * Math.sin(deg * DEG)], facing: () => deg * DEG + Math.PI }));
/** Four on a court along x, two at each end, each moving 2 m to and fro. */
const court: Player[] = [[-8, -2], [-8, 2], [8, -2], [8, 2]].map(([x, z], k) => ({ id: 'q' + k, at: (t: number): Vec3 => [x + Math.sin(t * 0.8 + k), 0, z + Math.sin(t * 0.6 + 2 * k)], facing: () => (x < 0 ? 0 : Math.PI) }));

test('a scene is held from its open side, and a thing at its centre is no wall', () => {
  const space = rosed(mapOf(box('fire', 10, 6, 0.6, 0.6, 1.4))), { frames, planner } = filmScene(space, circle, 30, VIEW, { wide: true });
  assert.equal(frames.filter((f) => f.reason === 'stuck').length, 0, 'never stuck');
  for (const f of frames.filter((f) => f.t >= 14)) assert.ok(Math.abs(wrap(sceneBearing(f) - f.front)) < 60 * DEG, `t=${f.t.toFixed(2)}: ${(wrap(sceneBearing(f) - f.front) / DEG).toFixed(0)}° off the open side`);
  assert.ok(changesAfterStart(planner) <= 2, JSON.stringify(planner.stats.changes));
  const rest = frames.filter((f) => f.t >= 14);
  let travel = 0;
  for (let i = 1; i < rest.length; i++) travel += Math.hypot(rest[i].eye[0] - rest[i - 1].eye[0], rest[i].eye[1] - rest[i - 1].eye[1], rest[i].eye[2] - rest[i - 1].eye[2]);
  assert.ok(travel < 0.5, `at rest by 14 s: ${travel.toFixed(2)} m travelled after`);
});

test('a scene opens on a high wide and comes down by a slow move; a big scene stays on it; none without scene.wide', () => {
  const space = rosed(mapOf()), { frames } = filmScene(space, circle, 20, VIEW, { wide: true });
  assert.equal(frames[0].shot, 'wide'); assert.ok(frames[0].high, 'a high view');
  const f1 = frames[60];
  const members = f1.group.input.members.slice(1);
  assert.ok(members.every((m) => Math.hypot(m.p[0] - f1.eye[0], m.p[2] - f1.eye[2]) > 8), 'the wide stands back');
  assert.equal(frames.filter((f) => f.cut && f.t > 0).length, 0, 'it comes down by a move of its own');
  const late = frames.find((f) => f.t >= 14)!;
  assert.ok(!late.high && late.eye[1] <= BAND.high + 0.05, `down by 14 s: ${late.eye[1].toFixed(2)} m`);
  // a big scene (a court) stays on it
  const big = filmScene(space, court, 30, VIEW, { wide: true }).frames;
  assert.ok(big[0].group.subject.radius > 6, `the court is big: ${big[0].group.subject.radius}`);
  assert.ok(big.every((f) => f.shot === 'wide'), 'on the high wide throughout');
  // a small scene without scene.wide: no high wide
  assert.ok(filmScene(space, circle, 8, VIEW).frames.every((f) => f.shot !== 'wide' && !f.high));
});

test('a court: the camera takes one side of the line and keeps it, also across a cut to a member', () => {
  const space = rosed(mapOf()), planner = new FollowPlanner(space);
  let side = 0, ref: number | null = null, cutAt: number | null = null;
  const { frames } = filmScene(space, court, 50, VIEW, {
    wide: true, planner,
    // after 40 s, one of the players filmed closer (Follow's own subject for a Soul, with the scene)
    pick: (t, g, members) => t < 40 ? null : { kind: 'soul', members: [members[1]], scene: g.scene },
  });
  for (const f of frames) {
    // (read against the way along the line first seen: the line turns through 0° as the players move)
    const a = sideAlong(f.line!, ref ?? f.line!, sceneBearing(f)), now = a.side; ref = a.ref;
    if (!side) side = now;
    assert.ok(now === 0 || now === side, `t=${f.t.toFixed(2)}: crossed the line`);
    if (f.t >= 40 && f.cut && cutAt === null) cutAt = f.t;
  }
  assert.ok(side !== 0, 'a side was taken');
  assert.ok(cutAt !== null && cutAt < 40.05, `the change to a member is a cut (${cutAt})`);
});

test('a crew that starts and stops is not re-framed at each', () => {
  // two carry a load east: 4 s walking at 1 m/s, 3 s standing, over and over
  const x = (t: number) => { const n = Math.floor(t / 7), r = t - 7 * n; return 4 * n + Math.min(4, r); };
  const crew: Player[] = [{ id: 'front', at: (t) => [x(t) + 0.8, 0, 0], facing: () => 0 }, { id: 'back', at: (t) => [x(t) - 0.8, 0, 0], facing: () => 0 }];
  const { frames, planner } = filmScene(rosed(mapOf()), crew, 40, VIEW);
  assert.ok(changesAfterStart(planner) <= 3, JSON.stringify(planner.stats.changes));
  assert.equal(frames.filter((f) => f.cut && f.t > 0.05).length, 0, 'no cut after the opening');
});

test('an active member\'s face counts more', () => {
  // two face each other across x; the group's front is +z; two holds, mirror images across it
  const model = (active: number) => {
    const m = new SubjectModel(), pair: MemberIn[] = [{ id: 'a', p: [-1, 0, 0], facing: 0, ...(active ? { active } : {}) }, { id: 'b', p: [1, 0, 0], facing: Math.PI }];
    let s = m.update(0, 1 / 60, { kind: 'group', members: [{ id: 'g', p: [0, 0, 0], facing: Math.PI / 2 }, ...pair] });
    for (let i = 1; i < 60; i++) s = m.update(i / 60, 1 / 60, { kind: 'group', members: [{ id: 'g', p: [0, 0, 0], facing: Math.PI / 2 }, ...pair] });
    return s;
  };
  const q = (s: ReturnType<typeof model>, deg: number) => judge(mapOf(), s, hold(s, deg), null, 0, [], true, { scene: true }).terms!.face!;
  const plain = model(0), keen = model(1);
  assert.ok(Math.abs(q(plain, 40) - q(plain, -40)) < 1e-9, `a tie: ${q(plain, 40)} ${q(plain, -40)}`);
  // the hold at -40° (front +z, so toward +x) looks at a's face
  assert.ok(q(keen, -40) > q(keen, 40) + 0.02, `${q(keen, -40)} ${q(keen, 40)}`);
});

test('a subject set down by Broadcast opens at eye level; Follow still opens on the wide', () => {
  const space = rosed(mapOf()), far: View = { eye: [-80, 30, 60], look: [0, 1, 0], fov: 45, aspect: 16 / 9 }, walk = along([[0, 0], [60, 0]]);
  const direct = run(space, walk, 6, far, new FollowPlanner(space), () => ({ direct: true })).frames;
  assert.notEqual(direct[0].shot, 'wide'); assert.ok(!direct[0].high && heightOver(direct[0]) <= BAND.high + 0.05, `height ${heightOver(direct[0])}`);
  assert.ok(direct.every((f) => !f.high), 'never on a high wide');
  assert.equal(direct.filter((f) => f.cut).length, 1, 'one cut, to the shot');
  assert.equal(run(space, walk, 2, far, opener(space, true)).frames[0].shot, 'wide');
});

test('Broadcast: a new lead whose Souls are all in the frame already is moved to, never cut to (#5771)', () => {
  // the MVP's reel (busy Eden): Broadcast cut between nearly the same framings of the same two dancers, when their
  // group broke up and formed again, or a beat went from the scene to one of them. `same` says the new subject's Souls
  // are all in the picture: the cut is made only for a clear change (the executor's own: MOTION.cutAngle, cutSize).
  const space = rosed(mapOf());
  const still = (id: string, facing: number, extra: Partial<SubjectIn>, p: Vec3 = [0, 0, 0]): SubjectIn => ({ kind: 'soul', members: [{ id, p, future: [], facing }], direct: true, ...extra });
  const film = (second: (t: number) => SubjectIn) => {
    const p = new FollowPlanner(space), dt = 1 / 60, cuts: number[] = [];
    let view = VIEW;
    for (let i = 0; i < 20 * 60; i++) {
      const t = i * dt, pose = p.update(t, dt, t < 10 ? still('a', 0, {}) : second(t), view);
      if (pose.cut) cuts.push(t);
      view = { ...view, eye: pose.eye, look: pose.look };
    }
    return cuts.filter((t) => t >= 10);
  };
  assert.deepEqual(film(() => still('b', 0, { same: true })), [], 'the same place and facing: no cut');
  assert.equal(film(() => still('b', 0, {})).length, 1, 'without `same` a new lead is cut to, as before');
  // (#5771: before, a clear change of framing was cut to; the Soul is in the picture already, so the camera moves)
  assert.deepEqual(film(() => still('b', 0, { same: true }, [0, 0, -10])), [], 'a Soul 10 m off, in the picture: moved to, no cut');
});

test('Broadcast: a fresh shot of the same Soul is a move to a clearly different framing (#5708, the 30 s hold; #5771)', () => {
  // the MVP's reel (busy Eden): the dancers were held 62.8 s on nearly one framing. Broadcast asks, on one frame, for a
  // fresh shot (`fresh`): the planner chooses, at once, a shot whose bearing round the Soul or distance differs clearly,
  // and (#5771) moves to it: a new angle on the same subject is a move, not a cut
  const space = rosed(mapOf()), dt = 1 / 60;
  const still = (extra: Partial<SubjectIn>): SubjectIn => ({ kind: 'soul', members: [{ id: 'a', p: [0, 0, 0], future: [], facing: 0 }], direct: true, ...extra });
  const film = (fresh: boolean) => {
    const p = new FollowPlanner(space), cuts: number[] = [];
    let view = VIEW, before: Vec3 = VIEW.eye, step = 0;
    for (let i = 0; i < 20 * 60; i++) {
      const t = i * dt, pose = p.update(t, dt, still(fresh && i === 10 * 60 ? { fresh: true } : {}), view);
      if (pose.cut) cuts.push(t);
      if (i === 10 * 60 - 1) before = pose.eye;
      if (i >= 10 * 60) step = Math.max(step, Math.hypot(pose.eye[0] - view.eye[0], pose.eye[1] - view.eye[1], pose.eye[2] - view.eye[2]));
      view = { ...view, eye: pose.eye, look: pose.look };
    }
    return { cuts: cuts.filter((t) => t >= 10), before, after: view.eye, step };
  };
  assert.deepEqual(film(false).cuts, [], 'without `fresh` the held Soul is not cut away from');
  const { cuts, before, after, step } = film(true);
  assert.deepEqual(cuts, [], 'no cut');
  assert.ok(step < 0.1, `a continuous move: at most ${step.toFixed(3)} m a frame`);
  const turn = Math.abs(wrap(Math.atan2(after[2], after[0]) - Math.atan2(before[2], before[0])));
  const ratio = Math.hypot(...after) / Math.hypot(...before);
  assert.ok(turn >= 30 * DEG || ratio >= 1.3 || ratio <= 1 / 1.3, `a clear change: ${(turn / DEG).toFixed(1)} degrees, ${ratio.toFixed(2)} times`);
  // Follow (no `direct`) never takes it
  const follow = new FollowPlanner(space);
  let view = VIEW, cut = 0;
  for (let i = 0; i < 12 * 60; i++) { const pose = follow.update(i * dt, dt, { ...still(i === 10 * 60 ? { fresh: true } : {}), direct: undefined }, view); if (i >= 10 * 60 && pose.cut) cut++; view = { ...view, eye: pose.eye, look: pose.look }; }
  assert.equal(cut, 0, 'without `direct`, `fresh` is ignored');
});

test('Broadcast: within one scene a beat to one of its members, and back, is a move, never a cut (#5771)', () => {
  // the owner on the C21 reel (#5718, busy Eden): a cut to a slightly different angle of the same two dancers, then a
  // glide back. Two dance 1.6 m apart as one scene; at 10 s Broadcast films one of them closer (a member beat, the
  // scene's id kept), at 22 s the scene again. Neither is a change of scene, so neither is a cut. The member beat
  // carries no `same` (the stage's look found the Soul not wholly in the picture): the scene alone keeps it a move.
  const space = rosed(mapOf()), dt = 1 / 60, a: Vec3 = [-0.8, 0, 0], b: Vec3 = [0.8, 0, 0];
  const scene = (id: string) => ({ id, line: 0, at: [0, 0] as [number, number] });
  const group = (id: string): SubjectIn => ({ kind: 'group', members: [{ id, p: [0, 0, 0], future: [], facing: Math.PI / 2 }, { id: 'a', p: a, future: [], facing: 0 }, { id: 'b', p: b, future: [], facing: Math.PI }], scene: scene(id), direct: true });
  const member = (id: string): SubjectIn => ({ kind: 'soul', members: [{ id: 'a', p: a, future: [], facing: 0 }], scene: scene(id), direct: true });
  const film = (closer: (t: number) => SubjectIn) => {
    const p = new FollowPlanner(space), cuts: number[] = [];
    let view = VIEW, step = 0, mid: Vec3 = VIEW.eye, at10: Vec3 = VIEW.eye;
    for (let i = 0; i < 34 * 60; i++) {
      const t = i * dt, pose = p.update(t, dt, t < 10 || t >= 22 ? group('group:1') : closer(t), view);
      if (pose.cut) cuts.push(t);
      if (t >= 10) step = Math.max(step, Math.hypot(pose.eye[0] - view.eye[0], pose.eye[1] - view.eye[1], pose.eye[2] - view.eye[2]));
      if (i === 10 * 60 - 1) at10 = pose.eye;
      if (i === 22 * 60 - 1) mid = pose.eye;
      view = { ...view, eye: pose.eye, look: pose.look };
    }
    return { cuts: cuts.filter((t) => t >= 10), step, at10, mid };
  };
  const one = film(() => member('group:1'));
  assert.deepEqual(one.cuts, [], 'the same scene: no cut to the member, none back to the scene');
  assert.ok(one.step < 0.1, `a continuous move: at most ${one.step.toFixed(3)} m a frame`);
  assert.ok(Math.hypot(one.mid[0] - one.at10[0], one.mid[1] - one.at10[1], one.mid[2] - one.at10[2]) > 0.3, 'the member beat did move the camera');
  // a member of another scene (another group's id) is a change of scene: cut to, as before
  assert.equal(film(() => member('group:2')).cuts.filter((t) => t < 22).length, 1, 'another scene: one cut');
});

// #6512: planned trajectories. Broadcast's stage's part is `Trajectories` (broadcast-programme.ts), driven here as the
// stage drives it (broadcast-page.ts): its ask goes to the planner as `prefer` with `direct`, the planner's answer back.
type Ask = Partial<SubjectIn>;
function staged(space: Space, frameOf: (t: number) => SubjectIn, seconds: number, start: View, beat: object & { until?: number; wide?: boolean }, prior: { move: string }[] = [], seed = 1, walking = false) {
  const planner = new FollowPlanner(space), traj = new Trajectories(seed), dt = 1 / 60, frames: (Frame & { ask: Ask['prefer'] | null; kind: string })[] = [];
  let view = start;
  for (let i = 0; i < seconds * 60; i++) {
    const t = i * dt, inp: SubjectIn = { ...frameOf(t), direct: true };
    const ask = traj.ask(beat, null, inp, planner.last, walking, view.eye, t, prior, space);
    if (ask) inp.prefer = ask;
    const pose = planner.update(t, dt, inp, view);
    traj.answer(planner.preferred);
    frames.push({ ...pose, t, p: inp.members[0].p, ask, kind: planner.shot!.kind });
    view = { ...view, eye: pose.eye, look: pose.look };
  }
  return { frames, planner, traj };
}

test('#6512 A1: a walker on a clear street gets a travelling shot, held for the stretch', () => {
  const space = rosed(mapOf(box('row-n', 40, -14, 40, 2, 6), box('row-s', 40, 14, 40, 2, 6))), walk = along([[0, 0], [80, 0]]);
  for (const seed of [1, 2, 3, 4]) {
    const { frames, planner } = staged(space, (t) => input(walk, t), 30, { eye: [-3, 2, 6], look: [0, 1, 0], fov: 45, aspect: 16 / 9 }, { until: Infinity }, [], seed, true);
    const asked = frames.find((f) => f.ask?.kind)?.ask;
    assert.ok(asked?.kind && ['track', 'lead', 'trail'].includes(asked.kind), `a travelling shot is asked: ${JSON.stringify(asked)}`);
    // once taken it is held: from 6 s on the committed shot is the one asked, on the side asked
    const later = frames.filter((f) => f.t >= 6);
    assert.ok(later.every((f) => f.kind === asked!.kind), `seed ${seed}: held, ${[...new Set(later.map((f) => f.kind))]}`);
    if (asked!.side && asked!.kind === 'track') assert.ok(later.every((f) => Math.sign(f.eye[2] - f.p[2]) === (asked!.side === 'right' ? 1 : -1)), `on the ${asked!.side}`);
    assert.ok(later.filter((f) => f.cut).length === 0, 'no cut while it is held');
    assert.ok((planner.stats.changes.better ?? 0) <= 1, `one move to it at most: ${JSON.stringify(planner.stats.changes)}`);
  }
});

test('#6512 A2: in an alley with no room, a lead or a hold', () => {
  // walls 3 m apart and 4 m tall from x = -10 to x = 70; the walker walks inside from the start
  const space = rosed(mapOf(box('north', 30, -1.6, 40, 0.1, 4), box('south', 30, 1.6, 40, 0.1, 4))), walk = along([[0, 0], [60, 0]]);
  const { frames } = staged(space, (t) => input(walk, t), 30, { eye: [-5, 2, 0], look: [0, 1, 0], fov: 45, aspect: 16 / 9 }, { until: Infinity }, [], 1, true);
  assert.deepEqual(frames.find((f) => f.ask)?.ask, { kind: 'lead' }, 'no room beside it: a lead is asked');
  for (const f of frames.filter((x) => x.t >= 6)) {
    assert.ok(['lead', 'hold'].includes(f.kind), `${f.kind} at ${f.t.toFixed(2)}`);
    assert.notEqual(space.sight(f.eye[0], f.eye[1], f.eye[2], f.p[0], f.p[1] + 1.55, f.p[2]), BLOCKED, `hidden at ${f.t}`);
  }
});

/** Four Souls in a circle round (0, 0), 1.3 m out, facing its middle: a group filmed as a scene with no line. */
const ring = (line: number | null = null, ids = ['r0', 'r1', 'r2', 'r3']): SubjectIn => ({ kind: 'group', direct: true, scene: { id: 'g', line, at: [0, 0] },
  members: ids.map((id, k) => { const a = (k * 2 * Math.PI) / ids.length + Math.PI / 4; return { id, p: [1.3 * Math.cos(a), 0, 1.3 * Math.sin(a)] as Vec3, future: [], facing: a + Math.PI }; }) });

test('#6512 A2: a still circle of four on a medium beat gets an arc of 20 to 40 degrees, to the open side, clear all along', () => {
  // a wall stands 4 m east of the circle: the open side is the other way round
  const space = rosed(mapOf(box('east', 6, 0, 0.3, 6, 4))), start: View = { eye: [0.5, 2.2, 6.5], look: [0, 1, 0], fov: 45, aspect: 16 / 9 };
  const { frames } = staged(space, () => ring(), 16, start, { until: 12 });
  const k = frames.findIndex((f) => f.shot === 'arc');
  assert.ok(k >= 0 && frames[k].t < 3, `an arc, early in the beat: ${frames[k]?.t}`);
  const end = frames.length - 1 - [...frames].reverse().findIndex((f) => f.shot === 'arc'), turn = wrap(bearingOf(frames[end + 30]) - bearingOf(frames[k - 1]));
  assert.ok(Math.abs(turn) >= 18 * DEG && Math.abs(turn) <= 42 * DEG, `${(turn / DEG).toFixed(0)} degrees round`);
  assert.ok(turn > 0, `away from the wall (east, bearing 0): ${(turn / DEG).toFixed(0)}`);
  for (const f of frames.slice(k)) {
    assert.ok(!f.cut, 'no cut');
    assert.ok(space.clearance(f.eye[0], f.eye[1], f.eye[2], 1) >= 0.45 && space.sight(f.eye[0], f.eye[1], f.eye[2], 0, 1.5, 0) !== BLOCKED, `clear at ${f.t}`);
  }
});

test('#6512: an arc never crosses the line between two speakers; where no arc is clear, a push in; where none, still', () => {
  const pair: SubjectIn = { kind: 'group', direct: true, scene: { id: 'p', line: 0, at: [0, 0] }, members: [{ id: 'a', p: [-0.8, 0, 0], future: [], facing: 0 }, { id: 'b', p: [0.8, 0, 0], future: [], facing: Math.PI }] };
  // the camera 25 degrees off the line (south of it, toward +x): an arc toward the line would cross it
  const d = 6, b0 = 25 * DEG, start: View = { eye: [d * Math.cos(b0), 2, d * Math.sin(b0)], look: [0, 1, 0], fov: 45, aspect: 16 / 9 };
  const open = staged(rosed(mapOf()), () => pair, 14, start, { until: 12 }).frames;
  const k = open.findIndex((f) => f.shot === 'arc');
  assert.ok(k >= 0, 'an arc');
  for (const f of open.slice(k)) assert.ok(Math.sin(bearingOf(f)) > 0, `on its side of the line at ${f.t.toFixed(2)}: ${(bearingOf(f) / DEG).toFixed(0)}`);
  // posts close on both sides of the camera's way round: no arc is clear; the push in is
  const posts = [-40, -30, -20, 20, 30, 40].map((a, i) => box('post' + i, 6 * Math.cos(Math.PI / 2 + a * DEG), 6 * Math.sin(Math.PI / 2 + a * DEG), 0.4, 0.4, 4));
  const ringed = rosed(mapOf(...posts)), south: View = { eye: [0, 2, 6], look: [0, 1, 0], fov: 45, aspect: 16 / 9 };
  const pushed = staged(ringed, () => ring(), 12, south, { until: 12 });
  assert.ok(!pushed.frames.some((f) => f.shot === 'arc'), 'no arc through the posts');
  assert.ok(pushed.frames.some((f) => f.shot === 'push'), 'a push in instead');
  assert.equal(pushed.traj.took, 'push');
});

test('#6512 A3: without `direct` a preference changes nothing: Follow films exactly as main', () => {
  const space = rosed(mapOf(box('hall', 40, 7, 12, 5, 8))), walk = along([[0, 0], [12, 0], [12, 14], [-6, 14]]);
  const plain = run(space, walk, 30, VIEW).frames;
  const asked = run(space, walk, 30, VIEW, new FollowPlanner(space), () => ({ prefer: { kind: 'trail', side: 'left', move: 'arc' } })).frames;
  assert.deepEqual(asked, plain);
  const stillPlain = run(space, still, 20, VIEW).frames, stillAsked = run(space, still, 20, VIEW, new FollowPlanner(space), () => ({ prefer: { move: 'arc' } })).frames;
  assert.deepEqual(stillAsked, stillPlain);
});

test('#6512: the rhythm: no move type twice running, never three still shots, an arc then a push', () => {
  const base = { on: 'left' as const, medium: true, length: 12, draw: 0, still: false };
  const room = { left: true, right: true };
  for (const last of ['track', 'lead', 'trail']) for (const draw of [0, 0.3, 0.6, 0.99]) {
    const t = trajectory({ ...base, room, prior: [{ move: 'still' }, { move: last }], draw });
    assert.ok(t?.kind && t.kind !== last, `${last} then ${t?.kind}`);
  }
  assert.deepEqual(trajectory({ ...base, room: { left: false, right: true }, prior: [], draw: 0 }), { kind: 'track', side: 'right' }, 'on the side with room');
  assert.equal(trajectory({ ...base, room: null, still: true, length: 6, prior: [] }), null, 'a short beat stays still');
  assert.deepEqual(trajectory({ ...base, room: null, still: true, length: 6, prior: [{ move: 'still' }, { move: 'still' }] }), { move: 'arc' }, 'after two still shots, a move');
  assert.deepEqual(trajectory({ ...base, room: null, still: true, prior: [{ move: 'arc' }] }), { move: 'push' }, 'never an arc after an arc');
});

/** #5389: the planner run as `run` does, with the viewer's drag or zoom `steer(daz, ddist)` at `at` seconds. */
function steered(space: Space, walk: Walk, seconds: number, start: View, at: number, daz: number, ddist: number, planner = new FollowPlanner(space)) {
  const frames: (Frame & { az: number; dist: number; holds: boolean | null })[] = [], dt = 1 / 60;
  let view = start, took = false;
  for (let i = 0; i < seconds * 60; i++) {
    const t = i * dt;
    if (!took && t >= at) { took = planner.steer(daz, ddist); assert.ok(took, 'the planner takes the hand'); }
    const pose = planner.update(t, dt, input(walk, t), view);
    frames.push({ ...pose, t, p: walk(t), az: planner.shot!.az, dist: planner.shot!.dist, holds: planner.handHolds });
    view = { ...view, eye: pose.eye, look: pose.look };
  }
  return { frames, planner };
}

test('#5389 A1: a drag and a zoom on a still Soul set the shot at once, and nothing changes it for the next 30 s', () => {
  const at = 8, daz = 70 * DEG, ddist = 2;
  const { frames, planner } = steered(mapOf(), () => [3, 0, 3], at + 31, VIEW, at, daz, ddist);
  const before = frames.filter((f) => f.t < at).at(-1)!, after = frames.find((f) => f.t >= at)!;
  // the frame after the gesture shows the hand's view: turned by the drag, drawn back by the zoom, no blend
  assert.ok(Math.abs(wrap(bearingOf(after) - bearingOf(before) - daz)) < 3 * DEG, `turned ${(wrap(bearingOf(after) - bearingOf(before)) / DEG).toFixed(1)}°`);
  const flat = (f: Frame) => Math.hypot(f.eye[0] - f.p[0], f.eye[2] - f.p[2]);
  assert.ok(Math.abs(flat(after) - flat(before) - ddist) < 0.2, `drawn back ${(flat(after) - flat(before)).toFixed(2)} m`);
  assert.equal(after.cut, false, 'a steer is no cut');
  assert.equal(after.reason, 'hand');
  // and for the next 30 s the hand's direction and distance are kept as they are
  const held = frames.filter((f) => f.t >= at && f.t <= at + 30);
  for (const f of held) {
    assert.ok(Math.abs(wrap(f.az - after.az)) < 1e-9 && Math.abs(f.dist - after.dist) < 1e-9, `the shot changed at ${f.t.toFixed(2)}`);
    assert.ok(Math.hypot(f.eye[0] - after.eye[0], f.eye[1] - after.eye[1], f.eye[2] - after.eye[2]) < 0.05, `the camera moved at ${f.t.toFixed(2)}`);
    assert.equal(f.holds, true);
  }
  assert.equal(planner.stats.changes.hand, 1);
  // Follow pressed again lets go of the hand
  planner.reset();
  assert.equal(planner.hand, null);
});

test('#5389 A2: a walker steered to one side is held there through a clear stretch and let go at a wall: no climb, no extra cut', () => {
  // east along z = 0; from x = 40 a wall stands 1.6 m to the south, on the side the hand put the camera
  const space = mapOf(box('south', 60, 1.6, 20, 0.1, 4)), walk = along([[0, 0], [80, 0]]), at = 8;
  const plain = run(space, walk, at, VIEW).frames.at(-1)!;
  // the drag puts the camera south of the walker, beside it (+z is a bearing of 90°)
  const daz = wrap(90 * DEG - bearingOf(plain));
  const { frames, planner } = steered(space, walk, 50, VIEW, at, daz, 0);
  const clear = frames.filter((f) => f.t >= at && f.p[0] < 33), wall = frames.filter((f) => f.p[0] > 45 && f.p[0] < 70);
  // held through the clear stretch: the camera stays on the hand's side, beside the walker
  const kept = clear.filter((f) => f.holds).length / clear.length;
  assert.ok(kept > 0.95, `held ${(100 * kept).toFixed(0)}% of the clear stretch`);
  for (const f of clear) assert.ok(f.eye[2] - f.p[2] > 1.5, `south of the walker at ${f.t.toFixed(1)}`);
  // let go at the wall: the camera never stands behind it (south of it, along it), and the walker is not hidden there
  for (const f of wall) {
    assert.ok(f.eye[0] < 40 || f.eye[2] < 1.5, `behind the wall at ${f.t.toFixed(1)}: ${f.eye.map((x) => x.toFixed(2))}`);
    assert.equal(f.holds, false, `the hand's side is let go at ${f.t.toFixed(1)}`);
    assert.notEqual(space.sight(f.eye[0], f.eye[1], f.eye[2], f.p[0], f.p[1] + 1.55, f.p[2]), BLOCKED, `hidden at ${f.t.toFixed(1)}`);
  }
  // with no forced climb (2 m in 2 s), and no cut within 8 s of another
  const after = frames.filter((f) => f.t >= at);
  assert.ok(climb(after) < 2, `climb ${climb(after).toFixed(2)}`);
  const cuts = after.filter((f) => f.cut).map((f) => f.t);
  for (let i = 1; i < cuts.length; i++) assert.ok(cuts[i] - cuts[i - 1] >= 8, `cuts at ${cuts.map((c) => c.toFixed(1))}`);
  assert.ok(planner.hand, 'the hand is kept until Follow starts afresh');
});

test('#5389 A5: without a hand the planner is as before (the hand term says nothing)', () => {
  const space = mapOf(), s = subjectOf(still, 3), shots = candidates(s, 45, 16 / 9);
  for (const shot of shots.slice(0, 40)) assert.deepEqual(judge(space, s, shot, null), judge(space, s, shot, null, 0, [], true, { hand: null }));
});

test('#5389: the hand turns the camera round the Soul, never through a wall: it comes in along the bearing instead', () => {
  // a wall 3 m west of a still Soul; the drag turns the camera to the west, the zoom draws it back to 6 m
  const space = mapOf(box('west', -3, 0, 0.2, 8, 4)), at = 8;
  const plain = run(space, () => [0, 0, 0], at, VIEW).frames.at(-1)!;
  const { frames } = steered(space, () => [0, 0, 0], at + 3, VIEW, at, wrap(Math.PI - bearingOf(plain)), 6);
  for (const f of frames.filter((x) => x.t >= at)) {
    assert.ok(f.eye[0] > -2.8, `through the wall at ${f.t.toFixed(2)}: x ${f.eye[0].toFixed(2)}`);
    assert.notEqual(space.sight(f.eye[0], f.eye[1], f.eye[2], 0, 1.55, 0), BLOCKED);
  }
  assert.ok(Math.abs(wrap(bearingOf(frames.find((x) => x.t >= at)!) - Math.PI)) < 5 * DEG, 'at the hand\'s bearing');
});

test('#5389: a hand in a room keeps the camera in that room', () => {
  // a 6 m room round a still Soul (walls at ±3 m); the drag asks 10 m: the camera stays inside, in sight
  const walls = mapOf(box('n', 0, 3, 3, 0.1, 3), box('s', 0, -3, 3, 0.1, 3), box('e', 3, 0, 0.1, 3, 3), box('w', -3, 0, 0.1, 3, 3));
  const space: Space = Object.assign(Object.create(walls), { roomAt: (x: number, _y: number, z: number) => (Math.abs(x) < 2.9 && Math.abs(z) < 2.9 ? 1 : 0) });
  const { frames } = steered(space, () => [0, 0, 0], 12, VIEW, 8, 60 * DEG, 8);
  for (const f of frames.filter((x) => x.t >= 8)) assert.ok(Math.abs(f.eye[0]) < 3 && Math.abs(f.eye[2]) < 3, `left the room at ${f.t.toFixed(2)}: ${f.eye.map((v) => v.toFixed(2))}`);
});

test('#5389: a drag toward a wall nearer than the camera may come keeps the last clear bearing; the Soul is never hidden', () => {
  // a wall 0.6 m west of a still Soul, nearer than STEER.near: a half-second drag turns the camera to the west
  const space = mapOf(box('west', -0.65, 0, 0.05, 8, 4)), at = 8, steps = 30;
  const planner = new FollowPlanner(space), dt = 1 / 60, walk = () => [0, 0, 0] as Vec3;
  let view = VIEW, turn = 0, refused = 0;
  for (let i = 0; i < (at + 3) * 60; i++) {
    const t = i * dt;
    if (t >= at && i < at * 60 + steps) {
      if (!turn) turn = wrap(Math.PI - Math.atan2(planner.shot!.anchor ? planner.shot!.anchor[2] : view.eye[2], planner.shot!.anchor ? planner.shot!.anchor[0] : view.eye[0])) / steps;
      if (!planner.steer(turn, 0)) refused++;
    }
    const pose = planner.update(t, dt, input(walk, t), view);
    view = { ...view, eye: pose.eye, look: pose.look };
    if (t >= at) {
      assert.ok(pose.eye[0] > -0.6, `behind the wall at ${t.toFixed(2)}: x ${pose.eye[0].toFixed(2)}`);
      assert.notEqual(space.sight(pose.eye[0], pose.eye[1], pose.eye[2], 0, 1.55, 0), BLOCKED, `hidden at ${t.toFixed(2)}`);
    }
  }
  assert.ok(refused > 0, 'the bearings behind the wall are refused');
});

test('#5389: two drags in one frame both count', () => {
  const planner = new FollowPlanner(mapOf()), dt = 1 / 60, walk = () => [3, 0, 3] as Vec3;
  let view = VIEW;
  for (let i = 0; i < 8 * 60; i++) { const pose = planner.update(i * dt, dt, input(walk, i * dt), view); view = { ...view, eye: pose.eye, look: pose.look }; }
  const b0 = bearingOf({ eye: view.eye, p: [3, 0, 3] } as never);
  assert.ok(planner.steer(20 * DEG, 0) && planner.steer(20 * DEG, 0));
  const pose = planner.update(8, dt, input(walk, 8), view);
  assert.ok(Math.abs(wrap(bearingOf({ ...pose, p: [3, 0, 3] } as never) - b0 - 40 * DEG)) < 3 * DEG, 'both turns');
});

// #7906: Follow frames its Soul with no other body standing in front of it, by the bodies' places.
{
  const at: Vec3 = [0, 0, 0];
  /** The planner on a still Soul at the origin: `settle` seconds alone, then `seconds` more with `others` standing
   *  near. → the frames of the second part, and the bearing (from the Soul to the camera) it had settled on. */
  const follow = (others: (bearing: number) => Vec3[], settle = 14, seconds = 30) => {
    const planner = new FollowPlanner(mapOf()), dt = 1 / 60, frames: Frame[] = [];
    let view = VIEW, placed: Vec3[] = [], settled = 0;
    for (let i = 0; i < (settle + seconds) * 60; i++) {
      const t = i * dt;
      if (i === settle * 60) { settled = Math.atan2(view.eye[2], view.eye[0]); placed = others(settled); }
      const pose = planner.update(t, dt, { kind: 'soul', members: [{ id: 'a', p: at, future: [], facing: 0 }], others: placed }, view);
      if (i >= settle * 60) frames.push({ ...pose, t, p: at });
      view = { ...view, eye: pose.eye, look: pose.look };
    }
    return { frames, settled };
  };
  const bearing = (f: Frame) => Math.atan2(f.eye[2] - at[2], f.eye[0] - at[0]);
  const blocked = (f: Frame, others: Vec3[]) => inFront({ others: others.flat() }, f.eye[0], f.eye[1], f.eye[2], 0, 0.87, 0) || inFront({ others: others.flat() }, f.eye[0], f.eye[1], f.eye[2], 0, 1.55, 0);
  const ring = (r: number, n: number, from = 0): Vec3[] => Array.from({ length: n }, (_, k) => [Math.cos(from + (2 * Math.PI * k) / n) * r, 0, Math.sin(from + (2 * Math.PI * k) / n) * r]);

  test('#7906: a body in the line to the Soul is in front; one beside the line, behind the Soul or under the line is not', () => {
    const s = (...o: Vec3[]) => ({ others: o.flat() });
    assert.equal(inFront(s([2, 0, 0]), 5, 2, 0, 0, 1, 0), true, 'between, on the line');
    assert.equal(inFront(s([2, 0, 0.5]), 5, 2, 0, 0, 1, 0), false, 'half a metre beside it');
    assert.equal(inFront(s([-1, 0, 0]), 5, 2, 0, 0, 1, 0), false, 'behind the Soul');
    assert.equal(inFront(s([3, 0, 0]), 9, 12, 0, 0, 1, 0), false, 'the line passes over its head');
    assert.equal(inFront(s(), 5, 2, 0, 0, 1, 0), false, 'nobody near');
  });

  test('#7906: a clear bearing is kept: bodies standing near but not in front do not move the camera', () => {
    // two bodies 1 m from the Soul, a quarter turn either side of the camera
    const { frames, settled } = follow((b) => [[Math.cos(b + Math.PI / 2), 0, Math.sin(b + Math.PI / 2)], [Math.cos(b - Math.PI / 2), 0, Math.sin(b - Math.PI / 2)]]);
    const most = Math.max(...frames.map((f) => Math.abs(wrap(bearing(f) - settled))));
    assert.ok(most < 2 * DEG, `the camera turned ${(most / DEG).toFixed(1)}° round the Soul`);
    assert.ok(!frames.some((f) => blocked(f, [[Math.cos(settled + Math.PI / 2), 0, Math.sin(settled + Math.PI / 2)]])), 'nobody in front');
  });

  test('#7906: a blocked bearing is moved from, to one with nobody in front, and stays there', () => {
    let placed: Vec3[] = [];
    // a body 1 m from the Soul, straight between it and the camera
    const { frames, settled } = follow((b) => (placed = [[Math.cos(b), 0, Math.sin(b)]]));
    assert.ok(blocked(frames[0], placed), 'in front at first');
    const last = frames.at(-1)!, cleared = frames.findIndex((f) => !blocked(f, placed));
    assert.ok(cleared >= 0 && frames[cleared].t - frames[0].t < 12, `cleared after ${cleared < 0 ? 'never' : (frames[cleared].t - frames[0].t).toFixed(1) + ' s'}`);
    assert.ok(!frames.slice(cleared).some((f) => blocked(f, placed)), 'and nobody in front again');
    assert.ok(Math.abs(wrap(bearing(last) - settled)) > 10 * DEG, 'it went round the Soul');
    assert.equal(frames.filter((f) => f.cut).length, 0, 'by a move, not a cut');
  });

  test('#7906: with a body in front from every bearing, the camera stays nearest to where it was', () => {
    let placed: Vec3[] = [];
    const { frames, settled } = follow((b) => (placed = ring(0.8, 12, b)));
    assert.ok(frames.every((f) => blocked(f, placed)), 'nobody can be seen past');
    const most = Math.max(...frames.map((f) => Math.abs(wrap(bearing(f) - settled))));
    assert.ok(most < 2 * DEG, `the camera turned ${(most / DEG).toFixed(1)}° round the Soul`);
  });
}

test('#7926: in an upright frame a group spread across the ground is framed closer and lower; a landscape frame is as before', () => {
  const still = along([[0, 0], [0.001, 0]]);
  const s = subjectOf(still, 2, () => ({ company: [] }));
  const group = { ...s, kind: 'group' as const, radius: 4 };
  const fov = 45, up = candidates(group, fov, 390 / 844), flat = candidates(group, fov, 16 / 9);
  const shareAt = (d: number) => group.height / (2 * d * Math.tan((fov * Math.PI) / 360));
  assert.ok(Math.max(...up.map((c) => c.dist)) < Math.max(...flat.map((c) => c.dist)) / 2, 'closer than fitting its width into the narrow frame');
  assert.ok(up.every((c) => c.kind === 'wide' || shareAt(c.dist) >= SCALES_UPRIGHT), `each framing shows a body at least ${SCALES_UPRIGHT} of the frame: ${Math.min(...up.map((c) => shareAt(c.dist))).toFixed(3)}`);
  assert.ok(Math.max(...up.map((c) => c.height)) < Math.max(...flat.map((c) => c.height)), 'lower');
  // a landscape frame: the distances the old rule gave (the width across the frame, or the height)
  const old = (f: number) => Math.max(2.4, Math.max(group.height, (2 * group.radius) / (16 / 9) + 0.6) / (2 * Math.tan((fov * Math.PI) / 360) * f));
  assert.deepEqual([...new Set(flat.map((c) => c.dist))].sort(), [...new Set([1.35, 1, 0.72].map((k) => old(0.44 * k)))].sort());
});
const SCALES_UPRIGHT = 0.2;
