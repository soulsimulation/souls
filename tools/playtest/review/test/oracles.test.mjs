// The review's oracles read what the new engine publishes: each intent's receipt (the seat's command log) and the body
// in the public stream (the evidence pack's samples). #7804
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { join } from 'node:path';
import { loadRun } from '../run.mjs';
import { runOracles, runAllOracles, requestIntents, verdictOf, ORACLE_IDS } from '../oracles.mjs';
import { FIX, MAIN } from './helpers.mjs';

const T0 = Date.parse('2026-12-10T18:00:00Z');
const at = (s) => new Date(T0 + s * 1000).toISOString();
const answer = (seq, verb, target, answers, more = {}) => ({ ok: !answers.some((a) => a.answer === 'refused'), sequence: seq, sent: true,
  receipt: { sequence: seq, verbs: [`dev:${verb}`], target, sentAt: at(answers[0]?.s ?? 0), answers: answers.map(({ s, ...a }) => ({ version: `v-${seq}-${a.answer}`, at: at(s), ...a })), ...more } });
const act = (s, verb, target, answers, more = {}) => ({ t: at(s), message: 'm_1', step: ['act', `${verb}:${target}`, '--wait'], answer: answer(answers[0]?.seq ?? 1, verb, target, answers, more) });
const pack = (o = {}) => ({ requestId: 'wren-001', seat: 'wren', messageId: 'm_1', text: 'x', channel: 'card', sentAt: at(0), cutoffAt: at(60),
  samples: [{ t: at(1), place: null, posture: 'standing', pos: [0, 0] }, { t: at(20), place: 'bench', posture: 'seated', pos: [3, 4] }], firstBodyChangeAt: at(20), mailbox: [], ...o });
const runOf = (lines) => ({ seats: { wren: { turns: lines } } });
const row = (rows, id) => rows.find((r) => r.id === id);

test('every request gets the oracle set, each row a status and pointers', () => {
  const run = loadRun(join(FIX, MAIN));
  const all = runAllOracles(run);
  assert.deepEqual(Object.keys(all).sort(), ['r1', 'r2', 'r3']);
  for (const rows of Object.values(all)) assert.deepEqual(rows.map((r) => r.id), ORACLE_IDS);
  for (const r of Object.values(all).flat()) { assert.ok(['pass', 'fail', 'unknown'].includes(r.status), r.id); assert.ok(Array.isArray(r.pointers)); }
});

test('the fixture: a sit resolved by its receipt, a refused greeting and a walk that ended away from its place unresolved', () => {
  const run = loadRun(join(FIX, MAIN));
  const v = Object.fromEntries(run.evidence.map((ev) => [ev.requestId, verdictOf(runOracles(ev, { run }))]));
  assert.equal(v.r1.resolved, true); assert.match(v.r1.rests, /receipt 1 \(sit bench-2\) at version v-0102/);
  assert.deepEqual(v.r1.pointers, ['seats/pip/turns.jsonl:5']);
  assert.equal(v.r2.resolved, false); assert.match(v.r2.rests, /refused: not-offered \(the duck offers no greet\), receipt 2/);
  assert.equal(v.r3.resolved, false); assert.match(v.r3.rests, /receipt 3 \(walk library\).*ended 38 m away/);
  const r1 = runOracles(run.evidence[0], { run });
  assert.equal(row(r1, 'posture').status, 'pass'); assert.equal(row(r1, 'mailbox').status, 'pass');
});

test('walk and sit requests resolve on their receipts; the arrival reads the receipt\'s end place', () => {
  const walk = act(30, 'walk', 'eden-bandstand', [{ answer: 'accepted', s: 2 }, { answer: 'receipt', s: 30 }], { in_place: true });
  const rows = runOracles(pack(), { run: runOf([walk]) });
  assert.equal(row(rows, 'intent').status, 'pass'); assert.equal(row(rows, 'arrival').status, 'pass');
  assert.deepEqual(row(rows, 'intent').pointers, ['seats/wren/turns.jsonl:1']);
  const v = verdictOf(rows); assert.equal(v.resolved, true); assert.equal(v.rests, 'receipt 1 (walk eden-bandstand) at version v-1-receipt');
  const away = runOracles(pack(), { run: runOf([act(30, 'walk', 'eden-bandstand', [{ answer: 'accepted', s: 2 }, { answer: 'receipt', s: 30 }], { away_m: 12 })]) });
  assert.equal(row(away, 'arrival').status, 'fail'); assert.equal(verdictOf(away).resolved, false);
  const sit = runOracles(pack(), { run: runOf([act(10, 'sit_down', '34-0', [{ answer: 'accepted', s: 9 }, { answer: 'receipt', s: 10 }])]) });
  assert.equal(row(sit, 'posture').status, 'pass'); assert.equal(verdictOf(sit).resolved, true);
});

test('a planted refused intent scores unresolved and names the refusal (A2)', () => {
  const refused = act(5, 'eat', 'bowl-1', [{ answer: 'refused', reason: 'not-permitted', detail: 'who may: whoever holds it', s: 5 }]);
  const rows = runOracles(pack(), { run: runOf([refused]) });
  assert.equal(row(rows, 'intent').status, 'fail');
  const v = verdictOf(rows);
  assert.equal(v.resolved, false);
  assert.equal(v.rests, 'refused: not-permitted (who may: whoever holds it), receipt 1 (eat bowl-1) at version v-1-refused');
  assert.deepEqual(v.pointers, ['seats/wren/turns.jsonl:1']);
});

test('a refusal the Soul answered (take, then eat again) does not hold the request', () => {
  const lines = [
    act(5, 'eat', 'bowl-1', [{ answer: 'refused', reason: 'not-permitted', s: 5, seq: 5 }]),
    { ...act(8, 'take', 'bowl-1', [{ answer: 'accepted', s: 6, seq: 6 }, { answer: 'receipt', s: 8, seq: 6 }]), tried: true },
    { ...act(12, 'eat', 'bowl-1', [{ answer: 'accepted', s: 9, seq: 7 }, { answer: 'receipt', s: 12, seq: 7 }]), tried: true },
  ];
  const intents = requestIntents(runOf(lines), pack());
  assert.deepEqual(intents.map((i) => [i.sequence, i.verb, i.phase]), [[5, 'eat', 'refused'], [6, 'take', 'ended'], [7, 'eat', 'ended']]);
  const v = verdictOf(runOracles(pack(), { run: runOf(lines) }));
  assert.equal(v.resolved, true); assert.match(v.rests, /receipt 6 \(take bowl-1\).*; receipt 7 \(eat bowl-1\)/);
});

test('no intent, a failed step and an intent still going at the cutoff are each unresolved with their reason', () => {
  assert.equal(row(runOracles(pack(), { run: runOf([]) }), 'intent').status, 'unknown');
  assert.equal(verdictOf(runOracles(pack(), { run: runOf([]) })).resolved, false);
  const err = runOracles(pack(), { run: runOf([{ t: at(3), message: 'm_1', step: ['act', '!{{prev.found[0].id}}'], error: 'unbound {{prev.found[0].id}}' }]) });
  assert.match(row(err, 'intent').detail, /the seat's step failed \(unbound/);
  const going = runOracles(pack(), { run: runOf([act(50, 'walk', 'far', [{ answer: 'accepted', s: 2 }])]) });
  assert.match(verdictOf(going).rests, /receipt 1 \(walk far\) at version v-1-accepted still going at the cutoff/);
});

test('another message\'s acts are not this request\'s', () => {
  const other = { ...act(10, 'walk', 'x', [{ answer: 'accepted', s: 2 }, { answer: 'receipt', s: 10 }], { in_place: true }), message: 'm_2' };
  assert.equal(requestIntents(runOf([other]), pack()).length, 0);
});
