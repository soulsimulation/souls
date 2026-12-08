// `pending --check` for an owner's scheduler (Engine v2 R20, #3328), against the real directory (`directoryd`, its
// mailbox), the real gateway (`gatewayd --mailbox`) and the world's end of it (`worldd gateway-link`), as R13's
// mail.test.mjs runs them. Run from v2/ after `cargo build -p gatewayd -p worldd -p directoryd --locked`, with
// replica's wasm-bindgen package in target/wasm-load/pkg. R20_REPORT=1 prints the timings, for the PR.

import { strict as assert } from 'node:assert';
import { spawn, spawnSync } from 'node:child_process';
import { createHash, randomBytes } from 'node:crypto';
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { performance } from 'node:perf_hooks';
import { after, before, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { DEFAULT_PKG, call, request } from '../daemon/client.mjs';
import { runtimeOf } from '../home/home.mjs';
import { soulDirOf } from '../memory/memory.mjs';
import { stopThenRemove } from '../../../tools/teardown/stop.mjs';

const v2 = resolve(dirname(fileURLToPath(import.meta.url)), '../../..');
const bin = (n) => process.env[n.toUpperCase()] ?? join(v2, 'target/debug', n);
const CLI = join(v2, 'client/src/cli/souls.mjs');
const PKG = process.env.SOULS_REPLICA_PKG ?? DEFAULT_PKG;
const SOUL = 's_r20test';
const WORLD_SCOPE = '2b'.repeat(16);
const LAMP = `${WORLD_SCOPE}-3`; // the Soul's own lamp (daemon.test.mjs says why)
const GRANT = `soul-${WORLD_SCOPE}-2`;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const dir = mkdtempSync(join(tmpdir(), 'souls-r20-'));
const home = join(dir, '.souls');
const token = `${GRANT}.${randomBytes(32).toString('hex')}`;
const procs = [];
const report = {};
let directory, rt;

function run(path, args, ready) {
  const p = spawn(path, args, { stdio: ['ignore', 'pipe', 'pipe'] });
  procs.push(p);
  return new Promise((ok, fail) => {
    let out = '';
    p.stdout.on('data', (d) => { out += d; const m = ready.exec(out); if (m) ok(m); });
    p.stderr.on('data', (d) => { out += d; });
    p.on('exit', (c) => fail(new Error(`${path} ended (${c}): ${out}`)));
  });
}

async function waitFor(f, ms = 5000) {
  const until = Date.now() + ms;
  for (;;) {
    const v = await f();
    if (v) return v;
    if (Date.now() > until) throw new Error('timed out');
    await sleep(10);
  }
}

const mailbox = (path, body) => fetch(`http://${directory}/v1/mailbox/${path}`, { method: 'POST', body: JSON.stringify(body) }).then((r) => r.json());
const ask = (req, ms = 5000) => request(rt.socket, req, ms);
/** The thin command as a scheduler runs it: its exit code, what it printed, and how long it took. */
const souls = (...args) => {
  const t0 = performance.now();
  const r = spawnSync(process.execPath, [CLI, ...args], { cwd: dir, env: { PATH: process.env.PATH, SOULS_HOME: home, SOULS_REPLICA_PKG: PKG }, encoding: 'utf8' });
  return { code: r.status, out: r.stdout, err: r.stderr, ms: performance.now() - t0 };
};
const sent = () => JSON.parse(readFileSync(rt.state, 'utf8')).sequence;
const arrivals = () => { try { return readFileSync(join(dir, 'world', 'arrivals.txt'), 'utf8'); } catch { return ''; } };

before(async () => {
  const world = join(dir, 'w.sock'), tokens = join(dir, 'tokens.txt'), key = join(dir, 'mailbox.key');
  writeFileSync(tokens, `${GRANT} ${createHash('sha256').update(token).digest('hex')}\n`);
  writeFileSync(key, randomBytes(32).toString('hex'), { mode: 0o600 });
  mkdirSync(join(dir, 'world', 'receipts'), { recursive: true });
  const wl = spawn(bin('worldd'), ['gateway-link', '--socket', world, '--lineage', randomBytes(16).toString('hex'), '--epoch', '1',
    '--arrivals', join(dir, 'world', 'arrivals.txt'), '--roots', join(dir, 'world', 'roots.txt'), '--rooms', '1', '--bodies', '4'], { stdio: 'ignore' });
  procs.push(wl);
  await waitFor(() => { try { return statSync(world).isSocket(); } catch { return false; } });
  [, directory] = await run(bin('directoryd'), ['--listen', '127.0.0.1:0', '--public-url', 'http://127.0.0.1:1',
    '--store', join(dir, 'accounts.db'), '--test-sign-in', '--mailbox-key', key], /listening on (\S+)\n/);
  const [, gateway] = await run(bin('gatewayd'), ['--listen', '127.0.0.1:0', '--world', world, '--tokens', tokens,
    '--build', `1220${'ab'.repeat(32)}`, '--receipts', join(dir, 'world', 'receipts'), '--mailbox', directory, '--mailbox-key', key], /listening (\S+)\n/);
  mkdirSync(home);
  writeFileSync(join(home, 'config.json'), JSON.stringify({ worlds: { local: { url: 'http://127.0.0.1/', gateway: `ws://${gateway}/v2/ws` } } }));
  writeFileSync(join(home, 'credentials.json'), JSON.stringify({ souls: { [SOUL]: { local: { token } } } }), { mode: 0o600 });
  chmodSync(join(home, 'credentials.json'), 0o600);
  rt = runtimeOf(home, SOUL);
  await call(home, SOUL, { op: 'status' }, { pkg: PKG });
  await waitFor(async () => (await ask({ op: 'status' })).connected, 10_000);
});

after(async () => {
  await ask({ op: 'stop' }).catch(() => {});
  if (process.env.R20_REPORT) console.log(JSON.stringify(report));
  await stopThenRemove(procs, dir);
});

test('A1: pending --check prints nothing; it exits 1 with nothing waiting, 0 while a message waits, 1 once it is served', async () => {
  await ask({ op: 'wait', seconds: 0 }); // what happened at sign-in, taken
  const idle = souls('pending', '--check');
  assert.deepEqual([idle.code, idle.out, idle.err], [1, '', ''], 'nothing waits');
  const { id } = await mailbox('put', { soul: GRANT, text: 'switch on your lamp' });
  const due = await waitFor(() => { const r = souls('pending', '--check'); return r.code === 0 && r; });
  assert.deepEqual([due.out, due.err], ['', ''], 'a message waits: exit 0, and nothing printed');
  assert.equal(souls('pending', '--check').code, 0, 'the check took nothing: it still waits');
  // A turn reads it and serves it with the thin command, as the scheduled prompt says.
  const read = JSON.parse(souls('wait', '0').out);
  assert.ok(read.events.some((e) => e.kind === 'mail' && e.id === id), JSON.stringify(read));
  const acted = JSON.parse(souls('act', `r2:switch_on:${LAMP}`, '--for', id).out);
  assert.equal(acted.ok, true, JSON.stringify(acted));
  const closed = await waitFor(async () => { const r = await mailbox('read', { id }); return r.state !== 'open' && r; });
  assert.equal(closed.state, 'done');
  await waitFor(() => souls('pending', '--check').code === 1);
  // A wake the budget lets through waits too; the check hands nothing (the reader still gets it).
  await ask({ op: 'wake', do: 'add', rule: { when: { event: 'eden:say', toMe: true }, why: 'someone spoke to you' } });
  await ask({ op: 'event', event: { name: 'eden:say', actor: 's_ada', toMe: true } });
  assert.equal(souls('pending', '--check').code, 0, 'a wake waits');
  assert.equal((await ask({ op: 'wait', seconds: 0 })).wakes?.length, 1, 'the check did not take it');
  await ask({ op: 'look' }); // the turn confirms it
  assert.equal(souls('pending', '--check').code, 1);
});

test('A2: with the daemon stopped, pending --check starts it and sends no intent', async () => {
  await ask({ op: 'stop' });
  await waitFor(() => !existsSync(rt.lock));
  const before = { sequence: sent(), arrivals: arrivals() };
  // A message written while the daemon is down is there once it signs in.
  const { id } = await mailbox('put', { soul: GRANT, text: 'are you there?' });
  const t0 = performance.now(), first = souls('pending', '--check');
  report.coldMs = Math.round(performance.now() - t0);
  assert.equal(first.out, '');
  assert.ok(existsSync(rt.lock), 'the daemon runs');
  const st = await ask({ op: 'status' });
  assert.equal(st.connected, true);
  report.coldFirstExit = first.code;
  assert.equal(first.code, 0, 'the message written while it was down is seen on the first check');
  await sleep(500);
  assert.equal(sent(), before.sequence, 'no intent: the sequence is unchanged');
  assert.equal((await ask({ op: 'status' })).sent, 0, 'nothing sent since it started');
  assert.equal(arrivals(), before.arrivals, 'nothing reached the world');
  await ask({ op: 'act', verb: 'r2:switch_off', target: LAMP, for: id }); // served, so A5 starts with nothing waiting
  await waitFor(async () => (await mailbox('read', { id })).state !== 'open');
});

test('A5: with the daemon up, its median time is under 100 ms', async () => {
  await waitFor(() => souls('pending', '--check').code === 1);
  const ms = [];
  for (let k = 0; k < 21; k++) {
    const r = souls('pending', '--check');
    assert.equal(r.code, 1);
    ms.push(r.ms);
  }
  ms.sort((a, b) => a - b);
  report.medianMs = Math.round(ms[10]);
  report.rangeMs = [Math.round(ms[0]), Math.round(ms[20])];
  // A wall-clock bar (a node start and a socket ask each time): a loaded runner misses it with no fault in the code, so
  // it is asserted in the speed bars' step (v2/tools/ci.sh `speed_bars`, V2_SPEED_BARS=1), as A3's is.
  if (process.env.V2_SPEED_BARS) assert.ok(ms[10] < 100, `median ${ms[10]} ms`);
});

test('help schedule-wake gives the gated line for any harness, Claude Code and Codex', () => {
  const h = JSON.parse(souls('help', 'schedule-wake').out);
  assert.equal(h.ok, true);
  for (const k of ['any', 'claude', 'codex']) assert.match(h.command[k], /pending --check && /);
  assert.match(h.command.claude, /claude -p '.*' --allowedTools 'Bash\(node:\*\)'$/);
  assert.match(h.prompt, / pending\. For each message under open/);
  assert.match(h.prompt, /ack <its id>/);
  assert.match(h.prompt, /--for <its id>/);
});

test('away claims survive restart, readers cannot steal them, and owner return revokes authority', async () => {
  await ask({ op: 'away', do: 'mode', enabled: true, generation: 'test-generation' });
  await ask({ op: 'wake', do: 'add', rule: { when: { event: 'test:appointment' }, why: 'check dinner' } });
  await ask({ op: 'event', event: { name: 'test:appointment', actor: 'other' } });
  const snap = await ask({ op: 'away', do: 'snapshot' });
  assert.equal(snap.ok, true, JSON.stringify(snap));
  const wakeIds = snap.pending.filter(w => w.kind === 'wake').map(w => w.wakeId);
  assert.ok(wakeIds.length);
  const req = { op: 'away', do: 'claim', generation: 'test-generation', turnId: 'test-turn', wakeIds };
  assert.equal((await ask(req)).ok, true);
  await ask({ op: 'stop' }); await waitFor(() => !existsSync(rt.lock));
  await call(home, SOUL, { op: 'status' }, { pkg: PKG });
  assert.equal((await ask(req)).ok, true, 'same claim after restart');
  assert.equal((await ask({ op: 'pending', list: true })).wakes, undefined, 'unrelated reader cannot take claimed work');
  const away = { generation: req.generation, turnId: req.turnId };
  assert.equal((await ask({ op: 'pending', list: true, away })).wakes.length, wakeIds.length);
  assert.equal((await ask({ op: 'presence', do: 'claim', sessionId: 'owner-chat' })).ok, true);
  const before = sent();
  const refused = await ask({ op: 'act', verb: 'r2:switch_on', target: LAMP, away });
  assert.equal(refused.code, 'away-owner-present', JSON.stringify(refused));
  assert.equal(sent(), before);
  const ownerRead = await ask({ op: 'pending', list: true });
  assert.equal(ownerRead.wakes?.length, wakeIds.length, 'owner chat receives revoked unattended wakes');
  await ask({ op: 'look' });
  await ask({ op: 'presence', do: 'release', sessionId: 'owner-chat' });
  assert.equal((await ask({ op: 'pending', list: true, away })).code, 'away-claim-missing');
});

test('missed-only work survives repeated snapshots and a restart; off keeps intentions and the owner\'s scheduled acts', async () => {
  const memory = join(soulDirOf(home, SOUL), 'memory'); mkdirSync(memory, { recursive: true });
  const file = join(memory, 'schedule.md'), at = new Date(Date.now() - 10_000).toISOString();
  writeFileSync(file, `- s90 · ${at} · wake check the missed dinner · missed tell\n`);
  const snap = await waitFor(async () => {
    const s = await ask({ op: 'away', do: 'snapshot' }); return s.pending.some(w => w.missed?.id === 's90') && s;
  });
  const id = snap.pending.find(w => w.missed?.id === 's90').wakeId;
  assert.equal((await ask({ op: 'pending' })).due, true);
  await ask({ op: 'stop' }); await waitFor(() => !existsSync(rt.lock));
  await call(home, SOUL, { op: 'status' }, { pkg: PKG });
  assert.equal((await ask({ op: 'away', do: 'snapshot' })).pending.filter(w => w.wakeId === id).length, 1);
  const area = join(home, 'away'); mkdirSync(area, { recursive: true });
  writeFileSync(join(area, 'state.json'), JSON.stringify({ enabled: false, generation: 'off-generation' }));
  const before = sent();
  writeFileSync(file, `- s91 · ${new Date(Date.now() + 500).toISOString()} · act r2:switch_on:${LAMP}\n`);
  await waitFor(() => sent() > before);
  assert.ok(sent() > before, 'the off file stops unattended turns only: the owner\'s scheduled act still goes');
  assert.match(readFileSync(file, 'utf8'), /s91/, 'owner intention stays on disk');
  const direct = await ask({ op: 'act', verb: 'r2:switch_off', target: LAMP });
  assert.equal(direct.ok, true, JSON.stringify(direct));
  assert.ok(sent() > before, 'direct owner command still goes');
  const cancelled = await ask({ op: 'away', do: 'cancel', intentionId: 's91' });
  assert.equal(cancelled.ok, true, JSON.stringify(cancelled));
  assert.equal(cancelled.activeAct, 'unchanged');
  assert.equal(readFileSync(file, 'utf8').includes('s91'), false);
  const after = await ask({ op: 'away', do: 'snapshot' });
  assert.equal(after.cancelled.at(-1).intentionId, 's91');
  assert.equal(after.intentions.some(i => i.intentionId === 's91'), false);
});

test('owner readers receive retained wakes after away off and confirm on their next command', async () => {
  await ask({ op: 'wake', do: 'budget', hour: 20, day: 30 });
  const owner = await ask({ op: 'pending', list: true });
  assert.ok(owner.wakes?.some(w => w.missed?.id === 's90'), JSON.stringify(owner));
  await ask({ op: 'look' });
  assert.equal((await ask({ op: 'wake', do: 'list' })).held, 0);
});

test('a delayed old cancellation cannot cancel a new scheduled intention', async () => {
  const first = JSON.parse(souls('schedule', 'add', 'in 1h', 'wake', 'review dinner').out);
  assert.equal(first.ok, true, JSON.stringify(first));
  const firstId = first.added?.id ?? first.added ?? first.entry?.id;
  assert.equal(typeof firstId, 'string', JSON.stringify(first));
  assert.equal((await ask({ op: 'away', do: 'cancel', intentionId: firstId })).ok, true);
  const next = JSON.parse(souls('schedule', 'add', 'in 2h', 'wake', 'review visit').out);
  const nextId = next.added?.id ?? next.added ?? next.entry?.id;
  assert.notEqual(nextId, firstId);
  assert.equal((await ask({ op: 'away', do: 'cancel', intentionId: firstId })).code, 'away-intention-not-found');
  assert.ok((await ask({ op: 'away', do: 'snapshot' })).intentions.some(i => i.intentionId === nextId));
});
