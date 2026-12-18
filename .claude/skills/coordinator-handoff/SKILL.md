---
name: coordinator-handoff
description: Pause the Souls development coordinator and hand the running agenda to a fresh coordinator in any harness (Claude, Codex, other), or take one over. Use when Gene says to hand off, migrate, switch provider, or that usage is about to run out, or when a takeover prompt names this skill. Not for a first-time orientation; that is the fresh-session starter in docs/process/development-coordinator.md.
---

# Coordinator handoff

A handoff carries state, never rules: the rules live in `AGENTS.md`,
[development-coordinator.md](../../../docs/process/development-coordinator.md), the [constitution](../../../docs/design/constitution.md), the plan issue (#6385) and its linked trackers. Start no new task from the moment the handoff begins.

0. **End your own loop first.** If you run under a self-scheduling loop (a `/loop`, a scheduled wakeup, a cron job
   or a timer that re-sends the coordinator prompt), cancel it now and arm none again; in Claude Code that is
   `ScheduleWakeup` with `stop: true`, then `CronList` and delete what is left. From here only your lanes' and
   background checks' own notifications wake you. A loop left armed wakes the old coordinator after the takeover,
   and two coordinators then write the same plan.
1. **Tell each lane to push and comment.** Send every lane (and the steward): "Handoff. Finish the step you are on,
   start nothing new, push your branch (a WIP commit if needed, never `git stash`) and comment on your issue with
   what is done and the exact next step. Don't stop a declared run between arms: finish or abandon it and say
   which. Then stop." Never cancel CI, a gate or a merge-train run to make the switch
   tidy; it keeps running and the successor reads its result.
2. **Write the state file.** Update the private state file (owner, `paused: true`, bindings for anything still
   running, including a release in flight with its candidate head, receipts and next command, standing rules, `updated_at`) and run `node tools/coordinator/state.mjs check <file>`.
3. **Reconcile both repositories.** Compare the issues with actual merged work, open branches,
   outstanding review findings, required checks and queued jobs. Record the original goal, new
   discoveries, remaining allowance, dependencies and what would justify a change of course.
   Identify the last tested, deployed and independently observed versions separately. Include
   unresolved live proof, motion evidence and gaps, and the owner's pending decisions.
   Prepare the plan checkpoint using `node tools/coordinator/state.mjs checkpoint <file> --agenda 6385`.
   Check the exact public text for privacy before posting it. Leave the private handback on the
   board with the same priorities and stop conditions, bindings for ongoing jobs and process lessons.
4. **Stop.** Confirm nothing is left that re-wakes you (step 0) and no lane is still writing (one that has not stopped is recorded as cut off, with its branch),
   then give the owner the takeover prompt and end the session:

   > You are the Souls development coordinator for #6385. Read AGENTS.md, docs/design/constitution.md
   > and docs/process/development-coordinator.md, starting at “Start or resume”. Reconcile the current
   > plan and trackers with the latest checkpoint, board handback, messages and both repositories.
   > Preserve all holds. Continue only the authorized agenda. If paused, report readiness and wait.

**One writer per worktree.** The successor dispatches only after the previous coordinator and its lanes have
stopped. Two writers never share a worktree, a branch or the state file.
