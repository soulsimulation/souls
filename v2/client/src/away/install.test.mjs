import { fileURLToPath } from 'node:url';
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, existsSync, rmSync } from 'node:fs';
import { resolve, join } from 'node:path';
import { installJob, removeJob, detectHarness, jobLoaded, launchAgents } from './install.mjs';
const root = fileURLToPath(new URL('../../../../.local/5749/', import.meta.url)); mkdirSync(root, { recursive: true });
for (const platform of ['darwin', 'linux', 'win32']) test(`${platform} installs and removes one owner job with command adapter`, async (t) => {
  const home = mkdtempSync(join(root, `${platform}-`)); t.after(() => rmSync(home, { recursive: true, force: true }));
  const commands = []; const exec = async (command, args) => { commands.push({ command, args }); return { code: 0 }; };
  const opts = { home, platform, exec, uid: 501, node: '/example/node', script: '/example/souls.mjs', agentsDir: join(home, 'LaunchAgents') };
  const job = await installJob(opts); assert.ok(existsSync(job.file));
  assert.ok(commands.some((c) => c.command === ({ darwin: 'launchctl', linux: 'systemctl', win32: 'schtasks.exe' })[platform]));
  await removeJob({ ...opts, job }); assert.equal(existsSync(job.file), false);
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
