// #5889: the owner's Away settings: budget, quiet hours, turn limit, model per harness, skip.
import { fileURLToPath } from 'node:url';
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { EventEmitter } from 'node:events';
import { mkdtempSync, mkdirSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { awayCommand } from './away.mjs';
import { awayStatus, dispatch, setMode } from './dispatcher.mjs';
import { ownerBudget, quietUntil } from './budget.mjs';
import { readState, writeState } from './state.mjs';
import { settingsLine } from '../home/inbox-review.mjs';

const root = fileURLToPath(new URL('../../../../.local/5889/', import.meta.url)); mkdirSync(root, { recursive: true });
function fixture(t, souls = ['s_a', 's_b']) {
  const home = mkdtempSync(join(root, 'home-')); t.after(() => rmSync(home, { recursive: true, force: true }));
  const pending = Object.fromEntries(souls.map((s) => [s, [{ wakeId: `w_${s}`, kind: 'wake', reason: 'appointment', happenedAt: 0 }]]));
  const asked = [];
  const ask = async (soul, req) => {
    asked.push({ soul, ...req });
    if (req.do === 'snapshot') return { ok: true, ownerPresent: false, pending: pending[soul] };
    if (req.do === 'claim') return { ok: true, pending: pending[soul].filter((w) => req.wakeIds.includes(w.wakeId)) };
    return { ok: true };
  };
  return { home, souls, ask, asked, pending, monitor: false, jobLoaded: async () => true };
}
const at = (h, m) => new Date(2026, 11, 4, h, m).getTime(); // this computer's local time

test('each setting is checked, saved, shown in status and kept across away off and on; unset, the defaults hold', async (t) => {
  const f = fixture(t), run = (...a) => awayCommand(a, f);
  assert.deepEqual((await awayStatus(f)).settings, { budget: { hour: 4, day: 24, default: true }, costCap: null, quiet: null, turnLimitMin: 20, models: {}, skip: [] });
  for (const bad of [['budget', '5'], ['budget', '5', '2'], ['budget', '61', '100'], ['quiet', '22-7'], ['quiet', '07:00-07:00'], ['limit', '0'], ['limit', '61'], ['model', 'x y', '--harness', 'claude'], ['model', 'opus'], ['skip', '--soul', 's_nobody'], ['skip']])
    assert.equal((await run(...bad)).ok, false, bad.join(' '));
  assert.equal((await awayCommand(['budget', '60', '1440'], { ...f, env: { SOULS_AWAY_TURN_ID: 't', SOULS_AWAY_GENERATION: 'g' } })).code, 'away-owner-only', 'an away turn cannot raise its own budget');
  assert.equal((await run('budget', '2', '10')).ok, true);
  assert.equal((await run('quiet', '22:00-07:00')).ok, true);
  assert.equal((await run('limit', '5')).ok, true);
  assert.equal((await run('model', 'some-model-1', '--harness', 'claude')).ok, true);
  assert.equal((await run('skip', '--soul', 's_b')).ok, true);
  const want = { budget: { hour: 2, day: 10 }, costCap: null, quiet: { from: '22:00', to: '07:00' }, turnLimitMin: 5, models: { claude: 'some-model-1' }, skip: ['s_b'] };
  assert.deepEqual((await awayStatus(f)).settings, want);
  await setMode(f, true); await setMode(f, false); await setMode(f, true);
  assert.deepEqual((await awayStatus(f)).settings, want, 'away off and on keep them');
  assert.equal((await run('budget', 'default')).ok, true); assert.equal((await run('quiet', 'off')).ok, true);
  assert.equal((await run('model', 'default', '--harness', 'claude')).ok, true); assert.equal((await run('limit', 'default')).ok, true); assert.equal((await run('skip', 'off', '--soul', 's_b')).ok, true);
  const back = (await awayStatus(f)).settings;
  assert.deepEqual(back.budget, { hour: 4, day: 24, default: true }); assert.equal(back.quiet, null); assert.deepEqual(back.models, {}); assert.deepEqual(back.skip, []);
  assert.equal(settingsLine(want), ' · Settings: 2 an hour, 10 a day, quiet 22:00-07:00, turns up to 5 min, claude model some-model-1, skipping s_b');
  assert.equal(settingsLine(back), ' · Settings: 4 an hour, 24 a day');
});

test('quiet hours hold wakes, across midnight, until they end; owner messages are still served', async (t) => {
  assert.equal(quietUntil({ from: '22:00', to: '07:00' }, at(23, 30)), at(7, 0) + 86_400_000);
  assert.equal(quietUntil({ from: '22:00', to: '07:00' }, at(6, 59)), at(7, 0));
  assert.equal(quietUntil({ from: '22:00', to: '07:00' }, at(7, 0)), null);
  assert.equal(quietUntil({ from: '09:00', to: '17:00' }, at(12, 0)), at(17, 0));
  assert.deepEqual(ownerBudget({ quiet: { from: '22:00', to: '07:00' } }, at(23, 0)).restingReason, 'quiet-hours');
  assert.equal(ownerBudget({}, at(23, 0)).restingReason, null);
  const f = fixture(t, ['s_a']); await setMode(f, true);
  writeState(f.home, { ...readState(f.home), quiet: { from: '22:00', to: '07:00' } });
  const turns = [];
  await dispatch({ ...f, now: () => at(23, 0), run: async (turn) => { turns.push(turn); return { ok: true }; } });
  assert.equal(turns.length, 0, 'a wake waits for the morning');
  assert.ok(f.asked.some((r) => r.do === 'resting' && r.reason === 'quiet-hours'));
  f.pending.s_a = [{ wakeId: 'm_1', kind: 'message', reason: 'owner message', happenedAt: 0 }];
  await dispatch({ ...f, now: () => at(23, 5), run: async (turn) => { turns.push(turn); return { ok: true }; } });
  assert.equal(turns.length, 1, 'an owner message is served in quiet hours');
  f.pending.s_a = [{ wakeId: 'w_2', kind: 'wake', reason: 'appointment', happenedAt: 0 }];
  await dispatch({ ...f, now: () => at(7, 1), run: async (turn) => { turns.push(turn); return { ok: true }; } });
  assert.equal(turns.length, 2, 'after quiet hours the wake is served');
});

test('a skipped Soul is left out of away turns; the owner budget is the one set; the model reaches the harness', async (t) => {
  const f = fixture(t); await setMode(f, true);
  await awayCommand(['skip', '--soul', 's_b'], f);
  f.asked.length = 0;
  const turns = [];
  await dispatch({ ...f, run: async (turn) => { turns.push(turn); return { ok: true }; } });
  assert.deepEqual(turns[0].souls.map((c) => c.soul), ['s_a']);
  assert.equal(f.asked.some((r) => r.soul === 's_b'), false);
  await awayCommand(['budget', '1', '1'], f);
  f.pending.s_a = [{ wakeId: 'w_x', kind: 'wake', reason: 'appointment', happenedAt: 0 }];
  await dispatch({ ...f, run: async (turn) => { turns.push(turn); return { ok: true }; } });
  assert.equal(turns.length, 1, 'one wake turn a day, and it was taken');
  // The model per harness, as the away job's dispatch runs it.
  writeState(f.home, { ...readState(f.home), harness: 'codex', command: '/bin/codex-stand-in', models: { codex: 'some-codex-model' }, budget: { hour: 4, day: 24 }, delivered: [] });
  let args;
  const spawnAgent = (_f, a) => { args = a; const c = new EventEmitter(); setImmediate(() => { c.emit('spawn'); c.emit('exit', 0); }); return c; };
  await awayCommand(['dispatch'], { ...f, script: 'cli.mjs', spawnAgent });
  assert.deepEqual(args.slice(0, 4), ['exec', '--json', '-m', 'some-codex-model']);
});
