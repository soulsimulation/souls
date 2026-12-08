// #6505: Broadcast's rundown (window.__soulsRundown): one record per framing, contiguous, each with a scale and a move.
import test from 'node:test';
import assert from 'node:assert/strict';
import { Rundown, shotScale, WorldBroadcast, type Framing, type RundownRecord } from '../src/WorldBroadcast.ts';
import { fakeStage, loaded } from './broadcast-stage-fake.ts';
import type { Entity } from '../../../mars/viewer/engine/world/types.ts';
import type { SampledEntity } from '../../../mars/viewer/engine/take/replay.ts';
import type { CameraPose } from '../../../mars/viewer/engine/camera/shots.ts';

const pose = (x: number, y: number, z: number): CameraPose => ({ position: [x, y, z], target: [0, 1, 0], fov: 45 });
const body = { p: [0, 0, 0], height: 1.75 };

test('scale is measured from the subject\'s share of the frame height: A from 25 m up or for a view', () => {
  assert.equal(shotScale(pose(0, 30, 10), 16 / 9, body), 'A');
  assert.equal(shotScale(pose(10, 2, 10), 16 / 9, null), 'A');
  assert.equal(shotScale(pose(30, 2, 30), 16 / 9, body), 'W');
  assert.equal(shotScale(pose(3, 1.5, 3), 16 / 9, body), 'M');
  assert.equal(shotScale(pose(1.2, 1.2, 1.2), 16 / 9, body), 'C');
});

test('a framing extends its record until its identity changes or its path cuts; records join end to start', () => {
  const list: RundownRecord[] = [], r = new Rundown(list), scales: string[] = [];
  const f = (id: string, path: Framing['path'], cut = false): Framing => ({ path, id, cut, key: id, why: '', souls: path === 'view' ? [] : ['b1'], move: path === 'view' ? 'orbit' : 'still' });
  const scale = (_: CameraPose, soul: string | null) => { scales.push(soul ?? '-'); return soul ? 'M' as const : 'A' as const; };
  r.note(f('v', 'view'), pose(0, 30, 0), 0, scale);
  r.note(f('v', 'view'), pose(0, 30, 1), 3, scale);       // scale measured 2 s in
  r.note(f('k', 'planner'), pose(5, 2, 5), 4, scale);       // from a view to the planner: a cut
  r.note(f('k', 'planner', true), pose(6, 2, 5), 5, scale); // the planner's own cut: a new record, the open one measured as it closes
  r.note(f('k', 'planner'), pose(6, 2, 6), 6, scale);
  r.note(f('k', 'ride'), pose(6, 2, 6), 9, scale);        // another path: a cut
  assert.deepEqual(list.map(x => [x.t0, x.t1, x.cut, x.scale, x.move]), [[0, 4, true, 'A', 'orbit'], [4, 5, true, 'M', 'still'], [5, 9, true, 'M', 'still'], [9, 9, true, null, 'still']]);
  assert.deepEqual(list[0].eye1, [0, 30, 1]);
  assert.deepEqual(scales, ['-', 'b1', 'b1']);
});

test('Broadcast keeps a rundown while it films, without changing what it films', async () => {
  const scene = { bounds: [-22, -22, 22, 22] as [number, number, number, number], levels: [], surfaces: [], obstacles: [], links: [] };
  const frame: Record<string, SampledEntity> = {
    a: { p: [0, 0, 0], yaw: 0, pitch: 0, roll: 0, activity: 'presenting', state: {} },
    b: { p: [3, 0, 0], yaw: Math.PI, pitch: 0, roll: 0, activity: 'listen', state: {} },
  };
  const records = { a: { kind: 'human' }, b: { kind: 'human' } } as Record<string, Entity>;
  const g = globalThis as unknown as { __soulsRundown?: RundownRecord[] };
  const run = async () => { g.__soulsRundown = []; const c = new WorldBroadcast(fakeStage()), out = []; await loaded();
    for (let i = 0; i < 60; i++) out.push(c.sample(frame, records, scene, 100 + i / 3, .05, 16 / 9, i / 20, 1 / 60)?.pose); return out; };
  const first = await run(), list = g.__soulsRundown!;
  assert.ok(list.length >= 1);
  for (let i = 1; i < list.length; i++) assert.equal(list[i].t0, list[i - 1].t1, 'no gap, no overlap');
  for (const r of list) { assert.ok(r.move); assert.ok(r.souls.length && r.key); }
  assert.deepEqual(await run(), first, 'the same frames give the same shots');
});
