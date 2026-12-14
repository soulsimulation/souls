// #8121: the one reader over a seat's command log. No world and no model.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readJsonl } from '../playtest/lib/jsonl.mjs';
import { asksOf, clientCommands, countErrand, countRecording, countWalk, endOf, logOf, shellCommands, walkTable } from './walk-counts.mjs';

const RECORDING = new URL('./results/errands-v1-sonnet-soul-main-20261209.recording.jsonl', import.meta.url).pathname;

const call = (id, command, m = id) => ({ type: 'assistant', message: { id: m, content: [{ type: 'tool_use', id, name: 'Bash', input: { command } }] } });
const result = (id, content, is_error = false) => ({ type: 'user', message: { content: [{ type: 'tool_result', tool_use_id: id, content: typeof content === 'string' ? content : JSON.stringify(content), is_error }] } });
const taken = (sequence) => ({ ok: true, sequence, sent: true, phase: 'done', receipt: { sequence, answers: [{ answer: 'accepted' }, { answer: 'receipt' }] } });
const no = (code) => ({ ok: false, code, phase: 'refused' });
/** One errand from `[command, answer]` pairs, a step each. */
const errand = (...pairs) => countErrand({ id: 'x' }, logOf(pairs.flatMap(([c, a], i) => [call(`t${i}`, `node soul.mjs ${c}`), result(`t${i}`, a)])));
const tries = (e) => e.tries.map((t) => `${t.retry ? 'retry' : 'wish'} ${t.end}`);

test('A1, A2: the 9 Dec Sonnet recording: 25 intents, 13 refused by code, 3 of 13 wishes accepted on the first try', () => {
  const w = countRecording(readJsonl(RECORDING));
  assert.deepEqual([w.intents, w.accepted, w.refused, w.unanswered, w.refusedShare], [25, 12, 13, 0, 0.52]);
  assert.deepEqual(w.refusals.map((r) => [r.code, r.n, r.withTry]), [['intent.not-a-form-on-a-node', 7, 4], ['act-word-ambiguous', 3, 0], ['not-permitted', 2, 2], ['move.fallback-not-alike', 1, 1]]);
  assert.deepEqual([w.wishes, w.firstTry], [13, { accepted: 3, of: 13, share: 0.231 }]);
  assert.deepEqual(w.stepsBeforeFirstIntent, { median: 1, errands: 13 });
  assert.deepEqual(w.stepsBeforeFirstAccepted, { median: 3, errands: 11 });
  assert.deepEqual([w.askedErrands, w.commands.median, w.toolCalls.median], [16, 2, 3.5]);
  assert.deepEqual(w.simple, { commands: { median: 1.5, errands: 6 }, toolCalls: { median: 2.5, errands: 6 } });
  // hungry: the bowl's eat sent again after the take is still the same wish; the take the refusal offered is a retry too
  assert.deepEqual(w.errands.find((e) => e.id === 'hungry').tries.map((t) => [t.asks[0], t.end, t.retry]),
    [['eat', 'refused', false], ['eat:w-5933', 'refused', true], ['take:w-5933', 'accepted', true], ['eat:w-5933', 'refused', true]]);
  // tea-house: the agent's app stopped `walk:tea\ house` before it ran: a tool call, not an intent
  const tea = w.errands.find((e) => e.id === 'tea-house');
  assert.deepEqual([tea.notRun, tea.commands, tea.toolCalls, tea.stepsBeforeFirstIntent, tea.tries.length], [1, 2, 4, 2, 2]);
  const t = walkTable(w);
  assert.match(t, /\| sent \| 25 \|/);
  assert.match(t, /\*\*3 of 13\*\* \(23\.1 %\)/);
  assert.match(t, /\| act-word-ambiguous \| 3 \| 0 \| 0 \| `eat`, `sit`, `walk:w-1247 sit` \|/);
});

test('a wish and its retries: after a refusal of the same sort, or the same act again; else a new wish', () => {
  assert.deepEqual(tries(errand(['act walk:a', taken(1)], ['act sit:b', taken(2)])), ['wish accepted', 'wish accepted']);
  assert.deepEqual(tries(errand(['act sit', no('act-word-ambiguous')], ['look', { ok: true }], ['act sit:b --for m_1 --wait', taken(1)], ['act wave', taken(2)])), ['wish refused', 'retry accepted', 'wish accepted']);
  assert.deepEqual(tries(errand(['act walk:a sit:a', no('x')], ['act walk:a', taken(1)], ['act sit:a', taken(2)])), ['wish refused', 'retry accepted', 'retry accepted']);
  // words after a refused act are not a try at the act
  assert.deepEqual(tries(errand(['act walk:a', no('x')], ['say "hello"', { ok: true, sequence: 2, sent: true }], ['act walk:b', taken(3)])), ['wish refused', 'wish unanswered', 'retry accepted']);
  // a wish is never carried to the next errand
  const w = countWalk([errand(['act walk:a', no('x')]), errand(['act walk:a', taken(1)])]);
  assert.deepEqual(w.firstTry, { accepted: 1, of: 2, share: 0.5 });
});

test('accepted is the world\'s answer, not how it ended; only an answer counts in a rate', () => {
  assert.deepEqual(endOf({ ok: false, phase: 'refused', code: 'walk.stopped-short', receipt: { answers: [{ answer: 'accepted' }, { answer: 'refused', reason: 'walk.stopped-short' }] } }), { end: 'accepted', code: null, short: 'walk.stopped-short' });
  assert.equal(endOf({ ok: true, phase: 'running', stillRunning: true }).end, 'accepted');
  assert.equal(endOf({ ok: true, joined: 'ab-1' }).end, 'accepted');
  assert.equal(endOf({ ok: true, joined: false, pending: true }).end, 'unanswered');
  assert.equal(endOf({ ok: true, sequence: 4, sent: true }).end, 'unanswered');
  assert.deepEqual(endOf({ ok: false, code: 'stopped-locally', sent: false }), { end: 'refused', code: 'stopped-locally', short: null });
  // a later `receipt` settles a sent one, either way
  const sent = { ok: true, sequence: 4, sent: true };
  assert.deepEqual(tries(errand(['act walk:a', sent], ['receipt 4', { ok: true, receipt: { sequence: 4, answers: [{ answer: 'accepted' }] } }])), ['wish accepted']);
  const bad = errand(['act walk:a', sent], ['receipt 4', { ok: true, receipt: { sequence: 4, answers: [{ answer: 'refused', reason: 'not-permitted' }] } }]);
  assert.deepEqual([bad.tries[0].end, bad.tries[0].code], ['refused', 'not-permitted']);
  // neither an ack, a caption nor a stop is an intent; a refused one is still named
  const w = countWalk([errand(['ack m_1 "hi"', { ok: false, code: 'mail-closed' }], ['stop', { ok: true }], ['now "walking"', { ok: true }], ['act walk:a', sent])]);
  assert.deepEqual([w.intents, w.unanswered, w.firstTry.of, w.refusedShare], [1, 1, 0, null]);
  assert.match(walkTable(w), /not intents\): ack: mail-closed 1/);
});

test('the client\'s commands are read from a shell line as an agent writes it', () => {
  assert.deepEqual(shellCommands(`cd souls && node soul.mjs act sit:"fire circle" --wait 2>&1 | head -c 400; ls`), [['cd', 'souls'], ['node', 'soul.mjs', 'act', 'sit:fire circle', '--wait', '2>&1'], ['head', '-c', '400'], ['ls']]);
  assert.deepEqual(clientCommands(`/bin/zsh -lc 'node ~/.souls/soul.mjs act "walk:stone fountain" --wait'`), [['act', 'walk:stone fountain', '--wait']]);
  assert.deepEqual(clientCommands(`node soul.mjs ack m_1 "I'm here; it's \\"lovely\\"" --close done 2>&1`), [['ack', 'm_1', `I'm here; it's "lovely"`, '--close', 'done']]);
  assert.deepEqual(clientCommands('node soul.mjs --soul s_1 look; node soul.mjs Juniper act wave; cat skill.md'), [['look'], ['act', 'wave']]);
  assert.deepEqual(clientCommands('node eden-god.mjs place bench'), []);
  assert.deepEqual(asksOf(['act', 'dance', 'for=60', '--for', 'm_1', '--wait']), ['dance']);
});

test('a result answers the newest call with its id; the client\'s own log is whole where the agent cut the answer', () => {
  const twice = [call('item_1', 'node soul.mjs act walk:a', 'a'), result('item_1', no('x')), call('item_1', 'node soul.mjs act walk:b', 'b'), result('item_1', taken(2))];
  assert.deepEqual(logOf(twice).commands.map((c) => c.answer.ok), [false, true]);
  const cut = [call('t1', 'node soul.mjs act walk:a --wait | head -c 20', 'a'), result('t1', '{"ok":false,"sequence"')];
  assert.equal(countErrand({ id: 'x' }, logOf(cut)).tries[0].end, 'unanswered');
  const whole = countErrand({ id: 'x' }, logOf(cut, [{ words: ['act', 'walk:a', '--wait'], answer: no('not-permitted') }]));
  assert.deepEqual([whole.tries[0].end, whole.tries[0].code], ['refused', 'not-permitted']);
  // stopped before it ran: no intent. Cut off at the tool's time limit: sent, and nothing in the log answers it
  assert.deepEqual(tries(countErrand({ id: 'x' }, logOf([call('t1', 'node soul.mjs act walk:a'), result('t1', 'This command requires approval', true)]))), []);
  assert.deepEqual(tries(countErrand({ id: 'x' }, logOf([call('t1', 'node soul.mjs act walk:a'), result('t1', 'Command timed out after 2m', true)]))), ['wish unanswered']);
});
