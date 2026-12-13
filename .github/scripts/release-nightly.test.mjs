import test from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { FIELDS, MAX_AGE_HOURS, STAND_DOWN_HOURS, fullRun, verdict } from './release-nightly.mjs';

const SCRIPT = fileURLToPath(new URL('./release-nightly.mjs', import.meta.url));
const NOW = '2026-12-08T14:00:00Z';
const runAt = (conclusion, createdAt = '2026-12-08T06:23:00Z') =>
  [{ databaseId: 1, event: 'schedule', status: 'completed', conclusion, createdAt, updatedAt: createdAt, headSha: '1dea6f56d1cd01da21834dd59d9c9073f521d37e', url: 'https://github.com/o/r/actions/runs/1' }];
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

/** A run on main: id, event, conclusion ('' while it runs), start, minutes it took. */
const run = (databaseId, event, conclusion, createdAt, minutes = 1) => ({ databaseId, event, conclusion, createdAt,
  status: conclusion ? 'completed' : 'in_progress', updatedAt: new Date(Date.parse(createdAt) + minutes * 60_000).toISOString(),
  headSha: `${databaseId}`.padStart(40, '0'), url: `https://github.com/o/r/actions/runs/${databaseId}` });

test('#8017: scheduled runs that stood down are skipped and counted; the day\'s full run is judged', () => {
  // 13 Dec: two backups stood down after the day's full run had passed, and the preflight called main not green
  const now = new Date('2026-12-13T22:00:00Z');
  const day = [run(9, 'schedule', 'cancelled', '2026-12-13T21:56:46Z'), run(8, 'schedule', 'cancelled', '2026-12-13T07:38:53Z'), run(7, 'schedule', 'success', '2026-12-13T04:43:32Z', 31)];
  const v = verdict(day, { now, dryRun: false });
  assert.deepEqual([v.ok, v.stop], [true, false]);
  assert.equal(v.lines[0], 'Nightly: success at 000000000, 17.3 h old (2 newer runs stood down, skipped): https://github.com/o/r/actions/runs/7');
  // stood down for a run started by hand, listed after the scheduled ones: that run is the day's, red or green
  const hand = [run(9, 'schedule', 'cancelled', '2026-12-13T21:56:46Z'), run(7, 'workflow_dispatch', 'failure', '2026-12-13T20:00:00Z', 40)];
  const red = verdict(hand, { now, dryRun: false });
  assert.equal(red.stop, true);
  assert.match(red.lines[0], /^Nightly: failure .* \(1 newer run stood down, skipped\): \S+\/7$/);
  // stood down for a run that is still going: the last completed full run is judged, by its own age
  const going = [run(9, 'schedule', 'cancelled', '2026-12-13T21:56:46Z'), run(8, 'schedule', '', '2026-12-13T21:40:00Z'), run(6, 'schedule', 'success', '2026-12-12T21:00:00Z', 31)];
  assert.deepEqual(fullRun(going), { run: going[2], skipped: 1 });
});

test('#8017: a run cancelled for any other reason is judged, not skipped, and skipping never lifts the age limit', () => {
  const now = new Date('2026-12-13T22:00:00Z');
  const stops = (runs, line) => { const v = verdict(runs, { now, dryRun: false }); assert.equal(v.stop, true); assert.match(v.lines[0], line); };
  const green = run(6, 'schedule', 'success', '2026-12-12T21:00:00Z', 31);
  // no full run in the 20 hours before it: it was the day's full run, and someone cancelled it
  stops([run(9, 'schedule', 'cancelled', '2026-12-13T19:00:00Z', 46), green], /^Nightly: cancelled .* old: \S+\/9$/);
  // ci.yml counts 20 hours back from its step, not from the run's start: a run that waited past them ran in full
  stops([run(9, 'schedule', 'cancelled', '2026-12-13T16:50:00Z', 46), green], /^Nightly: cancelled .*\/9$/);
  // a run by hand never stands down
  stops([run(9, 'workflow_dispatch', 'cancelled', '2026-12-13T12:00:00Z'), green], /^Nightly: cancelled .*\/9$/);
  // the run before it was cancelled too: no full run that day
  stops([run(9, 'schedule', 'cancelled', '2026-12-13T21:00:00Z'), run(8, 'schedule', 'cancelled', '2026-12-13T20:30:00Z', 46), run(5, 'schedule', 'success', '2026-12-12T20:00:00Z')], /^Nightly: cancelled .*\/9$/);
  // the run it stood down for is over 36 h old
  stops([run(9, 'schedule', 'cancelled', '2026-12-12T21:00:00Z'), run(4, 'schedule', 'success', '2026-12-12T09:00:00Z', 31)], /^Nightly: success .* 37\.0 h old \(1 newer run stood down, skipped\)/);
});

test('#8017: the stand-down rule here is ci.yml\'s', () => {
  const ci = readFileSync(fileURLToPath(new URL('../workflows/ci.yml', import.meta.url)), 'utf8');
  const step = /- name: One full run a day[\s\S]*?(?=\n      (?:- |#))/.exec(ci)?.[0] ?? '';
  assert.match(step, /if: github\.event_name == 'schedule'/);
  assert.ok(step.includes(`date -u -d '${STAND_DOWN_HOURS} hours ago'`), 'the same window');
  assert.ok(step.includes(String.raw`.id < $GITHUB_RUN_ID and (.event == \"schedule\" or .event == \"workflow_dispatch\") and .conclusion != \"cancelled\"`), 'the same earlier runs');
});

test('release-v2.yml\'s preflight pipes main\'s scheduled and hand-started ci runs into it, with pipefail; release.yml passes the reason', () => {
  const v2 = readFileSync(fileURLToPath(new URL('../workflows/release-v2.yml', import.meta.url)), 'utf8');
  const preflight = /^  preflight:[\s\S]*?(?=^  \S)/m.exec(v2)?.[0] ?? '';
  const nightly = /- name: The nightly[\s\S]*?(?=\n      - )/.exec(preflight)?.[0] ?? '';
  assert.ok(preflight.indexOf('- name: The nightly') < preflight.indexOf('- id: refs'), 'the first step after checkout: its line leads the summary');
  assert.match(nightly, /set -o pipefail/);
  assert.match(nightly, /for event in schedule workflow_dispatch; do\n\s*gh run list -R "\$GITHUB_REPOSITORY" --workflow ci\.yml --event "\$event" --branch main --limit 30 --json \S+ \|\| exit 1\n\s*done \| jq -s add \| node \.github\/scripts\/release-nightly\.mjs/);
  assert.equal(/--json (\S+)/.exec(nightly)[1], FIELDS);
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
