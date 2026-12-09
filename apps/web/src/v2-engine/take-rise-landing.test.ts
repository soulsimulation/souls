// #6951: a rise's clip lasts as long as the world's own step off, read from the landing the world writes on the rise's
// record at its contact (`souls:form-move` field 10), not the page's fixed 0.6 s. RISE_GLIDE is only the fallback for a
// record that names no landing.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { moveRec } from './source/move-record.ts';
import { RISE_GLIDE, glideOf, recordSeatMove, riseLand, seatMoveFrom, type SeatMove } from './take-gestures.ts';
import { activityAt, type Body } from './takes.ts';

const B = 100_000_000, us = (s: number) => B + Math.round(s * 1e6);
const ease = (u: number) => u * u * (3 - 2 * u);
const lerp = (a: readonly number[], b: readonly number[], u: number) => a.map((x, i) => x + (b[i] - x) * u) as [number, number, number];
const ticksIn = (from: number, to: number) => Array.from({ length: Math.round((to - from) / 0.05) + 1 }, (_, i) => +(from + i * 0.05).toFixed(2));
const body: [Uint8Array, number] = [new Uint8Array(16).fill(7), 3], floor: [Uint8Array, number] = [new Uint8Array(16).fill(9), 12];

/** A rise's record as the world writes it (`MoveRecord::to_value`): started at 6 s, contact 6.5 s, end 6.8 s; with
 *  `land`, its landing (field 10) at `land` s on the floor, at `to` (µm). */
function riseRecord(land?: number, to: [number, number, number] = [4_000_000, 0, 574_000]): Map<number, unknown> {
  const m = new Map<number, unknown>([[1, body], [2, 'souls:rise'], [3, 1], [4, ['legs']], [5, body], [6, 'seat'], [7, us(6)], [8, [us(6.5), us(6.8)]]]);
  if (land !== undefined) m.set(10, new Map<number, unknown>([[1, us(land)], [2, floor], [3, to]]));
  return m;
}

/** Seated on Q until the rise's contact at 6.5 s, then glided off, eased, to `to` (mm) over `over` s, sampled every
 *  0.05 s as the world carries it, then standing, then a walk on. */
function risingBody(over: number, to: [number, number, number], seatMoves: SeatMove[]): Body {
  const Q: [number, number, number] = [-400, 0, 20], seat = { height: 465, lie: false, heading: Math.PI / 2 };
  const samples: Body['samples'] = [{ at: us(0), p: Q, seat }, { at: us(6.45), p: Q, seat }, { at: us(6.5), p: Q }];
  const n = Math.round(over / 0.05);
  for (let k = 1; k <= n; k++) samples.push({ at: us(6.5 + k * 0.05), p: lerp(Q, to, ease(k / n)) });
  for (let k = 1; k <= 10; k++) samples.push({ at: us(6.5 + over + 0.2 + k * 0.1), p: lerp(to, [to[0] + 1300, 0, to[2]], k / 10) });
  return { entity: 'v2_r_1', soul: 'soul-r-1', name: 'Rae', heading: Math.PI / 2, samples, seatMoves };
}

test('#6951: the page reads a rise record\'s landing, and the record written again at contact adds it to the rise', () => {
  assert.equal(moveRec(riseRecord()).land, undefined, 'a record written at the rise\'s start names no landing');
  const landed = moveRec(riseRecord(9.5));
  assert.deepEqual(landed.land, { at: us(9.5), on: `${'09'.repeat(16)}.12`, position: [4_000_000, 0, 574_000] });
  const moves: SeatMove[] = [];
  recordSeatMove(moves, seatMoveFrom(moveRec(riseRecord()))!);
  assert.deepEqual(glideOf(moves[0]), [us(6.5), us(6.5) + RISE_GLIDE], 'until the landing comes: the fallback');
  recordSeatMove(moves, seatMoveFrom(landed)!);
  assert.equal(moves.length, 1, 'the same rise, not a second one');
  assert.equal(riseLand(moves[0]), us(9.5));
  assert.deepEqual(glideOf(moves[0]), [us(6.5), us(9.5)], 'the world\'s step off, contact to landing');
  assert.throws(() => moveRec(new Map([...riseRecord(), [10, new Map([[1, us(9.5)]])]])), /not a landing/);
});

test('#6951: a long step off and a short rise are each drawn over the world\'s own duration', () => {
  // A long step off: 4.4 m from the seat, 3 s at walking pace (a step off a boat onto its landing stage).
  const far: [number, number, number] = [4000, 0, 574];
  const long = (land?: number) => risingBody(3, far, [{ ...seatMoveFrom(moveRec(riseRecord(land, [4_000_000, 0, 574_000])))! }]);
  for (const s of ticksIn(6.5, 9.45)) assert.notEqual(activityAt(long(9.5), us(s)), 'walk', `carried at ${s} s, until its landing at 9.5 s`);
  assert.equal(activityAt(long(9.5), us(10.5)), 'walk', 'walking on after it lands');
  // The fixed 0.6 s drew the rest of the world's step off as a walk: what the landing replaces.
  assert.ok(ticksIn(7.2, 9.45).some(s => activityAt(long(), us(s)) === 'walk'), 'without a landing the step off ends at 7.1 s');
  // A short rise: the stand point 0.55 m out, the world's shortest step off (0.6 s).
  const near: [number, number, number] = [-400, 0, 574];
  const short = risingBody(0.6, near, [seatMoveFrom(moveRec(riseRecord(7.1, [-400_000, 0, 574_000])))!]);
  assert.deepEqual(glideOf(short.seatMoves![0]), [us(6.5), us(7.1)]);
  for (const s of ticksIn(6.5, 7.05)) assert.notEqual(activityAt(short, us(s)), 'walk', `carried at ${s} s`);
  assert.equal(activityAt(short, us(8)), 'walk', 'walking on after it lands');
});
