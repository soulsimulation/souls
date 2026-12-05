# Group builds V1: supported sites, varied plans, safe persistence

Owner-approved scope, 3 December 2026: [decision and coordinator handoff #5879](https://github.com/soulsimulation/souls/issues/5879),
under [the rack-build tranche #5733](https://github.com/soulsimulation/souls/issues/5733).
This page narrows the first delivery described in [group builds](group-builds.md). It supersedes that page's
unconditional recovery/completion claims and the former requirement to build the stair before V1. It records
acceptance, not a claim that the implementation has passed it. Current evidence stays on the task issues and PRs.

## What V1 delivers

A Soul joins once. The world executes the author's plan through the existing moves; the Soul's agent decides
whether to join or leave, not each obvious construction step. One crew works at a time while existing holders
keep holding. The world never runs a Soul's mind.

V1 supports prepared flat sites, staged materials, clear approaches and heights reachable through existing
supported operations. A plan may state its order, staging and approach information. The engine checks each
operation against the current world. It does not need a new planner, stand-point search or a promise that a
previously approved plan can finish regardless of later changes.

The supported family includes one bay, two bays without a stair, three adjacent bays, and an asymmetric
configuration with a partial deck or roof. Each must satisfy actual support, reach and construction access.
These are variations in plan data using the same runner, not separate engine mechanisms. Retain the existing
non-rack control. Three adjacent bays do not imply three storeys: supplying upper floors needs additional moves.
A raised deck at a supported working height does not imply that access to that deck is included.

Publish the exact plan revisions, required part counts, working heights and site prerequisites. All required
places must be filled; an omitted stair is not a completed part. Preserve old plan revision bytes and their
evidence. New or changed kind revisions still require conformance supplements.

## Safety and interruption

Authoritative support, fixed-geometry collision, ownership, consent, admission, body exclusion and escape
remain binding. No floating unsupported stair, passage through solids, fabricated holder, teleport or respawn
is a V1 shortcut. The page observes authoritative movement and contacts rather than supplying a second path.

Leave is always accepted. Other members leave immediately; the last physical holder of an unbraced standing
part or carried load, with nobody to take over, remains engaged until safe lowering finishes, then is released
where it stands. If lowering is blocked, the actual reason remains visible. No part is abandoned unsupported.

A changed site, departure, missing material or misplaced part may cause a named safe pause. Guaranteed
autonomous repair and completion after arbitrary interference is deferred. A pause must have a demonstrated
valid recovery through supported actions after its prerequisites are restored, without an unexplained permanent
body lock. Wiping the world, editing a save, teleporting or repeatedly restarting is not recovery.

The runner still derives progress from actual parts, connections, memberships and support. Authored choreography
does not authorize blind playback when world conditions change, or a second checklist that invents completion.

## Restart safety is required now

Restarting during construction must preserve a valid, recoverable world. Authoritative geometry, the walk map,
parts, connections, body positions, physical holds, memberships and pending commands must agree after recovery.
Runtime creation and movement must agree with startup reconstruction. Recovery must not duplicate effects,
lose material, move a body to repair an inconsistency or leave an irreversible invalid partial structure.

Prove restart behavior at meaningful physical boundaries, including held loads and pending commits or leaves.
Continue automatically where supported, or enter a named safe pause with a tested recovery path. Retain task 2's
twenty-restart/no-displacement acceptance. State separately whether evidence covers clean restarts, interrupted
operations or crash replay; a clean restart does not establish every crash case.

Restarts are not a normal construction-recovery mechanism. Fix causes of crashes or defects that require a
restart. Deliberately forced restart tests do not establish that deployed engines crash frequently. Distinguish
test restarts, deployment restarts and unexpected failures; investigate actual repeated failures when observed.

## Visual acceptance

Modest hand/pose imperfections, awkward ordering, pauses and imperfect blends are acceptable in V1. Preserve
the contact and transition diagnostics and report residual defects. The universal five-centimetre/no-pop polish
target is deferred, not silently passed by changing a threshold or deleting failing evidence.

Authoritative positions, contacts and support must remain truthful. A rendering defect does not authorize an
illegal world move. Retain affected page tests, the non-rack control and the bundle check. Provide uncut,
real-speed clips of the joined one-bay build and a materially different configuration; use the same two-bay
recording for runner and page proof where possible.

## Acceptance by lane

The current task issue is the detailed contract; its V1 amendment supersedes conflicting older lines.

| Task | Required V1 evidence | Deferred requirement |
|---|---|---|
| [Runner #5734](https://github.com/soulsimulation/souls/issues/5734) | Four small standard-part tests; joined one/two-bay builds; non-rack and no-load controls; safe leave; valid restart and recoverable pauses; ordinary moves unchanged | Stair step, arbitrary stock layouts, guaranteed automatic repair after disruption |
| [Map #5735](https://github.com/soulsimulation/souls/issues/5735) | B1–B7 on supported sites/moves, including twenty restarts with no displacement; creation/movement/startup agreement; no unsafe landing | New advanced movement solely to guarantee recovery on unsupported sites |
| [Page #5736](https://github.com/soulsimulation/souls/issues/5736) | Faithful authoritative state and contacts, diagnostic report, affected tests, non-rack control, bundle check and actual build clip | Universal strict hand-gap and transition perfection |
| [Plans #5737](https://github.com/soulsimulation/souls/issues/5737) | Explicit V1 plans and supplements; checker/maker with refusals; one/two/three-bay and asymmetric runs, two repeats each; share runner evidence | Stair-inclusive full plan, unbounded terrain and upper floors |

Already-passing evidence belongs to its exact source and plan revision. A changed acceptance line or a new plan
is unproved until executed. Static plan validation does not prove successful execution in a mutable world.

## Retained extensions

These are parked improvements, not cancelled goals or completed tasks:

- Stair carry, seating and route: [#5521](https://github.com/soulsimulation/souls/issues/5521),
  [#5601](https://github.com/soulsimulation/souls/issues/5601), [#5473](https://github.com/soulsimulation/souls/issues/5473).
- Multiple storeys and supplying upper floors: [#5434](https://github.com/soulsimulation/souls/issues/5434) and related access work.
- Disassembly and return of the same materials to piles: [#5453](https://github.com/soulsimulation/souls/issues/5453)
  provides the reverse-operation foundation; automation through the runner needs its own bounded follow-up.
- Several simultaneous crews; uneven terrain and broader staging freedom; stronger autonomous recovery.
- Strict hand-contact and transition polish; agent-authored or God Mode plans; plans stored on the building.

Keep their original acceptance, failures, dependencies and resumable work. Preserve independently useful green
safety fixes. A defect reachable in V1 remains required even if a stair or advanced-recovery test exposed it.
For example, [carrier-track support #5858](https://github.com/soulsimulation/souls/issues/5858) is not waived:
either V1 safely refuses the unsupported operation or the necessary support repair remains required.

## Extending V1 without replacing it

Preserve kind data, plan data, general moves, join authority and the runner as separate layers. Parts and
connections keep their identities; the completed building is not collapsed into decoration. Do not hard-code
the two-bay layout, actor identities or test-only stand positions into the engine. A restriction belongs in
explicit admission or preconditions that later work can extend. No speculative framework rewrite is required.

Real-site join/look integration and normal deployment verification remain necessary before declaring production
V1. A local build or clip alone is not that endpoint. The main coordinator/steward retains merge and release
authority; client changes retain their ownership handoffs. Existing numeric lane ceilings remain visible until
explicitly changed, despite the owner's willingness to fund additional well-defined work.
