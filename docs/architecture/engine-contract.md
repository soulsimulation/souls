# The engine contract

Every world runs on the new engine, `v2/` (`worldd`, its rules in `v2/crates/sim`). Its contracts are under `v2/docs`:
the eleven trunk contracts in [TRUNK.md](../../v2/docs/TRUNK.md), among them the [world model](../../v2/docs/world-model.md),
[intents](../../v2/docs/intents.md), [time](../../v2/docs/time.md), [views](../../v2/docs/views.md) and
[durability](../../v2/docs/durability.md). The core is deterministic (a fixed tick, randomness only from the world
RNG), and every change applies or is refused with a named reason. This page holds the one contract written here
rather than under `v2/docs`: taking part, which binds it ([AGENTS.md](../../AGENTS.md#engine-invariants)).

## Taking part in an activity

Taking part is a fifth order, alongside ranked fallbacks, a held stance, follow and standing in a queue.
A Soul that joins a started activity asks for that activity's moves until it leaves. Each move the world gives it
names its join as the cause. The world runs the entry's listed steps, never a Soul's mind.

Leave is always accepted. Joined construction may keep departure pending until the next physically safe
**operation** checkpoint through general activity/entry semantics. It cannot wait for the entire building or
release a member merely because an animation ended while support still depends on that member. A stalled
operation needs explicit tested safe recovery or abort. The exact implementation boundary, files and cost must
be specified on the task before code; this contract invents no policy field or API. Reuse pending leave,
lowering, movement ownership and receipts, preserving already stronger behavior. Ordinary carry and unrelated
activities and commands retain their existing semantics: loads remain supported, with final-holder safe lowering
before automatic release and a visible reason if lowering is blocked. No holder is fabricated.

Continuous actual support, fixed-geometry collision, admission, ownership, consent, body exclusion and escape
remain required throughout executed motion. No load passes through fixed geometry or is seated or lowered onto
a Soul. [V1 acceptance](group-builds-v1.md) permits named safe pauses only with demonstrated recovery through
supported actions. Progress comes from actual parts, connections, memberships and support. Restart must preserve
identities, bodies, valid support, geometry/map agreement, pending authority and exactly-once effects. Exact
animation continuation is not required: admitted return to a checkpoint or a named pause with demonstrated
recovery is acceptable. No save editing or restart loop counts as recovery. See [group builds](group-builds.md),
[intent rule 5](../../v2/docs/intents.md) and the [preserved V2 backlog](group-builds-v2.md).

This is the current approved contract, not a claim that every implementation has passed it.
