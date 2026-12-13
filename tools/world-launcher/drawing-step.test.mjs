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
  const r = spawnSync('bash', [STEP, 'host', '/srv/rel/b1', '/srv/rel', 'b1', 'production'], { env: { PATH: process.env.PATH, SHIP_SSH: ssh, GITHUB_STEP_SUMMARY: summary }, encoding: 'utf8' });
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
  assert.match(sh, /\[ "\$STAGE" = legacy \] \|\| bash "\$ROOT\/tools\/world-launcher\/deploy\/drawing-step\.sh" "\$HOST" "\$REL" "\$RELROOT" "\$BUILD" "\$STAGE"/);
});

/** Runs the step's host side here, as a host would: Playwright and the drawing check are stand-ins that log each call,
 *  the check drawing once the system libraries are in (`libs`) and the libraries' install failing when `locked`.
 *  `unit`: the launcher unit's `env` (Environment=), `file` (an environment file's text) and `user`. */
function onHost({ libs, locked = false, unit = {} }) {
  const t = mkdtempSync(join(scratch, 'drawing-host-')), bin = join(t, 'bin'), rel = join(t, 'rel'), calls = join(t, 'calls.log'), libsAt = join(t, 'libs');
  const launcher = join(rel, 'tools', 'world-launcher'), pwBin = join(launcher, 'node_modules', '.bin');
  mkdirSync(bin, { recursive: true }); mkdirSync(pwBin, { recursive: true });
  if (libs) writeFileSync(libsAt, '');
  const stub = (path, body) => { writeFileSync(path, `#!/usr/bin/env bash\n${body}\n`); chmodSync(path, 0o755); };
  stub(join(bin, 'ssh'), 'shift; exec bash -c "$1"');
  stub(join(bin, 'nice'), 'shift 2; exec "$@"');
  stub(join(bin, 'sudo'), `echo "as $2" >> "${calls}"; while [ "$1" != env ]; do shift; done; exec "$@"`);
  const envFile = join(t, 'stage.conf');
  if (unit.file !== undefined) writeFileSync(envFile, unit.file);
  stub(join(bin, 'systemctl'), `[ "$5" = sim-worlds@production ] || exit 1
case "$3" in Environment) echo '${unit.env ?? 'SIM_STAGE=production'}';; EnvironmentFiles) ${unit.file !== undefined ? `echo '${envFile} (ignore_errors=no)'` : 'echo'};; User) echo '${unit.user ?? ''}';; esac`);
  stub(join(bin, 'node'), `echo "check browsers=$PLAYWRIGHT_BROWSERS_PATH" >> "${calls}"; if [ -e "${libsAt}" ]; then echo '{"ok":true,"version":"159.0"}'; else echo '{"ok":false,"why":"libnss3.so: cannot open shared object file"}'; exit 1; fi`);
  stub(join(pwBin, 'playwright'), `echo "playwright $* APT_CONFIG=\${APT_CONFIG:-} browsers=\$PLAYWRIGHT_BROWSERS_PATH" >> "${calls}"
if [ "$*" = "install --with-deps chromium" ]; then
  [ -n "\${APT_CONFIG:-}" ] && grep -q 'DPkg::Lock::Timeout "300";' "$APT_CONFIG" || { echo "E: no lock wait"; exit 100; }
  ${locked ? `echo "E: Could not get lock /var/lib/dpkg/lock-frontend. It is held by process 1 (unattended-upgr)"; exit 100` : `touch "${libsAt}"`}
fi`);
  const r = spawnSync('bash', [STEP, 'host', rel, t, 'b1', 'production'], { env: { PATH: `${bin}:${process.env.PATH}`, SHIP_SSH: join(bin, 'ssh') }, encoding: 'utf8' });
  return { status: r.status, stdout: r.stdout, calls: readFileSync(calls, 'utf8').trim().split('\n') };
}

test('#7931 the browser installs without the system libraries first; they are installed only when it cannot draw, waiting for apt\'s lock', () => {
  const ready = onHost({ libs: true });
  assert.equal(ready.status, 0);
  const check = 'as simworlds', checked = 'check browsers=/opt/pw-browsers';
  assert.deepEqual(ready.calls, ['playwright install chromium APT_CONFIG= browsers=/opt/pw-browsers', check, checked], 'no apt when it draws');
  assert.doesNotMatch(ready.stdout, /::warning/); assert.match(ready.stdout, /can draw world covers/);
  const bare = onHost({ libs: false });
  assert.equal(bare.status, 0);
  assert.equal(bare.calls.length, 6, bare.calls.join('\n'));
  assert.deepEqual([...bare.calls.slice(0, 3), ...bare.calls.slice(4)], ['playwright install chromium APT_CONFIG= browsers=/opt/pw-browsers', check, checked, check, checked]);
  assert.match(bare.calls[3], /^playwright install --with-deps chromium APT_CONFIG=\S+\.apt\.conf browsers=\/opt\/pw-browsers$/, 'apt waits for the lock');
  assert.doesNotMatch(bare.stdout, /::warning/); assert.match(bare.stdout, /can draw world covers/);
  const locked = onHost({ libs: false, locked: true });
  assert.equal(locked.status, 0, 'never stops the release');
  assert.match(locked.stdout, /Could not get lock/);
  assert.match(locked.stdout, /::warning title=World covers::world covers and place shots will not draw: the drawing browser did not install \(playwright install --with-deps chromium\)/);
});

test('#7931 the browser goes where the launcher\'s unit environment says, and the check draws as the launcher would', () => {
  // the unit's Environment= names one path, a drop-in another: systemd's last one wins, as does its environment file over both
  const env = onHost({ libs: true, unit: { env: 'SIM_STAGE=production PLAYWRIGHT_BROWSERS_PATH=/srv/a PLAYWRIGHT_BROWSERS_PATH=/srv/eyes', user: 'worlds' } });
  assert.deepEqual(env.calls, ['playwright install chromium APT_CONFIG= browsers=/srv/eyes', 'as worlds', 'check browsers=/srv/eyes']);
  assert.match(env.stdout, /the launcher's unit environment: browsers in \/srv\/eyes, drawing as worlds/);
  const file = onHost({ libs: true, unit: { env: 'PLAYWRIGHT_BROWSERS_PATH=/srv/eyes', file: 'SIM_X=1\nPLAYWRIGHT_BROWSERS_PATH="/srv/from file"\n' } });
  assert.deepEqual(file.calls, ['playwright install chromium APT_CONFIG= browsers=/srv/from file', 'as simworlds', 'check browsers=/srv/from file']);
});
