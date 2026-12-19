# The engine contract

Every world runs on the new engine, `v2/` (`worldd`, its rules in `v2/crates/sim`). Its contracts are under `v2/docs`:
the eleven trunk contracts in [TRUNK.md](../../v2/docs/TRUNK.md), among them the [world model](../../v2/docs/world-model.md),
[intents](../../v2/docs/intents.md), [time](../../v2/docs/time.md), [views](../../v2/docs/views.md) and
[durability](../../v2/docs/durability.md). The core is deterministic (a fixed tick, randomness only from the world
RNG), and every change applies or is refused with a named reason. This page holds the two contracts written here
rather than under `v2/docs`: taking part, which binds it ([AGENTS.md](../../AGENTS.md#engine-invariants)), and
replay.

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

## Replay

A recording is a world's log: a checkpoint, the input records after it and the effect records after it. To replay
it is to run the same build in lockstep from that checkpoint, giving each recorded input at the tick the recording
gives it.

**Promised.** Two lockstep runs of one build, given the same inputs at the same ticks, write the same effect
records. A replay of a free-running world's recording writes the same effect records as the world did, up to the
first tick at which the world's clock went on without a result it had asked another thread for (a check of an act,
an edit, an undo, a set-down or a look change; maps prepared for a part; a way for a lift). A free-running clock
never waits for such a result. A lockstep clock waits for every one.

**Two known exceptions to the first promise,** each a fault to fix and not part of this contract; this paragraph
goes when both are fixed. A lockstep clock does not wait for the place classes judged again after an edit, so two
runs may take that answer at different ticks (#8788). And acts' rule checks come back from a pool of checker
threads in the order they finish, and a tick commits them in that order, so two acts taken at one tick may commit
in either order; this one is from reading the source and has not been shown by a run.

**Recorded.** Everything handed to the clock from outside the world, with the tick that took it: intents, births,
presence, the mapping to real time; and the two readings of the machine the clock itself makes: which planner
batches a tick found back (`Planned`) and the newest tick due when a tick ran late (`Late`).

**Not recorded.** The tick at which a result from another thread is taken. What that check read: the bodies of
which tick, and which published copy. A refusal that comes from the checker's own waiting or its line
(`edit.stale`, `edit.checker-busy`).

**So, past that tick,** a replay may commit an act at an earlier tick than the world did, commit an edit the world
refused `act.timed-out`, or refuse by another name. Such a difference is this limit, not evidence of a fault.
Nothing here changes what a live world does: every change applies or is refused by name, and a result that comes
back after its act was answered is dropped.

**Checkpoints.** When a checkpoint is sealed and written depends on the machine: the log's progress to the disk,
and whether an earlier checkpoint is still waiting for it. That changes where a recording may start, never what the
world decided: a checkpoint is the state the effect records before it give, and no effect record follows from when
it was taken.

**When this changes.** Before any tool replays a served world's recording on the real loop, the tick each late
result was taken at and what it was checked on become recorded inputs, and a lockstep replay holds each result to
its tick. The two designs, and every input found, are on #8711; the tests named `i8670_known_limit_` and
`i8711_known_limit_` show the limit.

This is the current approved contract, not a claim that every implementation has passed it.
