// #6951: a rise's clip lasts as long as the world's own step off, read from the landing the world writes on the rise's
// record at its contact (`souls:form-move` field 10), not the page's fixed 0.6 s. RISE_GLIDE is only the fallback for a
// record that names no landing.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { moveRec } from './source/move-record.ts';
import { RISE_GLIDE, glideOf, recordSeatMove, riseLand, seatMoveFrom, type SeatMove } from './take-gestures.ts';
import { activityAt, type Body } from './takes.ts';
import { RISE_LEAN } from '../../../../mars/viewer/app/engine-view/seat-transition.ts';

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
  // #7746: carried while the rise leans out of its seat (RISE_LEAN), walked for the rest of the world's step off
  assert.deepEqual(glideOf(moves[0]), [us(6.5), us(6.5 + RISE_LEAN)], 'carried for the rise\'s lean, not to the landing');
  assert.throws(() => moveRec(new Map([...riseRecord(), [10, new Map([[1, us(9.5)]])]])), /not a landing/);
});

test('#6951: a long step off and a short rise are each drawn over the world\'s own duration', () => {
  // A long step off: 4.4 m from the seat, 3 s at walking pace (a step off a boat onto its landing stage).
  const far: [number, number, number] = [4000, 0, 574];
  const long = (land?: number) => risingBody(3, far, [{ ...seatMoveFrom(moveRec(riseRecord(land, [4_000_000, 0, 574_000])))! }]);
  // #7746: carried while it leans out of the seat, then the rest of the world's step off is walked at its pace
  for (const s of ticksIn(6.5, 7.1)) assert.notEqual(activityAt(long(9.5), us(s)), 'walk', `carried at ${s} s, while it rises`);
  for (const s of ticksIn(7.2, 9.2)) assert.equal(activityAt(long(9.5), us(s)), 'walk', `walked at ${s} s, until its landing at 9.5 s`);
  assert.equal(activityAt(long(9.5), us(10.5)), 'walk', 'walking on after it lands');
  // A short rise: the stand point 0.55 m out, the world's shortest step off (0.6 s).
  const near: [number, number, number] = [-400, 0, 574];
  const short = risingBody(0.6, near, [seatMoveFrom(moveRec(riseRecord(7.1, [-400_000, 0, 574_000])))!]);
  assert.deepEqual(glideOf(short.seatMoves![0]), [us(6.5), us(7.1)]);
  for (const s of ticksIn(6.5, 7.05)) assert.notEqual(activityAt(short, us(s)), 'walk', `carried at ${s} s`);
  assert.equal(activityAt(short, us(8)), 'walk', 'walking on after it lands');
});

test('#7746: past the rise\'s lean, a long step off is walked: the drawn gait advances with the distance the world moves it', async () => {
  const { chunkOf, TICK_US } = await import('./takes.ts');
  const { TakePeople } = await import('../../../../mars/viewer/app/engine-view/take-replay.ts');
  // 4.4 m off the seat over 3 s, as the world carries it at walking pace (#6823), then standing, then a walk on
  const far: [number, number, number] = [4000, 0, 574];
  const body = risingBody(3, far, [{ ...seatMoveFrom(moveRec(riseRecord(9.5, [4_000_000, 0, 574_000])))! }]);
  const fromTick = Math.floor(B / TICK_US), take = chunkOf([body], fromTick, { rulesVersion: 'rise-walk-test/1', datetime: '2026-01-01T00:00:00.000Z' }, Math.round(12e6 / TICK_US)).take;
  const people = new TakePeople(take as never);
  const views = (people as unknown as { humans: { setFrame: (f: { id: string; p: number[]; walk: number; walkDist: number }[], ...rest: unknown[]) => void } }).humans;
  type Drawn = { p: number[]; walk: number; walkDist: number };
  const last: { drawn?: Drawn } = {};
  const set = views.setFrame.bind(views);
  views.setFrame = (f, ...rest) => { last.drawn = f[0]; return set(f, ...rest); };
  const at = (s: number): Drawn => { delete last.drawn; people.show((B + s * 1e6) / 1e6 - fromTick * TICK_US / 1e6); assert.ok(last.drawn, `drawn at ${s} s`); return last.drawn; };
  const start = RISE_LEAN + 6.5 + 0.25;
  let prev = at(start), moved = 0, walked = 0;
  for (let s = start + 0.1; s <= 9.2 + 1e-9; s += 0.1) {
    const d = at(s);
    moved += Math.hypot(d.p[0] - prev.p[0], d.p[2] - prev.p[2]);
    walked += d.walkDist - prev.walkDist;
    assert.ok(d.walk > 0.5, `walked at ${s.toFixed(2)} s (Walk weight ${d.walk.toFixed(2)})`);
    prev = d;
  }
  assert.ok(moved > 2, `the world moves it ${moved.toFixed(2)} m in the walked part`);
  assert.ok(Math.abs(walked - moved) < 0.05 * moved, `the gait phase advances ${walked.toFixed(2)} m for ${moved.toFixed(2)} m moved`);
});
