// The gathering rehearsal's record keeping, on fixtures: no world, no client, no model.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { CAST, INTENTION, STAGE, classify, factsOf, failed, handsOf, jumps, outcomeOf, picBehind, presence, stepsMarkdown, summarise, toldSince, worldMs, worldXZ } from './rehearse.mjs';

test('an answer is one word: done, refused with the world\'s reason, not sent, or sent', () => {
  assert.equal(outcomeOf({ ok: true, phase: 'done' }), 'done');
  assert.equal(outcomeOf({ ok: true, joined: 't-1', role: 'player' }), 'done');
  assert.equal(outcomeOf({ ok: true, sent: true, verb: 'hands:set-down' }), 'sent');
  assert.equal(outcomeOf({ ok: false, sent: true, phase: 'refused', reason: 'moves_by', code: 'moves_by' }), 'refused:moves_by');
  assert.equal(outcomeOf({ ok: false, sent: false, code: 'stopped-locally' }), 'not-sent:stopped-locally');
  assert.equal(outcomeOf({ ok: false, code: 'calendar.no-board' }), 'failed:calendar.no-board');
  assert.equal(outcomeOf(null), 'failed:no-answer');
});

test('the public record keeps an answer\'s facts and no ids', () => {
  const facts = factsOf({ ok: false, code: 'moves_by', detail: 'how pushed_by_one', try: { act: 'wave:0123456789abcdef0123456789abcdef-0' }, holding: [{ id: 'x', kind: 'eden:chair' }], receipt: { sequence: 3 } });
  assert.deepEqual(facts, { code: 'moves_by', detail: 'how pushed_by_one', try: 'wave', holding: ['eden:chair'] });
});

test('a body\'s place is its own offset under each parent\'s', () => {
  const nodes = new Map([
    ['w.1', { pos: [0, 0, 0], parent: null }],
    ['w.2', { pos: [74_000_000, 0, -7_000_000], parent: 'w.1' }],
    ['w.3', { pos: [-1_400_000, 100_000, 3_000_000], parent: 'w.2' }],
    ['b.0', { pos: [0, 0, 0], parent: 'w.3', slot: 1 }],
  ]);
  assert.deepEqual(worldXZ(nodes, 'b-0').map((n) => Math.round(n * 10) / 10), [72.6, -4]);
  assert.deepEqual(worldXZ(nodes, 'gone-9'), [0, 0]);
});

test('a walk is no jump; a place changed without the way between is', () => {
  const walk = Array.from({ length: 20 }, (_, i) => ({ t: i * 200, x: 70 + i * 0.3, z: 0 }));
  assert.deepEqual(jumps(walk), []);
  // a stream part that came late: 2 m in 1.4 s is a walk
  assert.deepEqual(jumps([{ t: 0, x: 0, z: 0 }, { t: 1400, x: 2, z: 0 }]), []);
  const sat = [{ t: 0, x: 76.7, z: 2.1 }, { t: 200, x: 72.6, z: -4 }];
  assert.deepEqual(jumps(sat), [{ at: 200, from: [76.7, 2.1], to: [72.6, -4], metres: 7.3 }]);
});

test('entry and exit are read from where the public stream had a body', () => {
  const at = (t, x, z) => ({ t: t * 1000, x, z });
  // outside on the square, in through the door, out again, then put straight into a seat in the hall
  const samples = [at(0, 75, 8), at(5, 74, -2), at(6, 74, -3.5), at(30, 72.6, -4), at(31, 76, 2), at(60, 76.7, 2.1), at(61, 72.6, -4)];
  assert.deepEqual(presence(samples, 0), [[6, 31], [61, null]]);
  assert.deepEqual(presence([], 0), []);
});

test('who was dealt in is who holds a hand of cards', () => {
  const nodes = new Map([['b.1', { kind: 'souls:body', parent: 'w.1' }], ['h.1', { kind: 'eden:table_hand', parent: 'b.1', fields: { 28: 5 } }],
    ['h.2', { kind: 'eden:table_hand', parent: 'w.9', fields: { 28: 5 } }], ['c.1', { kind: 'eden:chair', parent: 'w.1' }]]);
  assert.deepEqual(handsOf(nodes, [{ name: 'Hana', body: 'b-1' }, { name: 'Idris', body: 'b-2' }]), { Hana: 5, nobody: 5 });
});

test('what a Soul was told meanwhile is its events that were not there before', () => {
  const a = { kind: 'turn', at: 1 }, b = { kind: 'heard', at: 2 };
  assert.deepEqual(toldSince([a], [a, b]), [b]);
  assert.deepEqual(toldSince(null, [a]), [a]);
  assert.deepEqual(toldSince([a, b], [b]), []);
});

const row = (over) => ({ n: 1, phase: 'C entry', who: 'Hana', words: ['join', 'the card table'], outcome: 'done', takes: ['done', 'sent'], checks: [], ...over });

test('a step fails on the wrong answer or a failed check, and is one of three kinds', () => {
  assert.equal(failed(row({})), false);
  assert.equal(failed(row({ outcome: 'refused:slot_taken', takes: ['refused:'] })), false, 'a no the step needs is no failure');
  const refused = row({ outcome: 'refused:slot_taken' });
  assert.equal(failed(refused), true);
  assert.equal(classify(refused), 'refusal');
  const moved = row({ checks: [{ name: 'moved', contract: true, pass: false, detail: '7.3 m at once' }] });
  assert.equal(failed(moved), true);
  assert.equal(classify(moved), 'defect', 'the answer was yes and the public stream shows what the contract forbids');
  assert.equal(classify(row({ outcome: 'failed:calendar.no-board', setup: true })), 'setup');
  assert.equal(classify(row({ outcome: 'refused:moves_by', takes: ['refused:moves_by'], checks: [{ name: 'try', pass: false }] })), 'refusal');
});

test('the summary names the first failed step and counts each kind', () => {
  const rows = [row({ n: 1 }), row({ n: 2, outcome: 'refused:x' }), row({ n: 3, checks: [{ name: 'moved', contract: true, pass: false }] })];
  const s = summarise(rows);
  assert.equal(s.steps, 3);
  assert.equal(s.failed, 2);
  assert.equal(s.first.n, 2);
  assert.equal(s.firstRefusal.n, 2);
  assert.equal(s.firstDefect.n, 3);
  assert.equal(s.firstSetup, null);
  assert.deepEqual(s.byClass, { refusal: 1, defect: 1 });
});

test('the step table marks a failure with its kind and holds no ids', () => {
  const md = stepsMarkdown([row({}), row({ n: 2, checks: [{ name: 'moved', contract: true, pass: false, detail: '7.3 m at once, from 76.7,2.1 to 72.6,-4' }] })]);
  assert.match(md, /\| 1 \| C entry \| Hana \| `join the card table` \| done \|/);
  assert.match(md, /\*\*done\*\* \(defect\) \| FAIL moved: 7\.3 m at once/);
  assert.doesNotMatch(md, /[0-9a-f]{32}/);
});

test('the picture is behind by the world it does not show yet, and a still world is not behind', () => {
  const pointer = { anchorWorld: 10_000_000, anchorWallMs: 1_000, quietUntil: null };
  assert.equal(worldMs(pointer, 3_000), 12_000);
  assert.equal(picBehind({ pointer, played: 9_000_000 }, 3_000), 3_000);
  assert.equal(picBehind({ pointer, played: 12_500_000 }, 3_000), 0);
  assert.equal(picBehind({ pointer: { ...pointer, quietUntil: 12_000_000 }, played: 9_000_000 }, 3_000), 0);
  assert.equal(picBehind({ pointer: null, played: null }, 3_000), Infinity, 'nothing seen yet');
});

test('a late picture is counted apart and is no failure', () => {
  const rows = [row({ late_ms: 300 }), row({ n: 2, late_ms: 14_260 }), row({ n: 3, outcome: 'refused:x', late_ms: 5_000 })], s = summarise(rows);
  assert.deepEqual(s.late, [{ n: 2, s: 14.3 }, { n: 3, s: 5 }]);
  assert.equal(s.failed, 1);
  assert.match(stepsMarkdown(rows), /\| picture late by 14\.3 s; \|/);
});

test('the scenario is one intention, five scripted Souls and no new construction', () => {
  assert.equal(CAST.length, 5);
  assert.deepEqual(CAST.map((c) => c.role), ['host', 'helper who agrees', 'helper who declines', 'guest', 'late guest']);
  assert(INTENTION.length > 40 && !/\n/.test(INTENTION));
  assert.equal(STAGE.template, 'worlds/templates/eden-district.json');
  assert.deepEqual(STAGE.add.map((op) => op.def), ['core/card_table@1'], 'the setup stores one card table and builds nothing');
});
