import assert from 'node:assert/strict';
import { test } from 'node:test';
import { WorldBroadcast, openGroundScene } from './WorldBroadcast.ts';

type Cut = { key: string; label: string };
const cutLog = () => ((globalThis as unknown as { __soulsBroadcastCuts?: Cut[] }).__soulsBroadcastCuts ??= []);
// five people in three places, two of them walking: the same frames for every run
const ids = ['v2_a_1', 'v2_a_2', 'v2_a_3', 'v2_a_4', 'v2_a_5'];
const records = Object.fromEntries(ids.map(id => [id, { id, kind: 'human' }])) as never;
const frameAt = (t: number) => Object.fromEntries(ids.map((id, i) => [id, { p: [i < 2 ? 0 + i : i < 4 ? 30 + i : -30 + Math.sin(t / 7) * 5, 0, i * 3 + (i === 4 ? t * 0.3 : 0)], yaw: 0, activity: i === 1 ? 'sit' : undefined }])) as never;

/** The cuts a Broadcast makes over two minutes of the same frames (its planner's part never loads: the director alone). */
function cuts(seed: number): string[] {
  cutLog().length = 0;
  const b = new WorldBroadcast({ load: () => new Promise(() => {}) }, seed), scene = openGroundScene([-60, -60, 60, 60]);
  for (let i = 0; i < 120 * 10; i++) { const t = i / 10; b.sample(frameAt(t), records, scene, 1000 + i * 2, 0.05, 16 / 9, 5000 + t, 0.1); }
  return cutLog().map(c => c.key);
}

test('#6515: Broadcast built twice with the same seed and fed the same frames makes the same cuts', () => {
  const a = cuts(4242), b = cuts(4242);
  assert.ok(a.length > 3, `Broadcast cut more than three times (${a.length})`);
  assert.deepEqual(b, a);
  assert.notDeepEqual(cuts(1), a, 'the seed is what decides: another seed cuts otherwise');
});
