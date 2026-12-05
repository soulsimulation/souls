import { test } from 'node:test';
import { strict as assert } from 'node:assert';
import { evidenceLine, publicPose } from './observe.mjs';
test('public stream u64 times survive recording without rounding or stopping observation', () => {
  const tick = 18_446_744_073_709_551_614n;
  const row = JSON.parse(evidenceLine({ type: 'public-stream', at: 1234, played: tick, nodes: [{ at: tick - 1n }] }));
  assert.equal(row.played, '18446744073709551614');
  assert.equal(row.nodes[0].at, '18446744073709551613');
  assert.equal(row.at, 1234);
});
test('observer records placement evidence without repeating terrain, definitions or component payloads', () => {
  const pose = { id: 'ground', parent: 'place', slot: null, pos: [0, 0, 0], rot: [1, 0, 0, 0], at: 10 };
  const row = publicPose({ ...pose, tiles: new Uint8Array(1024), defBodies: ['large'], components: { unrelated: 'large' } });
  assert.deepEqual(row, pose);
  assert.ok(evidenceLine(row).length < 200);
});
