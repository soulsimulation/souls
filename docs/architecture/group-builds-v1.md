# Group builds V1: authored plans, continuous safety, valid restart

Current owner contract, refined 4 December 2026 under [#5879](https://github.com/soulsimulation/soulsimulation/issues/5879)
and [#5733](https://github.com/soulsimulation/soulsimulation/issues/5733); its gate is the one the lane tracker
[#6392](https://github.com/soulsimulation/soulsimulation/issues/6392) set on 6 December. This is the current acceptance for
[group builds](group-builds.md), not evidence that the runner has passed it. Earlier requirements and proof
remain historical records; deferred behavior has a [resumable V2 backlog](group-builds-v2.md).

## Supported delivery

Souls join once; the deterministic world executes authored plan data through kind-independent physical moves.
V1 supports prepared flat sites with staged materials, clear approaches, reachable working heights, one working
crew plus holders, and real parts and connections. Progress comes from authoritative world state, never a second
completion checklist. The engine need not discover every possible construction path or run a Soul's mind.

Plans may author order, staging, approaches and material assignments. Reuse existing fields and interfaces first.
Any necessary small general field or binding must specify its meaning, validation, ownership and cost on the task
before implementation. No procedure framework, kind or actor IDs in engine code, test-only coordinator steps,
blind playback or universal planner is authorized. Parts and connections retain their identities. A parameterized
plan maker suffices; agent and God Mode authoring and on-building storage remain V2.

The gate uses one 13-place bay. The contract also calls for nightly coverage of a 25-place
two-bay plan without a stair, 31 places in three adjacent bays and a 23-place asymmetric layout.
Count a variation as exercised only with a matching run and test result. Record the exact plan revision,
part count, working heights and site and material prerequisites. Keep previous revisions and conformance
supplements. An omitted required place is incomplete. A supported raised deck alone establishes neither
access to the deck nor delivery to an upper floor.

## Safety and departure

Actual support and collision checks remain binding continuously throughout executed motion, as do ownership,
consent, admission, body exclusion and escape. No passage through fixed geometry, unsupported loads, burial,
teleport, fabricated holders, weakened reach/support tolerance or second movement path is permitted.

Leave is always accepted. Joined construction may keep departure pending until the next physically safe
**operation checkpoint**, through general activity/entry semantics. It may not wait for the entire building or
release a member merely at animation end while support still depends on that member. A stalled operation needs
explicit tested safe recovery or abort. Reuse pending leave, lowering, movement ownership and receipts; preserve
already stronger behavior. Ordinary carry and unrelated activities and commands keep their existing semantics.
The exact policy boundary, affected files and estimate must amend the task before implementation; this contract
prescribes no new policy field or API.

A changed site, missing material, departure or misplaced part may cause a named safe pause with demonstrated
recovery through supported actions after prerequisites are restored. Distinguish an invalid operation, a blocked
proposed approach, a missing supported method, and missing materials, members or site prerequisites. Prepared
authored staging is legitimate. Arbitrary immediate departure and guaranteed automatic recovery remain V2.

Check which turn paths ordinary commands and construction can reach. The turn guards in #7881
and the joint crew and load step in #7886 cover specific failures from #5851 and #6300. Keep the
request service during overdue ticks (#6018) and verify support on the actual controller steps
even when a step crosses an authored vertex (#5858). See `check_track_support` in
[turning.rs](../../v2/crates/worldd/src/engine/turning.rs). Endpoint checks alone are insufficient.

## Restart and recovery

Restart must preserve identities, valid support, bodies, geometry/map agreement, pending authority and
exactly-once effects. Exact animation continuation is not required. Admitted return to a checkpoint or a named
pause with demonstrated recovery is acceptable. No save editing, teleport, wipe or restart loop counts as recovery.
Distinguish clean restart, interrupted operation and crash replay; none proves every other case.

Keep the pending landing checks in [pending_map_restart.rs](../../v2/crates/worldd/tests/pending_map_restart.rs)
and `member_frame_restarts_after_the_lay_without_another_join` in
[member_part.rs](../../v2/crates/worldd/tests/edit_served/member_part.rs). The latter restarts after a
frame is set down, before the raise. Preserve the separate beam requirement recorded as
`one_beam_resumes_after_restart_without_another_join` and the twenty settled-daemon no-displacement
observations where their source still applies. A frame restart alone cannot establish beam recovery.
Focus additional checks on meaningful placement and commit boundaries. Fix observed crashes rather
than using restart as a build step.

## Visual acceptance

Bodies, parts, movement and contacts must be truthful. Modest pose, hand-gap, ordering and blend imperfections
are accepted. #5997's approved current-sample cosmetic left/right assignment is permitted; native contact targets
remain authoritative. Preserve strict diagnostics and historical failures as deferred evidence; never turn them green
by relabelling them or deleting their history. Actual safety concerns become focused native tests.

Keep affected tests, typecheck, build and bundle checks, with proportional uncut real-speed review on the current
page. Reuse native, page, plan and film evidence across lanes; do not require eight separate films, continuous-time
certification, exhaustive historical reconstruction or a bespoke proof framework. Earlier page film cannot prove
later behavior. The historical #5988 clip is not current-page or full-build proof (see [V2](group-builds-v2.md)).

## Delivery and evidence

The gate is the one the lane tracker #6392 set. It replaces the six-build, two-runs-each acceptance of 4 December.

- **Pull-request CI** covers the four one-part tests, the no-load control and two whole builds,
  the five-part timber shade and the 13-place bay.
- **Nightly runs** should cover the 25-, 23- and 31-place builds. These remain outside the pull-request gate.
- **Live proof** requires a fresh flat world on soul.game. A god places the 13-place plan and its parts.
  Four Souls, each driven by a real agent through the released client, join once and later leave.
  All 13 places are filled with their 24 joints, with no restart and no creator edit after the first join,
  twice on two fresh sites. The timber shade is built the same way once. One uncut, real-speed clip of the second pass is taken from the page.

Reduce a failing build to one operation first. Record the pull request, CI run and named test result
for each case. Static validation alone cannot demonstrate execution. The ordinary carry issues #6300
and #5851 have their own regression coverage. Preserve the physical checks above on every path.
Any change to an inappropriate test requires the revised contract and [V2](group-builds-v2.md)
preservation. Keep earlier failures visible. This contract grants no merge or release authority.
