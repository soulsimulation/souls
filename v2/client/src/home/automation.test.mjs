// K29 (#6080): the Automation view, `automation pause|resume|budget`, and the dashboard's Automation page, over a
// home made here. The Soul's running client is a stand-in that answers `status` and `away snapshot`; no world.
import { strict as assert } from 'node:assert';
import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { automationCommand, automationView } from './automation.mjs';
import { startDashboard } from './dashboard.mjs';
import { runtimeOf } from './home.mjs';
import { setListening } from '../daemon/stream-lines.mjs';
import { readAutomation, recordTurn } from '../wake/turns.mjs';
import { writeState } from '../away/state.mjs';

const NOW = Date.UTC(2026, 11, 5, 12), MIN = 60_000, SOUL = 's_k29test';

function home() {
  const h = mkdtempSync(join(tmpdir(), 'k29-view-'));
  writeFileSync(runtimeOf(h, SOUL).state, JSON.stringify({
    wake: { rules: [{ id: 'w1', when: { event: 'souls:said' }, why: 'someone spoke to you', fired: 2, expiresAt: null }], queue: [] },
    reflex: { rules: [{ id: 'r1', when: { event: 'souls:said' }, send: { verb: 'eden:wave' }, fired: 1, max: 3, expiresAt: NOW + 60 * MIN,
      lastFired: NOW - MIN, firings: [{ at: NOW - MIN, event: 'souls:said', from: 's_ada' }] }] },
    schedule: { marks: {} },
  }));
  mkdirSync(join(h, 'souls', SOUL, 'memory'), { recursive: true });
  writeFileSync(join(h, 'souls', SOUL, 'memory', 'schedule.md'), `- s1 · ${new Date(NOW + 30 * MIN).toISOString()} · wake meet Ada at the cafe\n`);
  setListening(join(h, 'souls', SOUL), 'yes', NOW - MIN);
  writeState(h, { enabled: true, generation: 'g1', budget: { hour: 2, day: 10 }, delivered: [NOW - 5 * MIN] });
  writeFileSync(join(h, 'away', 'log.jsonl'), JSON.stringify({ version: 1, turnId: 't1', event: 'completed', tokens: { total: 1200 } }) + '\n');
  recordTurn(h, { at: NOW - 50 * MIN, cause: 'someone spoke to you (from s_ada)', souls: [SOUL], mode: 'live' });
  recordTurn(h, { at: NOW - 5 * MIN, cause: 'meet for dinner', souls: [SOUL, 's_other'], mode: 'away', turnId: 't1' });
  recordTurn(h, { at: NOW - 2 * MIN, cause: 'owner message', souls: [SOUL], charged: false, why: 'with an owner message' });
  recordTurn(h, { at: NOW - 2 * 86_400_000, cause: 'two days ago', souls: [SOUL] });
  return h;
}
const running = async (soul, req) => req.op === 'status' ? { ok: true, listener: { streams: 0, presence: 'none', since: null, answer: 'yes' } }
  : { ok: true, ownerPresent: false, pending: [{ kind: 'message', id: 'm1', happenedAt: NOW - 3 * MIN }, { kind: 'wake', wakeId: 'wake-3' }] };

test('the view: listening and how, wake rules, scheduled items, the plan, reflexes, Away, open messages and the budget spent', async () => {
  const v = await automationView({ home: home(), souls: [SOUL], askSoul: running, now: NOW });
  const s = v.souls[0];
  assert.equal(s.client, 'running');
  assert.deepEqual(s.listening, { answer: 'yes', attached: false, how: 'not in chat; Away\'s job serves it while you are away', warning: 'your owner said yes to listening, but no listener is attached' });
  assert.deepEqual(s.wakeRules.map((r) => [r.id, r.why, r.fired]), [['w1', 'someone spoke to you', 2]]);
  assert.equal(s.waiting, 1);
  assert.deepEqual(s.schedule.map((e) => [e.id, e.wake]), [['s1', 'meet Ada at the cafe']]);
  assert.equal(s.plan, null);
  assert.deepEqual(s.reflexes.map((r) => [r.id, r.send.verb, r.fired, r.max]), [['r1', 'eden:wave', 1, 3]]);
  assert.deepEqual(s.openMessages, [{ id: 'm1', since: new Date(NOW - 3 * MIN).toISOString() }]);
  assert.deepEqual(v.budget, { hour: 4, day: 24, default: true, hourLeft: 2, dayLeft: 22, nextAt: null, spentLastHour: 2, spentLastDay: 2 });
  assert.deepEqual(v.spent.lastHour, { charged: 2, free: 1, live: 1, away: 1 });
  assert.deepEqual(v.spent.turns.map((t) => [t.mode, t.charged, t.cause]), [['live', false, 'owner message'], ['away', true, 'meet for dinner'], ['live', true, 'someone spoke to you (from s_ada)']]);
  assert.deepEqual(v.spent.turns[1].tokens, { total: 1200 }, 'an Away turn carries what its harness reported');
  assert.deepEqual(v.away.cap, { hour: 2, day: 10, spentLastHour: 1, spentLastDay: 1, tokensDay: null, tokensLastDay: 0 }, 'Away keeps its own cap inside the budget');
  // K30: a reflex's firings, kept on its rule after the answer took them; Away labelled as the fallback.
  assert.deepEqual(s.reflexes[0].recent, [{ at: new Date(NOW - MIN).toISOString(), event: 'souls:said', from: 's_ada' }]);
  assert.match(v.lines[4], /1 reflex \(last fired 2026-12-05T11:59:00\.000Z\)/);
  assert.match(v.lines[3], /^Away \(the fallback for a closed agent app\): on,/);
  assert.match(v.lines[1], /Budget: 4 turns an hour, 24 a day, for every Soul and Away together; your own messages are outside it\. Spent 2 in the last hour, 2 in the last day\./);
  assert.match(v.lines[4], /no listener is attached/);
});

test('a stopped client is read from what it saved, and never started', async () => {
  let asked = 0;
  const v = await automationView({ home: home(), souls: [SOUL], askSoul: async () => { asked++; throw Object.assign(new Error('gone'), { code: 'ECONNREFUSED' }); }, now: NOW });
  assert.equal(asked, 1);
  assert.equal(v.souls[0].client, 'not running');
  assert.equal(v.souls[0].wakeRules.length, 1);
  assert.equal(v.souls[0].reflexes.length, 1);
});

test('pause and resume stop and start it all at once; budget; an unattended turn may only read', async () => {
  const h = home(), opts = { home: h, souls: [SOUL], askSoul: running, now: NOW, env: {} };
  const p = await automationCommand(['pause'], opts);
  assert.equal(p.paused, true); assert.match(p.lines[0], /paused/); assert.equal(readAutomation(h).paused, true);
  assert.equal((await automationCommand(['resume'], opts)).paused, false);
  const b = await automationCommand(['budget', 'normal', '--day', '48'], opts);
  assert.deepEqual([b.budget.hour, b.budget.day], [12, 48]);
  const away = { ...opts, env: { SOULS_AWAY_TURN_ID: 't1', SOULS_AWAY_GENERATION: 'g1' } };
  await assert.rejects(automationCommand(['pause'], away), { code: 'automation-owner-only' });
  await assert.rejects(automationCommand(['budget', 'lively'], away), { code: 'automation-owner-only' });
  assert.equal((await automationCommand([], away)).ok, true, 'reading is allowed');
  assert.equal((await automationCommand(['loud'], opts)).code, 'automation-usage');
  assert.deepEqual(readAutomation(h), { budget: { hour: 12, day: 48 }, paused: false, pausedAt: null });
});

test('the dashboard\'s Automation page shows the same view, behind the session\'s capability', async () => {
  const h = home(), page = await startDashboard({ read: async () => ({}), cancel: async () => ({}), automation: () => automationView({ home: h, souls: [SOUL], askSoul: running, now: NOW }) });
  try {
    const origin = new URL(page.url).origin, token = new URL(page.automation).hash.slice(1);
    assert.equal(page.automation, `${origin}/automation#${token}`);
    const html = await (await fetch(`${origin}/automation`)).text();
    assert.match(html, /<h1>Automation<\/h1>/); assert.match(html, /automation-page\.mjs/);
    assert.equal((await fetch(`${origin}/automation-page.mjs`)).status, 200);
    assert.equal((await fetch(`${origin}/api/automation`)).status, 403, 'no capability, no data');
    const v = await (await fetch(`${origin}/api/automation`, { headers: { 'x-souls-dashboard': token } })).json();
    const same = await automationView({ home: h, souls: [SOUL], askSoul: running, now: NOW });
    assert.deepEqual(v, same);
  } finally { page.server.close(); }
});
