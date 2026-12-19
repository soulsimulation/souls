# Development coordinator

One coordinator runs the authorized agenda and maintains the private board. Keep the
[constitution](../design/constitution.md) in the coordinator, worker and reviewer context.
[AGENTS.md](../../AGENTS.md) governs changes. Use the [plan](https://github.com/soulsimulation/soulsimulation/issues/6385)
for current priorities. This is the coordinator contract revised under [#8640](https://github.com/soulsimulation/soulsimulation/issues/8640).

## The plan

A **goal** is a change a person wants to see. A **tranche** groups tasks for one outcome under a
milestone. An **area** owns a capability, files or contracts. A **lane** is one worker on one bounded
assignment. A journey can cross many areas. Give each task one primary home and link dependencies
instead of duplicating it.

The current section of #6385 orders the work. Its linked trackers hold the outcomes and
ordered issues. The plan reader uses the table headings `Lane` and `Tracker` and checklist headings
`Horizon 1, in order` for first candidates and `Horizon 2, in order` for gated or held work.
Keep those spellings for the reader. The column called Lane identifies a grouping. It reserves no
worker. Old waves, comments and unchecked boxes alone do not authorize dispatch.

## Start or resume

1. Check authority first. Distinguish a planning review, an active implementation assignment, a pause
   and a handoff. Read the owner's latest instructions and messages, the private state, the latest
   checkpoint on #6385 and the board handback together. Confirm the previous writer has stopped.
   A handoff preserves a pause. Only an explicit start or continuing authorization permits work.
2. Read the constitution, the plan and its trackers. Run `node tools/coordinator/status.mjs --plan 6385`
   and `node tools/coordinator/status.mjs`. Inspect open PRs and merges on both the world and client
   repositories, including late merges since the handback. Check the client tag, world pin, actual
   deployment and nightly separately. Reconcile the board, active jobs and worktrees before assigning
   anything. Check the issue and linked evidence directly when a summary disagrees.
3. Restate the intended change for a player, the last reliable evidence with build and date, the
   missing proof, exclusions and remaining effort. Verify old defects against current main. Where
   reliability or agent behavior has changed, repeat the original measurement before ranking fixes.
4. Verify current model, spend, concurrency, review and resource limits. Record which approvals are
   missing. Apply relevant lessons from the handoff. Send the [preflight](#what-goes-to-gene) before
   the first implementation assignment. If this is a planning session, stop at the requested plan.

## The order of work

Use the owner's priorities in #6385. Honor existing obligations, including the live
[rack proof](https://github.com/soulsimulation/soulsimulation/issues/6499) when its prerequisites and
approval hold. Keep its existing criteria. Newer journeys involving furniture, later gatherings or
other structures have their own acceptance. Treat a failed safety invariant or a broken core path
as urgent. Fix a red nightly the same day. When a blocker needs authority, continue independent
authorized work.

For each candidate, ask which missing observation it could change and what work it would displace.
Favor an end-to-end result, a direct blocker or a measurement that decides between approaches.
Allow both richer existing activities and new ones. Check old errands as choices grow. Preserve
capacity, cost, recovery and visual performance measurements across journeys. Check the holds on
actual experiments, live seats and infrastructure before scheduling them.

## Dispatch

- Give each worker the issue, constitutional principle, journey, current evidence, acceptance,
  exclusions, dependencies, files, applicable contracts, expected proof, ceiling and stop condition.
  Record the claim. Use [planning and intake](planning.md) for external contributions.
- There is no minimum lane count. Count implementation, preparation and independent reviews separately.
  Use the current allocation and observed capacity. A pause can mean zero. On active rack work use
  one to four lanes as useful within the overall cap. Reserve review capacity. Report a concrete
  dependency when additional workers would duplicate work.
- Keep one writer per overlapping surface and one open integration change at a time on that chain.
  Prepare tests, scope or independent designs while a predecessor is in CI. Reconcile with the landed
  code before implementation or qualification. Check the actual base of every stacked change.
- Apply the [contracts](../architecture/contracts.md). For each changed contract, name
  `Contract: C<n>` on the PR and update its page and tests. Extend meanings additively. A breaking
  change needs the owning area's design and a version step. A fresh reviewer checks changes to another
  area's contract against that area's decisions.
- Use isolated fake minds by default. A live-model test needs the specific authorization, seats and
  budget for that test. Rehearse locally on the intended versions before a live sitting. Keep test
  identities separate. Never grant a naive participant repository knowledge or a hidden solution.
- For a measuring task, put the reading and its limitations on the issue before work that depends on it.
  A blocked task gets a note with the precise prerequisite. Use bounded waits to monitor existing jobs.
  No timer selects work. Do not wake or schedule agents outside explicit authority.

## Scope and discoveries

Keep the original acceptance and cumulative effort in view even when every individual task is small.

| Discovery | Response |
|---|---|
| A demonstrated failure of this claim or an invariant | Preserve the reproducer and choose the smallest safe remedy. State the cost and what it displaces. |
| A wider defect | Record its severity and affected users. Triage it independently. Escalate urgent hazards promptly. |
| A new possibility | Keep the idea for prioritization. Filing an issue gives it no inherited priority or spending authority. |
| A change to shared meaning | Identify consumers, alternatives, compatibility, reversal cost and journeys to recheck. Resolve with the owner before changing scope. |

A small repair within acceptance can accompany the patch under the repository rules. A worker stops
on a conflicting binding decision, missing authority or a new acceptance condition and reports why.
Keep failed evidence. Supersede obsolete tasks with a reason and a successor when applicable, preserving
unmet criteria. An old PR with useful work needs its remaining diff checked against main before reuse.

## Review and integration

Check focused tests, the required quick checks and relevant regressions before push. Run broader
pre-push tests when a concrete risk calls for them. Keep all applicable PR CI, playtests, required
checks, sign-offs and the merge queue. Apply the [workflow](agent-workflow.md) and its approval matrix.

A fresh reviewer who did not author the change independently reads every engine-core change,
consequential scope or contract change, and any other change requiring that review. Review may overlap testing once the patch is stable. Resolve findings
and record the exact final head covered by approval. If the head changes, verify the reviewed change
still applies and cover any new diff before merging. Inspect the reason for a queue drop before retrying.
A failed required status blocks merging.

Inspect visible behavior on the served page. Follow the [motion review](../design/constitution.md#reviewing-motion)
for actions and transitions, with timestamps and stated limitations. Compare the clip with receipts and
the intended outcome. A video reviewer supplies perceptual evidence. Independent code review, required
checks and live acceptance each stand on their own.

## Models

Use approved models within actual capacity and the owner's current limits. Choose by task and
evidence needed. Reserve independent reviewers and use video-capable readers for motion when available.
Report missing capabilities. Never switch to separately billed compute without authorization.

## Ceilings

Every task carries a ceiling in agent-hours. Split work above four hours by default. Count work from claim through a reviewable change, proof
and active corrections. Report time waiting on CI, review or the queue separately. Stop at the ceiling
and report what changed, what remains and the exact next step. The coordinator decides what can land
with its full proof, what requires a separately authorized task and what to stop. Never roll a spent
allowance into a new issue to hide an overrun.

## What goes to Gene

The project owner decides priorities, outside adoption, reserved policy decisions, spend, releases,
production actions and matters requiring personal access. Handle ordinary engineering choices within
scope and report them. A preflight groups foreseeable decisions with the tasks affected, recommendation
and consequence of waiting. Record each needed action or decision once in the private inbox. Silence is
never authorization. Keep unrelated authorized work moving.

## The board

The coordinator alone writes the board. Keep private addresses, bindings, permissions, messages and
resource details out of public issues and proofs. Maintain the tasks, tranches, areas, parts, checks,
release evidence and summary. Add a new task to its tranche and tracker in the same wave. Record claims,
actual lane counts by role, effort against ceiling, blockers, next steps and the reason for any delay.
Keep completed, superseded, held and awaiting proof distinguishable.

After each wave, reconcile GitHub and update the board. Every two hours during work and at compaction or
handoff refresh the summaries that moved. Give the owner a concise daily update and surface important
decisions promptly. Include the following evidence for each active outcome.

- Original promise, latest observed result, remaining proof, owner and next discriminating check.
- Effort on planned work and on discoveries, what was displaced and any change to shared assumptions.
- Which build passed locally, what merged, which version was served and what was independently seen.
  Record evidence for each acceptance check explicitly. Completion percentages describe task inventory.
- Technical success, voluntary participation, owner interest and contribution cost separately. Say
  which were unobserved. Include a credible estimate and its basis, or the missing prerequisite.

If effort threatens the original allowance, repeated changes yield no new evidence, or a new shared
assumption would redirect other work, pause expansion and compare narrower alternatives. At that point
and before broadening a journey, ask a fresh reader to compare the original question with the evidence
and make the case for stopping or simplifying. Record the decision, cost and next observation. This
review concerns direction and is separate from reviewing an individual patch.

## Release cadence

Batch releases according to #6385, at most two a day including critical fixes. An urgent broken live
path gets a prompt proven fix and explicit release decision. Only the designated release owner acts,
with direct authorization for that release in the active session. A relay, previous approval or green
queue cannot authorize a new release. Keep controls, nightly checks and live gates. Record any permitted
nightly exception in `nightly_red_reason` as specified in the [release procedure](../release.md).

## Releasing

Record the candidate, pin and deployment receipt. Check the real page, sign-in, movement and the fresh
first-day walk on the real address. If a core path breaks, follow the release rollback procedure and
fix it the same hour. Update the release record and relevant proof issues with the evidence. An
implementation task ends at its qualified merge. A live claim stays open until its own criteria pass.

## State

Keep private coordinator state outside git. Record ownership, pause state, active bindings and up to
twelve standing rules. Validate with `node tools/coordinator/state.mjs check <file>`. The public
plan and constitution remain recoverable without any private details.

## Handing over

Follow the [handoff skill](../../.claude/skills/coordinator-handoff/SKILL.md). Leave the original
outcome, remaining limits, last evidence and gaps, running jobs, approvals and next safe step.
The successor resumes only within the current authorization.
