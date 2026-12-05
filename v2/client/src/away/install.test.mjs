import { fileURLToPath } from 'node:url';
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, existsSync, readFileSync, rmSync } from 'node:fs';
import { resolve, join } from 'node:path';
import { installJob, removeJob, detectHarness, jobLoaded, launchAgents } from './install.mjs';
const root = fileURLToPath(new URL('../../../../.local/5749/', import.meta.url)); mkdirSync(root, { recursive: true });
for (const platform of ['darwin', 'linux', 'win32']) test(`${platform} installs and removes one owner job with command adapter`, async (t) => {
  const home = mkdtempSync(join(root, `${platform}-`)); t.after(() => rmSync(home, { recursive: true, force: true }));
  const commands = []; const exec = async (command, args) => { commands.push({ command, args }); return { code: 0 }; };
  const opts = { home, platform, exec, uid: 501, node: '/example/node', script: '/example/souls.mjs', agentsDir: join(home, 'LaunchAgents') };
  const job = await installJob(opts); assert.ok(existsSync(job.file));
  // #5891: Task Scheduler takes a UTF-16 task file, its byte order mark first.
  if (platform === 'win32') assert.deepEqual([...readFileSync(job.file).subarray(0, 4)], [0xff, 0xfe, 0x3c, 0x00]);
  assert.ok(commands.some((c) => c.command === ({ darwin: 'launchctl', linux: 'systemctl', win32: 'schtasks.exe' })[platform]));
  const removed = await removeJob({ ...opts, job }); assert.equal(existsSync(job.file), false);
  // #5923: it says what it removed: the job's id and each file that was there.
  assert.equal(removed.id, job.id);
  const launcher = join(home, 'away', platform === 'win32' ? 'launch.cmd' : 'launch.sh');
  assert.deepEqual(removed.files, [job.file, ...(job.service ? [job.service] : []), launcher, join(home, 'away', 'launch.mjs')]);
  assert.deepEqual((await removeJob({ ...opts, job })).files, [], 'a second off removes nothing');
  assert.ok(commands.length >= 2);
});
test('harness detection is noninteractive and refuses unknown harness', () => {
  assert.equal(detectHarness({ CLAUDECODE: '1' }), 'claude');
  assert.equal(detectHarness({ CODEX_THREAD_ID: 'test' }), 'codex');
  assert.throws(() => detectHarness({}), /harness/);
});
test('a scheduler refusal is reported and never claimed removed', async (t) => {
  const home = mkdtempSync(join(root, 'refusal-')); t.after(() => rmSync(home, { recursive: true, force: true }));
  const job = await installJob({ home, platform: 'darwin', uid: 501, script: '/example/souls.mjs', agentsDir: join(home, 'LaunchAgents'), exec: async () => ({ code: 0 }) });
  await assert.rejects(removeJob({ home, platform: 'darwin', job, exec: async () => { throw Object.assign(new Error('refused'), { stderr: 'Operation not permitted' }); } }), { code: 'away-job-refused' });
  assert.equal(existsSync(job.file), true);
  await removeJob({ home, platform: 'darwin', job, exec: async () => ({ code: 0 }) });
});
test('the macOS job lives in LaunchAgents so it loads again after a restart; status reads what the scheduler holds', async (t) => {
  const home = mkdtempSync(join(root, 'agents-')); t.after(() => rmSync(home, { recursive: true, force: true }));
  const agentsDir = join(home, 'LaunchAgents');
  const job = await installJob({ home, platform: 'darwin', uid: 501, script: '/example/souls.mjs', agentsDir, exec: async () => ({ code: 0 }) });
  assert.equal(job.file, join(agentsDir, `${job.id}.plist`)); assert.ok(existsSync(job.file));
  assert.equal(existsSync(join(home, 'away', 'jobs', `${job.id}.plist`)), false);
  const missing = async () => { throw Object.assign(new Error('gone'), { code: 113, stderr: 'Could not find service in domain' }); };
  assert.equal(await jobLoaded({ job, uid: 501, exec: async () => ({ code: 0 }) }), true);
  assert.equal(await jobLoaded({ job, uid: 501, exec: missing }), false);
  assert.equal(await jobLoaded({ job, uid: 501, exec: async () => { throw Object.assign(new Error('?'), { stderr: 'Operation not permitted' }); } }), null);
  const timer = { id: 'game.soul.away.x', platform: 'linux' };
  assert.equal(await jobLoaded({ job: timer, exec: async () => ({ code: 0, stdout: 'active\n' }) }), true);
  assert.equal(await jobLoaded({ job: timer, exec: async () => { throw Object.assign(new Error('inactive'), { code: 3, stdout: 'inactive\n' }); } }), false);
  assert.equal(await jobLoaded({ job: { id: 'game.soul.away.x', platform: 'win32' }, exec: async () => { throw Object.assign(new Error('?'), { stderr: 'ERROR: The system cannot find the file specified.' }); } }), false);
  await removeJob({ home, platform: 'darwin', job, uid: 501, exec: async () => ({ code: 0 }) }); assert.equal(existsSync(job.file), false);
});
test('under the test runner the real LaunchAgents folder is refused', async (t) => {
  assert.throws(() => launchAgents({ NODE_TEST_CONTEXT: 'child-v8' }), { code: 'away-test-launchagents' });
  assert.match(launchAgents({}), /LaunchAgents$/);
  // Run only through node --test: there a forgotten agentsDir is refused before anything is written.
  if (!process.env.NODE_TEST_CONTEXT) assert.fail('run this file with node --test');
  const home = mkdtempSync(join(root, 'guard-')); t.after(() => rmSync(home, { recursive: true, force: true }));
  await assert.rejects(installJob({ home, platform: 'darwin', uid: 501, script: '/example/souls.mjs', exec: async () => assert.fail('no scheduler call') }), { code: 'away-test-launchagents' });
});
test('the job runs a stable launcher that survives a node or client upgrade, and says why when it cannot', async (t) => {
  // POSIX launcher; the Windows .cmd launcher is adapter-only.
  if (process.platform === 'win32') return;
  const folder = mkdtempSync(join(root, 'upgrade-')); t.after(() => rmSync(folder, { recursive: true, force: true }));
  const home = join(folder, '.souls'); mkdirSync(home);
  const { spawnSync } = await import('node:child_process');
  const { readFileSync, writeFileSync } = await import('node:fs');
  const { dirname } = await import('node:path');
  const { awayStatus } = await import('./dispatcher.mjs');
  const { writeState } = await import('./state.mjs');
  const job = await installJob({ home, platform: 'darwin', uid: 501, agentsDir: join(home, 'LaunchAgents'), exec: async () => ({ code: 0 }),
    node: join(folder, 'node-26.1.0', 'bin', 'node'), script: join(folder, 'client-0.1.0', 'souls.mjs'), env: { PATH: dirname(process.execPath) } });
  const plist = readFileSync(job.file, 'utf8');
  assert.ok(plist.includes('<string>/bin/sh</string>')); assert.equal(plist.includes('node-26.1.0'), false); assert.equal(plist.includes('client-0.1.0'), false);
  const run = () => spawnSync('/bin/sh', [join(home, 'away', 'launch.sh')], { encoding: 'utf8' });
  // Both saved paths are gone (upgraded): no client found yet, so the reason is recorded and status shows it.
  assert.equal(run().status, 1);
  writeState(home, { enabled: true, generation: 'g', failedStarts: 0, job: { id: job.id, platform: 'darwin' } });
  const stuck = await awayStatus({ home, souls: [], jobLoaded: async () => true });
  assert.equal(stuck.restingReason, 'away-client-missing'); assert.equal(stuck.running, false);
  // The served client in the home folder is found with the node on the owner's PATH, and the reason is cleared.
  writeFileSync(join(folder, 'eden.mjs'), `import { writeFileSync } from 'node:fs'; writeFileSync(${JSON.stringify(join(folder, 'ran.json'))}, JSON.stringify(process.argv.slice(2)));`);
  assert.equal(run().status, 0);
  assert.deepEqual(JSON.parse(readFileSync(join(folder, 'ran.json'), 'utf8')), ['--home', home, 'away', 'dispatch']);
  assert.equal((await awayStatus({ home, souls: [], jobLoaded: async () => true })).restingReason, null);
  // No node at the saved path or on PATH: the launcher records it.
  const bare = await installJob({ home, platform: 'linux', exec: async () => ({ code: 0 }), node: join(folder, 'gone', 'node'), script: join(folder, 'eden.mjs'), env: { PATH: join(folder, 'empty') } });
  assert.ok(readFileSync(bare.service, 'utf8').includes('ExecStart="/bin/sh"'));
  assert.equal(run().status, 1);
  assert.equal((await awayStatus({ home, souls: [], jobLoaded: async () => true })).restingReason, 'away-node-missing');
  await removeJob({ home, platform: 'linux', job: bare, exec: async () => ({ code: 0 }) });
  assert.equal(existsSync(join(home, 'away', 'launch.sh')), false); assert.equal(existsSync(join(home, 'away', 'launch-error.json')), false);
});
test('#5893: from a served client the job runs the home\'s installed client, never the unpacked version an upgrade keeps back', async (t) => {
  const folder = mkdtempSync(join(root, 'served-')); t.after(() => rmSync(folder, { recursive: true, force: true }));
  const home = join(folder, '.souls'); mkdirSync(home);
  const { readFileSync } = await import('node:fs');
  const script = join(home, 'bin', 'client', `0.154.0-${'0'.repeat(16)}`, 'v2', 'client', 'src', 'cli', 'souls.mjs');
  const job = await installJob({ home, platform: 'linux', exec: async () => ({ code: 0 }), script, env: { PATH: '' } });
  const launch = readFileSync(join(home, 'away', 'launch.mjs'), 'utf8');
  assert.ok(launch.includes(JSON.stringify([join(home, 'bin', 'eden.mjs'), join(folder, 'eden.mjs')])), launch);
  assert.equal(launch.includes('0.154.0'), false);
  await removeJob({ home, platform: 'linux', job, exec: async () => ({ code: 0 }) });
});
