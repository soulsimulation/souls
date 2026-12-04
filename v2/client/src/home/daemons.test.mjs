// #5893: `daemons`, `reap` and `doctor`'s report across homes. The parsing is checked on fixed process-table text
// (macOS/Linux `ps` and Windows' PowerShell JSON); the whole path on real processes: stand-in daemons, started as the
// client starts its own (`<client>/daemon/daemon.mjs --home <home> --soul <id> --pkg <pkg>`), are found by this
// machine's `ps`, asked over their sockets and stopped. Only this test's own homes are ever reaped.
import { strict as assert } from 'node:assert';
import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, test } from 'node:test';
import { daemonOf, daemons, elapsed, processes, reap, reapable, reapReason } from './daemons.mjs';
import { doctor } from './commands.mjs';
import { clientOf, outdated } from './home.mjs';

const dir = mkdtempSync(join(tmpdir(), 'souls-reap-'));
const kids = [];
after(() => {
  for (const k of kids) if (k.exitCode === null && k.signalCode === null) { try { process.kill(k.detached ? -k.pid : k.pid, 'SIGKILL'); } catch { /* gone */ } }
  rmSync(dir, { recursive: true, force: true });
});

test('a client is named by its unpacked folder; older is by version, and a daemon naming none is from before', () => {
  assert.deepEqual(clientOf('/h/.souls/bin/client/0.155.0-0123456789abcdef/v2/client/src/daemon/daemon.mjs'), { version: '0.155.0', digest: '0123456789abcdef' });
  assert.deepEqual(clientOf('C:\\h\\.souls\\bin\\client\\0.9.10-0123456789abcdef\\v2\\x.mjs'), { version: '0.9.10', digest: '0123456789abcdef' });
  assert.deepEqual(clientOf('/repo/v2/client/src/daemon/daemon.mjs'), { version: null, digest: null });
  assert.equal(outdated({ version: '0.154.9' }, '0.155.0'), true);
  assert.equal(outdated({ version: '0.155.0' }, '0.155.0'), false);
  assert.equal(outdated({ version: '0.156.0' }, '0.155.0'), false);
  assert.equal(outdated(undefined, '0.155.0'), true, 'a daemon from before 0.155 names no client');
  assert.equal(outdated({ version: null }, '0.155.0'), false, 'source is never older');
  assert.equal(outdated({ version: '0.1.0' }, null), false, 'no current client known');
});

test('ps and PowerShell rows give each daemon with its home, Soul, client, memory and uptime; other processes are dropped', () => {
  assert.equal(elapsed('05:07'), 307); assert.equal(elapsed('02:00:01'), 7201); assert.equal(elapsed('3-00:00:10'), 259210);
  const ps = [
    '  101  20480     1-02:03:04 /usr/bin/node /a b/.souls/bin/client/0.154.0-0123456789abcdef/v2/client/src/daemon/daemon.mjs --home /a b/.souls --soul s_one-1 --pkg /a b/.souls/bin/lib/x --ready-fd 3',
    '  102   1024          00:09 /usr/bin/node /repo/v2/client/src/daemon/daemon.mjs --home /r/.souls --soul c_god-2 --pkg /repo/v2/target/wasm-load/pkg',
    '  103   1024          00:09 /usr/bin/node /repo/v2/client/src/cli/souls.mjs look --soul s_one-1',
    '  104   1024          00:09 vim daemon.mjs',
  ].join('\n');
  assert.deepEqual(processes({ platform: 'darwin', uid: 501, exec: (cmd, args) => { assert.equal(cmd, 'ps'); assert.deepEqual(args.slice(0, 2), ['-U', '501']); return ps; } }), [
    { pid: 101, home: '/a b/.souls', soul: 's_one-1', client: { version: '0.154.0', digest: '0123456789abcdef' }, rssBytes: 20480 * 1024, upS: 93784 },
    { pid: 102, home: '/r/.souls', soul: 'c_god-2', client: { version: null, digest: null }, rssBytes: 1048576, upS: 9 },
  ]);
  const win = JSON.stringify({ ProcessId: 7, WorkingSetSize: 5000, Up: 60, CommandLine: '"C:\\node\\node.exe" "C:\\U s\\.souls\\bin\\client\\0.155.0-0123456789abcdef\\v2\\client\\src\\daemon\\daemon.mjs" --home "C:\\U s\\.souls" --soul s_w-1 --pkg "C:\\U s\\.souls\\bin\\lib\\l"' });
  assert.deepEqual(processes({ platform: 'win32', exec: (cmd) => { assert.equal(cmd, 'powershell.exe'); return win; } }),
    [{ pid: 7, home: 'C:\\U s\\.souls', soul: 's_w-1', client: { version: '0.155.0', digest: '0123456789abcdef' }, rssBytes: 5000, upS: 60 }]);
  assert.equal(daemonOf('node other.mjs --home /x --soul s_a --pkg y'), null);
});

// --- Real processes ---------------------------------------------------------------------------------------------
const HEX = '0123456789abcdef';
/** A stand-in daemon at a client folder of `version`: answers status and stop on the Soul's socket as the real one does. */
function clientAt(version) {
  const file = join(dir, 'c', 'bin', 'client', `${version}-${HEX}`, 'v2', 'client', 'src', 'daemon', 'daemon.mjs');
  mkdirSync(join(file, '..'), { recursive: true });
  writeFileSync(file, `import { createServer } from 'node:net';
import { mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { basename, dirname, join } from 'node:path';
const arg = (n) => process.argv[process.argv.indexOf(n) + 1];
const home = arg('--home'), soul = arg('--soul'), rt = join(home, 'souls', soul, 'runtime');
mkdirSync(rt, { recursive: true }); rmSync(join(rt, 'daemon.sock'), { force: true }); process.chdir(rt);
const server = createServer((c) => { let b = ''; c.on('data', (d) => { b += d; const k = b.indexOf('\\n'); if (k < 0) return; const req = JSON.parse(b.slice(0, k));
  if (req.op === 'stop') { if (req.quit) writeFileSync(join(rt, 'quit.json'), '{}'); server.close(); c.end('{"ok":true}\\n', () => process.exit(0)); return; }
  c.end(JSON.stringify({ ok: true, soul, pid: process.pid, world: 'w', connected: true, upMs: 4000, rssBytes: 777, daemonClient: { version: ${JSON.stringify(version)}, digest: '${HEX}' }, lastCommand: { op: 'look', at: '2026-12-04T06:00:00.000Z' } }) + '\\n'); }); });
server.listen('./daemon.sock', () => process.stdout.write('ready\\n'));
process.on('SIGTERM', () => process.exit(0));
`);
  return file;
}
function makeHome(name, souls, config = {}) {
  const home = join(dir, name, '.souls');
  for (const s of souls) mkdirSync(join(home, 'souls', s), { recursive: true });
  writeFileSync(join(home, 'credentials.json'), JSON.stringify({ souls: Object.fromEntries(souls.map((s) => [s, { w: { token: 'not-a-real-token' } }])) }), { mode: 0o600 });
  writeFileSync(join(home, 'config.json'), JSON.stringify(config));
  return home;
}
function run(file, home, soul) {
  const k = spawn(process.execPath, [file, '--home', home, '--soul', soul, '--pkg', join(home, 'bin', 'lib', 'x')], { stdio: ['ignore', 'pipe', 'inherit'] });
  kids.push(k);
  return new Promise((ok, fail) => { k.stdout.on('data', (d) => { if (String(d).includes('ready')) ok(k); }); k.on('exit', (c) => fail(new Error(`stand-in exited ${c}`))); });
}
const ended = (k) => k.exitCode !== null || k.signalCode !== null ? Promise.resolve() : new Promise((r) => k.once('exit', r));

test('daemons lists every daemon across homes; doctor names what reap stops; reap stops exactly those, and orphaned turns', async () => {
  const now = clientAt('0.155.0'), old = clientAt('0.154.0');
  const h1 = makeHome('h1', ['s_a', 's_b', 's_d'], { client: '0.155.0', souls: { s_d: { retiredAt: '2026-12-01T00:00:00Z' } } });
  const h2 = makeHome('h2', ['s_c'], { client: '0.155.0' });
  const a = await run(now, h1, 's_a'), b = await run(old, h1, 's_b'), d = await run(now, h1, 's_d'), c = await run(now, h2, 's_c');
  rmSync(join(dir, 'h2'), { recursive: true, force: true }); // a home removed under its running daemon
  // An away turn's process group left by a dispatcher that died: its record, and a turn lock whose owner is gone.
  const child = spawn(process.execPath, ['-e', 'setInterval(() => {}, 1000)'], { detached: true, stdio: 'ignore' });
  child.detached = true; kids.push(child);
  mkdirSync(join(h1, 'away', 'turn.lock'), { recursive: true });
  writeFileSync(join(h1, 'away', 'child.json'), JSON.stringify({ pid: child.pid, turnId: 't1' }));
  writeFileSync(join(h1, 'away', 'turn.lock', 'owner.json'), JSON.stringify({ pid: 2 ** 30, token: 'x' }));

  // This machine's process table, kept to this test's homes: the owner's own daemons are never touched here.
  const list = (o) => processes(o).filter((r) => r.home.startsWith(dir));
  const seen = await daemons({ home: h1, list });
  const by = Object.fromEntries(seen.daemons.map((r) => [r.soul, r]));
  assert.deepEqual(Object.keys(by).sort(), ['s_a', 's_b', 's_c', 's_d']);
  assert.equal(by.s_a.pid, a.pid); assert.equal(by.s_a.home, h1); assert.equal(by.s_a.answering, true);
  assert.deepEqual(by.s_a.client, { version: '0.155.0', digest: HEX }); assert.equal(by.s_a.memoryBytes, 777); assert.equal(by.s_a.upS, 4);
  assert.deepEqual(by.s_a.lastCommand, { op: 'look', at: '2026-12-04T06:00:00.000Z' }); assert.equal(by.s_a.reap, null);
  assert.equal(by.s_b.client.version, '0.154.0'); assert.equal(by.s_b.reap, 'old-client');
  assert.equal(by.s_c.answering, false); assert.ok(by.s_c.memoryBytes > 0); assert.ok(Number.isInteger(by.s_c.upS)); assert.equal(by.s_c.reap, 'home-gone');
  assert.equal(by.s_d.reap, 'retired');
  assert.deepEqual(seen.orphanTurns, [{ home: h1, pid: child.pid }]);

  const told = await doctor(h1, { list });
  assert.deepEqual(told.reap.daemons.map((r) => [r.soul, r.reason]).sort(), [['s_b', 'old-client'], ['s_c', 'home-gone'], ['s_d', 'retired']]);
  assert.deepEqual(told.reap.children, [{ home: h1, pid: child.pid }]); assert.equal(told.reap.then, 'reap');
  assert.equal(a.exitCode, null, 'doctor stops nothing');

  const done = await reap({ home: h1, list });
  assert.equal(done.ok, true, JSON.stringify(done));
  assert.deepEqual(done.stopped.map((r) => [r.soul, r.by]).sort(), [['s_b', 'stop'], ['s_c', 'term'], ['s_d', 'stop']]);
  assert.deepEqual(done.orphanTurnsStopped, [{ home: h1, pid: child.pid }]);
  await Promise.all([b, c, d, child].map(ended));
  assert.ok(existsSync(join(h1, 'souls', 's_d', 'runtime', 'quit.json')), 'a retired Soul is stopped as quit, so Away does not start it again');
  assert.equal(existsSync(join(h1, 'souls', 's_b', 'runtime', 'quit.json')), false, 'an old client is stopped, not quit: its next start is the current one');
  assert.equal(existsSync(join(h1, 'away', 'child.json')), false);
  assert.equal(a.exitCode, null, 'a current daemon is left running');
  assert.deepEqual(reapable({ home: h1, list }), { daemons: [], children: [] });
  a.kill('SIGTERM'); await ended(a);
});

test('a reason is read from the home: removed Soul folder, no token, retired, old client', () => {
  const h = makeHome('h3', ['s_x', 's_y'], { client: '0.155.0', souls: { s_y: { retiredAt: 'x' } } });
  const current = { version: '0.155.0' };
  assert.equal(reapReason({ home: h, soul: 's_x', client: current }), null);
  assert.equal(reapReason({ home: h, soul: 's_gone', client: current }), 'soul-removed');
  mkdirSync(join(h, 'souls', 's_notoken'));
  assert.equal(reapReason({ home: h, soul: 's_notoken', client: current }), 'no-token');
  assert.equal(reapReason({ home: h, soul: 's_y', client: current }), 'retired');
  assert.equal(reapReason({ home: h, soul: 's_x', client: { version: '0.150.0' } }), 'old-client');
  assert.equal(reapReason({ home: h, soul: 's_x', client: { version: null } }), null, 'a source checkout is never old');
});
