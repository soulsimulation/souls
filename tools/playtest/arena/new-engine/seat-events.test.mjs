// E401.3's two events (#5442): who and when from the seed alone, each once, and the relay that cuts one client off. The
// relay's test opens loopback connections inside this process. No world runs here.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createConnection, createServer } from 'node:net';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { REPO_ROOT } from '../../../lib/paths.mjs';
import { WAIT_MOST } from '../../../../v2/client/src/daemon/reconnect.mjs';
import { CASES, settings } from './strangers.mjs';
import { AWAY, MOST, WINDOW, eventsMissing, gapFault, gapsOf, gate, planEvents, runEvents } from './seat-events.mjs';

const SRC = readFileSync(new URL('./seat-events.mjs', import.meta.url), 'utf8');
const code = SRC.split('\n').filter((l) => !/^\s*(\/\/|\*|\/\*)/.test(l)).join('\n');

test('the seed alone chooses two different seats, never the late one, and times in their windows', () => {
  const seen = new Set();
  for (const n of [6, 7, 8]) {
    for (let seed = 1; seed <= 200; seed++) {
      const p = planEvents(seed, n), { interruption: i, disconnect: d } = p;
      assert.deepEqual(planEvents(seed, n), p, 'the same again');
      assert.ok(i.seat !== d.seat && [i.seat, d.seat].every((k) => Number.isInteger(k) && k >= 0 && k < n - 1), JSON.stringify(p));
      assert.ok([i.at_s, d.at_s].every((s) => s >= WINDOW[0] && s <= WINDOW[1]) && d.for_s >= AWAY[0] && d.for_s <= AWAY[1]);
      seen.add(`${n} ${i.seat} ${d.seat}`);
    }
  }
  assert.ok(seen.size > 60, 'every pair of seats comes up');
  assert.notDeepEqual(planEvents(1, 8), planEvents(2, 8));
  for (const bad of [[1.5, 8], [NaN, 8], [1, 2], [1, 6.5]]) assert.throws(() => planEvents(...bad));
});

test('a whole run has its plan before it starts; the other cases have none', () => {
  assert.deepEqual(settings(['--case', 'rack-building-two-bays', '--seed', '2']).plan, planEvents(2, 8));
  for (const bad of ['0', '1.5', 'x']) assert.ok(settings(['--case', 'rack-building-two-bays', '--seed', bad]).refused, bad);
  for (const name of ['rack-bay', 'rack-building']) assert.equal('plan' in settings(['--case', name]), false);
  assert.equal(CASES['rack-building-two-bays'].message, 'Please help build the rack building.');
});

test('being away is over before the world would take that Soul out of its crew', () => {
  const gone = Number(/GONE_AFTER: Micros = ([\d_]+)/.exec(readFileSync(join(REPO_ROOT, 'v2/crates/replica/src/activity.rs'), 'utf8'))[1].replaceAll('_', '')) / 1e6;
  // a tick late to open (2 s), then the client's longest wait before it tries again, and 30 s to spare
  assert.ok(AWAY[1] + 2 + WAIT_MOST / 1000 + 30 <= gone, `${AWAY[1]} s of ${gone}`);
});

test('the events stop, signal and restart nothing, and send no command, step or other message', () => {
  for (const word of ['spawn', 'kill', 'SIG', 'restart_', 'stopWorld', 'startWorld', 'startSeat', 'quit', '.cli(', 'part ', 'carry ', 'rack', 'frame', 'beam', 'bay']) assert.ok(!code.includes(word), `its code says ${word}`);
});

test('each event happens once, at its own time, whatever the run is doing, and is reported', async () => {
  const plan = { interruption: { seat: 3, at_s: 400 }, disconnect: { seat: 1, at_s: 700, for_s: 40 } }, did = [], timers = [];
  let clock = 0;
  const g = { cutCount: 0, refused: 0, backAt: null, cut() { did.push('cut'); this.cutCount = 2; }, open() { did.push('open'); } };
  const { record, tick: at, fault, away } = runEvents(plan, { gate: g, send: async () => { did.push('sent'); return true; }, labels: ['a', 'b', 'c', 'd'], later: (f, ms) => timers.push([f, ms]), now: () => clock });
  const tick = (s) => { clock = s * 1000; return at(s); };
  assert.deepEqual(eventsMissing(record), ['the interruption wasn\'t reached', 'the disconnect wasn\'t reached']);
  assert.deepEqual([away(), fault()], [false, null]);
  for (const s of [0, 399.9, 400.5, 402, 699, 701, 703]) await tick(s);
  assert.deepEqual(did, ['sent', 'cut']);
  assert.deepEqual([away(), fault(), timers.map((t) => t[1])], [true, null, [40_000]]);
  assert.deepEqual(eventsMissing(record), ['the run ended while that seat was away']);
  g.refused = 9;
  await tick(740.9);
  assert.deepEqual(did, ['sent', 'cut'], 'the gate\'s own timer opens it, not the run\'s turn');
  clock = 741_000; timers[0][0]();
  for (const s of [741.2, 743]) await tick(s);
  assert.deepEqual(did, ['sent', 'cut', 'open']);
  assert.deepEqual(eventsMissing(record), ['that seat\'s client wasn\'t seen to come back']);
  g.backAt = 744_000;
  assert.equal(away(), false);
  for (const s of [745, 3000]) await tick(s);
  assert.deepEqual([did, timers.length, fault()], [['sent', 'cut', 'open'], 1, null], 'never again, and no fault long after it is back');
  assert.deepEqual([record.interruption.seat, record.interruption.planned_s, record.interruption.sent_s, record.interruption.taken], ['d', 400, 400.5, true]);
  const d = record.disconnect;
  assert.deepEqual([d.seat, d.planned_s, d.planned_for_s, d.cut_s, d.connectionsClosed, d.opened_s, d.refusedWhileShut, d.back_s, d.shut_for_s, d.gap_s], ['b', 700, 40, 701, 2, 741, 9, 744, 40, 43]);
  assert.deepEqual(eventsMissing(record), []);
  assert.match(d.how, /no process or world is stopped or restarted/);
  assert.match(record.interruption.effect, /^not read.*no proof that an agent can handle an interruption$/);
  assert.match(record.whose, /this harness's own design.*not T7's/);
});

test('an event that fails is reported, not hidden: a message refused or failed, and nothing there to cut', async () => {
  for (const send of [async () => false, async () => { throw new Error('token_f0f0'); }]) {
    const g = { cutCount: 0, refused: 0, backAt: 1, cut() {}, open() {} };
    const { record, tick } = runEvents({ interruption: { seat: 0, at_s: 1 }, disconnect: { seat: 1, at_s: 1, for_s: 1 } }, { gate: g, send, labels: ['a', 'b'], later: (f) => f() });
    await tick(2); await tick(4);
    assert.deepEqual(eventsMissing(record), ['the interruption\'s message wasn\'t taken', 'the disconnect had no connection to close']);
    assert.ok(!JSON.stringify(record).includes('token'));
  }
});

test('a cut or a return of 120 s or more is a harness fault, by the relay and by the world; one just under is not', async () => {
  assert.equal(MOST, Number(/GONE_AFTER: Micros = ([\d_]+)/.exec(readFileSync(join(REPO_ROOT, 'v2/crates/replica/src/activity.rs'), 'utf8'))[1].replaceAll('_', '')) / 1e6);
  const run = async ({ open, back, at }) => {
    let clock = 10_000, timer = null;
    const g = { cutCount: 1, refused: 0, backAt: null, cut() {}, open() {} };
    const e = runEvents({ interruption: { seat: 0, at_s: 9e9 }, disconnect: { seat: 1, at_s: 10, for_s: 30 } }, { gate: g, send: async () => true, labels: ['a', 'b'], later: (f) => { timer = f; }, now: () => clock });
    await e.tick(10);
    if (open) { clock = 10_000 + open; timer(); }
    if (back) g.backAt = 10_000 + back;
    clock = 10_000 + at;
    return [e.away(), /^harness fault/.test(e.fault() ?? '')];
  };
  assert.deepEqual(await run({ at: 119_999 }), [true, false]);
  assert.deepEqual(await run({ at: 120_000 }), [true, true], 'a gate that never opened');
  assert.deepEqual(await run({ open: 30_000, at: 120_000 }), [true, true], 'a client that never came back');
  assert.deepEqual(await run({ open: 30_000, back: 119_999, at: 900_000 }), [false, false]);
  assert.deepEqual(await run({ open: 30_000, back: 120_000, at: 900_000 }), [false, true]);
  const gaps = gapsOf([['x', 1, true], ['y', 2, true], ['x', 100, false], ['x', 171.25, true], ['x', 400, false], ['y', 401, false]].map(([soul, s, here]) => ({ soul, s, here })));
  assert.deepEqual(gaps, [{ soul: 'x', away_s: 100, here_s: 171.25, gap_s: 71.25 }], 'the last time away, at the run\'s end, is no gap');
  assert.deepEqual([gapFault(gaps, 'x'), gapFault([], 'x')], [null, null]);
  assert.match(gapFault(gaps, 'y'), /^harness fault: another seat's client/);
  assert.equal(gapFault([{ soul: 'x', gap_s: 119.99 }], 'x'), null);
  assert.match(gapFault([{ soul: 'x', gap_s: 120 }], 'x'), /^harness fault: the world had a client away/);
});

test('the relay: it passes both ways, cuts every connection, takes none while shut, and then the same client comes back', async () => {
  const far = createServer((s) => { s.on('error', () => {}); s.on('data', (d) => s.write(`back ${d}`)); });
  await new Promise((ok) => far.listen(0, '127.0.0.1', ok));
  const g = await gate(`ws://127.0.0.1:${far.address().port}/v2/ws`, () => 1234);
  const url = new URL(g.url);
  assert.deepEqual([url.protocol, url.hostname, url.pathname], ['ws:', '127.0.0.1', '/v2/ws']);
  assert.notEqual(url.port, String(far.address().port));
  const dial = () => { const s = createConnection({ host: '127.0.0.1', port: Number(url.port) }); s.on('error', () => {}); return s; };
  const ask = (s, text) => new Promise((ok) => { s.once('data', (d) => ok(String(d))); s.once('close', () => ok('closed')); s.write(text); });
  try {
    const one = dial(), two = dial();
    assert.deepEqual([await ask(one, 'one'), await ask(two, 'two')], ['back one', 'back two']);
    assert.equal(g.backAt, null, 'a connection before the cut isn\'t a return');
    const closed = [one, two].map((s) => new Promise((ok) => s.once('close', ok)));
    g.cut();
    await Promise.all(closed);
    assert.equal(g.cutCount, 2);
    assert.equal(await ask(dial(), 'while shut'), 'closed');
    assert.deepEqual([g.refused, g.backAt], [1, null]);
    g.open();
    const again = dial();
    assert.equal(await ask(again, 'again'), 'back again');
    assert.equal(g.backAt, 1234);
  } finally { await g.close(); await new Promise((ok) => far.close(ok)); }
});
