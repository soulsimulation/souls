// #6577: the establish beat that is a move round a story is filmed by the group tracker (broadcast-tracking.ts); with no
// clear move the stage gives its wide in the same frame, and no frame goes without a shot.
import test from 'node:test';
import assert from 'node:assert/strict';
import { WorldBroadcast, ROUND_WAIT, type RundownRecord, type StageLoader } from '../src/WorldBroadcast.ts';
import { Tracker } from '../src/broadcast-tracking.ts';
import { loaded } from './broadcast-stage-fake.ts';
import type { Entity } from '../../../mars/viewer/engine/world/types.ts';
import type { SampledEntity } from '../../../mars/viewer/engine/take/replay.ts';

type Entities = Record<string, { p: readonly number[] } | undefined>;
const establish = (move: string) => ({ kind: 'scene', lead: 'group:1', wide: true, scene: 'group:1', why: 'establish', scale: 'W', move, on: 'group' });

/** A stage that films `before` frames itself, then asks for a move round the story until refused; then the wide. */
function roundStage(before = 0) {
  const log = { refused: 0, begun: [] as number[], planned: 0 };
  class BroadcastStage {
    private away = true; private refusedKey: string | null = null; private beat: object | null = null;
    get filming() { return !this.away; }
    leave() { this.away = true; }
    stories() { return []; }
    begun(now: number) { log.begun.push(now); this.beat = { ...this.beat }; }
    refuse() { log.refused++; this.refusedKey = 'any'; this.beat = establish('pull-out'); }
    shot(choice: { focus: string; members: readonly string[] }, f: { entities: Entities }) {
      this.away = false;
      if (!this.refusedKey && before-- <= 0) { this.beat ??= establish('round'); return { round: this.beat, lead: choice.focus, souls: [...choice.members] }; }
      log.planned++;
      const p = f.entities[choice.focus]?.p ?? [0, 0, 0];
      return { pose: { eye: [p[0] + 9, p[1] + 4, p[2] + 9], look: [p[0], p[1] + 1, p[2]], fov: 45, cut: log.planned === 1, shot: 'still', reason: 'fake', high: false },
        beat: this.beat ?? { ...establish('pan'), why: 'medium', scale: 'M' }, lead: choice.focus, souls: [...choice.members], move: 'pull-out', scale: 'W' };
    }
  }
  return { log, loader: { load: async () => ({ BroadcastStage }) as never, retryMs: 0 } as StageLoader };
}

const scene = { bounds: [-22, -22, 22, 22] as [number, number, number, number], levels: [], surfaces: [], obstacles: [], links: [] };
const frame: Record<string, SampledEntity> = Object.fromEntries(['a', 'b', 'c', 'd'].map((id, i) => [id, { p: [i * 1.5, 0, i % 2], yaw: 0, pitch: 0, roll: 0, activity: 'dance', state: {} }]));
const records = Object.fromEntries(Object.keys(frame).map((id) => [id, { kind: 'human' }])) as Record<string, Entity>;

async function run(answer: Tracker['pose'], frames: number, before = 0) {
  const g = globalThis as unknown as { __soulsRundown?: RundownRecord[] };
  g.__soulsRundown = [];
  const was = Tracker.prototype.pose;
  Tracker.prototype.pose = answer;
  try {
    const { log, loader } = roundStage(before), c = new WorldBroadcast(loader, 7);
    await loaded();
    const shots = [];
    for (let i = 0; i < frames; i++) shots.push(c.sample(frame, records, scene, 100 + i / 3, .05, 16 / 9, 10 + i / 20, 1 / 20));
    return { log, shots, rundown: g.__soulsRundown };
  } finally { Tracker.prototype.pose = was; }
}

test('#6577 A2: with the tracker answering null, the establish is the planner\'s wide and no frame is dropped', async () => {
  const { log, shots } = await run(() => null, 40, 5);
  assert.ok(shots.every((s) => !!s?.pose), 'every frame has a shot');
  assert.equal(log.refused, 1, 'refused once, the frame it was asked');
  assert.equal(log.planned, 40, 'the planner filmed every frame, that one too');
});

test('#6577: while the first move is planned the view on screen holds, at most ROUND_WAIT s; then the wide', async () => {
  // (five frames by the planner, then the tracker never finds its move)
  let calls = 0;
  const { log, shots } = await run(function () { calls++; return 'pending'; }, Math.round(ROUND_WAIT * 20) + 15, 5);
  assert.ok(shots.every((s) => !!s?.pose), 'every frame has a shot');
  assert.equal(log.refused, 1);
  assert.equal(calls, ROUND_WAIT * 20 + 1, 'planned for ROUND_WAIT s, frame by frame');
  const held = shots.slice(5, 5 + ROUND_WAIT * 20);
  assert.ok(held.every((s) => s!.pose === shots[4]!.pose || JSON.stringify(s!.pose) === JSON.stringify(shots[4]!.pose)), 'the view on screen holds meanwhile');
});

test('#6577: a move round the story is recorded W with the tracker\'s move, and its beat runs from its first frame', async () => {
  let k = 0;
  const { log, shots, rundown } = await run(() => ({ pose: { position: [10 - k * .05, 4, 8], target: [2, 1.2, .5], fov: 45 }, type: 'orbit', cut: k++ === 0 }), 30);
  assert.ok(shots.every((s) => !!s?.pose));
  assert.equal(log.refused, 0);
  assert.equal(log.begun.length, 1, 'its first frame told once');
  const r = rundown!.filter((x) => x.move === 'orbit');
  assert.equal(r.length, 1, 'one record: the tracker is not set back once its move has begun');
  assert.equal(r[0].scale, 'W');
  assert.ok(r[0].souls.length >= 2 && r[0].cut, 'the Souls it is round, on a cut');
  const high = await run(() => ({ pose: { position: [10, 30, 8], target: [2, 1.2, .5], fov: 45 }, type: 'crane-up', cut: false }), 60);
  assert.equal(high.rundown!.find((x) => x.move === 'crane-up')?.scale, 'A', 'an eye 25 m or more above the group');
});

test('#6577: a move that stops mid-beat holds its last frame until a cut is allowed, then the wide', async () => {
  let k = 0;
  const { log, shots, rundown } = await run(() => (k++ < 20 ? { pose: { position: [10 - k * .05, 4, 8], target: [2, 1.2, .5], fov: 45 }, type: 'dolly', cut: k === 1 } : null), 200, 5);
  assert.ok(shots.every((s) => !!s?.pose));
  assert.equal(log.refused, 1);
  const cuts = rundown!.filter((x) => x.cut).map((x) => x.t0);
  // (frames are 1/20 s of Broadcast's clock; five by the planner, then the move from frame 5, stopped at frame 25)
  const wide = shots.findIndex((s, i) => i > 5 && !!s && 'planned' in s);
  assert.ok(wide >= 5 + 6 * 20, `the wide came ${(wide - 5) / 20} s after the cut into the move`);
  assert.ok(shots.slice(25, wide).every((s) => JSON.stringify(s!.pose) === JSON.stringify(shots[24]!.pose)), 'the last frame of the move held');
  assert.ok(cuts.length >= 2);
});

test('#6506 A5: a move round that has begun and plans its next one (after the tracker\'s retry) holds its last frame until a cut is allowed, then the wide', async () => {
  // (the take: the move cut in, failed 0.7 s later, held; 3 s on the tracker planned again and was handed to the planner
  // at once, a cut 3.8 s after the first)
  let k = 0;
  const { log, shots } = await run(() => (k++ < 15 ? { pose: { position: [10 - k * .05, 4, 8], target: [2, 1.2, .5], fov: 45 }, type: 'dolly', cut: k === 1 } : k < 75 ? null : 'pending'), 200, 5);
  assert.ok(shots.every((s) => !!s?.pose));
  assert.equal(log.refused, 1);
  const wide = shots.findIndex((s, i) => i > 5 && !!s && 'planned' in s);
  assert.ok(wide >= 5 + 6 * 20, `the wide came ${(wide - 5) / 20} s after the cut into the move`);
  assert.ok(shots.slice(20, wide).every((s) => JSON.stringify(s!.pose) === JSON.stringify(shots[19]!.pose)), 'the last frame of the move held');
});
