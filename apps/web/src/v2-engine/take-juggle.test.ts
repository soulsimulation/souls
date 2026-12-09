// #5064: a `juggle` move at the set a body holds is drawn on the new engine as the old renderer drew juggling: one
// `juggleV1` record on the body from the move's start until its hands are down, the balls (recorded-games.ts) and both
// hands (take-replay.ts) worked out from that record and the clock alone.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { sampleTake } from '../../../../mars/viewer/engine/take/replay.ts';
import type { Take } from '../../../../mars/viewer/engine/take/types.ts';
import { juggledHands, recordedJuggles } from '../../../../mars/viewer/app/engine-view/recorded-games.ts';
import { juggleTimes, type JuggleV1 } from '../../../../mars/viewer/engine/items/juggle-pattern.ts';
import { cut, gestureFrom, juggleAt, juggleFrom, type Gesture } from './take-gestures.ts';
import { chunkOf, TICKS, TICK_US, type Body } from './takes.ts';

const FROM = 2000, t0 = FROM * TICK_US;
const frame = { rulesVersion: 'test/1', datetime: '2026-06-01T12:00:00.000Z' };
/** The world's record of a 20 s juggle (a repeated move: one record planned to the step's latest end), 1 s in. */
const move = { name: 'souls:juggle', body: 'n1', target: 'set1', run: 'r1', start: t0 + 1_000_000, ends: [t0 + 1_300_000, t0 + 21_600_000], limbs: ['souls:hand-left'] };
const body = (gestures: Gesture[]): Body => ({ entity: 'v2_j_1', node: 'n1', soul: 'soul-j', name: 'Jo', heading: 0, samples: [{ at: t0 - 1_000_000, p: [5_000, 0, 5_000] }],
  held: [{ at: t0 - 1_000_000, prop: 'boule' }], gestures });
/** The take chunk that holds world tick `tick` (a page that seeks there makes this one chunk only). */
const chunkAt = (b: Body, tick: number) => chunkOf([b], Math.floor(tick / TICKS) * TICKS, frame).take as unknown as Take;
const stateAt = (b: Body, tick: number) => { const take = chunkAt(b, tick); return sampleTake(take, (tick - take.startTick) * take.dt).entities.v2_j_1; };

test('juggleFrom: a juggle move at the held set is a juggle in the other hand; any other move is not', () => {
  const g = juggleFrom(move)!;
  assert.deepEqual(g.juggle, { item: 'set1', hand: 'right', until: move.ends[1] }, 'the move claims the free (left) hand: the set is in the right');
  assert.equal(g.activity, null, 'no pose of its own: the arms follow the pattern');
  assert.equal(g.start, move.start);
  assert.deepEqual(gestureFrom(move), g, 'gestureFrom hands a juggle move to juggleFrom');
  assert.equal(juggleFrom({ ...move, name: 'souls:wave' }), null);
  assert.equal(juggleFrom({ ...move, target: null }), null, 'nothing held, nothing juggled');
});

test('the take: juggleV1 from the move start until the hands are down, the set not drawn in the hand while the balls fly', () => {
  const b = body([gestureFrom(move)!]);
  const startTick = Math.round(move.start / TICK_US), endTick = Math.round(move.ends[1] / TICK_US);
  assert.equal(stateAt(b, startTick - 1).state.juggleV1 ?? null, null, 'none before the start');
  const s = stateAt(b, startTick).state.juggleV1 as JuggleV1;
  assert.equal(s.item, 'set1'); assert.equal(s.hand, 'right'); assert.equal(s.startTick, startTick);
  assert.ok(s.throws >= 54, `throws for 20 s: ${s.throws}`);
  const down = s.startTick + juggleTimes(s).end;
  assert.ok(down <= endTick, `the pattern ends (${down}) within the world's move (${endTick})`);
  for (const tick of [startTick + 40, startTick + 200, down - 1]) assert.deepEqual(stateAt(b, tick).state.juggleV1, s, `one record, unchanged, at ${tick}`);
  assert.equal(stateAt(b, down).state.juggleV1 ?? null, null, 'none once the hands are down');
  assert.equal(stateAt(b, startTick + 100).state.prop ?? null, null, 'balls in the air: the set is not also in the hand');
  assert.equal(stateAt(b, startTick + 2).state.prop, 'boule', 'held whole while the hands come up');
  assert.equal(stateAt(b, down + 5).state.prop, 'boule', 'held again after');
  const balls = recordedJuggles({ v2_j_1: stateAt(b, startTick + 100) }, startTick + 100);
  assert.equal(balls.balls.length, 3); assert.deepEqual([...balls.sets], ['set1']);
});

test('a run cut early draws nothing past the world\'s end: a put-down or a walk right after has no juggle, the set where the world has it', () => {
  const cutAt = move.start + 5_000_000, cutTick = Math.round(cutAt / TICK_US), startTick = Math.round(move.start / TICK_US);
  // the world ends the run at cutAt and puts the set down at once: the hand is empty from the next tick
  const g = gestureFrom(move)!, b = body([g]);
  b.held!.push({ at: cutAt + TICK_US, prop: null });
  cut(b.gestures!, cutAt, 'r1');
  const before = stateAt(b, cutTick - 1).state.juggleV1 as JuggleV1;
  assert.ok(before && before.startTick === startTick, 'drawn up to the world\'s end');
  assert.deepEqual(before, juggleAt([gestureFrom(move)!], cutAt - TICK_US), 'a cut never changes the record it draws before the cut');
  for (const tick of [cutTick, cutTick + 1, cutTick + 10, cutTick + 40]) {
    const e = stateAt(b, tick);
    assert.equal(e.state.juggleV1 ?? null, null, `no juggle at ${tick}, ${tick - cutTick} ticks after the world's end`);
    assert.equal(juggledHands(e.state, tick, e.p, e.yaw), null, 'the hands are not taken over');
    assert.equal(recordedJuggles({ v2_j_1: e }, tick).balls.length, 0, 'no ball in the air');
  }
  assert.equal(stateAt(b, cutTick + 1).state.prop ?? null, null, 'put down: not drawn in the hand');
  // the run ends and the body walks off at once
  const w = body([gestureFrom(move)!]);
  w.samples.push({ at: cutAt, p: [5_000, 0, 5_000] }, { at: cutAt + 1_000_000, p: [6_000, 0, 5_000] });
  cut(w.gestures!, cutAt, 'r1');
  for (const tick of [cutTick, cutTick + 5, cutTick + 15]) assert.equal(stateAt(w, tick).state.juggleV1 ?? null, null, `walking at ${tick}: no juggle`);
  assert.equal(stateAt(w, cutTick + 5).state.prop, 'boule', 'still held, drawn in the hand as the world has it');
  // a cut before the first throw: nothing from the cut on
  const early = body([gestureFrom(move)!]); cut(early.gestures!, move.start + 300_000, 'r1');
  assert.ok(juggleAt(early.gestures, move.start + 250_000));
  assert.equal(juggleAt(early.gestures, move.start + 300_000), null);
});

test('a later record of the same run (written again for late viewers) continues the juggle', () => {
  const again = { ...move, start: move.start + 15_000_000, ends: [move.start + 15_300_000, move.ends[1]] };
  const both = [gestureFrom(move)!, gestureFrom(again)!];
  assert.deepEqual(juggleAt(both, again.start + 1_000_000), juggleAt([gestureFrom(move)!], again.start + 1_000_000));
  assert.equal(juggleAt([gestureFrom(again)!], again.start + 1_000_000)?.startTick, Math.round(again.start / TICK_US), 'a viewer who saw only the later record juggles from it');
});

test('balls and both hands at three ticks: a seek draws what playing through draws', () => {
  const b = body([gestureFrom(move)!]), startTick = Math.round(move.start / TICK_US);
  const draw = (e: ReturnType<typeof stateAt>, tick: number) => ({ balls: recordedJuggles({ v2_j_1: e }, tick).balls, hands: juggledHands(e.state, tick, e.p, e.yaw) });
  // playing through: every chunk in turn, every tick of each
  const played = new Map<number, ReturnType<typeof draw>>();
  for (let from = Math.floor(startTick / TICKS) * TICKS; from < startTick + 260; from += TICKS) {
    const take = chunkOf([b], from, frame).take as unknown as Take;
    for (let k = 0; k < TICKS; k++) played.set(from + k, draw(sampleTake(take, k * take.dt).entities.v2_j_1, from + k));
  }
  for (const tick of [startTick + 17, startTick + 123, startTick + 251]) {
    const seek = draw(stateAt(b, tick), tick);
    assert.equal(seek.balls.length, 3, `three balls at ${tick}`);
    assert.ok(seek.hands, `two hands at ${tick}`);
    assert.deepEqual(seek, played.get(tick), `tick ${tick}`);
  }
});
