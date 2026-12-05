// K25 (#6076): the kit's parts that need no world: the result table, and the reference harness's turn loop against a
// scripted `next` (the world run is `kit.mjs run`).
import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { COLUMNS, table } from './kit.mjs';
import { makeHarness } from './script.mjs';

test('the result is a short table: harness, version, recipe, date and idle length, then one row per step', () => {
  const t = table({ harness: 'script', version: 'reference', recipe: 'B', date: '2026-12-05', idleMs: 120_000,
    rows: [{ step: '2 message', pass: true, startS: 0.4, closeS: 0.9, closedTwice: 0 }, { step: '9 wake budget', pass: null, note: 'not run: a | b' }] });
  const lines = t.split('\n');
  assert.equal(lines[0], 'harness script reference · recipe B · 2026-12-05 · idle 120 s');
  assert.equal(lines[2], `| ${COLUMNS.join(' | ')} |`);
  assert.equal(lines[4], '| 2 message | pass | 0.4 | 0.9 |  |  | 0 |  |  |');
  assert.equal(lines[5], '| 9 wake budget |  |  |  |  |  |  |  | not run: a / b |');
});

test('the reference harness: serves a message with one ack, takes the rest with look, runs next again, stops on 4', async () => {
  const exits = [
    { code: 3, lines: [] },
    { code: 0, lines: [{ kind: 'mail', id: 'm1', text: 'hi' }, { kind: 'called', words: 'Wren' }] },
    { code: 0, lines: [{ kind: 'invite', what: 'offered' }] },
    { code: 4, lines: [{ kind: 'stopped', why: 'listening-off' }] },
  ];
  const ran = [], turns = [];
  const command = async (words) => { ran.push(words[0]); return words[0] === 'next' ? exits.shift() : { code: 0, lines: [{ ok: true }] }; };
  const h = await makeHarness({ seat: { soul: 's_w' }, turns, command });
  await h.start();
  for (let k = 0; k < 50 && !h.stopped; k++) await new Promise((ok) => setTimeout(ok, 5));
  assert.deepEqual(ran, ['next', 'next', 'ack', 'next', 'look', 'next']);
  assert.deepEqual(turns.map((t) => t.closed), [['m1'], []]);
  assert.equal(h.stopped.code, 4);
});
