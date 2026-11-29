// E205 (#5427): a body the world carries up a frame's ladder is drawn climbing it, from the floor's own ladder row
// (field 21) and the body's own motion samples on that row's line; a body off the line is never drawn climbing.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { recordedTakeChunkSchema } from '@souls/protocol';
import { sampleTake } from '../../../../mars/viewer/engine/take/replay.ts';
import type { Take } from '../../../../mars/viewer/engine/take/types.ts';
import { frameCtx, framePose } from '../../../../mars/viewer/app/engine-view/frame-gait.ts';
import { wayRows } from './source/source.ts';
import { chunkOf, ladderAt, ladderOn, laddersOf, TICK_US, TURN_RATE, type Body, type WorldSample } from './takes.ts';

const FROM = 2000;
const t0 = FROM * TICK_US;
const frame = { rulesVersion: 'test/1', datetime: null };
/** A frame's floor at (10 m, 0, 5 m) turned a quarter about +y, holding its front face's ladder as the import writes it
 *  (`way_rows`: the foot twice, then the face): foot 368 mm out from the frame's middle, face at 38 mm, up to 1.8 m. */
const floor = {
  id: 'floor-1',
  ways: wayRows([[['link', 7], 'eden:ladder', ['floor-2', 0], 900, 0, 1800, [[0, 368], [0, 368], [0, 38]]], ['bad']], (id) => (id as unknown[]).join('.')),
};
const q = [Math.cos(Math.PI / 4), 0, Math.sin(Math.PI / 4), 0]; // a quarter turn about +y: +z goes to +x
const ladders = laddersOf([floor], () => ({ p: [10_000_000, 0, 5_000_000], q }));
/** The foot (x, z) and face, mm, world. */
const foot = ladders[0]?.foot, face = ladders[0]?.face;

/** A climb as the world carries it: a sample every 0.2 s, up at the foot at 0.4 m/s to the deck 2.01 m up (0.21 m over
 *  the ladder's top), then across past the face; `down` the same backwards. */
function climber(entity: string, down = false, off = 0): Body {
  const pts: [number, number, number][] = [];
  for (let y = 0; y <= 2010; y += 80) pts.push([foot[0] + off, Math.min(y, 2010), foot[1]]);
  for (let a = 80; a <= 600; a += 80) { const k = a / 330; pts.push([foot[0] + (face[0] - foot[0]) * k + off, 2010, foot[1] + (face[1] - foot[1]) * k]); }
  if (down) pts.reverse();
  const samples: WorldSample[] = pts.map((p, i) => ({ at: t0 - 1_000_000 + i * 200_000, p }));
  return { entity, soul: `soul-${entity}`, name: entity, heading: 0, samples };
}

test('the floor\'s ladder row is read and placed in the world', () => {
  assert.equal(floor.ways?.length, 1, 'a row in any other shape says nothing');
  assert.deepEqual(floor.ways![0], { link: 'link.7', kind: 'eden:ladder', width: 900, y0: 0, y1: 1800, points: [[0, 368], [0, 368], [0, 38]] });
  assert.equal(ladders.length, 1);
  assert.ok(Math.abs(foot[0] - 10_368) < 1e-6 && Math.abs(foot[1] - 5_000) < 1e-6, `foot ${foot}`);
  assert.ok(Math.abs(face[0] - 10_038) < 1e-6 && Math.abs(face[1] - 5_000) < 1e-6, `face ${face}`);
  // E205.3: a stair keeps its stair gait: its row is no ladder
  const stair = { id: 's', ways: wayRows([[['link', 8], 'eden:stairs', ['f', 1], 900, 0, 2010, [[-1250, 0], [1250, 0]]]], (id) => String(id)) };
  assert.deepEqual(laddersOf([stair], () => ({ p: [0, 0, 0], q: [1, 0, 0, 0] })), []);
});

test('E205.1: the link a body is on and how far along it, from its place on the row\'s line', () => {
  assert.deepEqual(ladderAt(ladders, [foot[0], 0, foot[1]]), { link: 'link.7', along: 0 });
  assert.deepEqual(ladderAt(ladders, [foot[0], 900, foot[1]]), { link: 'link.7', along: Math.round(900 / 2130 * 1e6) });
  assert.deepEqual(ladderAt(ladders, [face[0], 1800, face[1]]), { link: 'link.7', along: 1_000_000 });
  assert.equal(ladderAt(ladders, [foot[0] + 100, 900, foot[1]]), null, '0.1 m off the line is on no link');
});

test('E205.2: a body going up a ladder is drawn climbing up, on its rungs, facing the frame; coming down, climbing down', () => {
  for (const [who, down] of [['up', false], ['down', true]] as const) {
    const b = climber(who, down), take = chunkOf([b], FROM, frame, 40, [], ladders).take as unknown as Take;
    assert.ok(recordedTakeChunkSchema.safeParse({ fromTick: FROM, toTick: FROM + 40, take }).success);
    const seen = new Set<string>();
    for (let k = 0; k <= 40; k++) {
      const e = sampleTake(take, k * take.dt).entities[who];
      const y = e.p[1];
      if (y > 0.05 && Math.hypot(e.p[0] - foot[0] / 1000, e.p[2] - foot[1] / 1000) < 0.01) {
        assert.equal(e.activity, down ? 'climb-down' : 'climb-up', `${who} tick ${k} at ${y} m`);
        const on = e.state.on as string;
        assert.match(on, /^ladder:link\.7\|/);
        const ctx = frameCtx(on, e.activity!, () => undefined, []);
        assert.ok(ctx?.kind === 'ladder');
        const pose = framePose(ctx, e.p, e.yaw);
        // facing the frame: from the foot toward the face (-x here)
        assert.ok(Math.abs(Math.cos(pose.facing!) + 1) < 1e-6, `facing ${pose.facing}`);
        for (const f of pose.feet!) {
          assert.ok(f.p[1] >= -1e-6 && f.p[1] <= 2.011, `a foot between the ground and the deck: ${f.p[1]}`);
          // on the frame's face plane side of the climber, between the foot and the face
          assert.ok(f.p[0] < foot[0] / 1000 && f.p[0] > face[0] / 1000 - 0.01, `a foot at x ${f.p[0]}`);
        }
        for (const h of pose.hands) assert.ok(h && h[1] > y, 'hands above the body point');
        seen.add(e.activity!);
      }
    }
    assert.equal(seen.size, 1, `${who}: drawn on the rungs`);
  }
});

test('a body whose place is off the ladder\'s line is not drawn climbing: the drawing follows the world', () => {
  const b = climber('off', false, 100), take = chunkOf([b], FROM, frame, 40, [], ladders).take as unknown as Take;
  for (let k = 0; k <= 40; k++) {
    const e = sampleTake(take, k * take.dt).entities.off;
    assert.ok(!e.activity?.startsWith('climb'), `tick ${k}: ${e.activity}`);
    assert.equal(e.state.on ?? null, null);
  }
});

test('at the top the climb hands over to the clip over the step across, not in one picture', () => {
  const on = ladderOn('link.7', { axis: [foot[0] / 1000, foot[1] / 1000], hold: [face[0] / 1000, face[1] / 1000], ground: 0, top: 2.01, exit: [face[0] / 1000, face[1] / 1000] });
  const ctx = frameCtx(on, 'climb-up', () => undefined, [])!;
  let prev = 1;
  for (let i = 0; i <= 10; i++) {
    const x = (foot[0] + (face[0] - foot[0]) * i / 10) / 1000, pose = framePose(ctx, [x, 2.01, foot[1] / 1000], 0);
    assert.ok(pose.feet && pose.hands[0] && pose.hands[1], `step ${i}: feet and hands kept while they blend out`);
    assert.ok(pose.weight <= prev + 1e-9 && prev - pose.weight <= 0.25, `step ${i}: weight ${prev} -> ${pose.weight}`);
    prev = pose.weight;
  }
  assert.ok(prev < 1e-9, 'the clip alone at the face');
});

// The drawing turns no faster than a standing body turns to the world's facing (takes.ts turnFrom: its ease peaks at
// 1.5 times TURN_RATE).
test('stepping onto the rungs and off them turns the drawing over several pictures, never in one', () => {
  for (const down of [false, true]) {
    const b = climber(down ? 'downward' : 'upward', down);
    // walking away from the foot once down (away from the frame: +x here), or up to the foot from there
    const away = Array.from({ length: 10 }, (_, i) => [foot[0] + 200 * (i + 1), 0, foot[1]] as [number, number, number]);
    const last = b.samples[b.samples.length - 1].at, first = b.samples[0].at;
    b.samples = down ? [...b.samples, ...away.map((p, i) => ({ at: last + (i + 1) * 200_000, p }))]
      : [...away.reverse().map((p, i) => ({ at: first - (10 - i) * 200_000, p })), ...b.samples];
    const from = Math.floor(b.samples[0].at / TICK_US), ticks = Math.ceil((b.samples[b.samples.length - 1].at - b.samples[0].at) / TICK_US) + 20;
    const take = chunkOf([b], from, frame, ticks, [], ladders).take as unknown as Take;
    let prev: number | null = null, onRungs = 0;
    for (let k = 0; k <= ticks; k++) {
      const e = sampleTake(take, k * take.dt).entities[b.entity];
      if (e.activity?.startsWith('climb')) onRungs++;
      if (prev !== null) assert.ok(Math.abs(Math.atan2(Math.sin(e.yaw - prev), Math.cos(e.yaw - prev))) <= 1.5 * TURN_RATE * 0.05 + 1e-3, `${b.entity} tick ${k}: ${prev} -> ${e.yaw}`);
      prev = e.yaw;
    }
    assert.ok(onRungs > 10, `${b.entity} drawn climbing`);
  }
});

test('a body walking past a ladder\'s foot, or standing at it, is not drawn climbing', () => {
  const samples: WorldSample[] = Array.from({ length: 11 }, (_, i) => ({ at: t0 + i * 200_000, p: [foot[0], 0, foot[1] - 1000 + i * 200] as [number, number, number] }));
  const take = chunkOf([{ entity: 'past', soul: 's', name: 'p', heading: 0, samples }], FROM, frame, 40, [], ladders).take as unknown as Take;
  for (let k = 0; k <= 40; k++) assert.ok(!sampleTake(take, k * take.dt).entities.past.activity?.startsWith('climb'));
});
