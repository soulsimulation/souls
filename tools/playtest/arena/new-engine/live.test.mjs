// 0.133 Q1: the live seat's measurement (live.mjs, onboard.mjs), from what an agent ran and what the client answered.
// No world and no model.
import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { commandsFromStream, intentsOf, isIntent, refusalRate, splitWords, outcomeOf } from './live.mjs';
import { classify, codeIn, ONE_LINE, placeThings } from './onboard.mjs';

test("an agent's client calls are read from its Bash calls, quotes and all, and each world intent's end and cause", () => {
  assert.deepEqual(splitWords(`say --to Moss "hello there" 2>&1`), ['say', '--to', 'Moss', 'hello there']);
  assert.deepEqual(splitWords(`ack m_1 'on my way' | head`), ['ack', 'm_1', 'on my way']);
  const calls = [
    { name: 'Bash', cmd: 'cd soul && node eden.mjs act ab-1 --wait', result: '{"ok":true,"phase":"done"}' },
    { name: 'Bash', cmd: 'node eden.mjs find bench', result: '{"ok":true,"found":[]}' },
    { name: 'Bash', cmd: 'node eden.mjs act wave --wait', result: '{"ok":false,"code":"refused","detail":"intent.text-not-a-name: wave"}' },
    { name: 'Bash', cmd: 'node eden.mjs act sit:ab-2 --for m_1 --wait', result: '{"ok":false,"code":"mail-not-found"}' },
    { name: 'Bash', cmd: 'node eden.mjs say "hi"', result: '{"ok":true,"sent":true}' },
    { name: 'Read', cmd: 'skill.md', result: '' },
  ];
  const intents = intentsOf(commandsFromStream(calls));
  assert.deepEqual(intents.map((i) => [i.words[0], i.end, i.cause]), [['act', 'done', null], ['act', 'refused', 'intent.text-not-a-name'], ['act', 'refused', 'mail-not-found'], ['say', 'sent', null]]);
  for (const w of ['join ab-1', 'leave', 'walk 3,4', 'plan act:wave', 'calendar add x', 'set-down ab-1 here', 'object ab-1 open', 'converse start ab-2']) assert.ok(isIntent(w.split(' ')), w);
  for (const w of ['plan', 'plan list', 'together kinds', 'carry list', 'converse', 'calendar', 'look', 'object ab-1', 'first --why', 'pending']) assert.ok(!isIntent(w.split(' ')), w);
  assert.deepEqual(outcomeOf({ ok: false, phase: 'refused', receipt: {}, code: 'spot-none-near' }), { end: 'refused', cause: 'spot-none-near' });
  const r = refusalRate(intents);
  assert.deepEqual([r.intents, r.refused, r.per1000], [4, 2, 500]);
  assert.deepEqual(r.causes.map((c) => c.cause).sort(), ['intent.text-not-a-name', 'mail-not-found']);
});

test('an ask is one call, a retry, a refusal it could not act on, or no intent; the pairing code is read from a tool result', () => {
  assert.equal(classify([]), 'no-intent');
  assert.equal(classify([{ end: 'done' }, { end: 'sent' }]), 'one-call');
  assert.equal(classify([{ end: 'refused' }, { end: 'done' }]), 'retry');
  assert.equal(classify([{ end: 'done' }, { end: 'refused' }]), 'refused');
  const stream = [{ type: 'user', message: { content: [{ type: 'tool_result', content: '{"ok":true,"step":"approve","link":"x","code":"DQVJ-XNVN"}' }] } }];
  assert.equal(codeIn(stream), 'DQVJ-XNVN');
  assert.equal(codeIn([]), null);
  assert.equal(ONE_LINE('http://w/', 'Hello Hamlet'), 'Read the instructions at http://w/instructions.md to create a new soul in the world Hello Hamlet.');
  const f = placeThings({ kinds: [], things: [] }, [{ kind: 'eden:apple', ref: 'q1-apple@1', name: 'a red apple', at: [3, 2] }, { kind: 'eden:apple', ref: 'q1-apple@1', name: 'a green apple', at: [1, 1] }]);
  assert.equal(f.kinds.length, 1);
  assert.deepEqual(f.things.map((t) => [t.name, t.pose]), [['a red apple', [3000, 0, 2000, 0]], ['a green apple', [1000, 0, 1000, 0]]]);
});

test("0.133 Q2: a walk that ended within reach of an open-ground place is at it, by its receipt's away_m", async () => {
  const { walkedTo, placeIds } = await import('./battery.mjs');
  const find = { at: 1, words: ['find', 'pond'], answer: { ok: true, found: [{ id: 'ab-70', name: 'pond' }, { id: 'ab-71', name: 'pond shore' }] } };
  const walk = (target, away) => ({ at: 2, words: ['act', target, '--wait'], answer: { ok: true, phase: 'done', away_m: away, receipt: { target } } });
  assert.deepEqual(walkedTo([find, walk('ab-70 ab-71', 0.2)], 0), ['g-pond']);
  assert.deepEqual(walkedTo([find, walk('ab-71', 0)], 0), ['g-pond.shore-bank']);
  assert.deepEqual(walkedTo([find, walk('ab-70', 3.4)], 0), [], 'too far to be at it');
  assert.deepEqual(walkedTo([walk('ab-9', 0)], 0, () => 'cottage'), ['g-cottage'], 'named by the stream when the seat never found it');
  assert.deepEqual(walkedTo([find, walk('ab-70', 0.2)], 5), [], 'before the instruction');
  assert.deepEqual(placeIds(['lab-pond-hall', 'pond shore']), ['g-lab-pond-hall', 'g-pond.shore-bank']);
});

test('#6639: a live seat reserves each turn from its budgets before the provider call, and settles its real cost', async () => {
  const { liveSeat, runCap } = await import('./live.mjs');
  const { turnReservation } = await import('../world-budget.mjs');
  const { mkdtempSync, rmSync } = await import('node:fs');
  const { tmpdir } = await import('node:os');
  const { join } = await import('node:path');
  const dir = mkdtempSync(join(tmpdir(), 'live-cap-'));
  try {
    assert.throws(() => runCap(0), /--max-usd/);
    const first = turnReservation(null).usd, cap = runCap(first + 0.1);
    // a stand-in provider: its session's total grows $0.25 a turn; it records each call and the CLI cap it was given
    const calls = [];
    const turn = async (a) => { calls.push(a); return { stream: [{ type: 'assistant', message: { usage: { input_tokens: 1000, output_tokens: 100 } } }], usage: { costUsd: 0.25 * calls.length }, sessionId: a.sessionId, wallMs: 1, exit: 0, timedOut: false, toolCalls: [], finalText: 'ok' }; };
    const seat = await liveSeat({ dir, budgets: [cap], turn });
    assert.ok(await seat.deliver({ id: 'm_1', text: 'Sit down.' }));
    assert.equal(calls.length, 1);
    assert.ok(calls[0].maxBudgetUsd > 0 && calls[0].maxBudgetUsd < first, 'the CLI is capped below the reservation');
    assert.equal(cap.spentUsd, 0.25, 'settled at the real cost, not the reservation');
    assert.equal(cap.reservedUsd, 0);
    // the second turn reserves from its context (smaller): it fits; the session total 0.50 makes this turn $0.25
    assert.ok(await seat.deliver({ id: 'm_2', text: 'Stand up.' }));
    assert.equal(cap.spentUsd, 0.5);
    assert.equal(seat.usage.costUsd, 0.5);
    // a turn whose worst case would pass the cap is not made at all
    const tight = runCap(0.1), seat2 = await liveSeat({ dir: join(dir, 'b'), budgets: [tight], turn });
    assert.equal(await seat2.deliver({ id: 'm_3', text: 'Go.' }), null);
    assert.equal(calls.length, 2, 'no provider call');
    assert.match(seat2.budgetRefused, /run cap: spent \$0 \+ this turn's worst case/);
    // a turn with no known cost (killed at its wall) counts its whole reservation
    const c3 = runCap(5), seat3 = await liveSeat({ dir: join(dir, 'c'), budgets: [c3], turn: async (a) => ({ stream: [], usage: null, sessionId: a.sessionId, timedOut: true, toolCalls: [] }) });
    await seat3.deliver({ id: 'm_4', text: 'Go.' });
    assert.equal(c3.spentUsd, first);
  } finally { rmSync(dir, { recursive: true, force: true }); }
});
