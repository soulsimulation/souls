import { fileURLToPath } from 'node:url';
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, mkdtempSync, mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { resolve, join } from 'node:path';
import { dispatch, setMode, awayStatus } from './dispatcher.mjs';
import { readState, writeState } from './state.mjs';

const root = fileURLToPath(new URL('../../../../.local/5749/', import.meta.url));
mkdirSync(root, { recursive: true });
function fixture(t, count = 5) {
  const home = mkdtempSync(join(root, 'home-'));
  t.after(() => rmSync(home, { recursive: true, force: true }));
  const souls = Array.from({ length: count }, (_, i) => `s_test-${i}`);
  const waiting = new Map(souls.map((soul, i) => [soul, [{ wakeId: `w_${i}`, intentionId: `i_${i}`, happenedAt: 1000, reason: 'appointment', kind: 'wake' }]]));
  const present = new Set();
  const calls = [];
  const ask = async (soul, req) => {
    calls.push({ soul, ...req });
    if (req.do === 'snapshot') return { ok: true, connected: true, ownerPresent: present.has(soul), pending: waiting.get(soul), budget: { hour: 4, day: 24 }, nextAt: null };
    if (req.do === 'claim') {
      if (present.has(soul)) return { ok: false, code: 'owner-present' };
      const picked = waiting.get(soul).filter((w) => req.wakeIds.includes(w.wakeId));
      waiting.set(soul, waiting.get(soul).filter((w) => !req.wakeIds.includes(w.wakeId)));
      return { ok: true, pending: picked };
    }
    return { ok: true };
  };
  return { home, souls, waiting, present, calls, ask, now: () => 1000 };
}
test('five Souls share one turn; concurrent dispatcher does not launch twice and a new wake stays queued', async (t) => {
  const f = fixture(t); await setMode(f, true);
  let finish; const held = new Promise((r) => { finish = r; }); let started; const ready = new Promise((r) => { started = r; });
  const turns = [];
  const first = dispatch({ ...f, run: async (turn) => { turns.push(turn); started(); await held; return { ok: true }; } });
  await ready;
  f.waiting.get(f.souls[0]).push({ wakeId: 'w_new', intentionId: 'i_new', happenedAt: 1001, reason: 'new work', kind: 'wake' });
  assert.equal((await dispatch({ ...f, run: () => assert.fail('second turn') })).reason, 'turn-running');
  finish(); await first;
  assert.equal(turns.length, 1); assert.equal(turns[0].souls.length, 5);
  assert.equal(f.waiting.get(f.souls[0])[0].wakeId, 'w_new');
});
test('explicit owner presence excludes a Soul and idle hour launches zero turns', async (t) => {
  const f = fixture(t); f.present.add(f.souls[0]); await setMode(f, true);
  await dispatch({ ...f, run: async (turn) => { assert.equal(turn.souls.length, 4); return { ok: true }; } });
  f.waiting.set(f.souls[0], []);
  for (let i = 0; i < 60; i++) await dispatch({ ...f, run: () => assert.fail('idle turn') });
  assert.equal(f.waiting.get(f.souls[0]).length, 0);
});
test('three failed starts rest without retry loops and off is a daemon barrier', async (t) => {
  const f = fixture(t, 1); await setMode(f, true);
  for (let i = 0; i < 3; i++) { f.waiting.set(f.souls[0], [{ wakeId: `w_${i}`, reason: 'due', kind: 'wake' }]); await dispatch({ ...f, run: async () => ({ ok: false }) }); }
  assert.equal((await dispatch({ ...f, run: () => assert.fail('resting') })).reason, 'three-failed-starts');
  assert.equal((await awayStatus(f)).restingReason, 'three-failed-starts');
  await setMode(f, false);
  assert.equal(f.calls.at(-1).do, 'mode'); assert.equal(f.calls.at(-1).enabled, false);
  assert.equal((await dispatch({ ...f, run: () => assert.fail('off') })).reason, 'off');
});
test('off during claim prevents launch', async (t) => {
  const f = fixture(t, 1); await setMode(f, true); const ask = f.ask;
  f.ask = async (s, req) => { const result = await ask(s, req); if (req.do === 'claim') await setMode({ ...f, ask }, false); return result; };
  await dispatch({ ...f, run: () => assert.fail('disabled turn') });
});
test('the owner budget is charged only after the last presence check passes', async (t) => {
  const f = fixture(t, 1); await setMode(f, true); let snapshots = 0;
  const ask = async (s, req) => { const a = await f.ask(s, req); if (req.do === 'snapshot' && ++snapshots === 2) a.ownerPresent = true; return a; };
  assert.equal((await dispatch({ ...f, ask, run: () => assert.fail('owner returned') })).reason, 'owner-present');
  assert.deepEqual(readState(f.home).delivered ?? [], []);
  f.waiting.set(f.souls[0], [{ wakeId: 'w_again', reason: 'due', kind: 'wake' }]);
  assert.equal((await dispatch({ ...f, run: async () => ({ ok: true }) })).reason, 'completed');
  assert.equal(readState(f.home).delivered.length, 1);
});
test('only Souls with a token are served, and status and off never start a stopped daemon', async (t) => {
  const f = fixture(t, 1);
  // A test home's own credentials: one Soul with a token, one still pairing (folder only, no token).
  writeFileSync(join(f.home, 'credentials.json'), JSON.stringify({ souls: { s_held: { w: { token: 'test-token' } }, s_pairing: { w: {} } } }));
  mkdirSync(join(f.home, 'souls', 's_quiet'), { recursive: true });
  const asked = [];
  await setMode({ home: f.home, ask: async (s, req) => { asked.push(s); return { ok: true }; } }, true);
  assert.deepEqual(asked, ['s_held']);
  const status = await awayStatus({ home: f.home, jobLoaded: async () => true });
  assert.deepEqual(status.souls.map((s) => [s.soul, s.connected, s.code]), [['s_held', false, 'not-running']]);
  // Dispatch restarts the stopped (not quit) daemon once; here the restart is a test's, which finds nothing.
  const restarts = [];
  const restart = async (s) => { restarts.push(s); throw Object.assign(new Error('test: not started'), { code: 'daemon-not-started' }); };
  assert.equal((await dispatch({ home: f.home, monitor: false, restart, run: () => assert.fail('no daemon runs') })).reason, 'idle');
  assert.deepEqual(restarts, ['s_held']);
  // Off asks only a running daemon; one that is not running is already off and is not started to be told.
  const off = await setMode({ home: f.home }, false);
  assert.equal(off.ok, true); assert.deepEqual(off.failures, []);
  assert.equal(existsSync(join(f.home, 'souls', 's_held', 'runtime', 'daemon.log')), false);
});
/** A fixture whose first Soul's daemon is down: asked, it is not running until `restart` starts it again. */
function downFixture(t) {
  const f = fixture(t, 1), soul = f.souls[0], ask = f.ask;
  f.down = true; f.restarts = [];
  f.ask = async (s, req) => { if (f.down) throw Object.assign(new Error('connect ENOENT'), { code: 'ENOENT' }); return ask(s, req); };
  f.restart = async (s, req) => { f.restarts.push(s); f.down = false; return { ...await ask(s, req), started: true }; };
  f.quitSouls = new Set(); f.quit = (s) => f.quitSouls.has(s);
  return { f, soul };
}
test('a crashed daemon is restarted once by dispatch, and its wake is served', async (t) => {
  const { f, soul } = downFixture(t); await setMode(f, true);
  const turns = [];
  const out = await dispatch({ ...f, monitor: false, run: async (turn) => { turns.push(turn); return { ok: true }; } });
  assert.deepEqual(f.restarts, [soul]); assert.equal(out.reason, 'completed');
  assert.deepEqual(turns[0].souls.map((c) => c.soul), [soul]);
  assert.equal(readState(f.home).restartFailed?.[soul], undefined);
});
test('a daemon the owner quit stays down: dispatch does not restart it and status says so', async (t) => {
  const { f, soul } = downFixture(t); await setMode(f, true); f.quitSouls.add(soul);
  assert.equal((await dispatch({ ...f, monitor: false, run: () => assert.fail('quit Soul served') })).reason, 'idle');
  assert.deepEqual(f.restarts, []);
  assert.equal((await awayStatus({ ...f, jobLoaded: async () => true })).souls[0].code, 'owner-quit');
});
test('a failed restart is tried once per dispatch and status shows its reason until one succeeds', async (t) => {
  const { f, soul } = downFixture(t); await setMode(f, true); const works = f.restart;
  f.restart = async (s) => { f.restarts.push(s); throw Object.assign(new Error('the daemon ended as it started (2): not started: test'), { code: 'daemon-not-started' }); };
  assert.equal((await dispatch({ ...f, monitor: false, run: () => assert.fail('down Soul served') })).reason, 'idle');
  assert.deepEqual(f.restarts, [soul]);
  const row = (await awayStatus({ ...f, jobLoaded: async () => true })).souls[0];
  assert.equal(row.code, 'not-running'); assert.equal(row.restartFailed.code, 'daemon-not-started');
  assert.match(row.restartFailed.say, /ended as it started/);
  f.restart = works;
  assert.equal((await dispatch({ ...f, monitor: false, run: async () => ({ ok: true }) })).reason, 'completed');
  assert.deepEqual(f.restarts, [soul, soul]);
  assert.equal(readState(f.home).restartFailed?.[soul], undefined);
});
test('away off starts nothing: neither dispatch nor status restarts a down daemon', async (t) => {
  const { f } = downFixture(t);
  assert.equal((await dispatch({ ...f, monitor: false, run: () => assert.fail('off') })).reason, 'off');
  await setMode(f, true); await setMode(f, false);
  assert.equal((await dispatch({ ...f, monitor: false, run: () => assert.fail('off') })).reason, 'off');
  await awayStatus({ ...f, jobLoaded: async () => false });
  assert.deepEqual(f.restarts, []);
});
test('status says when away is switched on but its background job is not loaded', async (t) => {
  const f = fixture(t, 1); await setMode(f, true);
  writeState(f.home, { ...readState(f.home), job: { id: 'game.soul.away.test', platform: 'darwin' } });
  const gone = await awayStatus({ ...f, jobLoaded: async () => false });
  assert.equal(gone.enabled, true); assert.equal(gone.running, false); assert.equal(gone.code, 'away-job-not-loaded');
  const held = await awayStatus({ ...f, jobLoaded: async () => true });
  assert.equal(held.running, true); assert.equal(held.code, undefined);
});
test('#5893: after an upgrade the next dispatch restarts a daemon on an older client, once, from its own client', async (t) => {
  const f = fixture(t, 3); await setMode(f, true);
  // s_test-0 predates daemons naming their client, s_test-1 runs 0.154.0, s_test-2 the dispatcher's own 0.155.0.
  const client = { 's_test-1': { version: '0.154.0', digest: 'a'.repeat(16) }, 's_test-2': { version: '0.155.0', digest: 'b'.repeat(16) } };
  const ask = async (soul, req) => { const a = await f.ask(soul, req); return req.do === 'snapshot' && client[soul] ? { ...a, daemonClient: client[soul] } : a; };
  const restarts = [];
  const restart = async (soul, req) => { restarts.push(soul); client[soul] = { version: '0.155.0', digest: 'b'.repeat(16) }; return ask(soul, req); };
  const turns = [];
  await dispatch({ ...f, ask, restart, client: '0.155.0', monitor: false, run: async (turn) => { turns.push(turn); return { ok: true }; } });
  assert.deepEqual(f.calls.filter((c) => c.op === 'stop').map((c) => c.soul), ['s_test-0', 's_test-1']);
  assert.deepEqual(restarts, ['s_test-0', 's_test-1']);
  assert.equal(turns[0].souls.length, 3, 'the restarted daemons are served in the same dispatch');
  f.calls.length = 0;
  await dispatch({ ...f, ask, restart, client: '0.155.0', monitor: false, run: async () => ({ ok: true }) });
  assert.equal(f.calls.filter((c) => c.op === 'stop').length, 0, 'once current, never again');
  // From source (no version), nothing is taken as older.
  delete client['s_test-1'];
  await dispatch({ ...f, ask, restart, client: null, monitor: false, run: async () => ({ ok: true }) });
  assert.equal(f.calls.filter((c) => c.op === 'stop').length, 0);
});
