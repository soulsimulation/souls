// Real vendored producer → JSON transport → the helpers used by LiveWorld.
// No synthetic take shapes and no mutation of producer state by rendering.
// The producer's output (the old engine's chunks, poses and scenes) is recorded once in fixtures/world-take-boundary.json
// (#6404; its `source` says what was asked of the engine).
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { sampleTake, replayFinalState } from '../../../mars/viewer/engine/take/replay.ts';
import { floaterBodiesOfTake } from '../../../mars/viewer/engine/bodies/index.ts';
import { validChunks, chunkAt, parseSceneInfo, WorldGeometry } from '../src/WorldGeometry.ts';

type Recorded = { chunks: unknown[]; residentPose: number[]; scene: unknown };
const recorded = JSON.parse(readFileSync(new URL('./fixtures/world-take-boundary.json', import.meta.url), 'utf8')) as { worlds: Record<string, Recorded>; lifetime: { chunks: unknown[]; residentAfter: unknown } };

for (const name of ['Mars', 'Eden', 'Little Martians'] as const) {
  test(`${name}: actual chunks survive wire decoding, fractional sampling and geometry construction`, async () => {
    const producer = recorded.worlds[name], sourceHash = JSON.stringify(producer);
    const raw = JSON.parse(JSON.stringify(producer.chunks));
    const wireBefore = JSON.stringify(raw);
    const chunks = validChunks(raw);
    assert.equal(chunks.length, 2);
    assert.deepEqual(chunks.map(x => [x.fromTick, x.toTick]), [[0, 20], [20, 40]]);
    const picked = chunkAt(chunks, 25.5)!;
    assert.equal(picked.exact, true);
    assert.equal(picked.chunk.take.startTick, 20);
    assert.equal(picked.chunk.take.schema, 'mars-take/4');
    assert.equal(picked.chunk.take.dt, 0.05);
    const take = picked.chunk.take;
    const frame = sampleTake(take, (25.5 - take.startTick) * take.dt);
    assert.equal(frame.tick, 5.5, 'sample ticks are relative; envelope ticks are absolute');
    assert.ok(frame.entities.resident);
    assert.ok(frame.entities.resident.p.every(Number.isFinite));
    const expected = producer.residentPose;
    assert.ok(frame.entities.resident.p.every((v, i) => Math.abs(v - expected[i]) <= 0.0005));
    const info = parseSceneInfo(JSON.parse(JSON.stringify(producer.scene)));
    assert.ok(info.scene);
    if (name === 'Eden') assert.equal(info.ground, 'grass');
    const bodies = floaterBodiesOfTake(take);
    assert.equal(bodies.size, name === 'Little Martians' ? 1 : 0);
    const geometry = new WorldGeometry(info.scene, info.ground);
    try {
      const first = sampleTake(take, 5.5 * take.dt);
      sampleTake(take, 18 * take.dt);
      sampleTake(take, 0);
      assert.deepEqual(sampleTake(take, 5.5 * take.dt), first, 'seek/pause/order cannot change the sampled pose');
      replayFinalState(take); // verifies the recorded physical final hash
    } finally { geometry.dispose(); }
    assert.equal(JSON.stringify(raw), wireBefore);
    assert.equal(JSON.stringify(producer), sourceHash, 'sampling/drawing does not reserve/move/replan canonical actors');
  });
}

test('actual actor removal remains visible before its recorded lifetime boundary, then disappears', async () => {
  // recorded: Eden, the resident removed after 25 steps, 15 more steps
  const chunks = validChunks(JSON.parse(JSON.stringify(recorded.lifetime.chunks)));
  const take = chunks[1].take;
  assert.ok(take.entities0?.resident, 'removed entity record must remain for historical drawing');
  assert.ok(sampleTake(take, 4 * take.dt).entities.resident);
  assert.equal(sampleTake(take, 7 * take.dt).entities.resident, undefined);
  assert.ok(sampleTake(take, 4 * take.dt).entities.resident, 'rewinding restores the historical sample only');
  assert.equal(recorded.lifetime.residentAfter, null, 'the producer no longer has the resident');
});
