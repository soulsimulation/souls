// node --test tools/world-launcher/drawing-step.test.mjs — the release's drawing-browser step (#7931): a failure is a
// loud warning in the release log and summary, and the release goes on.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { join } from 'node:path';

const STEP = new URL('./deploy/drawing-step.sh', import.meta.url).pathname;
const scratch = new URL('../../.local/', import.meta.url).pathname;
mkdirSync(scratch, { recursive: true });

/** Runs the step with a stand-in ssh that prints `said` and exits `code`; → {status, stdout, summary}. */
function run(said, code = 0) {
  const t = mkdtempSync(join(scratch, 'drawing-step-')), ssh = join(t, 'ssh'), summary = join(t, 'summary.md');
  writeFileSync(join(t, 'said.txt'), said);
  writeFileSync(ssh, `#!/usr/bin/env bash\ncat "${join(t, 'said.txt')}"\nexit ${code}\n`); chmodSync(ssh, 0o755);
  const r = spawnSync('bash', [STEP, 'host', '/srv/rel/b1', '/srv/rel', 'b1'], { env: { PATH: process.env.PATH, SHIP_SSH: ssh, GITHUB_STEP_SUMMARY: summary }, encoding: 'utf8' });
  return { status: r.status, stdout: r.stdout, summary: existsSync(summary) ? readFileSync(summary, 'utf8') : '' };
}

test('#7931 a host that can draw: no warning', () => {
  const r = run('{"ok":true,"version":"159.0"}\n');
  assert.equal(r.status, 0);
  assert.doesNotMatch(r.stdout, /::warning/); assert.match(r.stdout, /can draw world covers/); assert.equal(r.summary, '');
});

test('#7931 the install or the check fails, or the host step never runs: a loud warning with why, and the release goes on', () => {
  const install = run('E: Unable to locate package libfoo\ndraw-fail: the drawing browser did not install (playwright install --with-deps chromium)\n');
  assert.equal(install.status, 0, 'never stops the release');
  assert.match(install.stdout, /Unable to locate package libfoo/, 'the log tail');
  assert.match(install.stdout, /^::warning title=World covers::world covers and place shots will not draw: the drawing browser did not install/m);
  assert.doesNotMatch(install.stdout, /^draw-fail/m);
  assert.match(install.summary, /\[!WARNING\]\n> world covers and place shots will not draw/);
  const check = run('{"ok":false,"why":"Chromium starts but its pages have no WebGL"}\ndraw-fail: the launcher cannot draw here (drawing-browser.mjs)\n');
  assert.equal(check.status, 0);
  assert.match(check.stdout, /::warning title=World covers::world covers and place shots will not draw: the launcher cannot draw here \(drawing-browser\.mjs\): Chromium starts but its pages have no WebGL/);
  const gone = run('', 255);
  assert.equal(gone.status, 0);
  assert.match(gone.stdout, /::warning title=World covers::world covers and place shots will not draw: the step did not run on the host \(ssh exit 255\)/);
});

test('#7931 release.sh runs the step for every stage but legacy, before the activation', () => {
  const sh = readFileSync(new URL('./deploy/release.sh', import.meta.url), 'utf8');
  const step = sh.indexOf('deploy/drawing-step.sh'), activate = sh.indexOf('== activate');
  assert.ok(step > 0 && step < activate);
  assert.match(sh, /\[ "\$STAGE" = legacy \] \|\| bash "\$ROOT\/tools\/world-launcher\/deploy\/drawing-step\.sh"/);
});
