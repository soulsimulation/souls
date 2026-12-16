# Group builds: a Soul joins once, the world runs the steps

A Soul chooses to join. The world uses the plan and the members' capabilities to coordinate the work.
Follow [#6392](https://github.com/soulsimulation/soulsimulation/issues/6392) for current work and
[#6499](https://github.com/soulsimulation/soulsimulation/issues/6499) for the independent-agent demonstration.
The original design discussion is in #5733.

The [current V1 contract](group-builds-v1.md), refined by the owner on 4 December 2026, defines the first
delivery: varied authored plans on prepared flat sites, staged materials, one working crew plus holders,
continuous physical safety and valid recoverable restart. It is acceptance, not proof of implementation.
The [linked V2 backlog](group-builds-v2.md) preserves deferred behavior, failures and resumption prerequisites.

**Terms.** A *plan* is a list of places, the part each place takes and what it joins to. A *crew* is the Souls
holding one part. A *member* is a Soul that joined an activity. A *member step* is the world running a listed step
for a member with no further command from it. The *runner* is the piece of the world that picks the next place and
runs its steps.

## The rule

A Soul's agent chooses what to take part in. It does not have to choose each obvious step of a choreography.

- **Taking part is an order, like follow.** A Soul that joins a started activity asks for that activity's moves
  until it leaves. Each move names its join as the cause. Leave is always accepted. Joined construction may keep
  it pending until the next physically safe operation checkpoint through general activity/entry semantics, not
  whole-building completion or an animation end while support still depends on the member. A stalled operation
  needs tested safe recovery or abort. Specify the exact boundary, files and cost before implementation; no new
  policy field or API is prescribed. Ordinary carry and unrelated activities and commands keep their existing
  semantics, including final-holder safe lowering, automatic release and visible blocked-lowering reasons.
  Reuse pending leave, lowering, movement ownership and receipts; never invent a remaining holder.
- The world still never runs a Soul's mind. Whether to join, when to leave and what to say stay the agent's.
- The single moves (take, lift, carry, put, raise, lower, hold, set down) stay as commands a Soul can send itself.
  Free building and moving furniture use the same machinery as a world-run build.

## Three layers

1. **Moves.** In `v2/crates/worldd/src/{assembly.rs, engine.rs, engine/raise.rs}` and
   `v2/crates/sim/src/activity/carry/`. They name no kind. A kind's entry states its grips, crew sizes, joints and
   how it goes in.
2. **Taking part.** The order above.
3. **The runner's V1 contract.** Read which places can be filled now; follow the plan's authored order, staging,
   approaches and material assignments using existing interfaces, with any necessary binding specified before
   code; pick the members the part's entry asks for and run layer 1's moves. On refusal preserve support and say
   why. Continue only through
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

For a pickup, `build_stations` in [steps.rs](../../v2/crates/worldd/src/steps.rs) reads the plan,
available stock and free members. Part entries describe working positions. The runner can look for a
nearby clear point for an idle member who blocks the operation. That local search cannot establish that
the entire build will fit. The assembly checks in [assembly.rs](../../v2/crates/worldd/src/assembly.rs)
determine where a crew can seat a part and where to feed it from (`ADMITTED_AT` and `fed_from`).

## Presets, and how the system grows

| To add | It takes |
|---|---|
| A building from the same parts | A new plan. Data only. |
| A part that is carried, put in and joined (a wall panel, a rafter, a door) | A new kind entry with its grips, joints and how it goes in. Data only. |
| A group action with no parts (a meal, a game, a dance, a speaker's turn) | The same member step, listing moves in place of parts. |
| A new kind of move (hand a part up a floor, receive from above, cut, tie) | Engine work: one task per move, each with its own small test. |

**Authoring.** A plan is a kind definition. A creator can define new construction kinds in a running
world. The served test [live_custom_plan_carries_and_seats_first_part](../../v2/crates/worldd/tests/edit_served/defined_assembly.rs)
checks the first placement after a definition. Drawing a plan in God Mode and storing it directly on a
building remain separate [extensions](group-builds-v2.md#agentgod-mode-authoring-and-on-building-plan-storage).

A plan may state ordering, staging, approaches and material assignments, using
existing fields first. Static validation checks applicable conditions; the world still checks support, reach, access and body exclusion against current state at each
operation. Validation is not a promise of whole-future feasibility in a mutable world. Keep kind data, plan data,
general moves, join authority and runner separate so later plan storage can change without replacing these layers.
Any necessary small general binding needs its meaning, validation, ownership and cost specified before code;
this does not authorize a new procedure framework or universal planner.
Parts and connections retain their identities; a completed building is not collapsed into decoration.

## What another activity gets

The group-build work is the first group activity made from general blocks; nothing in the engine names a rack.
What it brings to any other group activity (from the lane tracker #6392). This says what is wanted, not what has
landed; the runner switches on only for an entry that asks for it:

- **Member steps.** An entry says `state.member_steps`: `moves` or `assembly`. A Soul joins once; the world walks
  each member to its place, faces it, starts the activity when the roles are filled, and names the join as the
  cause of every move. The no-load control runs a wave with it.
- **A parent whose members authorise child activities.**
- **Leave that completes when it is safe**, kept across a restart and answered once.
- **Exact arrival at a station** for a follower, as an internal profile of Follow.
- **Contacts published by the world and drawn by the page**: two hands on a grip, by entry data.
- **Assembly, place, join point, holder**: a plan is a kind entry with places and joins. The timber shade proves it
  on parts that are not a rack.
- **The walk map stays true when things move.**

The author chooses the order and the part definitions. Stock can be staged explicitly or proposed by
[layoutStock](../../tools/playtest/rack-bay/layout-stock.mjs) for open, flat ground. The served bay test
uses prepared stock. A generated layout still needs execution checks for pickup, approach and seating.

## Hard rules, and what is relaxed for now

Hard: a part is never left unsupported; nobody and no load passes through walls or fixed things; a part is never
seated or lowered onto a Soul, and nobody is built in. No task loosens these to pass.

Members of the same activity may come close to one another and their own load. Report that proximity rather
than fail it; this does not relax support, fixed-geometry collision, landing body exclusion or escape.

V1 permits modest visual imperfections while the page follows authoritative positions and contacts. The
current-sample cosmetic left/right assignment approved under #5997 is permitted; native contact targets remain
authoritative. Keep hand-gap and transition diagnostics; universal five-centimetre/no-pop polish is deferred,
not passed. This does not
relax physical support, fixed collision, body exclusion, consent or admission.

## Limits

- The set of moves is closed and grows one task at a time.
- Members are interchangeable: the world picks who carries what.
- A building needs a plan before it is built.
- One crew works at a time at first; holders keep holding.
- Each plan is a kind with a revision today. Buildings drawn on the spot need plans stored on the building.

## How work here is tested

Start with the smallest joined crew, one loose part and one empty place. Isolate a failed operation
there before running a whole build again. The served tests exercise different parts of the contract.

| Served test | What it checks |
|---|---|
| [No load](../../v2/crates/worldd/tests/edit_served/member_unloaded.rs) | Members take their places and wave on their joins. |
| [Single bay](../../v2/crates/worldd/tests/edit_served/member_bay.rs) | Four joins, 13 places and 24 joints on the prepared site. |
| [Timber shade](../../v2/crates/worldd/tests/edit_served/member_shade.rs) | Four joins, five places and six joints on `mars:shade_site`. |

These use controlled inputs. The [live demonstration](group-builds-v1.md#delivery-and-evidence)
requires four independently controlled Souls on the released client.

Restart safety is required during construction, held loads and pending commits or leaves. Identities, valid
support, bodies, geometry/map agreement, pending authority and exactly-once effects must survive. Exact animation
continuation is not required; admitted return to a checkpoint or a named pause with demonstrated recovery is
acceptable. No save editing or restart loop counts. Retain applicable current-source restart tests and the
settled-daemon no-displacement evidence; focus additional proof on meaningful placement/commit boundaries.
See the [V1 delivery and evidence requirements](group-builds-v1.md#delivery-and-evidence).

## Historical checkpoint (2 December 2026)

The following records the earlier tranche, not current V1 acceptance or current-head proof. The
[V1 contract](group-builds-v1.md) defines current acceptance; the [V2 backlog](group-builds-v2.md) retains parked extensions.

- At that checkpoint, one test script on main built all 26 parts of the two-bay plan through the moves
  (`v2/crates/worldd/tests/edit_served/two_bays.rs`). This was scripted move evidence, not joined-runner evidence.
- In progress under #5733: the member step and the runner (#5734); the walk map staying true when parts move
  (#5735); hands drawn from the world's contacts (#5736); plans as data, the plan check and the build film (#5737).
- After those: Souls joining on the real site with live agents, the stair, take-down, several crews at once; then
  handing parts up a floor (#5434), plans drawn in God Mode, and plans stored on the building.
