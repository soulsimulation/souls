// #7213: the Claude Code arm's own reading of a turn, and its owner's script. No world, no model.
import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { byHour, commandsOf, followed, handText, ms, ownerScript, table, turnRow } from './claude-code.mjs';

const bash = (command, at) => ({ type: 'assistant', _at: at, message: { content: [{ type: 'tool_use', name: 'Bash', input: { command } }], usage: { input_tokens: 2, cache_creation_input_tokens: 100, cache_read_input_tokens: 40000 } } });
const result = { type: 'result', result: 'ok', num_turns: 3, total_cost_usd: 0.05, usage: { input_tokens: 6, cache_creation_input_tokens: 900, cache_read_input_tokens: 120000, output_tokens: 300 } };

test('the owner writes at 0 and every 30 minutes for 8 hours: 16 messages', () => {
  const s = ownerScript(ms('8h'), ms('30m'));
  assert.equal(s.length, 16);
  assert.deepEqual([s[0].at, s[1].at, s.at(-1).at], [0, 30 * 6e4, 450 * 6e4]);
  assert.ok(s.every((m) => typeof m.text === 'string' && typeof m.act === 'boolean'));
});

test('a turn row: tokens in, cache read, cost, seconds to the first command, an asked act in one call', () => {
  const events = [{ type: 'system', subtype: 'init' }, bash('node ~/souls/soul.mjs look', 4200), bash("node ~/souls/soul.mjs act 'sit:a' 'sit:b' --for m1", 9000), result];
  const row = turnRow({ events, result, ms: 15000, answered: true }, { at: 61 * 6e4, kind: 'message', asked: true, lines: [{ kind: 'mail', id: 'm1' }] });
  assert.equal(row.hour, 2);
  assert.equal(row.tokensIn, 6 + 900 + 120000);
  assert.equal(row.cacheRead, 120000);
  assert.equal(row.context, 40102);
  assert.equal(row.usd, 0.05);
  assert.equal(row.firstCommandS, 4.2);
  assert.equal(row.oneCall, true);
  assert.equal(row.followed, true);
  assert.equal(row.compacted, 0);
});

test('the rules: chained commands, a sleep, a listener of its own and two act calls are each named', () => {
  assert.deepEqual(followed(commandsOf([bash('node ~/souls/soul.mjs look && node ~/souls/soul.mjs find bench')])).why, ['chained']);
  assert.deepEqual(followed(commandsOf([bash('sleep 30')])).why, ['sleep', 'not the client']);
  assert.deepEqual(followed(commandsOf([bash('node ~/souls/soul.mjs next')])).why, ['ran next']);
  assert.deepEqual(followed(commandsOf([bash('node ~/souls/soul.mjs act a'), bash('node ~/souls/soul.mjs act b')]), { asked: true }).why, ['2 act calls']);
  assert.equal(followed(commandsOf([bash('node ~/souls/soul.mjs say "hi; there | you"')])).ok, true, 'quoted words are not chaining');
});

test('a compaction is counted, and the turns after it are judged apart in the hour table', () => {
  const rows = [
    { hour: 1, kind: 'message', asked: true, oneCall: true, followed: true, tokensIn: 10, cacheRead: 5, context: 9, usd: 0.1, firstCommandS: 3, compacted: 0 },
    { hour: 1, kind: 'wake', asked: false, oneCall: null, followed: true, tokensIn: 20, cacheRead: 15, context: 19, usd: 0.2, firstCommandS: 5, compacted: 1 },
    { hour: 2, kind: 'message', asked: true, oneCall: false, followed: false, tokensIn: 30, cacheRead: 25, context: 29, usd: 0.3, firstCommandS: null, compacted: 0 },
  ];
  const h = byHour(rows);
  assert.deepEqual(h.map((x) => [x.hour, x.turns, x.wakes, x.oneCall, x.followed, x.compactions, x.afterCompaction]), [[1, 2, 1, '1/1', '2/2', 1, ''], [2, 1, 0, '0/1', '0/1', 0, '0/1']]);
  assert.equal(h[0].usd, 0.3);
  assert.match(table(rows), /^\| hour \| turns/);
});

test('the first turn carries the app\'s one instruction; later turns only the lines', () => {
  const l = [{ kind: 'mail', id: 'm1', text: 'hi' }];
  assert.match(handText(l, true), /do not start `next`/);
  assert.doesNotMatch(handText(l), /do not start/);
  assert.match(handText(l), /"id":"m1"/);
});
