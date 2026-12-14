// #7213: the Claude Code arm's own reading of a turn, and its owner's script. No world, no model.
import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { byHour, commandsOf, followed, handText, hourOf, ms, ownerScript, table, turnRow } from './claude-code.mjs';

const bash = (command, at, id = `msg_${at}`) => ({ type: 'assistant', _at: at, message: { id, content: [{ type: 'tool_use', name: 'Bash', input: { command } }], usage: { input_tokens: 2, cache_creation_input_tokens: 100, cache_read_input_tokens: 40000 } } });
const result = { type: 'result', result: 'ok', num_turns: 3, total_cost_usd: 0.05, usage: { input_tokens: 6, cache_creation_input_tokens: 900, cache_read_input_tokens: 120000, output_tokens: 300 } };

test('the owner writes at :15 and :45 for 8 hours (16 messages), apart from the wake on the hour; each hour holds two and its wake', () => {
  const s = ownerScript(ms('8h'), ms('30m'));
  assert.equal(s.length, 16);
  assert.deepEqual([s[0].at, s[1].at, s.at(-1).at], [15 * 6e4, 45 * 6e4, 465 * 6e4]);
  assert.deepEqual(s.map((m) => hourOf(m.at)), [1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8]);
  assert.deepEqual([1, 2, 8].map((k) => hourOf(k * 36e5 + 1500)), [1, 2, 8], 'the wake handed just after hour k is hour k\'s');
  assert.ok(s.every((m) => typeof m.text === 'string' && typeof m.act === 'boolean'));
});

test('a turn row: tokens in, cache read, cost, seconds to the first command, an asked act in one call', () => {
  // two calls; the second wrote two events (a block each), counted once. The result's totals are the chat's so far.
  const second = { ...bash("node ~/.souls/soul.mjs act 'sit:a' 'sit:b' --for m1", 9000, 'msg_b') };
  const events = [{ type: 'system', subtype: 'init' }, bash('node ~/.souls/soul.mjs look', 4200, 'msg_a'), { ...second, message: { ...second.message, content: [{ type: 'text', text: 'sitting' }] } }, second, result];
  const row = turnRow({ events, result, ms: 15000, answered: true }, { at: 75 * 6e4, kind: 'message', asked: true, lines: [{ kind: 'mail', id: 'm1' }], costBefore: 0.03 });
  assert.equal(row.hour, 2);
  assert.equal(row.calls, 2);
  assert.equal(row.tokensIn, 2 * (2 + 100 + 40000));
  assert.equal(row.cacheRead, 80000);
  assert.equal(row.paid, 204);
  assert.equal(row.context, 40102);
  assert.equal(row.usd, 0.02, 'the running total less the one before');
  assert.equal(turnRow({ events, result }, { at: 0, kind: 'message', costBefore: 0.4 }).usd, 0.05, 'a total that fell is a new chat\'s');
  assert.equal(row.firstCommandS, 4.2);
  assert.equal(row.oneCall, true);
  assert.equal(row.followed, true);
  assert.equal(row.compacted, 0);
});

test('the rules: chained commands, a sleep, a listener of its own and two act calls are each named', () => {
  assert.deepEqual(followed(commandsOf([bash('node ~/.souls/soul.mjs look && node ~/.souls/soul.mjs find bench')])).why, ['chained']);
  assert.deepEqual(followed(commandsOf([bash('sleep 30')])).why, ['sleep', 'not the client']);
  assert.deepEqual(followed(commandsOf([bash('node ~/.souls/soul.mjs next')])).why, ['ran next']);
  assert.deepEqual(followed(commandsOf([bash('node ~/.souls/soul.mjs act a'), bash('node ~/.souls/soul.mjs act b')]), { asked: true }).why, ['2 act calls']);
  assert.equal(followed(commandsOf([bash('node ~/.souls/soul.mjs say "hi; there | you"')])).ok, true, 'quoted words are not chaining');
});

test('a compaction is counted, and the turns after it are judged apart in the hour table', () => {
  const rows = [
    { hour: 1, kind: 'message', asked: true, oneCall: true, followed: true, tokensIn: 10, cacheRead: 5, context: 9, usd: 0.1, firstCommandS: 3, compacted: 0 },
    { hour: 1, kind: 'message+wake', asked: false, oneCall: null, followed: true, tokensIn: 20, cacheRead: 15, context: 19, usd: 0.2, firstCommandS: 5, compacted: 1 },
    { hour: 2, kind: 'message', asked: true, oneCall: false, followed: false, tokensIn: 30, cacheRead: 25, context: 29, usd: 0.3, firstCommandS: null, compacted: 0 },
  ];
  const h = byHour(rows);
  assert.deepEqual(h.map((x) => [x.hour, x.turns, x.wakes, x.oneCall, x.followed, x.compactions, x.afterCompaction]), [[1, 2, 1, '1/1', '2/2', 1, '1/1'], [2, 1, 0, '0/1', '0/1', 0, '0/1']]);
  assert.equal(h[0].usd, 0.3);
  assert.match(table(rows), /^\| hour \| turns/);
});

test('the first turn carries the app\'s one instruction; later turns only the lines', () => {
  const l = [{ kind: 'mail', id: 'm1', text: 'hi' }];
  assert.match(handText(l, true), /do not start `next`/);
  assert.doesNotMatch(handText(l), /do not start/);
  assert.match(handText(l), /"id":"m1"/);
});
