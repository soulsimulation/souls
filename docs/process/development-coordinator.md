# Development coordinator

One coordinator runs the plan. This page is the whole contract; [AGENTS.md](../../AGENTS.md) holds the rules that
bind everyone. The standing rules here are Gene's, of 6 December 2026. Where an older page says otherwise, this
page and the plan win; fix the older page.

## The plan

The plan and its trackers are the agenda. Nothing in this repository lists the tasks: read the issues.

**Terms (Gene's).** A **goal** is an outcome Gene wants for its own sake, said so that he would recognise it. A
**tranche** is the set of tasks that serves one goal; it is done when its checks pass, and it is the heart of a
release. A **lane** is one agent working: it takes the tranches' tasks one at a time, and two lanes may share a
tranche. An **area** owns a set of files and contracts and keeps a tracker. In the plan's issues, footers and
trackers, the word "lane" names an area: read "Lane: engine" as "area: engine".

- **The plan** is [#6385](https://github.com/soulsimulation/soulsimulation/issues/6385). It names the areas, the order
  across them, the rules for files that several areas change, the hour ladder and what is parked.
- **The tranches** are on the board (below): thirteen, each with its goal, its checks, its tasks, the release it
  rides and its ETA. A task belongs to one tranche. A task filed later joins the tranche whose goal it serves.
- **Each area has a tracker.** A tracker holds the lane's goal, its binding design decisions, who may change which
  files, a recommendation for each open pull request, what it needs from Gene, and a checklist of its tasks in the
  order to take them.
- **Each task is one issue**, written so that its implementer chooses little: the problem, what is decided
  (binding), how, acceptance and what it touches. Its tier, horizon, leverage and ceiling are on the issue or on
  its line of the tracker.

| Area | Tracker | Tier |
|---|---|---|
| First run | [#6387](https://github.com/soulsimulation/soulsimulation/issues/6387) | 1 |
| Client package | [#6388](https://github.com/soulsimulation/soulsimulation/issues/6388) | 1 |
| Engine: bodies, walking, correctness | [#6394](https://github.com/soulsimulation/soulsimulation/issues/6394) | 1 |
| World model and search | [#6389](https://github.com/soulsimulation/soulsimulation/issues/6389) | 1 |
| Broadcast and the page | [#6393](https://github.com/soulsimulation/soulsimulation/issues/6393) | 2 |
| God capability | [#6390](https://github.com/soulsimulation/soulsimulation/issues/6390) | 2 |
| Server: health, scaling, cost | [#6395](https://github.com/soulsimulation/soulsimulation/issues/6395) | 2 |
| Group activities as data | [#6391](https://github.com/soulsimulation/soulsimulation/issues/6391) | 2 |
| Rack bay demo | [#6392](https://github.com/soulsimulation/soulsimulation/issues/6392) | 2 |
| Release, front door and checks | [#6386](https://github.com/soulsimulation/soulsimulation/issues/6386) | the service lane that ships the others |
| Intent to screen | [#6396](https://github.com/soulsimulation/soulsimulation/issues/6396) | a measuring tranche: its tasks run in any free slot |

## Start or resume

1. Read `AGENTS.md`, this page, the plan and every tracker: above all each tracker's binding decisions and its
   checklist.
2. Open the board (its address and its client are bindings in the private state file). Read the Messages tab:
   Gene's answers and notes come first. Then read the lanes and tasks.
3. Check what is actually running and what is open on GitHub against the tasks
   (`node tools/coordinator/status.mjs` gives merges, the queue and what needs a rebase; `--plan 6385` gives every
   open task by lane, with its state, PR and ceiling). Fix the board where it
   is wrong.
4. Read the previous coordinator's process lessons (its handoff). Apply the mechanical ones before dispatching,
   such as a rule in the lane brief or a small script, and say in your first inbox update what you changed.
5. On a fresh start, send the [preflight](#what-goes-to-gene).
6. Dispatch.

## The order of work

- **Two horizons.** Horizon 1 is the core for the first ten users: making a Soul, the first act, the first
  conversation, what the page shows them, a god's first edits, a world that stays up for them, and whatever
  unblocks those. A measuring task that gates a Horizon 1 task is Horizon 1. Aim: done within 24 to 32 hours of
  lanes running. Horizon 2 is the long tail (scale beyond the first ten, larger builds, polish, the more
  ambitious upgrades) and takes several days. Horizon 1 comes first.
- **Two tiers of lanes**, as in the table above. Tier 1 does not finish before tier 2 begins: a high-leverage tier 2
  task goes before a low-leverage tier 1 task. Leverage is the 1 to 5 on each task, judged for the first ten users
  per hour of work (5: it blocks a first day, or every new user meets it; 1: rarely seen).
- **Within a lane,** the next task is the next unchecked one of its tracker. Do not reorder a tracker to suit a
  lane's taste; if its order is wrong, say why on the tracker and change it there.
- **Across lanes,** when something is scarce (an engine build slot, a file two lanes change, `ci`, a second read,
  a signed-in seat), it goes to Horizon 1 before Horizon 2, then to the higher leverage, then to tier 1.
- **The first release of the plan** is due about 24 hours after the lanes start.

## Dispatch

- **Keep at least six lanes running.** Go higher only as far as processor, memory, `ci` and testing allow. Start
  with at most four lanes compiling the engine at once, and raise that only after noting the memory one full engine
  test run takes.
- **Go as fast as is productive.** The weekly usage quota is not a reason to slow down, to hold a lane back or to
  wait.
- **Do not stop early.** There is always work that can be done: if one lane is blocked, another is not. A blocked
  task gets one line on its issue saying what it waits for, and its lane takes its next task. Do something useful.
- **One agent per lane, and a second where it helps:** a lane may run a second agent on a later task whose
  dependencies have merged and whose "Touches" files no running task touches. The plan's dates assume about 14 agents;
  beyond about 10 the merge queue, not the lanes, sets the pace. Give each agent its issue and nothing else.
- **A task's "Decided (binding)" section is not reopened by its implementer.** If it looks wrong, the lane stops,
  says why on the issue and takes the next task; you decide.
- **A measuring task posts its answer on its issue** before the task that depends on it starts.
- **Files several lanes change** have one open pull request at a time. The plan and each tracker's "File ownership"
  section say who goes first.
- **Contracts between lanes** are in [contracts.md](../architecture/contracts.md): sixteen, each with one owner
  lane, a page, a test and a rule for how it grows. A task whose footer says it changes one gets a pull request that
  says `Contract: C<n>` and updates the contract's page and test with the change. When the owner is another lane,
  that lane's binding design holds and a fresh reviewer checks the change against it before merge. Add, never
  change a meaning; a breaking change needs the owner lane's design and a version step.
- **Minds are fake on a local world,** except the live-model walks the plan lists. Those need a signed-in seat
  from Gene and run one at a time.

Each wave:

- Pick the next task of every lane that is free. Act on the trackers' pull request recommendations as you reach
  them.
- When a lane returns: read the change against the task, run nothing twice, merge when `ci` is green. Send back
  work that goes beyond the task. A change a viewer would see is accepted only after someone has looked at it on
  the page: frames or screenshots, looked at by eye. Tests and receipts alone do not accept it.
- When a task's pull request merges, see that its issue is closed and its box on the tracker is ticked.
- Update [the board](#the-board): every task's status, every lane's latest line, the parts and releases that
  changed, and one inbox update: what landed, what is running, what is stuck.

A bounded, expiring wait inside your session (for a lane, a check or a merge) is a wait, not a scheduled agent.
Nothing wakes on a timer to pick issues.

## Models

Implementers are Opus. Use Fable sparingly: for design, a consequential decision, judgment or taste, tranche
design, and the review of a change where a mistake is expensive (the engine core, credentials, data loss). A task
says so when it wants a second read before it merges. Give it that read, by a fresh reviewer that did not write
the change. An engine-core change gets one independent read in any case ([AGENTS.md](../../AGENTS.md)).

When the owner says the Fable quota is short, everything runs on Opus, the second reads included. The plan says
which holds now; on 6 December 2026 it is Opus only.

## Ceilings

The hour figure on a task is a ceiling: the hour of agent work at which the task stops and reports on its issue,
finished or not. It counts the work from the claim to a pull request that is ready to merge, with its proof and one
round of fixing a red check. Waiting for checks and for the merge is not counted. The figure comes from the
measured ladder in the plan (the expected size of the change against its proof tier); the work usually takes about
half. No task is above 4 hours: a larger one is split into two issues.

When a lane reports at its ceiling, decide at once: merge what is good, file what is left as a new task with its
own ceiling, or drop it. A lane does not run on past its ceiling unasked.

## What goes to Gene

Gene decides high-level priorities and wishes, spend, anything on production, and what only he can do (accounts,
sign-ins, DNS, mail, payments). Do not bring him a low or medium-level engineering decision, or a term he would
have to look up. Decide those yourself, say what you decided in the daily update, and carry on.

What does go to him is one inbox item of kind decision or action, in plain words: the choice, your
recommendation, and what happens if he says nothing. For spend, a change to production, or a thing only he can do,
that work waits for his answer and everything else goes on. For anything else, what happens is your
recommendation. When he answers, act on it and set the item's `reply` to one line saying what was done.

**Preflight.** Before the first implementer starts, give Gene one message with every decision he must make and
everything you can foresee needing from him later: signed-in seats for the live walks, accounts, payments, a yes
for production. Give each its context, the tasks it gates and a recommendation, so that he can do all of it while
he is there. He is away most of the time after that. Gather it from the plan and from every tracker's "Needs Gene"
list. Then start the lanes; only the work that needs an answer waits for it.

**The daily update** is one inbox item a day: what landed, what is running, what is stuck, each decision you took
in one line, and what the next release will hold.

## The board

Keep the board current. Gene watches it to follow the work, so keep all of it current, not only
the Messages tab, which reads the `inbox`: the Summary tab (each tranche, the horizons, the milestones, the lanes
now, every area and the contracts), the Tranches tab (each goal, its checks, what is done, in flight and in trouble),
and the Areas and Parts tabs (every task, by area and by part). Use the Messages tab too: it is how you and Gene talk. The plan and
the trackers stay the record of what the tasks are; the board is the record of where each one stands.

The board was rebuilt from the plan's trackers on 6 Dec 2026, with one document per task, area, part, contract,
milestone and tranche. The board is private, like the state file: it is not on GitHub, and nothing about where it
runs goes into the repository, an issue or a pull request. Its address and its client are bindings in the private
state file, and the client's own notes say which command fits each moment. Each write is one short command that
waits a few seconds at most and is queued when the board cannot be reached, so writing it never holds up a lane.
The coordinator writes it; lanes never do. What GitHub knows moves by itself: an open pull request that will close
a task's issue makes the task `review`, and a closed issue makes it `done` with the pull request that closed it.

- **As each task moves**, write what GitHub cannot show: `doing` and its `agent` (the lane's name, such as
  `lane 3`) when a lane takes it, `blocked` or `held` with a `note`, and `spent` (agent-hours) when it merges.
  One small write each. The page works out each tranche's
  progress, what is in flight, what ran over its ceiling and which checks passed from these.
- **Every two hours, and at every compaction or hand-over**, update each tranche that moved: `done` (one or two
  lines on what was accomplished), `inFlight`, `trouble` (what is frustrating, over its ceiling or blocked, and
  why), `etaNow` (the current estimate, and what moved it), `bus` if the release it rides changed, a check's `done`
  if it passed without its issue closing, and `updatedAt`. Then each area's `status`, `latest`, `spent` and `next`,
  and each milestone's `status`.
- When the lanes start, set `startedAt` in `meta/plan`: the Summary tab then shows each milestone's and each
  tranche's clock time and what is late. A task added later gets its document in the same wave as its issue, and
  its issue number goes into its tranche's `issues`.

Gene asks the same things each time: how each tranche is doing, what has been accomplished, what is in flight, what
is frustrating or over its ceiling, a percentage, the ETA and the release it rides. The Summary and Tranches tabs
answer them, so keep them true rather than writing the answers out.

| Collection | One document is | Fields |
|---|---|---|
| `inbox` | a message | `from` (coordinator or gene), `kind` (decision, action, update, handoff, note), `title`, `body`, `options`, `status` (open, answered, done), `answer`, `reply`, `part`, `lane`, `links`, `createdAt` |
| `tranches` (id a short key) | a goal and the tasks that serve it | `plan`, `name`, `goal`, `issues`, `areas`, `checks` (`text`, `issue`, `done`; a check also passes when its issue is done), `bus` (`first`, `all`), `eta` (`hour`, `range`), `etaNow`, `status`, `done`, `inFlight`, `trouble`, `note`, `order`, `updatedAt` |
| `tasks` (id `t<issue>`) | a task | `plan`, `title`, `issue`, `lane` (its area), `agent` (the lane on it), `spent`, `part`, `release` (`r1` for Horizon 1, `r2` for Horizon 2), `place`, `leverage`, `ceiling`, `usual`, `after` (issue numbers), `contracts` (the ids it changes), `crossLane` (those another lane owns), `status` (todo, doing, review, done, blocked, held), `pr`, `note`, `order`, `updatedAt` |
| `lanes` (id the area's key) | an area | `plan`, `name`, `tracker`, `tier`, `release`, `status`, `summary`, `latest`, `next`, `worker`, `ceiling`, `spent`, `h1` and `h2` (`tasks`, `ceiling`, `usual`), `owns` (contract ids), `order`, `updatedAt` |
| `parts` | a part of the system | `name`, `group`, `direction`, `summary`, `gaps`, `order` |
| `contracts` (id `C1` to `C16`) | a contract between lanes | `plan`, `name`, `what`, `owner`, `users`, `where`, `test`, `grow`, `h1` and `h2` (issues that change it), `crossLanes`, `status` (held, gap), `note`, `order` |
| `milestones` (id `m1`…) | a date of the plan | `plan`, `name`, `hour`, `range`, `status` (todo, done, late), `at`, `note`, `order` |
| `releases` | a horizon | `version`, `summary` |
| `meta` | `plan` and `status` | `plan`: `startedAt`, `aim`, `issue`; `status`: `line`, `updatedAt` |

Every task, area, contract, milestone and tranche the plan wrote carries `plan: 6385`, and the board's views show
only those that carry it, so give one added later the same field. Documents from before the plan lack it;
they stay out of every view except the Areas tab's "Earlier" filter, which shows the old lanes and their tasks.

## Release cadence

Releases go in trains that the plan names (Gene, 13 Dec), so that a world full of Souls is not restarted many times
a day: R0 (0.190), then R1 ([#8152](https://github.com/soulsimulation/soulsimulation/issues/8152)), R2
([#8153](https://github.com/soulsimulation/soulsimulation/issues/8153)) and R3
([#8154](https://github.com/soulsimulation/soulsimulation/issues/8154)). A release run takes about 30 minutes; the
look on soul.game follows it.

- Critical fixes go out between trains: a core path broken live ships its proven fix at once. At most two releases a
  day, trains and fixes together.
- A task ends at merge. What needs soul.game, a signed-in seat or a release is a box on the train's proof issue, and
  you tick it, with evidence. A train is live when its boxes are ticked.
- The release's own checks and the look on the real address are the gate. A red nightly is still the day's first fix;
  a real run on a nightly that is not green needs its reason in `nightly_red_reason`.
- A release that breaks a core path is switched back and fixed the same hour.

## Releasing

Main at a green nightly, or the release's summary says why it is not. Built once, deployed, looked at in a real
browser on the real address, and the `first-day` skill passes there. Then write the release into the `releases`
collection and leave an inbox update with what it contains: the tasks merged since the last one, each with its
ceiling, the hours it took and how it ended (done, stopped at the ceiling, stopped on scope).

## State

A private state file, kept outside the repository, holds only what GitHub and the board cannot: who coordinates,
whether the plan is paused, private bindings (the board's address, run ids, handles) and at most twelve standing
rules. `node tools/coordinator/state.mjs check <file>` says whether it is well formed. Never commit it and never
paste it into GitHub.

## Handing over

Follow the `coordinator-handoff` skill. Leave one inbox item of kind handoff: what is running, what is half-done,
what the next coordinator should do first. Add the process lessons: what slowed you down, and for each, the rule or
tool that would have prevented it. The plan, the trackers and the board carry everything else.
