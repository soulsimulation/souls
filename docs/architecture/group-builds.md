# Group builds: a Soul joins once, the world runs the steps

How Souls build together, and how the same machinery serves any group action. Decided with the maintainer on
2 December 2026; tracked in #5733 (tasks #5734 to #5737). This page says where the design stands and where it is
going. Code wins over this page; fix it when you find it wrong.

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
   for; run the step chain with layer 1's moves; on a refusal set the part down, say why, and try another place.

## What the engine decides, and what it does not

The engine does not design, and it does not plan ahead. Before each step it asks two questions it can answer:

- Can this place be filled now? (The support rule, `v2/crates/sim/src/structure`.)
- Would this seating shut a Soul in or come down on one? (`edit.would-cut-off`.) A member in the way is stepped
  clear first. For anyone else the world waits, says who, and tries another place.

The order of a build is the plan's numbering, chosen by its author. The runner keeps no position in a script:
after a refusal, a member leaving, a restart or a misplaced part it reads the world again and carries on.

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

**Who writes a plan.** Today a person writes a kind's entry. Next, a plan maker turns a short description into a
plan. Later a creator draws one in God Mode, and later still a Soul's agent may propose one. All use the same plan
data. The plan check tells any author whether the engine can build what they drew: that an order exists under the
support rule, that every place can be reached, that nobody inside is shut in on the way, and that each next part
can still be carried to its place. The runner reads a plan through one function, so a plan can move from a kind's
entry to the building itself without touching the runner.

## Hard rules, and what is relaxed for now

Hard: a part is never left unsupported; nobody and no load passes through walls or fixed things; a part is never
seated or lowered onto a Soul, and nobody is built in. No task loosens these to pass.

Relaxed for now: how close members of one activity come to each other and to their own load. This is a check
before a step, so it can be tightened later without changing how builds are represented.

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

## Where it stands (2 December 2026)

- On main, one test script builds all 26 parts of the two-bay plan through the moves
  (`v2/crates/worldd/tests/edit_served/two_bays.rs`). The world does not yet run a step for a member.
- In progress under #5733: the member step and the runner (#5734); the walk map staying true when parts move
  (#5735); hands drawn from the world's contacts (#5736); plans as data, the plan check and the build film (#5737).
- After those: Souls joining on the real site with live agents, the stair, take-down, several crews at once; then
  handing parts up a floor (#5434), plans drawn in God Mode, and plans stored on the building.
