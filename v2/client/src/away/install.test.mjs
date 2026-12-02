import { fileURLToPath } from 'node:url';
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, existsSync, rmSync } from 'node:fs';
import { resolve, join } from 'node:path';
import { installJob, removeJob, detectHarness } from './install.mjs';
const root = fileURLToPath(new URL('../../../../.local/5749/', import.meta.url)); mkdirSync(root, { recursive: true });
for (const platform of ['darwin', 'linux', 'win32']) test(`${platform} installs and removes one owner job with command adapter`, async (t) => {
  const home = mkdtempSync(join(root, `${platform}-`)); t.after(() => rmSync(home, { recursive: true, force: true }));
  const commands = []; const exec = async (command, args) => { commands.push({ command, args }); return { code: 0 }; };
  const opts = { home, platform, exec, uid: 501, node: '/example/node', script: '/example/souls.mjs' };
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
  const job = await installJob({ home, platform: 'darwin', uid: 501, script: '/example/souls.mjs', exec: async () => ({ code: 0 }) });
  await assert.rejects(removeJob({ home, platform: 'darwin', job, exec: async () => { throw Object.assign(new Error('refused'), { stderr: 'Operation not permitted' }); } }), { code: 'away-job-refused' });
  assert.equal(existsSync(job.file), true);
  await removeJob({ home, platform: 'darwin', job, exec: async () => ({ code: 0 }) });
});
