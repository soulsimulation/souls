# Group builds V2: preserved extensions

This is the linked backlog beyond the [current V1 contract](group-builds-v1.md), under #5733/#5879. Items below
are desired behavior, not implemented guarantees or cancelled goals. Each says what is wanted and where to resume.
Preserve original branches, tests and failures; do not delete or relabel them to pass V1. Evidence lives on the
pull requests and issues named here. A new bounded task and a current-source applicability check precede
resumption; none of these items grants merge or release authority.

## Arbitrary immediate Leave

Desired: a member can depart at any point, with immediate ordinary movement and continuous support for everybody
remaining, rather than waiting for a construction operation checkpoint. The preserved test-only RED
`v2/crates/worldd/src/engine/turning.rs::nonfinal_leave_during_actual_turn_releases_walking_without_losing_support`
admits a real Turn with vertices remaining: Leave succeeds and support survives, but the part stays carried and
ordinary walking does not resume. It is evidence of an actual movement ownership failure, not an injected track.

Resume from #5851 and the current `v2/crates/worldd/src/{engine/turning.rs,steps.rs,answers.rs}` and the existing
controller ownership/cancellation path. The reviewed #6029 repair addresses the ordinary movement-ownership
failure, with Turn controls and ordinary Walk after release; the necessary final holder remains engaged. Broader
trajectory safety, including main's #6100 retake counterexample, is not proved by that repair. Construction
avoidance does not retire an ordinary-command safety defect. Before a new repair, specify the exact general
activity/entry boundary, files, physical checkpoint/recovery behavior and cost. Preserve stronger existing
immediate-release cases.

## Stronger automatic and exact recovery

Desired: broader automatic recovery after disruption and, where useful, exact interrupted animation continuation.
The V1 restart checks are
`v2/crates/worldd/tests/pending_map_restart.rs::{pending_landing_kill_reopens_the_actual_durable_world,
pending_landing_exact_request_is_not_readmitted_after_restart}` and
`v2/crates/worldd/tests/edit_served/member_steps.rs::one_beam_resumes_after_restart_without_another_join`; they
do not establish arbitrary exact recovery. The alignment-specific
`a1_v1_recorded_west_second_feed_first_leg_recovers_after_restart` is unproved: interruption and recovery at that
alignment remain open, and their cause has not been isolated.

Resume from #5851 and #5899, which retain the interruption/recovery findings, with a concrete failing physical
boundary and supported recovery, preserving request authority, identities, valid geometry/support and
exactly-once effects. No save editing or restart loops.

## Strict contact and transition polish

Desired: stricter hand contact and smooth transitions beyond V1's accepted modest imperfections. #5997 keeps the
strict non-rack hand-jump diagnostics as deferred; its approved cosmetic left/right assignment keeps native
targets authoritative and is not a strict-contact pass. The #5988 clip is earlier-page evidence, not current-page
or full-build proof. #5736, #5437 and #5648 retain the related page work.

Resume against the current native, page and plan revisions with a focused visible defect and a proportional uncut
real-speed review. Preserve strict diagnostics and original failures; safety findings require native tests. Do
not introduce a general certification framework or require historical footage reconstruction.

## Broader stock layouts, routes and alternative methods

Desired: use broader material layouts and supported alternative construction paths beyond prepared V1 staging.
Only broader arbitrary layouts and method discovery are deferred. The preserved four-place RED
`v2/crates/worldd/tests/edit_served/member_bay.rs::a1_v1_right_low_beam_four_place_prefix_after_four_joins`
reaches three of four placements, then refuses `4064 mm` against `3743 mm`; preserve the full prefix with both
held frames and the seated left beam. The original refusal remains a negative control; a prepared-site positive
does not make that approach legal. Stock selection is a demonstrated contributor to later failures of the
family, not a complete diagnosis.

Resume from #5734 and #5737, after the V1 gate passes, from a specific stock/route counterexample. Reuse
authored order, staging, approaches and material assignments first. Any small general binding needs meaning,
validation, ownership and cost before code. No blind playback, kind-specific engine rule or speculative planner
framework.

## Agent/God Mode authoring and on-building plan storage

Desired: an agent or creator authors a plan and stores it on the building rather than only in a kind revision.
#5737 and [group builds](group-builds.md#presets-and-how-the-system-grows) preserve the parameterized maker and
the separation of kind data, plan data, moves, join authority and runner. No implementation of these
authoring/storage extensions is claimed. Resume with a bounded authoring/storage contract, explicit ownership and
validated plan data; retain physical admission at execution. Static validation cannot promise success after the
world changes.

## Stairs and upper floors

Desired: carry and seat real stairs, walk their route, then supply parts to true upper floors. #5849's approved
stair work, #5521 carry, #5601 seating and #5473 route retain their original acceptance; #5434 retains
upper-floor supply. V1's flat-site/working-height scope parks completion of these capabilities, not independently
useful safety fixes. #5858 remains required for actual executed controller-step support; its certificate alone or
safe endpoints do not prove a consumer. #5995's general request/Stop service also remains required.

Resume after checking the current carry geometry, seating, route and client ownership dependencies and
publishing a bounded capability task. Preserve support, reach, headroom, collision and escape. Do not infer an
upper-floor supply method from a ground-reachable deck or a route from a seated stair.

## Disassembly, simultaneous crews and uneven terrain

Desired: dismantle through admitted reverse operations, returning the same material identities; run several
working crews safely; build on explicitly supported uneven sites. #5453 is the known reverse-operation foundation;
#5733/#5734 retain the later runner ambitions. No automated disassembly, multi-crew execution or uneven terrain
is claimed here. Resume each as a separate bounded capability after current source/dependency research, with
real support, ownership and interference checks. Keep V1's one working crew plus real holders and prepared-site
prerequisites until the applicable extension is proved.

## Unattended standing storage

Desired: a storage stand supplies actual authored physical support for an upright part after every Soul leaves.
A stand that holds frames is storage, not an assembly: the structure rule on main is unchanged (an assembly is a
kind whose places admit a standing kind and a bearing one; tracker #6392, decision 6).
[#6137](https://github.com/soulsimulation/soulsimulation/issues/6137) retains the original seating and N19 fixtures and
their failing CI. Drawn storage geometry alone does not establish the engine's support facts. Resume with a
bounded general support contract, real contacts and stability, admitted removal/return, restart and unsupported
negative controls. Do not exempt a kind from Structure checks or invent holders.
