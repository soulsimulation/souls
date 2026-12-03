import { fileURLToPath } from 'node:url';
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, rmSync } from 'node:fs';
import { resolve, join } from 'node:path';
import { dispatch, setMode, awayStatus } from './dispatcher.mjs';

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
