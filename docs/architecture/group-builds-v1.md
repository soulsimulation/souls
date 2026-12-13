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

The supported variations are 13-place one bay, 25-place two bays without a stair, 31-place three adjacent bays,
and a 23-place asymmetric configuration. The 13-place bay is the gate; the others are nightly tests (see
[delivery](#delivery-and-evidence)). Exact plan revisions, part counts, working heights and site/material
prerequisites belong in the evidence. Keep old revision bytes and conformance supplements; an omitted required place is incomplete.
A supported raised deck does not imply access to it or supplying a true upper floor.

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

#5851 requires an applicability audit: determine which Turn defects construction can avoid and which remain
reachable through ordinary commands. The changed construction policy neither automatically retires #5851 nor
authorizes an obsolete policy repair. #5995's general request/Stop service remains required. #5858's support
consumer must judge actual executed controller steps, including steps crossing authored vertices; endpoint
checks alone are insufficient. These safety obligations are not waived by the narrower completion scope.

## Restart and recovery

Restart must preserve identities, valid support, bodies, geometry/map agreement, pending authority and
exactly-once effects. Exact animation continuation is not required. Admitted return to a checkpoint or a named
pause with demonstrated recovery is acceptable. No save editing, teleport, wipe or restart loop counts as recovery.
Distinguish clean restart, interrupted operation and crash replay; none proves every other case.

Retain the current-source tests `pending_landing_kill_reopens_the_actual_durable_world`,
`pending_landing_exact_request_is_not_readmitted_after_restart` and
`one_beam_resumes_after_restart_without_another_join`, plus the twenty settled-daemon no-displacement evidence
where source applicability holds. Focus remaining restart proof on meaningful rack placement/commit boundaries;
no exhaustive crash programme is required. Fix observed crash causes rather than using restart as a build step.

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

- **In pull-request CI:** the four one-part tests, the no-load control, the timber shade (five parts, not a rack)
  and one 13-place build. The 13-place bay is the one whole build in pull-request CI.
- **Nightly:** the 25-, 23- and 31-place builds. They are tests, not gates.
- **Done:** on soul.game, in a fresh flat world, a god places the 13-place plan and its parts; four Souls, each
  driven by a real agent through the released client, join once and later leave. All 13 places are filled with
  their 24 joints, with no restart and no creator edit after the first join, twice, on two fresh sites. The
  timber shade is built the same way once. One uncut, real-speed clip of the second pass is taken from the page.

A whole build is never the debugging loop: a failing build is cut down to a one-part test first. Static checking
is not execution. Proof is `ci` on the pull request and the named test's line in its log. Carry safety (#6300)
and turn guards (#5851) are defects in every ordinary carry; they are fixed after the engine work, and do not gate
this delivery. Changing an inappropriate test requires the revised contract and [V2](group-builds-v2.md)
preservation, not silent weakening or deletion. This contract grants no merge or release authority.
