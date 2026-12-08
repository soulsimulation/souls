#!/usr/bin/env node
// The nightly a release stands on (#6397): release-v2.yml's preflight pipes the last completed scheduled `ci` run on
// main into this, as `gh run list --json conclusion,createdAt,headSha,url` prints it, and it prints one line: the run's
// result, its commit and its age. A real run stops when that run is not `success` or is older than MAX_AGE_HOURS,
// unless NIGHTLY_RED_REASON says why it ships anyway; the reason is then the first line of the job's summary. A dry run
// prints the same line and what a real run would do, and goes on.
//   gh run list ... | DRY_RUN=true|false NIGHTLY_RED_REASON=<why> node .github/scripts/release-nightly.mjs
// Reads NOW (ISO, for tests) and appends to GITHUB_STEP_SUMMARY when set. Exits 1 only when a real run stops.
import { appendFileSync, readFileSync } from 'node:fs';
import { pathToFileURL } from 'node:url';

export const MAX_AGE_HOURS = 36;

/** The verdict for the newest run in `runs` (gh's JSON array) at `now`: { ok, stop, lines }. */
export function verdict(runs, { now = new Date(), dryRun = true, reason = '' } = {}) {
  const run = Array.isArray(runs) ? runs[0] : undefined;
  const hours = run ? (now.getTime() - Date.parse(run.createdAt)) / 3_600_000 : NaN;
  const green = run?.conclusion === 'success' && hours <= MAX_AGE_HOURS;
  const nightly = run
    ? `Nightly: ${run.conclusion || 'unfinished'} at ${String(run.headSha).slice(0, 9)}, ${hours.toFixed(1)} h old: ${run.url}`
    : 'Nightly: no completed scheduled ci run on main';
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
