#!/usr/bin/env node
// A red full run of ci.yml (the daily run on main, or a manual run with no `pr`) posts one comment on the issue titled
// "Nightly battery", creating it the first time: the run, its head, and each failed job with the tests that failed in
// it (cargo's `test … FAILED`, node's `not ok` and `✖`), read from the job's log. A green run posts nothing (#5536).
// About 3 + one per failed job REST calls a night. Reads GH_TOKEN, GITHUB_REPOSITORY, GITHUB_RUN_ID, GITHUB_SHA,
// GITHUB_REF_NAME; uses fetch, not the gh CLI, as ci-scope.mjs does on the light runners.
import { pathToFileURL } from 'node:url';

export const TITLE = 'Nightly battery';
/** The jobs that only report (ci-scope.mjs JOBS with `report`): ci-ok does not count them, so neither does this. */
export const REPORT_ONLY = ['v2-worldd-rack'];
const MAX_TESTS = 20;

/** The failing tests a job log names, in order, once each. */
export function failedTests(log) {
  const seen = new Set();
  for (const raw of log.split('\n')) {
    // The runner's timestamp, colours, and pnpm's `<package> test: ` prefix go first.
    const line = raw.replace(/^\S+Z /, '').replace(/\x1b\[[0-9;]*m/g, '').replace(/^\S+ test: /, '').trimEnd();
    const m = line.match(/^test (\S+) \.\.\. FAILED$/) || line.match(/^\s*not ok \d+ - (.+?)(?: # .*)?$/) ||
      line.match(/^\s*✖ (.+?) \(\d[\d.]*m?s\)$/);
    if (m) seen.add(m[1].replace(/\\#/g, '#').trim());
  }
  return [...seen];
}

/** The comment for a red run: `jobs` is [{ name, url, tests }]. */
export function body({ runUrl, sha, ref, event, jobs }) {
  const lines = [`**Red** ${event} run of \`ci\` on \`${ref}\` at ${sha.slice(0, 9)}: ${runUrl}`, ''];
  for (const j of jobs) {
    const more = j.tests.length > MAX_TESTS ? `, and ${j.tests.length - MAX_TESTS} more` : '';
    lines.push(`- [${j.name}](${j.url}): ${j.tests.length ? j.tests.slice(0, MAX_TESTS).map(t => `\`${t}\``).join(', ') + more : 'no test named in the log (a step failed; open the job)'}`);
  }
  lines.push('', 'A red nightly run gets a fix the same day (AGENTS.md, Checks).');
  return lines.join('\n');
}

async function main() {
  const api = process.env.GITHUB_API_URL || 'https://api.github.com', repo = process.env.GITHUB_REPOSITORY;
  const headers = { authorization: `Bearer ${process.env.GH_TOKEN}`, accept: 'application/vnd.github+json' };
  const call = async (path, init = {}) => {
    const r = await fetch(path.startsWith('http') ? path : `${api}${path}`, { ...init, headers: { ...headers, ...init.headers }, signal: AbortSignal.timeout(30_000) });
    if (!r.ok) throw new Error(`${init.method || 'GET'} ${path}: ${r.status} ${await r.text()}`);
    return r;
  };
  const run = process.env.GITHUB_RUN_ID;
  const { jobs } = await (await call(`/repos/${repo}/actions/runs/${run}/jobs?per_page=100`)).json();
  // ci-ok fails whenever another counted job does; it names no test of its own.
  const red = jobs.filter(j => j.name !== 'ci-ok' && !REPORT_ONLY.includes(j.name) && (j.conclusion === 'failure' || j.conclusion === 'timed_out'));
  if (!red.length) { console.log('nightly-report: no failed job; nothing posted'); return; }
  const named = [];
  for (const j of red) {
    let tests = [];
    try { tests = failedTests(await (await call(`/repos/${repo}/actions/jobs/${j.id}/logs`)).text()); } catch (e) { console.log(`nightly-report: ${j.name}: no log (${e.message})`); }
    named.push({ name: j.name + (j.conclusion === 'timed_out' ? ' (timed out)' : ''), url: j.html_url, tests });
  }
  const text = body({ runUrl: `${process.env.GITHUB_SERVER_URL || 'https://github.com'}/${repo}/actions/runs/${run}`, sha: process.env.GITHUB_SHA, ref: process.env.GITHUB_REF_NAME, event: process.env.GITHUB_EVENT_NAME, jobs: named });
  const q = encodeURIComponent(`repo:${repo} is:issue is:open in:title "${TITLE}"`);
  const found = (await (await call(`/search/issues?q=${q}&per_page=20`)).json()).items.find(i => i.title === TITLE);
  const post = (path, data) => call(path, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(data) });
  if (found) {
    const c = await (await post(`/repos/${repo}/issues/${found.number}/comments`, { body: text })).json();
    console.log(`nightly-report: ${red.length} failed job(s) posted: ${c.html_url}`);
  } else {
    const i = await (await post(`/repos/${repo}/issues`, { title: TITLE, body: `Each red full run of \`ci\` (the daily run on main, a manual run with no \`pr\`) comments here, naming its failed jobs and tests (.github/scripts/nightly-report.mjs, #5536).\n\n${text}` })).json();
    console.log(`nightly-report: ${red.length} failed job(s); opened ${i.html_url}`);
  }
}

if (import.meta.url === pathToFileURL(process.argv[1] || '').href) await main();
