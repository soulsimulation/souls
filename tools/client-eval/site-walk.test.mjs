// The errand walk's site mode (#8124): its money, its names, what counts as done, and that a seat whose own app refuses
// gets nothing typed back and is in no count. A fake `claude` stands in for the app; no model, no world.
import { after, test } from 'node:test';
import assert from 'node:assert/strict';
import { chmodSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { LOOK_AGAIN, PROCESS_USD, WALK, costOf, doneOf, pastedLine, purse, renderWalk, settle, siteWalk, walkNames, walkSeat } from './site-walk.mjs';

const made = [];
after(() => { for (const d of made) rmSync(d, { recursive: true, force: true }); });
const tmp = () => { const d = mkdtempSync(join(tmpdir(), 'site-walk-')); made.push(d); return d; };
const silent = { log: () => {}, sleep: async () => {} };

test('the purse starts no process that could pass the cap, and counts a cut one in full', () => {
  const p = purse(2, 0.75);
  assert.equal(p.take(), true); assert.equal(p.take(), true); assert.equal(p.take(), false);
  p.put(0.1); p.put(null);
  assert.equal(p.spent, 0.85); assert.equal(p.take(), true); assert.equal(p.take(), false);
});

test('a seat costs its process\'s last running total; none reported is null', () => {
  assert.equal(costOf([{ type: 'result', total_cost_usd: 0.1 }, { type: 'result', total_cost_usd: 0.3 }]), 0.3); assert.equal(costOf([]), null);
});

test('done is read from the Soul\'s own client; a refused or cut-short act is not done', () => {
  const e = (id) => WALK.find((x) => x.id === id);
  assert.equal(doneOf(e('bench'), { look: { seat: { kind: 'eden:bench' } } }).done, true);
  assert.equal(doneOf(e('bench'), { look: { doing: 'standing' } }).done, false);
  const ends = (x) => ({ ends: [{ asks: ['climb:ladder'], short: null, going: false, ...x }] });
  assert.equal(doneOf(e('ladder'), ends()).done, true);
  assert.equal(doneOf(e('ladder'), ends({ short: 'walk.blocked' })).done, false);
  assert.equal(doneOf(e('ladder'), ends({ going: true })).done, false, 'on its way is not done');
  assert.equal(doneOf(e('ladder'), {}).done, false);
  for (const id of ['hello', 'see', 'chess']) assert.equal(doneOf(e(id), {}).done, null, 'a script does not judge it');
});

test('the driver claims no approval it cannot see, and names one Soul an errand', () => {
  assert.doesNotMatch(LOOK_AGAIN, /I approved|I have approved/i);
  assert.deepEqual(walkNames('Errand-1214', WALK).slice(0, 2), ['Errand-1214-1', 'Errand-1214-2']);
  assert.equal(pastedLine('https://soul.game/w/eden', 'X'), 'Read https://soul.game/w/eden/instructions.md and make me a Soul named X in Eden.');
});

test('a walk without a cap or a name prefix does not start', async () => {
  await assert.rejects(siteWalk({ site: 'local', names: 'Errand-1' }), /--max-usd/);
  await assert.rejects(siteWalk({ site: 'local', 'max-usd': '1' }), /--names/);
});

test('a seat its own app refuses gets nothing typed back, starts one process and is in no count', async () => {
  const dir = tmp(), bin = join(dir, 'fake-claude'), log = join(dir, 'lines.txt');
  writeFileSync(bin, `#!/usr/bin/env node
process.stdin.on('data', (d) => { require('node:fs').appendFileSync(${JSON.stringify(log)}, d); go(); });
const out = (e) => process.stdout.write(JSON.stringify({ session_id: 's-walk-refused', ...e }) + '\\n');
const go = () => {
out({ type: 'system', subtype: 'init' });
out({ type: 'assistant', message: { content: [{ type: 'tool_use', id: 't1', name: 'Bash', input: { command: 'node ~/.souls/soul.mjs pair' } }] } });
out({ type: 'user', message: { content: [{ type: 'tool_result', tool_use_id: 't1', is_error: true, content: 'Permission for this action has been denied. Reason: [Undermining Oversight] x' }] } });
};
`);
  chmodSync(bin, 0o755);
  const money = purse(3), row = await walkSeat({ errand: WALK[0], name: 'Errand-1', world: 'https://world.test/w/eden', dir, bin, money, ...silent });
  assert.equal(row.measured, false); assert.equal(row.refused.by, 'safety'); assert.match(row.why, /Undermining Oversight/);
  assert.equal(readFileSync(log, 'utf8').trim().split('\n').length, 1);
  assert.equal(money.spent, PROCESS_USD);   // it was cut, so its cost is unknown: counted in full
  assert.match(renderWalk([row], { site: 'x', client: '1', spent: 0, maxUsd: 3 }), /0 measured of 1 started/);
});

test('a Soul still on its way is looked at again until it is there; its acts are read to their end', async () => {
  let n = 0;
  const bench = WALK.find((x) => x.id === 'bench');
  const act = (w) => ({ commands: [{ ran: true, words: ['act', w], answer: { sequence: 2, phase: 'running', receipt: { going: true, answers: [{ answer: 'accepted' }] } } }] });
  const seen = await settle({ errand: bench, log: () => act('sit:bench'), cli: async (w) => (w === 'look' ? (++n < 3 ? { doing: 'walking' } : { seat: { kind: 'eden:bench' } }) : null), sleep: async () => {} });
  assert.equal(n, 3); assert.equal(doneOf(bench, { look: seen.look }).done, true);
});
