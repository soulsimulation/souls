// The hourly check (#8113): node --test v2/tools/ops/watch/door.test.mjs
// Stand-ins only: a directory, a sign-in, a gateway socket and GitHub's runs, all in memory, on a clock the test moves.
// No request leaves this process and no port is opened.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { DUE_MS, PROTOCOL, asked, check, dayMarkdown, decide, due, frames, holder, pairOnce, socketCheck, turn, worldCheck } from './door.mjs';
import { run } from './watch.mjs';

const HERE = import.meta.dirname, MIN = 60_000, T0 = Date.UTC(2026, 11, 13, 12);
const scratch = () => mkdtempSync(join(tmpdir(), 'door-'));
const cli = (args, env = {}) => spawnSync(process.execPath, [join(HERE, 'door.mjs'), ...args], { env: { PATH: process.env.PATH, ...env }, encoding: 'utf8' });

/** A directory that keeps its requests: `requests` by code, each {secret_hash, state}; `lose` drops the answer to the
 *  next N requests (the request still lands); `pollAnswer`, `declineAnswer` replace those answers. */
function directory({ lose = 0, pollAnswer = null, declineAnswer = null } = {}) {
  const d = { requests: new Map(), asked: [], declined: [], n: 0 };
  d.post = async (path, body) => {
    d.asked.push(path);
    if (path === '/v1/pair/request') {
      const code = `CODE-${++d.n}`;
      d.requests.set(code, { secret_hash: body.secret_hash, state: 'pending', name: body.name, world: body.world, new: body.new });
      if (body.replaces) for (const r of d.requests.values()) if (r.state === 'pending' && r.secret_hash === (await sha(body.replaces))) r.state = 'superseded';
      if (lose-- > 0) throw new Error('socket hang up');
      return { status: 200, body: { code, interval: 1 } };
    }
    if (path === '/v1/pair/poll') {
      if (pollAnswer) return pollAnswer;
      const r = [...d.requests.values()].find((x) => x.secret_hash === (sha(body.secret)));
      return { status: 200, body: r?.state === 'pending' ? { pending: 'slow_down', interval: 1 } : { refused: r?.state ?? 'unknown-request' } };
    }
    return { status: 404 };
  };
  d.decline = async (code) => {
    d.declined.push(code);
    if (declineAnswer) return declineAnswer;
    const r = d.requests.get(code);
    if (!r) return { status: 404, body: { refused: 'unknown-request' } };
    r.state = 'declined';
    return { status: 200, body: { declined: true } };
  };
  d.pending = () => [...d.requests.values()].filter((r) => r.state === 'pending').length;
  return d;
}
import { createHash } from 'node:crypto';
const sha = (s) => createHash('sha256').update(s).digest('hex');

/** The io of one check, every part a stand-in. */
function io({ busy = null, slugs = ['eden', 'mars'], signIn = 'ok', world = {}, dir = directory() } = {}) {
  const calls = [];
  return {
    calls, dir,
    busy: async () => { calls.push('busy'); if (busy instanceof Error) throw busy; return busy; },
    slugs: async () => slugs,
    signIn: async () => { calls.push('signIn'); if (signIn !== 'ok') return { why: signIn }; return { view: 'view.1.soul-x.mac', decline: dir.decline, close: () => calls.push('close') }; },
    directory: dir.post,
    world: async (slug, view) => { calls.push(`world ${slug} ${view ? 'view' : 'no view'}`); return world[slug] ?? null; },
  };
}

test('"once an hour" holds with runs every five minutes and when GitHub drops or delays them: the time since the last ask, never the minute', async () => {
  for (const seed of [1, 2, 3]) {
    let rnd = seed;
    const random = () => ((rnd = (rnd * 16807) % 2147483647) / 2147483647);
    let state = {}, t = T0;
    const asks = [];
    while (t < T0 + 24 * 60 * MIN) {
      if (due(state, t)) { asks.push(t); state = asked(state, t); }
      // the next run: five minutes on, often late by up to 15 min, and a quarter of them dropped
      t += 5 * MIN + random() * 15 * MIN * (random() < 0.3 ? 1 : 0);
      if (random() < 0.25) t += 5 * MIN;
    }
    const gaps = asks.slice(1).map((a, i) => a - asks[i]);
    assert.ok(gaps.every((g) => g >= DUE_MS), `never two in an hour (seed ${seed})`);
    assert.ok(gaps.every((g) => g <= DUE_MS + 26 * MIN), `never more than one late run past the hour (seed ${seed})`);
    assert.ok(asks.length >= 16 && asks.length <= 25, `${asks.length} asks in a day (seed ${seed})`);
  }
  // exactly on the five-minute rhythm: one ask an hour, every hour
  let state = {}, n = 0;
  for (let t = T0; t < T0 + 24 * 60 * MIN; t += 5 * MIN) if (due(state, t)) { n++; state = asked(state, t); }
  assert.equal(n, 24);
});

test('the watcher keeps the hourly check\'s time in its state from run to run', async () => {
  const next = await run([], { door: { asked_at: T0 } }, async () => true, { now: () => T0 + MIN, sleep: async () => {} });
  assert.deepEqual(next.door, { asked_at: T0 });
  assert.equal(due(next, T0 + 30 * MIN), false);
  assert.equal(due(next, T0 + 60 * MIN), true);
});

test('due and asked from the command line: a state the watch saves', () => {
  const dir = scratch(), file = join(dir, 'state.json');
  writeFileSync(file, JSON.stringify({ checks: {}, last: { at: T0 } }));
  assert.equal(cli(['due', '--state', file]).stdout.trim(), 'due');
  assert.equal(cli(['asked', '--state', file]).status, 0);
  const s = JSON.parse(readFileSync(file, 'utf8'));
  assert.ok(Number.isFinite(s.door.asked_at) && s.last.at === T0, 'the rest of the state is kept');
  assert.equal(cli(['due', '--state', file]).stdout.trim(), 'not due');
  assert.equal(cli(['due', '--state', join(dir, 'none.json')]).stdout.trim(), 'due', 'no state yet: due');
});

test('A1: two failures in a row make one message, recovery one, nothing between; a skip is not a failure', async () => {
  const sent = [];
  let state = {};
  const step = async (o) => {
    const line = await check(io(o)), d = decide(state, line);
    for (const m of [d.down, d.up]) if (m) sent.push(m);
    state = { subjects: d.apply(!!d.down, !!d.up) };
    return line;
  };
  const bad = { signIn: 'the provider refused a sign-in token (401 authentication_invalid)' };
  const first = await step(bad);
  assert.equal(first.ok, false);
  assert.equal(first.step, 'sign-in');
  assert.equal(sent.length, 0, 'one failure: nothing');
  assert.equal((await step({ busy: 'a release is running' })).skipped, 'a release is running');
  assert.equal(sent.length, 0, 'a skip neither fails nor resets');
  await step(bad);
  assert.deepEqual(sent, ['Souls alert: the hourly check failed twice in a row\n- a new person cannot get in: sign-in: the provider refused a sign-in token (401 authentication_invalid)\nWhat to do: v2/docs/runbook/alerts.md, "The hourly check"']);
  await step(bad); await step(bad);
  assert.equal(sent.length, 1, 'nothing while it stays down');
  await step({}); await step({});
  assert.deepEqual(sent.slice(1), ['Souls recovered:\n- a new person can sign in and pair again']);
});

test('a message not delivered is sent again on the next check', async () => {
  let state = {};
  const outcomes = [];
  for (const delivered of [false, false, false, true, true]) {
    const d = decide(state, await check(io({ signIn: 'still signed out after 30 s' })));
    outcomes.push(!!d.down);
    state = { subjects: d.apply(d.down ? delivered : false, false) };
  }
  assert.deepEqual(outcomes, [false, true, true, true, false]);
});

test('each listed world is its own subject; a world no longer listed is forgotten without a word, and no address is published', async () => {
  let state = {};
  const down = { mars: 'unreachable (connect ECONNREFUSED 10.1.2.3:443 at https://soul.game/w/mars/v1/bootstrap)' };
  for (let i = 0; i < 2; i++) { const d = decide(state, await check(io({ world: down }))); state = { subjects: d.apply(true, true) }; if (i === 1) assert.match(d.down, /^Souls alert: the hourly check failed twice in a row\n- mars: unreachable \(connect ECONNREFUSED <ip>:443 at <address>\)/); }
  assert.equal(state.subjects['world mars'].told, true);
  // mars leaves the list (made unlisted): no recovery naming it, and it is gone from the state
  const d = decide(state, await check(io({ slugs: ['eden'] })));
  assert.equal(d.up, null);
  assert.equal(d.down, null);
  assert.deepEqual(Object.keys(d.apply(true, true)).sort(), ['door', 'list', 'world eden']);
  // the list unread: the worlds keep what they were, and the list is its own subject
  const unread = decide(state, await check(io({ slugs: null })));
  assert.deepEqual(unread.apply(false, false)['world mars'], state.subjects['world mars']);
  assert.deepEqual(unread.apply(false, false).list, { failed: 1, told: false });
});

test('while a release or a first-day run is in progress the test person is left alone; the worlds are still read, without a view token', async () => {
  const o = io({ busy: 'a first-day run holds the test person' });
  const line = await check(o);
  assert.equal(line.ok, true);
  assert.deepEqual(o.calls, ['busy', 'world eden no view', 'world mars no view']);
  assert.equal(o.dir.asked.length, 0, 'no pairing request');
  // the runs cannot be read: skipped too, and said why
  const unread = io({ busy: new Error('HTTP 502') });
  assert.equal((await check(unread)).skipped, 'the runs in progress could not be read (HTTP 502)');
  assert.ok(!unread.calls.includes('signIn'));
  // signed in: the view token is used, and the browser closed
  const signed = io();
  await check(signed);
  assert.deepEqual(signed.calls, ['busy', 'signIn', 'world eden view', 'world mars view', 'close']);
});

test('which runs hold the test person: release.yml and first-day.yml in progress, asked of GitHub', async () => {
  const asked = [];
  const answers = (counts) => async (url, init) => {
    asked.push(url.replace('https://api.github.com', ''));
    assert.equal(init.headers.authorization, 'Bearer t0k');
    const wf = /workflows\/([^/]+)\/runs/.exec(url)[1];
    return { ok: true, json: async () => ({ total_count: counts[wf] ?? 0 }) };
  };
  assert.equal(await holder({ repo: 'o/r', token: 't0k', fetchImpl: answers({}) }), null);
  assert.deepEqual(asked, ['/repos/o/r/actions/workflows/release.yml/runs?status=in_progress&per_page=1', '/repos/o/r/actions/workflows/first-day.yml/runs?status=in_progress&per_page=1']);
  assert.equal(await holder({ repo: 'o/r', token: 't0k', fetchImpl: answers({ 'first-day.yml': 1 }) }), 'a first-day run holds the test person');
  assert.equal(await holder({ repo: 'o/r', token: 't0k', fetchImpl: answers({ 'release.yml': 1 }) }), 'a release is running');
  await assert.rejects(holder({ repo: 'o/r', token: 't0k', fetchImpl: async () => ({ ok: false, status: 403 }) }), /HTTP 403/);
});

test('the pairing request is a new Soul\'s, never approved, and withdrawn every time', async () => {
  const d = directory();
  assert.deepEqual(await pairOnce(d.post, d.decline), { ok: true, step: null, why: null, withdrawn: true });
  assert.deepEqual(d.asked, ['/v1/pair/request', '/v1/pair/poll']);
  assert.deepEqual([...d.requests.values()].map((r) => [r.state, r.world, r.new]), [['declined', 'eden', true]]);
  assert.ok(!d.asked.some((p) => /approve/.test(p)), 'nothing is approved, so no Soul is made');
});

test('the request is withdrawn also when the check fails half way', async () => {
  // its poll says it is not pending
  const d = directory({ pollAnswer: { status: 200, body: { refused: 'expired' } } });
  const r = await pairOnce(d.post, d.decline);
  assert.deepEqual(r, { ok: false, step: 'pairing request', why: 'its poll answered refused expired, not pending', withdrawn: true });
  assert.equal(d.pending(), 0);
  // the poll throws
  const t = directory();
  t.post = ((post) => async (path, body) => { if (path === '/v1/pair/poll') throw new Error('socket hang up'); return post(path, body); })(t.post);
  assert.equal((await pairOnce(t.post, t.decline)).withdrawn, true);
  assert.equal(t.pending(), 0);
  // the answer to the request is lost though it landed: asked again replacing it, so neither is left waiting
  const lost = directory({ lose: 1 });
  assert.equal((await pairOnce(lost.post, lost.decline)).ok, true);
  assert.deepEqual([...lost.requests.values()].map((r) => r.state), ['superseded', 'declined']);
  // the decline refused three times: told as the withdraw step
  const stuck = directory({ declineAnswer: { status: 500, body: { refused: 'store' } } });
  assert.deepEqual(await pairOnce(stuck.post, stuck.decline), { ok: false, step: 'withdraw', why: 'the decline answered HTTP 500 store three times', withdrawn: false });
  assert.equal(stuck.declined.length, 3);
  // a sign-in that failed makes no request at all
  const o = io({ signIn: 'still signed out after 30 s' });
  await check(o);
  assert.equal(o.dir.asked.length, 0);
});

/** A gateway socket: `answers` its binary answers in turn (Uint8Array), or 'close'. */
function gateway(answers) {
  const sent = [];
  class Socket {
    constructor(url) { this.url = url; sent.push(url); queueMicrotask(() => this.onopen?.()); }
    send(bytes) {
      sent.push(Buffer.from(bytes).toString('hex'));
      const a = answers.shift();
      queueMicrotask(() => (a === 'close' ? this.onclose?.() : a && this.onmessage?.({ data: a.buffer })));
    }
    close() {}
  }
  return { Socket, sent };
}
const cbor = (name) => Uint8Array.from([0xa1, 0x04, 0x60 + name.length, ...Buffer.from(name)]);
const HELLO_BACK = Uint8Array.from([0xa2, 0x01, 0x02, 0x02, 0x40]);

test('a world\'s gateway: the hello answered, then the view token answered by name; nothing else is sent', async () => {
  for (const outcome of ['view.started', 'token.refused']) {
    const g = gateway([HELLO_BACK, cbor(outcome)]);
    assert.equal(await socketCheck('wss://soul.game/w/eden/v2/ws', 'view.9.soul-a.f00', { WebSocketImpl: g.Socket }), null, outcome);
    assert.deepEqual(g.sent, ['wss://soul.game/w/eden/v2/ws', Buffer.from(frames.hello()).toString('hex'), Buffer.from(frames.signIn('view.9.soul-a.f00')).toString('hex')]);
  }
  const none = gateway([HELLO_BACK]);
  assert.equal(await socketCheck('wss://x/v2/ws', null, { WebSocketImpl: none.Socket }), null, 'no view token: the hello alone');
  assert.equal(none.sent.length, 2);
  assert.equal(await socketCheck('wss://x/v2/ws', 'v', { WebSocketImpl: gateway(['close']).Socket }), 'its gateway closed the socket before the hello\'s answer');
  assert.equal(await socketCheck('wss://x/v2/ws', 'v', { WebSocketImpl: gateway([HELLO_BACK, 'close']).Socket }), 'its gateway closed the socket before the view token\'s answer');
  assert.equal(await socketCheck('wss://x/v2/ws', 'v', { WebSocketImpl: gateway([]).Socket, ms: 20 }), 'its gateway did not answer the hello in 0.02 s');
  // a long token is encoded with a two-byte length, as CBOR has it
  assert.deepEqual([...frames.signIn('v'.repeat(300)).slice(0, 5)], [0xa1, 0x01, 0x79, 0x01, 0x2c]);
});

test('the gateway\'s protocol is the page\'s', () => {
  const page = readFileSync(join(HERE, '../../../web/src/source/socket.ts'), 'utf8');
  assert.equal(Number(/^const PROTOCOL = (\d+);/m.exec(page)[1]), PROTOCOL);
});

test('a world read: its bootstrap, its stream\'s pointer, its gateway', async () => {
  const table = { '/w/eden/v1/bootstrap': { status: 200, json: { stream: '/s/w/abc/' } }, '/s/w/abc/pointer': { status: 200, bytes: [0xa4, 0x01] } };
  const fetchImpl = (over = {}) => async (url) => {
    const a = { ...table, ...over }[new URL(url).pathname];
    if (!a) return { status: 404 };
    return { status: a.status, json: async () => a.json, arrayBuffer: async () => Uint8Array.from(a.bytes ?? []).buffer };
  };
  assert.equal(await worldCheck('https://soul.game', 'eden', null, { fetchImpl: fetchImpl(), WebSocketImpl: gateway([HELLO_BACK]).Socket }), null);
  assert.equal(await worldCheck('https://soul.game', 'eden', null, { fetchImpl: fetchImpl({ '/w/eden/v1/bootstrap': { status: 502 } }) }), 'its bootstrap answered 502');
  assert.equal(await worldCheck('https://soul.game', 'eden', null, { fetchImpl: fetchImpl({ '/s/w/abc/pointer': { status: 200, bytes: [0x3c] } }) }), 'its stream\'s pointer is not one');
  assert.equal(await worldCheck('https://soul.game', 'eden', null, { fetchImpl: async () => { throw Object.assign(new Error('x'), { cause: { code: 'ENOTFOUND' } }); } }), 'unreachable (ENOTFOUND)');
});

test('the turn is the canary\'s: two in a row, once; recovery once', () => {
  let s = {};
  const says = [false, false, false, true, true, false, false].map((ok) => { const t = turn(s, ok); s = { failed: t.failed, told: t.say === 'down' ? true : t.say === 'up' ? false : t.told }; return t.say; });
  assert.deepEqual(says, [null, 'down', null, 'up', null, null, 'down']);
});

test('the day\'s table: counts and a row a check, public', async () => {
  const lines = [await check(io()), await check(io({ busy: 'a release is running' })), await check(io({ world: { mars: 'its bootstrap answered 502' } }))];
  const md = dayMarkdown(lines.map((l, i) => ({ ...l, at: `2026-12-13T0${i}:02:00.000Z` })), '2026-12-13');
  assert.match(md, /3 checks: 2 good, 0 failed, 1 skipped/);
  assert.match(md, /\| 00:02 \| ok \| .* \| yes \| 2 of 2 \|/);
  assert.match(md, /skipped: a release is running/);
  assert.match(md, /1 of 2 \(down: mars\)/);
});

test('without the test person\'s settings the run says so and ends green', () => {
  const r = cli(['run', '--state', 'x', '--out', 'y', '--sink', 'dry']);
  assert.equal(r.status, 0);
  assert.equal(r.stdout.trim(), 'door: not configured');
});

test('the workflow: the ask cannot fail or slow a watch run, the check has its own run, and never joins the test person\'s queue', () => {
  const yml = readFileSync(join(HERE, '../../../../.github/workflows/watch.yml'), 'utf8');
  const ask = yml.slice(yml.indexOf('- name: Ask for the hourly check when it is due'), yml.indexOf('- name: Save the state'));
  assert.match(ask, /continue-on-error: true/);
  assert.match(ask, /timeout-minutes: 1\n/);
  assert.match(yml, /inputs\.mode == 'door' && 'watch-door'/);
  assert.match(yml, /  watch:\n    if: \(inputs\.mode \|\| 'watch'\) != 'door'/);
  const door = yml.slice(yml.indexOf('\n  door:\n'));
  assert.match(door, /if: inputs\.mode == 'door'/);
  assert.match(door, /environment: production/);
  // a queued run in group `test-person` would replace a walk waiting there: the check reads the runs instead
  assert.doesNotMatch(yml, /group: test-person/);
});
