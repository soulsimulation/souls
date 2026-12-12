import test from 'node:test';
import assert from 'node:assert/strict';
import * as THREE from 'three';
import { WorldBroadcast } from '../src/WorldBroadcast.ts';
import { WorldRenderedVisibility } from '../src/WorldRenderedVisibility.ts';
import { EMPTY, EMPTY_GRID, emptyWhy, EmptyWatch, FramePace, PACE } from '../src/broadcast-empty.ts';
import { MIN_CUT } from '../src/WorldDirector.ts';
import type { Entity } from '../../../mars/viewer/engine/world/types.ts';
import type { SampledEntity } from '../../../mars/viewer/engine/take/replay.ts';
import { fakeStage, loaded } from './broadcast-stage-fake.ts';

// #7924: Broadcast never holds a shot with nothing to see: a Soul behind a wall, a stair filling the frame near the lens.
// The stand-in planner (broadcast-stage-fake.ts) films a Soul at the origin from (6, 2, 6), looking at (0, 1, 0).
const scene = { bounds: [-22, -22, 22, 22] as [number, number, number, number], levels: [], surfaces: [], obstacles: [], links: [] };
const frame: Record<string, SampledEntity> = { a: { p: [0, 0, 0], yaw: Math.PI / 4, pitch: 0, roll: 0, activity: 'presenting', state: {} } };
const records = { a: { kind: 'human' } } as Record<string, Entity>;
const eden = () => ({ soulEntity: () => null, eden: true, daylight: .8 });
const material = new THREE.MeshBasicMaterial();
const EYE = new THREE.Vector3(6, 2, 6), LOOK = new THREE.Vector3(0, 1, 0);

/** A box `w` wide, `h` tall and `d` deep, its near face `at` metres from the eye along the line to the look point, square to
 *  that line, standing from `y0`. */
function slab(at: number, w: number, y0: number, h: number, d: number): THREE.Mesh {
  const forward = LOOK.clone().sub(EYE).setY(0).normalize(), c = EYE.clone().addScaledVector(forward, at + d / 2);
  const m = new THREE.Mesh(new THREE.BoxGeometry(w, h, d), material);
  m.position.set(c.x, y0 + h / 2, c.z); m.rotation.y = Math.atan2(forward.x, forward.z); m.updateMatrixWorld(true);
  return m;
}
/** A wall 3.5 m from the lens, between it and the Soul, that hides the Soul whole. */
const wall = () => { const g = new THREE.Group(); g.add(slab(3.5, 4, 0, 3.5, .3)); g.updateMatrixWorld(true); return g; };
/** A staircase's side, 1.5 m from the lens, filling the lower part of the frame up to just under the Soul's head (as
 *  the issue's still: the stair fills two thirds of the frame and the Soul is still in sight above it). */
const stair = () => { const g = new THREE.Group(); for (let k = 0; k < 3; k++) g.add(slab(1.5 + k * .2, 3, 0, 1.87 - k * .01, .2)); g.updateMatrixWorld(true); return g; };

/** Films the Soul with these drawn surfaces for up to `seconds`; when the shot of the Soul was left (the director's choice
 *  changed), the reasons the shot was measured with, and the seconds it was on screen. */
async function film(roots: THREE.Object3D[], seconds = 12, fps = 60) {
  const g = globalThis as unknown as { __soulsBroadcastEmpty?: { why: string }[] };
  g.__soulsBroadcastEmpty = [];
  const camera = new WorldBroadcast(fakeStage()); camera.hints = eden;
  await loaded();
  const inner = camera as unknown as { choice: { key: string; kind: string } | null };
  let on: number | null = null, left: number | null = null, key: string | null = null;
  for (let i = 0; i < seconds * fps && left === null; i++) {
    const t = i / fps, s = camera.sample(frame, records, scene, 100 + t * 20, .05, 16 / 9, t, 1 / fps, roots);
    assert.ok(s?.pose, `${t} s: a view`);
    if (on === null && 'planned' in s!) { on = t; key = inner.choice!.key; }
    else if (on !== null && inner.choice?.key !== key) left = t;
  }
  return { on, left, why: new Set(g.__soulsBroadcastEmpty.map((x) => x.why).filter(Boolean)) };
}

test('#7924: a shot of a Soul behind a wall is left within a few seconds, before MIN_CUT', async () => {
  const r = await film([wall()]);
  assert.ok(r.on !== null, 'the planner filmed the Soul');
  assert.ok(r.left !== null, 'the shot was left');
  assert.ok(r.left! - r.on! >= EMPTY.hold && r.left! - r.on! < EMPTY.hold + 1 && r.left! - r.on! < MIN_CUT, `left ${(r.left! - r.on!).toFixed(2)} s after it began`);
  assert.deepEqual([...r.why], ['hidden']);
});

test('#7924: a shot whose frame is mostly a staircase near the lens is left within a few seconds', async () => {
  const r = await film([stair()]);
  assert.ok(r.on !== null && r.left !== null, 'filmed, then left');
  assert.ok(r.left! - r.on! < EMPTY.hold + 1, `left ${(r.left! - r.on!).toFixed(2)} s after it began`);
  assert.deepEqual([...r.why], ['near'], 'the Soul is in sight above the stair: it is the near surface that empties the frame');
});

test('#7924: with nothing in the way, or only far behind the Soul, the shot is held', async () => {
  const back = new THREE.Group(); back.add(slab(10, 30, 0, 8, .3)); back.updateMatrixWorld(true);   // a wall 1.5 m behind the Soul
  for (const roots of [[], [back]]) {
    const r = await film(roots, 8);
    assert.ok(r.on !== null, 'the planner filmed the Soul');
    assert.equal(r.left, null, 'never left for nothing to see');
    assert.equal(r.why.size, 0);
  }
});

test('#7924: the rule on the drawn scene\'s depths', () => {
  const v = new WorldRenderedVisibility(), pose = { position: EYE.toArray(), target: LOOK.toArray(), fov: 45 };
  const depths = (o: THREE.Object3D) => { v.prepare([o]); return v.evaluate(() => v.depths(pose, 16 / 9, EMPTY_GRID, EMPTY.wall + 1)); };
  const look = EYE.distanceTo(LOOK);
  assert.equal(emptyWhy(depths(stair()), look, true), 'near');
  assert.equal(emptyWhy(depths(wall()), look, false), 'hidden');
  const facade = new THREE.Group(); facade.add(slab(6, 20, -2, 14, .3)); facade.updateMatrixWorld(true);
  assert.equal(emptyWhy(depths(facade), look, null), 'wall', 'a view of no Soul that is all facade');
  assert.equal(emptyWhy(depths(wall()), look, null), null, 'a wall with sky and ground round it is a view');
  const ground = new THREE.Mesh(new THREE.PlaneGeometry(200, 200), material); ground.rotation.x = -Math.PI / 2; ground.updateMatrixWorld(true);
  assert.equal(emptyWhy(depths(ground), look, true), null, 'a floor seen from above never fills the frame');
  assert.equal(emptyWhy(depths(ground), look, null), null);
  const w = new EmptyWatch();
  assert.equal(w.update(0, 'k', 'near'), false); assert.equal(w.update(1, 'k', null), false); assert.equal(w.update(1.5, 'k', 'near'), false);
  assert.equal(w.update(3.4, 'k', 'near'), false); assert.equal(w.update(3.5, 'k', 'near'), true, 'two seconds running');
  assert.equal(w.update(3.6, 'other', 'near'), false, 'another framing starts again');
});

test('#7924: the check runs only while the page keeps time (frame-time p95 over the last 2 s at most 33 ms)', async () => {
  const p = new FramePace();
  for (let i = 0; i <= 120; i++) assert.equal(p.frame(i / 60), true, '60 fps keeps time');
  let slowAt = NaN;
  for (let i = 1; i <= 60; i++) if (!p.frame(2 + i / 15) && Number.isNaN(slowAt)) slowAt = i / 15;
  assert.ok(slowAt > 0 && slowAt < 1, `15 fps closes the gate within a second (${slowAt})`);
  assert.ok(p.p95 > PACE.p95);
  let back = NaN;
  for (let i = 1; i <= 240; i++) if (p.frame(6 + i / 60) && Number.isNaN(back)) back = i / 60;
  assert.ok(back > 0 && back <= PACE.window + .05, `back to 60 fps: open again within the window (${back})`);
  // a Soul behind a wall on a page at 15 fps: never measured, never left; the gate's state is on the page
  const g = globalThis as unknown as { __soulsBroadcastEmptyGate?: { paced: boolean; p95Ms: number } };
  const r = await film([wall()], 8, 15);
  assert.ok(r.on !== null, 'the planner filmed the Soul');
  assert.equal(r.left, null, 'a slow page is not asked for the check');
  assert.equal(g.__soulsBroadcastEmptyGate?.paced, false);
  assert.ok(g.__soulsBroadcastEmptyGate!.p95Ms > 33);
});
