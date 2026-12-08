// The look's token for the watcher's workflow (#5640): node --test v2/tools/ops/watch/look-token.test.mjs
// look-token.sh runs with a stand-in `ssh` first on PATH that runs the host's script here, on stand-in files: no host
// is reached.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { chmodSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';

const SCRIPT = join(import.meta.dirname, 'look-token.sh');
const TOKEN = randomBytes(24).toString('hex');   // made at run time: no token-like literal in the tree

/** One run: `file` the stand-in watch.env's text (null: no file), `ssh` the stand-in's exit (`run`: runs the script). */
function run({ secret = '', file = null, deploy = true, ssh = 'run' } = {}) {
  const dir = mkdtempSync(join(tmpdir(), 'look-token-')), bin = join(dir, 'bin'), envFile = join(dir, 'watch.env'), out = join(dir, 'github_env');
  mkdirSync(bin);
  // The stand-in drops ssh's options and the remote command and runs stdin locally, as the host's `bash -s` would.
  writeFileSync(join(bin, 'ssh'), ssh === 'run' ? '#!/usr/bin/env bash\nexec bash -s\n' : `#!/usr/bin/env bash\necho "ssh: connect to host example port 22: refused" >&2\nexit ${ssh}\n`);
  chmodSync(join(bin, 'ssh'), 0o755);
  if (file != null) writeFileSync(envFile, file);
  writeFileSync(out, '');
  const r = spawnSync('bash', [SCRIPT], { encoding: 'utf8', env: { PATH: `${bin}:${process.env.PATH}`, GITHUB_ENV: out, RUNNER_TEMP: dir, WATCH_ENV_FILE: envFile,
    WATCH_TOKEN: secret, ...(deploy ? { DEPLOY_SSH_KEY: 'stand-in key', SIM_DEPLOY_KNOWN_HOSTS: 'stand-in hosts', SIM_DEPLOY_HOST: 'host.invalid', SIM_DEPLOY_USER: 'deploy' } : {}) } });
  return { code: r.status, stdout: r.stdout, stderr: r.stderr, env: readFileSync(out, 'utf8') };
}

/** The value is on no line but the mask command, and the host never. */
function quiet(r, value) {
  const lines = (r.stdout + r.stderr).split('\n').filter((l) => !l.startsWith('::add-mask::'));
  for (const l of lines) { assert.ok(!value || !l.includes(value), `value printed: ${l}`); assert.ok(!l.includes('host.invalid'), `host printed: ${l}`); }
}

test('the repository secret wins: masked first, handed on, the host not asked', () => {
  const r = run({ secret: TOKEN, ssh: 9 });
  assert.equal(r.code, 0);
  assert.equal(r.stdout.split('\n')[0], `::add-mask::${TOKEN}`);
  assert.equal(r.env, `WATCH_TOKEN=${TOKEN}\n`);
  assert.match(r.stdout, /token: the repository secret/);
  quiet(r, TOKEN);
});

test('no secret: the token is read from the host\'s watch env file, masked before anything else, and never printed', () => {
  for (const line of [`WATCH_TOKEN=${TOKEN}`, `export WATCH_TOKEN="${TOKEN}"`, `# a note\nOTHER=x\nWATCH_TOKEN='${TOKEN}'\r`]) {
    const r = run({ file: `${line}\n` });
    assert.equal(r.code, 0);
    assert.equal(r.stdout.split('\n')[0], `::add-mask::${TOKEN}`, line);
    assert.equal(r.env, `WATCH_TOKEN=${TOKEN}\n`, line);
    assert.match(r.stdout, /token: read from the host's watch env file/);
    quiet(r, TOKEN);
  }
});

test('no file, no value, no answer, no deploy key: one line, green, nothing handed on', () => {
  for (const [opts, said] of [[{}, 'the host has no watch env file'], [{ file: 'OTHER=1\n' }, 'has no WATCH_TOKEN'],
    [{ file: `WATCH_TOKEN=${TOKEN}\n`, ssh: 255 }, 'the host did not answer'], [{ deploy: false }, 'no deploy key']]) {
    const r = run(opts);
    assert.equal(r.code, 0, said);
    assert.equal(r.env, '', said);
    assert.equal(r.stdout.trim().split('\n').length, 1, said);
    assert.ok(r.stdout.includes(said), `${said}: ${r.stdout}`);
    quiet(r, TOKEN);
  }
});

test('a value that is not one line of token characters is masked and not handed on', () => {
  const r = run({ file: 'WATCH_TOKEN=abc def%0A\n' });
  assert.equal(r.code, 0);
  assert.equal(r.env, '');
  assert.match(r.stdout, /^::add-mask::abc def%0A\ntoken: none \(the value is not one line of token characters\)\n$/);
});
