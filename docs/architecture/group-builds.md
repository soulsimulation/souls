# Group builds: a Soul joins once, the world runs the steps

How Souls build together, and how the same machinery serves any group action. Decided with the maintainer on
2 December 2026; tracked in #5733 (tasks #5734 to #5737). This page says where the design stands and where it is
going. Code wins over this page; fix it when you find it wrong.

The [3 December V1 addendum](group-builds-v1.md) defines the approved first delivery: varied plans on prepared
flat sites, one working crew plus holders, supported heights, safe pauses and mandatory restart safety. It
supersedes the earlier stair-inclusive completion target. This is the design contract, not a claim of landed
implementation or completed acceptance; proof belongs to exact source and plan revisions.

**Terms.** A *plan* is a list of places, the part each place takes and what it joins to. A *crew* is the Souls
holding one part. A *member* is a Soul that joined an activity. A *member step* is the world running a listed step
for a member with no further command from it. The *runner* is the piece of the world that picks the next place and
runs its steps.

## The rule

A Soul's agent chooses what to take part in. It does not have to choose each obvious step of a choreography.

- **Taking part is an order, like follow.** A Soul that joins a started activity asks for that activity's moves
  until it leaves. Each move the world gives it names its join as the cause. Leave is always accepted and leaves
  the Soul free where it stands, with any load supported. If it is the last physical holder of an unbraced standing
  part or carried load and nobody can take over, leave safely lowers the part first, then frees the Soul automatically without
  another command. If lowering cannot proceed, the world publishes why; it never invents a remaining holder.
- The world still never runs a Soul's mind. Whether to join, when to leave and what to say stay the agent's.
- The single moves (take, lift, carry, put, raise, lower, hold, set down) stay as commands a Soul can send itself.
  Free building and moving furniture use the same machinery as a world-run build.

## Three layers

1. **Moves.** In `v2/crates/worldd/src/{assembly.rs, engine.rs, engine/raise.rs}` and
   `v2/crates/sim/src/activity/carry/`. They name no kind. A kind's entry states its grips, crew sizes, joints and
   how it goes in.
2. **Taking part.** The order above.
3. **The runner.** For an activity at a plan it repeats: read which places can be filled now; take the first in
   the plan's own order and the nearest loose part that fits; pick as many free members as the part's entry asks
   for; run the step chain with layer 1's moves. On a refusal preserve support and say why. Continue only through
   admitted moves, or enter a named safe pause with a demonstrated recovery through supported actions after
   prerequisites are restored.

## What the engine decides, and what it does not

The engine does not design, and it does not plan ahead. Before each step it asks two questions it can answer:

- Can this place be filled now? (The support rule, `v2/crates/sim/src/structure`.)
- Would this seating shut a Soul in or come down on one? (`edit.would-cut-off`.) A member in the way is stepped
  clear only through an admitted move that preserves support and contacts. Otherwise the world waits, says why,
  and proceeds only when a supported next move is available.

The order of a build is the plan's numbering, chosen by its author. The runner keeps no position in a script:
after a refusal, a member leaving, a restart or a misplaced part it reads the world again. Parts, connections,
memberships and support determine progress, not a second checklist. It continues where supported or pauses
safely with a valid recovery path; arbitrary disruption need not finish automatically.

Where a crew stands is not searched for. The engine works out where a crew must be for a part to be admitted and
where a part is fed from (`assembly.rs`: `ADMITTED_AT`, `fed_from`); anything else is a field of the part kind's
entry, named for what it is.

## Presets, and how the system grows

| To add | It takes |
|---|---|
| A building from the same parts | A new plan. Data only. |
| A part that is carried, put in and joined (a wall panel, a rafter, a door) | A new kind entry with its grips, joints and how it goes in. Data only. |
| A group action with no parts (a meal, a game, a dance, a speaker's turn) | The same member step, listing moves in place of parts. |
| A new kind of move (hand a part up a floor, receive from above, cut, tie) | Engine work: one task per move, each with its own small test. |

**Who writes a plan.** Today a person writes a kind's entry. A parameterized plan maker is sufficient for V1;
natural-language, creator-drawn and agent-proposed plans remain later work.
All use the same plan data. A plan may state ordering, staging and approaches. Static validation checks applicable
conditions; the world still checks support, reach, access and body exclusion against current state at each
operation. Validation is not a promise of whole-future feasibility in a mutable world. Keep kind data, plan data,
general moves, join authority and runner separate so later plan storage can change without replacing these layers.
Parts and connections retain their identities; a completed building is not collapsed into decoration.

## Hard rules, and what is relaxed for now

Hard: a part is never left unsupported; nobody and no load passes through walls or fixed things; a part is never
seated or lowered onto a Soul, and nobody is built in. No task loosens these to pass.

Members of the same activity may come close to one another and their own load. Report that proximity rather
than fail it; this does not relax support, fixed-geometry collision, landing body exclusion or escape.

V1 permits modest visual imperfections while the page follows authoritative positions and contacts. Keep hand
gap and transition diagnostics; universal five-centimetre/no-pop polish is deferred, not passed. This does not
relax physical support, fixed collision, body exclusion, consent or admission.

## Limits

- The set of moves is closed and grows one task at a time.
- Members are interchangeable: the world picks who carries what.
- A building needs a plan before it is built.
- One crew works at a time at first; holders keep holding.
- Each plan is a kind with a revision today. Buildings drawn on the spot need plans stored on the building.

## How work here is tested

One small test per part kind: the fewest joined Souls, one loose part, one empty place, and the part is seated with
no further command. A whole build that fails points at one of these. Progress is never judged by re-running whole
builds. Whole-build tests then cover one bay, a structure that is not a rack, a member leaving, a restart and a
misplaced part.

Restart safety is required during construction, held loads and pending commits or leaves. Restored geometry,
walk map, parts, connections, body positions, holds and pending commands must agree without duplicate effects
or lost material. Continue safely or demonstrate recovery from a named pause using supported actions. Record
clean restart, interrupted-operation and crash-replay evidence separately; no wipe, save edit, teleport or
restart loop counts as recovery. See the [V1 acceptance table](group-builds-v1.md#acceptance-by-lane).

## Historical checkpoint (2 December 2026)

The following records the earlier tranche, not current V1 acceptance or current-head proof. The
[V1 addendum](group-builds-v1.md) retains parked extensions and the revised completion scenarios.

- At that checkpoint, one test script on main built all 26 parts of the two-bay plan through the moves
  (`v2/crates/worldd/tests/edit_served/two_bays.rs`). This was scripted move evidence, not joined-runner evidence.
- In progress under #5733: the member step and the runner (#5734); the walk map staying true when parts move
  (#5735); hands drawn from the world's contacts (#5736); plans as data, the plan check and the build film (#5737).
- After those: Souls joining on the real site with live agents, the stair, take-down, several crews at once; then
  handing parts up a floor (#5434), plans drawn in God Mode, and plans stored on the building.
