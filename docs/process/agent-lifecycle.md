# Agent lifecycle

Most changes to Soul are made by coding agents, supervised by the maintainer. People follow the same path. The repo's
workflows, templates and skills implement it; this page says what each step means.

```
issue → branch → change + focused tests → proof at the PR's tier → PR → CI + review → merge → release
```

## 1. Issue

Work starts from a GitHub issue: a bug, a feature or a playtest finding. Triage labels it with an area and a proof
tier, tries a reproduction on a fake-mind world, and marks it ready for an agent or for the maintainer's decision.
Plans for individual tasks, briefs and status notes live in the issue and its comments, never in the tree.
Durable product direction belongs in design docs; see [planning and intake](planning.md).

Apply [bounded execution](planning.md#bounded-execution): keep a task within its ceiling (at most 4 hours; larger
work is split), finish the authorized outcome without routine milestone pauses, and get the coordinator's yes for
substantial scope expansion. Use a supported
goal for sustained execution or a durable checkpoint when unavailable; neither changes proof or approval requirements.

Under the plan ([#6385](https://github.com/soulsimulation/soulsimulation/issues/6385)), work is cut into **task issues**
([template](../../.github/ISSUE_TEMPLATE/task.yml)), listed in order on each lane's tracker.
Each is written before dispatch: what is decided (binding), acceptance items, the files it expects to touch,
what is not in it, and a ceiling in agent-hours. One lane works one task and stops.
The ceiling is the hour at which the task stops and reports on its issue, finished or not; it comes from the
measured ladder in the plan, and the work usually takes about half
([ceilings](development-coordinator.md#ceilings)). A defect found on the way is fixed in the same pull request, listed under "Also fixed", when the fix is
small (about 30 minutes or 50 lines), keeps the tier and stays in the area; otherwise it gets its own small pull
request, with no issue. An issue is filed only for work that will not start today, needs Gene's decision or is larger
than about 2 hours. With each release the coordinator posts a table of the
tasks merged since the last one: ceiling, hours taken, and how each ended (done, stopped at the ceiling,
stopped on scope).

## 2. Branch

Claim the issue first (assign it and add `agent:claimed`), then work on one branch, `agent/<issue>-<slug>`, in its
own worktree. Keep the change small enough to review in one sitting; split a large piece of work into issues that each
merge on their own, and put unfinished work behind a flag that defaults to off. How many agents share the repository
without coordinating: [agent workflow](agent-workflow.md).

Keep the agent's context small: read with search and line ranges, run focused commands, and summarise large outputs in
a file under `.local/` instead of pasting them. Start a fresh session rather than letting one grow without bound.

## 3. Change and focused tests

Write the change with its tests. Iterate with `node --test` on the touched files and `tsc -p` of the touched packages
([testing](../testing.md)). Run the walk, bundle or conformance check when your change can affect it. Never run a live
model locally; never point a test at production data.

## 4. Proof

Show that the change works, at the size of the change ([AGENTS.md](../../AGENTS.md)): focused tests and typecheck for
logic; the walk, bundle or conformance check when the change can affect them; one short clip on the old page when a
viewer would see the change. A change to the engine's core, and a task that asks for it, also get one independent
read. A release head has the release's own checks and a look on the real address ([release](../release.md)).

**Proof levels are not equal.** A unit test proves the code does what the test says. A scripted e2e proves a script
can drive the page. Only a walk on the real URL with real input proves a person can do it. Don't call a visible change
done on the first two alone. Report what failed as plainly as what passed, and record a check you could not run as
unverified rather than passing.

## 5. Pull request

The issue says how we will know the task is done before any code is written. The PR says the issue, one line on what
changed and how it was checked, with one short clip when a viewer would see the change, uploaded with
`node tools/proof/upload.mjs` (proof never goes in the tree; [PR body](agent-workflow.md#pr-body)). Add a fragment in
[`changes/`](../../changes/README.md) for anything users notice, or the `no-changelog` label. A change in behaviour
updates its doc in the same PR.

## 6. Review

CI runs the checks for the PR's paths. The `main` ruleset requires `ci-ok`, the security guards (`gitleaks`,
`path-guard`, `scrub-guard`), `proof-ok` and the changelog `fragment`, and every review thread resolved. PR CI picks
its jobs from the changed paths with the release gate's `--scope auto` map (`.github/scripts/ci-scope.mjs`): server
and package tests, typecheck and the web build, the `apps/web` unit suite (`V4-web`), the `tools/world-launcher` unit
tests (`V3-launcher-unit`) and the `tools/client-eval` tests (`V3-client-cli`). Pushes to
`main` and manual runs run every job, which is the evidence the merge train needs for non-strict landing. The browser
walks and the full gate stay with the release. Launcher test files take free ports from
`tools/lib/test-port.ts`, so they can run beside other jobs and local processes on one host.
`proof-ok` and `fragment` always pass. A change to the engine's core, and a task that asks for it, get one independent
read before merging ([review](agent-workflow.md#review)); `@claude` in a PR review answers follow-ups, and the author
answers each comment with a fix or a reason. See [review](review.md).

## 7. Merge

Label the PR `merge:ready`. The merge train puts it in `main`'s merge queue once its required checks are green; a PR it
holds for approval waits for that first. A conflict with `main` gets `needs:rebase`. See [the merge train](agent-workflow.md#the-merge-train). `main` is always releasable.

## 8. Release

The release owner, the development coordinator ([release owner](../release.md#release-owner)), qualifies an exact `main` head: the remote gate against the cached baseline, required
approval, staged activation with healthz, walks and cdn-walk, then the changelog and a GitHub Release.
Root-only workflow automation remains under qualification; use the current topology in the release doc. See
[release](../release.md).

## Authority

- Bug fixes need no approval. Neither do test expectation updates, baseline re-pins or skill version bumps that come
  with a reviewed change; record the reason in the PR.
- Destructive production actions (deleting worlds, data, releases or backups) need the maintainer's explicit yes.
- Agents never change permission settings, secrets or other projects' services.
