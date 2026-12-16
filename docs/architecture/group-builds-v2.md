# Group builds V2: preserved extensions

This is the linked backlog beyond the [current V1 contract](group-builds-v1.md), under #5733/#5879. Items below
are desired behavior, not implemented guarantees or cancelled goals. Each says what is wanted and where to resume.
Preserve original branches, tests and failures; do not delete or relabel them to pass V1. Evidence lives on the
pull requests and issues named here. A new bounded task and a current-source applicability check precede
resumption; none of these items grants merge or release authority.

## Arbitrary immediate Leave

Desired: a member can depart at any point, with immediate ordinary movement and continuous support for everybody
remaining, rather than waiting for a construction operation checkpoint. The historical failing case
`v2/crates/worldd/src/engine/turning.rs::nonfinal_leave_during_actual_turn_releases_walking_without_losing_support`
admitted a real turn with vertices remaining. Leave succeeded and support survived, but the part stayed carried
and ordinary walking did not resume. Preserve that failure when comparing later fixes.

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
`v2/crates/worldd/tests/edit_served/member_part.rs::member_frame_restarts_after_the_lay_without_another_join`.
The historical `one_beam_resumes_after_restart_without_another_join` describes separate beam coverage.
Check the matching revision and run before citing it as evidence. The alignment-specific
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
Only broader arbitrary layouts and method discovery are deferred. The historical four-place regression
`v2/crates/worldd/tests/edit_served/member_bay.rs::a1_v1_right_low_beam_four_place_prefix_after_four_joins`
reached three placements and then refused `4064 mm` against `3743 mm`. Preserve the prefix with both
held frames and the seated left beam. The original refusal remains a negative control; a prepared-site positive
does not make that approach legal. Stock selection is a demonstrated contributor to later failures of the
family, not a complete diagnosis.

Use #8144 for generated stock and #8145 for body sizes. Start with a specific approach failure. Reuse
authored order, staging, approaches and material assignments first. Any small general binding needs meaning,
validation, ownership and cost before code. No blind playback, kind-specific engine rule or speculative planner
framework.

## Agent/God Mode authoring and on-building plan storage

Desired: an agent or creator authors a plan and stores it on the building rather than only in a kind revision.
#5737 and [group builds](group-builds.md#presets-and-how-the-system-grows) preserve the parameterized maker and
the separation of kind data, plan data, moves, join authority and runner. A creator can define construction kinds while
the world runs (#8142). The first placement in [defined_assembly.rs](../../v2/crates/worldd/tests/edit_served/defined_assembly.rs)
still uses a kind revision. Direct storage on a building needs its own contract, explicit ownership and
validated plan data; retain physical admission at execution. Static validation cannot promise success after the
world changes.

## Stairs and upper floors

Desired: carry and seat real stairs, walk their route, then supply parts to true upper floors. #5849's approved
stair work, #5521 carry, #5601 seating and #5473 route retain their original acceptance; #5434 retains
upper-floor supply. These extensions can advance independently of the flat-site V1 proof.
Verify support on every executed controller step (#5858), including between valid endpoints. #5995's general request/Stop service also remains required.

Trace route clearance in #8412, the crest in #8426 and the carrying contacts in #8436.
Check the current geometry, seating and client dependencies before changing a shared interface.
Preserve support, reach, headroom, collision and escape. A seated stair still needs a walkable route,
and a deck reachable from the ground still needs a supply test at a true upper floor.

## Disassembly, simultaneous crews and uneven terrain

Desired: dismantle through admitted reverse operations, returning the same material identities; run several
working crews safely and build on explicitly supported uneven sites. #7792 covers structural removal dependencies.
Use #7793 for a joined removal and #7794 for the whole bay. The examples in
[teardown.rs](../../v2/crates/worldd/tests/edit_served/teardown.rs) exercise direct commands.
Verify joined authority, simultaneous work and uneven terrain separately, with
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
