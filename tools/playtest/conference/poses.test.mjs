import test from 'node:test';
import assert from 'node:assert/strict';
import { judge, placed, yawOf, TICK_US } from './poses.mjs';

const Q = 2 ** 30, yawQ = (r) => [Math.cos(r / 2) * Q, 0, Math.sin(r / 2) * Q, 0];
const cast = { seats: [{ label: 'Presenter', body: 'b1' }, { label: 'Maple', body: 'b2' }], lecture: 'lec', benches: ['bench'],
  windows: [{ label: 'Presenter', form: 'step_down', startMs: 1000, endMs: 2000 }] };
const walk = (dy = 0) => Array.from({ length: 10 }, (_, i) => ({ body: 'b1', frame: 'ground', slot: null, at: 1e6 + i * TICK_US,
  p: [i * 0.07, i === 5 ? dy : 0, 4.52], yaw: Math.PI / 2 }));
const seated = (yaw) => [{ body: 'b2', frame: 'bench', slot: 1, at: 1.5e6, p: [-1.8, 0.465, 0.02], yaw }];
const toward = Math.atan2(0 + 1.8, 4.52 - 0.02);

test('a walk off at a walk, on the floor, with a listener facing the speaker, passes', () => {
  // the speaker still seated on a bench as its window opens is counted, not judged as a walk at seat height
  const before = { body: 'b1', frame: 'bench', slot: 2, at: 1e6 - TICK_US / 2, p: [-1.4, 0.465, 0], yaw: 0 };
  const r = judge({ rows: [before, ...walk(), ...seated(toward)], cast: { ...cast, windows: [{ ...cast.windows[0], startMs: 900 }] }, floorY: 0, speakerAt: [0, 0, 4.52] });
  assert.equal(r.verdict, 'pass', r.why.join('; '));
  assert.equal(r.walks[0].benchRows, 1);
  assert.equal(r.walks[0].oneTickPairs, 9);
  assert(Math.abs(r.walks[0].maxStepOneTickM - 0.07) < 1e-9);
});

test("a row read from a new bundle's snapshot is counted, not judged as a step", () => {
  const rows = walk(); rows.splice(5, 0, { ...rows[4], at: rows[4].at + TICK_US / 2, p: [0.6, 0, 4.52], snapshot: true });
  const r = judge({ rows: [...rows, ...seated(toward)], cast, floorY: 0, speakerAt: [0, 0, 4.52] });
  assert.equal(r.verdict, 'pass', r.why.join('; '));
  assert.equal(r.walks[0].snapshotRows, 1);
});

test('a drop of 160 mm in one tick fails on the floor and on the step; a listener 25 degrees off fails', () => {
  const r = judge({ rows: [...walk(-0.16), ...seated(toward + 25 * Math.PI / 180)], cast, floorY: 0, speakerAt: [0, 0, 4.52] });
  assert.equal(r.verdict, 'fail');
  assert(r.why.some((w) => /feet/.test(w)) && r.why.some((w) => /a step of/.test(w)) && r.why.some((w) => /Maple: seated 25/.test(w)), r.why.join('; '));
});

test('no rows in a window, or no seated listener, is no result, never a pass', () => {
  assert.equal(judge({ rows: seated(toward), cast, floorY: 0, speakerAt: [0, 0, 4.52] }).verdict, 'no-result');
  assert.equal(judge({ rows: walk(), cast, floorY: 0, speakerAt: [0, 0, 4.52] }).verdict, 'no-result');
  // a step down still in the lectern fails when the history goes on changing after it; else it is no result
  const stayed = walk().map((r) => ({ ...r, frame: 'lec', slot: 1, p: [0, 0, 4.52] }));
  assert.equal(judge({ rows: [...stayed, ...seated(toward)], cast, floorY: 0, speakerAt: [0, 0, 4.52], lastChange: 1.5e6 }).verdict, 'fail');
  assert.equal(judge({ rows: [...stayed, ...seated(toward)], cast, floorY: 0, speakerAt: [0, 0, 4.52], lastChange: 0.5e6 }).verdict, 'no-result');
  // a window that meets a span of history the replica refused is no result, even with rows around it
  const refused = [{ fromUs: 2.5e6, toUs: 2.5e6, why: 'refused' }];
  assert.equal(judge({ rows: [...walk(), ...seated(toward)], cast, floorY: 0, speakerAt: [0, 0, 4.52], refused }).verdict, 'no-result');
  assert.equal(judge({ rows: [...walk(), ...seated(toward)], cast, floorY: 0, speakerAt: [0, 0, 4.52], refused: [{ fromUs: 9e6, toUs: 9e6, why: 'refused' }] }).verdict, 'pass');
});

test('a sample is placed in the world through its parents, turned as the facts turn a placement', () => {
  const nodes = new Map([['lec', { id: 'lec', parent: 'w', pos: [0, 0, 4e6], rot: yawQ(Math.PI) }], ['w', { id: 'w', parent: null, pos: [0, 0, 0] }]]);
  const p = placed(['b1', 'lec', 1, 0, 0, 0, -520_000, yawQ(0)], nodes);
  p.p.forEach((n, i) => assert(Math.abs(n - [0, 0, 4.52][i]) < 1e-9));
  assert(Math.abs(Math.abs(p.yaw) - Math.PI) < 1e-9, 'the slot\'s +z turned with the lectern faces world -z');
  assert(Math.abs(yawOf(yawQ(0.3)) - 0.3) < 1e-9);
});
