import { test } from 'node:test';
import assert from 'node:assert/strict';
import { awaitHead, blocker, conflicts, releaseFreeze, dropped, DROPPED, dropRunNote, failingGroupRun, groupRuns, reportDrop, staleAutoMerge, STALE_AUTO_MERGE_MS, enqueueArgs, fullScope, HEAD_WAIT_MS, holdAction, landingMode, mainCiState, maintainerApproved, MIXED_CAP, next, parseChecks, queued, queueRequired, summarizeChecks, wait, DEFAULT_CHECKS } from './merge-train.mjs';
import { JOBS } from './ci-scope.mjs';

const M = 'owner';

test('maintainer approval: latest decisive review, or the label added by the maintainer', () => {
  const r = (login, state) => ({ user: { login }, state });
  assert.equal(maintainerApproved({ reviews: [r(M, 'APPROVED')], maintainer: M }), true);
  assert.equal(maintainerApproved({ reviews: [r(M, 'APPROVED'), r(M, 'COMMENTED')], maintainer: M }), true);
  assert.equal(maintainerApproved({ reviews: [r(M, 'APPROVED'), r(M, 'CHANGES_REQUESTED')], maintainer: M }), false);
  assert.equal(maintainerApproved({ reviews: [r('someone', 'APPROVED')], maintainer: M }), false);
  const ev = actor => [{ event: 'labeled', label: { name: 'approved:maintainer' }, actor: { login: actor } }];
  assert.equal(maintainerApproved({ labels: ['approved:maintainer'], events: ev(M), maintainer: M }), true);
  assert.equal(maintainerApproved({ labels: ['approved:maintainer'], events: ev('someone'), maintainer: M }), false);
  assert.equal(maintainerApproved({ labels: [], events: ev(M), maintainer: M }), false);
});

test('blocker: T0-T2 go on green, T3-T4 wait for approval; drafts, needs:rebase and other bases wait', () => {
  const pr = (o = {}) => ({ state: 'open', draft: false, labels: [{ name: 'merge:ready' }], base: { ref: 'main' }, ...o });
  for (const t of ['T0', 'T1', 'T2']) assert.equal(blocker({ pr: pr(), tier: t, approved: false, defaultBranch: 'main' }), null);
  for (const t of ['T3', 'T4']) {
    assert.equal(blocker({ pr: pr(), tier: t, approved: false, defaultBranch: 'main' }), 'awaiting-approval');
    assert.equal(blocker({ pr: pr(), tier: t, approved: true, defaultBranch: 'main' }), null);
  }
  assert.equal(blocker({ pr: pr({ draft: true }), tier: 'T0', defaultBranch: 'main' }), 'draft');
  assert.equal(blocker({ pr: pr({ labels: [{ name: 'needs:rebase' }] }), tier: 'T0', defaultBranch: 'main' }), 'needs-rebase');
  assert.equal(blocker({ pr: pr({ base: { ref: 'release' } }), tier: 'T0', defaultBranch: 'main' }), 'not-default-branch');
});

test('summarizeChecks: latest run per name, statuses as fallback, missing counts as pending', () => {
  const run = (id, name, status, conclusion = null) => ({ id, name, status, conclusion });
  const required = ['ci-ok', 'proof-ok', 'legacy'];
  assert.equal(summarizeChecks({ runs: [run(1, 'ci-ok', 'completed', 'success')], required }).state, 'pending');
  const all = summarizeChecks({ runs: [run(1, 'ci-ok', 'completed', 'success'), run(2, 'proof-ok', 'completed', 'failure'), run(3, 'proof-ok', 'completed', 'success')], statuses: [{ context: 'legacy', state: 'success' }], required });
  assert.equal(all.state, 'pass');
  const fail = summarizeChecks({ runs: [run(1, 'ci-ok', 'completed', 'failure'), run(2, 'proof-ok', 'in_progress')], statuses: [{ context: 'legacy', state: 'success' }], required });
  assert.equal(fail.state, 'fail');
  assert.deepEqual(fail.failed, ['ci-ok (failure)']);
  assert.deepEqual(parseChecks(''), DEFAULT_CHECKS);
  assert.deepEqual(parseChecks('a, b c'), ['a', 'b', 'c']);
});

test('summarizeChecks: a cancelled or replaced workflow run leaves no failure behind (#909)', () => {
  // #674 at cb6a3e35: two ci runs a second apart; the older was cancelled and its always-run ci-ok failed, the newer
  // had not created ci-ok yet. The newer run decides; until it reports, ci-ok is pending.
  const wf = (id, suite, status, conclusion, o = {}) => ({ id, workflow_id: 7, check_suite_id: suite, status, conclusion, run_attempt: 1, run_started_at: '2026-11-04T22:25:47Z', ...o });
  const cr = (id, suite, status, conclusion, completed_at = null) => ({ id, name: 'ci-ok', status, conclusion, check_suite: { id: suite }, completed_at });
  const required = ['ci-ok'];
  const cancelledOld = wf(100, 10, 'completed', 'cancelled');
  const inFlight = wf(101, 11, 'in_progress', null);
  const staleFail = cr(1, 10, 'completed', 'failure', '2026-11-04T22:25:53Z');
  // A1: the cancelled run's failure is ignored; nothing newer yet, so pending.
  const a1 = summarizeChecks({ runs: [staleFail], workflowRuns: [cancelledOld], required });
  assert.deepEqual([a1.state, a1.pending, a1.failed], ['pending', ['ci-ok'], []]);
  // A2: a newer run of the same workflow replaces an older one even when the older was not cancelled.
  const doneOld = wf(100, 10, 'completed', 'failure');
  assert.equal(summarizeChecks({ runs: [staleFail], workflowRuns: [doneOld, inFlight], required }).state, 'pending');
  assert.equal(summarizeChecks({ runs: [staleFail, cr(2, 11, 'completed', 'success')], workflowRuns: [cancelledOld, { ...inFlight, status: 'completed', conclusion: 'success' }], required }).state, 'pass');
  // Another label's run (every job skipped, no ci-ok under that name) replaces nothing: a real result stands, either way.
  const otherLabel = wf(102, 12, 'completed', 'skipped');
  assert.equal(summarizeChecks({ runs: [cr(2, 11, 'completed', 'success')], workflowRuns: [{ ...inFlight, status: 'completed', conclusion: 'success' }, otherLabel], required }).state, 'pass');
  assert.equal(summarizeChecks({ runs: [cr(2, 11, 'completed', 'failure')], workflowRuns: [{ ...inFlight, status: 'completed', conclusion: 'failure' }, otherLabel], required }).state, 'fail');
  // ...and its own failure still fails (A5).
  const real = summarizeChecks({ runs: [staleFail, cr(2, 11, 'completed', 'failure')], workflowRuns: [cancelledOld, { ...inFlight, status: 'completed', conclusion: 'failure' }], required });
  assert.deepEqual([real.state, real.failed], ['fail', ['ci-ok (failure)']]);
  // A3: a re-run in progress: the earlier attempt's result predates the attempt and waits; one from this attempt counts.
  const rerunning = wf(100, 10, 'in_progress', null, { run_attempt: 2, run_started_at: '2026-11-04T23:00:00Z' });
  assert.equal(summarizeChecks({ runs: [staleFail], workflowRuns: [rerunning], required }).state, 'pending');
  assert.equal(summarizeChecks({ runs: [staleFail, cr(3, 10, 'completed', 'failure', '2026-11-04T23:05:00Z')], workflowRuns: [rerunning], required }).state, 'fail');
  // A4: a cancelled conclusion is pending, never a failure.
  assert.equal(summarizeChecks({ runs: [cr(4, 12, 'completed', 'cancelled')], workflowRuns: [wf(102, 12, 'completed', 'failure')], required }).state, 'pending');
  assert.equal(summarizeChecks({ runs: [{ id: 5, name: 'ci-ok', status: 'completed', conclusion: 'cancelled' }], required }).state, 'pending');
  // A5: a check from another app or an unknown suite is judged on its own; statuses are unchanged.
  assert.equal(summarizeChecks({ runs: [cr(6, 99, 'completed', 'failure')], workflowRuns: [cancelledOld], required }).state, 'fail');
  assert.equal(summarizeChecks({ runs: [], statuses: [{ context: 'ci-ok', state: 'failure' }], workflowRuns: [cancelledOld], required }).state, 'fail');
  // Other workflows are not replaced by this one's newer run.
  const gl = { id: 7, name: 'gitleaks', status: 'completed', conclusion: 'success', check_suite: { id: 20 } };
  assert.equal(summarizeChecks({ runs: [gl], workflowRuns: [wf(200, 20, 'completed', 'success', { workflow_id: 8 }), inFlight], required: ['gitleaks'] }).state, 'pass');
});

test('wait: a stale failure from a cancelled run does not eject; the replacing run decides (#909)', async () => {
  let polls = 0;
  const api = { ghAll: path => {
    if (path.includes('/actions/runs?head_sha=s')) return [{ workflow_runs: [
      { id: 100, workflow_id: 7, check_suite_id: 10, status: 'completed', conclusion: 'cancelled' },
      { id: 101, workflow_id: 7, check_suite_id: 11, status: polls < 4 ? 'in_progress' : 'completed', conclusion: polls < 4 ? null : 'success' },
    ] }];
    if (!path.includes('/check-runs')) return [];
    polls++;
    const runs = [{ id: 1, name: 'ci-ok', status: 'completed', conclusion: 'failure', check_suite: { id: 10 } }];
    if (polls >= 4) runs.push({ id: 2, name: 'ci-ok', status: 'completed', conclusion: 'success', check_suite: { id: 11 } });
    return [{ check_runs: runs }];
  } };
  const r = await wait({ repo: 'o/r', sha: 's', required: ['ci-ok'], api, sleep: async () => {}, pollSec: 0 });
  assert.equal(r.result, 'pass');
  assert.equal(polls, 4);
});

test('wait polls until the checks conclude, and times out', async () => {
  let calls = 0;
  const api = { ghAll: path => {
    if (!path.includes('/check-runs')) return [];
    calls++;
    return [{ check_runs: [{ id: 1, name: 'ci-ok', status: calls < 3 ? 'in_progress' : 'completed', conclusion: calls < 3 ? null : 'success' }] }];
  } };
  const r = await wait({ repo: 'o/r', sha: 's', required: ['ci-ok'], api, sleep: async () => {}, pollSec: 0 });
  assert.equal(r.result, 'pass');
  assert.equal(calls, 3);
  let t = 0;
  const stuck = await wait({ repo: 'o/r', sha: 's', required: ['ci-ok'], timeoutMin: 1, api: { ghAll: () => [] }, sleep: async () => {}, now: () => (t += 30_000) });
  assert.equal(stuck.result, 'timeout');
  assert.deepEqual(stuck.missing, ['ci-ok']);
});

test('wait: a failure must hold for two polls, so a re-run started by an approval is not missed', async () => {
  let calls = 0;
  const run = (id, status, conclusion) => [{ check_runs: [{ id, name: 'proof-ok', status, conclusion }] }];
  const rerun = { ghAll: path => !path.includes('/check-runs') ? [] : (++calls === 1 ? run(1, 'completed', 'failure') : calls === 2 ? run(2, 'queued', null) : run(2, 'completed', 'success')) };
  assert.equal((await wait({ repo: 'o/r', sha: 's', required: ['proof-ok'], api: rerun, sleep: async () => {}, pollSec: 0 })).result, 'pass');
  calls = 0;
  const failing = { ghAll: path => !path.includes('/check-runs') ? [] : (calls++, run(1, 'completed', 'failure')) };
  const r = await wait({ repo: 'o/r', sha: 's', required: ['proof-ok'], api: failing, sleep: async () => {}, pollSec: 0 });
  assert.equal(r.result, 'fail');
  assert.equal(calls, 2);
  assert.deepEqual(r.failed, ['proof-ok (failure)']);
});

test('next: oldest eligible PR first; an unapproved T3 is skipped with one comment', () => {
  const prs = {
    5: { number: 5, title: 'engine', labels: [{ name: 'merge:ready' }], head: { ref: 'agent/5-x', sha: 'a5', repo: { full_name: 'o/r' } }, base: { ref: 'main' } },
    9: { number: 9, title: 'docs', labels: [{ name: 'merge:ready' }], head: { ref: 'agent/9-y', sha: 'a9', repo: { full_name: 'o/r' } }, base: { ref: 'main' } },
    12: { number: 12, title: 'more', labels: [{ name: 'merge:ready' }], head: { ref: 'agent/12-z', sha: 'a12', repo: { full_name: 'o/r' } }, base: { ref: 'main' } },
  };
  const files = { 5: ['packages/engine-mars/src/nav.ts'], 9: ['docs/a.md'], 12: ['apps/web/src/x.ts'] };
  const comments = [];
  const api = {
    gh: path => path === 'repos/o/r' ? { default_branch: 'main' } : prs[Number(path.split('/').pop())],
    ghAll: path => {
      if (path.startsWith('repos/o/r/issues?')) return [12, 9, 5].map(number => ({ number, pull_request: {} })).concat([{ number: 3 }]);
      const n = Number(path.split('/')[4]);
      if (path.includes('/files')) return files[n].map(filename => ({ filename }));
      if (path.includes('/reviews')) return [];
      if (path.includes('/comments')) return [];
      return [];
    },
    comment: (repo, n, body) => comments.push({ n, body }),
  };
  const r = next({ repo: 'o/r', maintainer: M, api });
  assert.equal(r.pr, 9);
  assert.equal(r.tier, 'T0');
  assert.equal(r.same_repo, true);
  assert.equal(r.more, true);
  assert.deepEqual(r.skipped, [{ pr: 5, tier: 'T3', why: 'awaiting-approval' }]);
  assert.equal(comments.length, 1);
  assert.match(comments[0].body, /T3, so it waits/);
});

// A one-PR queue for next(): PR 20 is behind main (mergeable_state 'behind'), with every required check green on its
// head, unless the overrides say otherwise. `mainRuns` are ci.yml runs on main (push unless they say otherwise); the
// ids in `full` ran every qualify job.
const run = (id, conclusion, o = {}) => ({ id, status: 'completed', conclusion, event: 'push', ...o });
const ALL_JOBS = JOBS.map(j => ({ name: j.name, conclusion: 'success' }));
function train({ files, labels = [], approved = false, mainRuns = [run(2, 'success')], full = [2], pr = {}, notes = [], noticeFails = false, pendingPolls = 0 }) {
  const comments = [];
  let headReads = 0, clock = 0, pauses = 0; // head checks stay pending for the first `pendingPolls` reads
  const head = { ref: 'agent/20-x', sha: 'h20', repo: { full_name: 'o/r' } };
  const the = { number: 20, title: 't', labels: [{ name: 'merge:ready' }, ...labels.map(name => ({ name }))], head, base: { ref: 'main' }, mergeable: true, mergeable_state: 'behind', ...pr };
  const api = {
    gh: path => path === 'repos/o/r' ? { default_branch: 'main' } : path.includes('/actions/workflows/ci.yml/runs') ? { workflow_runs: mainRuns } : the,
    ghAll: path => {
      if (path.startsWith('repos/o/r/issues?')) return [{ number: 20, pull_request: {} }];
      if (path.includes('/files')) return files.map(filename => ({ filename }));
      if (path.includes('/reviews')) return approved ? [{ user: { login: M }, state: 'APPROVED' }] : [];
      if (path.includes('/check-runs')) {
        const pending = headReads++ < pendingPolls;
        return [{ check_runs: DEFAULT_CHECKS.map((name, id) => ({ id, name, status: pending && name === 'proof-ok' ? 'queued' : 'completed', conclusion: pending && name === 'proof-ok' ? null : 'success' })) }];
      }
      if (path.includes('/actions/runs/')) return [{ jobs: full.includes(Number(path.split('/')[5])) ? ALL_JOBS : [{ name: 'repo', conclusion: 'success' }, { name: 'ci-ok', conclusion: 'success' }] }];
      if (path.includes('/issues/755/comments')) { if (noticeFails) throw new Error('HTTP 403'); return notes.concat(comments.filter(c => c.n === '755').map(c => ({ body: c.body }))); }
      return [];
    },
    comment: (repo, n, body) => comments.push({ n: String(n), body }),
    pause: ms => { pauses++; clock += ms; },
    now: () => clock,
  };
  return { run: () => next({ repo: 'o/r', maintainer: M, notifyIssue: '755', api }), comments, pauses: () => pauses };
}
const GREEN = { mergeable: true, mergeableState: 'behind', headChecks: 'pass', mainCi: 'success' };

test('landing: a T1 behind main, mergeable and green on its head merges as is (non-strict)', () => {
  const { run: go, comments } = train({ files: ['apps/server/src/god/catalog.ts'] });
  const r = go();
  assert.equal(r.pr, 20);
  assert.equal(r.tier, 'T1');
  assert.equal(r.head_sha, 'h20');
  assert.equal(r.mode, 'nonstrict');
  assert.equal(comments.length, 0);
  for (const tier of ['T0', 'T1', 'T2']) assert.equal(landingMode({ ...GREEN, tier, files: ['docs/a.md'] }).mode, 'nonstrict');
});

test('landing: T3 stays strict (rebase and re-test), even approved and green', () => {
  const r = train({ files: ['docs/a.md'], labels: ['tier:T3'], approved: true }).run();
  assert.equal(r.pr, 20);
  assert.equal(r.tier, 'T3');
  assert.equal(r.mode, 'strict');
  assert.equal(r.mode_why, 'tier T3');
  assert.equal(landingMode({ ...GREEN, tier: 'T4', files: ['docs/a.md'] }).mode, 'strict');
});

test('landing: a T1 touching an engine-sensitive path stays strict', () => {
  const r = train({ files: ['docs/a.md', 'packages/world-compiler/src/compile.ts'] }).run();
  assert.equal(r.tier, 'T1');
  assert.equal(r.mode, 'strict');
  assert.equal(r.mode_why, 'engine-sensitive paths');
  assert.equal(train({ files: ['mars/src/sim.ts'] }).run().mode_why, 'engine-sensitive paths'); // T2 by path
  for (const f of ['mars/src/sim.ts', 'packages/engine-mars/src/nav.ts', 'packages/engine-contract/x.ts', 'packages/kernel/src/k.ts', 'packages/world-compiler/src/c.ts']) {
    assert.deepEqual(landingMode({ ...GREEN, tier: 'T1', files: ['docs/a.md', f] }), { mode: 'strict', why: 'engine-sensitive paths' }, f);
  }
  assert.equal(landingMode({ ...GREEN, tier: 'T1', files: ['docs/mars/a.md', 'packages/protocol/x.ts', 'apps/server/src/engines.md'] }).mode, 'nonstrict');
});

test('landing: the lockfile, conformance pins, walk and bundle baselines and workflows stay strict', () => {
  const cases = {
    'pnpm-lock.yaml': 'lockfile',
    'packages/conformance/conformance/0042.json': 'conformance pins',
    'v2/tools/walk-gate/baseline/eden-2026.json': 'walk or bundle baseline',
    'tools/test-harness/bundle-budget/baseline.json': 'walk or bundle baseline',
    '.github/workflows/merge-train.yml': 'workflows',
  };
  for (const [f, why] of Object.entries(cases)) {
    assert.deepEqual(landingMode({ ...GREEN, tier: 'T1', files: [f] }), { mode: 'strict', why }, f);
    assert.equal(train({ files: [f] }).run().mode_why, why, f);
  }
  for (const f of ['packages/lockfile.ts', 'v2/tools/walk-gate/walk.mjs', 'tools/test-harness/bundle-budget/budget.mjs', '.github/scripts/merge-train.mjs']) {
    assert.equal(landingMode({ ...GREEN, tier: 'T1', files: [f] }).mode, 'nonstrict', f);
  }
});

test('landing: conflicts, unknown mergeability and a head not yet green are strict', () => {
  const base = { ...GREEN, tier: 'T1', files: ['docs/a.md'] };
  assert.equal(landingMode({ ...base, mergeable: false, mergeableState: 'dirty' }).mode, 'strict');
  assert.equal(landingMode({ ...base, mergeable: null, mergeableState: 'unknown' }).mode, 'strict');
  assert.equal(landingMode({ ...base, headChecks: 'pending' }).mode, 'strict');
  assert.equal(landingMode({ ...base, headChecks: 'fail' }).mode, 'strict');
  assert.equal(train({ files: ['docs/a.md'], pr: { mergeable: false, mergeable_state: 'dirty' } }).run().mode, 'strict');
});

test('mainCiState: a later narrow green run does not clear a failure; a full-scope green or a green re-run does', () => {
  const full = new Set([5, 12]);
  const isFull = r => full.has(r.id);
  // The reviewer's case: 9 failed, 10 is a narrow (docs/tools-only) green push.
  assert.deepEqual(mainCiState([run(9, 'failure'), run(10, 'success')], isFull), { conclusion: 'failure', since: 9 });
  assert.deepEqual(mainCiState([run(5, 'success'), run(9, 'failure'), run(10, 'success'), run(11, 'failure')], isFull), { conclusion: 'failure', since: 9 });
  assert.deepEqual(mainCiState([run(9, 'failure'), run(10, 'success'), run(12, 'success')], isFull), { conclusion: 'success', since: null });
  assert.deepEqual(mainCiState([run(5, 'success'), run(9, 'success', { run_attempt: 2 }), run(10, 'success')], isFull), { conclusion: 'success', since: null }); // 9 re-run green
  assert.deepEqual(mainCiState([run(5, 'success'), run(9, 'failure'), run(10, 'cancelled')], isFull), { conclusion: 'failure', since: 9 });
  // The window holds no green full-scope run: an older failure may be hidden behind narrow greens, so not green.
  assert.deepEqual(mainCiState([run(8, 'success'), run(10, 'success')], isFull), { conclusion: 'unproven', since: 'unproven' });
  assert.deepEqual(mainCiState([run(5, 'success'), run(8, 'success'), run(10, 'success')], isFull), { conclusion: 'success', since: null });
  assert.deepEqual(mainCiState([], isFull), { conclusion: 'unproven', since: 'unproven' });
  assert.equal(fullScope(run(3, 'success', { event: 'workflow_dispatch' }), []), true);
  assert.equal(fullScope(run(3, 'success', { event: 'schedule' }), []), true, 'the daily run is full scope');
  assert.equal(fullScope(run(3, 'success'), ALL_JOBS), true);
  assert.equal(fullScope(run(3, 'success'), ALL_JOBS.slice(1)), false);
  assert.equal(fullScope(run(3, 'success'), ALL_JOBS.map((j, i) => i ? j : { ...j, conclusion: 'skipped' })), false);
  // Through next(): the narrow green push after a failure keeps the train strict.
  const r = train({ files: ['docs/a.md'], mainRuns: [run(10, 'success'), run(9, 'failure'), run(5, 'success')], full: [5] }).run();
  assert.equal(r.mode, 'strict');
  assert.match(r.mode_why, /main CI failure/);
  // Window exhausted: only narrow greens (the failure, if any, is older than the window) keeps the train strict.
  const narrow = train({ files: ['docs/a.md'], mainRuns: [run(11, 'success'), run(10, 'success')], full: [] });
  const n = narrow.run();
  assert.equal(n.mode, 'strict');
  assert.equal(n.mode_why, 'main CI unproven');
  assert.equal(narrow.comments.length, 1);
  assert.match(narrow.comments[0].body, /is unproven/);
  // 18 Nov: pushes run light, so the daily run is what proves main; a red light push after it still counts.
  assert.equal(train({ files: ['docs/a.md'], mainRuns: [run(11, 'success'), run(10, 'success', { event: 'schedule' }), run(9, 'failure')], full: [] }).run().mode, 'nonstrict');
  assert.equal(train({ files: ['docs/a.md'], mainRuns: [run(11, 'failure'), run(10, 'success', { event: 'schedule' })], full: [] }).run().mode, 'strict');
  // A manual run after the failure is full scope and clears it.
  assert.equal(train({ files: ['docs/a.md'], mainRuns: [run(11, 'success', { event: 'workflow_dispatch' }), run(10, 'success'), run(9, 'failure')], full: [] }).run().mode, 'nonstrict');
});

test('landing: a red main CI falls back to strict for everything and comments once on the coordination issue', () => {
  const red = [run(9, 'failure'), run(8, 'cancelled'), run(5, 'success')];
  const t = train({ files: ['docs/a.md'], mainRuns: red, full: [5] });
  const first = t.run();
  assert.equal(first.mode, 'strict');
  assert.match(first.mode_why, /main CI failure/);
  assert.equal(t.comments.length, 1);
  assert.equal(t.comments[0].n, '755');
  assert.match(t.comments[0].body, /stopped non-strict merges/);
  t.run(); // the same red streak (same first failed run): no second comment
  assert.equal(t.comments.length, 1);
  // More failures in the same streak still post nothing.
  const more = train({ files: ['docs/a.md'], mainRuns: [run(10, 'failure'), ...red], full: [5], notes: [{ body: t.comments[0].body }] });
  more.run();
  assert.equal(more.comments.length, 0);
  // A new red streak after a full green gets its own notice.
  const later = train({ files: ['docs/a.md'], mainRuns: [run(12, 'failure'), run(11, 'success')], full: [11], notes: [{ body: t.comments[0].body }] });
  later.run();
  assert.equal(later.comments.length, 1);
  // Green again: non-strict resumes, nothing posted.
  const green = train({ files: ['docs/a.md'], notes: [{ body: t.comments[0].body }] });
  assert.equal(green.run().mode, 'nonstrict');
  assert.equal(green.comments.length, 0);
});

test('landing: a failing notice does not stall the train', () => {
  const t = train({ files: ['docs/a.md'], mainRuns: [run(9, 'failure')], full: [], noticeFails: true });
  const errors = [];
  const orig = console.error;
  console.error = m => errors.push(m);
  try {
    const r = t.run();
    assert.equal(r.pr, 20);
    assert.equal(r.mode, 'strict');
  } finally { console.error = orig; }
  assert.equal(t.comments.length, 0);
  assert.match(errors.join('\n'), /could not post the main-CI notice on #755/);
});

test('landing: pending head checks (merge:ready re-runs proof-ok) wait, not strict; a timeout is strict as before', () => {
  const base = { ...GREEN, tier: 'T1', files: ['docs/a.md'], headChecks: 'pending' };
  assert.equal(awaitHead(base), true);
  assert.equal(awaitHead({ ...base, mergeable: null, mergeableState: 'unknown' }), true); // GitHub decides later
  assert.equal(awaitHead({ ...base, headChecks: 'fail' }), false);
  assert.equal(awaitHead({ ...base, headChecks: 'pass' }), false);
  assert.equal(awaitHead({ ...base, mainCi: 'failure' }), false);
  assert.equal(awaitHead({ ...base, tier: 'T3' }), false);
  assert.equal(awaitHead({ ...base, files: ['.github/workflows/ci.yml'] }), false);
  assert.equal(awaitHead({ ...base, mergeable: false, mergeableState: 'dirty' }), false);

  const later = train({ files: ['docs/a.md'], pendingPolls: 3 });
  const r = later.run();
  assert.equal(r.mode, 'nonstrict');
  assert.equal(later.pauses(), 3);

  const stuck = train({ files: ['docs/a.md'], pendingPolls: Infinity });
  const s = stuck.run();
  assert.equal(s.mode, 'strict');
  assert.equal(s.mode_why, 'head checks pending');
  assert.equal(stuck.pauses(), HEAD_WAIT_MS / 20_000);

  const strictAnyway = train({ files: ['docs/a.md'], pendingPolls: Infinity, mainRuns: [run(9, 'failure')], full: [] });
  assert.equal(strictAnyway.run().mode, 'strict');
  assert.equal(strictAnyway.pauses(), 0); // main red: strict regardless, no wait
});

// A queue-mode next(): `prs` maps number -> overrides; `state` maps number -> the PR's queue state; `filesFor` maps
// number -> that PR's files, or 'unreadable' for a files read that fails.
function queueTrain({ prs, state = {}, rules = [{ type: 'pull_request' }, { type: 'merge_queue' }], files = ['docs/a.md'], filesFor = {}, approved = [], freeze = null, refuse = [] }) {
  const pr = n => ({ number: n, title: 't', labels: [{ name: 'merge:ready' }], head: { ref: `agent/${n}-x`, sha: `h${n}`, repo: { full_name: 'o/r' } }, base: { ref: 'main' }, mergeable: true, mergeable_state: 'clean', ...prs[n] });
  const reads = { pr: {}, checks: 0, comments: [], held: [], enqueued: [], unlabeled: [], ejected: [] };
  const api = {
    gh: path => {
      if (path === 'repos/o/r') return { default_branch: 'main' };
      const n = Number(path.split('/').pop());
      reads.pr[n] = (reads.pr[n] ?? 0) + 1;
      return reads.pr[n] > 1 && prs[n].later ? { ...pr(n), ...prs[n].later } : pr(n);
    },
    ghAll: path => {
      if (path.startsWith('repos/o/r/rules/branches/main')) return rules;
      if (path.startsWith('repos/o/r/issues?')) return Object.keys(prs).map(number => ({ number: Number(number), pull_request: {} }));
      if (path.includes('/check-runs') || path.includes('/actions/')) { reads.checks++; return []; }
      if (path.includes('/files')) {
        const own = filesFor[Number(path.split('/')[4])] ?? files;
        if (own === 'unreadable') throw new Error('HTTP 502');
        return own.map(filename => ({ filename }));
      }
      if (path.includes('/reviews')) return approved.includes(Number(path.split('/')[4])) ? [{ user: { login: M }, state: 'APPROVED' }] : [];
      return [];
    },
    comment: (repo, n, body) => reads.comments.push({ n, body }),
    queueState: (repo, n) => ({ number: n, ...state[n] }),
    hold: s => { const a = holdAction(s); if (a) reads.held.push(s.number); return a?.[0] ?? null; },
    // Enqueued: auto-merge on at that head, so a later pass sees it queued.
    enqueue: ({ pr: n, sha }) => { if (refuse.includes(n)) throw Object.assign(new Error('gh failed'), { stderr: 'GraphQL: Pull request is not mergeable' }); reads.enqueued.push([n, sha]); state[n] = { ...state[n], autoMergeRequest: { enabledAt: 'now' } }; },
    unlabel: (repo, n, label) => { reads.unlabeled.push([n, label]); prs[n] = { ...prs[n], labels: (prs[n].labels ?? []).filter(l => l.name !== label) }; },
    eject: e => { reads.ejected.push(e); delete prs[e.pr]; },
    pause: () => {},
  };
  return { run: () => next({ repo: 'o/r', maintainer: M, notifyIssue: '755', freeze, api }), reads, api };
}

test('queue: the rule is read from the branch rules; without it the train picks as before', () => {
  assert.equal(queueRequired([{ type: 'pull_request' }, { type: 'merge_queue' }]), true);
  assert.equal(queueRequired([{ type: 'pull_request' }]), false);
  const r = train({ files: ['apps/web/src/x.ts'] }).run();
  assert.equal(r.queue, false);
  assert.equal(r.mode, 'nonstrict');
});

test('queue: a mergeable PR goes to the queue at once, without waiting on its checks or on main', () => {
  const t = queueTrain({ prs: { 20: {} } });
  const r = t.run();
  assert.deepEqual([r.pr, r.enqueued, r.queue], ['', [20], true]);
  assert.deepEqual(t.reads.enqueued, [[20, 'h20']], 'at exactly its head');
  assert.equal(t.reads.checks, 0);
});

// #7400: the train put one PR in per run and rebased and re-tested any it judged conflicting, serially, for up to an hour.
test('queue: several ready PRs go into the queue in one pass, behind main or not, with no rebase and no re-test', () => {
  const prs = { 20: {}, 21: { mergeable_state: 'behind' }, 22: { mergeable_state: 'behind' }, 23: { mergeable: null }, 24: {} };
  const t = queueTrain({ prs });
  const r = t.run();
  assert.deepEqual([r.pr, r.more, r.enqueued], ['', false, [20, 21, 22, 23, 24]]);
  assert.equal(t.reads.checks, 0, 'no head is waited on');
  assert.deepEqual([t.reads.ejected, t.reads.unlabeled, t.reads.comments], [[], [], []]);
  // The next pass finds them all queued and enqueues nothing twice.
  const again = t.run();
  assert.deepEqual([again.pr, again.enqueued, again.skipped.map(s => s.why)], ['', [], Array(5).fill('queued')]);
  assert.equal(t.reads.enqueued.length, 5);
});

test('queue: a PR behind main with no conflict lands without anyone touching it: a stale needs:rebase comes off', () => {
  assert.equal(conflicts({ mergeable: true, mergeable_state: 'behind' }), false, 'behind is not a conflict');
  assert.equal(conflicts({ mergeable: false, mergeable_state: 'dirty' }), true);
  const ready = [{ name: 'merge:ready' }], stale = [...ready, { name: 'needs:rebase' }];
  const prs = {
    20: { labels: stale, mergeable_state: 'behind' }, // rebased by hand, label left on (7189 on 9 Dec)
    21: { labels: stale, mergeable: false, mergeable_state: 'dirty' }, // still conflicts: keeps the label, waits
    22: { labels: stale, mergeable: null }, // GitHub cannot say yet: keeps the label, waits
    23: { mergeable_state: 'behind' },
  };
  const t = queueTrain({ prs });
  const r = t.run();
  assert.deepEqual([r.enqueued, r.cleared], [[20, 23], [20]]);
  assert.deepEqual(t.reads.unlabeled, [[20, 'needs:rebase']]);
  assert.deepEqual(r.skipped.map(s => [s.pr, s.why]), [[21, 'needs-rebase'], [22, 'needs-rebase']]);
  assert.deepEqual(t.reads.ejected, [], 'nobody is sent back for being behind');
});

test('queue: a real conflict goes back to its author; the PRs before it are queued, the ones after it on the next pass', () => {
  const t = queueTrain({ prs: { 20: {}, 21: { mergeable: false, mergeable_state: 'dirty' }, 22: { mergeable_state: 'behind' } } });
  const r = t.run();
  assert.deepEqual([r.pr, r.mode, r.more, r.enqueued], [21, 'conflict', true, [20]]);
  assert.equal(t.reads.checks, 0);
  // The workflow names its files and ejects it with needs:rebase; the train's next pass takes the rest.
  t.api.eject({ pr: 21, label: 'needs:rebase' });
  const after = t.run();
  assert.deepEqual([after.pr, after.enqueued], ['', [22]]);
});

test('queue: a PR GitHub will not enqueue leaves the train with the reason; the others still go in', () => {
  const t = queueTrain({ prs: { 20: {}, 21: {}, 22: {} }, refuse: [21] });
  const r = t.run();
  assert.deepEqual([r.enqueued, r.skipped.map(s => [s.pr, s.why])], [[20, 22], [[21, 'enqueue-refused']]]);
  assert.equal(t.reads.ejected.length, 1);
  assert.equal(t.reads.ejected[0].pr, 21);
  assert.equal(t.reads.ejected[0].label, undefined, 'not needs:rebase: it is no conflict');
  assert.match(t.reads.ejected[0].message, /not mergeable/);
});

test('queue: enqueueing is auto-merge at exactly the head, never a direct merge', () => {
  const args = enqueueArgs({ repo: 'o/r', pr: 20, sha: 'h20' });
  assert.deepEqual(args.slice(0, 3), ['pr', 'merge', '20']);
  assert.ok(args.includes('--auto'));
  assert.equal(args[args.indexOf('--match-head-commit') + 1], 'h20');
  assert.ok(!args.includes('--admin'));
});

test('queue: a queued PR is skipped, so the self-dispatch ends', () => {
  const state = { 20: { isInMergeQueue: true }, 21: { autoMergeRequest: { enabledAt: 'x' } } };
  const r = queueTrain({ prs: { 20: {}, 21: {} }, state }).run();
  assert.equal(r.pr, '');
  assert.equal(r.more, false);
  assert.deepEqual(r.skipped.map(s => [s.pr, s.why]), [[20, 'queued'], [21, 'queued']]);
  assert.deepEqual(r.enqueued, []);
  assert.deepEqual(queueTrain({ prs: { 20: {}, 21: {} }, state: { 20: state[20] } }).run().enqueued, [21]);
});

// 18 Nov: merge groups run no heavy leg, so the cap is 8. PRs 20.. are numbered in pick order.
const ids = (n, from = 20) => Array.from({ length: n }, (_, i) => from + i);
const inQueue = list => Object.fromEntries(list.map((n, i) => [n, i % 2 ? { autoMergeRequest: { enabledAt: 'x' } } : { isInMergeQueue: true }]));
const prsOf = list => Object.fromEntries(list.map(n => [n, {}]));

test('queue: mixed cap: with 8 mixed PRs queued, a 9th mixed PR waits and a low-risk one is enqueued', () => {
  assert.equal(MIXED_CAP, 8);
  const mixed = ['apps/server/src/x.ts'], low = ['tools/entry/a.mjs', 'changes/a.md'];
  // 20-27 are mixed and queued, 28 is low-risk and queued (it does not count), 29 is mixed, 30 low-risk.
  const state = inQueue(ids(9));
  const t = queueTrain({ prs: prsOf(ids(11)), state, files: mixed, filesFor: { 28: low, 30: low } });
  const r = t.run();
  assert.deepEqual([r.pr, r.enqueued], ['', [30]]);
  assert.deepEqual(r.skipped.at(-1), { pr: 29, tier: r.skipped.at(-1).tier, why: 'mixed-cap', mixed_queued: 8 });
  assert.deepEqual([t.reads.held, t.reads.comments], [[], []], 'held back: not taken out of anything, not ejected, no comment');
  // The waiting PR keeps merge:ready and goes on a later pass, once one of the eight has left the queue.
  const after = queueTrain({ prs: prsOf([...ids(7, 21), 29]), state, files: mixed }).run();
  assert.deepEqual(after.enqueued, [29]);
});

test('queue: mixed cap: with 7 mixed PRs queued, an 8th mixed PR is enqueued, and a 9th in the same pass waits', () => {
  const r = queueTrain({ prs: prsOf(ids(8)), state: inQueue(ids(7)), files: ['apps/web/src/x.ts'] }).run();
  assert.deepEqual(r.enqueued, [27]);
  const two = queueTrain({ prs: prsOf(ids(9)), state: inQueue(ids(7)), files: ['apps/web/src/x.ts'] }).run();
  assert.deepEqual([two.enqueued, two.skipped.at(-1).why], [[27], 'mixed-cap']);
  const none = queueTrain({ prs: prsOf(ids(10, 40)), files: ['apps/web/src/x.ts'] }).run();
  assert.deepEqual([none.enqueued, none.skipped.map(s => s.why)], [ids(8, 40), ['mixed-cap', 'mixed-cap']], 'counted as they go in');
});

test('queue: mixed cap: a PR whose file list cannot be read counts as not low-risk', () => {
  const state = Object.fromEntries(ids(8).map(n => [n, { isInMergeQueue: true }]));
  // 20-26 are mixed; 27 is queued but its files cannot be read, so it is the eighth mixed one and 28 waits.
  const t = queueTrain({ prs: prsOf(ids(9)), state, files: ['apps/server/src/x.ts'], filesFor: { 27: 'unreadable' } });
  const r = t.run();
  assert.equal(r.pr, '');
  assert.deepEqual(r.skipped.map(s => [s.pr, s.why]), [...ids(7).map(n => [n, 'queued']), [27, 'files-unreadable'], [28, 'mixed-cap']]);
  // With 27 readable and low-risk, only seven mixed PRs are queued and 28 goes.
  assert.deepEqual(queueTrain({ prs: prsOf(ids(9)), state, files: ['apps/server/src/x.ts'], filesFor: { 27: ['docs/a.md'] } }).run().enqueued, [28]);
  // A candidate whose own files cannot be read waits too: not picked, not ejected.
  const own = queueTrain({ prs: { 20: {} }, filesFor: { 20: 'unreadable' } }).run();
  assert.deepEqual([own.pr, own.skipped], ['', [{ pr: 20, why: 'files-unreadable' }]]);
});

test('queue: a PR with auto-merge on and a failed required check is reported, once, not skipped silently', () => {
  const failing = path => path.startsWith('repos/o/r/issues/755/comments') ? t.reads.comments : path.includes('/check-runs') ? [{ check_runs: DEFAULT_CHECKS.map((name, id) => ({ id, name, status: 'completed', conclusion: name === 'proof-ok' ? 'failure' : 'success' })) }] : null;
  const t = queueTrain({ prs: { 20: {}, 21: {} }, state: { 20: { autoMergeRequest: { enabledAt: 'x' } }, 21: { isInMergeQueue: true } } });
  const ghAll = t.api.ghAll; t.api.ghAll = path => failing(path) ?? ghAll(path);
  const r = t.run();
  assert.deepEqual(r.skipped.map(s => [s.pr, s.why, s.failed]), [[20, 'queued', ['proof-ok (failure)']], [21, 'queued', undefined]]);
  assert.equal(t.reads.comments.length, 1);
  assert.match(t.reads.comments[0].body, /#20 has auto-merge on.*proof-ok/);
  t.run(); // the notice is not repeated for the same head
  assert.equal(t.reads.comments.length, 1);
});

test('queue: a conflict is handed to the workflow, never rebased; unknown mergeability is asked again', () => {
  const t = queueTrain({ prs: { 20: { mergeable: false, mergeable_state: 'dirty' } } });
  const out = t.run();
  assert.deepEqual([out.pr, out.mode, out.queue, out.enqueued], [20, 'conflict', true, []]);
  assert.deepEqual(t.reads.enqueued, []);
  const late = queueTrain({ prs: { 20: { mergeable: null, later: { mergeable: false, mergeable_state: 'dirty' } } } }).run();
  assert.equal(late.mode, 'conflict');
  assert.deepEqual(queueTrain({ prs: { 20: { mergeable: null } } }).run().enqueued, [20]);
});

test('queue: an unapproved T3 is not enqueued; an approved one is', () => {
  const files = ['packages/engine-mars/src/nav.ts'];
  const waiting = queueTrain({ prs: { 20: {} }, files });
  const r = waiting.run();
  assert.equal(r.pr, '');
  assert.deepEqual(r.skipped, [{ pr: 20, tier: 'T3', why: 'awaiting-approval' }]);
  assert.equal(waiting.reads.comments.length, 1);
  assert.deepEqual(waiting.reads.enqueued, []);
  assert.deepEqual(queueTrain({ prs: { 20: {} }, files, approved: [20] }).run().enqueued, [20]);
});

test('queue: hold undoes what is there; a drop ejects only a PR still labelled and neither merged nor back in', () => {
  assert.deepEqual(holdAction({ isInMergeQueue: true, autoMergeRequest: { enabledAt: 'x' } }), ['dequeuePullRequest', 'id']);
  assert.deepEqual(holdAction({ autoMergeRequest: { enabledAt: 'x' } }), ['disablePullRequestAutoMerge', 'pullRequestId']);
  assert.equal(holdAction({}), null);
  assert.equal(queued({}), false);
  const labels = { nodes: [{ name: 'merge:ready' }] };
  assert.equal(dropped({ labels }), true);
  assert.equal(dropped({ labels, merged: true }), false);
  assert.equal(dropped({ labels, isInMergeQueue: true }), false);
  assert.equal(dropped({ labels: { nodes: [] } }), false);
});

test('workflow: every required check reports on merge_group, and queue entries never share a cancelling group', async () => {
  const { readFileSync } = await import('node:fs');
  const read = f => readFileSync(new URL(`../workflows/${f}`, import.meta.url), 'utf8');
  for (const f of ['ci.yml', 'security.yml', 'changelog-check.yml', 'proof-check.yml']) assert.match(read(f), /^ {2}merge_group:$/m, f);
  const proof = read('proof-check.yml');
  assert.match(proof, /group: proof-check-\$\{\{ github\.event\.pull_request\.number \|\| github\.ref \}\}/);
  assert.match(proof, /cancel-in-progress: \$\{\{ github\.event_name != 'merge_group' \}\}/);
  // F1: proof-ok and fragment report on every event and never fail
  for (const f of ['proof-check.yml', 'changelog-check.yml']) assert.doesNotMatch(read(f), /exit 1\s*$|^\s+if: .*draft/m, f);
});

test('workflow: only a label being added starts the train or the kick; removing one does not', async () => {
  const { readFileSync } = await import('node:fs');
  const yml = readFileSync(new URL('../workflows/merge-train.yml', import.meta.url), 'utf8');
  for (const label of ['merge:ready', 'approved:maintainer']) {
    assert.match(yml, new RegExp(`github\\.event\\.action == 'labeled' && github\\.event\\.label\\.name == '${label}'`));
  }
});

test('workflow: no pull_request_target (#1597); PR events only relay to main\'s copy, with no checkout or secret', async () => {
  const { readFileSync, readdirSync } = await import('node:fs');
  const dir = new URL('../workflows/', import.meta.url);
  for (const f of readdirSync(dir)) assert.doesNotMatch(readFileSync(new URL(f, dir), 'utf8'), /^\s*pull_request_target:/m, f);
  const yml = readFileSync(new URL('merge-train.yml', dir), 'utf8');
  const job = name => yml.slice(yml.indexOf(`\n  ${name}:\n`), yml.indexOf('\n\n  ', yml.indexOf(`\n  ${name}:\n`) + 1));
  for (const name of ['kick', 'relay-exit']) {
    assert.doesNotMatch(job(name), /checkout|secrets\./, `${name} holds no secret and runs no code`);
    assert.match(job(name), /gh workflow run merge-train\.yml --repo "\$REPO" --ref "\$DEFAULT_BRANCH"/);
  }
  assert.match(job('train'), /if: github\.event_name == 'workflow_dispatch' && inputs\.exit == ''/);
  assert.match(job('queue-exit'), /if: github\.event_name == 'workflow_dispatch' && inputs\.exit != ''/);
  assert.match(job('queue-exit'), /\^\[1-9\]\[0-9\]\*\$/, 'the relayed PR number is checked');
});

test('workflow: every gh workflow run dispatch uses github.token, not the PAT (Next PR chain)', async () => {
  const { readFileSync } = await import('node:fs');
  const yml = readFileSync(new URL('../workflows/merge-train.yml', import.meta.url), 'utf8');
  const lines = yml.split('\n');
  const idx = lines.map((l, i) => (l.includes('gh workflow run') ? i : -1)).filter(i => i >= 0);
  assert.ok(idx.length >= 3);
  for (const i of idx) {
    const near = lines.slice(Math.max(0, i - 8), i).join('\n');
    assert.match(near, /GH_TOKEN: \$\{\{ github\.token \}\}/, `dispatch at line ${i + 1} must set GH_TOKEN to github.token`);
  }
});

test('release freeze (#1838): the variable is the pinned sha with an optional note; blank is no freeze', () => {
  assert.equal(releaseFreeze(undefined), null);
  assert.equal(releaseFreeze('  '), null);
  assert.deepEqual(releaseFreeze('abc123'), { sha: 'abc123', note: '' });
  assert.deepEqual(releaseFreeze(' abc123  0.128 pin \n'), { sha: 'abc123', note: '0.128 pin' });
});

test('release freeze (#1838): merge:ready during a freeze is not enqueued, and is enqueued after it ends', () => {
  const freeze = releaseFreeze('abc123 0.128');
  // Queue mode: nothing picked, the ready PR keeps its label and is not enqueued, nothing is read past the list.
  const frozen = queueTrain({ prs: { 20: {} }, freeze });
  const r = frozen.run();
  assert.equal(r.pr, '');
  assert.equal(r.more, false);
  assert.equal(r.frozen, 'abc123');
  assert.match(r.frozen_why, /release freeze at abc123 \(0\.128\)/);
  assert.deepEqual(r.skipped, [{ pr: 20, why: 'release-freeze' }]);
  assert.deepEqual([frozen.reads.pr, frozen.reads.checks, frozen.reads.comments, frozen.reads.enqueued], [{}, 0, [], []]);
  // A PR enqueued before the pin (in the queue, or waiting through auto-merge) is taken back out.
  const state = { 20: { id: 'P20', isInMergeQueue: true }, 21: { id: 'P21', autoMergeRequest: { enabledAt: 'x' } } };
  const before = queueTrain({ prs: { 20: {}, 21: {}, 22: {} }, state, freeze });
  assert.deepEqual(before.run().skipped, [
    { pr: 20, why: 'release-freeze', held: 'dequeuePullRequest' },
    { pr: 21, why: 'release-freeze', held: 'disablePullRequestAutoMerge' },
    { pr: 22, why: 'release-freeze' },
  ]);
  assert.deepEqual(before.reads.held, [20, 21]);
  // Without the merge queue rule nothing is held either, and nothing merges.
  const legacy = queueTrain({ prs: { 20: {} }, rules: [{ type: 'pull_request' }], freeze });
  assert.deepEqual([legacy.run().pr, legacy.reads.held], ['', []]);
  // The freeze ends: the same PR is picked and goes to the queue.
  const after = queueTrain({ prs: { 20: {} } }).run();
  assert.deepEqual([after.enqueued, after.frozen], [[20], undefined]);
});

test('a pinned-sha release (release.yml -f sha) sets no freeze: the train keeps the queue and keeps enqueueing while it runs', () => {
  // the release reads only its pinned commit, so what is queued stays queued and the next ready PR goes in
  const state = { 20: { id: 'P20', isInMergeQueue: true }, 21: { id: 'P21', autoMergeRequest: { enabledAt: 'x' } } };
  const during = queueTrain({ prs: { 20: {}, 21: {}, 22: {} }, state, freeze: releaseFreeze('') });
  const r = during.run();
  assert.deepEqual([r.enqueued, r.frozen], [[22], undefined]);
  assert.deepEqual(during.reads.held, [], 'nothing is dequeued or has its auto-merge disabled');
});

// #3737: auto-merge on, checks green, yet GitHub never put it in the queue; the train skipped it as queued for 6 hours.
test('queue: auto-merge on with green checks but not in the queue after 10 minutes is re-enqueued, and logged', () => {
  const T = Date.parse('2026-11-21T08:00:00Z'), ago = min => new Date(T - min * 60_000).toISOString();
  assert.equal(STALE_AUTO_MERGE_MS, 10 * 60_000);
  assert.equal(staleAutoMerge({ autoMergeRequest: { enabledAt: ago(11) } }, 'pass', T), true);
  assert.equal(staleAutoMerge({ autoMergeRequest: { enabledAt: ago(9) } }, 'pass', T), false, 'GitHub gets 10 minutes');
  assert.equal(staleAutoMerge({ autoMergeRequest: { enabledAt: ago(60) } }, 'pending', T), false, 'auto-merge waiting on checks is not stale');
  assert.equal(staleAutoMerge({ autoMergeRequest: { enabledAt: ago(60) } }, 'fail', T), false, 'a failed check is reported, not re-enqueued');
  assert.equal(staleAutoMerge({ isInMergeQueue: true, autoMergeRequest: { enabledAt: ago(60) } }, 'pass', T), false);
  assert.equal(staleAutoMerge({}, 'pass', T), false);
  const green = path => path.includes('/check-runs') ? [{ check_runs: DEFAULT_CHECKS.map((name, id) => ({ id, name, status: 'completed', conclusion: 'success' })) }] : null;
  const pass = min => {
    const t = queueTrain({ prs: { 20: {} }, state: { 20: { id: 'P20', autoMergeRequest: { enabledAt: ago(min) } } } });
    const ghAll = t.api.ghAll; t.api.ghAll = path => green(path) ?? ghAll(path);
    t.api.now = () => T;
    return { r: t.run(), reads: t.reads };
  };
  const stale = pass(11);
  assert.deepEqual([stale.r.enqueued, stale.r.requeued], [[20], [20]], 'enqueued again in the same pass');
  assert.deepEqual(stale.reads.held, [20], 'its auto-merge is disabled first');
  const fresh = pass(5);
  assert.deepEqual([fresh.r.pr, fresh.r.skipped.map(s => s.why), fresh.reads.held], ['', ['queued'], []]);
});

// #3657 left the queue on a failed merge group and nobody noticed for 2.5 hours (and the drop comment came twice).
test('queue: a drop ejects with queue:dropped and one comment linking the failed merge-group run', () => {
  const runs = [
    { id: 1, head_branch: 'gh-readonly-queue/main/pr-3657-aaa', conclusion: 'failure', created_at: '2026-11-21T06:20:00Z', html_url: 'https://github.com/o/r/actions/runs/1' },
    { id: 2, head_branch: 'gh-readonly-queue/main/pr-3657-bbb', conclusion: 'failure', created_at: '2026-11-21T06:30:00Z', html_url: 'https://github.com/o/r/actions/runs/2' },
    { id: 3, head_branch: 'gh-readonly-queue/main/pr-3657-bbb', conclusion: 'cancelled', created_at: '2026-11-21T06:40:00Z', html_url: 'u3' },
    { id: 4, head_branch: 'gh-readonly-queue/main/pr-36570-ccc', conclusion: 'failure', created_at: '2026-11-21T06:50:00Z', html_url: 'u4' },
  ];
  assert.equal(failingGroupRun(runs, 3657, 'main').id, 2, 'newest failed run of this PR, not a cancelled one or #36570');
  assert.equal(failingGroupRun(runs, 3658, 'main'), null);
  const drop = (state, { comments = [], freeze = null, runsRead = () => ({ workflow_runs: runs }) } = {}) => {
    const did = { held: 0, ejects: [] };
    const api = {
      queueState: () => ({ id: 'P', headRefOid: 'h1', baseRefName: 'main', labels: { nodes: [{ name: 'merge:ready' }] }, ...state }),
      hold: () => { did.held++; },
      gh: runsRead,
      ghAll: () => comments,
      eject: e => { did.ejects.push(e); if (e.message) comments.push({ body: e.message }); },
    };
    return { line: reportDrop({ repo: 'o/r', pr: 3657, reason: 'CI_FAILURE', freeze, api }), did, comments };
  };
  const first = drop({});
  assert.equal(first.did.held, 1);
  assert.equal(first.did.ejects.length, 1);
  assert.equal(first.did.ejects[0].label, DROPPED);
  assert.equal(DROPPED, 'queue:dropped');
  assert.match(first.did.ejects[0].message, /CI_FAILURE/);
  assert.match(first.did.ejects[0].message, /https:\/\/github\.com\/o\/r\/actions\/runs\/2/);
  // The same drop relayed again: label applied again (idempotent), no second comment.
  const again = drop({}, { comments: first.comments });
  assert.equal(again.did.ejects[0].message, null);
  assert.equal(again.comments.length, 1);
  // Runs unreadable: the comment still goes, says so and points at the Actions tab.
  const blind = drop({}, { runsRead: () => { throw new Error('HTTP 403'); } });
  assert.match(blind.did.ejects[0].message, /merge-group runs could not be read; look for its `gh-readonly-queue` branch/);
  // Merged, back in the queue, unlabelled, or a release freeze: nothing is posted or labelled.
  for (const s of [{ merged: true }, { isInMergeQueue: true }, { labels: { nodes: [] } }]) assert.deepEqual(drop(s).did, { held: 0, ejects: [] });
  assert.deepEqual(drop({}, { freeze: { sha: 'abc' } }).did, { held: 0, ejects: [] });
});

// #8536 left the queue for BRANCH_PROTECTIONS with every merge-group run green, and the drop comment said no failed run
// was found, as if there had been no run. Recorded: #8536's four merge-group runs, and one of #8538's from the same minutes.
test('queue: a drop whose merge-group runs passed names them, not "no run"; none found says so', () => {
  const g = 'gh-readonly-queue/main/pr-8536-0ecb6f59a4d3d28eebd344ebbd5c2e97a31fd8f5', at = '2026-12-16T01:37:04Z';
  const url = id => `https://github.com/soulsimulation/soulsimulation/actions/runs/${id}`;
  const recorded = [
    { id: 49694306663, name: 'changelog', head_branch: g, status: 'completed', conclusion: 'success', created_at: at, html_url: url(49694306663) },
    { id: 49694306656, name: 'proof', head_branch: g, status: 'completed', conclusion: 'success', created_at: at, html_url: url(49694306656) },
    { id: 49694306658, name: 'security', head_branch: g, status: 'completed', conclusion: 'success', created_at: at, html_url: url(49694306658) },
    { id: 49694306666, name: 'ci', head_branch: g, status: 'completed', conclusion: 'success', created_at: at, html_url: url(49694306666) },
    { id: 49694615000, name: 'proof', head_branch: 'gh-readonly-queue/main/pr-8538-0ecb6f59a4d3d28eebd344ebbd5c2e97a31fd8f5', status: 'completed', conclusion: 'success', created_at: '2026-12-16T01:39:11Z', html_url: url(49694615000) },
  ];
  assert.equal(failingGroupRun(recorded, 8536, 'main'), null, 'the old lookup: no failed run');
  assert.deepEqual(groupRuns(recorded, 8536, 'main').map(r => [r.name, r.id, r.conclusion]),
    [['changelog', 49694306663, 'success'], ['ci', 49694306666, 'success'], ['proof', 49694306656, 'success'], ['security', 49694306658, 'success']]);
  const comments = [], ejects = [];
  const api = {
    queueState: () => ({ id: 'P', headRefOid: '6375ff09aa2c02d9a962a065e319d163baea6928', baseRefName: 'main', labels: { nodes: [{ name: 'merge:ready' }] } }),
    hold: () => {}, gh: () => ({ workflow_runs: recorded }), ghAll: () => comments,
    eject: e => { ejects.push(e); if (e.message) comments.push({ body: e.message }); },
  };
  const line = reportDrop({ repo: 'soulsimulation/soulsimulation', pr: 8536, reason: 'BRANCH_PROTECTIONS', api });
  const msg = ejects[0].message;
  assert.ok(msg.startsWith('<!-- merge-train-dropped 8536 6375ff09aa2c02d9a962a065e319d163baea6928 no-run -->'), 'marker unchanged');
  assert.doesNotMatch(msg, /No failed merge-group run was found/);
  assert.match(msg, /None of its merge-group runs failed\. Its newest merge group \(`gh-readonly-queue\/main\/pr-8536-0ecb6f5/);
  assert.match(msg, /- `ci` run \[49694306666\]\(https:\/\/github\.com\/soulsimulation\/soulsimulation\/actions\/runs\/49694306666\): success/);
  assert.equal((msg.match(/^- `/gm) ?? []).length, 4, 'one line per workflow, not #8538\'s run');
  assert.match(line, /no failed run \(changelog success, ci success, proof success, security success\)/);
  // Re-run in one group: the newest run per workflow; a still-running one shows its status; an older group is not listed.
  const old = { id: 1, name: 'ci', head_branch: 'gh-readonly-queue/main/pr-9-aaa', status: 'completed', conclusion: 'cancelled', created_at: '2026-12-16T01:00:00Z', html_url: 'u1' };
  const ran = { id: 2, name: 'ci', head_branch: 'gh-readonly-queue/main/pr-9-bbb', status: 'completed', conclusion: 'cancelled', created_at: '2026-12-16T01:10:00Z', html_url: 'u2' };
  const rerun = { id: 3, name: 'ci', head_branch: 'gh-readonly-queue/main/pr-9-bbb', status: 'in_progress', conclusion: null, created_at: '2026-12-16T01:20:00Z', html_url: 'u3' };
  const found = groupRuns([old, ran, rerun], 9, 'main');
  assert.deepEqual(found.map(r => r.id), [3]);
  assert.match(dropRunNote({ failed: null, found, read: true }), /- `ci` run \[3\]\(u3\): in_progress/);
  // Genuinely none (read, nothing for this PR), and a failed run still wins.
  assert.equal(dropRunNote({ failed: null, found: groupRuns(recorded, 8537, 'main'), read: true }),
    'No merge-group run for it was found among the newest 100; look for its `gh-readonly-queue` branch in the Actions tab.');
  assert.equal(dropRunNote({ failed: ran, found, read: true }), 'The failed merge-group run: u2');
});

test('workflow (#7400): a queue-mode conflict is named by a trial merge and ejected; nothing rebased, pushed or waited on', async () => {
  const { readFileSync } = await import('node:fs');
  const yml = readFileSync(new URL('../workflows/merge-train.yml', import.meta.url), 'utf8');
  const step = name => { const i = yml.indexOf(`      - name: ${name}`); return yml.slice(i, yml.indexOf('\n      - ', i + 1)); };
  const named = step('Name the conflicted files');
  assert.match(named, /if: steps\.pick\.outputs\.mode == 'conflict'/);
  assert.doesNotMatch(named, /git push|git commit|checkout|git merge |git switch|git reset/, 'the working tree stays main\'s: no PR code runs after it');
  assert.match(named, /git merge-tree --write-tree --name-only/);
  assert.match(step('Rebase onto main'), /steps\.pick\.outputs\.mode != 'conflict'/);
  assert.match(step('Needs a manual rebase'), /steps\.conflict\.outputs\.status == 'conflict'/);
  assert.doesNotMatch(step('Merge'), /mode == 'queue'/, 'the pick enqueues; the merge step does not wait on a queue-mode PR');
});

test('workflow: a PR\'s queue exits of one kind run one at a time, never cancelled', async () => {
  const { readFileSync } = await import('node:fs');
  const yml = readFileSync(new URL('../workflows/merge-train.yml', import.meta.url), 'utf8');
  const job = yml.slice(yml.indexOf('  queue-exit:'), yml.indexOf('  train:'));
  assert.match(job, /group: merge-train-exit-\$\{\{ inputs\.pr \}\}-\$\{\{ inputs\.exit \}\}/);
  assert.match(job, /cancel-in-progress: false/);
});
