// The canary (#6532): node --test v2/tools/ops/watch/canary.test.mjs
// A stand-in `exec` answers as the released client does (its JSON lines, taken from a run of 0.4.2 against a local
// world), on a clock the test moves, so no case waits.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, statSync, writeFileSync, mkdirSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { COMMAND_MS, RUN_MS, answerOf, clientFetch, daySummary, decide, pack, readLines, runOnce, writeHome } from './canary.mjs';
import { sink } from './watch.mjs';

const CANARY = fileURLToPath(new URL('./canary.mjs', import.meta.url));
const BUILD = '1220' + 'ab'.repeat(32);
const TOKEN = 'tok-never-printed-0123456789';

/** A clock, and a client that answers each command as 0.4.2 does. `over` replaces a command's answer:
 *  `{ start: {...answer} }`, or `{ act: 'hang' }` for a command that never ends (it runs to its limit). */
function client(over = {}, { connectAfter = 2, signinMs = 800, receiptMs = 1600 } = {}) {
  let t = Date.parse('2026-12-07T12:00:00Z'), statuses = 0;
  const calls = [];
  const said = {
    start: { ok: true, step: 'started', soul: 's_ab-0', name: 'Canary', started: true, pid: 1, say: 'Approved: Canary is your user\'s.' },
    status: () => (++statuses >= connectAfter
      ? { ok: true, soul: 's_ab-0', connected: true, syncing: false, build: BUILD, body: '8005-0', in_world: true, daemonClient: { version: '0.4.2', digest: '9ac0' }, client: { local: '0.4.2', served: '0.4.2', skill: '0.4.2', latest: '0.4.2' }, say: 'nothing of note' }
      : { ok: true, connected: false, syncing: false, build: null, body: null, in_world: false, say: 'Approved: your Soul is arriving.' }),
    act: { ok: true, sequence: 4, sent: true, receipt: { sequence: 4, verbs: ['dev:wave'], answers: [{ answer: 'receipt' }] }, phase: 'done' },
    quit: { ok: true, age: 2511 },
  };
  const cost = { start: 300, status: signinMs / connectAfter, act: receiptMs, quit: 200 };
  const exec = async (args, ms) => {
    const op = args[0];
    calls.push(args.join(' '));
    const a = over[op] ?? said[op];
    if (a === 'hang') { t += ms; return { stdout: '', timedOut: true }; }
    t += Math.min(cost[op], ms);
    const answer = typeof a === 'function' ? a() : a;
    return { stdout: `Some words for a person on stderr are never here.\n${JSON.stringify(answer)}\n`, timedOut: false };
  };
  return { exec, now: () => t, sleep: async (ms) => { t += ms; }, calls, at: (ms) => { t = ms; } };
}

const once = (c, more = {}) => runOnce({ exec: c.exec, now: c.now, sleep: c.sleep, ...more });

test('all good: one line with the times and versions, and the client quit', async () => {
  const c = client();
  const line = await once(c);
  assert.deepEqual(line, { at: '2026-12-07T12:00:00.000Z', ok: true, step: null, refusal: null, signin_s: 2.1, receipt_s: 1.6, client: '0.4.2', served: '0.4.2', world: BUILD });
  assert.deepEqual(c.calls, ['start', 'status', 'status', 'act wave --wait', 'quit']);
  assert.equal(decide({}, line).message, null);
});

test('start refused twice, then good: exactly one alert, then one recovery', async () => {
  const refused = { ok: false, code: 'token.refused', detail: 'the world refused this Soul\'s token' };
  const lines = [await once(client({ start: refused })), await once(client({ start: refused })), await once(client()), await once(client())];
  assert.equal(lines[0].step, 'start');
  assert.equal(lines[0].refusal, 'token.refused');
  let state = {};
  const sent = [];
  for (const l of lines) {
    const d = decide(state, l);
    if (d.message) sent.push(d.message);
    state = d.state;
  }
  assert.equal(sent.length, 2, sent.join('\n'));
  assert.match(sent[0], /^Souls alert: the canary Soul cannot act on production \(2 runs in a row; the last failed at start: token\.refused\)/);
  assert.match(sent[1], /^Souls recovered: the canary Soul acts on production again \(signed in in 2\.1 s, receipt in 1\.6 s\)/);
  assert.deepEqual(state, { failed: 0, told: false });
  // The detail's words are never in a line or a message.
  assert.ok(!JSON.stringify(lines).includes('refused this Soul'));
});

test('a long failure sends nothing after its first message', () => {
  let state = {}, n = 0;
  for (let i = 0; i < 10; i++) { const d = decide(state, { ok: false, step: 'act', refusal: 'timeout' }); n += d.message ? 1 : 0; state = d.state; }
  assert.equal(n, 1);
  assert.deepEqual(state, { failed: 10, told: true });
});

test('one failure alone sends no message, and neither does the good run after it', async () => {
  let state = {};
  for (const l of [await once(client()), await once(client({ start: { ok: false, code: 'world.restarting' } })), await once(client())]) {
    const d = decide(state, l);
    assert.equal(d.message, null);
    state = d.state;
  }
});

test('the act\'s receipt never comes: the run ends at its limit, counts as failed, and the client still quits', async () => {
  const c = client({ act: 'hang' });
  const t0 = c.now();
  const line = await once(c);
  assert.equal(line.ok, false);
  assert.equal(line.step, 'act');
  assert.equal(line.refusal, 'timeout');
  assert.equal(line.receipt_s, null);
  assert.ok(c.now() - t0 <= RUN_MS + 30_000, 'the run ends within its limit (and quit\'s)');
  assert.ok(c.now() - t0 >= COMMAND_MS, 'the act was waited for its whole limit');
  assert.equal(c.calls.at(-1), 'quit');
});

test('an act the client says is still running is a failure by its name', async () => {
  const line = await once(client({ act: { ok: true, phase: 'running', stillRunning: true, detail: 'still running after 60 s' } }));
  assert.deepEqual([line.ok, line.step, line.refusal], [false, 'act', 'still-running']);
  const refused = await once(client({ act: { ok: false, phase: 'refused', reason: 'intent.not-a-form-on-a-node', code: 'intent.not-a-form-on-a-node' } }));
  assert.deepEqual([refused.step, refused.refusal], ['act', 'intent.not-a-form-on-a-node']);
});

test('a client that never connects fails at status, not-connected; a hung start at start', async () => {
  const never = await once(client({}, { connectAfter: Infinity }));
  assert.deepEqual([never.ok, never.step, never.refusal, never.signin_s], [false, 'status', 'not-connected', null]);
  const hung = await once(client({ start: 'hang' }));
  assert.deepEqual([hung.step, hung.refusal], ['start', 'timeout']);
});

test('a sink that fails: the message goes on the next run', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'canary-'));
  const good = sink(`file:${join(dir, 'sent.jsonl')}`);
  const failing = async () => false;
  let state = {};
  const bad = { ok: false, step: 'start', refusal: 'http-502' };
  for (const [line, send] of [[bad, good], [bad, failing], [bad, good], [bad, good]]) {
    const d = decide(state, line);
    const delivered = d.message ? await send(d.message) : true;
    state = delivered ? d.state : d.kept;
  }
  const sent = readFileSync(join(dir, 'sent.jsonl'), 'utf8').trim().split('\n');
  assert.equal(sent.length, 1, 'told once, on the run after the one whose message was not delivered');
  assert.match(JSON.parse(sent[0]).text, /3 runs in a row/);
});

test('the world asleep at the start: woke is said; not known, it is left out', async () => {
  assert.equal((await once(client(), { asleep: async () => true })).woke, true);
  assert.equal('woke' in (await once(client(), { asleep: async () => false })), false);
  assert.equal('woke' in (await once(client(), { asleep: async () => { throw new Error('no look'); } })), false);
});

test('daySummary over a day of lines', () => {
  const lines = [];
  for (let i = 0; i < 288; i++) {
    const at = new Date(Date.parse('2026-12-07T00:00:00Z') + i * 300_000).toISOString();
    const ok = i % 48 !== 7;
    lines.push({ at, ok, step: ok ? null : 'act', refusal: ok ? null : 'timeout', signin_s: 2, receipt_s: ok ? 1 + (i % 4) : null, ...(i % 24 === 0 ? { woke: true } : {}) });
  }
  lines.push({ at: '2026-12-08T00:00:10.000Z', ok: true, receipt_s: 99 });
  assert.deepEqual(daySummary(lines, '2026-12-07'), { day: '2026-12-07', runs: 288, failures: 6, receipt_median_s: 2, receipt_worst_s: 4, woke_share: 0.04 });
  assert.deepEqual(daySummary(lines, '2026-12-01'), { day: '2026-12-01', runs: 0, failures: 0, receipt_median_s: null, receipt_worst_s: null, woke_share: null });
});

test('--day prints the day\'s summary from canary.jsonl; lines older than eight days are dropped on reading', () => {
  const dir = mkdtempSync(join(tmpdir(), 'canary-'));
  const out = join(dir, 'canary.jsonl');
  writeFileSync(out, [
    { at: '2026-11-20T10:00:00.000Z', ok: true, receipt_s: 9 },
    { at: '2026-12-06T10:00:00.000Z', ok: true, receipt_s: 1.5 },
    { at: '2026-12-06T10:05:00.000Z', ok: false, step: 'status', refusal: 'not-connected', receipt_s: null },
    { at: '2026-12-06T10:10:00.000Z', ok: true, receipt_s: 2.5, woke: true },
  ].map((l) => JSON.stringify(l)).join('\n') + '\nnot json\n');
  const r = spawnSync(process.execPath, [CANARY, '--day', '2026-12-06', '--out', out], { encoding: 'utf8' });
  assert.equal(r.status, 0, r.stderr);
  assert.deepEqual(JSON.parse(r.stdout), { day: '2026-12-06', runs: 3, failures: 1, receipt_median_s: 2, receipt_worst_s: 2.5, woke_share: 0.33 });
  assert.equal(readLines(out, Date.parse('2026-12-07T00:00:00Z')).length, 3);
});

test('with CANARY_SOUL unset the run says it is not configured and ends green', () => {
  const env = { ...process.env };
  delete env.CANARY_SOUL;
  const r = spawnSync(process.execPath, [CANARY, '--client', 'x/soul.mjs', '--world', 'https://example.invalid/w/x', '--state', 's', '--out', 'o', '--sink', 'dry'], { encoding: 'utf8', env });
  assert.equal(r.status, 0);
  assert.equal(r.stdout.trim(), 'canary: not configured');
});

test('the secret: --pack takes a home\'s two files, writeHome puts them back beside the client, 0600; --pack never to a terminal', () => {
  const dir = mkdtempSync(join(tmpdir(), 'canary-'));
  const home = join(dir, 'paired', '.souls');
  mkdirSync(home, { recursive: true });
  const config = { worlds: { 'release-probe': { url: 'https://example.invalid', gateway: 'wss://example.invalid/w/release-probe/v2/ws' } } };
  const creds = { souls: { 's_ab-0': { 'release-probe': { token: TOKEN } } } };
  writeFileSync(join(home, 'config.json'), JSON.stringify(config));
  writeFileSync(join(home, 'credentials.json'), JSON.stringify(creds));
  writeFileSync(join(home, 'pairing.log'), 'not carried');
  const secret = pack(home);
  assert.deepEqual(Object.keys(JSON.parse(secret)), ['config.json', 'credentials.json']);
  const put = writeHome(join(dir, 'runner', 'soul.mjs'), secret);
  assert.equal(put, join(dir, 'runner', '.souls'));
  assert.deepEqual(JSON.parse(readFileSync(join(put, 'credentials.json'), 'utf8')), creds);
  assert.equal(statSync(join(put, 'credentials.json')).mode & 0o777, 0o600);
  assert.equal(statSync(put).mode & 0o777, 0o700);
  assert.throws(() => writeHome(join(dir, 'runner', 'soul.mjs'), 'nope'), (e) => !e.message.includes(TOKEN) && /not JSON/.test(e.message));
});

test('the client is fetched as soul.mjs, else eden.mjs, and kept only when its .sha256 agrees', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'canary-'));
  const bytes = Buffer.from('#!/usr/bin/env node\n// a client\n');
  const { createHash } = await import('node:crypto');
  const sum = createHash('sha256').update(bytes).digest('hex');
  const served = (files) => async (url) => {
    const name = new URL(url).pathname.split('/').pop();
    return name in files ? new Response(files[name]) : new Response('no', { status: 404 });
  };
  const to = join(dir, 'souls', 'soul.mjs');
  assert.deepEqual(await clientFetch('https://example.invalid/w/x/', to, { fetchImpl: served({ 'eden.mjs': bytes, 'eden.mjs.sha256': `${sum}  eden.mjs\n` }) })(60_000), { ok: true });
  assert.deepEqual(readFileSync(to), bytes);
  assert.deepEqual(await clientFetch('https://example.invalid/w/x', to, { fetchImpl: served({ 'soul.mjs': bytes, 'soul.mjs.sha256': `${'0'.repeat(64)}  soul.mjs\n` }) })(60_000), { ok: false, refusal: 'checksum' });
  assert.deepEqual(await clientFetch('https://example.invalid/w/x', to, { fetchImpl: served({}) })(60_000), { ok: false, refusal: 'http-404' });
  const line = await once(client(), { fetchClient: async () => ({ ok: false, refusal: 'http-404' }) });
  assert.deepEqual([line.step, line.refusal], ['fetch', 'http-404']);
});

test('answerOf takes the last JSON line, and none from text', () => {
  assert.deepEqual(answerOf('words\n{"ok":true}\n'), { ok: true });
  assert.equal(answerOf('Approve this Soul: open this link\n'), null);
});
