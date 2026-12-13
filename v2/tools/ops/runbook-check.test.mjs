import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import test from 'node:test';
import { fileURLToPath } from 'node:url';
import { problems } from './runbook-check.mjs';

test('the checked-in runbook commands pass the static check', () => {
  const script = fileURLToPath(new URL('./runbook-check.mjs', import.meta.url));
  const output = execFileSync(process.execPath, [script], { encoding: 'utf8' });
  assert.match(output, /([1-9]\d*) of \1 commands pass; 0 fail/);
});

test('the incident index requires an existing repository script and accepts only the world placeholder', () => {
  const options = { index: true };
  assert.deepEqual(problems('bash v2/tools/ops/world-health.sh <world>', options), []);
  assert.deepEqual(problems('bash v2/tools/ops/no-such-script.sh <world>', options), [
    'missing script v2/tools/ops/no-such-script.sh',
  ]);
  assert.deepEqual(problems('bash v2/tools/ops/world-health.sh <instance>', options), ['fill in instance']);
  assert.deepEqual(problems('node /usr/local/lib/souls/ops/archive-world.mjs list', options), [
    'not a v2/tools/ops script',
  ]);
});

test('detail pages can use current installed and built commands with documented inputs', () => {
  assert.deepEqual(problems('node /usr/local/lib/souls/ops/archive-world.mjs list'), []);
  assert.deepEqual(problems('WORLDS_ROOT=/var/lib/souls/worlds /usr/local/lib/souls/supervisor wake <world>'), []);
  const restore = 'SOULS_BACKUP_KEY_FILE=<key-file> v2/target/release/ops stores-restore <data-folder> --store <bucket>';
  assert.deepEqual(problems(restore, { page: '`<key-file>` `<data-folder>` `<bucket>`' }), []);
  assert.deepEqual(problems(restore), ['fill in key-file, data-folder, bucket']);
  assert.deepEqual(problems('v2/target/release/ops old-restore'), ['unknown subcommand old-restore']);
  assert.deepEqual(problems('node /usr/local/lib/souls/ops/moved.mjs'), [
    'missing script v2/tools/ops/moved.mjs',
  ]);
  assert.deepEqual(problems('node v2/tools/ops/watch/look.mjs --host example.com'), ['host name']);
});
