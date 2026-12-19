# Intents and the protocol

Engine v2 T10 (#2664), contract T10 in [TRUNK.md](TRUNK.md). It fixes the intent envelope, the two ways an intent is
answered, the closed list of orders, and how protocol and checker versions are named. Code:
`v2/crates/replica/src/intents.rs`. Fixtures: `v2/crates/replica/fixtures/intents/` (one per kind, and
`goldens.txt`, their bytes as hex). Checks: `crates/replica/tests/intents.rs` natively and the `intents-goldens` step
of `v2/tools/ci.sh` for the WASM build. Sockets and tokens (I1), checking (I2, I3), receipts and orders at runtime (I4,
B7) and plans and schedules (the client's: I9, R15) are not here.

## The envelope

1. **An intent is what an agent asks; the engine performs the motion.** The zone's writer mints an id for each intent
   it reads, from its own scope (T3 rule 1), and every effect the intent causes names that id as its cause (T6 rule
   6, cause 1). The intent is kept in the log as received, with its id, in an entry body of its own that I4 and K4
   add to T6's schema (T6 rule 3: a new record is a new schema); that is how an order is in the log and survives a
   restart. Words in it are references (T8), never words.
2. **An intent is `{1: actor, 2: verb, 3: target, 4: parameters, 5: sequence, 6: basis, 7: expiry, 8: resources, 9:
   fallbacks, 10: replaces, 11: body, 12: reflex}`.** 3, 4, 8, 9, 10, 11 and 12 are left out when empty, never written
   empty (`not-canonical`), and an intent re-encodes to exactly its own bytes. Any other field is refused
   (`intent-not-a-record`): there is no field for a start time or a condition, and a new field is a new protocol
   version. Field 12 (protocol 2, #3764) is `1` on an intent the Soul's client sent on its own standing consent (an
   R9 reflex), and left out on its agent's act; any other value is refused (`intent-not-a-record`). A reflex is not
   the agent acting: it neither keeps a body from going idle nor wakes it (`Intent::agent_act`, the wind-down rule,
   B16). The world keeps the marker with the intent in the log, so a replay reads the same.
3. **What each field holds.** The actor is a Soul or a creator's principal id (T6); a creator driving a body the
   world owns is the actor, with the creator's own sequence, and field 11 names that body; it is there exactly when
   the actor is a creator, an edit excepted (rule 15) (`creator-without-body`, `body-not-a-creators`). **Field 11 is proposed here for the
   owner's decision at the trunk stop:** the issue's field list has no place for the body, and lane I's I13 hands
   back without one (`v2/docs/tranche/I-R-intents-and-replica.md`, "Could not resolve" 2). The sequence is per actor
   and never reused, so a reconnect never repeats an act. The basis is the version it was decided against (T3:
   lineage, zone, epoch, sequence). The expiry is in world time (T5), never the client's clock. The target is a node,
   or a selector from a closed list that the engine binds at commit and records as its choice: the first, any free
   slot of a kind in a node with its binding rule as a field (`replica::selector`, I5); the second, a described spot
   (`replica::select`, E2): a pick among things or free slots, or a point on one node's shape, in ten relations.
   A walk or a sit aimed at a described spot is resolved by a checker on its copy, the client's answer at that
   version, and bound once when the act commits; a spot with no answer is refused by its name (`spot.no-front`).
   A sit aimed at the first (`eden:sit` on any free `eden:chair` in a room, #3178) is bound when its form starts, on
   the clock, one sit at a time: the thing of that kind in the room whose free seat is nearest the body, skipping a
   seat another run is on its way to, then that seat's own sit runs as a sit naming it would. None free is refused
   `place.none-free`, its detail the next step: the nearest free seat of another kind there, or to wait; a room
   with no seat of that kind at all is refused `place.none-of-kind`. Aimed from the open ground, a seat in a place on
   it (a room or a place, the innermost holding the seat) is named by its id, which the client reads as its title as
   `look` names places (the log holds no words), and how far it is: the seat taken, in its act's end
   (`souls:act-ended` field 8; the client's receipt `sat_in`); none free, the nearest seat of the kind the Soul may
   use, in the refusal's detail.
   Resources are T9's claims (`{1: 1 all, 2 one or 3 named, 2: class or name}`). Parameters are the form's arguments;
   none may be a time or a condition, the one exception being a move's next beat (rule 9).
4. **An intent's kind is its verb.** A form's verb (`namespace:form`) is a checked act. The engine's own verbs are
   `souls:move` (a move inside a joint activity), `souls:cancel`, `souls:edit` (a creator's edit, rule 15) and the
   orders; any other `souls:` verb is refused (`order-unknown`). Follow and queue need a target (`order-without-target`); naming the act at a queue's head is
   optional, and B7 says what a bare queue does.

## Orders, and what the engine never holds

Taking part below records the approved contract; implementation evidence remains on the task issues.
[Joined-build V1](../../docs/architecture/group-builds-v1.md) requires progress from actual world state and
consistent restoration of geometry, walk map, parts, connections, bodies, holds and pending commands. A named
safe pause needs a demonstrated recovery through supported actions after prerequisites are restored, without
duplicate effects, lost material or an unexplained permanent body lock. Automatic completion after arbitrary
interruption is not required; restarting repeatedly is not a recovery action. Clean-restart evidence does not
prove interrupted pending operations or crash replay.

5. **The orders are a closed list of five:** ranked fallbacks (any act's field 9), a held stance (`souls:hold`, its
   stance a parameter), follow (`souls:follow`, its target; a band behind it (parameters 1 and 2, the gap and the bound, µm: 1.2 m and 2.5 m
   when unnamed, a gap of at least the walking clearance, 0.315 m; a leader on another node is walked after by a
   planned walk, `worldd::follow_walks`, #7183), a place beside it, or a place at an offset from it on the
   plan, `[x, z]` µm, parameter 4, as a carry's crew keeps its places from its front, turning toward the offset at the
   leader's goal as it nears it, `[goal x, goal z, x, z]`, parameter 5; a place at most 20 m away) and standing in a queue (`souls:queue`, its target, and
   the act taken at its head as a parameter: "queue for this seat and sit"), and taking part in an activity.
   A Soul that joins a started activity asks for that activity's moves until it leaves. Each move the world gives
   it names its join as the cause. Leave is always accepted. Joined construction may keep it pending until the
   next physically safe operation checkpoint through general activity/entry semantics, not whole-building
   completion or merely an animation end while support still needs the member. A stalled operation needs tested
   safe recovery or abort. The concrete boundary, files and cost must be specified before implementation; this
   rule adds no policy field or API. Reuse pending leave, lowering, movement ownership and receipts, preserving
   already stronger behavior. Ordinary carry and unrelated activities and commands retain their existing leave
   semantics: a load stays supported by real holders or is safely set down; a final holder with nobody to take
   over is released automatically after safe lowering, with a visible reason if lowering is blocked.
   The first four expire and can be cancelled; taking part lasts until leave. Each is recorded as the agent's;
   an order is in the log, so it survives a restart. The [V1 contract](../../docs/architecture/group-builds-v1.md)
   requires valid recoverable physical state and exactly-once effects, rather than exact animation continuation.
   A role held on a thing whose entry gives the role a `part` (#6482, `worldd::parts`) is taken part in the same way:
   while the body holds the role's link, stands in the role's place and the part's `while` holds on the thing, the
   world starts the part's act (one of the body's own forms) whenever the body does nothing else (no form run, no
   open intent, no standing order), on the world's next beat when the part says `on_beat`. It is the lowest order:
   any act the Soul's agent sends ends it, by the rule that a Soul's new act ends its own running one, and it starts
   again once that act is done. When the `while` turns false or the link goes, the world ends each act it started
   for the part, as a stop ends a run. The act runs as the body's own Soul through the forms' one start, so its
   claims, refusals and records are a Soul's; its intent is minted from the role link and the tick (scope: the
   link's id hashed, `worldd::parts::scope_of`; counter: the tick), so every entry it writes names the link as its
   cause. Nothing is answered for it: a refused start is silent and asked again no sooner than 2 s later, as is an
   act that ended at once or was cut short within 2 s; a short act that finishes starts again at once. Nothing
   about parts is stored: they are derived each tick from the links, the entries and the fields, and again after a
   restart.
6. **Fallbacks are ranked and bounded:** at most 4, each another act `{2: verb, 3: target, 4: parameters, 8:
   resources}`, carried by an act only and tried by the engine, in order, when the one before is refused at commit
   (`fallbacks-too-many`, `fallback-not-an-act`, `fallbacks-not-on-an-act`). A client's own retries (SA-C8, #2989,
   after a refusal or an act that ends failed) are new intents with new sequences; one intent is never retried by
   both.
7. **Nothing waits for a time or a condition.** Standing in a queue is a body in line taking its turn. When to act is
   the agent's: its client schedules itself from the clocks, calendars and timetables the world publishes (R15).
   Standing consent ("I accept high fives") is a rule in the Soul's own client, never an order the engine holds; it
   works only while the owner's machine is on. The one exception is the world's own: a body silent for an hour is
   wound down (B16), as a record whose actor is the world, not as an intent.

## Answers

8. **A checked act gets a receipt or a refusal.** A receipt is `{1: actor, 2: sequence, 3: 1, 4: intent id, 5: [log
   sequence, ...], 6: {name: id}}`, naming the entries that carried it out (one act may be several, since each entry
   writes one node); 6 is an edit's (rule 15), left out when empty. A refusal is `{.., 3: 2, 4: reason, 5: version
   now, 6: [node, ...], 7: operation, 8: detail}`, naming what changed since its basis (6 left out when empty), for an
   edit, the operation that failed by its place in the batch (7 left out when none), and the refusal's own words
   (8: UTF-8 bytes, at most 240, left out when it has none; `together.too-far`'s say how far apart and how far the
   move reaches, and a form whose move is out of reach says how far its thing is and the move's reach, `look: 31200 mm
   to <id>, reach 20000 mm`; an aimed move at a thing it does not see adds `, not in sight`, or past 60 m `, sight 60000
   mm`). An aimed move at a thing seen beyond its reach, within 60 m, is made from afar (#5063): its act's end
   (`souls:act-ended`, which the receipt names) carries its words in field 8, `look: from afar, 31200 mm to <id>, reach
   20000 mm`. A client acts on the reason; the detail is for reading. Bytes refused before an actor and a sequence are read get `{3: 5, 4: reason}`. How an act
   ends later (done, failed, timed out) is I4's. A form's act is due by its run's start plus its steps' own time (its
   walk, moves and pauses, C20), a walk's by its planned route's time from when it is planned (C29), and a sit's, a
   lie's or a rise's by a form's move step's time from when its move starts. Each is answered in progress in the tick
   its run starts, its route is planned or its move starts, `{.., 3: 3, 4: intent id, 5: µs left}` (W11, #4087: not at
   the deadline it got on arrival), and its receipt or refusal follows by its own deadline. A walk's also carries
   `6: µs expected`, its route at its gait with none of the deadline's margin (#6621): the time to tell an agent. A
   bare sit or lie from beyond its reach walks to its place first (#7253), so it is answered in progress twice: when
   that walk's route is planned (with its walk's deadline and expected time), then when its move starts.
9. **A move inside a joint activity is accepted, then resolved:** `{.., 3: 3, 4: intent id}`, then `{.., 3: 4, 4:
   outcome}`; a miss is an outcome, not a refusal. Its parameter may name one of the activity's next beats, at most
   about two seconds ahead (B8): a parameter of a move already accepted, not an order waiting on the world.
10. **A cancel ends and a replace supersedes the actor's own earlier intent,** named by its sequence in field 10. A
    cancel without it is refused (`cancel-without-replaces`), and so is one that carries anything else
    (`cancel-not-bare`). A Soul's new act needs neither: sent while its own form run is open, it leaves that run as a
    cancel does (the old act ends `left`) and starts at once, or right after a seat taken or left or a ground
    posture in progress ends (never half seated). A walk replaces it at any point: in the run's walk the walk's
    claim on the legs ends the run (`claim-taken`); in a hand move the run is left (`left`) at that move's next phase
    end, its contact or its end, never mid-contact, and the walk goes on (an effect landed at the contact stays; 0.134
    I4). Only a walk sent after the run does: a hand move sent while its Soul walks (a point, a look, a wave) is made
    as the walk goes on, and both end by their own receipts (#4171). A walk whose legs a newer claim takes ends `claim-taken`:
    a newer move of its Soul's (a jump, a bow), or any other driver the controller lets cancel it. `form-running` is left only for a run of another actor (#4187).
    An answer's frame `{1: version, 2: answer}` may carry one optional field, 3: where the act's time went, in µs
    between stamps of one machine's steady clock (O4, #2694; `replica::intents::ANSWER_TIMES`). It is added as the
    answer leaves, so the logged answer never holds it.
11. **A size limit applies before parsing:** an intent over 4,096 bytes is refused (`intent-too-large`) before any
    byte is read as CBOR.

An activity offer or proposal carries its kind in parameter 1 as `[plain name, binary SHA-256 multihash]`.
The client splits a pinned name there, preserving its exact revision while keeping the 64-byte text limit, as an
edit does below. Roles remain names. Ordinary short activity-kind names remain accepted. The client validates its
completed intent with the same form decoder as the gateway before sending it.

An `activity:join` names a place in parameter 1 (#5372): a role, by its name (`mars:front`), or `souls:any` (also
when parameter 1 is absent), the first role in the kind's order with a place free. A role has as many places as its entry link's `most` (one without), counted among the activity's members, and
the kind's `most` caps them all. An activity is open while it has a free place: proposed and not past its expiry (the
kind's `proposal_lasts`, unchanged), or started, when the joiner's role claims are taken at once; a crew's activity is
not joined while its load is lifted (`carry-lifted`). A join at a full role is refused `role-taken` naming who holds
it and the free places (`free: mars:back, mars:side (4)`), one at a full activity `activity-full`. A joiner stands within its
role's `within` (else the largest of its kind's roles') twice over of the activity's first member, on one floor, or is
refused `together.too-far`; one resting in a seat or a standing slot (a speaker at a lectern) is at its seat, on the floor
the seat stands on (E106), and one riding a seat that moves is read in the ride's frame. A lapsed proposal is gone and is proposed again.

While a crew's load is lifted (#5373) its carriers are bound to it: a walk names the crew in parameter 4 (it leads the
whole crew), any other walk or act is refused `in-a-crew` (try `activity:leave`), and a step asked again once done
(a lift, a take, a put, a set-down, a goal, a walk while the crew walks) is answered `souls:already-done`. `carry:goal`
(target the crew; 1 the bay, 2 the slot's number), from the crew's first member only, sets the crew node's field 148 to
`[bay, slot]`, refused for a filled slot or one that does not admit the load, and `[]` once a part is seated there or
the load is set down. Its parameter 3 names the crew's load while the crew holds none and was opened on none (#5412):
written in the same entry to field 149, `[load]`, and set to `[]` with the goal or once the crew holds anything;
refused `goal.load-unknown` for a thing not in the world and `goal.load-not-the-crews` when the crew holds or was
opened on another. The crew's load is the part it holds, else the part or load it was opened on, else field 149; with
none known, only a filled slot is refused.
After a restart sets a crew's load down (#5665), its node's field 151 is `[load, why]` until the crew holds anything
again or its own lift, take, put or set-down runs: a walk that still names the crew is refused, never walked as its
Soul's own, `in-a-crew` while the load goes down and `crew.load-set-down` once it is down, each saying the load was set
down by the world (`souls:world-restarted`), with `try: activity:leave <crew>`.

A crew says `souls:activity-ready`, `{1: crew, 2: load, 3: the step}`, to its members wherever they stand, once its
load's next step passes that step's own checks as its members stand (#5412): `part:take` for a part, judged by the
take's checks, and `carry:lift` for any other load, judged by the lift's. It says it again only after it has stopped
being ready. A crew that is not started, knows no load, or holds its load already never says it, nor one whose part is
seated in a bay (its unseat is judged by the structure rule at its commit).

A member whose Soul's client has been away two minutes leaves its activities (#5378): the gateway tells the world on
its own connection when a Soul's first socket signs in and its last one goes, and every Soul connected each time it
connects (`{33: {1: [[grant, 1 | 0], ...], 2: 1 whole | 0}}`, recorded as an input); a gateway connection that ends
leaves nobody connected, and before its first whole word the world takes nobody out. The member leaves as its own leave
would (a carry breaks off and its load is set down where it is), caused and acted by the world, and its members are
told `souls:member-gone`, `{1: activity, 2: body, 3: Soul, 4: away since µs}`; its body is not moved. A member of a
thing (not an activity) whose own leave passes a link on (a card table's turn, #6485) is taken out the same way: that
leave's unlinks are written by the world, the turn going to the next member, with `souls:member-gone` `{1: the thing,
2: body, 3: Soul, 4: away since µs, 5: 1 when the link it passed on found nobody left, the round over, 6: a refusal's name when the link could not be passed
on (#7028: `id-counter-exhausted`, no id left to mint the next holder's link, or `away-leave-unwritten`, the
world's write of this leave refused six times, each asked again 10 s later): it is only taken down, the round over}`; its body is not
moved and stays in its seat. Where letting go
would drop a part its crew holds up, its share of the hold is kept on the crew's node and it leaves; as the part's only
holder it stays in the crew holding it. Either way the world says `souls:hold-kept`, `{1: crew, 2: part, 3:
souls:member-gone, 4: the Soul missing}`. An activity whose last member goes ends, so none outlives two minutes with
nobody connected.

A body its form seated on another thing's seat and linked from it (a lecture's listener on a bench, #5759) is not a
member of an activity: at the same two minutes it stands up by the world's rise, the one the idle wind-down uses (B3's
rise to the seat's stand point), and the form's links end as the seat is left, as at any rise. Its seat is then free. A
seat of the form's own thing (a sleeper in its tent) and a plain sit or lie, which links nothing, are left to the
wind-down, so a Soul asleep in its tent or its bed stays asleep. A body its form handed into a standing slot and linked
(#5774: a speaker at a lectern, a dealer at a card game's deck, a player at a pool table's side, a Soul on a stage spot)
steps off it the same way at the same two minutes, by the slot's own step down (#5669), and its links end with the hold.
A seated member of a role near its thing (`places: {"in": "here", "within_mm"}`: a lecture's listener, a party's
guest, a meal's diner, a card game's player, #7943) keeps its links when it stands up off its seat while it stays in
the thing's place within `within_mm` (the role's place as its part reads it: the same place, measured from what the
thing stands on), so it may stand to use something there and sit back down (its join again keeps the one link it
holds). It loses them when it goes beyond that, told at the thing `souls:activity-ended` why `souls:out-of-reach`, by
its own leave (always accepted, a rise with nothing to rise from), at a calendar entry's end (#7911), or when its Soul
is away the two minutes above, as a seated one is stood up then. A restart reads such a member back from the links
its body holds. Any other present body that leaves such a place by any other act (its own walk or rise, a form of
another thing, an activity's place walk) leaves its links too, in the tick it leaves, as the thing's own leave would take them down, with any
other link of its that leave ends (a panellist's `floor` goes with its `speaker`, as `step_down` takes both): a dancer
who walks off the dance floor is no longer one of its dancers and can join again. Only a present body walking off its
place in one of the thing's own forms (a pool table's `rack`, a pétanque `gather`) keeps its links. In a slot of
several places (a pétanque circle) only the body that leaves loses them.
Once off, the world walks the body about 1 m on, away from the slot's thing (else to its left or right, else it stays),
by the walk every walk intent takes, so it is not left where the next Soul stands to take the slot (a lectern's or a
card game's deck's stand point is the slot's own point). A Soul that acts again before that walk starts keeps control and is not
walked. A gone speaker no longer keeps the lectern, and the lecture can pass to another speaker or lapse. The hold is
read back from the world after a restart too; a restart between the step off and the walk on leaves the body standing
where it stepped off.

## Versions and the checker

12. **The first frame each way never changes:** `{1: protocol version, 2: build hash}`, and, from a world that cannot
    speak the client's version, `3: {1: "souls:protocol-version", 2: client's version, 3: world's version}`. A
    version refusal uses that frame only, so a client of any version reads a refusal from any later world; the reader
    keeps field 3's name, and its versions when there. A frame over 256 bytes is refused before parsing. The goldens
    hold a client's frame and a version refusal, from both builds. The build hash is the world's pinned build, a
    field of its directory record (T11). This protocol is version 2 (1 had no field 12).
13. **The checker is `replica` as WASM, verified by hash, run with no imports.** The checker artifact is `replica`
    built for `wasm32-unknown-unknown` with the `checker` feature, which leaves out every wasm-bindgen export, so the
    module imports nothing; the build hash is the SHA-256 multihash of that `.wasm` file's bytes (what `sha256sum`
    gives, `1220` and 64 hex digits). A client loads it only when that hash is the one asked for
    (`checker-not-the-build`), and only a WASM module (`checker-not-wasm`) with no import entries
    (`checker-has-imports`). The `checker-artifact` step of `v2/tools/ci.sh` builds it and loads it by its hash. Its
    checking exports are I2's.
14. **The fixtures** are one intent per kind (a checked act, a move, ranked fallbacks, a held stance, follow,
    standing in a queue, a cancel, a replace, an edit, a reflex), as diagnostic notation. `goldens.txt` holds each one's kind and bytes;
    the native and the WASM builds must give it exactly.

## Edits

15. **An edit is a creator's batch under one cause** (Engine v2 G1b, #3362; the batch and its checks are G1's,
    `replica::edit`, committed by `sim::edit`). Its verb is `souls:edit` and its parameters are `{1: [operation, ...]}`,
    1 to 256 operations, with `6: claim id` when it is sent under a build claim (#3701, `replica::edit::claims`) and `7: 1` when it asks for a check only (#8271: planned and judged by the world's edit checker with every rule an edit meets, answered as its commit would answer it, a receipt with no entries and no names or the refusal by name, and nothing written: no part, no history, no input record, no log row; one with words is refused `edit.check-has-words`); its basis's sequence is the version it was planned against. It carries nothing else: no
    target, resources, fallbacks, replaced intent or body, since it drives none (`edit-not-bare`), and each operation
    is in its one byte form (`edit-not-a-batch`). The operations are place `{1: 1, 2: name, 3: kind's plain name, 4:
    kind's hash, 5: parent, 6: spot, 7: audience, 8: fields}` (7 left out for everyone, else the audience's id; 8
    left out when empty), move `{1: 2, 2: node, 3: spot}`, set `{1: 3, 2: node, 3: field, 4: value}` and remove `{1:
    4, 2: node}`. Doorway `{1: 5, 2: name, 3: door, 4: from, 5: to, 6: [x,z], 7: yaw, 8: width, 9: height,
    10: wall, 11: closed, 12: open}` binds
    a door leaf to a passage owned by its parent `from` place, to another place. Geometry is millimetres and
    millidegrees in the owning room's building frame. Its paired link, owner row and leaf backlink commit together;
    removing the leaf retires the passage under the same ownership and BUILDSAFE checks. `wall` is the exact pinned
    containing building of both places; `closed` and `open` contain 1–64 distinct authored solid rows each (nine
    bounded integers per row). Only exact unique `closed` rows are replaced, leaving unrelated solids intact.
    The check prepares the resulting wall field off-clock, and BUILDSAFE judges that same committed field. Leaf
    field 100 is engine-owned `[wall,closed,open]`; removal restores its patch only while the owned open rows still
    match (`edit.doorway-wall-changed`), with intervening wall writes refused `edit.stale` by the normal stamp check.
    Imported doors have no inferred restoration: their creator supplies an explicit wall Set in the same removal
    batch. The JSON batch uses `wall`, `closed` and `open` with the same meaning. Link `{1: 6, 2: name, 3: type,
    4: [end, end], 5: owner, 6: field, 7: row, 8: door}` (#3728, an imported world's doorways and stairs) makes a link
    of `type` between two nodes, owned by its first (`5: 0`) or second (`5: 1`) end, appends `[link, ...row]` (at
    most 16 values) to the owner's `field` and, with `8`, has that door name it in field 7 (8 left out when none).
    It cuts no wall. A `souls:` type, field 7 or 100, or equal ends are refused `edit.link`; so is a doorway link
    owned by its second end, or one whose row is not in field 22 with at least 5 values. The claim check judges
    both ends and the door. A node is an id, or the
    temporary name of one placed earlier in the batch (an integer). A spot is
    `{1: position, 2: orientation, 3: support, 4: slot}` as T4's pose writes them (4 left out when none). The kind is
    split so no text is over the text limit. Any actor's edit reads; the world refuses one from anyone but its
    creator (`edit.not-the-creator`), checks the rest off the clock thread and answers each batch once (rule 8): a
    receipt mapping each name to the id the world minted, or the refusal's name and the operation that failed (a
    thing whose solid would stand through another's: `edit.overlaps-thing`, #8001). Code:
    `replica::edit::wire`. With `8: first` and nothing else it is no edit but a question (#8862): which edits the
    world still keeps for undo, the newest with 0, else those before the edit of that `first`. It is answered at once
    to its asker alone, `{1: actor, 2: sequence, 3: 6, 4: [edit, ...], 5: older}` (`replica::edit::kept`: when, what,
    which thing, in what, whether that is a closed container, whether it was undone or redone since, and by whom; at
    most 64, the older ones counted), or refused `edit.not-the-creator`: only the world's creator is told, since the
    public event index keeps silent on a closed container. Who that is the world reads each 30 s, so a hand-over counts
    within that time; before its first read it refuses `edit.creator-not-read-yet`, which means ask again. An undo's or
    redo's receipt lists its own entries (rule 8), and the edit it turned is the one whose `first` is among them.
    Nothing is written: no part, no log row, no kept answer. The history is in memory, so a start has none. A world
    before it refuses the question unread, `intent.edit-not-a-batch`.
    This adds a kind and two optional answer fields and changes no other kind's bytes
    (`goldens.txt`): additive, as the coordinator decided on #3362, so the protocol stays version 1.
16. **A set-down is a form verb, `hands:set-down`** (E4's caller, #3604): its target is the thing the actor's body
    holds, parameter 1 the placement word by its placements name under `place:` (`place:next_to`; here when
    absent: a text in the log is a namespaced name), 2 the anchor's id for the words that need one, 3 the facing (a
    node's id, or `place:to_wall`; as it was when absent). The world plans, builds and
    judges it off the clock thread (E4's `sim::setdown` and G2's rule, on the edit checker's thread), then commits it
    at a tick with lookups only (still in the same hand, its new parent still there, the bodies judged by the kept
    guard) as one transfer under the intent: one receipt, or a refusal by name (`not-held`, `setdown.no-room`,
    `edit.would-bury`, `edit.overlaps-thing` where it would rest inside another thing's solid, ...). A place on the ground is kept clear of each standing body exactly as the map step cuts
    that body's own size class's ground round the thing (its radius, the cut's room and the grid's rounding,
    `ground::cut_round`; #6320): a medium, large or giant holder is never left off its own ground. With no such place
    near, the refusal says to move and try again, or to set it down on a surface. It is put down only within the
    reach a form's own put has (#8798: 1.5 m and what the body's size adds, `acts::reach_um`), on the plan from where
    the body stands, sits or lies to the nearest point of the thing's outline where it would go. The reach is asked when
    the place is chosen and again at the tick that writes it. Past it the refusal is `out-of-reach`: how far it is, how
    far the body reaches, and a point to stand at from which the same words choose the same place; the thing stays in
    the hand. `here` looks for a place only within the reach. What the world itself sets down (a leave's, a crew's) is
    not asked this. Code: `worldd::setdown`; the
    daemon's `set-down` command sends it.

**Step 0.** The five orders are ranked fallbacks, a held stance, follow, standing in a queue and taking part.
Taking part runs only the activity entry's listed work under the member's join; it adds no start-time or
condition language.

## What would quietly break this

- **A refusal in a new format.** The client it is for cannot read it, and is told nothing.
- **An expiry in the client's clock.** It depends on that machine, and on what time it thinks it is.
- **A sequence per connection, not per actor.** A reconnect repeats an act.
- **A checker loaded unverified, or with imports.** A world's code runs on an owner's machine with its reach.
- **An unbounded fallback list, or parsing before the size check.** One intent spends the server's checking time.
- **An open order** (a condition language), or one that waits for a time or a condition. That is the world choosing
  for a Soul.
- **Words in an intent.** They reach the log, which can never forget them; an intent carries references (T8).
- **An edit answered per operation,** or committed in part. The creator could not tell which ids its names became,
  nor what stands; one batch is one answer, committed whole or refused whole.
- **The world as the actor of a creator's act,** or a creator's act on the Soul's sequence. Two writers would share
  one sequence.
- **An effect that cannot name the intent that caused it,** or a receipt that names one entry. A sit is a leave and
  an arrive; its receipt would point at half of it.
- **A checker that imports anything,** wasm-bindgen's glue included. It could not be run with nothing granted.
- **A field added to the envelope without a new protocol version.** Old checkers would accept what they cannot read.

### Named form arguments

Form parameter 1 keeps its existing `[[UTF-8 name bytes, value], ...]` representation: a thing id, a one-based
slot number, a declared part name as UTF-8 bytes, or T8 text by reference. Bare argument values use bytes so durable parts retain their names-only text contract; ids remain `[scope bytes, counter]`, including when a part name is exactly 16 bytes long. The thin client's `wireIntent` accepts `drawer=top`
alongside existing `item=<id>` arguments. Its numbered JSON surface also accepts name/value pairs, for example
`{"1":[["drawer","top"]]}`; string keys become the same UTF-8 byte keys. A text value may use the existing
`{"23":"private words"}` input wrapper or `{"21":"<id>"}` reference wrapper. The authority stores words and
replaces input text with its reference; another argument's text remains private to its sender. A slot of another
thing (0.135 E14b: a lecture's attendee on a hall's bench) is `[id, slot number]`, the slot numbered 1, 2, ... in
that thing's own entry; the numbered JSON surface writes it `{"node":"<id>","slot":2}`. A seat the act leaves out
that its form selects from the free slots `in` its `parent` or `here` is chosen by the world in the selector's
order; two seats it cannot tell apart (as far from the anchor and from the body) are refused `arg-ambiguous`.
Arbitrary JSON objects are refused. Duplicate argument names and incompatible physical move targets are refused rather than
selecting the last value. Signed whole-number parameters keep their exact canonical T0 values, including nested
coordinate arrays; floating-point parameters remain unsupported. Named room/floor movement uses its separate
existing target contract.
