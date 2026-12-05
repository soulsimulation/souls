// K29 (#6080): one turn budget for the home. Two Souls' wakes, Away's turns and the pause, over one list; no world.
import { strict as assert } from 'node:assert';
import { mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { Wakes } from './wake.mjs';
import { budgetOf, readAutomation, readTurns, recordTurn, setAutomation } from './turns.mjs';
import { Away } from '../daemon/away.mjs';

const MIN = 60_000, HOUR = 3_600_000, T0 = Date.UTC(2026, 11, 5, 12);
const homeDir = () => mkdtempSync(join(tmpdir(), 'k29-'));
const fire = (w, why, at) => w.merge([{ rule: why, why, count: 1, at }]);

test('one budget for the home: two Souls\' deliveries count on one list, 4 an hour by default', () => {
  const home = homeDir(), a = new Wakes('s_a', { home }), b = new Wakes('s_b', { home });
  for (let k = 0; k < 3; k++) { fire(a, `a${k}`, T0 + k); assert.equal(a.deliver(T0 + k).length, 1); a.confirm(); }
  fire(b, 'b0', T0 + 10); assert.equal(b.deliver(T0 + 10).length, 1, 'the fourth turn, from the other Soul');
  fire(b, 'b1', T0 + 11); assert.equal(b.deliver(T0 + 11).length, 0, 'the fifth waits, whichever Soul');
  fire(a, 'a3', T0 + 12); assert.equal(a.deliver(T0 + 12).length, 0);
  assert.equal(b.nextFree(T0 + 11), T0 + HOUR, 'free again an hour after the first');
  assert.equal(a.deliver(T0 + HOUR).length, 1, 'then it is handed');
  const rows = readTurns(home);
  assert.deepEqual(rows.map((r) => [r.souls[0], r.mode, r.charged]), [['s_a', 'live', true], ['s_a', 'live', true], ['s_a', 'live', true], ['s_b', 'live', true], ['s_a', 'live', true]]);
  assert.equal(rows[3].cause, 'b0', 'each row says what caused it');
  const v = b.view(T0 + HOUR).budget;
  assert.deepEqual([v.hour, v.day, v.home, v.deliveredLast24h], [4, 24, true, 5]);
});

test('a delivery that holds an owner\'s message is free, and a turn that found nothing is counted, never charged', () => {
  const home = homeDir(), w = new Wakes('s_a', { home });
  for (let k = 0; k < 6; k++) { fire(w, `x${k}`, T0 + k); assert.equal(w.deliver(T0 + k, { charge: false }).length, 1); w.confirm(); }
  recordTurn(home, { at: T0 + 7, cause: 'a wait reached its time limit', souls: ['s_a'], charged: false, why: 'found nothing' });
  const b = budgetOf(readAutomation(home), readTurns(home), T0 + 8);
  assert.deepEqual([b.spentLastHour, b.hourLeft], [0, 4]);
  assert.equal(readTurns(home).length, 7, 'all seven are listed');
  assert.equal(readTurns(home)[0].why, 'with an owner message');
});

test('the budget: named levels, at most 60 an hour and 1440 a day, no unlimited, and never set by an unattended turn', () => {
  const home = homeDir(), w = new Wakes('s_a', { home });
  assert.deepEqual(readAutomation(home).budget, { hour: 4, day: 24, default: true });
  w.op({ do: 'budget', hour: 'lively' }, T0);
  assert.deepEqual(readAutomation(home).budget, { hour: 60, day: 60 }, 'a day limit always stands, raised to the hour');
  w.op({ do: 'budget', hour: 12, day: 100 }, T0);
  assert.deepEqual(readAutomation(home).budget, { hour: 12, day: 100 });
  assert.throws(() => w.op({ do: 'budget', hour: 'unlimited' }, T0), { code: 'budget-unlimited-gone' });
  assert.throws(() => w.op({ do: 'budget', hour: 61 }, T0), { code: 'budget-not-a-budget' });
  assert.throws(() => w.op({ do: 'budget', hour: 4, day: 1441 }, T0), { code: 'budget-day-not-a-count' });
  assert.throws(() => w.op({ do: 'budget', hour: 'quiet', away: { turnId: 't', generation: 'g' } }, T0), { code: 'automation-owner-only' });
  assert.throws(() => setAutomation(home, { paused: true }, { unattended: true }), { code: 'automation-owner-only' });
  assert.deepEqual(readAutomation(home).budget, { hour: 12, day: 100 }, 'nothing changed by the refusals');
});

test('pause holds every wake, reflex, scheduled act and Away turn; the owner\'s own act passes; resume hands what waited', () => {
  const home = homeDir(), wakes = new Wakes('s_a', { home });
  const mode = { enabled: true, generation: 'g1' };
  const a = new Away({ state: {}, wakes, save: () => {}, barrier: () => mode, mail: () => [], now: () => T0 });
  fire(wakes, 'meet for dinner', T0);
  setAutomation(home, { paused: true }, { now: T0 }); wakes.turns.read = null;
  assert.deepEqual(wakes.deliver(T0, { charge: false }), [], 'not even a free delivery while paused');
  assert.equal(wakes.due(T0), false);
  assert.equal(wakes.nextFree(T0), T0 + 1000, 'looked at again each second');
  assert.throws(() => a.authorize(null, true), { code: 'automation-paused' }, 'a reflex or a scheduled act');
  assert.equal(a.authorize(null, false), true, 'the owner\'s own act');
  assert.throws(() => a.op({ do: 'claim', generation: 'g1', turnId: 't1', wakeIds: ['wake-1'] }), { code: 'automation-paused' });
  assert.equal(a.op({ do: 'snapshot' }).restingReason, 'automation-paused');
  setAutomation(home, { paused: false }); wakes.turns.read = null;
  a.presence({ do: 'claim', sessionId: 'owner' });
  assert.equal(a.ownerWakes().length, 1, 'resumed: handed within the budget');
  assert.equal(readTurns(home).length, 1);
});

test('an Away turn is charged to the same list, so live turns and Away together stay within the one budget', () => {
  const home = homeDir(), wakes = new Wakes('s_a', { home });
  const mode = { enabled: true, generation: 'g1' };
  const a = new Away({ state: {}, wakes, save: () => {}, barrier: () => mode, mail: () => [], now: () => T0 });
  for (let k = 0; k < 4; k++) recordTurn(home, { at: T0 - k * MIN, cause: 'wake', souls: ['s_a', 's_b'], mode: 'away', charged: true, turnId: `t${k}` });
  fire(wakes, 'meet for dinner', T0);
  assert.equal(a.ownerWakes().length, 0, 'a live delivery waits once Away spent the hour');
  const claimed = a.op({ do: 'claim', generation: 'g1', turnId: 't9', wakeIds: [wakes.queue[0].wakeId] });
  assert.deepEqual(claimed.pending, [], 'and so does another Away turn');
});
