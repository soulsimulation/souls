import assert from 'node:assert/strict';
import { test } from 'node:test';
import { decode, encode } from 'cborg';
import { moveRec } from './source/move-record.ts';
import { holdClimbFrom, holdLineAt, onLineAt, recordHoldClimb, type HoldClimb } from './take-holds.ts';
import { activityAt, chunkOf, TICK_US, type Body } from './takes.ts';
import { doingOf } from './bridge.ts';
import { doingText } from '../place-names.ts';
import { sampleTake } from '../../../../mars/viewer/engine/take/replay.ts';
import type { Take } from '../../../../mars/viewer/engine/take/types.ts';
import { holdLinePose, limbAt, RAMP, type HoldLineTake } from '../../../../mars/viewer/app/engine-view/hold-line-pose.ts';

// A climb up a line of three holds into a place (#7373's record, `MoveRecord::to_value` field 11), on a floor placed
// 2 m along x and turned a quarter about y. Neutral ids; the line and contacts are as the world writes them.
const scope = new Uint8Array(16).fill(0x31), id = (n: number) => [scope, n];
const key = (n: number) => `${'31'.repeat(16)}.${n}`;
const text = (s: string) => new TextEncoder().encode(s);
const S = 10_000_000; // record start, world µs
const holds = [[0, 300_000, 200_000], [0, 600_000, 250_000], [0, 900_000, 300_000], [0, 1_200_000, 600_000]];
const contacts: [number, string, number?][] = [
  [S, 'souls:hand-left', 2], [S, 'souls:hand-right', 1],
  [S + 1_000_000, 'souls:leg-left', 0], [S + 2_000_000, 'souls:leg-right', 1], [S + 2_000_000, 'souls:hand-right', 3],
  [S + 3_000_000, 'souls:leg-left', 2], [S + 4_000_000, 'souls:leg-left', 3], [S + 4_000_000, 'souls:leg-right', 3],
  [S + 4_000_000, 'souls:hand-left'], [S + 4_000_000, 'souls:hand-right'],
];
const record = () => new Map<number, unknown>([
  [1, id(1)], [2, text('souls:sit')], [3, 1], [5, id(9)], [6, text('seat')], [7, BigInt(S)], [8, [BigInt(S + 4_000_000), BigInt(S + 4_500_000)]],
  [11, new Map<number, unknown>([[1, id(5)], [2, holds.map(p => p.map(BigInt))], [3, contacts.map(([at, limb, hold]) => hold === undefined ? [BigInt(at), text(limb)] : [BigInt(at), text(limb), hold])]])],
]);
const quarter = [Math.SQRT1_2, 0, Math.SQRT1_2, 0]; // +90° about y: x' = z, z' = -x
const world = (n: string) => n === key(5) ? { p: [2_000_000, 0, 0], q: quarter } : null;
const climb = (): HoldClimb => {
  const m = moveRec(decode(encode(record()), { useMaps: true }) as Map<number, unknown>);
  assert.ok(m.holds, 'field 11 decoded');
  const c = holdClimbFrom(m.start, m.holds, world);
  assert.ok(c);
  return c;
};
/** The hold `k` in world metres. */
const holdAt = (r: HoldLineTake, k: number) => r.line[k];

test('the move record carries the line of holds and its contacts, and the take moves the line into the world frame', () => {
  const c = climb();
  assert.equal(c.contacts.length, contacts.length);
  assert.deepEqual(c.contacts[0], { at: S, limb: 'souls:hand-left', hold: 2 });
  assert.deepEqual(c.contacts.at(-1), { at: S + 4_000_000, limb: 'souls:hand-right' });
  // (0, 300, 200) mm on the floor turned a quarter: (200, 300, 0) mm, then 2 m along x
  const p = c.line[0];
  assert.ok(Math.abs(p[0] - 2200) < 1e-6 && Math.abs(p[1] - 300) < 1e-6 && Math.abs(p[2]) < 1e-6, JSON.stringify(p));
  assert.throws(() => moveRec(new Map([...record(), [11, new Map<number, unknown>([[1, id(5)], [2, holds], [3, [[S, text('souls:leg-left'), 7]]]])]])), /not a line of holds/);
});

test('at each contact, each hand and foot is drawn on the hold the world names', () => {
  const r = holdLineAt([climb()], S)!;
  assert.ok(r, 'drawn from the record start');
  for (const [at, limb, hold] of contacts) {
    const part = limb.includes('hand') ? 'hand' : 'foot';
    const q = limbAt(r, limb, at, part);
    if (hold === undefined) { assert.equal(q, null, `${limb} let go at ${at}`); continue; }
    assert.deepEqual(q, { p: holdAt(r, hold), planted: true }, `${limb} on hold ${hold} at ${at}`);
    // the pose: the same hold, only to the limb's side across the facing (the listed stand-in for a rung's width)
    const pose = holdLinePose(r, at, [2.2, 0, 0], 0)!;
    const side = limb.endsWith('-left') ? 0 : 1, drawn = part === 'foot' ? pose.feet![side].p : pose.hands[side]!;
    const h = holdAt(r, hold), across = Math.hypot(drawn[0] - h[0], drawn[2] - h[2]);
    assert.equal(drawn[1], h[1], `${limb} at the hold's height`);
    assert.ok(Math.abs(across - (part === 'foot' ? 0.1 : 0.14)) < 1e-9, `${limb} beside hold ${hold}: ${across}`);
    // across the facing (foot of the line toward its place), never along it
    const f = pose.facing!, along = (drawn[0] - h[0]) * Math.cos(f) + (drawn[2] - h[2]) * Math.sin(f);
    assert.ok(Math.abs(along) < 1e-9, `${limb} not moved along the line`);
  }
});

test('between two contacts a limb swings from one hold to the next, never ahead of the world', () => {
  const r = holdLineAt([climb()], S)!;
  // the left leg is on hold 0 until it swings to hold 2 just before S + 3 s
  assert.deepEqual(limbAt(r, 'souls:leg-left', S + 2_000_000, 'foot'), { p: holdAt(r, 0), planted: true });
  const mid = limbAt(r, 'souls:leg-left', S + 2_800_000, 'foot')!;
  assert.equal(mid.planted, false);
  assert.ok(mid.p[1] > holdAt(r, 0)[1] && mid.p[1] < holdAt(r, 2)[1] + 0.06, 'on its way up');
  // before its first hold a foot is under the body; the hand that let go is free
  const pose = holdLinePose(r, S + 500_000, [2.2, 0, 0.1], 0)!;
  assert.equal(pose.feet![0].p[1], 0, 'left foot on the floor before its first hold');
  assert.equal(limbAt(r, 'souls:hand-left', S + 4_100_000, 'hand'), null);
});

test('the layer draws from just before the first contact to just after the last, and the take carries it', () => {
  const climbs: HoldClimb[] = [];
  recordHoldClimb(climbs, climb());
  recordHoldClimb(climbs, climb()); // the record again (at contact): replaced, not doubled
  assert.equal(climbs.length, 1);
  assert.equal(holdLineAt(climbs, S - RAMP * 1e6 - 1), null);
  assert.ok(holdLineAt(climbs, S + 4_000_000 + RAMP * 1e6));
  assert.equal(holdLineAt(climbs, S + 4_000_000 + RAMP * 1e6 + 1), null, 'hands let go at the top: the seat draws it');
  const body: Body = { entity: 'v2_1', node: key(1), soul: 's1', name: 'Climber', heading: 0, holdClimbs: climbs,
    samples: [{ at: S - 2_000_000, p: [2200, 0, 0] }, { at: S + 6_000_000, p: [2200, 0, 0] }] };
  const from = S / TICK_US - 20;
  const take = chunkOf([body], from, { rulesVersion: 'test/1', datetime: null }, 160).take as unknown as Take;
  const at = (us: number) => sampleTake(take, (us - from * TICK_US) / 1e6).entities.v2_1;
  assert.equal(at(S + 1_500_000).activity, 'climb-up');
  const carried = at(S + 1_500_000).state.holdLine as HoldLineTake;
  assert.deepEqual(carried.contacts[2], [S + 1_000_000, 'souls:leg-left', 0]);
  assert.equal(at(S + 6_000_000).state.holdLine, null, 'gone once it has let go');
});

test('#8013: up a line with a hand still holding at the top, the body climbs: drawn on the holds and called climbing, never its place\'s posture', () => {
  // the same climb into a place the body stands on: at the top the hands keep the line's top hold (a grip), not let go
  const c = climb();
  const kept: HoldClimb = { ...c, contacts: c.contacts.map((x) => x.at === S + 4_000_000 && /hand/.test(x.limb) ? { ...x, hold: 3 } : x) };
  const long = S + 240_000_000; // four minutes on
  assert.deepEqual(onLineAt([kept], S + 1_500_000), { up: true }, 'on the holds');
  assert.deepEqual(onLineAt([kept], long), { up: true }, 'up the line, holding on');
  assert.equal(onLineAt([c], long), null, 'hands let go at the top: the place\'s posture says what it does');
  const body = (climbs: HoldClimb[]): Body => ({ entity: 'v2_1', node: key(1), soul: 's1', name: 'Climber', heading: 0, holdClimbs: climbs,
    samples: [{ at: S - 2_000_000, p: [2200, 0, 0] }, { at: long + 1_000_000, p: [2200, 0, 0] }] });
  assert.equal(activityAt(body([kept]), long), 'climb-up');
  assert.notEqual(activityAt(body([c]), long), 'climb-up');
  const doing = doingOf(null, [], long, false, undefined, activityAt(body([kept]), long));
  assert.equal(doing, 'climbing');
  assert.equal(doingText(doing, 'climb-up'), 'Climbing', 'the card and the tag');
  assert.equal(doingText('standing', 'climb-up'), 'Climbing', 'a posture-only doing gives way to the climb');
  const from = long / TICK_US - 20;
  const take = chunkOf([body([kept])], from, { rulesVersion: 'test/1', datetime: null }, 40).take as unknown as Take;
  const e = sampleTake(take, 0.5).entities.v2_1;
  assert.equal(e.activity, 'climb-up');
  assert.ok(e.state.holdLine, 'still drawn on the line: hands on the holds the world names');
});
