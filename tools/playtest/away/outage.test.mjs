// Source-first checks; native/client/OS execution is not implied by these fixtures.
import { test } from 'node:test';
import { strict as assert } from 'node:assert';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import { syncBuiltinESMExports } from 'node:module';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { controlledDaemonOutage } from './outage.mjs';
import { outputFolder, ROOT } from './run.mjs';

function fixture(label) {
  const out = outputFolder(join(ROOT, '.local/away', `outage-${label}-${process.pid}`));
  const checkout = join(out, 'source'), home = join(out, 'owner-one/.souls'), scope = join(out, 'actor-commands');
  const revision = execFileSync('git', ['rev-parse', '632a8c3b0^{commit}'], { cwd: ROOT, encoding: 'utf8' }).trim();
  const helperDir = join(checkout, 'v2/client/src/away'); mkdirSync(helperDir, { recursive: true });
  const files = ['v2/client/src/away/state.mjs', 'v2/client/src/away/process.mjs', 'v2/client/src/away/dispatcher.mjs',
    'v2/client/src/away/budget.mjs', 'v2/client/src/away/log.mjs', 'v2/client/src/daemon/client.mjs', 'v2/client/src/home/home.mjs', 'tools/lib/is-main.mjs'];
  for (const path of files) { const file = join(checkout, path); mkdirSync(dirname(file), { recursive: true }); writeFileSync(file, execFileSync('git', ['show', `${revision}:${path}`], { cwd: ROOT })); }
  mkdirSync(join(home, 'away/jobs'), { recursive: true }); mkdirSync(scope);
  const id = 'game.soul.away.' + createHash('sha256').update(home).digest('hex').slice(0, 12);
  const job = { id, platform: process.platform, file: join(home, 'away/jobs', id + (process.platform === 'darwin' ? '.plist' : '.timer')),
    ...(process.platform === 'linux' ? { service: join(home, 'away/jobs', id + '.service') } : {}) };
  for (const file of [job.file, job.service].filter(Boolean)) writeFileSync(file, 'existing installed fixture job bytes');
  const stateFile = join(home, 'away/state.json');
  const state = { enabled: true, generation: 'original-generation', delivered: [100, 200], observed: {}, job };
  writeFileSync(stateFile, JSON.stringify(state));
  writeFileSync(join(out, 'setup-complete.json'), JSON.stringify({ scene: 'closed-lid', model: 'gpt-6.1-terra', status: 'completed', actor: 'real-fixture-director', startedAt: 0, endedAt: 100_000 }));
  const calls = [], rows = []; let now = 120_000;
  const seats = Array.from({ length: 5 }, (_, i) => ({ home, soul: `s_fixture-${i}`, info: () => ({ body: `fixture-body-${i}` }),
    cli: async (...args) => { calls.push(args[0]); return args[0] === 'status' ? { ok: true, connected: true, soul: `s_fixture-${i}`, body: `fixture-body-${i}`, pid: 200 + i + (now >= 720_000 ? 10 : 0) } : { ok: true }; } }));
  const options = { fixture: { f: { checkout, revision }, seats }, out, commandScope: scope, model: 'gpt-6.1-terra', startedAt: 0,
    journal: row => rows.push(row), now: () => now, wait: async ms => { now += ms; }, pidAlive: () => false };
  return { out, home, state, stateFile, scope, calls, rows, options, checkout, helperDir, setNow: value => { now = value; },
    stop: { kind: 'daemon-stop', scheduledAt: 120_000 }, start: { kind: 'daemon-start', scheduledAt: 720_000 },
    cleanup: () => rmSync(out, { recursive: true, force: true }) };
}

test('exact pinned helper excludes a competing dispatcher through the fixed outage boundary', async () => {
  const f = fixture('held'); const adapter = controlledDaemonOutage(f.options);
  try {
    const raw = readFileSync(f.stateFile);
    assert.equal((await adapter.stop(f.stop)).applied, true);
    const helper = await import(pathToFileURL(join(f.helperDir, 'state.mjs')).href);
    assert.equal(helper.lock(f.home), null, 'the actual pinned dispatcher lock must be busy');
    const { dispatch } = await import(pathToFileURL(join(f.helperDir, 'dispatcher.mjs')).href);
    let daemonReads = 0, modelCalls = 0;
    const dispatched = await dispatch({ home: f.home, souls: f.options.fixture.seats.map(s => s.soul),
      ask: async () => { daemonReads++; throw Error('No daemon call allowed under exclusion.'); },
      run: async () => { modelCalls++; throw Error('No model call allowed under exclusion.'); } });
    assert.equal(dispatched.reason, 'turn-running'); assert.equal(daemonReads, 0); assert.equal(modelCalls, 0);
    const count = f.calls.length;
    f.setNow(180_000);
    adapter.verifyPoint({ kind: 'address', scheduledAt: 180_000 });
    assert.equal(f.calls.length, count, 'no owner daemon/model command occurs during the held interval');
    assert.deepEqual(readFileSync(f.stateFile), raw);
    f.setNow(720_000);
    assert.equal((await adapter.start(f.start)).applied, true);
    assert.deepEqual(readFileSync(f.stateFile), raw, 'mode and raw budget are never rewritten');
    const release = helper.lock(f.home); assert.equal(typeof release, 'function'); release();
    assert.match(f.rows.find(row => row.type === 'outage-helper').files[0].sha256, /^[a-f0-9]{64}$/);
  } finally { await adapter.close(); f.cleanup(); }
});

for (const kind of ['live-lock', 'orphan-child', 'active-owner-command']) test(`outage refuses ${kind} without daemon or model calls`, async () => {
  const f = fixture(kind); const adapter = controlledDaemonOutage(f.options);
  try {
    if (kind === 'live-lock') { const dir = join(f.home, 'away/turn.lock'); mkdirSync(dir); writeFileSync(join(dir, 'owner.json'), JSON.stringify({ pid: process.pid, token: 'another-live-owner' })); }
    if (kind === 'orphan-child') writeFileSync(join(f.home, 'away/child.json'), JSON.stringify({ pid: process.pid, turnId: 'orphan-record' }));
    if (kind === 'active-owner-command') writeFileSync(join(f.scope, 'fixture.active'), '');
    assert.equal((await adapter.stop(f.stop)).applied, false);
    assert.equal(f.calls.length, 0);
  } finally { await adapter.close(); f.cleanup(); }
});

test('escaping job metadata and symlinked helper refuse before helper hash reads', async () => {
  const f = fixture('containment'); const adapter = controlledDaemonOutage(f.options);
  const originalRead = fs.readFileSync; let helperReads = 0, escapingReads = 0;
  try {
    const outside = join(f.out, 'outside-job');
    f.state.job.file = outside; writeFileSync(f.stateFile, JSON.stringify(f.state));
    fs.readFileSync = (file, ...args) => { if (file === outside) escapingReads++; if (f.helperDir === dirname(String(file))) helperReads++; return originalRead(file, ...args); };
    syncBuiltinESMExports();
    assert.equal((await adapter.stop(f.stop)).applied, false);
    assert.equal(helperReads, 0); assert.equal(escapingReads, 0);
    rmSync(join(f.helperDir, 'state.mjs'));
    symlinkSync(join(f.out, 'must-not-be-read'), join(f.helperDir, 'state.mjs'));
    const result = await adapter.stop(f.stop);
    assert.equal(result.applied, false); assert.match(result.reason, /containment/);
    assert.equal(f.calls.length, 0); assert.equal(existsSync(join(f.home, 'away/turn.lock')), false);
  } finally { fs.readFileSync = originalRead; syncBuiltinESMExports(); await adapter.close(); f.cleanup(); }
});

test('partial quit failure releases its own lock without reconstructing mode', async () => {
  const f = fixture('partial'); f.options.fixture.seats[1].cli = async op => op === 'status' ? { ok: true, connected: true, soul: 's_fixture-1', body: 'fixture-body-1', pid: 201 } : { ok: false };
  const adapter = controlledDaemonOutage(f.options);
  try {
    const raw = readFileSync(f.stateFile);
    assert.equal((await adapter.stop(f.stop)).applied, false);
    assert.equal(existsSync(join(f.home, 'away/turn.lock')), false);
    assert.deepEqual(readFileSync(f.stateFile), raw);
  } finally { await adapter.close(); f.cleanup(); }
});

test('cancellation releases token-owned lock and leaves shortened outage UNKNOWN', async () => {
  const f = fixture('cancel'), signal = new AbortController();
  const adapter = controlledDaemonOutage({ ...f.options, signal: signal.signal });
  try {
    assert.equal((await adapter.stop(f.stop)).applied, true);
    signal.abort(); await adapter.close();
    assert.equal(existsSync(join(f.home, 'away/turn.lock')), false);
    assert.equal(f.rows.some(row => row.type === 'outage-release' && row.interrupted), true);
    f.setNow(720_000); assert.equal((await adapter.start(f.start)).applied, false);
  } finally { await adapter.close(); f.cleanup(); }
});

test('a suppressed pinned-helper release error cannot be reported as released', async () => {
  const f = fixture('release-error'), adapter = controlledDaemonOutage(f.options), originalRm = fs.rmSync;
  try {
    assert.equal((await adapter.stop(f.stop)).applied, true);
    fs.rmSync = (path, ...args) => { if (path === join(f.home, 'away/turn.lock')) throw Error('Injected filesystem refusal'); return originalRm(path, ...args); };
    syncBuiltinESMExports();
    await assert.rejects(adapter.close(), /release did not remove/);
    assert.equal(existsSync(join(f.home, 'away/turn.lock')), true);
  } finally { fs.rmSync = originalRm; syncBuiltinESMExports(); await adapter.close(); f.cleanup(); }
});

test('partial recursive lock removal refuses reconnect when its owner record is gone', async () => {
  const f = fixture('partial-release'), adapter = controlledDaemonOutage(f.options), originalRm = fs.rmSync;
  const lockDir = join(f.home, 'away/turn.lock');
  try {
    assert.equal((await adapter.stop(f.stop)).applied, true);
    const callsBeforeRecovery = f.calls.length;
    fs.rmSync = (path, ...args) => {
      if (path === lockDir) {
        originalRm(join(lockDir, 'owner.json'));
        throw Error('Recursive removal failed after removing the owner record');
      }
      return originalRm(path, ...args);
    };
    syncBuiltinESMExports();
    f.setNow(720_000);
    assert.equal((await adapter.start(f.start)).applied, false);
    assert.equal(existsSync(lockDir), true);
    assert.equal(existsSync(join(lockDir, 'owner.json')), false);
    assert.equal(f.calls.length, callsBeforeRecovery, 'unverified release must not reconnect daemons');
    assert.equal(f.rows.some(row => row.type === 'outage-release'), false);
    await assert.rejects(adapter.close());
  } finally {
    fs.rmSync = originalRm; syncBuiltinESMExports();
    try { await adapter.close(); } catch { /* The asserted ownerless lock requires external resolution. */ }
    f.cleanup();
  }
});

test('recovery evidence separates release, invocation and verified connected response', async () => {
  const f = fixture('recovery-times'), adapter = controlledDaemonOutage(f.options);
  for (const seat of f.options.fixture.seats) {
    const cli = seat.cli;
    seat.cli = async (...args) => {
      const answer = await cli(...args);
      if (args[0] === 'status' && f.rows.some(row => row.type === 'outage-release')) {
        const previous = f.rows.filter(row => row.type === 'outage-recovery-connected').length;
        f.setNow(720_000 + (previous + 1) * 75);
      }
      return answer;
    };
  }
  try {
    assert.equal((await adapter.stop(f.stop)).applied, true);
    f.setNow(720_000);
    assert.equal((await adapter.start(f.start)).applied, true);
    const row = f.rows.find(row => row.type === 'outage-restarted');
    assert.equal(row.releaseVerifiedAt, 720_000);
    assert.equal(row.recoveryInvokedAt, 720_000);
    assert.equal(row.firstVerifiedConnectedAt, 720_075);
    assert.deepEqual(row.restarted.map(item => [item.invokedAt, item.verifiedConnectedAt]),
      [[720_000, 720_075], [720_075, 720_150], [720_150, 720_225], [720_225, 720_300], [720_300, 720_375]]);
    assert.equal(row.allDeadDurationMs, 'UNKNOWN', 'the installed scheduler can reconnect after release before a client response');
    assert.equal(Object.hasOwn(row, 'actualAllDeadMs'), false);
    assert.equal(Object.hasOwn(row, 'firstReconnectAt'), false);
  } finally { await adapter.close(); f.cleanup(); }
});

test('early restore and modified helper cannot become successful recovery', async () => {
  const f = fixture('early'); const adapter = controlledDaemonOutage(f.options);
  try {
    assert.equal((await adapter.stop(f.stop)).applied, true);
    f.setNow(719_999); assert.equal((await adapter.start(f.start)).applied, false);
  } finally { await adapter.close(); f.cleanup(); }
  const bad = fixture('hash'); writeFileSync(join(bad.helperDir, 'process.mjs'), 'changed helper');
  const a = controlledDaemonOutage(bad.options);
  try { assert.equal((await a.stop(bad.stop)).applied, false); assert.equal(bad.calls.length, 0); }
  finally { await a.close(); bad.cleanup(); }
});
