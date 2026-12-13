#!/usr/bin/env node
// The nightly a release stands on (#6397): main's newest completed full `ci` run. release-v2.yml's preflight pipes
// main's scheduled and hand-started `ci` runs into this as one JSON array (`gh run list --json` with FIELDS), and it
// prints one line: the run's result, its commit and its age. A scheduled run that stood down because the day's full run
// had already started (ci.yml, "One full run a day") says nothing about main: it is skipped, and the line says how many
// were (#8017). A run cancelled for any other reason is judged, as not green. A real run stops when the run judged is
// not `success` or is older than MAX_AGE_HOURS, unless NIGHTLY_RED_REASON says why it ships anyway; the reason is then
// the first line of the job's summary. A dry run prints the same line and what a real run would do, and goes on.
//   gh run list ... | DRY_RUN=true|false NIGHTLY_RED_REASON=<why> node .github/scripts/release-nightly.mjs
// Reads NOW (ISO, for tests) and appends to GITHUB_STEP_SUMMARY when set. Exits 1 only when a real run stops.
import { appendFileSync, readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

export const MAX_AGE_HOURS = 36;
/** ci.yml's own window: a scheduled run stands down when a full run on main started this many hours before it. */
export const STAND_DOWN_HOURS = 20;
/** What `gh run list --json` must give for each run. */
export const FIELDS = 'databaseId,event,status,conclusion,createdAt,updatedAt,headSha,url';

/** Whether `run` is a scheduled run that stood down, by ci.yml's rule over `runs`: it ended cancelled, and an earlier
 *  full run on main that was not cancelled started within STAND_DOWN_HOURS. The hours count back from the run's end, not
 *  its start: ci.yml's step ran before that end, so it saw every run counted here and could only stand down. */
export function stoodDown(run, runs) {
  if (run.event !== 'schedule' || run.conclusion !== 'cancelled') return false;
  const since = Date.parse(run.updatedAt) - STAND_DOWN_HOURS * 3_600_000;
  return runs.some((r) => r.databaseId < run.databaseId && r.conclusion !== 'cancelled' && Date.parse(r.createdAt) >= since);
}

/** The newest completed full run in `runs` that did not stand down, and how many newer ones did: { run, skipped }. */
export function fullRun(runs) {
  const done = runs.filter((r) => r.status === 'completed').sort((a, b) => b.databaseId - a.databaseId);
  const at = done.findIndex((r) => !stoodDown(r, runs));
  return { run: done[at], skipped: at < 0 ? done.length : at };
}

/** The verdict for the full run in `runs` (gh's JSON array) at `now`: { ok, stop, lines }. */
export function verdict(runs, { now = new Date(), dryRun = true, reason = '' } = {}) {
  const { run, skipped } = fullRun(Array.isArray(runs) ? runs : []);
  const hours = run ? (now.getTime() - Date.parse(run.createdAt)) / 3_600_000 : NaN;
  const green = run?.conclusion === 'success' && hours <= MAX_AGE_HOURS;
  const passed = skipped ? ` (${skipped} newer run${skipped === 1 ? '' : 's'} stood down, skipped)` : '';
  const nightly = run
    ? `Nightly: ${run.conclusion || 'unfinished'} at ${String(run.headSha).slice(0, 9)}, ${hours.toFixed(1)} h old${passed}: ${run.url}`
    : `Nightly: no completed full ci run on main${passed}`;
  const why = run ? (run.conclusion !== 'success' ? `it is ${run.conclusion || 'unfinished'}` : `it is over ${MAX_AGE_HOURS} h old`) : 'there is none';
  const r = reason.trim().split('\n')[0];
  if (green) return { ok: true, stop: false, lines: [nightly, ...(r ? [`(nightly_red_reason given and not needed: ${r})`] : [])] };
  if (r) return { ok: false, stop: false, lines: [`Released on a nightly that is not green: ${r}`, nightly] };
  const real = `the nightly is not green (${why}) and no nightly_red_reason was given`;
  return dryRun
    ? { ok: false, stop: false, lines: [nightly, `A real run would stop here: ${real}.`] }
    : { ok: false, stop: true, lines: [nightly, `Stopped: ${real}. Give the reason with -f nightly_red_reason=<why> to release anyway.`] };
}

function main() {
  const v = verdict(JSON.parse(readFileSync(0, 'utf8') || '[]'), {
    now: process.env.NOW ? new Date(process.env.NOW) : new Date(),
    dryRun: process.env.DRY_RUN !== 'false',
    reason: process.env.NIGHTLY_RED_REASON || '',
  });
  for (const line of v.lines) console.log(line);
  if (v.stop) console.log(`::error title=Nightly not green::${v.lines[1]}`);
  if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, v.lines.join('\n\n') + '\n\n');
  process.exitCode = v.stop ? 1 : 0;
}

if (import.meta.url === pathToFileURL(process.argv[1] || '').href) main();
