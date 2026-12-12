// Camera C09 (#5349): the executor on its own, in the open and with a wall the map knows of: blends and cuts, the
// cut limiter, slack, and the safe area in landscape and in portrait with a Soul card over the lower part.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { CutLimiter, MOTION, Rig, safeArea, visibleLens, type Change, type Lens } from './executor.ts';
import { DEG, type Shot, type Space } from './planner/shots.ts';
import type { Subject, Vec3 } from './planner/subject.ts';

const OPEN: Space = { sight: () => 0, clearance: () => 9, groundAt: () => 0, roomAt: () => 0 };
/** A wall on the line x = `at`: nothing is seen across it. */
const walled = (at: number): Space => ({ ...OPEN, sight: (ax, _ay, _az, bx) => ((ax - at) * (bx - at) < 0 ? 1 : 0) });
const LAND: Lens = { fov: 45, aspect: 16 / 9 };
/** A phone held upright, 390 by 844, with the Soul card over the lower 300. */
const PHONE: Lens = { fov: 45, aspect: 390 / 844, safe: safeArea(390, 844, { bottom: 300 }) };

/** A subject at `x` on the x axis, walking along it at `speed`. */
function subject(x: number, speed = 0): Subject {
  return { kind: 'soul', id: 'a', centre: [x, 0, 0], radius: 0.45, height: 1.75, shell: 0.35, front: 0, speed, vel: [speed, 0], moving: speed > 0.2, known: 1, path: new Float64Array(0), jumped: false,
    faces: [], props: [], company: [], others: [], line: null, goal: null, goalDist: Infinity, roam: null, beat: -Infinity, beatKind: 'begin', moment: -Infinity, walked: 0, stood: 0 };
}
const shot = (azDeg: number, dist = 6, height = 2.1): Shot => ({ kind: 'track', az: azDeg * DEG, frame: 0, dist, height, fov: 45, anchor: null });
/** Where a point shows in the frame of a camera at `eye` looking at `look`: across and up, -1 to 1. */
function shows(eye: Vec3, look: Vec3, p: Vec3, lens: Lens): [number, number] {
  const sub = (a: Vec3, b: Vec3): Vec3 => [a[0] - b[0], a[1] - b[1], a[2] - b[2]], dot = (a: Vec3, b: Vec3) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
  const unit = (a: Vec3): Vec3 => { const l = Math.hypot(...a); return [a[0] / l, a[1] / l, a[2] / l]; };
  const f = unit(sub(look, eye)), r = unit([-f[2], 0, f[0]]), u: Vec3 = [r[1] * f[2] - r[2] * f[1], r[2] * f[0] - r[0] * f[2], r[0] * f[1] - r[1] * f[0]];
  const d = sub(p, eye), z = dot(d, f), t = Math.tan((lens.fov * DEG) / 2);
  return [dot(d, r) / (z * t * lens.aspect), dot(d, u) / (z * t)];
}

/** Run a rig at 60 frames a second: `at(t)` gives the shot and the subject's place. */
function run(seconds: number, at: (t: number) => { shot: Shot; x: number; speed?: number }, opts: { space?: Space; lens?: Lens; rig?: Rig; from?: number } = {}) {
  const rig = opts.rig ?? new Rig(), lens = opts.lens ?? LAND, space = opts.space ?? OPEN, frames: { t: number; eye: Vec3; look: Vec3; head: Vec3; feet: Vec3; change: Change | null }[] = [];
  for (let i = 0; i < seconds * 60; i++) {
    const t = (opts.from ?? 0) + i / 60, a = at(t), s = subject(a.x, a.speed ?? 0), feet: Vec3 = [a.x, 0, 0], head: Vec3 = [a.x, 1.63, 0];
    frames.push({ t, head, feet, ...rig.step(t, 1 / 60, a.shot, s, space, lens, head, feet) });
  }
  return { rig, frames };
}
/** The largest step in the camera's velocity between two frames (m/s), leaving out the frames round a cut. */
function jolt(frames: { eye: Vec3; change: Change | null }[]): number {
  let most = 0, quiet = 0;
  for (let i = 2; i < frames.length; i++) {
    if (frames[i].change === 'cut') quiet = 3;
    if (quiet-- > 0) continue;
    const a = frames[i - 2].eye, b = frames[i - 1].eye, c = frames[i].eye;
    most = Math.max(most, Math.hypot(c[0] - 2 * b[0] + a[0], c[1] - 2 * b[1] + a[1], c[2] - 2 * b[2] + a[2]) * 60);
  }
  return most;
}

test('the cut limiter: two a minute, 8 s apart', () => {
  const cuts = new CutLimiter();
  assert.ok(cuts.available(0)); cuts.record(0);
  assert.ok(!cuts.available(7.9)); assert.ok(cuts.available(8)); assert.ok(!cuts.available(8, 30));
  cuts.record(8);
  assert.ok(!cuts.available(30)); assert.ok(!cuts.available(59.9));
  assert.ok(cuts.available(60.1)); assert.ok(cuts.available(68.1, 30));
});

test('a near shot with a clear way is blended to in 1.5 to 3 s, with no step in the camera\'s speed', () => {
  for (const turn of [10, 35, 55]) {
    const a = shot(90), b = shot(90 - turn);
    const { frames, rig } = run(12, (t) => ({ shot: t < 4 ? a : b, x: 1.4 * t, speed: 1.4 }));
    const change = frames.find((f) => f.t >= 4)!;
    assert.equal(change.change, 'blend', `${turn}°`);
    assert.equal(rig.counts.cut, 0);
    // the blend's length: until the camera is where the new shot has it (within 2 cm), riding with the subject
    const rel = (f: typeof change): Vec3 => [f.eye[0] - f.feet[0], f.eye[1], f.eye[2]], end = rel(frames.at(-1)!);
    const arrived = frames.find((f) => f.t >= 4 && Math.hypot(rel(f)[0] - end[0], rel(f)[1] - end[1], rel(f)[2] - end[2]) < 0.02)!;
    assert.ok(arrived.t - 4 >= 1.2 && arrived.t - 4 <= MOTION.blendMax + 0.05, `${turn}°: ${arrived.t - 4} s`);
    // no step: between two frames the speed changes by no more than the acceleration limit allows
    assert.ok(jolt(frames) < (MOTION.arcAccel * 1.1) / 60, `${turn}°: jolt ${jolt(frames)}`);
  }
});

test('a far shot, or one behind a wall, is a hard cut; with no cut to be had the move is made slowly', () => {
  const a = shot(90), far = shot(-90), wall = walled(100);
  // far: the other side of the subject
  let r = run(8, (t) => ({ shot: t < 4 ? a : far, x: 0 }));
  assert.equal(r.frames.find((f) => f.t >= 4)!.change, 'cut');
  assert.ok(Math.abs(r.frames.find((f) => f.t >= 4)!.eye[2] + 6) < 0.01, 'set down in the new shot at once');
  // near, but the map has a wall between: the subject stands on the wall's line, the two views either side
  r = run(8, (t) => ({ shot: t < 4 ? shot(20) : shot(160), x: 100 }), { space: wall });
  assert.equal(r.frames.find((f) => f.t >= 4)!.change, 'cut');
  // the limiter has none to give (a cut 5 s before): the same far change is a slow move, longer than a blend
  const rig = new Rig();
  r = run(4, () => ({ shot: a, x: 0 }), { rig });
  rig.cut(4, a, subject(0));
  r = run(14, (t) => ({ shot: t < 9 ? a : far, x: 0 }), { rig, from: 4 });
  assert.equal(r.frames.find((f) => f.t >= 9)!.change, 'slow');
  const arrived = r.frames.find((f) => f.t >= 9 && Math.abs(f.eye[2] + 6) < 0.02 && Math.abs(f.eye[0]) < 0.02)!;
  assert.ok(arrived.t - 9 > MOTION.blendMax && arrived.t - 9 <= MOTION.slowMost + 0.05, `${arrived.t - 9} s`);
  assert.ok(jolt(r.frames) < (MOTION.arcAccel * 1.1) / 60);
  assert.equal(rig.counts.cut, 1);
});

test('slack: the subject drifts in frame and the look does not turn; past the slack the look follows', () => {
  // a hold: the camera stands, the subject steps 0.3 m to the side and back
  const hold: Shot = { kind: 'hold', az: 90 * DEG, frame: 0, dist: 6, height: 2.1, fov: 45, anchor: [0, 2.1, 6] };
  const { frames } = run(16, (t) => ({ shot: hold, x: t < 4 ? 0 : t < 8 ? 0.3 * Math.sin(((t - 4) * Math.PI) / 2) : t < 10 ? 0 : (t - 10) * 1.4, speed: t < 10 ? 0 : 1.4 }));
  const dir = (f: (typeof frames)[0]) => Math.atan2(f.look[2] - f.eye[2], f.look[0] - f.eye[0]);
  const still = frames.filter((f) => f.t > 3 && f.t < 10).map(dir);
  assert.ok(Math.max(...still) - Math.min(...still) < 0.05 * DEG, 'the look holds while the subject moves inside the slack');
  // walking away past the camera's view: the look turns after it, and the head stays in the frame
  assert.ok(Math.abs(dir(frames.at(-1)!) - dir(frames[200])) > 20 * DEG);
  for (const f of frames) { const [x, y] = shows(f.eye, f.look, f.head, LAND); assert.ok(Math.abs(x) < 1 && Math.abs(y) < 1, `head at ${x}, ${y} (t ${f.t})`); }
});

test('the safe area: in landscape and on an upright phone with the Soul card, the head stays in the part that shows', () => {
  assert.deepEqual(safeArea(390, 844, { bottom: 300 }), { left: -1, right: 1, bottom: 600 / 844 - 1, top: 1 });
  assert.equal(safeArea(390, 844, { bottom: 844 }), null);
  // the planner sizes its shots for the part that shows: narrower and lower than the frame
  const v = visibleLens(PHONE);
  assert.ok(v.fov < 45 * 0.7 && Math.abs(v.aspect - 390 / 544) < 1e-9);
  for (const lens of [LAND, PHONE]) {
    const safe = lens.safe ?? { left: -1, right: 1, bottom: -1, top: 1 }, dist = lens === PHONE ? 11 : 6;
    // a walk with a stop, a blend to another side on the way and a cut
    const { frames } = run(30, (t) => ({ shot: t < 8 ? shot(60, dist) : t < 18 ? shot(15, dist) : shot(-120, dist), x: t < 12 ? 1.4 * t : 16.8 + Math.max(0, t - 14) * 1.4, speed: t < 12 || t > 14 ? 1.4 : 0 }), { lens });
    let middle = 0;
    for (const f of frames) {
      const [x, y] = shows(f.eye, f.look, f.head, lens);
      assert.ok(x > safe.left && x < safe.right && y > safe.bottom && y < safe.top, `head at ${x.toFixed(2)}, ${y.toFixed(2)} (t ${f.t.toFixed(2)})`);
      middle += shows(f.eye, f.look, [f.feet[0], 1.08, 0], lens)[1];
    }
    // the body is composed round the middle of the safe area, not of the frame
    assert.ok(Math.abs(middle / frames.length - (safe.top + safe.bottom) / 2) < 0.12, `middle ${middle / frames.length}`);
  }
});

// --- C15 (#5355) -----------------------------------------------------------------------------------------------------

test('lead room: a subject crossing the frame sits back from its middle, on the side it comes from', () => {
  // walking along +x, filmed from its side
  const { frames } = run(12, (t) => ({ shot: SIDE, x: 1.4 * t, speed: 1.4 }));
  const f = frames.at(-1)!, mid: Vec3 = [f.feet[0], 1, 0], x = shows(f.eye, f.look, mid, LAND)[0], ahead = shows(f.eye, f.look, [mid[0] + 1, 1, 0], LAND)[0];
  assert.ok(Math.abs(x) > 0.1 && Math.abs(x) < 0.3, `off the middle by ${x}`);
  assert.ok(Math.sign(ahead - x) === -Math.sign(x), 'the room is ahead of it');
  // standing, it comes back to the middle
  const stood = run(8, () => ({ shot: SIDE, x: 0 })).frames.at(-1)!;
  assert.ok(Math.abs(shows(stood.eye, stood.look, [0, 1, 0], LAND)[0]) < 0.05);
});
const SIDE = shot(90);

test('a shot may sit its subject low in the frame: the horizon goes off-centre under a big sky', () => {
  const low: Shot = { ...shot(90, 10, 1.5), drop: -0.42 }, plain = shot(90, 10, 1.5);
  const y = (sh: Shot) => { const f = run(6, () => ({ shot: sh, x: 0 })).frames.at(-1)!; return { body: shows(f.eye, f.look, [0, 1, 0], LAND)[1], horizon: shows(f.eye, f.look, [0, f.eye[1], -1000], LAND)[1] }; };
  assert.ok(y(low).body < -0.3 && y(low).horizon < -0.15, JSON.stringify(y(low)));
  assert.ok(Math.abs(y(plain).body) < 0.12);
});

test('a slow move of the shot\'s own takes its time, and a cut of the executor\'s own does not cross the line of action', () => {
  // a far change with a cut to be had is a cut; told to take 7 s (an arc), it is a move of 7 s
  const near = shot(80), far = shot(-25), slow: Shot = { ...shot(-25), over: 7, move: 'arc' };
  const cut = run(3, (t) => ({ shot: t < 1 ? near : far, x: 0 }));
  assert.ok(cut.frames.some((f) => f.t >= 1 && f.change === 'cut'));
  const arc = run(10, (t) => ({ shot: t < 1 ? near : slow, x: 0 }));
  assert.ok(!arc.frames.some((f) => f.t >= 1 && f.change === 'cut'));
  const at = (t: number) => arc.frames[Math.round(t * 60)].eye, end = arc.frames.at(-1)!.eye;
  assert.ok(Math.hypot(at(3.5)[0] - end[0], at(3.5)[2] - end[2]) > 1.5, 'still on its way after 2.5 s');
  assert.ok(Math.hypot(at(8.5)[0] - end[0], at(8.5)[2] - end[2]) < 0.05, 'there after 7 s');
  assert.ok(jolt(arc.frames) < 0.35);
  // with a line of action along x (the subject's own), the same far change crosses it: the executor does not cut
  const rig = new Rig(); rig.line = 0;
  assert.ok(!run(3, (t) => ({ shot: t < 1 ? near : far, x: 0 }), { rig }).frames.some((f) => f.t >= 1 && f.change === 'cut'));
});
