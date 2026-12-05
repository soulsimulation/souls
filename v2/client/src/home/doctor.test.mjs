// #6073 (K22): `doctor` and `doctor --fix`, each case from a deliberately broken home. Fabricated homes, tokens and
// worlds only; a world that "does not answer" is a closed port on this machine or a stand-in fetch.
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { runtimeOf } from './home.mjs';
import { LAST_GOOD, damageOf, deadLocks, doctorCommand, withDoctor } from './doctor.mjs';

const CLI = fileURLToPath(new URL('../cli/souls.mjs', import.meta.url));
const A = `s_${'ab'.repeat(16)}-1`, B = `s_${'ab'.repeat(16)}-2`;
const token = (id) => `soul-${id.slice(2)}.${'cd'.repeat(32)}`;
// Port 9 (discard) on this machine: nothing listens, so the world does not answer at once.
const EDEN = { url: 'http://127.0.0.1:9/w/eden', gateway: 'ws://127.0.0.1:9/w/eden/v2/ws' };
const put = (file, text, mode = 0o600) => { mkdirSync(dirname(file), { recursive: true }); writeFileSync(file, text, { mode }); chmodSync(file, mode); };
const json = (file, value) => put(file, JSON.stringify(value, null, 2) + '\n');
const read = (file) => JSON.parse(readFileSync(file, 'utf8'));
const bytes = (file) => readFileSync(file);

function fixture(t, { worlds = { eden: EDEN }, souls = { [A]: { name: 'Mira', world: 'eden' } }, creds = { [A]: { eden: { token: token(A) } } } } = {}) {
  const dir = mkdtempSync(join(tmpdir(), 'k22-')), home = join(dir, '.souls');
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  json(join(home, 'config.json'), { worlds, souls });
  json(join(home, 'credentials.json'), { souls: creds });
  for (const id of Object.keys(creds)) {
    put(join(home, 'souls', id, 'MEMORY.md'), 'The Soul’s own words.\n');
    put(join(home, 'souls', id, 'memory', 'people', 'friend.md'), 'A remembered friend.\n');
  }
  return { dir, home };
}
/** Every byte of the owner's data a repair must leave as it was: the logins and each Soul's own files. */
const ownerData = (home, ids = [A]) => [bytes(join(home, 'credentials.json')), ...ids.flatMap((id) => [bytes(join(home, 'souls', id, 'MEMORY.md')), bytes(join(home, 'souls', id, 'memory', 'people', 'friend.md'))])];

async function cli(home, args) {
  const child = spawn(process.execPath, [CLI, ...args], { cwd: dirname(home), env: { PATH: process.env.PATH, BRAIN_MODE: 'fake', SOULS_HOME: home } });
  let out = '';
  child.stdout.on('data', (d) => { out += d; });
  child.stderr.resume();
  const code = await new Promise((ok) => child.on('close', ok));
  assert.ok(!out.includes('cd'.repeat(32)), 'no token secret in any answer');
  return { code, value: JSON.parse(out.trim().split('\n').at(-1)) };
}
const none = async () => { throw new Error('no network in this test'); };

test('damaged settings: the last good copy is kept on each write, commands name doctor, and --fix puts it back', async (t) => {
  const { home } = fixture(t), config = join(home, 'config.json'), good = join(home, LAST_GOOD);
  assert.equal((await cli(home, ['list'])).code, 0);
  assert.deepEqual(bytes(good), bytes(config), 'a command keeps the settings as they read whole');
  assert.equal((await cli(home, ['default', 'Mira'])).value.ok, true);
  assert.equal(read(good).default, A, 'a command that writes the settings leaves its good copy');
  const whole = bytes(config), data = ownerData(home);

  put(config, '{"worlds": {"eden": ');   // cut short, as by a crash or a careless edit
  const failed = await cli(home, ['list']);
  assert.equal(failed.value.code, 'home-unreadable');
  assert.match(failed.value.doctor, /doctor --fix/);
  assert.deepEqual(bytes(good), whole, 'a damaged file never replaces the good copy');

  const told = (await cli(home, ['doctor'])).value;
  assert.equal(told.healthy, false);
  assert.deepEqual(told.problems.map((p) => [p.case, p.repair]), [['settings-damaged', 'fix']]);
  assert.match(told.say, /settings file.*damaged: it is not readable JSON/);
  assert.equal(told.then, 'doctor --fix');
  assert.equal(bytes(config).toString(), '{"worlds": {"eden": ', 'doctor alone changes nothing');

  const fixed = (await cli(home, ['doctor', '--fix'])).value;
  assert.equal(fixed.healthy, true, JSON.stringify(fixed));
  assert.deepEqual(fixed.fixed.map((f) => f.case), ['settings-damaged']);
  assert.deepEqual(bytes(config), whole);
  assert.equal(readFileSync(join(dirname(home), fixed.kept, 'config.damaged.json'), 'utf8'), '{"worlds": {"eden": ', 'the damaged file is kept');
  assert.deepEqual(ownerData(home), data);
  assert.equal((await cli(home, ['list'])).value.ok, true);
});

test('damaged settings with no good copy: reported, and nothing is changed', async (t) => {
  const { home } = fixture(t);
  put(join(home, 'config.json'), '[1, 2]');
  assert.equal(damageOf('[1, 2]'), 'it is not a settings object');
  const fixed = await doctorCommand(home, ['--fix'], { get: none });
  assert.deepEqual(fixed.problems.map((p) => [p.case, p.repair]), [['settings-damaged', 'none']]);
  assert.deepEqual(fixed.fixed, []);
  assert.equal(readFileSync(join(home, 'config.json'), 'utf8'), '[1, 2]');
});

test('stale worlds: one no Soul uses and that does not answer is reported, and dropped only when named', async (t) => {
  const { home } = fixture(t, { worlds: { eden: EDEN, blind91: { url: 'http://127.0.0.1:5891/' }, lamp: { url: 'http://127.0.0.1:4711/' }, kept: { url: 'http://127.0.0.1:7/' } } });
  const config = join(home, 'config.json'), data = ownerData(home), was = bytes(config);
  // eden is used and does not answer; lamp answers; blind91 and kept are stale.
  const get = async (url) => { if (url.includes(':4711')) return { status: 200 }; throw new Error('refused'); };
  const told = await doctorCommand(home, [], { get });
  assert.deepEqual(told.problems.map((p) => [p.case, p.subject, p.repair]), [['stale-world', 'blind91', 'owner'], ['stale-world', 'kept', 'owner']]);
  assert.match(told.problems[0].say, /World blind91 \(127\.0\.0\.1:5891\) is in the settings, but no Soul here uses it and it does not answer\./);
  assert.match(told.problems[0].fix, /owner says yes.*doctor --fix --drop blind91/);

  const unasked = await doctorCommand(home, ['--fix'], { get });
  assert.deepEqual(unasked.fixed, []);
  assert.deepEqual(bytes(config), was, 'no world is dropped without the owner\'s yes');
  assert.equal((await doctorCommand(home, ['--drop', 'blind91'], { get })).code, 'doctor-usage');

  const dropped = await doctorCommand(home, ['--fix', '--drop', 'blind91', 'eden'], { get });
  assert.equal(dropped.ok, false);
  assert.deepEqual(dropped.refused.map((r) => r.world), ['eden'], 'a world a Soul uses is never dropped');
  assert.deepEqual(Object.keys(read(config).worlds), ['eden', 'lamp', 'kept']);
  assert.deepEqual(read(join(home, '..', dropped.kept, 'config.json')), JSON.parse(was), 'the settings before are kept');
  assert.deepEqual(dropped.problems.map((p) => p.subject), ['kept']);
  assert.deepEqual(ownerData(home), data);
});

test('a Soul with no route: put back from the good copy, else the step is named; status names doctor', async (t) => {
  const { home } = fixture(t, { creds: { [A]: { eden: { token: token(A) } }, [B]: { far: { token: token(B) } } } });
  const config = join(home, 'config.json'), data = ownerData(home, [A, B]);
  put(join(home, LAST_GOOD), readFileSync(config));
  const now = read(config); delete now.worlds.eden; json(config, now);   // an agent's edit took the world out

  const told = await doctorCommand(home, [], { get: none });
  assert.deepEqual(told.problems.map((p) => [p.case, p.subject, p.world, p.repair]), [['no-route', A, 'eden', 'fix'], ['no-route', B, 'far', 'owner']]);
  assert.match(told.problems[0].say, /^Mira \(s_.*\) has a login for world eden, but the settings no longer name that world\.$/);
  assert.match(told.problems[1].fix, /pair <its world's address>.*owner approves/);

  const status = await cli(home, ['status', '--soul', A]);
  assert.equal(status.value.ok, false);
  assert.match(status.value.detail, /no-gateway/);
  assert.match(status.value.doctor, /doctor/, 'the failing command names doctor');
  assert.deepEqual(read(join(home, LAST_GOOD)).worlds.eden, EDEN, 'settings that lost a Soul\'s route never replace the good copy');

  const fixed = await doctorCommand(home, ['--fix'], { get: none });
  assert.deepEqual(fixed.fixed.map((f) => [f.case, f.soul]), [['no-route', A]]);
  assert.deepEqual(read(config).worlds.eden, EDEN);
  assert.deepEqual(fixed.problems.map((p) => p.subject), [B], 'what needs the owner is left, and said');
  assert.deepEqual(ownerData(home, [A, B]), data, 'no login or Soul file is touched');
});

test('a Soul of the earlier client has no route here: doctor names upgrade and does not do it', async (t) => {
  const { home } = fixture(t, { worlds: { eden: { url: 'https://soul.example/w/eden' } }, creds: { [A]: { eden: { token: 'an-earlier-client-token' } } } });
  const told = await doctorCommand(home, ['--fix'], { get: async () => ({ status: 200 }) });
  assert.deepEqual(told.problems.map((p) => [p.case, p.repair]), [['no-route', 'owner']]);
  assert.match(told.problems[0].say, /a Soul of the earlier client/);
  assert.match(told.problems[0].fix, /upgrade.*owner approves/);
  assert.deepEqual(told.fixed, []);
});

test('the client file: missing, or an old copy, is refreshed from the other and the old one kept', async (t) => {
  const { dir, home } = fixture(t), folder = join(dir, 'eden.mjs'), bin = join(home, 'bin', 'eden.mjs');
  const client = (v) => `#!/usr/bin/env node\nconst VERSION = "${v}";\nconst FILES = {};\n`;
  put(bin, client('0.155.0'), 0o755);
  const missing = await doctorCommand(home, [], { get: none });
  assert.deepEqual(missing.problems.map((p) => [p.case, p.subject]), [['client-missing', 'eden.mjs']]);
  assert.match(missing.problems[0].say, /guide runs `node eden\.mjs`, but there is no eden\.mjs/);
  await doctorCommand(home, ['--fix'], { get: none });
  assert.equal(readFileSync(folder, 'utf8'), client('0.155.0'));

  put(folder, client('0.150.0'), 0o755);
  const old = await doctorCommand(home, ['--fix'], { get: none });
  assert.deepEqual(old.fixed.map((f) => f.case), ['client-old']);
  assert.equal(readFileSync(folder, 'utf8'), client('0.155.0'));
  assert.equal(readFileSync(join(dir, old.kept, 'eden.mjs'), 'utf8'), client('0.150.0'), 'the old copy is kept');

  put(folder, '#!/usr/bin/env node\n// the earlier line: no FILES\nconst VERSION = "2.36.1";\n', 0o755);
  assert.match((await doctorCommand(home, [], { get: none })).problems[0].say, /a client of the earlier line/);

  rmSync(bin); put(folder, client('0.155.0'), 0o755);
  const noBin = await doctorCommand(home, ['--fix'], { get: none });
  assert.deepEqual(noBin.fixed.map((f) => f.case), ['client-missing']);
  assert.equal(readFileSync(bin, 'utf8'), client('0.155.0'));
  assert.equal(noBin.healthy, true);
});

test('a dead lock: reported, removed by --fix with a copy kept; a live holder is left; a daemon failure names doctor', async (t) => {
  const { home } = fixture(t, { souls: { [A]: { name: 'Mira', world: 'eden' }, [B]: { name: 'Say', world: 'eden' } }, creds: { [A]: { eden: { token: token(A) } }, [B]: { eden: { token: token(B) } } } });
  const rtA = runtimeOf(home, A), rtB = runtimeOf(home, B);
  json(rtA.lock, { pid: 2 ** 30, soul: A }); put(rtA.socket, 'dead socket');
  json(rtB.lock, { pid: process.pid, soul: B });   // alive: a daemon, or a move holding it
  const failed = { ok: false, code: 'daemon-not-started', detail: 'the daemon ended as it started (3)' };
  assert.match(withDoctor(failed, home).doctor, /doctor/);

  const told = (await cli(home, ['doctor'])).value;
  assert.deepEqual(told.problems.map((p) => [p.case, p.subject]), [['dead-lock', A]]);
  assert.match(told.problems[0].say, /^Mira \(s_.*\)'s background process ended but left its lock\.$/);
  assert.ok(existsSync(rtA.lock), 'doctor alone removes nothing');

  const fixed = (await cli(home, ['doctor', '--fix'])).value;
  assert.deepEqual(fixed.fixed.map((f) => [f.case, f.soul]), [['dead-lock', A]]);
  assert.ok(!existsSync(rtA.lock) && !existsSync(rtA.socket));
  assert.ok(existsSync(rtB.lock), 'a live holder keeps its lock');
  assert.equal(read(join(dirname(home), fixed.kept, `${A}.daemon.lock`)).pid, 2 ** 30);
  assert.deepEqual(deadLocks(home), []);
  assert.equal(withDoctor(failed, home).doctor, undefined, 'with no dead lock, a daemon failure is its own');
});
