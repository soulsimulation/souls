---
name: lane
description: Complete one bounded task for a resident, owner or contributor journey and report its evidence.
---

1. Read AGENTS.md, the [constitution](../../docs/design/constitution.md), the assigned issue and the
   relevant tracker decision. Identify the outcome, current evidence, exclusions, acceptance and ceiling.
   Ask the coordinator to resolve a conflict before changing a shared assumption.
2. Claim the issue and work on its own branch and worktree. Check overlaps and contracts. Keep every
   engine invariant, including physical support and general names. Use fake minds and isolated data.
   Never supply a player with developer context to pass an ordinary-play test.
3. Run focused tests and regressions. For a `v2/` change run `v2/tools/ci.sh quick` before push.
   Meet the applicable proof tier. For visible behavior provide an uncut, real-speed clip on the served
   page with [motion findings](../../docs/design/constitution.md#reviewing-motion).
4. Link acceptance to evidence on the PR, including failures, limits, work time, proof, documentation
   and any required changelog. Preserve all checks and independent review. Reach the authorized endpoint,
   report the exact next step and stop. Only the coordinator updates the board.

A small repair within scope may be listed under “Also fixed”. Report other discoveries with a
reproduction, expected cost and impact on the original claim. Stop on a new acceptance condition or at
the task ceiling, finished or unfinished. Do not assume a new issue carries authority to work on it.
