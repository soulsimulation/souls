# Running development

Give the development owner the outcome and priority in chat, or open a GitHub issue. You do not need to set up an
agent or choose a branch. The owner finds related work, records acceptance, selects independent tasks and reviews
their integration. [Planning and intake](planning.md) describes the underlying records.

Opening an issue, marking it ready or updating [#6385](https://github.com/soulsimulation/soulsimulation/issues/6385)
starts no workers. The [constitution](../design/constitution.md) guides the choices within the agenda
you authorize. Planning, starting implementation, adopting an outside contribution and approving a
release are separate decisions.

A launch records **scope, worker ceiling, budget/resource policy, stopping point, and merge/release authority**.
For example: “One worker on issue X; prepare a reviewed PR and stop,” or “One serial lane on navbar issues;
continue between qualified PRs, stop on a product decision, no deployment.” A requested serial lane can work through
its agreed queue without another prompt for each issue. Required proof, review and maintainer decisions still apply.
The owner checks likely collisions at dispatch, when shared contracts change, and at integration; independent work
need not synchronize continuously. Existing workers and jobs reach an explicit handoff before another writer takes over.

Use one [development coordinator](development-coordinator.md) session to manage the agenda. Within an explicitly
authorized agenda it can replace finished workers and select the next ready issue without a new prompt each time.
Tell it high-level priorities, wishes and stop conditions; it decides the engineering questions itself and tells
you what it decided in the daily update. It persists changes so another session can resume. This does not
require a separate supervisor service, and docs alone cannot supply an unavailable task-launch capability. Your
coordinator stays engaged while the authorized agenda is running, using bounded waits and worker events; you can
plan or ask questions while its lanes continue. Its [private state file](development-coordinator.md#state), the
plan issue with its outcome trackers, and the board let a fresh session resume.

Before the first implementation assignment the coordinator sends one preflight with decisions,
anticipated needs and recommendations. A paused handoff stays paused. Once implementation is authorized,
only work that needs an outstanding answer waits for it.

## Requests and priorities

| Say this | What happens |
|---|---|
| “A standing Soul refuses dance here; fix it.” | Find or create a bug issue, reproduce it, define acceptance and claim a bounded fix. |
| “I want reusable custom bodies; plan it first.” | Record the design and unresolved decisions; create concrete next issues without authorizing implementation. |
| “Prioritize the navbar over construction.” | Reorder unclaimed ready work; checkpoint affected active work before moving its owner. Preserve branches and proof. |
| “Take this larger outcome through release.” | Split independently reviewable issues, identify dependencies and carry qualified changes through the release process. |

An issue is a proposal until its outcome, acceptance, dependencies and authority permit work. `agent:ready` is the
dispatch queue; `agent:claimed` means an owner is working on it. Before dispatch, check existing claims and PRs for
shared files, contracts, assumptions, ports and measurement resources. Coupled changes need an agreed interface or
sequential integration. A claim is not a filesystem lock: each writer gets its own branch/worktree.

## Follow progress and review

The board (the master view) is where you follow progress: Messages, Lanes and Summary. The coordinator keeps all
of it current after every wave, and the Messages tab is how you and it talk
([the board](development-coordinator.md#the-board)). The plan issue and the outcome trackers say what the tasks are;
GitHub issues, PRs and releases hold the detail. The [private overview design](../design/project-visibility.md)
(**Now**, **Next**, **Needs you**, **Recently shipped**) is a separate, read-only view that is not deployed.

A useful checkpoint says what changed, what happens next, its blocker, and an ETA range with an observation time
and assumptions. Unknown is better than an invented date. An unchanged checkpoint does not become fresh when a
collector fetches it again. Ask for the next release ETA separately from completion of the broader roadmap.

Open a PR's acceptance and proof before approving it. Visual journeys need uncut, real-speed footage; still images
do not prove motion. Ask for a correction against a particular criterion or moment in the clip. Failed and missing
checks stay visible. A merge means the code is on main; a release receipt and live verification establish that it
is running. See the [lifecycle](agent-lifecycle.md), [proof policy](PROOF-POLICY.yml) and [review rules](review.md).

## Change the pace

There is no minimum worker count. The coordinator fits useful work and independent review to actual
capacity and the limits you set. The coordinator reports
active workers and available executor capacity, starts independent work, and keeps shared release/measurement
resources serialized. Count separately owned work, including performance investigations, when judging contention.
Do not silently interrupt another owner to free capacity.

“Reduce to two” stops new dispatch and checkpoints/drains excess workers at safe boundaries. “Pause new work” lets
existing work reach a recoverable checkpoint. “Stop now” interrupts execution, then checks active processes and
leaves exact resume instructions; a production activation still needs a safe recovery decision. None of these
instructions authorizes deleting unfinished work, skipping checks or abandoning an active deployment unsafely.

Choose models within your approved limits. Report provider usage independently with source, observation time,
quota/reset if available, and unknown fields. Unknown usage is not zero; one provider's meter cannot measure another.
Do not silently switch to paid APIs. Preserve the agreed gate/spend limits and start no scheduled agents.

When a task needs you, the coordinator asks asynchronously, in plain words, with a recommendation and what happens
if you say nothing, and safely parks only the blocked work. It brings you high-level priorities and wishes,
spend, anything on production and what only you can do; it does not bring you engineering decisions or terms you
would have to look up. It refills that capacity from the plan while you are away. Your reply triggers revalidation
and resumption; silence never grants spend, a change to production or anything only you can do. Updates focus on milestones, releases, meaningful failures and
decisions; task details remain in journals and private state.

## Execute and switch tools

Cloud is the default once a clean task's setup, access and checks have actually worked. Use laptops for needed
native/browser/audio proof or quiet measurements, and Modal for authorized release gates. Follow
[development setup](../development.md) and [focused testing](../testing.md); reuse assets and passing evidence.

Claude and Codex use the same repository instructions and issue/PR records. Before switching, checkpoint the branch,
base/head SHA, durable WIP, met acceptance, failed/unverified checks, proof, active jobs and next command. Keep private
operational details in approved private records. Confirm the outgoing writer stopped; resume existing jobs rather
than rebuilding or restarting a gate because the model changed. See [portable handoffs](planning.md#portable-execution-and-handoff).

### App-coordinated remote execution

An existing subscription-backed worker can use an approved SSH connection to edit and test in a remote checkout;
the model session stays with the app coordinator. This route needs no second remote CLI login and is not an unattended
remote agent or native Codex Cloud dispatch. Use one writer per checkout, reuse the existing checkout, and isolate
test data. Preserve the exact source revision, commands, results and failed attempts for handoff. Return the patch or
commit to the coordinator for publication through configured hooks; never copy credentials or bypass hooks. The
fixture repair in [#609](https://github.com/soulsimulation/soulsimulation/issues/609) and [#610](https://github.com/soulsimulation/soulsimulation/pull/610)
demonstrates remote implementation and checks with local protected publication.

## Ship and recover

The release owner follows [release and rollback](../release.md), preserving exact-head gate evidence, required
approvals, staged activation and live verification. A ready PR is not deployment permission. Automated release
qualification and the established manual path are distinct: use the documented qualified path while automation
still lacks configuration or receipts. [Operations](../operations.md) and [disaster recovery](../operations/disaster-recovery.md)
cover service recovery; do not expose credentials in issues or ask the owner to paste them into chat.

V1 acceptance is recorded in [#554](https://github.com/soulsimulation/soulsimulation/issues/554) and
[#594](https://github.com/soulsimulation/soulsimulation/issues/594): usable intake/claims/proof, a real cloud task, a recoverable
executor handoff, concurrent independent tasks, overview access verification, and the actual release path. Mark each
completed, explicitly deferred or blocked with the missing capability. This page alone does not pass those checks.
Full engine extraction, new body features and experience-report collection remain separately tracked outcomes.
