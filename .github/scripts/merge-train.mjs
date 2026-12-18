#!/usr/bin/env node
// The merge train's decisions, for .github/workflows/merge-train.yml (the label flow is documented there).
//
//   node .github/scripts/merge-train.mjs next  --repo o/r [--maintainer login] [--notify-issue n] [--freeze <sha>] [--output file]
//        the oldest `merge:ready` PR that can go now: pr, tier, head_ref, head_sha, base_ref, same_repo, more, and
//        mode=nonstrict|strict (with mode_why) from landingMode(), after waiting up to 15 minutes while the head's
//        required checks are pending and could still land it non-strict; a red main CI is reported once on --notify-issue.
//        During a release freeze (--freeze, the RELEASE_FREEZE repo variable, default $RELEASE_FREEZE) it picks nothing:
//        pr is empty, frozen names the pinned sha, PRs already enqueued are taken back out of the queue (they keep
//        merge:ready), and the reason goes to the run's summary. In queue mode (#7400) the pick enqueues every pickable
//        PR itself, at its head, with no rebase and no re-test (enqueued lists them), and returns only the first that
//        conflicts with main (mode=conflict) for the workflow to eject with needs:rebase and the conflicted files.
//        A needs:rebase PR that GitHub reports free of conflict has the label taken off and goes on (cleared lists it).
//        A PR with any file outside ci-scope.mjs's LOW_RISK waits (skipped as mixed-cap, label kept) while MIXED_CAP
//        such PRs are queued or set to auto-merge. A PR with auto-merge on and green checks that is still not in the
//        queue after 10 minutes counts as not queued: its auto-merge is disabled and it is enqueued again (requeued)
//   node .github/scripts/merge-train.mjs wait  --repo o/r --sha <sha> [--checks a,b] [--timeout-min 60] [--output f]
//        polls check runs and commit statuses on <sha> until every required check concluded: result=pass|fail|timeout
//   node .github/scripts/merge-train.mjs merge --repo o/r --pr <n> --sha <sha> [--queue true]
//        squash-merges exactly <sha>; with --queue, hands exactly <sha> to GitHub's merge queue instead
//   node .github/scripts/merge-train.mjs hold --repo o/r --pr <n>
//        merge:ready was removed: takes the PR out of the merge queue, or disables its auto-merge
//   node .github/scripts/merge-train.mjs dequeued --repo o/r --pr <n> [--reason r]
//        the queue dropped the PR: unless it merged or re-entered, ejects it with queue:dropped and one comment naming
//        the reason and the failed merge-group run, or, when none failed, the runs it found (or that it found none)
//   node .github/scripts/merge-train.mjs eject --repo o/r --pr <n> [--label needs:rebase] --message-file <file>
//        takes the PR off the train (removes merge:ready), adds the label, comments why
//
// Every GitHub call goes through `gh api` (GH_TOKEN), except the enqueue: `gh pr merge` picks the right mutation.
import { execFileSync } from 'node:child_process';
import { appendFileSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { loadPolicy, tierFor } from '../../tools/proof/tier.mjs';
import { APPROVED_LABEL, maintainerApproved } from '../../tools/proof/gate.mjs';
import { FULL_EVENTS, JOBS, lowRisk } from './ci-scope.mjs';
import { coveredByQueue } from './ci-main.mjs';

// The maintainer gate itself is tools/proof/gate.mjs, enforced by the required `proof-ok` check; the train uses the same
// rule only to leave unapproved T3-T4 PRs queued instead of waiting on a check that will fail.
export { APPROVED_LABEL, maintainerApproved };

export const READY = 'merge:ready', REBASE = 'needs:rebase';
export const DEFAULT_CHECKS = ['ci-ok', 'gitleaks', 'path-guard', 'scrub-guard', 'fragment', 'proof-ok'];
const AWAITING = '<!-- merge-train:awaiting-approval -->';
const MAIN_RED = '<!-- merge-train:main-red';
/**
 * Paths that always take the strict path (rebase and re-test), whatever their tier: the engine (the vendored Mars
 * engine, the engine packages and kernel, the world compiler), conformance pins, the lockfile, the walk and bundle
 * baselines, and the workflows. The release gate's scope map (SCOPE_RULES) has no engine-specific rule to derive this
 * from: it maps all of packages/ to the same steps.
 */
export const STRICT_PATHS = [
  [/^(mars\/|packages\/(engine-[^/]+|kernel|world-compiler)\/)/, 'engine-sensitive paths'],
  [/^packages\/conformance\//, 'conformance pins'],
  [/^pnpm-lock\.yaml$/, 'lockfile'],
  [/^(?:v2\/tools\/walk-gate\/baseline\/|tools\/test-harness\/bundle-budget\/baseline\.json$)/, 'walk or bundle baseline'],
  [/^\.github\/workflows\//, 'workflows'],
];
const strictPath = files => STRICT_PATHS.find(([re]) => files.some(f => re.test(f)))?.[1];
const rank = t => ['T0', 'T1', 'T2', 'T3', 'T4'].indexOf(t);

/** Why a ready PR cannot go now, or null when it can. */
export function blocker({ pr, tier, approved, defaultBranch }) {
  const labels = (pr.labels ?? []).map(l => l.name ?? l);
  if (pr.state && pr.state !== 'open') return 'closed';
  if (pr.draft) return 'draft';
  if (labels.includes(REBASE)) return 'needs-rebase';
  if (pr.base?.ref && pr.base.ref !== defaultBranch) return 'not-default-branch';
  if (rank(tier) >= 3 && !approved) return 'awaiting-approval';
  return null;
}

/**
 * The release freeze (#1838): the repo variable RELEASE_FREEZE holds the release pin's sha, optionally followed by a
 * note, from the pin until release.yml is dispatched. While it is set the train merges and enqueues nothing, so main's
 * HEAD stays the pinned commit. Null when unset or blank.
 */
export function releaseFreeze(value) {
  const [sha, ...note] = String(value ?? '').trim().split(/\s+/).filter(Boolean);
  return sha ? { sha, note: note.join(' ') } : null;
}

/** GitHub's merge queue is on when the default branch's rules require it. The maintainer adds that rule. */
export const queueRequired = rules => rules.some(r => r.type === 'merge_queue');

/** Already in the queue, or waiting to enter it through auto-merge: the train has nothing more to do for it. */
export const queued = s => Boolean(s.isInMergeQueue || s.autoMergeRequest);

/** The mutation that undoes `queued`, with its input field. */
export function holdAction(s) {
  if (s.isInMergeQueue) return ['dequeuePullRequest', 'id'];
  return s.autoMergeRequest ? ['disablePullRequestAutoMerge', 'pullRequestId'] : null;
}

/** The queue let go of a PR that did not merge, that has not re-entered, and that its author still wants landed. */
export const dropped = s => !s.merged && !s.isInMergeQueue && (s.labels?.nodes ?? []).some(l => l.name === READY);

/** The label a dropped PR gets, so the drop shows in PR lists and not only in a comment; a re-enqueue removes it. */
export const DROPPED = 'queue:dropped';

/**
 * Auto-merge on and every required check green, yet not in the queue for over 10 minutes: GitHub did not enqueue it
 * (#3737 sat like this for about 6 hours, skipped as queued on every pass). The train then counts it as not queued.
 */
export const STALE_AUTO_MERGE_MS = 10 * 60_000;
export function staleAutoMerge(s, checks, now) {
  if (s.isInMergeQueue || !s.autoMergeRequest || checks !== 'pass') return false;
  return now - Date.parse(s.autoMergeRequest.enabledAt) > STALE_AUTO_MERGE_MS;
}

/** The newest failed merge-group run for this PR (its group's branch is gh-readonly-queue/<base>/pr-<n>-<sha>). */
export function failingGroupRun(runs, pr, base) {
  const prefix = `gh-readonly-queue/${base}/pr-${pr}-`;
  return runs.filter(r => String(r.head_branch).startsWith(prefix) && ['failure', 'timed_out'].includes(r.conclusion))
    .sort((a, b) => String(b.created_at).localeCompare(String(a.created_at)))[0] ?? null;
}

/** The PR's newest merge group's runs, whatever they concluded: its newest group branch, the newest run per workflow. */
export function groupRuns(runs, pr, base) {
  const prefix = `gh-readonly-queue/${base}/pr-${pr}-`;
  const mine = runs.filter(r => String(r.head_branch).startsWith(prefix))
    .sort((a, b) => String(b.created_at).localeCompare(String(a.created_at)) || b.id - a.id);
  const seen = new Set();
  return mine.filter(r => r.head_branch === mine[0].head_branch && !seen.has(r.name) && seen.add(r.name))
    .sort((a, b) => String(a.name).localeCompare(String(b.name)));
}

/** What the drop comment says about the merge-group runs: the failed one, else what was found, else that none was. */
export function dropRunNote({ failed, found, read, scanned = 100 }) {
  if (failed) return `The failed merge-group run: ${failed.html_url}`;
  if (!read) return 'The merge-group runs could not be read; look for its `gh-readonly-queue` branch in the Actions tab.';
  if (!found.length) return `No merge-group run for it was found among the newest ${scanned}; look for its \`gh-readonly-queue\` branch in the Actions tab.`;
  const list = found.map(r => `- \`${r.name}\` run [${r.id}](${r.html_url}): ${r.conclusion ?? r.status}`).join('\n');
  return `None of its merge-group runs failed. Its newest merge group (\`${found[0].head_branch}\`) ran:\n${list}`;
}

/**
 * How many PRs with a file outside the low-risk paths (ci-scope.mjs `lowRisk`) may be in the queue or waiting to enter
 * it through auto-merge at once. One more waits for room, keeping merge:ready; low-risk PRs enqueue up to the queue's
 * own limit. A PR whose file list cannot be read counts as not low-risk. 8 since merge groups run no heavy leg (Gene,
 * 18 Nov: ci-scope.mjs lightOnly), so a group of mixed PRs costs about what a low-risk one does.
 */
export const MIXED_CAP = 8;

/** `gh pr merge` enqueues a PR whose checks are green and otherwise enables auto-merge, which enqueues it once they are. */
export const enqueueArgs = ({ repo, pr, sha }) => ['pr', 'merge', String(pr), '--repo', repo, '--auto', '--squash', '--match-head-commit', sha];

/** The PR as GitHub reads it once `mergeable` is known: it is computed lazily, so it is asked again briefly. */
function settled({ repo, pr, api }) {
  for (let i = 0; pr.mergeable == null && i < 3; i++) {
    (api.pause ?? pause)(3000);
    pr = api.gh(`repos/${repo}/pulls/${pr.number}`);
  }
  return pr;
}

/** A real conflict with its base, as GitHub reports it. Behind its base is not one: the queue merges that as is. */
export const conflicts = pr => pr.mergeable === false || pr.mergeable_state === 'dirty';

/**
 * How a pickable PR lands when the queue is on (#7400). The queue's group-check tests the combination, so nothing is
 * rebased or re-tested here: a PR goes to the queue at its head, behind main or not. Only a real conflict stays out,
 * and goes back to its author with the conflicted files. Still unknown goes to the queue, which refuses what conflicts.
 */
function queueMode({ repo, pr, api }) {
  pr = settled({ repo, pr, api });
  if (conflicts(pr)) return { mode: 'conflict', why: 'conflicts with main: back to its author with the files', pr };
  return { mode: 'queue', why: 'the merge queue tests and lands it', pr };
}

/**
 * How a pickable PR lands. `nonstrict`: squash its current head as is, even when behind main. Only for T0-T2, no
 * STRICT_PATHS file, required checks green on the head, GitHub reporting it mergeable without conflict, and main's
 * CI green (mainCiState). Anything else is `strict`: rebase onto main, re-test, merge.
 */
export function landingMode({ tier, files = [], mergeable, mergeableState, headChecks, mainCi }) {
  if (rank(tier) >= 3) return { mode: 'strict', why: `tier ${tier}` };
  const path = strictPath(files);
  if (path) return { mode: 'strict', why: path };
  if (mainCi !== 'success') return { mode: 'strict', why: `main CI ${mainCi ?? 'unknown'}` };
  if (mergeable !== true || mergeableState === 'dirty') return { mode: 'strict', why: `not mergeable (${mergeableState ?? 'unknown'})` };
  if (headChecks !== 'pass') return { mode: 'strict', why: `head checks ${headChecks}` };
  return { mode: 'nonstrict', why: 'T0-T2, green on head, mergeable' };
}

/** How long the pick waits for a head's pending required checks before deciding (then pending counts as strict). */
export const HEAD_WAIT_MS = 15 * 60_000, HEAD_POLL_MS = 20_000;

/**
 * Whether the pick should wait before choosing the mode: the head's required checks are still pending, and green ones
 * would land it non-strict (unknown mergeability counts as possible; GitHub decides it later). Adding merge:ready
 * re-runs label-triggered required checks (proof-ok, fragment) just as the train starts, so deciding at once would
 * make every labelled PR strict, and a behind PR without a token would leave with needs:rebase. Failed checks, or
 * anything else that makes the PR strict, decide at once.
 */
export function awaitHead(state) {
  return state.headChecks === 'pending' && landingMode({ ...state, headChecks: 'pass', mergeable: state.mergeable ?? true }).mode === 'nonstrict';
}

/**
 * Main's CI over its recent ci.yml runs (push, schedule and workflow_dispatch on the default branch). The daily
 * scheduled run and manual runs are full scope (ci-scope.mjs FULL_EVENTS); a push runs only the light legs its paths
 * pick, and a narrower green run says nothing about an earlier failure: main is green only
 * when no run failed after the newest green full-scope run (`isFull`: a scheduled or manual run, or one whose every
 * qualify job succeeded). A failed run re-run green counts as green (a re-run keeps its id). Cancelled and skipped runs say
 * nothing. With no green full-scope run in the window main is `unproven` (strict): an older failure may be hidden.
 * Red returns `since`, the first failed run of the streak, which keys the one notice per red streak.
 */
export function mainCiState(runs = [], isFull = () => false) {
  const done = runs.filter(r => r.status === 'completed' && !['cancelled', 'skipped'].includes(r.conclusion)).sort((a, b) => b.id - a.id);
  const red = [];
  let proven = false;
  for (const r of done) {
    if (r.conclusion !== 'success') red.push(r);
    else if (isFull(r)) { proven = true; break; }
  }
  if (red.length) return { conclusion: red[0].conclusion, since: red.at(-1).id };
  return proven ? { conclusion: 'success', since: null } : { conclusion: 'unproven', since: 'unproven' };
}

/** A run checked everything: the daily scheduled run or one started by hand (ci.yml then scopes to full, FULL_EVENTS),
 * every qualify job ran and succeeded, or the
 * merge queue's run at the same sha did (older runs only, ci-main.mjs: the push ran `merge-group-covered` instead). */
export function fullScope(run, jobs) {
  if (FULL_EVENTS.includes(run.event) || coveredByQueue(jobs)) return true;
  const ok = new Set(jobs.filter(j => j.conclusion === 'success').map(j => j.name));
  return JOBS.every(j => ok.has(j.name));
}

/**
 * Folds check runs and commit statuses into one verdict over the required names (latest run per name wins).
 * `workflowRuns` (the Actions runs at the same head) drop stale results first: a check run whose workflow run was
 * cancelled, or was replaced by a newer run of the same workflow at this head, or that predates the attempt now
 * re-running, says nothing about the head. A run with every job skipped (an unrelated label's event) replaces nothing.
 * A name left with only stale results is pending, as is a `cancelled`
 * conclusion; the callers' bounded waits turn a pending that never resolves into a timeout.
 */
export function summarizeChecks({ runs = [], statuses = [], required = DEFAULT_CHECKS, workflowRuns = [] }) {
  const bySuite = new Map(workflowRuns.filter(w => w.check_suite_id != null).map(w => [w.check_suite_id, w]));
  const newest = new Map(); // workflow_id -> its newest run at this head that did anything
  for (const w of workflowRuns) { if (w.conclusion === 'skipped') continue; const prev = newest.get(w.workflow_id); if (!prev || w.id > prev.id) newest.set(w.workflow_id, w); }
  const stale = r => {
    const w = r.check_suite?.id != null && bySuite.get(r.check_suite.id);
    if (!w) return false; // not an Actions run we know of: judged on its own
    if (w.conclusion === 'cancelled' || newest.get(w.workflow_id) !== w) return true;
    return w.status !== 'completed' && r.status === 'completed' && !!r.completed_at && !!w.run_started_at && r.completed_at < w.run_started_at;
  };
  const latest = new Map(), seen = new Set();
  for (const r of runs) {
    seen.add(r.name);
    if (stale(r)) continue;
    const prev = latest.get(r.name);
    if (!prev || r.id > prev.id) latest.set(r.name, r);
  }
  const status = new Map();
  for (const s of statuses) if (!status.has(s.context)) status.set(s.context, s); // API returns newest first
  const failed = [], pending = [], missing = [];
  for (const name of required) {
    const r = latest.get(name), s = status.get(name);
    if (r) {
      if (r.status !== 'completed' || r.conclusion === 'cancelled') pending.push(name);
      else if (!['success', 'neutral', 'skipped'].includes(r.conclusion)) failed.push(`${name} (${r.conclusion})`);
    } else if (seen.has(name)) pending.push(name); // only stale runs so far: the replacing run has not reported it yet
    else if (s) {
      if (s.state === 'pending') pending.push(name);
      else if (s.state !== 'success') failed.push(`${name} (${s.state})`);
    } else missing.push(name);
  }
  const state = failed.length ? 'fail' : pending.length || missing.length ? 'pending' : 'pass';
  return { state, failed, pending, missing };
}

export function parseChecks(text) {
  const list = String(text ?? '').split(/[\s,]+/).map(s => s.trim()).filter(Boolean);
  return list.length ? list : DEFAULT_CHECKS;
}

// ── gh ──────────────────────────────────────────────────────────────────────────────────────────────────────────
const ghRaw = (args, input) => execFileSync('gh', ['api', ...args], { encoding: 'utf8', input, maxBuffer: 1 << 26, stdio: [input ? 'pipe' : 'ignore', 'pipe', 'pipe'] });
const gh = (...args) => { const out = ghRaw(args); return out.trim() ? JSON.parse(out) : null; };
const ghAll = path => gh(path, '--paginate', '--slurp').flat();

const pause = ms => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
function comment(repo, pr, body) { ghRaw([`repos/${repo}/issues/${pr}/comments`, '--input', '-'], JSON.stringify({ body })); }

function queueState(repo, pr) {
  const [owner, name] = repo.split('/');
  const query = 'query($owner:String!,$name:String!,$pr:Int!){repository(owner:$owner,name:$name){pullRequest(number:$pr){id merged isInMergeQueue headRefOid baseRefName autoMergeRequest{enabledAt} labels(first:50){nodes{name}}}}}';
  return gh('graphql', '-f', `query=${query}`, '-f', `owner=${owner}`, '-f', `name=${name}`, '-F', `pr=${pr}`).data.repository.pullRequest;
}

function hold(state) {
  const action = holdAction(state);
  if (action) gh('graphql', '-f', `query=mutation($id:ID!){${action[0]}(input:{${action[1]}:$id}){clientMutationId}}`, '-f', `id=${state.id}`);
  return action?.[0] ?? null;
}

/** Hands exactly `sha` of `pr` to the merge queue (auto-merge, so it enters once its checks are green). */
function enqueue({ repo, pr, sha }) {
  execFileSync('gh', enqueueArgs({ repo, pr, sha }), { stdio: ['ignore', 'inherit', 'pipe'] });
  unlabel(repo, pr, DROPPED);
}

function unlabel(repo, pr, label) {
  try { ghRaw(['-X', 'DELETE', `repos/${repo}/issues/${pr}/labels/${encodeURIComponent(label)}`]); } catch { /* not there */ }
}

function eject({ repo, pr, label, message }) {
  try { ghRaw(['-X', 'DELETE', `repos/${repo}/issues/${pr}/labels/${encodeURIComponent(READY)}`]); } catch { /* already gone */ }
  if (label) ghRaw([`repos/${repo}/issues/${pr}/labels`, '--input', '-'], JSON.stringify({ labels: [label] }));
  if (message) comment(repo, pr, message);
  console.log(`ejected #${pr}${label ? ` with ${label}` : ''}`);
}

/** What summarizeChecks reads for one head: its check runs, commit statuses and the Actions runs behind them. */
export function readChecks(api, repo, sha) {
  return {
    runs: api.ghAll(`repos/${repo}/commits/${sha}/check-runs?per_page=100`).flatMap(p => p.check_runs ?? p),
    statuses: api.ghAll(`repos/${repo}/commits/${sha}/statuses?per_page=100`),
    workflowRuns: api.ghAll(`repos/${repo}/actions/runs?head_sha=${sha}&per_page=100`).flatMap(p => p.workflow_runs ?? p),
  };
}

/** A PR with auto-merge on but a failed required check never enters the queue: say so on the notify issue, once per head. */
function reportStuck({ repo, pr, sha, failed, notifyIssue, api }) {
  console.error(`::warning::merge-train: #${pr} has auto-merge on but required checks failed, so it will not enter the queue: ${failed.join(', ')}`);
  if (!notifyIssue) return;
  try {
    const marker = `<!-- merge-train-stuck ${pr} ${sha} -->`;
    if (!api.ghAll(`repos/${repo}/issues/${notifyIssue}/comments?per_page=100`).some(c => String(c.body).startsWith(marker)))
      api.comment(repo, notifyIssue, `${marker}\nMerge train: #${pr} has auto-merge on, but required checks failed at \`${sha.slice(0, 9)}\` (${failed.join(', ')}), so it is not in the queue and will not enter it. Fix the checks, or remove \`merge:ready\` to let the train re-pick it.`);
  } catch (e) { console.error(`merge-train: could not post the stuck-PR notice on #${notifyIssue}: ${e.message}`); }
}

export function next({ repo, maintainer, notifyIssue, freeze = null, api = { gh, ghAll, comment, queueState, hold, enqueue, unlabel, eject } }) {
  const repoInfo = api.gh(`repos/${repo}`);
  const defaultBranch = repoInfo.default_branch;
  const queue = queueRequired(api.ghAll(`repos/${repo}/rules/branches/${encodeURIComponent(defaultBranch)}?per_page=100`));
  const candidates = api.ghAll(`repos/${repo}/issues?state=open&labels=${encodeURIComponent(READY)}&per_page=100`)
    .filter(i => i.pull_request).map(i => i.number).sort((a, b) => a - b);
  if (freeze) {
    // Held, not ejected: the PRs keep merge:ready and the first run after the freeze ends takes them as usual. In queue
    // mode a PR enqueued before the pin (in the queue, or waiting there through auto-merge) is taken back out, since
    // it would otherwise land on main after the pin; the dequeued relay sees the freeze and does not eject it.
    const skipped = candidates.map(pr => {
      const held = queue ? api.hold(api.queueState(repo, pr)) : null;
      return { pr, why: 'release-freeze', ...(held ? { held } : {}) };
    });
    const why = `release freeze at ${freeze.sha}${freeze.note ? ` (${freeze.note})` : ''}: nothing is merged or enqueued until RELEASE_FREEZE is cleared`;
    return { pr: '', more: false, skipped, queue, frozen: freeze.sha, frozen_why: why };
  }
  const policy = loadPolicy();
  const skipped = [];
  // Read once per pick: the mixed cap looks at every candidate's files and queue state, the pick at its own.
  const filesRead = new Map(), states = new Map();
  const filesOf = n => {
    if (!filesRead.has(n)) {
      let files = null; // unreadable: not low-risk, and not pickable this run
      try { files = api.ghAll(`repos/${repo}/pulls/${n}/files?per_page=100`).flatMap(f => [f.filename, f.previous_filename]).filter(Boolean); }
      catch (e) { console.error(`merge-train: could not read the files of #${n}: ${e.message}`); }
      filesRead.set(n, files);
    }
    return filesRead.get(n);
  };
  const stateOf = n => { if (!states.has(n)) states.set(n, api.queueState(repo, n)); return states.get(n); };
  let mixedQueued; // counted when the first mixed PR is about to enqueue
  const now = api.now ?? Date.now;
  const enqueued = [], cleared = [], requeued = [];
  for (const [i, n] of candidates.entries()) {
    let pr = api.gh(`repos/${repo}/pulls/${n}`);
    let labels = (pr.labels ?? []).map(l => l.name);
    const files = filesOf(n);
    if (!files) { skipped.push({ pr: n, why: 'files-unreadable' }); continue; }
    // #7400: needs:rebase stands for a real conflict only. Once GitHub reports none (its author rebased and left the
    // label on, or main moved past the conflict), the label comes off and the PR goes on, behind main or not.
    if (queue && labels.includes(REBASE)) {
      pr = settled({ repo, pr, api });
      if (pr.mergeable === true && !conflicts(pr)) {
        api.unlabel(repo, n, REBASE);
        labels = labels.filter(l => l !== REBASE);
        pr = { ...pr, labels: (pr.labels ?? []).filter(l => (l.name ?? l) !== REBASE) };
        cleared.push(n);
      }
    }
    const { tier } = tierFor(files, policy, labels);
    let approved = false;
    if (rank(tier) >= 3) {
      approved = maintainerApproved({ reviews: api.ghAll(`repos/${repo}/pulls/${n}/reviews?per_page=100`),
        events: labels.includes(APPROVED_LABEL) ? api.ghAll(`repos/${repo}/issues/${n}/events?per_page=100`) : [], labels, maintainer });
    }
    const why = blocker({ pr, tier, approved, defaultBranch });
    if (why === 'awaiting-approval') {
      const comments = api.ghAll(`repos/${repo}/issues/${n}/comments?per_page=100`);
      if (!comments.some(c => String(c.body).startsWith(AWAITING))) {
        api.comment(repo, n, `${AWAITING}\nMerge train: this PR is ${tier}, so it waits for @${maintainer}'s approving review (or, on a PR they authored, the \`${APPROVED_LABEL}\` label added by them). It stays queued and goes on the next run after approval.`);
      }
    }
    if (why) { skipped.push({ pr: n, tier, why }); continue; }
    if (queue) {
      const qs = stateOf(n);
      const checks = queued(qs) && !qs.isInMergeQueue ? summarizeChecks({ ...readChecks(api, repo, pr.head.sha), required: DEFAULT_CHECKS }) : null;
      if (checks && staleAutoMerge(qs, checks.state, now())) {
        // Green, auto-merge on, still not in the queue: disable auto-merge and enqueue it again below, as for a new PR.
        api.hold(qs);
        states.set(n, { ...qs, autoMergeRequest: null });
        requeued.push(n);
        console.error(`::warning::merge-train: #${n} auto-merge on since ${qs.autoMergeRequest.enabledAt} with green checks but not in the merge queue: disabled and re-enqueued`);
      } else if (queued(qs)) {
        // Auto-merge waits for green checks; one that failed never enqueues, so report it instead of skipping forever.
        const failed = checks?.failed ?? [];
        if (failed.length) reportStuck({ repo, pr: n, sha: pr.head.sha, failed, notifyIssue, api });
        skipped.push({ pr: n, tier, why: 'queued', ...(failed.length ? { failed } : {}) });
        continue;
      }
      if (!lowRisk(files)) {
        mixedQueued ??= candidates.filter(m => m !== n && queued(stateOf(m)) && !lowRisk(filesOf(m))).length;
        if (mixedQueued >= MIXED_CAP) { skipped.push({ pr: n, tier, why: 'mixed-cap', mixed_queued: mixedQueued }); continue; }
      }
    }
    let mode;
    if (queue) {
      ({ pr, ...mode } = queueMode({ repo, pr, api }));
      if (mode.mode === 'queue') {
        // Every pickable PR goes in now, in this one pass: the queue holds several at once and tests them together.
        try {
          api.enqueue({ repo, pr: n, sha: pr.head.sha });
        } catch (e) {
          const why = String(e.stderr || e.message).trim();
          api.eject({ repo, pr: n, message: `Merge train: GitHub refused to put this PR in the merge queue, so it left the train:\n\n\`\`\`\n${why}\n\`\`\`\n\nFix it and add \`merge:ready\` again.` });
          skipped.push({ pr: n, tier, why: 'enqueue-refused' });
          continue;
        }
        enqueued.push(n);
        states.set(n, { ...stateOf(n), autoMergeRequest: { enabledAt: new Date(now()).toISOString() } });
        if (mixedQueued !== undefined && !lowRisk(files)) mixedQueued++;
        continue;
      }
    } else mode = pickMode({ repo, pr, tier, files, defaultBranch, notifyIssue, api });
    return {
      pr: n, tier, head_ref: pr.head.ref, head_sha: pr.head.sha, base_ref: pr.base.ref, title: pr.title,
      same_repo: pr.head.repo?.full_name === repo, more: candidates.length - i - 1 > 0, skipped,
      mode: mode.mode, mode_why: mode.why, queue, enqueued, cleared, requeued,
    };
  }
  return { pr: '', more: false, skipped, queue, enqueued, cleared, requeued };
}

/**
 * The queue dropped a PR (the `dequeued` relay, read after a short wait). Unless it merged, re-entered, was held or a
 * release freeze is on, it leaves the train: merge:ready off, queue:dropped on, and one comment with the reason and
 * the failed merge-group run, or, when none failed, the newest group's runs and their conclusions (or that none was
 * found). The comment carries a marker (PR, head, failed run), so a second relay of the same drop adds nothing.
 */
export function reportDrop({ repo, pr, reason, freeze = null, api = { gh, ghAll, queueState, hold, eject } }) {
  const state = api.queueState(repo, pr);
  if (!dropped(state)) return `#${pr} merged, re-entered or was held: nothing to do`;
  if (freeze) return `#${pr} left the queue during the release freeze at ${freeze.sha}: kept merge:ready, the train re-enqueues it after the freeze`;
  api.hold(state); // auto-merge left on would make the next merge:ready look already queued
  let run = null, found = [], read = false; // best effort: without the runs the comment still goes, pointing at the Actions tab
  try {
    const runs = api.gh(`repos/${repo}/actions/runs?event=merge_group&per_page=100`)?.workflow_runs ?? [];
    run = failingGroupRun(runs, pr, state.baseRefName ?? 'main');
    found = groupRuns(runs, pr, state.baseRefName ?? 'main');
    read = true;
  } catch (e) { console.error(`merge-train: could not read the merge-group runs: ${e.message}`); }
  const marker = `<!-- merge-train-dropped ${pr} ${state.headRefOid ?? ''} ${run?.id ?? 'no-run'} -->`;
  const posted = api.ghAll(`repos/${repo}/issues/${pr}/comments?per_page=100`).some(c => String(c.body).startsWith(marker));
  const where = dropRunNote({ failed: run, found, read });
  api.eject({ repo, pr, label: DROPPED, message: posted ? null : `${marker}\nMerge queue: this PR left the queue without merging (reason: \`${reason || 'not given'}\`), so it left the train and has the \`${DROPPED}\` label. ${where}\n\nFix it and add \`merge:ready\` again; re-entering the queue removes \`${DROPPED}\`.` });
  return `#${pr} dropped from the queue (${reason || 'no reason'}): ejected with ${DROPPED}${posted ? ', comment already there' : ''}${run ? `, failed run ${run.id}` : found.length ? `, no failed run (${found.map(r => `${r.name} ${r.conclusion ?? r.status}`).join(', ')})` : read ? ', no merge-group run found' : ', runs unreadable'}`;
}

function pickMode({ repo, pr, tier, files, defaultBranch, notifyIssue, api }) {
  if (rank(tier) >= 3 || strictPath(files)) return landingMode({ tier, files });
  let ci; // unreadable main CI (token scope, API error) counts as not green: strict
  try {
    const runs = (api.gh(`repos/${repo}/actions/workflows/ci.yml/runs?branch=${encodeURIComponent(defaultBranch)}&status=completed&per_page=50`)?.workflow_runs ?? [])
      .filter(r => ['push', ...FULL_EVENTS].includes(r.event));
    ci = mainCiState(runs, r => fullScope(r, FULL_EVENTS.includes(r.event) ? [] : api.ghAll(`repos/${repo}/actions/runs/${r.id}/jobs?per_page=100`).flatMap(p => p.jobs ?? p)));
  } catch { ci = { conclusion: 'unreadable', since: 'unreadable' }; }
  const readHead = () => summarizeChecks({ ...readChecks(api, repo, pr.head.sha), required: parseChecks(process.env.CHECKS) }).state;
  let headChecks = readHead();
  // Pending (not failed) head checks: wait, bounded, before choosing; on timeout pending is strict, as before.
  const now = api.now ?? Date.now, deadline = now() + HEAD_WAIT_MS;
  for (let i = 0; awaitHead({ tier, files, mergeable: pr.mergeable, mergeableState: pr.mergeable_state, mainCi: ci.conclusion, headChecks }) && now() < deadline; i++) {
    if (!i) console.error(`merge-train: #${pr.number} head checks pending, waiting up to ${HEAD_WAIT_MS / 60_000} min before choosing the landing mode`);
    (api.pause ?? pause)(HEAD_POLL_MS);
    headChecks = readHead();
  }
  // GitHub computes `mergeable` lazily (null until then, e.g. right after main moved): ask again briefly, when it decides.
  for (let i = 0; ci.conclusion === 'success' && headChecks === 'pass' && pr.mergeable == null && i < 3; i++) {
    (api.pause ?? pause)(3000);
    pr = api.gh(`repos/${repo}/pulls/${pr.number}`);
  }
  const mode = landingMode({ tier, files, mergeable: pr.mergeable, mergeableState: pr.mergeable_state, mainCi: ci.conclusion, headChecks });
  if (ci.conclusion !== 'success' && notifyIssue) {
    // The notice is best effort: a locked issue or a bad MERGE_TRAIN_NOTIFY_ISSUE must not stall the train.
    const marker = `${MAIN_RED}:${typeof ci.since === 'number' ? ci.since : `${ci.since}-${new Date().toISOString().slice(0, 10)}`} -->`;
    try {
      if (!api.ghAll(`repos/${repo}/issues/${notifyIssue}/comments?per_page=100`).some(c => String(c.body).startsWith(marker))) {
        api.comment(repo, notifyIssue, `${marker}\nMerge train: CI on \`${defaultBranch}\` is ${ci.conclusion}${typeof ci.since === 'number' ? ` since run ${ci.since}` : ''}, so the train stopped non-strict merges: every PR goes through the strict path (rebase and re-test, or \`needs:rebase\` when it cannot be rebased) until a full-scope run on \`${defaultBranch}\` is green, or the failed run is re-run green.`);
      }
    } catch (e) { console.error(`merge-train: could not post the main-CI notice on #${notifyIssue}: ${e.message}`); }
  }
  return mode;
}

export async function wait({ repo, sha, required, timeoutMin = 60, pollSec = 20, api = { ghAll, gh }, sleep = ms => new Promise(r => setTimeout(r, ms)), now = Date.now }) {
  const deadline = now() + timeoutMin * 60_000;
  let s, failedBefore = null;
  for (;;) {
    s = summarizeChecks({ ...readChecks(api, repo, sha), required });
    if (s.state === 'pass') return { result: 'pass', ...s };
    // A failure counts once it is seen on two polls in a row: an approval re-runs `proof-ok` (proof-check.yml) at the
    // moment it kicks the train, so the first poll can still see the failed run from before the approval.
    if (s.state === 'fail') {
      const key = s.failed.join('|');
      if (failedBefore === key) return { result: 'fail', ...s };
      failedBefore = key;
    } else failedBefore = null;
    if (now() >= deadline) return { result: 'timeout', ...s };
    await sleep(pollSec * 1000);
  }
}

function out(file, obj) {
  const lines = Object.entries(obj).filter(([, v]) => typeof v !== 'object').map(([k, v]) => `${k}=${String(v).replace(/\n/g, ' ')}`);
  if (file) appendFileSync(file, `${lines.join('\n')}\n`);
  console.log(JSON.stringify(obj, null, 2));
}

async function main([mode, ...argv]) {
  const opt = k => { const i = argv.indexOf(k); return i >= 0 ? argv[i + 1] : undefined; };
  const repo = opt('--repo') ?? process.env.GITHUB_REPOSITORY;
  if (!repo) { console.error('--repo is required'); return 2; }
  if (mode === 'next') {
    const r = next({ repo, maintainer: opt('--maintainer') ?? process.env.MAINTAINER ?? repo.split('/')[0], notifyIssue: opt('--notify-issue') || undefined,
      freeze: releaseFreeze(opt('--freeze') ?? process.env.RELEASE_FREEZE) });
    out(opt('--output'), r);
    if (r.queue && !r.frozen) {
      const list = a => a?.length ? a.map(n => `#${n}`).join(', ') : 'none';
      const line = `Merge train: enqueued ${list(r.enqueued)}; needs:rebase cleared ${list(r.cleared)}${r.requeued?.length ? `; re-enqueued ${list(r.requeued)}` : ''}${r.pr ? `; #${r.pr} conflicts with main` : ''}.`;
      console.error(`::notice::${line}`);
      if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, `${line}\n`);
    }
    if (r.frozen) {
      const line = `Merge train held: ${r.frozen_why}. Waiting: ${r.skipped.map(s => `#${s.pr}${s.held ? ` (${s.held})` : ''}`).join(', ') || 'none'}.`;
      console.error(`::notice::${line}`);
      if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY, `${line}\n`);
    }
    return 0;
  }
  if (mode === 'wait') {
    const r = await wait({ repo, sha: opt('--sha'), required: parseChecks(opt('--checks') ?? process.env.CHECKS), timeoutMin: Number(opt('--timeout-min') ?? 60) });
    out(opt('--output'), { result: r.result, failed: r.failed.join(', '), pending: [...r.pending, ...r.missing].join(', ') });
    return 0;
  }
  if (mode === 'merge' && opt('--queue') === 'true') {
    enqueue({ repo, pr: opt('--pr'), sha: opt('--sha') });
    console.log(`queued #${opt('--pr')} at ${opt('--sha')}`);
    return 0;
  }
  if (mode === 'merge') {
    const pr = gh(`repos/${repo}/pulls/${opt('--pr')}`);
    gh('-X', 'PUT', `repos/${repo}/pulls/${opt('--pr')}/merge`, '-f', 'merge_method=squash', '-f', `sha=${opt('--sha')}`, '-f', `commit_title=${pr.title} (#${pr.number})`);
    console.log(`merged #${pr.number} at ${opt('--sha')}`);
    return 0;
  }
  if (mode === 'eject') {
    eject({ repo, pr: opt('--pr'), label: opt('--label'), message: readFileSync(opt('--message-file'), 'utf8') });
    return 0;
  }
  if (mode === 'hold') {
    console.log(`#${opt('--pr')}: ${hold(queueState(repo, opt('--pr'))) ?? 'not queued, nothing to do'}`);
    return 0;
  }
  if (mode === 'dequeued') {
    console.log(reportDrop({ repo, pr: Number(opt('--pr')), reason: opt('--reason'), freeze: releaseFreeze(process.env.RELEASE_FREEZE) }));
    return 0;
  }
  console.error('usage: merge-train.mjs next | wait | merge | eject | hold | dequeued (see the header)');
  return 2;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) process.exitCode = await main(process.argv.slice(2));
