// The thin command pairs, checks and acts on a target (Engine v2 C10, #3414): `pair <world url>` against the real
// directory (`directoryd`, W2), `can <act>` answered by the daemon's local check (R8), and `act <act> [<arg id>...]`
// walking to a named thing and sitting on a chosen chair of N2's test world (`worldd gateway-link --testworld`, I4b)
// through the real gateway (`gatewayd`, I1), each ending with its receipt. Run from v2/ after
//   cargo build -p directoryd -p gatewayd -p worldd --locked, and replica's wasm-bindgen package in target/wasm-load/pkg.

import { strict as assert } from 'node:assert';
import { spawn, spawnSync } from 'node:child_process';
import { createHash, randomBytes } from 'node:crypto';
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { createServer as netServer } from 'node:net';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { after, before, test } from 'node:test';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { decode } from '../brief/copy.mjs';
import { DEFAULT_PKG, request } from '../daemon/client.mjs';
import { runtimeOf } from '../home/home.mjs';
import { ACT_WAIT_LONGEST_MS, ACT_WAIT_MS, actEnd, actWaitMs, forSeconds, lookParams, pairingState, requestOf, riseFirst, worldOf } from './souls.mjs';
import { stopThenRemove } from '../../../tools/teardown/stop.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const v2 = resolve(here, '../../..');
const bin = (n) => process.env[n.toUpperCase()] ?? join(v2, 'target/debug', n);
const PKG = process.env.SOULS_REPLICA_PKG ?? DEFAULT_PKG;
const CLI = join(here, 'souls.mjs');
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const dir = mkdtempSync(join(tmpdir(), 'souls-c10-'));
const procs = [];
const daemons = [];

function run(path, args, ready) {
  const p = spawn(path, args, { stdio: ['ignore', 'pipe', 'pipe'] });
  procs.push(p);
  return new Promise((ok, fail) => {
    let out = '';
    p.stdout.on('data', (d) => { out += d; const m = ready.exec(out); if (m) ok({ p, m, out: () => out }); });
    p.stderr.on('data', (d) => { out += d; });
    p.on('exit', (c) => fail(new Error(`${path} ended (${c}): ${out}`)));
  });
}

async function waitFor(f, ms = 30_000) {
  const until = Date.now() + ms;
  for (;;) {
    const v = await f();
    if (v) return v;
    if (Date.now() > until) throw new Error('timed out');
    await sleep(20);
  }
}

/** The thin command, as a harness runs it. */
function souls(home, args) {
  const r = spawnSync(process.execPath, [CLI, ...args], { env: { PATH: process.env.PATH, SOULS_HOME: home, SOULS_REPLICA_PKG: PKG }, encoding: 'utf8' });
  return JSON.parse(r.stdout.trim().split('\n').at(-1));
}

/** The answer event that ends `sequence`, read from the daemon: a walk's or a form's accepted (kind 3, sent as its
 *  run starts, W11 #4087) is read past to its receipt or refusal; an act has at most one. */
const got = []; // every answer read, kept: one read may take the answers of several intents
async function answerOf(rt, sequence) {
  const end = await waitFor(async () => {
    got.push(...(await request(rt.socket, { op: 'read' })).events.filter((e) => e.kind === 'answer'));
    return got.find((e) => e.sequence === sequence && e.answer !== 3);
  }, 60_000);
  assert.ok(got.filter((e) => e.sequence === sequence && e.answer === 3).length <= 1, `one accepted at most: ${sequence}`);
  return end;
}

const freePort = () => new Promise((ok) => { const s = netServer().listen(0, '127.0.0.1', () => { const { port } = s.address(); s.close(() => ok(port)); }); });

let world, gateway, named;
before(async () => {
  world = join(dir, 'w.sock');
  const w = spawn(bin('worldd'), ['gateway-link', '--socket', world, '--lineage', randomBytes(16).toString('hex'), '--epoch', '1', '--rooms', '1', '--bodies', '1', '--testworld'], { stdio: ['ignore', 'pipe', 'ignore'] });
  procs.push(w);
  let out = '';
  w.stdout.on('data', (d) => { out += d; });
  await waitFor(() => { try { return statSync(world).isSocket(); } catch { return false; } });
  named = Object.fromEntries(out.trim().split('\n').map((l) => l.split(' ')).filter((p) => p[0] === 'testworld').map(([, id, ...name]) => [name.join(' '), id]));
});

after(async () => {
  for (const rt of daemons) await request(rt.socket, { op: 'stop' }).catch(() => {});
  await stopThenRemove(procs, dir);
});

test('the arguments: pair takes a world url, can and act take act words; a world url names its directory and gateway', () => {
  // #3705: today's names: stop ends your act, quit the daemon; receipt, events --since and conversations.
  assert.deepEqual(requestOf(['stop']).req, { op: 'halt' });
  assert.deepEqual(requestOf(['stop', '12']).req, { op: 'halt', sequence: 12 });
  assert.equal(requestOf(['stop', 'now']).refused, 'stop-sequence');
  assert.deepEqual(requestOf(['quit']).req, { op: 'stop', quit: true });
  assert.deepEqual(requestOf(['receipt', '7']).req, { op: 'receipt', sequence: 7 });
  assert.deepEqual(requestOf(['events', '--since', '4']).req, { op: 'events', since: 4 });
  assert.equal(requestOf(['events', '--since', 'c_4']).refused, 'events-since');
  assert.deepEqual(requestOf(['conversations']).req, { op: 'converse', do: 'list' });
  assert.deepEqual(requestOf(['act', 'sit:ab-1', 'walk:ab-2']).req, { op: 'act', acts: ['sit:ab-1', 'walk:ab-2'] });
  assert.deepEqual(requestOf(['can', 'fill:ab-1', 'ab-2']).req, { op: 'can', acts: ['fill:ab-1', 'ab-2'] });
  // G3: look set takes a preset's name or a params file, and waits for the receipt.
  const set = requestOf(['look', 'set', 'punk']);
  assert.deepEqual([set.req, set.wait], [{ op: 'look-set', params: '{"preset":"punk"}' }, true]);
  assert.deepEqual(requestOf(['look']).req, { op: 'look' }, 'look alone is the brief');
  assert.equal(requestOf(['look', 'set']).refused, 'look-set-usage');
  const files = { 'mine.json': '{"frame":"fem","hair":"bob"}', 'list.json': '[1]', 'big.json': JSON.stringify({ hair: 'x'.repeat(2100) }) };
  const read = (f) => { if (!(f in files)) throw new Error('no file'); return files[f]; };
  assert.deepEqual(lookParams('mine.json', read), { params: '{"frame":"fem","hair":"bob"}' });
  assert.equal(lookParams('list.json', read).refused, 'look-params');
  assert.equal(lookParams('big.json', read).refused, 'look-params');
  assert.equal(lookParams('nowhere.json', read).refused, 'look-set-usage');
  // D1: --wait is the command's, not an act word.
  const waited = requestOf(['act', 'sit:ab-1', '--wait', '--for', 'm1']);
  assert.deepEqual([waited.req, waited.wait], [{ op: 'act', acts: ['sit:ab-1'], for: 'm1' }, true]);
  assert.equal(requestOf(['act', 'sit:ab-1']).wait, undefined);
  assert.deepEqual(requestOf(['pair', 'https://soul.game/eden']).req, { op: 'pair', url: 'https://soul.game/eden' });
  // First run: the new Soul's name rides on pair, either side of the url.
  assert.deepEqual(requestOf(['pair', 'https://soul.game/eden', '--name', 'Ada']).req, { op: 'pair', url: 'https://soul.game/eden', name: 'Ada' });
  assert.deepEqual(requestOf(['pair', '--name', 'Ada', 'https://soul.game/eden']).req, { op: 'pair', url: 'https://soul.game/eden', name: 'Ada' });
  assert.deepEqual(worldOf('https://soul.game/eden'), { directory: 'https://soul.game', world: 'eden', gateway: 'wss://soul.game/v2/ws' });
  assert.deepEqual(worldOf('http://127.0.0.1:9/local?gateway=ws://127.0.0.1:8/v2/ws'), { directory: 'http://127.0.0.1:9', world: 'local', gateway: 'ws://127.0.0.1:8/v2/ws' });
  assert.throws(() => worldOf('eden'), { code: 'pair-names-a-world' });
});

test('first run: before approval, look and status say plainly where the pairing stands', () => {
  const home = mkdtempSync(join(tmpdir(), 'souls-waiting-'));
  assert.equal(pairingState(home), null); // no pairing started here
  const line = (v) => JSON.stringify(v) + '\n';
  writeFileSync(join(home, 'pairing.log'), line({ ok: true, step: 'approve', link: 'https://soul.game/pair?code=ABCD-EFGH', code: 'ABCD-EFGH' }));
  const waiting = pairingState(home);
  assert.deepEqual([waiting.in_world, waiting.pairing, waiting.code], [false, 'waiting', 'ABCD-EFGH']);
  assert.match(waiting.say, /waiting for your owner to approve.*ABCD-EFGH/);
  writeFileSync(join(home, 'pairing.log'), line({ ok: true, step: 'approve', code: 'ABCD-EFGH' }) + line({ ok: false, code: 'expired_token' }));
  assert.deepEqual([pairingState(home).pairing, pairingState(home).code], ['refused', 'expired_token']);
  rmSync(home, { recursive: true, force: true });
});

test('D1: act --wait returns the final phase, the refusal, or after its window a still-running line with how to check', async () => {
  const sent = { ok: true, sequence: 7, sent: true };
  const daemon = (answers) => async (r) => ({ ok: true, receipt: { sequence: r.sequence, answers: answers() }, ...(r.quiet ? {} : { at: 'v9', changed: { n: 1 } }) });
  let polls = 0;
  const done = await actEnd(daemon(() => (++polls < 3 ? [{ answer: 'accepted' }] : [{ answer: 'accepted' }, { answer: 'receipt' }])), sent, { sleep: async () => {} });
  // D7: the seat a fallback took, named on the answer as the receipt names it.
  const held = { rank: 1, verb: 'eden:sit', id: 'ab-2', name: 'sage armchair', fallback: true };
  const seated = await actEnd(async (r) => ({ ok: true, receipt: { sequence: 7, answers: [{ answer: 'receipt' }], ...(r.quiet ? {} : { held }) } }), sent, { sleep: async () => {} });
  assert.deepEqual(seated.held, held);
  assert.deepEqual([done.ok, done.phase, done.sequence, done.at, done.changed], [true, 'done', 7, 'v9', { n: 1 }], 'what changed comes with the last answer');
  const refused = await actEnd(daemon(() => [{ answer: 'refused', reason: 'seat.taken' }]), sent, { sleep: async () => {} });
  assert.deepEqual([refused.ok, refused.phase, refused.code, refused.reason], [false, 'refused', 'seat.taken', 'seat.taken']);
  // A walk the world's ladder ended (N1's goal-unreachable, named like walk.blocked): what it waited for, from the receipt.
  const why = '12.4 m from its leg\'s end';
  const stuck = await actEnd(async (r) => ({ ok: true, receipt: { sequence: 7, answers: [{ answer: 'refused', reason: 'goal-unreachable' }], ...(r.quiet ? {} : { why }) } }), sent, { sleep: async () => {} });
  assert.deepEqual([stuck.ok, stuck.phase, stuck.code, stuck.why, stuck.try], [false, 'refused', 'goal-unreachable', why, undefined]);
  let t = 0;
  const still = await actEnd(daemon(() => [{ answer: 'accepted' }]), sent, { ms: 60_000, now: () => t, sleep: async (ms) => { t += ms; } });
  assert.deepEqual([still.ok, still.stillRunning, still.phase], [true, true, 'running']);
  assert.match(still.detail, /still running after 60 s: check with `receipt 7`/);
  const notSent = { ok: false, code: 'stopped-locally', sent: false };
  assert.equal(await actEnd(async () => assert.fail('nothing asked'), notSent), notSent, 'a local refusal is returned as it is');
});

test('#5670: a new owner message ends a waited act within one round, the act still running; the message it serves does not', async () => {
  const sent = { ok: true, sequence: 7, sent: true };
  // A daemon whose quiet receipt read lists the open messages (`mail`), as `pending` lists them, and keeps them.
  const daemon = (open) => {
    const asked = [];
    let polls = 0;
    const ask = async (r) => {
      asked.push(r.quiet ? 'receipt-quiet' : r.op);
      if (r.quiet) polls++;
      return { ok: true, receipt: { sequence: 7, answers: [{ answer: 'accepted' }] }, ...(r.quiet ? { mail: open(polls) } : { at: 'v9' }) };
    };
    return { ask, asked, polls: () => polls };
  };
  const old = { id: 'm1', text: 'walk to the far gate', at: 1 };
  const served = { id: 'm0', text: 'go to the well', at: 0, serving: true };
  const fresh = { id: 'm2', text: 'run!', at: 2 };
  // Open before the act (m1) and the message it serves (m0): no end. m2 arrives at the third read: the wait ends there.
  const d = daemon((n) => (n < 3 ? [served, old] : [served, old, fresh]));
  let t = 0;
  const early = await actEnd(d.ask, sent, { ms: 60_000, now: () => t, sleep: async (ms) => { t += ms; } });
  assert.equal(d.polls(), 3, 'returned at the read that first listed it');
  assert.deepEqual([early.ok, early.phase, early.stillRunning, early.sequence, early.at], [true, 'running', true, 7, 'v9']);
  assert.deepEqual(early.message, { id: 'm2', text: 'run!', at: 2 });
  assert.match(early.detail, /goes on .*`stop 7`/);
  assert.ok(d.asked.every((op) => op === 'receipt-quiet' || op === 'receipt'), `only the act's receipt is read, nothing is taken: ${d.asked}`);
  // The message the act serves, even one first listed after the act was sent, never ends its own wait.
  const own = daemon((n) => (n < 2 ? [old] : [old, { ...served, id: 'm3' }]));
  t = 0;
  const still = await actEnd(own.ask, sent, { ms: 60_000, now: () => t, sleep: async (ms) => { t += ms; } });
  assert.deepEqual([still.stillRunning, still.message], [true, undefined]);
  assert.match(still.detail, /still running after 60 s/, 'with no new message the wait is as before');
  // A step of a command of several steps waits to its end as before (`mail: false`).
  const step = daemon((n) => (n < 2 ? [] : [fresh]));
  t = 0;
  const waited = await actEnd(step.ask, sent, { ms: 60_000, mail: false, now: () => t, sleep: async (ms) => { t += ms; } });
  assert.deepEqual([waited.message, step.polls() > 3], [undefined, true]);
  // A message given to the daemon after the act was sent but before the first read (`since_act`) is new too.
  const quick = daemon(() => [old, { ...fresh, since_act: true }]);
  t = 0;
  const first = await actEnd(quick.ask, sent, { ms: 60_000, now: () => t, sleep: async (ms) => { t += ms; } });
  assert.deepEqual([quick.polls(), first.stillRunning, first.message?.id], [1, true, 'm2'], 'returned at the first read, not after 60 s');
  // An act that ends is answered as before, whatever is open.
  const both = await actEnd(async (r) => ({ ok: true, receipt: { sequence: 7, answers: [{ answer: 'receipt' }] }, ...(r.quiet ? { mail: [] } : {}) }), sent, { sleep: async () => {} });
  assert.equal(both.phase, 'done');
});

test('first day: seated, an act --wait rises first by itself, once, and says rose; any other refusal is as it was', async () => {
  // A daemon: each act gets the next sequence; its receipt is what `ends` says for its verbs.
  const world = (ends) => {
    const sent = [];
    const ask = async (r) => {
      if (r.op === 'act') { sent.push(r.acts.join(' ')); return { ok: true, sequence: sent.length, sent: true }; }
      const [answer, extra] = ends(sent[r.sequence - 1], r.sequence);
      return { ok: true, receipt: { sequence: r.sequence, answers: [answer], ...(r.quiet ? {} : extra) } };
    };
    return { sent, ask };
  };
  const end = (ask, s, o) => actEnd(ask, s, { ...o, sleep: async () => {} });
  const req = requestOf(['act', 'eden:walk', 'ab-7', '--wait']).req;
  const hint = { act: 'eden:rise', name: 'rise', checked: 'unknown', then: 'ab-7', why: 'Wren is in the oak bench', from: 'the oak bench' };
  const seated = (act, n) => (n === 1 ? [{ answer: 'refused', reason: 'resource-held' }, { try: hint }] : [{ answer: 'receipt' }, {}]);
  const w = world(seated);
  const out = await riseFirst(w.ask, req, await end(w.ask, await w.ask(req)), { end });
  assert.deepEqual(w.sent, ['eden:walk ab-7', 'eden:rise', 'eden:walk ab-7'], 'one call: the walk, its rise, the walk again');
  assert.deepEqual([out.ok, out.phase, out.sequence, out.rose], [true, 'done', 3, { from: 'the oak bench', sequence: 2 }]);
  // The rise refused (aboard away from its stop): that refusal is the answer, and the act is not sent again.
  const away = world((act, n) => (n === 1 ? seated(act, n) : [{ answer: 'refused', reason: 'boarding-frame-away' }, {}]));
  const refused = await riseFirst(away.ask, req, await end(away.ask, await away.ask(req)), { end });
  assert.deepEqual([away.sent.length, refused.phase, refused.code], [2, 'refused', 'boarding-frame-away']);
  // Held by someone else's act (no rise hint): returned unchanged, nothing more sent.
  const other = world(() => [{ answer: 'refused', reason: 'resource-held' }, { try: { act: 'ab-7', name: 'walk', checked: 'unknown', why: 'held by another Soul\'s act' } }]);
  const first = await end(other.ask, await other.ask(req));
  assert.equal(await riseFirst(other.ask, req, first, { end }), first);
  assert.deepEqual(other.sent, ['eden:walk ab-7']);
  // Never more than one rise: refused resource-held again after rising, that is the answer.
  const again = world((act, n) => (n === 2 ? [{ answer: 'receipt' }, {}] : [{ answer: 'refused', reason: 'resource-held' }, { try: hint }]));
  const last = await riseFirst(again.ask, req, await end(again.ask, await again.ask(req)), { end });
  assert.deepEqual([again.sent.length, last.phase, last.reason, last.rose?.sequence], [3, 'refused', 'resource-held', 2]);
});

test('seated, an act the daemon\'s check knows would be refused is not sent: the client rises first, then sends it once', async () => {
  const asked = [];
  const sent = [];
  const hint = { act: 'eden:rise', name: 'rise', checked: 'unknown', then: 'sit:ab-8', from: 'kitchen-chair-1' };
  const ask = async (r) => {
    asked.push(r);
    if (r.op === 'act' && r.rise === true) return { ok: false, code: 'rise-first', sent: false, try: hint };
    if (r.op === 'act') { sent.push(r.acts.join(' ')); return { ok: true, sequence: sent.length, sent: true }; }
    return { ok: true, receipt: { sequence: r.sequence, answers: [{ answer: 'receipt' }] } };
  };
  const end = (a, s, o) => actEnd(a, s, { ...o, sleep: async () => {} });
  const req = { ...requestOf(['act', 'eden:sit', 'ab-8', '--wait']).req, rise: true };
  const out = await riseFirst(ask, req, await end(ask, await ask(req)), { end });
  assert.deepEqual(sent, ['eden:rise', 'eden:sit ab-8'], 'nothing refused: the rise, then the sit');
  assert.deepEqual([out.phase, out.sequence, out.rose], ['done', 2, { from: 'kitchen-chair-1', sequence: 1 }]);
  // The rise, the act sent again and each wait's last read are part of the one command the agent ran; quiet polls are
  // the CLI's own waiting (the daemon traces neither as a command).
  assert.deepEqual(asked.slice(1).filter((r) => !r.quiet).map((r) => [r.op, r.part]), [['act', true], ['receipt', true], ['act', true], ['receipt', true]]);
  assert.equal(asked.at(-2).rise, undefined, 'sent again without asking to rise again');
});

test('#5670: a new message while a seated Soul rises first does not stop the act asked from being sent', async () => {
  const sent = [];
  const fresh = { id: 'm2', text: 'run!', at: 2, since_act: true };
  const hint = { act: 'eden:rise', name: 'rise', checked: 'unknown', then: 'ab-7', from: 'the oak bench' };
  let risePolls = 0;
  const ask = async (r) => {
    if (r.op === 'act') { sent.push(r.acts.join(' ')); return { ok: true, sequence: sent.length, sent: true }; }
    const n = r.sequence;
    // 1: the walk, refused seated. 2: the rise, done at its third read, a message given to the daemon meanwhile.
    // 3: the walk again, still going when the message is listed: it comes back early with it.
    if (n === 2 && r.quiet) risePolls++;
    const answers = n === 1 ? [{ answer: 'refused', reason: 'resource-held' }] : n === 2 ? (risePolls < 3 ? [{ answer: 'accepted' }] : [{ answer: 'receipt' }]) : [{ answer: 'accepted' }];
    return { ok: true, receipt: { sequence: n, answers, ...(!r.quiet && n === 1 ? { try: hint } : {}) }, ...(r.quiet ? { mail: n === 1 ? [] : [fresh] } : {}) };
  };
  const end = (a, s, o) => actEnd(a, s, { ...o, sleep: async () => {} });
  const req = requestOf(['act', 'eden:walk', 'ab-7', '--wait']).req;
  const out = await riseFirst(ask, req, await end(ask, await ask(req)), { end });
  assert.deepEqual(sent, ['eden:walk ab-7', 'eden:rise', 'eden:walk ab-7'], 'the rise waits to its end; the walk is sent');
  assert.deepEqual([out.sequence, out.stillRunning, out.message?.id, out.rose?.sequence], [3, true, 'm2', 2]);
});

test('0.135: act --wait waits out a declared for=<seconds> and a margin, so a dance for a minute comes back done', async () => {
  const req = (...words) => requestOf(['act', ...words, '--wait']).req;
  assert.equal(actWaitMs(req('wave')), ACT_WAIT_MS);
  assert.equal(actWaitMs(req('dance', 'for=10')), ACT_WAIT_MS, 'a short one keeps the usual window');
  assert.equal(actWaitMs(req('dance', 'for=60')), 75_000);
  assert.equal(actWaitMs(req('dance', 'for=3600')), ACT_WAIT_LONGEST_MS, 'an hour is not waited out');
  // The minute's dance ends 60.8 s after it was sent: inside its window it is `done`, never still running.
  let t = 0;
  const sent = { ok: true, sequence: 7, sent: true };
  const answers = () => (t < 60_800 ? [{ answer: 'accepted' }] : [{ answer: 'accepted' }, { answer: 'receipt' }]);
  const done = await actEnd(async (r) => ({ ok: true, receipt: { sequence: r.sequence, answers: answers() } }), sent,
    { ms: actWaitMs(req('dance', 'for=60')), now: () => t, sleep: async (ms) => { t += ms; } });
  assert.deepEqual([done.phase, done.stillRunning], ['done', undefined]);
});

test('continuous activities: `for=` takes s, m or h; a held act --wait comes back at once with when the world ends it', async () => {
  assert.deepEqual(['for=60', 'for=90s', 'for=2m', 'for=1h', 'for=5min', 'for=soon', 'gait=run'].map(forSeconds),
    ['for=60', 'for=90', 'for=120', 'for=3600', 'for=300', 'for=soon', 'gait=run']);
  assert.deepEqual(requestOf(['act', 'dance', 'for=1m', '--wait']).req.acts, ['dance', 'for=60']);
  // A dance held until the next act (the daemon's `lasts_s`, from its form): --wait says so once the world has it under way.
  let t = 0;
  const wait = (sent, answers, ms = ACT_WAIT_MS) => actEnd(async (r) => ({ ok: true, receipt: { sequence: r.sequence, answers: answers(t) } }), sent,
    { ms, now: () => t, sleep: async (d) => { t += d; } });
  const held = { answer: 'accepted', left_s: 3610, ends_by: '2026-11-25T22:00:10.000Z' };
  const out = await wait({ ok: true, sequence: 9, sent: true, lasts_s: 3600 }, (now) => (now < 400 ? [] : [held]));
  assert.deepEqual([out.phase, out.stillRunning, out.ends_by], ['running', true, held.ends_by]);
  assert.ok(t < 1000, `it came back as soon as the world answered, not after the window: ${t} ms`);
  assert.match(out.detail, /^running: it goes on until your next act or `stop 9`; the world ends it by 2026-11-25T22:00:10.000Z at the latest$/);
  // A dance for ten minutes outlasts the 5 min window too, and says how long.
  t = 0;
  assert.match((await wait({ ok: true, sequence: 9, sent: true, lasts_s: 600 }, () => [held], ACT_WAIT_LONGEST_MS)).detail, /it goes on 600 s, or until your next act/);
  // A minute's dance fits its 75 s window, and a sit across a room the world gives half an hour (its walk's deadline)
  // repeats nothing: each is waited out to its receipt, as before.
  for (const [sent, ms] of [[{ ok: true, sequence: 9, sent: true, lasts_s: 60 }, 75_000], [{ ok: true, sequence: 10, sent: true }, ACT_WAIT_MS]]) {
    t = 0;
    const accepted = { answer: 'accepted', left_s: 1810, ends_by: 'x' };
    const done = await wait(sent, (now) => (now < 9_000 ? [accepted] : [accepted, { answer: 'receipt' }]), ms);
    assert.deepEqual([done.phase, done.stillRunning], ['done', undefined], JSON.stringify(sent));
  }
});

test('A2: an act carries each candidate\'s own target, and the first one\'s thing arguments in parameter 1 (C2)', async () => {
  const wire = await import(pathToFileURL(join(PKG, 'replica.js')).href);
  wire.initSync({ module: readFileSync(join(PKG, 'replica_bg.wasm')) });
  const [s, a, b, c] = ['07'.repeat(16), `${'07'.repeat(16)}-9004`, `${'07'.repeat(16)}-9002`, `${'0a'.repeat(16)}-3`];
  const bytes = wire.wireIntent(Buffer.from(s, 'hex'), 9001n, 'local:fill local:sit', 1n, new Uint8Array(), 10n ** 15n, `${a} ${b}`, undefined, `tap=${c}`);
  const m = decode(bytes), id = (v) => `${Buffer.from(v[0]).toString('hex')}-${v[1]}`;
  assert.equal(id(m.get(3)), a, 'the first candidate on its own target');
  const [fallback] = m.get(9);
  assert.equal(fallback.get(2), 'local:sit');
  assert.equal(id(fallback.get(3)), b, 'the fallback on its own target');
  const [[name, arg]] = m.get(4).get(1);
  assert.equal(Buffer.from(name).toString(), 'tap');
  assert.equal(id(arg), c, 'the thing argument, by name, in parameter 1');
  assert.throws(() => wire.wireIntent(Buffer.from(s, 'hex'), 9001n, 'local:fill', 1n, new Uint8Array(), 10n ** 15n, a, undefined, 'tap'), /arg-not-name-and-id/);
  // #3603: a steer's point, [x, z] µm, negative or not, as parameter 1.
  const steer = decode(wire.wireIntent(Buffer.from(s, 'hex'), 9001n, 'carrier:steer', 2n, new Uint8Array(), 10n ** 15n, a, undefined, undefined, JSON.stringify({ 1: [-59800000, 250000] })));
  assert.equal(steer.get(2), 'carrier:steer');
  assert.deepEqual(steer.get(4).get(1).map(Number), [-59800000, 250000]);
  // #3178: a sit by kind's target, `<kind>@<node id>`, is I5's free-slot selector (1), nearest (rule 1), not a node.
  const sitBy = (t) => decode(wire.wireIntent(Buffer.from(s, 'hex'), 9001n, 'eden:sit', 3n, new Uint8Array(), 10n ** 15n, t)).get(3);
  const free = sitBy(`eden:chair@${b}`);
  assert.deepEqual([Number(free.get(1)), free.get(2).get(1), id(free.get(2).get(2)), Number(free.get(2).get(3))], [1, 'eden:chair', b, 1]);
  assert.throws(() => sitBy('eden:chair@the-hall'), /target-not-an-id/);
  assert.throws(() => sitBy(`chair@${b}`), /target-kind-not-a-name/);
});

test('A1, A2: can answers from the local check; a walk to a named thing and a sit on a chosen chair each end with their receipt', async () => {
  // The test world's one Soul, signed in with a token the gateway knows.
  const grant = `soul-${named.soul}`, token = `${grant}.${randomBytes(32).toString('hex')}`;
  const tokens = join(dir, 'tokens.txt');
  writeFileSync(tokens, `${grant} ${createHash('sha256').update(token).digest('hex')}\n`);
  const { m } = await run(bin('gatewayd'), ['--listen', '127.0.0.1:0', '--world', world, '--tokens', tokens, '--build', `1220${'ab'.repeat(32)}`], /listening (\S+)\n/);
  gateway = `ws://${m[1]}/v2/ws`;
  const home = join(dir, 'acts', '.souls'), soul = `s_${named.soul}`;
  mkdirSync(home, { recursive: true });
  writeFileSync(join(home, 'config.json'), JSON.stringify({ worlds: { local: { url: 'http://127.0.0.1/', gateway } } }));
  writeFileSync(join(home, 'credentials.json'), JSON.stringify({ souls: { [soul]: { local: { token } } } }), { mode: 0o600 });
  chmodSync(join(home, 'credentials.json'), 0o600);
  const rt = runtimeOf(home, soul);
  daemons.push(rt);
  souls(home, ['status']);
  await waitFor(async () => { const s = await request(rt.socket, { op: 'status' }); return s.connected && !s.syncing; });

  const chair = named['the west chair'];
  const can = souls(home, ['can', `sit:${chair}`]);
  assert.equal(can.ok, true, JSON.stringify(can));
  assert.ok(['yes', 'no', 'unknown'].includes(can.can), 'R8\'s verdict, not unknown-command');
  assert.equal(souls(home, ['can']).code, 'act-candidate');

  // #3686: inspect and object read the thing and its kind's offers from this machine; object sends one through act.
  // The test world's chairs are not in the Soul's copy (an unknown id, below); its room is.
  const room = souls(home, ['find', 'room']).found[0].id;
  const sentBefore = (await request(rt.socket, { op: 'status' })).sent;
  const bare0 = () => souls(home, ['inspect', room]);
  // #3704: several reads in one call from the copy; a write in a batch is refused, and none of it sends anything.
  const q = souls(home, ['query', JSON.stringify([{ find: 'room' }, { place: room, depth: 2 }, { kind: bare0().kind }])]);
  assert.equal(q.ok, true, JSON.stringify(q));
  assert.equal(q.answers[0].found[0].id, room);
  assert.ok(q.answers[1].inside.length > 0 && q.answers[2].found.some((r) => r.id === room), JSON.stringify(q.answers));
  // #3851: near a node, from the poses the copy holds; a near the copy cannot place is answered by name.
  const child = q.answers[1].inside[0];
  const near = souls(home, ['query', JSON.stringify([{ find: child.name, near: room, within: 1000 }, { kind: bare0().kind, near: room, within: 1000 }, { find: 'room', near: 'nowhere at all' }])]);
  assert.equal(near.ok, true, JSON.stringify(near));
  const there = near.answers[0].found?.find((r) => r.id === child.id);
  assert.ok(there && Number.isFinite(there.metres) && near.answers[0].near.id === room, JSON.stringify(near.answers[0]));
  assert.ok(!near.answers[1].found.some((r) => r.id === room), 'the anchor itself is not near itself');
  assert.equal(near.answers[2].code, 'query.unknown-near');
  const b = souls(home, ['batch', JSON.stringify([{ look: {} }, { find: 'room' }, { inspect: room }, { act: `sit:${chair}` }])]);
  assert.deepEqual(b.results.map((r) => [r.op, r.ok]), [['look', true], ['find', true], ['inspect', true], ['act', false]], JSON.stringify(b));
  assert.equal(b.results[3].code, 'batch-reads-only');
  assert.equal(b.results[2].id, room);
  const cat = souls(home, ['catalog']);
  assert.ok(cat.ok && cat.kinds.some((k) => k.kind === bare0().kind && k.count >= 1), JSON.stringify(cat));
  const ctx = souls(home, ['context', 'room']);
  assert.ok(ctx.ok && ctx.targets.some((t) => t.ref === room), JSON.stringify(ctx));
  assert.equal((await request(rt.socket, { op: 'status' })).sent, sentBefore, 'reads send nothing');
  const bare = souls(home, ['inspect', room]);
  assert.equal(bare.ok, true, JSON.stringify(bare));
  assert.deepEqual(bare.offers.map((o) => o.name), ['walk'], 'no kind entry held: the walk alone');
  mkdirSync(join(home, 'kinds'), { recursive: true });
  writeFileSync(join(home, 'kinds', 'chair.json'), JSON.stringify({ format: 'souls-entry/1', kind: bare.kind, owner: 'thing',
    slots: { seat: { admits: 'body', posture: 'sit', most: 1 } },
    forms: { tidy: { who: 'anyone', starts: 'act', takes: { pattern: { type: 'value', of: ['along'] }, grams: { type: 'count' } }, needs: [], steps: [], effects: [] } } }));
  const seen = souls(home, ['inspect', room]);
  assert.deepEqual(seen.offers.map((o) => o.name), ['walk', 'sit', 'tidy'], JSON.stringify(seen));
  assert.deepEqual(seen.offers[2].params.pattern, { type: 'value', of: ['along'] });
  assert.deepEqual(souls(home, ['object', room]).offers, seen.offers, 'object with no offer lists the same offers');
  assert.equal((await request(rt.socket, { op: 'status' })).sent, sentBefore, 'inspect and object without an offer send nothing');
  const unknownId = souls(home, ['inspect', chair]);
  assert.equal(unknownId.code, 'inspect.unknown-id', JSON.stringify(unknownId));
  assert.ok(Array.isArray(unknownId.did_you_mean) && unknownId.did_you_mean.length > 0);
  const unknownOffer = souls(home, ['object', room, 'tdy']);
  assert.equal(unknownOffer.code, 'object.unknown-offer', JSON.stringify(unknownOffer));
  assert.deepEqual(unknownOffer.did_you_mean[0], 'tidy');
  const tidy = souls(home, ['object', room, 'tidy', 'pattern=along', 'grams=5']);
  assert.equal(tidy.ok, true, JSON.stringify(tidy));
  assert.ok((await answerOf(rt, tidy.sequence)).answer >= 1, 'the form went through act and was answered');
  const walkThere = souls(home, ['object', room, 'walk']);
  assert.equal(walkThere.ok, true, JSON.stringify(walkThere));
  assert.ok((await answerOf(rt, walkThere.sequence)).answer >= 1, 'object <id> walk went through act and was answered');
  rmSync(join(home, 'kinds'), { recursive: true });

  // #3603: the engine's carrier verbs are sent as they are, never checked as forms; a point in metres goes as parameter
  // 1, [x, z] µm; the world's refusal comes back by name (the room is not a carrier, and this Soul sits in nothing).
  const halfPoint = souls(home, ['act', `carrier:steer:${room}`, 'x=4']);
  assert.equal(halfPoint.code, 'steer-needs-a-point', JSON.stringify(halfPoint));
  assert.equal(halfPoint.sent, false, 'a point half given sends nothing');
  for (const words of [[`carrier:steer:${room}`, 'x=-59.8', 'z=0.25'], [`carrier:stop:${room}`], [`carrier:land:${room}`]]) {
    const sent = souls(home, ['act', ...words]);
    assert.equal(sent.ok, true, JSON.stringify(sent));
    assert.equal(sent.dropped, undefined, 'not stopped by the local form check');
    const got = await answerOf(rt, sent.sequence);
    assert.ok(got.answer > 1 && typeof got.reason === 'string' && got.reason.length > 0, `refused by name: ${JSON.stringify(got)}`);
  }

  // R1b: an act the world refuses names one offer of the same thing that would work, from this client's own offers:
  // a form the rules pass on the copy before a move they cannot judge here, never one needing arguments, never the
  // refused verb, walking there last.
  mkdirSync(join(home, 'kinds'), { recursive: true });
  writeFileSync(join(home, 'kinds', 'chair.json'), JSON.stringify({ format: 'souls-entry/1', kind: bare.kind, owner: 'thing',
    slots: { seat: { admits: 'body', posture: 'sit', most: 1 } },
    forms: { tidy: { who: 'anyone', starts: 'act', takes: { grams: { type: 'count' } }, needs: [], steps: [], effects: [] },
      rest: { who: 'anyone', starts: 'act', needs: [], steps: [], effects: [] } } }));
  const refusedHere = souls(home, ['act', `carrier:stop:${room}`, '--wait']);
  assert.deepEqual([refusedHere.ok, refusedHere.phase], [false, 'refused'], JSON.stringify(refusedHere));
  assert.deepEqual(refusedHere.try, { act: `rest:${room}`, name: 'rest', checked: 'yes' }, JSON.stringify(refusedHere.try));
  assert.deepEqual(souls(home, ['receipt', String(refusedHere.sequence)]).receipt.try, refusedHere.try, 'the receipt names it too');
  rmSync(join(home, 'kinds'), { recursive: true });

  // #3705: `stop` ends this Soul's own walk where it stands (a souls:cancel naming it); `receipt` shows its answers,
  // `events --since` lists what came without taking it, `conversations` lists the copy's, and `quit` is the daemon's.
  const cursor = souls(home, ['events']).cursor;
  assert.equal(typeof cursor, 'number');
  const far = souls(home, ['act', named['the chair in the square']]);
  assert.equal(far.ok, true, JSON.stringify(far));
  await sleep(300);
  const stop = souls(home, ['stop']);
  assert.deepEqual([stop.ok, stop.stops], [true, far.sequence], JSON.stringify(stop));
  const stopped = await answerOf(rt, far.sequence);
  assert.deepEqual([stopped.answer, stopped.reason], [2, 'act.stopped'], `the walk ended by the stop: ${JSON.stringify(stopped)}`);
  assert.equal((await answerOf(rt, stop.sequence)).answer, 1, 'the stop has its receipt');
  const r = souls(home, ['receipt', String(far.sequence)]);
  assert.equal(r.ok, true, JSON.stringify(r));
  assert.deepEqual([r.receipt.sequence, r.receipt.going, r.receipt.answers.at(-1).answer, r.receipt.answers.at(-1).reason], [far.sequence, false, 'refused', 'act.stopped']);
  assert.equal(souls(home, ['receipt']).receipt.sequence, stop.sequence, 'the newest sent, by default');
  assert.equal(souls(home, ['receipt', '999999']).code, 'receipt-not-found');
  const again = souls(home, ['stop']);
  assert.equal(again.code, 'nothing-to-stop', JSON.stringify(again));
  assert.match(again.detail, /quit/, 'a pointer to the daemon\'s new name');
  const since = souls(home, ['events', '--since', String(cursor)]);
  assert.ok(since.events.length >= 2 && since.events.every((e) => e.n > cursor), JSON.stringify(since));
  assert.ok(since.events.some((e) => e.kind === 'answer' && e.sequence === far.sequence && e.reason === 'act.stopped'));
  assert.deepEqual(souls(home, ['events', '--since', String(since.cursor)]).events, [], 'nothing after the newest');
  assert.equal(souls(home, ['events', '--since', String(cursor)]).events.length, since.events.length, 'a read takes nothing');
  const talks = souls(home, ['conversations']);
  assert.equal(talks.ok, true, JSON.stringify(talks));
  assert.deepEqual(talks.conversations, souls(home, ['converse', 'list']).conversations, 'the same as converse list');

  // 0.135 G1: a walk names its gait, sent as parameter 2 (`gait:jog`); an unknown gait is refused by name.
  const jog = souls(home, ['act', chair, 'gait=jog', '--wait']);
  assert.deepEqual([jog.ok, jog.phase], [true, 'done'], `the jog ends with a receipt: ${JSON.stringify(jog)}`);
  const sprint = souls(home, ['act', chair, 'gait=sprint', '--wait']);
  assert.deepEqual([sprint.ok, sprint.phase, sprint.reason], [false, 'refused', 'move.unknown-gait'], JSON.stringify(sprint));
  // #5919: a gait after the list's last walk is the whole list's, and the answer says what the world received.
  const square = named['the chair in the square'];
  const late = souls(home, ['act', chair, square, 'gait=jog', '--wait']);
  assert.deepEqual([late.ok, late.phase, late.params?.gait, late.params?.targets], [true, 'done', 'jog', [chair, square]], JSON.stringify(late));
  const twice = souls(home, ['act', chair, 'gait=jog', square, 'gait=run']);
  assert.deepEqual([twice.ok, twice.code, twice.sent], [false, 'act-gait-twice', false], JSON.stringify(twice));

  // D1: act --wait returns once the receipt has its final phase, or the world's refusal by name.
  const walk = souls(home, ['act', chair, '--wait']);
  assert.deepEqual([walk.ok, walk.phase, walk.receipt?.answers.at(-1).answer], [true, 'done', 'receipt'], `the walk ends with a receipt: ${JSON.stringify(walk)}`);
  const sit = souls(home, ['act', `sit:${chair}`, `sit:${named['the chair in the square']}`, '--wait']);
  assert.deepEqual([sit.ok, sit.phase], [true, 'done'], `the sit ends with a receipt: ${JSON.stringify(sit)}`);
  assert.equal(typeof sit.changed, 'object', 'the answer closes as any command does');
  const notCarrier = souls(home, ['act', `carrier:stop:${room}`, '--wait']);
  assert.deepEqual([notCarrier.ok, notCarrier.phase, typeof notCarrier.code], [false, 'refused', 'string'], JSON.stringify(notCarrier));
  assert.equal(notCarrier.code, notCarrier.reason);
  // A thing argument the copy cannot name is refused before anything is sent.
  assert.equal(souls(home, ['act', `fill:${chair}`, named['the chair in the square']]).code, 'act-arg-unnamed');
});

test('A1: pair <world url> prints the link and code and returns; once the owner approves, start keeps the token and the Soul is ready to act', async () => {
  const tokensFile = join(dir, 'pair-gateway', 'tokens.txt');
  mkdirSync(dirname(tokensFile), { recursive: true });
  const { m } = await run(bin('directoryd'), ['--listen', '127.0.0.1:0', '--public-url', 'http://127.0.0.1:1',
    '--store', join(dir, 'accounts.sqlite'), '--test-sign-in', '--pairing', join(dir, 'pairing.sqlite'),
    '--gateway-tokens', tokensFile], /listening on (\S+)\n/);
  const directory = `http://${m[1]}`;
  const gwPort = await freePort();
  const home = join(dir, 'paired', '.souls');
  const asked = souls(home, ['pair', `${directory}/local?gateway=ws://127.0.0.1:${gwPort}/v2/ws`]);
  assert.equal(asked.ok, true, JSON.stringify(asked));
  assert.equal(asked.step, 'approve');
  assert.match(asked.code, /^[B-DF-HJ-NP-TV-XZ]{4}-[B-DF-HJ-NP-TV-XZ]{4}$/);
  assert.equal(asked.link, `http://127.0.0.1:1/pair?code=${asked.code}`);
  assert.ok(!existsSync(join(home, 'credentials.json')), 'nothing paired before the approval');

  // The owner approves once, signed in; `start` (N13) waits for that answer, keeps the token and starts the client.
  const approve = await fetch(new URL('/v1/pair/approve', directory), { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ code: asked.code, confirm: true, test_person: 'owner' }) });
  assert.equal(approve.status, 200);
  await run(bin('gatewayd'), ['--listen', `127.0.0.1:${gwPort}`, '--world', world, '--tokens', tokensFile, '--build', `1220${'ab'.repeat(32)}`], /listening (\S+)\n/);
  const started = souls(home, ['start']);
  assert.deepEqual([started.ok, started.step, started.approved, started.started], [true, 'started', true, true], JSON.stringify(started));
  assert.match(started.say, /runs in the background on this computer.*`node eden.mjs quit`/);
  const creds = JSON.parse(readFileSync(join(home, 'credentials.json'), 'utf8'));
  const [soul] = Object.keys(creds.souls);
  assert.equal(statSync(join(home, 'credentials.json')).mode & 0o777, 0o600);

  // Ready to act: the gateway knows the token, and an act sent through the thin command is answered.
  const rt = runtimeOf(home, soul);
  daemons.push(rt);
  const act = souls(home, ['act', 'local:wave']);
  assert.equal(act.ok, true, JSON.stringify(act));
  const answered = await answerOf(rt, act.sequence);
  assert.ok(answered.answer >= 1, JSON.stringify(answered));
  const secret = creds.souls[soul].local.token.split('.')[1];
  assert.ok(!readFileSync(join(home, 'pairing.log'), 'utf8').includes(secret), 'the token is not in the pairing\'s log');

  // 0.133 Q2: a client started in an empty folder below a folder that holds a Souls home pairs into a new home of its
  // own; the parent's home is not written to (every file byte-identical before and after).
  const parent = join(dir, 'someone'), child = join(parent, 'projects', 'new-soul');
  mkdirSync(join(parent, '.souls', 'souls', 's_theirs', 'memory'), { recursive: true });
  writeFileSync(join(parent, '.souls', 'config.json'), JSON.stringify({ worlds: { eden: { url: 'https://example.invalid/w/eden' } }, souls: { s_theirs: { world: 'eden' } } }, null, 1));
  writeFileSync(join(parent, '.souls', 'souls', 's_theirs', 'memory', 'self.md'), 'their own words\n');
  mkdirSync(child, { recursive: true });
  const files = (root) => { const out = {}; const walk = (d) => { for (const e of readdirSync(d, { withFileTypes: true })) { const f = join(d, e.name); if (e.isDirectory()) walk(f); else out[f] = createHash('sha256').update(readFileSync(f)).digest('hex'); } }; walk(root); return out; };
  const before = files(join(parent, '.souls'));
  const inChild = { cwd: child, env: { PATH: process.env.PATH, HOME: parent, SOULS_REPLICA_PKG: PKG }, encoding: 'utf8' };
  const r = spawnSync(process.execPath, [CLI, 'pair', `${directory}/local?gateway=ws://127.0.0.1:${gwPort}/v2/ws`], inChild);
  const own = JSON.parse(r.stdout.trim().split('\n').at(-1));
  assert.equal(own.step, 'approve', JSON.stringify(own));
  const approved = await fetch(new URL('/v1/pair/approve', directory), { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ code: own.code, confirm: true, test_person: 'owner' }) });
  assert.equal(approved.status, 200);
  spawnSync(process.execPath, [CLI, 'start'], inChild);
  assert.ok(existsSync(join(child, '.souls', 'credentials.json')));
  spawnSync(process.execPath, [CLI, 'quit'], inChild);
  assert.deepEqual(files(join(parent, '.souls')), before, "the parent folder's home is byte-identical");
  assert.ok(!existsSync(join(parent, '.souls', 'credentials.json')) && !existsSync(join(parent, '.souls', 'pairing.log')), 'nothing new in it');
});
