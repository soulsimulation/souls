import test from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { MAX_AGE_HOURS, verdict } from './release-nightly.mjs';

const SCRIPT = fileURLToPath(new URL('./release-nightly.mjs', import.meta.url));
const NOW = '2026-12-08T14:00:00Z';
const runAt = (conclusion, createdAt = '2026-12-08T06:23:00Z') =>
  [{ conclusion, createdAt, headSha: '1dea6f56d1cd01da21834dd59d9c9073f521d37e', url: 'https://github.com/o/r/actions/runs/1' }];
/** The script as the step runs it: the fixture on stdin, the step's environment. */
function step(runs, env) {
  const dir = mkdtempSync(join(tmpdir(), 'release-nightly-'));
  const summary = join(dir, 'summary.md');
  writeFileSync(summary, '');
  const r = spawnSync(process.execPath, [SCRIPT], { input: JSON.stringify(runs), encoding: 'utf8', env: { PATH: process.env.PATH, NOW, GITHUB_STEP_SUMMARY: summary, ...env } });
  const out = { status: r.status, stdout: r.stdout, summary: readFileSync(summary, 'utf8') };
  rmSync(dir, { recursive: true });
  return out;
}

test('a dry run prints the nightly\'s result, commit and age, and what a real run would do', () => {
  const green = step(runAt('success'), { DRY_RUN: 'true' });
  assert.equal(green.status, 0);
  assert.match(green.stdout, /^Nightly: success at 1dea6f56d, 7\.6 h old: https:\/\/github\.com\/o\/r\/actions\/runs\/1$/m);
  const red = step(runAt('failure'), { DRY_RUN: 'true' });
  assert.equal(red.status, 0);
  assert.match(red.stdout, /^Nightly: failure at 1dea6f56d, 7\.6 h old/m);
  assert.match(red.stdout, /^A real run would stop here: the nightly is not green \(it is failure\)/m);
});

test('a real run stops on a red or stale nightly without nightly_red_reason, and goes on with it, the reason first', () => {
  const red = step(runAt('failure'), { DRY_RUN: 'false' });
  assert.equal(red.status, 1);
  assert.match(red.stdout, /::error title=Nightly not green::Stopped: the nightly is not green \(it is failure\)/);
  const stale = step(runAt('success', '2026-12-06T06:23:00Z'), { DRY_RUN: 'false' });
  assert.equal(stale.status, 1);
  assert.match(stale.stdout, new RegExp(`it is over ${MAX_AGE_HOURS} h old`));
  assert.equal(step([], { DRY_RUN: 'false' }).status, 1, 'no scheduled run at all stops too');
  const reasoned = step(runAt('failure'), { DRY_RUN: 'false', NIGHTLY_RED_REASON: 'only the rack lane\'s a4 is red (#6397)\nmore' });
  assert.equal(reasoned.status, 0);
  assert.equal(reasoned.summary.split('\n')[0], 'Released on a nightly that is not green: only the rack lane\'s a4 is red (#6397)');
  assert.match(reasoned.summary, /^Nightly: failure at 1dea6f56d/m);
  const green = step(runAt('success'), { DRY_RUN: 'false' });
  assert.equal(green.status, 0);
  assert.match(green.summary, /^Nightly: success at 1dea6f56d/);
});

test('the boundary: 36 hours old is still green, a cancelled or unfinished run is not', () => {
  const now = new Date(NOW);
  assert.equal(verdict(runAt('success', '2026-12-07T02:00:00Z'), { now }).ok, true);
  assert.equal(verdict(runAt('success', '2026-12-07T01:59:00Z'), { now }).ok, false);
  assert.equal(verdict(runAt('cancelled'), { now, dryRun: false }).stop, true);
  assert.match(verdict(runAt(''), { now }).lines[0], /^Nightly: unfinished/);
});

test('release-v2.yml\'s preflight pipes the last completed scheduled ci run into it, with pipefail; release.yml passes the reason', () => {
  const v2 = readFileSync(fileURLToPath(new URL('../workflows/release-v2.yml', import.meta.url)), 'utf8');
  const preflight = /^  preflight:[\s\S]*?(?=^  \S)/m.exec(v2)?.[0] ?? '';
  const nightly = /- name: The nightly[\s\S]*?(?=\n      - )/.exec(preflight)?.[0] ?? '';
  assert.ok(preflight.indexOf('- name: The nightly') < preflight.indexOf('- id: refs'), 'the first step after checkout: its line leads the summary');
  assert.match(nightly, /set -o pipefail/);
  assert.match(nightly, /gh run list -R "\$GITHUB_REPOSITORY" --workflow ci\.yml --event schedule --branch main --status completed --limit 1 --json conclusion,createdAt,headSha,url \|\s*node \.github\/scripts\/release-nightly\.mjs/);
  assert.match(nightly, /DRY_RUN: \$\{\{ inputs\.dry_run \}\}/);
  assert.match(nightly, /NIGHTLY_RED_REASON: \$\{\{ inputs\.nightly_red_reason \}\}/);
  assert.equal((v2.match(/^      nightly_red_reason:/gm) ?? []).length, 2, 'an input of both the call and the dispatch');
  const release = readFileSync(fileURLToPath(new URL('../workflows/release.yml', import.meta.url)), 'utf8');
  assert.match(release, /^      nightly_red_reason:/m);
  assert.equal((release.match(/^      nightly_red_reason: \$\{\{ inputs\.nightly_red_reason \}\}$/gm) ?? []).length, 2, 'passed to both calls');
});

test('the script runs as the step runs it, from a pipe', () => {
  const out = execFileSync('bash', ['-c', `set -o pipefail; echo '${JSON.stringify(runAt('success'))}' | node "${SCRIPT}"`], { encoding: 'utf8', env: { ...process.env, NOW, GITHUB_STEP_SUMMARY: '' } });
  assert.match(out, /^Nightly: success/);
});
