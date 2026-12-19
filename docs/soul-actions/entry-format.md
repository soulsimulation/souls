# The entry format: a kind as data

An **entry** is one kind written as data for Engine v2 (spec [#2635](https://github.com/soulsimulation/soulsimulation/issues/2635)):
what a thing, a body's family or a kind of ground is, which state it keeps, where it can be held, stood at or sat in,
and what can be done with it. Entries live in `content/kinds/<family>/<name>.json`, where the folder only groups
them for people. The new engine reads the world's entry catalogue: `worldd seed --entries <dir>` copies entries
into the world, and `worldd serve` loads that world's `entries/` into its rules and activity kinds
([loader](../../v2/crates/worldd/src/serve.rs)). The development launcher copies `content/kinds` for a facts-backed
world ([run.sh](../../v2/tools/dev/run.sh)). Editing a catalogue file alone neither updates an already-running
world nor places an instance; a thing still needs the world's normal admission and placement path.

## Decisions of 6 Dec 2026

Group activities are data, built from the same few blocks. Binding design: the activities lane's tracker
[#6391](https://github.com/soulsimulation/soulsimulation/issues/6391).

- The blocks are role, place, arrangement, order, time, shared state, props, moves, part, talk, join and leave,
  and announcing. An activity is one entry made of them, with nothing about it in engine, client or page code, and
  the same entry runs with 2 Souls and with 20, in a small room and in a hall.
- Keys that are not in the format until their task lands: a role's `least` (#6373) and `open` (#6477); a slot's
  `arrange` (#6479, #6480) and a role's shaped `places` on open ground (#6481); a role's `part` (#6482); a
  calendar item's `part_of` (#6483); `link` with `from: {"next": "<role>"}` (#6485).
- One `join` and one `leave` for every activity (#6477). The engine's two paths (activities offered between
  bodies; things with roles played through forms) stay, and are made one only where agents and viewers meet them.
- The rack bay is one more entry plus a plan ([#6392](https://github.com/soulsimulation/soulsimulation/issues/6392)).

This page says what `format.mjs` accepts today; each key is added here in the pull request that adds it.

```sh
node tools/entry/format.mjs content/kinds      # validate every entry; prints each kind's provisional reference
node --test tools/entry/format.test.mjs        # the format's own tests
```

The validator is `tools/entry/format.mjs`. Its exported lists (`SECTIONS`, `NEEDS`, `STEPS`, `CHANGES`, ...) are the
format's whole vocabulary; this page explains them. Examples: [the kettle](../../content/kinds/kitchen/kettle.json),
[a bench](../../content/kinds/seating/bench.json), [a lecture](../../content/kinds/gathering/lecture.json).

## Rules that hold everywhere

1. **No floating-point number.** Every number is a whole number in a stated unit: lengths in millimetres (`_mm`),
   angles in millidegrees (`_mdeg`), durations in microseconds (`_us` or a field of type `duration`), rates per
   second (`<unit>/s`). The validator reads each number's source, so `1.0` is refused too.
2. **Nothing in ticks.** A key or unit that counts ticks is refused (contract T5).
3. **A relation is a link, never an id in a field.** A field cannot hold a Soul, body or node, and no value may be a
   Soul's id. Who speaks, who owns, whose turn it is: a typed link (contract T2).
4. **Human words go by reference.** Every phrase lives in the entry's `text` table and is named by its key; a string
   with a space anywhere else is refused (contract T8). A `text` state field holds a reference to words kept
   elsewhere, so they can be removed later without rewriting history: its default is `null`, and a form sets it only
   from a `text` argument (`{"arg": ...}`), never from words written in the entry or from another type. Words the
   entry's author wrote (a card, a form's label, a refusal's wording) are part of the kind and stay in `text`.
5. **Closed lists.** Owners, field types, audiences, point roles, needs, steps and changes are closed lists. The
   task that first needs a new member adds it, with its proof.
6. **No time of day and no waiting for a condition.** A `wait` step is a pause of stated microseconds. Opening hours
   and timetables are fields (SA-F16); when to act is the agent's client's business (contract T10).
7. **Written out in full.** A published entry `extends` nothing.

## Sections

Each section has a number, so one can be added without moving the others. Sections 0 to 19 are the kind's meaning
and are covered by its hash; 20 and up sit beside it under their own hash.

| # | Section | What it holds |
|---|---|---|
| 0 | `format` | `souls-entry/1` |
| 1 | `kind` | `namespace:name`. The hash is computed, never written in the file |
| 2 | `owner` | `thing`, `family` (a body's family) or `place` (a kind of ground or place) (E21, [#2791](https://github.com/soulsimulation/soulsimulation/issues/2791)) |
| 3 | `state` | Fields: `n` (a stable number), `type` (`bool`, `enum` with `values`, `int` with `unit`, `duration` in µs, `text` by reference, `list`, `schedule`, `timed`), `default`, `audience` (a rule); an `int` or `timed` value may have `min` / `max` (below); a `duration` may say `ends`: the link that names the thing it is tied to (none: it ties nothing), and what is held there (each role on that thing or a thing in it) ends when the world's time reaches it, each holder told and let out by its role's own exit form, or told why not (`souls:not-released`) (#7911) |
| 4 | `links` | Link types this kind takes part in: `n`, `from` (`soul`, `body`, `thing`, `place` or a kind), `most`, `most_per`, `per`, `audience` (below). A body's family declares `soul`, its link to its Soul |
| 5 | `points` | Named places in the thing's own frame: `role` (`stand`, `grip`, `contact`, `outlet`, `joint`), `at_mm`, `yaw_mdeg`; a `grip` may name `hand_offsets_mm` (below); a `joint` point's `connector`, `mates` and `brace` (below); `part` (#8300): the moving part (`geometry.parts`) the point rides on, so it is where that part has carried it (below, "Moving parts") |
| 6 | `slots` | The children it admits: `admits` (`body`, `thing`), `kinds` (the kinds a thing slot takes; none listed takes any), `posture` (`sit`, `lie`), `most`, `at_mm`, `yaw_mdeg` (the way a body in it faces, the thing's +z turned by it; a thing placed live gets its slot rows from these), `turn_mdeg` (a part's turn about the vertical in it: a put, a raise into it and a creator's place into it seat the part at the slot's point turned so, the set-in track turning to it; a kind the same either way, `symmetry` `front_back`, at it or a half turn from it, the nearer; none: a put and a raise seat it unturned, a creator's place as the creator turned it), `joins` (the joins a plan's place makes: below, "Plans: joins and braces"), `stand` (a stand point), `board_mm` (a body's slot: when no body can stand at or near its stand point, as by a boat afloat, how far from the slot the clear ground it is got onto from may be; the step onto the slot crosses no other solid), `holds_mm` (a body's slot reached by climbing, #7373: its line of holds, foot to top, each `[x, y, z]` mm in the thing's frame, rising from the floor to the slot's point at most 600 mm a step, inside the bounds. The world climbs a body from the stand point through each hold into the slot and back down, never straight across, and each climb's move record publishes the line and which hold each hand and foot is on: a stepladder's steps, a bunk's ladder, a climbing frame's rungs; the slot's height is then not limited by standing reach, its lowest hold's is), `grips_mm` (such a slot's line's grips, #7525: points only the hands hold, `[x, y, z]` mm as a hold, inside the bounds and at least 150 mm from the line the feet take, the stand point, each hold and the slot's point; a ladder's rails above its top rung, a bunk's guard rail. A climbing hand takes the highest free hold or grip in its reach over the feet, so the hands hold on at the top; nearer the feet's line it is refused `kind.grip-in-path`, and with no point the feet take 600 to 1400 mm below it and within 500 mm across, `kind.grip-out-of-reach`), `fits_mm`, `places_mm` (a thing's slot whose `most` is above one, #7748: a place for each thing it admits, `most` of them, each `[x, y, z]` mm in the thing's frame, no two the same; what a creator places into it stands at the first free one, so things held together are drawn apart. A thing slot of several with a point and no places is refused `kind.slot-one-point`), `hang` (a thing's slot: `true` when what it holds hangs from its place, a cloth on a line: by its shorter side, the longer of the width and depth in `fits_mm` hanging down, its top edge at the place), `apart_mm` (a body's slot whose `most` is above one: how far apart its places are on their grid round its point, never nearer than a body's clearance diameter, 560 mm; a body handed into such a slot standing takes the free place nearest it, and a form's walk to it goes to the walker's own place, #5883), `arrange` (a body's slot whose `most` is above one: how its places stand, `{"shape", "apart_mm", "row_mm", "facing"}`, below), and for a row of places `row`, `place`, `end` (below) |
| 7 | `geometry` | `bounds_mm`: [width, height, depth], the box every point and slot lies in (below); `solids_mm` (optional): the thing's own walk boxes, `[[cx, cz, hx, hz, yaw_mdeg, y0, y1]]` in its frame, given to what is placed of it in place of one box its bounds' size, so a thing with gaps (a rack frame's two posts) is walked through as one seeded from a model is; a kind with `stairs` and no `solids_mm` gets no box, as a seeded one has none (its ways are how it is walked); one with `floors` or `ladders` and no stair keeps its bounds box where its floors do not cover it from above; `floors`, `stairs`, `ladders` (optional): what a thing of it is walked on and up (below); `under` (optional, E107): `"boxed"`, the default, gives a thing with a seat, a surface or a bunk slot between a step and a body's height one more walk box, its legs' whole span up to that slot, so nobody stands inside a bench or a table; `"open"` never gives it one, for a thing whose slots hold parts that bodies work among (a rack's bay, frames and beams, a frame stand). The ground reads it from the thing (engine field 105, written where its solids and slots are), never from its kind's name; `parts` (optional, #8300): its moving parts, below, "Moving parts" |
| 8 | `forms` | What can be done with it (below) |
| 9 | `closed` | The fields and children that take the container's audience until it is opened (SA-F8, [#2849](https://github.com/soulsimulation/soulsimulation/issues/2849)) |
| 10 | (referenced kinds) | Engine v2 T3's table of the kinds this one names, written by the encoder, never in the file |
| 11 | `children` | Kinds it holds as child nodes, `{kind, most}`: a sign-up sheet's slots, a board's squares (below) |
| 13 | `vehicle` | A thing a Soul sits in or on and steers (below) |
| 14 | `ride` | A set trip between stops that nobody steers (below) |
| 15 | `stock` | The things a container is known to hold, yielded when taken (below) |
| 16 | `areas` | What a kind says about resting on it, or about a named part of its surroundings, where its shape cannot (below) |
| 17 | `roles` | An activity's roles: how much each is needed and where its members may be, and its "now" line, `now` (below) |
| 18 | `motion` | How a thing moves: `{"how"}`, one of `one_hand`, `two_hands`, `pushed_by_one`, `two_souls`, `wheeled`, `fixed` (below) |
| 19 | `loose` | How long it lasts once nobody holds or owns it: `{"ever": true}` or `{"us": <microseconds>}` (below) |
| 20 | `looks` | How it looks: `model` (a look id), `table`, the looks table, and `shape`: the parts of the thing, whole millimetres and millidegrees (below) |
| 21 | `text` | The words, by key |
| 22 | `card` | `text` (one line of purpose; `check` refuses one over 80 characters), optional `category` (one word), `synonyms` (a list of words), `name` (its common name, one to three words: what a thing of the kind is called when it has no title, #8036; a creator's own words for the kind come first) and `parts` (at most 12 named parts, `{name, aka, at}`: `name` and each of `aka` one to three words, `at` a point or slot of the entry; words for that part, never a node, #6449), each word a key of the text table, never the words |
| 23 | `howtos` | A short chain of this kind's forms, with its words by key |
| 24 | `building` | A building kind's rooms, as a template's building of it has them at its def's defaults (written by `v2/tools/import-eden/export/buildings.ts`, never by hand): its walls (`solids`), `slots`, `floors`, `rooms` (each name a key of the text table), `openings` (doorways and windows), `stairs` and `doors`, in its frame, mm and millidegrees. A place of the kind gets them in the same edit (`worldd`'s `with_buildings`, #5006) |
| 25 | `ground` | What the kind is as ground cover (#8371): `cover`, `plants` (grown over an outline: a meadow, a wood, reeds) or `ground` (laid on one: a lawn, sand, gravel), and `palettes` (optional; when given, 1 to 8 lower-case names, none twice): the ground palettes whose own ground it lays. A thing or a place, never a body's family. It sits beside the kind, so a kind that says it keeps its name. The world publishes it with the kind (`editKinds`' `ground`), and a creator's client reads it to find the cover laid in an area and the kind that lays a palette, never from a kind's name. Eden's cover kinds say it, and Eden's kind export carries an entry's `ground` into its kind's line. A creator's own kind (`define`) carries `ground` too: checked when it is defined (a bad one is `kind.invalid`, `kinds::defined`) and listed by `definedKinds` as a boot kind's is. The fact is additive: the entry check and a definition refuse a bad one (`replica::world_model::check_cover`, the same rules as `format.mjs`), but a kinds line whose section 25 does not read still loads its kind, with no cover, so a kept line of an older form never stops a world |

**What a thing is walked on and up** (section 7's `floors`, `stairs` and `ladders`, racks T9 and T6,
`v2/crates/replica/src/kinds/ways.rs`). A part can be a floor (a plywood sheet's top), hold a stair (a flight) or be
climbed (a rack frame). Every length is whole mm in the thing's own frame. A thing placed of the kind gets them as a
building's are given from a world's facts: a floor child per floor, and a stair or ladder row from the ground's level to
the floor at its top. A thing whose facts give their own `floors` or `stairs` keeps those.

- `floors`: `[{"top_mm", "size_mm": [x, z], "at_mm": [x, z], "while_joined"}]`, a rectangle `size_mm` about `at_mm` (the
  origin when left out) at height `top_mm`. Like any floor it is cut back at each edge by a body's radius and a margin
  (341 mm for a standard body), so a place to stand needs about 0.9 m each way. Lying within a step of the ground it is ground cover; seated in a bay's slot it
  is a floor where it sits; carried it is no floor at all.
- `"while_joined": true` makes it a standing place. It is ground only while a part joined to the thing, beside it in
  the same parent (a beam beside a frame in its bay), sits at the floor's height in the thing's frame, within half that
  part's own height (its walk boxes'; with none, exactly). It is also ground only while nothing else in that parent
  lies over it within a standing body's height (1.8 m): another part's walk box, or another part's floor (a sheet's
  top). A rack frame declares none (N14): a beam beside it is nothing to stand on, so its ladders lead onto the deck
  built on it, or nowhere. A standing place is declared only 1.8 m or more
  above the ground or the thing's floor under it, so nobody walks under a floor they cannot fit beneath; a ladder may
  still reach a lower level (a step stood on from the ladder).
- `stairs`: `[{"from_mm": [x, z], "to_mm": [x, z], "bottom_mm", "top_mm", "width_mm"}]`, a flight from its foot to its
  top. A top with no floor of the thing at its height lands on the floor it meets there (a deck's sheet), as a roof
  stair's does.
- `ladders`: `[{"face", "at_mm", "bottom_mm", "top_mm", "width_mm", "run_mm"}]`, a ladder up the `front` (+z) or `back`
  (-z) face. It sits `at_mm` along x (default 0), its foot `run_mm` out from the face (default 600), 600 mm wide unless
  `width_mm` says. It is climbed up the rungs: straight up at its foot to `top_mm`, then across to the face (N14). Its
  top lands on the floor of the thing nearest it at `top_mm`; with none there, on another thing's floor its top meets
  within a step of that height, carried across past the face (a deck built on a rack frame: the 12 ft frame's ladders
  stand 0.33 m out and reach the 1.8 m beam level, 0.21 m under the deck's top), as a stair's does. With neither, it
  leads nowhere, and a Soul's client refuses a climb up it as `climb.nothing-to-stand-on`. It is climbed as any
  ladder: a track, with free hands.

A body on a stair or a ladder is carried along the link's line (FOR-FABLE 8). The tick's record writes its row every
tick it moves, as a walk's: `[body, pose, [link, along]]`, its place on the line (in the frame of the floor it set out
from), the link's id, and how far along the line it is, in millionths: 0 where it set out (the foot going up, the top
going down), toward 1,000,000 at the far end; the tick it lands writes its row off the link. Its node's motion samples
carry the same place at least every 200 ms, as a walk's do. A restart reads no row on a link: it stands the body where
its last row off the link has it.

A part with someone on its floor cannot be taken out of its bay (`part.stood-on`), and nor can a part under it
(`support.none`). The rows are in the kind's hash (section 7's keys 4 to 6).

`howtos` declares recipe metadata: a text key and an ordered chain of this kind's forms. A step may give the values its
act is sent with, `{"form": "move_white", "args": {"from": 12, "to": 28, "promotion": 0}}`: a count or duration the form
takes, or one of a choice's values; a thing, a slot or words stay the agent's (#7615). The every-act sweep
(`tools/client-eval/every-act.mjs`) sets up each act from these facts alone: a Soul per required role, the steps in order,
each by the Soul its form's `who` names, and a step's values; an act they leave unset is listed "not set up" with the
missing fact. The served v2 client has no
`how` command and does not automatically execute these chains or create waits and wakes from them. Agents use `look`
or `find <words>` to discover actual things, then `inspect <id>` for their current offers, argument descriptions and
act strings. Send a chosen offer with `act <offered-act> [<argument-id> ...] --wait`, or use
`object <id> <offer> [<name>=<value> ...]`. For a composition, choose the participants and arguments and execute each
step explicitly, checking its receipt before dependent work; if `--wait` reports it still running, use the reported
sequence with `receipt <sequence>`. Declaring a recipe does not make its full text or chain visible in these replies.
`can` is an advisory local check: `unknown` means it cannot decide locally, not that the world refused the act.
The chosen act's authoritative receipt or refusal determines what actually happened.

Not defined yet, and refused with the name of the task that adds it: `reactions` (SA-F15, section 12).

**How it moves and how long it lasts loose** (sections 18 and 19, SA-F10, [#2882](https://github.com/soulsimulation/soulsimulation/issues/2882)).
Every kind of thing states both. `motion.how` is one closed list, shared with Engine v2 E5
([#2778](https://github.com/soulsimulation/soulsimulation/issues/2778)): `one_hand` and `two_hands` are carried (a cup; a chair),
`pushed_by_one` (a sofa) and `wheeled` (a wheelbarrow, a bicycle) are pushed by one Soul, `two_souls` (a bed, a long table)
by two (Engine v2 B9), `fixed` does not move. `moveBy(entry, {act, souls})` answers carry and push: a refusal names how the kind
moves (`moves_by`: "eden:sofa is pushed_by_one: it moves that way, not carried") or how many Souls it takes (`souls`).
A part the same turned a half turn about its upright (a rack frame, its beam seats on both faces) says so with an enum
field `state.symmetry` whose default is `front_back` (else `none`). A put into a slot, and a raise into one, then seat
it turned as the slot or a half turn from it, whichever is nearer to how it is held; a raise into a slot admits either
turn within 15 degrees.

Raised and lowered (#5067, `sim::activity::carry::raise`): a part whose entry names a point `foot` at its origin (role
`contact`) and whose height is its longest side is tilted up about that foot by a crew of two, from lying to standing,
and laid down again (`part:raise`, `part:lower`); `state.raise_crew`'s default is how many it takes (two when it says
none). The Soul who asks is the lifter and stands beside the part's top end; the other, the footer, stands beside its base
on the other side, each 0.42 m beyond a post. The world walks the lifter beside the part at 0.4 m/s and the part turns
as far as the lifter has come, at most 0.9 degrees a tick: the foot never moves on the plan. Raised, the part stands on
its foot with its crew holding it; a crew too small, a carrier more than 0.7 m from its hold, a part not lying (or not
standing) and a lifter with no ground to walk on are refused by name (`raise.crew-too-small`, `part.grip-out-of-reach`,
`raise.not-lying`, `raise.not-standing`, `raise.way-blocked`). The stream: the take's commit (the crew's node set at the
foot, the part in its slot); `souls:carry-track` `souls:raise` or `souls:lower`; `souls:carry-grips` in that phase; one
motion sample of the crew's node a tick, its position the foot, its turn about the base line; then `souls:raised`, the
part's leave to the ground standing with the crew's node under it and `souls:carry-grips` `souls:held`, or
`souls:lowered`, the part's leave to the ground lying and `souls:carry-grips` `souls:released`. A raise's end is
tried again once a tick while the walkers' maps go stale (bodies moving near it), for up to 30 s of world time, and
never turned back for it; past that the raise stops held where it stands: `souls:carry-track` `souls:raise-held` why
`souls:map-busy`, then `souls:carry-grips` `souls:held`, the ask refused `raise.map-busy` if still open. Asked again
(`part raise` by a member of the crew), it is seated as its end would have been; `part lower` lays it down from there
(`souls:lower` why `souls:lower-asked`). Another slot named is refused `raise.not-at-slot`, a holder out of reach
`part.grip-out-of-reach`; a leave is refused `raise.under-way` until it is seated or laid down; a world started again
lays it down (`souls:world-restarted`), as any raise part way. A put's set-in waits the same 30 s, then is refused.
A part raised about its foot cannot stand loose: a creator's place of one on a surface, not into a slot and with a turn
about the vertical (or none), lies as a crew's set-down leaves it (`Load::resting`; worldd's `buildsafe::rest_as_kinds`,
E203): its middle over the place's point, its lowest side at that point's height, its front face up, its top along the
turn's +x. A place into a slot stands as the slot says; a place whose turn already lies or leans is kept as stated.

Carried together (Engine v2 B9, 0.135 C2), a load is what its entry states: its longest side is carried lengthways, its
width is the larger of its other two sides, its two outermost `grip` points along its length are where its two carriers
hold it (each stands beyond its grip, off that end of the load: below), and `state.carry_crew`'s default is how many must carry it (else
`state.hold_crew`'s, how many hold it standing: 0.135 C6, so a part one holds standing can take four to carry). Before the
lift, a crew too small, a carrier more than 0.7 m from its grip, and (when the lift names where the front goes) a way
too narrow for the load are refused by name (`carry-crew-too-small`, `carry-grip-out-of-reach`, `carry-load-blocked`).
A straight way that clips is searched for one that turns the load (0.135 R2: through a door narrower than its length,
carried in line, each move checked as a step is); no such way is `carry-load-blocked`, a search past its small budget
(a door near the lift, a few milliseconds) `carry-unproven`. The sweep and the search run off the world's clock, so
many lifts at once never make a tick late: a lift that names a destination is answered when its way comes back (at
the next tick when the search is quick), and one whose way has not come back by the act's deadline is refused
`carry-way-late`. A way found is said to the carry's audience at the lift (`souls:carry-way`, each pose where the front
and the back carriers stand), and the carriers walk it.

Who holds which grip ([#5067](https://github.com/soulsimulation/soulsimulation/issues/5067)) is the carry's own rule: the two
outermost grips go to the front and the back (the back the one at the carry's back as the load is held); each side
carriers hold the grips between them in order along the load, the pairing whose farthest side is least far and then nearest in sum, a tie to the grip nearer the
carry's back (E202, [#7604](https://github.com/soulsimulation/soulsimulation/issues/7604)), so a side beside a grip holds
that grip whichever end the lift was opened from and in whatever order the sides joined, and a crew standing off the
load's middle by more than half a grip's pitch has each side one grip along rather than one side left with the far grip. It is kept on the carry's node (its field 6) and said to its
audience each time it changes (`souls:carry-grips`): `{1: carry, 2: load, 3: phase, 4: since µs, 5?: until µs, 6:
[{1: body, 2: point:<grip>, 3: grip [x, y, z], 4: [hand, hand]}, ...]}`, points in µm in the load's own (entry) frame,
the two hands taken from the grip's optional `hand_offsets_mm`, or otherwise 0.1 m either side of where the carrier
holds along the load's length, from the carry's back toward its front. `hand_offsets_mm` is exactly two three-integer
vectors in the entry's own frame, added to the grip's `at_mm`; the vectors sum to zero on each axis. For example,
`[[-100, 0, 0], [100, 0, 0]]` puts the hands across a crossbar while keeping the named grip at its center. Each vector
must convert to signed micrometres without overflow. Two zero vectors put both hands at the grip's own point: the grip
takes one hand, any other takes two, and each carrier of a lift or a take needs that many free (`hands-full` otherwise,
[#8800](https://github.com/soulsimulation/soulsimulation/issues/8800)). A malformed pair or a pair on a point whose role is not `grip`
is refused. The canonical point value stores the pair at key 7, so changing it changes the entry hash; omission
preserves the old point bytes and fallback contacts. These authored offsets govern lying carry grips; the existing
standing and raise contacts keep their own geometry. Both hands of an authored pair must be within each carrier's reach
wherever the world admits the crew; default contacts are judged at their middle, as the load's own places are made.
The phases are `souls:lift` (a take's track, the part on its way into its carriers' hands), `souls:carry`
(lifted, or a take once `souls:lifted`), `souls:return` (a refused seating's way back, until it ends), `souls:raise` and
`souls:lower` (a raise's track), `souls:held` (seated or raised, its crew still holding it: a frame in its bay) and
`souls:released` (set down, seated or broken off; the last holds kept). A put keeps `souls:carry` on its set-in's track,
said as a track of its own: `souls:carry-track` `souls:fit` with its start and end, then `souls:fitted` with the same
times at the commit (`souls:set-in` is no longer said for a put). The set-in moves the crew's node a motion sample a tick
to the pose that seats the part exactly, its turn blended, at 0.4 m/s and at least 0.6 s; an unseat's way out goes at the
same pace. A carrier who leaves while the crew goes on holding takes only its own hold away. A load that stands as it
is held (a frame taken standing) is lifted 0.15 m, not carried by its grips at 1.05 m, and is held by
its front and its back at its edge on the line they stand on (a rack frame's posts, a timber bent's), its hands 0.9 m
and 1.2 m up it: for the 2.4 m rack frame `[±609.5, 900, 0]` and `[±609.5, 1200, 0]` mm in its own frame, 1.05 m and
1.35 m above the ground. Held standing once seated or raised (`souls:held`, two holders for a rack frame:
`hold_crew` 2), each holder holds its own end of the part, in its own plane, as it is held when carried standing (End
goal E209, [#5460](https://github.com/soulsimulation/soulsimulation/issues/5460)): both hands on that end's outer edge,
`[±609.5, 1050, 0]` and `[±609.5, 1350, 0]` mm for the rack frame; the world walks each round that end to stand 0.35 m
beyond it, in the part's plane, facing it. So a frame two bays share is held from beside its ends, and no holder
stands where a part joining its faces goes. A load is carried with its end grips 1.05 m above its carriers' feet, where a standing body holds a load (E210): its middle that much less how far those grips are above it as it is held (a generator or a pallet, gripped at its skid, 1.54 m and 1.525 m; a beam, a sheet, a 2x4 or a frame laid flat 1.05 m), never with its lowest side under 50 mm; a load whose top would then be above 2.1 m (a stair flight, gripped at its foot) is carried with its middle at 1.05 m. A part taken where its origin is (a beam taken by `part take`, its origin its
underside) is carried that much higher, as before. An end carrier stands 0.35 m beyond its end grip
for a load that blocks a walker where it is set down. For one too low to block (220 mm or less as it lies: a beam, a
sheet, a frame laid flat), each end by itself (E202): as near as 0.25 m to its grip, but never nearer that end of the
load than 0.34 m beyond it (a body's radius and its clearance), so no part of a carrier stands on the part it takes (a
rack beam: 1.711 m from its middle; a lying 2.4 m rack frame: 1.559 m; a lying 12 ft frame: 2.169 m). So a load's
end grips lie within 0.36 m of its ends, or its end carriers could not reach them (0.7 m). Every carrier must be within reach of its
own hold, measured from its feet to the middle of its two hands as they are said: at most 0.7 m on the plan, and its
standing reach above its feet. No carrier is exempt, at any step:

- **Take** (`part:take`, `part:unseat`): refused `part.grip-out-of-reach`, naming the carrier, its grip by its point
  name and how far it stands, and ending `; next: stand at (x, z) mm` (where it is admitted from, on the ground's plan:
  an end carrier's place above, a side's beside its grip 0.45 m off the load's side it is on), before anything is written, when any carrier would not reach its hold as the crew will hold the part. A part that
  stands is held at its edges along its carriers' line, so it is taken from beside its edges, along its wider side
  (0.35 m beyond each, within arm's reach of both hands: the client's `carry grip <part> front|back`), not from off its
  faces. A part that lies is measured, and held, by its middle.
- **Lift** (`carry:lift`): the same check against the same holds, refused `carry-grip-out-of-reach`, naming the grip and
  ending `; next: stand at (x, z) mm` the same way.
- **Put** (`part:put`): refused `part.grip-out-of-reach` before anyone moves when any carrier is out of reach where the
  set-in track starts. A carrier who stepped away walks back to its grip and the crew puts again. A carrier only off
  its place in the crew (the front half the span ahead of the load's middle, the back half behind, a side where it
  stood at the take), and within reach from that place, is walked from where it stands to its place as the part is
  set in. The crew's own carriers never count as standing where the part goes: one that would stand there (within
  the 0.34 m the walkers' ground keeps a body from a box, as BUILDSAFE judges a burial) is walked to its place too.
  One whose place is there as well (a crew's span is kept from its take), or that cannot walk there, is stepped, as
  the part is set in, to the first point clear of it, every 10 mm out from its place (else from where it would stand)
  along the line from the part's middle and at most 0.1 m beyond it, where it reaches its hold (#5612); when no
  carrier's own line has such a point (a carrier beside the end of a long, thin part, whose line runs along the part's
  side), the same along that line turned 15°, 30°, 45°, 60°, 75° and 90°, each way in turn (#7187). Its whole walk
  there is judged when the put is made: over ground it can stand on, at least two body radii from every other body on
  that ground at whatever height (one lying, seated or riding counts with its whole length; a carrier that starts
  nearer may only go away) and from the crew's other carriers at every moment, and through no box at a body's height.
  A step is taken on the open ground only, and none is taken there while any body on it cannot be placed or read. The
  put's answer does not say who was stepped. When one of them has no such point, the put is refused before anyone
  moves, `site.occupied`, naming the first in the crew's order who has none, with its place, and
  `next: carry to …, then part put …`: that next can repeat with nobody moving (a place more than 0.1 m inside, a
  blocked way). Any other body there refuses it `site.occupied`,
  `next: part put … when it has stepped out`; one that cannot walk to its place refuses `part.grip-out-of-reach`, saying
  why, with the same `next`. On the track each
  carrier stands or walks beside the part, keeping its place at its grip: the world carries its body along the track's
  own line at its pace, over ground it can stand on, so it is where its hold is all the way. A set-in that moves the
  part less than 50 mm on the plan moves nobody but those walked to their places, and one a few centimetres out of reach
  where it ends, who steps toward its hold, else is refused by name. Beyond that a side carrier walks with the part where the straight way
  beside it is ground it can stand on, else it stands; the front and the back stand while they reach their holds at
  both ends of the track, else they walk with it. A carrier who can neither stand within reach nor walk beside the part
  refuses the put by the same name before anyone moves. While the set-in runs, a carrier who moves out of reach stops
  it by that name; the part goes back, and those who walked beside it walk back beside it.
- A rack beam goes into a bay from the bay's mouth (about 0.45 m off its slot's line: the frames' columns stand on that
  line, so nobody can stand on it within reach of an end grip). Its two end carriers stand, 0.57 m from their holds
  when it is seated; its side carriers walk in beside it, those on the bay's side into the open bay. A side carrier's
  place is 0.45 m off the load's side, so it still stands on ground when the part is seated beside it.
- **A long part fed over what it rests on** (`part:put`, a part that rests on others: a joist on two beams). Once a
  bay's frames and beams stand, a joist cannot be set in from between its carriers: they would stand either side of
  the bay, and nothing takes it there but through a frame or a beam. So when the straight set-in is not admitted, the
  same put feeds it. The crew stands in line beside the bay, the part pointing at its slot, its near end outside what
  it will rest on. The world first tries raising it straight up to the slot's height, then sliding it level to the
  slot, over the top of the near beam and onto both. An admitted feed keeps that complete plan. If either load sweep
  is blocked, it tries one first leg that also aligns the node's position and turn to the slot's lengthwise line at
  its current longitudinal position, then slides level along that line. The first leg takes time even when it only
  turns, and both hands of every carrier remain within reach while the carriers stand. A reach, support or
  carrier-walk refusal does not select another path. Both legs are checked against everything fixed on the ground at the part's own
  height before anyone moves (`part.way-blocked`, naming where and what; sliding on a top is not meeting it). The
  carrier behind the part walks it in. The carrier by the bay cannot follow: it holds while it reaches, then lets go
  (`souls:carry-grips` is said again without it), which is admitted only when the part rests on a fixed part from
  then on and another carrier holds it to the end (`part.feed-unborne`, `part.feed-unheld`). Once it lets go, the
  world walks it 0.6 m off the part's line, to a side it can stand on, before the carrier walking the part in comes
  that near, so the two never end in one place (`part.way-blocked`, naming it, when neither side is ground or there
  is no time). A part held across its
  slot's line is not swung in (`part.feed-turned`), and a feed slides at most the part's length and 1 m. A put that
  can be neither set in nor fed keeps the straight set-in's name; its detail starts with where it would work, then why
  not from here: `it would be fed with the crew's node at x=<mm> z=<mm> mm, its crew's front|back toward its slot`.
  A fed set-in that is stopped goes back the way it came; the carrier who let go steps back onto the line as the
  part comes back, and takes its hold again once it reaches it from where it stands (one who walked off does not, and the carry breaks off where the part comes back).
  The feed is not limited to joists: any part that rests on others (a sheet, a beam) is fed the same way wherever
  both legs are clear and the support rule holds, from up to its length and 1 m off in any direction. A part that
  needs someone on the far side to receive it is refused by the same rules (nobody behind it holds it to the end).
- A take whose carriers all reach their grips with the part straight above where it rests goes straight up, turned
  as it lay; its carriers reach, and the carry keeps it there off their middle while they carry it and set it down
  (#6152), so carriers that drift move it only by their common motion. A take they do not all reach there brings
  the part to their middle on its track, as a lift of a loose load and an unseat do; each carrier must reach its grip
  there, or the take is refused `part.grip-out-of-reach` with where to stand. The world chooses once, at the take.

While it is carried (0.135 C7), with or without a destination named, every step is checked: a step that would take the
load into walls or other fixed geometry stops the carry, the load is set down where it last was, and the world says why
(`souls:carry-set-down`, `souls:carry-blocked`); its carriers walk on, free to lift again another way or leave.
Held and set down, its longest side runs from one carrier to the other (0.135 C4: a beam whose length is its z is turned
a quarter turn; an upright, whose length is its y, is laid flat). The carry itself is an entry too,
`content/kinds/construction/carry.json`: its two roles (`front`, `back`) make it an activity kind in a served world, and
its first slot admitting a `thing` is where the load rides.
`loose` is how long a loose thing lasts once nobody holds or owns it, Engine v2 F10
([#2773](https://github.com/soulsimulation/soulsimulation/issues/2773)): `{"ever": true}` or `{"us": <whole microseconds above zero>}`;
owned, or in a slot, a thing lasts. Both are meaning, so covered by the hash; a body's family says neither.
**The six things any thing allows** (go to, look at, point at, touch, lean on, wait by) are forms of the body's own entry
(`content/kinds/body/humanoid.json`, SA-G3) that take any thing; a kind writes none of them. A kind forbids one by name in an
area's `forbids`: leaning is `lean`, the others are `go_to`, `look_at`, `point`, `touch`, `wait_by`
(`content/kinds/street/railing.json` forbids leaning; `allowsBase(entry, form)` answers `forbidden` with the name and the area).
Cases are data: `tools/entry/cases/motion.json` and `packages/form-rules/cases/base.json` (a lamp post with no forms).

**Where to put it** (SA-F11, [#2883](https://github.com/soulsimulation/soulsimulation/issues/2883); one list with Engine v2 E2
[#2709](https://github.com/soulsimulation/soulsimulation/issues/2709) and E4 [#2772](https://github.com/soulsimulation/soulsimulation/issues/2772)).
A `put` step may carry `place` instead of a `slot`: `{"at": word, "anchor": {"arg": ...}, "facing": ...}`. The words are one closed
list in `packages/form-rules/placements.json`, which the format reads and nothing else repeats: `on`, `in`, `here`, `next_to`,
`in_front_of`, `behind`, `against`, `facing`, `middle` (of this room). The anchor is an argument of type thing, named or described
by a selector (a `takes` entry with `select`). `facing` is `{"toward": argument}`, `as_it_was` or `to_wall`; the word `facing`
turns a thing where it stands, so the position is not touched and no `facing` field is written beside it. A kind with no front
(a round table) says `geometry.front: "none"`; the default is `"z"`, the front the frame names. `place(thing, placement,
{anchor, facingAnchor, node, anchorNode})` decides only what plain data can: the thing may be moved (`fixed` is refused), the
anchor is named and is another node (`self` is decided by node id, so two chairs of one kind may stand next to each other), a
front exists where the word needs one (`behind` and `in_front_of` need the anchor's, `facing` and `toward` need the thing's). A
refusal has a `code` (`no_front`, `no_anchor`, `fixed`, `unsaid`, `self`, `unknown_word`, `unknown_facing`) and names the word and
the kind. The spot is the engine's choice, recorded (E4); whether it is free and legal is the world's answer. Cases:
`tools/entry/cases/placements.json`.

**Areas** (section 16, SA-D6, [#2861](https://github.com/soulsimulation/soulsimulation/issues/2861)). Engine v2 E3
([#2777](https://github.com/soulsimulation/soulsimulation/issues/2777)) finds where a body can sit, lie, stand or lean from a
kind's surfaces and shape, and E4 ([#2772](https://github.com/soulsimulation/soulsimulation/issues/2772)) lets a thing be set
down on any surface, so most kinds write no area. E3 reads a declared area first, then surfaces, then shape; the spot
a body or thing gets is the engine's choice. An area is a name and any of: `allows` (a posture, `sit`, `lie`, `stand`
or `lean`, to where: `on` the thing or on its `edge`), `forbids` (postures, by name), `takes` (kinds of thing that may
be set down on it) and a place, `at_mm` and `radius_mm` (whole millimetres in the thing's own frame, within 20 000 mm),
a named part of its surroundings: a tree's shade, a river's bank. A placed area is named by a `walk_to` step like a
point, so a body can be sent to it. Names are one list with points and slots. Refused: an area that says nothing; a
posture both allowed and forbidden; a forbidden posture the kind's own slot seats; and an area that only repeats what
the kind's slots already say (the check gate reports it under `shape`). A bed (`content/kinds/rest/bed.json`) allows
lying on it and sitting on its edge; a piano forbids lying on it and seats its pianist at the bench; a tree declares its shade. A rug or a lawn needs
no area (a body sits on the ground, SA-G3), and a thing that hangs uses a hang slot (SA-D3). Cases are data
(`tools/entry/cases/areas.json`). Section 16 is meaning, so covered by the hash.

**An activity** (section 17, SA-G1a, [#2872](https://github.com/soulsimulation/soulsimulation/issues/2872); Engine v2 B5,
[#2724](https://github.com/soulsimulation/soulsimulation/issues/2724)). A group activity (a lecture, a supper) is a node Souls enter.
Its kind is an ordinary entry plus `roles`:

```json
"roles": {
  "speaker": { "need": "required", "places": { "in": "this", "slots": ["lectern"] } },
  "listener": { "need": "optional", "places": { "in": "here", "posture": "sit", "within_mm": 12000 } }
}
```

A role is one of the kind's link types whose `from` is `body` or `soul`; membership is that link, and its `most` is how
many the role takes. `need` is `required` (the activity cannot start without it), `replaceable` (required, and another
may take it while it runs) or `optional`. `places` says where a member may be: `in: "this"`, the kind's own `slots` in the
order listed, each admitting a body; `in: "here"`, body slots of things in the same place within `within_mm` (whole
millimetres above zero) of the activity, nearest first. Either may name a `posture` (`sit`, `lie`). Entering is an
ordinary form that links the role to the actor and reparents the actor into a slot argument; the world moves no body.
On the new engine (0.135 G3), a role's `slots` (`in: "here"` may list them too) are where its members stand when the
activity starts: each slot's `stand` point, else the slot, in the activity's own frame. If all members stand on one
floor, each walks to its stand and turns to its facing before the moves begin; a member farther than `within_mm`
from their middle, or anyone when they stand on different floors or one is seated, stays where it is.
A form that links the actor to a role whose places are `in: "here"` with `within_mm` and no `slots` (a member who stays
where it is), and has no `walk_to`, `sit` or `lie` of its own, is joined from within that reach (#7914): a body farther
from the thing first walks to it (to what it stands on, for a thing on a table), rising first if it sits elsewhere,
and is linked once there; a body within it, seated
or standing, is not moved; with no way there the form ends `souls:no-way` and links nothing. The role's own
`within_mm` decides, measured as a move measures its reach.
On the new engine (0.135 B10), an activity offered or proposed at the entry's own thing (the offer's target is the thing)
is that thing's: a Soul that offers in a role, or accepts or joins one, holds the role's link on the thing while it is a
member, so the kind's forms that ask for it (`who: {"link": "<role>"}`, `"need": "linked"`) pass for it and refuse others
by name. Its leave, or the offer's lapse or decline, takes the link down. Offered on the open ground, it links nothing.
A role may name a `move` of `content/moves` (0.134 T1): when the activity starts, each member of that role aims the move
at the other member, as a handshake, a hug or a high five (`content/kinds/together/`) does. The accept checks the move's
reach from the places the two will take, not from where they stand (0.134 item 5), so two who walked up to each other
can touch; each may step at most the move's reach to its place, so a pair farther apart is refused `together.too-far`
before anyone moves. A walk to a place ends within 5 cm of it, so a kind's places sit at least 10 cm inside its moves'
reach.
A role's move whose last phase holds (`hold_hand`, 0.134 T2) lasts until a member leaves or walks; then both are let go.
`"on_beat": true` (0.134 T3) puts the move on the world's beat: each member's begins on one beat, at its own body, and
again on the next beat after it ends, until the member leaves. The role's link `most` is how many take it, so a dance
(`dance_together`) offered to several takes up to thirty, standing in a ring sized by who joined (#7534).
A role whose `places` stand it in `"shape": "pairs"` on open ground (#6491) pairs the activity's members in the order
they join (0 and 1, 2 and 3), and the activity's node says who is whose partner (its field 5). Each pair keeps its own
two places, partners facing across `row_mm` (else `apart_mm`; within the held move's reach) and each pair `apart_mm`
from the next, filled from the middle outward;
on the beat each member's move is aimed at its partner instead of its own body. A held move then lasts while both stay:
when one leaves, only its partner's hold is let go, the partner keeps its place and waits, and the next to join takes
the free place facing it (`together/partner_dance.json`).
`"follows": true` (0.135 G2) marks the role whose member follows the other's: once the offer is accepted, the follower's
own `souls:follow` order (`v2/docs/intents.md` rule 5) walks it along the leader's trail, 1.2 to 2.5 m behind (through a doorway by a planned walk), until either
leaves, the follower acts on its own, or the order ends (`follow`).
Starting, leaving and ending are SA-G1b's and B5's; the rules are `packages/form-rules/src/activity.ts`. Section 17 is
meaning, so covered by the hash.

**Vehicles and rides** (SA-F14, [#2884](https://github.com/soulsimulation/soulsimulation/issues/2884)). A kind says what a vehicle
is, never how the engine moves it. `vehicle`: `drive` (a slot admitting one body, posture `sit`: the drive seat; every
other body slot is a passenger seat), `steer` (a form of this kind, `who` is `holder`, with a `move` step: whoever holds
the drive seat steers), `speed_mm_s` (whole millimetres per second above zero), `ground` (`level`: ground without doors,
stairs or ladders; `deep_water`: water deep enough to swim in). Its size is `geometry.bounds_mm`, which is required.
Getting on and off is only while it stands still, and only where the rider could stand (`level`, `shallow`) or swim
(`deep_water`): `dismount(entry, {moving, spot})` answers with the code `moving` or `no_footing` and a reason naming the
spot (`door`, `stairs`, `ladder`, `blocked`). The cases are `tools/entry/cases/vehicle.json`.
`ride` is for a boat that is not rowed, a sail, and for a ride on a track (a big wheel, a carousel, a balloon, a cable car):
`seats` (body slots), `stops` (two or more `stand` points in the order of the trip; a round trip names its one stop twice),
`returns` (across and back, or ending at the last stop), `start` (the form an actor starts the trip with),
`speed_mm_s` and `ground`, which for a ride may also be `air` (a cable or a flight: a rider gets on and off only at its
stops). On Engine v2 a ride whose stops are one point, that does not return and whose ground is `air` (a balloon) flies a
loop from its stop and back, the thing and its riders together (`sim::courses::rides::course`, from the entry the thing
names, its world's map's included): it waits a minute at its stop each lap, a rider boards and leaves only there, a
form asked while it is away is refused `boarding-frame-away` saying in how many seconds it is back, and its trip ends
when it is home again (below). A ride whose stops differ moves its seats, never the thing (N14, `sim::courses::rides::seat_runs`):
across and back (`returns` true, a cable car) each seat waits at the stop its `stand` names, then runs to each other stop
keeping its offset from the stop's stand point and its height over the floor there; round a ring (`returns` false, three
or more seats, a big wheel or a carousel) the seats turn one step at a time between their declared points. Each waits
3 minutes at a stop. So a ride's seat is declared where it waits for riders, beside its stop and within standing reach.
The old page draws a cabin at each seat that moves, unless the ride's def has cars of its own (a big wheel's gondolas). A rider
boards only at its seat's own stop, gets off at any stop within reach, and is carried on between them (a rise there is
refused `boarding-frame-away`; a form that sits is refused before any walk while no cabin waits at its stop, saying
when the next is back). A trip ends when the seats next come to a stop: the fields its `start` form `set` (a bool or a
whole number, such as `under_way`) go back to their defaults, so a ride set off once is boarded again. A kind is a
vehicle or a ride, not both. Eden's own are in `content/kinds/vehicles/` and `content/kinds/rides/`
(SA-X33, [#2923](https://github.com/soulsimulation/soulsimulation/issues/2923)). Sections 13 and 14 are meaning, so covered by the hash.

**Stock** (section 15, SA-F12, [#2851](https://github.com/soulsimulation/soulsimulation/issues/2851)). What a bookshelf, a
wardrobe, a fridge or a stall is known to hold, made real when someone reaches for it. A stock is
`{kind, count, take, carries}`: the kind it yields; `count`, an `int` state field in unit `count` with `min` 0
and a `max` (so it runs out; its default is how many a copy starts with); `take`, the form that takes one; optional
`carries`, one to four text fields of the yielded kind that come by reference from a library the world's creator
supplies (a book's title and first page). The take form is checked: it is a Soul's act that needs the count `at_least` 1 (an empty
stock refuses) and a free hand, and its one `create` makes the kind into `actor_hand`; it never sets the count. The engine
lowers the count by one in the same batch as the make (`takeStock` shows the batch: a `create` and a `set` with `by` -1; the
engine binds the take as the make, then the stock's count by -1, [#6369](https://github.com/soulsimulation/soulsimulation/issues/6369)),
so each take leaves one fewer and nothing is made from nothing. A world's stock file starts each copy at its row's `count`.
A stock fills again only by a form, never by a key (a `refill` key is refused): its take arms a world form by the `timer`
change, and that form sets the count; arming it again moves its time, so it comes a fixed time after the last take (the
market stall's `restock`, 600 s). A take from an empty stock is refused by its need. So a copy may start at 0 only when something other than its own take refills it (a Soul's act, a world form another form arms, or another kind's act that moves some in): a restock only the take arms never starts from empty (`refillFromEmpty`, checked over every kind and world stock file by `tools/entry/stock.test.mjs`, #8421). The check gate's `makes` rule counts the stock as what pays for it. Stock is free to
take; buying, lending and debts are not here. A kind whose contents are
closed lists `count` in `closed.fields` and shows its stock only once opened (`stockOf` answers `null` until then; a shelf
or a stall is always open). The cases are `packages/form-rules/cases/stock/stock.json`. On the new engine
([#4837](https://github.com/soulsimulation/soulsimulation/issues/4837)) a world seeded with its stock file
(`worldd seed --stock content/worlds/<world>/stock.json`, `v2/crates/worldd/src/stock.rs`) works out each container's
pile from its stock row and draw; a take gives the thing it makes the carried fields of the row at the top of the pile,
as references to the library row's words, which the world serves beside the record as public words, and the count
falls by one (#6369). Eden's own storage
(`content/kinds/storage/`, SA-X26 [#2916](https://github.com/soulsimulation/soulsimulation/issues/2916)) names each stock's take form `take`. Section 15 is meaning, so covered by the hash.

**Links, children and lists.** Who belongs, who owns and whose turn it is are links (contract T2,
[#2641](https://github.com/soulsimulation/soulsimulation/issues/2641)), each found from either end. A link type is declared on
the kind at one end: `from` says what may be at the other end (`soul`, `body`, `thing` or a kind), `most` how many
`from` ends one of these takes (a slot has one signer; a lecture one speaker), `most_per` how many of these one `from`
end may be linked to (a Soul signs up to three slots). With `"per": "parent"`, `most_per` is counted among the things of
this kind under one parent, not across the world: one signature per Soul per guestbook, one vote per poll. The
`most_per` need reads it (below); a world-wide `most_per` is not read from one thing. A record that points at a Soul or a thing is never a list item:
it is a child node, declared in `children` (section 11) with a bound, and the Soul is a link on it. A sign-up sheet has up to 20
`eden:signup_slot` children; who signed a slot is its `signed` link, found from the Soul and, through its children, from
the sheet (`content/kinds/signup/`). What a thing admits is a check at commit by plain kind name (or category), never a hashed reference: the parent's hash covers its own `children` list but does not follow into the child kind. Holding is a change of parent, not a link.

A body's family declares the link type `soul` (`from: "soul"`, `most` 1): a body's link to its Soul (contract T2). A
link declared `from: "soul"` on a thing (an owner, a speaker) has a Soul at its end while the actor is a body, so who-may
follows the acting body's `soul` link (SA-F7a, [#2848](https://github.com/soulsimulation/soulsimulation/issues/2848)). Only a
body's family declares it.

**Bounds and timed values.** `min` / `max`: whole bounds of an `int` field (or a timed value); an amount moved never
takes it past them. A `transfer` fills to `max` and draws down to `min`. A `timed` field is a value that changes with
time (SA-F5a, [#2845](https://github.com/soulsimulation/soulsimulation/issues/2845)): `unit` (a whole-number unit: `count`, `mm`,
`g`, `mg`, `mC` or `permille`, or `us` for a countdown), and a default
of three whole numbers, `{"value", "per_s", "set_us"}`: the value in that unit, its rate in that unit per second, and the
world time it was set, in microseconds. A thing a creator places or a form's `create` makes has each timed field of
its kind written at the make: the default's value and rate, set at the make's time, so it counts from when it was made,
never from world time zero ([#6371](https://github.com/soulsimulation/soulsimulation/issues/6371)); a field the make sets itself
keeps the make's value. A kind a creator defines in the world follows the same rule, its defaults read from its record
as the world holds it ([#6780](https://github.com/soulsimulation/soulsimulation/issues/6780)). A slow process takes a small unit so its rate stays a whole number a second:
the planter's water (SA-V4a) is in mg and dries at 15 mg a second (54 g an hour), and its stages come from timers a
world day apart. A range need reads it at the state's time; the arithmetic is
`packages/form-rules/README.md` ("A timed value").

A `list` field holds a short bounded list of small records: `most` (required, 1 to 100, so it stays in tens: it is set
whole on every change, Engine v2 F11, [#2774](https://github.com/soulsimulation/soulsimulation/issues/2774)), `of` (one to eight
named fields, each `bool`, `enum`, `int` or `duration`; never text and never an id, so a Soul cannot be inside a
record), an optional `key` (a field of the record; the rules add, remove or set one item by it) and an empty default.
A form's `set` may write a list whole from a literal list of its records (#7333): `{"change": "set", "field": "pieces",
"to": [{"square": 0, "piece": 4}, ...]}`, at most `most` records, each with every field of `of` and no other, no two
with the same `key`; `[]` clears it. A chess table's `begin` sets out its pieces this way; a scoreboard's reset its rows.
`stateAtMax(entry)` counts a kind's state with every list full and every child kind at its bound; the check gate uses
it rather than the empty default.

**Schedules are data** (SA-F16, [#2854](https://github.com/soulsimulation/soulsimulation/issues/2854); feeds Engine v2 E7, R15).
Every "when" the world knows is a state field of type `schedule`, never part of a form: `{"n", "type": "schedule",
"most": 1 to 100, "default": [entries], "audience"}`. An entry is `{"repeat": "once", "from_us", "to_us"}` (two world
times, whole microseconds) or `{"repeat": "weekly", "days": ["mon", ...], "from_us", "to_us"}` (one to seven different
days of `mon` to `sun`, between two local times of day in whole microseconds, `to_us` after `from_us` and at most a day;
an evening past midnight is two entries). Local time is the clock of the place the thing stands in. A shop states its
hours as weekly entries; a weekly class states its sittings the same way; a one-off opening is a `once`. The default
is the hours a copy starts with; its owner sets the list whole. A form never writes a schedule. A ride's timetable is not
stored: it follows from its track (Engine v2 E7, N12). The world never waits for a time, reminds a mind or starts a
form at one: the client reads the schedule and acts when it chooses. A form that carries a start time (`at`, `start`,
`until`, `when`, `schedule`, ...), a step or need that waits for a time or a condition (`wait_until`, `time`, ...) is
refused, naming the field. Its only waits are a stated pause (`wait`, `us`) and a timer the world itself sets
(`timer`, `after_us`). A calendar entry is a kind (`content/kinds/calendar/entry.json`): `start` and `end` (durations
as world times), `words` (by reference), links `place`, `poster` and `interested`; `post` is a form, interest a link. No
new section number: a schedule is a field type in `state` (3). `stateAtMax` counts three values an entry.

**Audience** is a rule on every state field and link type, written out (there is no implied default), from one closed
list (`AUDIENCE_RULES` in `tools/entry/format.mjs`): `{"rule": "everyone"}`, `{"rule": "owner"}` (the thing's owner),
`{"rule": "linked", "link": "<link type>"}` (whoever is linked to this thing by that link of this kind: its members,
the Soul whose turn it is) and `{"rule": "creator"}` (the world's creator). A rule names a link type, never a Soul.
A kind may add a `closed` section (9), `{"audience": rule, "fields": ["stock"]}`: the fields it names, and its
children, take the container's own audience until it is opened (Engine v2 E22,
[#2792](https://github.com/soulsimulation/soulsimulation/issues/2792)); those fields declare no audience of their own, and the
rules (`@souls/form-rules`) read a need on one with the container's audience.
Delivering to viewers is the new engine's view tier. Point and slot names share one namespace, so a form's argument of type
`part` or `slot` can name "the top drawer" or "the left seat" and one form serves every part.

**Points, slots and the thing's own frame** (SA-D3, [#2855](https://github.com/soulsimulation/soulsimulation/issues/2855);
feeds Engine v2 K3, E2, E3 and B3). Every place is whole millimetres in the thing's own frame: the origin at the centre
of its footprint on the ground, x to its right, y up, z to its front. `bounds_mm` is [width, height, depth], so x runs
from -width/2 to width/2, y from 0 to height, z from -depth/2 to depth/2. A point is a name, a `role` (`grip`, `contact`
for a button or switch, `outlet` for a spout, `stand` for where a body stands, `joint` for a connector), a position and
an optional `yaw_mdeg`. A `joint` point is where a part joins another (Engine v2 B17,
[#3338](https://github.com/soulsimulation/soulsimulation/issues/3338)): it names its `connector` kind and the kind it `mates`
with (a rack beam's `beam_end` mates with an upright's `beam_seat`); no other point names either. The joint itself is a
link (section 4), never a parent: a beam seated between two uprights is a child of its bay
(`content/kinds/construction/`). The kind that declares the joining link bears on the kind it names, which stands; a
kind whose link names a kind that itself bears rests on it, a tier up, and needs as many of those held up as the link's
`most` (a shade cloth on its two rails, `content/kinds/carpentry/`). This goes as deep as the kinds say: a joist whose
link names a beam, a sheet whose link names the joist, a tread whose link names its flight. A part is held up when it
is held by its crew or joined to enough held-up parts of the kinds its link names; a joint to any other kind holds
nothing up (a sheet joined to a beam rests on nothing), and a part with something resting on it is not taken out
(`support.none`, naming what would be left). A standing part stands while its crew holds it, or once it is braced
(End goal E201, [#5423](https://github.com/soulsimulation/soulsimulation/issues/5423)): every brace its kind's join points name
is joined at `brace_levels` or more different heights. A join counts for the brace of the join point it mates on the
standing part (the plan's `its` or `own`, below), at that point's own height, when the part joined there is also joined
to another standing part of the assembly, whichever one; joins are counted over all the parts joined there, so a frame
two bays share is braced by either bay, or by a low beam from one and a high beam from the other. A standing kind that
names no brace stands only while held; a joint between places the plan does not list together braces nothing. A part
with a body on it, in a standing place it gives or on a floor it holds, is not taken out either (`part.stood-on`).

**Plans: joins and braces** (End goal E301, [#5431](https://github.com/soulsimulation/soulsimulation/issues/5431); design E101,
[#5415](https://github.com/soulsimulation/soulsimulation/issues/5415#issuecomment-7249327304)). An assembly is one thing made from
a plan, a kind whose slots are its places. Three keys say how its parts join; the support rule reads all three (E201,
above), from the world's entries by name. What an empty place waits on (`F_WAITS`) is judged with its plan's joins.
A put into a place, and a creator's place into one, makes every joint the plan lists between that place and a filled
one, whichever of the two lists it (E209), so the finished assembly is joined the same whatever order it is filled in;
joins named by hand (`--joins`) stay as named. The world writes an assembly's facts, `F_WAITS` and the filled places
whose standing parts are braced now (`F_BRACED`, field 150) and what keeps each filled place filled (`F_KEEPS`, field
160: the filled places whose parts would no longer be held up if its part left; an empty list, it may leave now), in
the same part as each change to what fills it, right after a creator's edit that places it or changes what fills it,
and at its start. A part taken up from rest outside an assembly records where it lay or stood (`F_ORIGIN`, field 161,
`[pose]` on the part), once: set down on the way and taken again, it keeps its first; laid back there (its support and
slot, the same way up, within 0.1 m on the plan), its origin is `[]` again.

A plan with `children.build` admitting one `mars:carry_activity` can use the joined members of its assembly
to place parts. The carry's `member_steps` defaults to `assembly`. A carry on open ground still waits for its
members' commands. A place's optional `approach_mdeg` selects the lay before a raise, independently of
`turn_mdeg`. Omit it or use 0 for the usual lay. Use 180000 for the opposite lay of a front-back symmetric part.

- **A place's `joins`**: `[{"to": <place>, "own": <join point>, "its": <join point>}]`, the joins its part makes: `to` is
  another place of the same plan, `own` this part's join point and `its` the other part's. Each pair is listed once, on
  the place whose kind declares the joining link (a beam lists its two frames). `its` is required toward a kind whose
  join points name braces, and names a point with a brace. A part that rests on another meets it along a length (a joist
  on beams, a sheet on joists, a flight on a beam), so its joins name the place only.
- **A join point's `brace`**: on a `joint` point of a standing kind, the name of the brace a join there counts toward,
  the kind's own (a rack frame's seats say `left` or `right`, its two posts).
- **`state.brace_levels`**: an `int` field, at how many different heights each brace must be joined; absent means 1
  (`mars:rack_upright_12ft` says 2).

The format refuses, by path: a `to` that is no other place, a `brace` on a point that is no joint point, a
`brace_levels` below 1; and, with the kinds loaded (`joinErrors`, which `node tools/entry/format.mjs` runs over the files
it is given): an `own` or `its` that is no joint point of a kind the place admits, two named points whose connectors do
not mate, and a join toward a kind with braces that names no `its`, or an `its` that names no brace.
`node tools/entry/plan.mjs` writes the library's rows of deck bays (`mars:deck_row_2`, `mars:deck_row_3`) from numbers
(bays, deck height, stair) and every plan's `looks.shape`: a flat mark on the ground where each standing part's foot
goes, and an outline round every place's footprint; `--check` says whether the files are as it writes them.

A point or slot more than 100 mm outside the bounds is refused (a handle may stand proud of the box); a `stand` point
may lie up to 2000 mm outside, within a body's reach of the thing. A kind with any point (other than a stand) or slot
declares its bounds.

A thing slot may list `kinds` it admits (`"kinds": ["eden:cup"]`); a slot that lists none admits any thing, and a body's
slot lists none. Today's slot kinds and heights (seat, bed, surface, stand, hang, shelf) are carried as they are. Engine
v2 E3 (#2777) reads surfaces and shapes to find where a body can rest, so an entry need not declare a seat for every
place a body might perch.

A row of places names the slots in it with `row` and `place` (1 at the first end, counting up), and the two ends with
`end`: the lowest place says `"end": "first"` and the highest `"end": "last"`, so that "the stool on the end" and "the
back row" resolve (Engine v2 E2, #2709). A middle place names no end. Cases are data (`tools/entry/cases/slots.json`).

`looks.shape` is the parts of the thing the look gate draws (`node tools/entry/look.mjs`): `shapes`, `round`, `palette`,
`tags`, in whole millimetres (a polygon's points too), with an angle in whole millidegrees and a part's `scale` and
`glow` in permille. The format has no floating-point number and `look.mjs` converts to metres and fractions only when it
draws; a text, list or schedule field changes no part, so it is not drawn. Each of `shapes` is one part of the shape
language the god skill draws with ([its table](../../tools/god-skill/SKILL.md), there in metres): `kind` (`box`, `rbox`,
`wedge`, `cyl`, `cone`, `capsule`, `sphere`, `ring`, `torus`, `arch`, `lathe`, `extrude`, `loft`, `sweep`), `at`
`[x, y, z]` (every part has one; y is up), and the kind's own keys: `size` `[x, y, z]` (a box), `r` and `h` (a
cylinder, axis up, centred; `r2` its top), `profile` `[[radius, y], …]` (a lathe, revolved about +y from `at`),
`polygon` `[[x, z], …]` and `h` (an extrude), `segments` (round parts' sides), `arc`. Any part may take `yaw`, `pitch`
and `roll` (millidegrees), `scale`, `tint` (a key of `palette`, `{"<key>": "#rrggbb"}`), `material`, `glow` and
`role`: the part's role in the model, which a `looks.table` row names as its `part` (below: the kettle's cap is
`"role": "lid"`, and a row moves the `lid`). `round` beside `shapes` rounds every box's edges; `tags` say what the
thing is to the gallery (a tag it skips draws nothing, and the gate says so). `content/kinds/kitchen/kettle.json` is a short
example. One exception (#5766): `faces`, a list
beside `shapes`, each a flat face that shows one text field as a slide (the first line its title, up to five short lines
below, a line ending at a line break or a `|`, plain text only, capped on the page): `{"shows": "<text field>", "at": [x, y, z], "width", "height"}` in mm, its
centre and size, with optional `pitch`/`yaw` (millidegrees), `lit` (it glows while it shows words), `bg`/`ink` while it
does and `off`, its colour while the field is empty. The page draws it with the sign mesh; a change of words redraws the
face alone, never the thing. The lecture's screen (`slide`) and the hall board's page (`page`) are the first.
A shape tagged `beat` (#6220, the dance floor and the dance hall) keeps time on the page while its bool field `playing`
is true: its `wheel` part turns once every 8 s and its `light` parts pulse once every half-second beat, both a pure
function of world time (`apps/web/src/gen-mesh/vocab-look.ts` `beatAt`); when `playing` is false they rest.

**The code hatch** (SA-F9, [#2850](https://github.com/soulsimulation/soulsimulation/issues/2850); Engine v2 F8
[#2823](https://github.com/soulsimulation/soulsimulation/issues/2823), T9 [#2663](https://github.com/soulsimulation/soulsimulation/issues/2663)).
A form may carry one `hatch`, for the rare thing no declared form can say (whether a chess move is legal, which step of a
lamp's pattern is lit). It is not a section: it is a key of the form, so the kind's hash covers it. It holds no code:

```json
"hatch": { "module": "prov-1220<64 hex>", "reads": [{"field": "pieces"}, {"field": "turn"}, {"arg": "from"}, {"arg": "to"}],
           "steps_most": 20000, "answers": "verdict", "why": "why_chess" }
```

`module` is the hash of the function's WASM module; `reads` is every field (a bool, enum, int, duration, timed value or
list) and every `count` or `duration` argument the function may see, and nothing else; `steps_most` is the meter, from 1 to
1 000 000; `answers` is `"verdict"` (the form can be done only if the function says yes), `{"field": <name>}` (its whole
number answer is that field's new value) or `{"fields": [<name>, ...]}` (a verdict, and with a yes it writes these
fields' new values, a list's records among them, in place of the form's own sets of them: the chess table's moves answer
`pieces`, `en_passant` and `castling`); `why` names a text entry saying what no declared form could do. The function is
pure: no I/O, no clock, no randomness, no float, the same bytes in Node, the browser and the new engine. The check gate
(rule `hatch`) refuses a hatch that reads fewer than two things, or only bool fields with a verdict (a declared form's needs
say those), and a kind with more than four. It prints the number of hatches in the kit, and marks an entry that names one
`waiting_for_engine` for the old engine. Engine v2 runs it: `worldd seed --entries` ships every `.wasm` beside the
entries into the world's `hatches/`, loaded by its hash; the chess table's module is `content/kinds/games/chess_move.wasm`,
whose source and build script are `v2/crates/sim/tests/hatch/chess-move` (#7333). Cases for the two known uses are data
(`tools/entry/cases/hatch.json`).

### A slot's arrangement (`arrange`, #6479)

A body slot of several places says how its bodies stand. `shape` is one of `grid` (the default, and every slot with no
`arrange`: a triangular grid round its point, ring by ring), `rows` (rows across the slot's front, its `yaw_mdeg`, as many in each as its space holds; the slot's
point is the front row's first place, each row is filled from the slot point's column, then from its middle outward,
and each next row is `row_mm` further back; a row of eight is centred when the slot's point is half a pitch off the
space's middle), `line` (one behind another from the slot's point, its head) and `pairs` (two lines
`row_mm` apart, filled two by two as a row is, the two of a pair face to face). `apart_mm` spaces places
along a row or line (else the slot's own `apart_mm`, else a body's clearance diameter); `row_mm` spaces rows and the
two of a pair (else `apart_mm`); neither is ever under 560 mm. On open ground (a role's `places` shape, #6481) a ring or rows also grow to
the room the world keeps between the bodies who joined (`Size::room_mm`, #7081), so a shape of larger bodies stands wider; one that closes up after a leave moves off the leavers, who stay where they stood, until each place keeps that room from them (#7111). `facing` is `front` (the default but for pairs: each
faces the slot's way, its `yaw_mdeg`), `centre` (toward the middle of the slot's space), `partner` (pairs only, their
default) or the name of one of the entry's points, which each place faces. Every shape is laid along the slot's front
(`yaw_mdeg`), whatever its places face. The first place is always the slot's point (a slot whose point has no room holds one body). The places' order is the
fill order: a body seated into the slot takes the lowest free place, so 2 stand together in a 40-place audience's front
row; a form's walk to a standing slot is sent to the lowest free place and the body is handed into the place it walked
to (#5883), so standing bodies fill in the same order, wherever they come from. A body in a place is held turned by its
place's facing less the slot's `yaw_mdeg` (`PlaceAt::turns`, #6774), so rows face their stage and pairs each other;
the page draws that turn once its standing-slot rule reads it (a body in a slot is drawn facing the slot's way). Every place
keeps its clearance inside the slot's space (`fits_mm`, else the thing's footprint), as a grid's do. The places come
from one function, `replica::arrange::places`, which also gives each place's facing (millidegrees, a slot yaw's
sense). Example: `content/kinds/hall/audience_floor.json`, 40 standing places in rows of eight facing its `stage`.
A running world's entry whose slot is arranged otherwise is held as it is by `worldd entries` (`kept: entries.slot-narrowed`), the release's other entries staged.

## A form

```json
"switch_on": {
  "who": "anyone",
  "starts": "act",
  "needs": [{ "need": "state", "field": "water", "not": "empty" }, { "need": "within_reach", "point": "button" }],
  "steps": [{ "step": "move", "move": "press", "at": "button" }],
  "effects": [{ "change": "timer", "form": "boiled", "after_us": 150000000, "event": "boil_started" }]
}
```

- **who** may: `anyone`, `holder`, `world` (a form a timer starts, and only such a form), or `{"link": <type>}`.
- **starts**: `act` (a Soul's act) or `timer` (set by a `timer` change).
- **ends** (#6929, optional): a key of the text table, why the thing's activity is over once this form's effects are
  written (a dance floor's `stop_the_music`: `the_music_stopped`; a timer's world form: its time is up). The world
  tells every holder of one of the entry's roles, each at its own body and caused by this form's act:
  `souls:activity-ended {1: the thing, 2: <namespace>:<key>, 3: souls:leave}`, the reason and the one command each
  sends next, its `leave` of the thing. It releases no one: each member leaves by its own leave, as ever. Only an
  entry whose roles are its links may say it.
- **takes**: named arguments, typed `slot`, `part`, `thing`, `text`, `duration`, `count` or `placement` (one of the
  placement words below, chosen when the form is done; a `put` step's `place.at` may be such an argument). A `slot` or `thing` may
  be described with `select`: a candidate set (`of`: `things` or `free_slots`, optional `kind`, one kind or a list of
  them, optional `has`, a state field name: only things whose entry declares that field, such as a pitcher's pour
  `into` with `"has": "water"` (#8585), `in`: `this`, `here`, `parent` or `held`), an `anchor` (`me`, `this`), an `order` (`nearest`, `furthest`) and a `rank` (1, 2, ... or
  `last`), the same closed list as Engine v2 E2 ([#2709](https://github.com/soulsimulation/soulsimulation/issues/2709)).
  A body's slot left out, asked by a body already sitting or lying in one of those slots of the thing by a form whose
  one posture step is a sit or a lie, is that body's own slot, and the form is done where it is: no rise, no second
  link (a sleep asked by a Soul lying in the bed, #7193); `slot_free` counts that place as free to it.
  A `thing` argument the act leaves out is bound by its selector when the act commits (#3914): `in: this` the
  thing's own children, `here` those of the node the actor is in, `parent` those of the thing's parent, `held` what
  the actor holds (#7638: a guitar put back on its stand, a thing put in a bin), never the thing, the actor or a body; by squared distance from the anchor, ties by id; then the rank. None qualifying is
  refused by name: `none_selected` in the rules (`@souls/form-rules`), `thing.none-selected` from the world.
  A `slot` argument the act leaves out whose selector is `free_slots` `in` `this` and that no body takes (a rack's
  stand) is bound after the things: the free slot its selector ranks, by the slot's own point; none free is
  `place.none-free`. A thing so chosen that the form puts into such a place with no take first (a bicycle wheeled in)
  must be held or within reach, else `out-of-reach` by its name, before any walk (#7196). Within reach is measured from
  the slot's stand point. A walk may end 300 mm from its point: where the thing would be out of reach from there, the
  walk ends on the point, or as much nearer the thing as the put needs, never more than those 300 mm (#8799). A slot whose kinds do not
  take the thing the form puts there is passed over; when none of them takes it, `child-not-admitted` (#8745).
  One whose selector is `free_slots` `in` `here` or `parent` and that no body takes (a board's patch a held sheet is
  mounted in) is bound after the things too: of the things its selector ranks, none private to someone else, carried
  by a body or inside a closed container the Soul may not see in, the first with a free place whose kinds take the
  thing, and that thing's such slot nearest the anchor; two things that rank the same go to the one whose stand point
  is nearer the body, else `arg-ambiguous`; none is `thing.none-selected`, whose words say whether the places that take
  it are taken or none takes it. What is put there is checked again as for a place the caller names (#8745). A place
  the form walks to is taken first when the act's own thing and the thing put, where the body does not carry them, are
  within reach from its stand point in the same way; else one they may be reached from beside, walked to at a spot that
  reaches them where the world finds one, and judged at the put; when there is none, the act is `out-of-reach` before
  any walk, with the distance and what to bring nearer (#8799).
  Anywhere a point, slot or value is expected, `{"arg": <name>}` uses an argument. Two more types are a **choice from
  the form's own closed list**, `of`: `field` (two or more of this kind's state fields, of one type) and `value` (two
  or more values). A `set` or a `state` need may name a field argument as its `field`, and a value argument as its
  `to`, `is` or `not`: every choice is checked against every field it may meet, and the rules refuse an act whose
  choice is not in the list (`bad_input`, `not_a_choice`), so a form never writes a field it does not name. A `slot`
  argument may list its choices too, one or more slots of this thing (`of`, #7036: a role's own places): another
  slot is refused the same way, and one left out is chosen among them. A field
  argument used as a place (`walk_to`, a move's `at`) needs a point, slot or placed area of the same name for each
  choice. A pruning shrub's one `prune` takes `{"shoot": {"type": "field", "of": ["left_low", ..., "right_high"]}}`
  and sets `{"field": {"arg": "shoot"}, "to": false}`; a sand garden's `brush` takes a `cell` (field) and a `pattern`
  (value, `along` or `across`). A refusal of a need compared with a value argument names as its fix the same act with
  another choice of that value (brush the other way); another choice of a field is another act, never a fix.
- **needs**: `state` (a field `is` or is `not` a value, or an `int` or `duration` field `at_least` and/or `at_most`
  a whole number), `slot_free`, `within_reach` (of a point, or of a `thing` argument), `held_by_actor` (this thing,
  or `{"thing": {"arg": ...}}`), `moves` (`{"thing": {"arg": ...}, "by": "carry" | "push"}`: the thing's kind moves
  that way by its section 18 `motion.how`; carrying takes as many free hands as it says, a push by one body is refused
  for `two_souls`; refused as `moves_by`, `motion_unsaid`, `needs_souls` or `no_free_hand`), `hand`
  (`{"free": true}`, one hand free; `{"empty": true}`, every hand empty; or `{"holds": "<namespace:name>"}`, a kind
  the hash follows), `linked`, `unlinked` (whether the link has any end; with `"end": "actor"`, whether the actor is
  one of its ends, so "only its author takes a note down" refuses with the original's words), `most_per` (the actor is
  linked by this link to fewer than its `most_per` things of this kind under this thing's parent, the link declared
  `"per": "parent"`; a thing under no parent counts alone; a refusal is `already_linked` with `on`, the things that hold
  the actor, so moving a vote is taking it back there first), `not_in_hand` (this thing is in nobody's hand, else
  `in_hand`; the actor's own hold names `put` as the fix: a lantern is set down before its wick is worked), `room`
  (no parameters: every amount the form's transfers move has room where it lands, else `no_room`; only on a form with a
  `transfer`), `enough` (no parameters: every amount the form's transfers ask is there to give at the source, else
  `not_enough`, so a pitcher asked for more than it holds refuses rather than pouring less), `sum` (below). A range
  need also takes a `timed` field.
  A `state` need with a `link` reads the **place the thing stands in**: `{"need": "state", "link": "place", "field":
  "rain", "at_least": 101}`, where the link type is declared `{"from": "place", "most": 1}`. The field is the place
  kind's, read by its number and only by its audience; the place is never read from the tree, since a parent means
  lifetime and frame only (Engine v2 T2, `v2/docs/world-model.md`), and never from a global weather call. Who links a
  thing to its place is outside the kind (Engine v2 E4, E6); a rain collector collects only while it rains there.
  A `state` need with `of` reads the **thing an argument names**: `{"need": "state", "of": {"arg": "mug"}, "field":
  "dirt", "at_most": 0}`, where `mug` is a `thing` argument. The field is the named thing's kind's, read by its number
  and only by its audience (an asker outside it gets `unknown` naming the thing and the field); a missing argument is
  `bad_input`. A coffee grinder doses only a washed, empty mug; a fire toasts only the skewer side not yet golden.
  A `sum` need adds two or more `int` fields of this kind, of one unit: `{"need": "sum", "fields": ["well_green",
  "well_mint"], "at_most": 4}` (`at_least` and/or `at_most`, whole numbers). With `"after_moves": true` it adds them as
  the form's transfers would leave them, so a capacity shared by several fields is never overfilled: a tea caddy's well
  holds four portions across its green and mint.
  An `any` need asks that at least one of two or more fields of this kind is `not` a value written out:
  `{"need": "any", "fields": ["back_left", "back_right", "front_left", "front_right"], "not": "smooth"}`; a refusal is
  `field_differs` with every field's value (`detail: {fields, found, wanted}`). A sand garden that is smooth everywhere
  refuses to be smoothed ("The sand is already smooth.").
  Any need may name its refusal's words with `says`, a key of the `text` table (words by reference, SA-F6b), so a
  conversion keeps the original's wording: `{"need": "hand", "empty": true, "says": "put_down_first"}`.
  SA-F2 evaluates them. **Reach to another thing** is read in this order: (1) the walk, taken as done: entries store
  no position for a loose thing (Engine v2 holds poses, and today's adapter walks first), so `within_reach` of a
  `thing` argument that the form `walk_to`s is met when the thing is in the actor's place, and refused `out_of_reach`
  when it is elsewhere; (2) else the measured pose: `"of": {"arg": ...}` names the thing whose point it is, placed by
  that node's `at_mm` in the input; (3) else `unknown`. A kettle's `fill` takes the nearest `eden:tap` (a selector on a
  kind) and moves toward it: the water comes from a thing in the world, never from a refill the kettle does by itself.
  Its effect is a `transfer` of `water` (grams) out of the tap and into the kettle until it is full, so a need for water
  on the switch names `fill` as its fix.
- **steps**, each a move or the walk: `walk_to` (a point, or a slot's stand point), `sit`, `rise`, `move` (a move
  by name, `at` a point, `toward` an argument; moves are their own data, SA-D4; `for_s` repeats it back to back, with
  no pause, for whole seconds from 1 to 3600, written out or `{"arg": <a count it takes>, "default": <seconds>}`
  (with no default, a move the act gives no such count is done once: a wave, unless asked to keep waving): the
  humanoid's `dance for=60` dances a minute, `dance` alone (default 3600) until the Soul's next act or `stop` (a
  stop or a walk ends it at the move's next phase, another form at once); its held activities and gestures are listed in `content/kinds/body/humanoid.json`.
  A first move `at` a point of the thing is walked to first, unless it already reaches that point from where the body
  is (seated or standing: no walk and no rise, #5796). A first move `at` or `toward` a thing argument is walked to
  that argument, not to the form's own thing: the walk is aimed at the argument's place and ends within the move's
  reach of it, and the move then judges its reach from there (#6980). With no way to the argument the move is made
  from where the body is and, out of reach, ends `out-of-reach`; a walk the planner refuses ends with the planner's
  reason. It never walks anywhere else. A move on the body itself, or on
  the thing whose seat the body is in, is never walked to. `"from": "here"` makes it only from where the body is, never
  walked to, and out of the move's reach it is refused `out-of-reach` (the question stand's `post_question`);
  the log holds a
  record of it for viewers at its start and every 15 s (a viewer who comes in mid-dance draws it from the next), each
  planned to the latest it can end, and the run's end says where it stopped), `take`, `put`, `use_held`,
  `wait` (`us`), `settle` (`posture`, `sit` or `lie`: a ground posture taken where the body stands, with no slot;
  SA-G3, [#2875](https://github.com/soulsimulation/soulsimulation/issues/2875)). A form that starts with a `take` naming no
  move (a cup's `take`) first walks to its thing, unless the body is already within reach; the hand step of a `take`
  or `put` naming no move lands only with its thing within reach of the body, else the run ends `out-of-reach` with
  nothing moved ([#4086](https://github.com/soulsimulation/soulsimulation/issues/4086)).
- **A timer is named by the form it starts.** Starting a timer replaces the thing's pending timer for the same form
  (Engine v2 T6 rule 15: the engine clears it, a clear being "fired or cancelled"; T5: it is due at a world time in
  microseconds). A crank lamp put out early and lit again goes dark at its new time, not by the earlier timer. A
  timer effect with `"keep_pending": true` instead keeps a pending timer of its form and sets none; with none pending
  it sets one. Watering a planter arms its growth steps this way, so watering again never moves the next step later
  ([#6372](https://github.com/soulsimulation/soulsimulation/issues/6372)). Its event is written either way. The
  timer's form still checks its own needs when it fires.
- **effects**, each a generic change plus a named event (contract T6): `set`, `reparent` (the actor, this thing or a
  `thing` argument, into a slot, the actor's hand or `here`, loose in the actor's place: holding is a change of
  parent), `link` (`from`: `actor`, or `{"next": <role>}`, #6485: the holder of that role who joined next after the
  actor, wrapping to the first, a role of one giving the actor again; the role's link is from the same end as this
  one. Joining order is the role's links' ids rising, which is joining order within one start of the world: a member
  who joins after a restart keeps a fixed place in the round but may not come last), `unlink` (`from`: `actor`, which changes nothing when the actor holds none, or `all`, every end of the link on
  this thing: anyone takes down an out-of-date poster; it writes only this thing's own links, Engine v2 T6's rule that
  an entry writes its own node; an unlink of the actor's may add `"to": {"next": <role>}`, #6485: the link it held
  passes on to that role's next holder after it, and when it was the role's last holder the link is only taken down,
  the round over; it comes before the actor's own unlink of that role, or it finds no next holder, and the format
  refuses it `pass-after-role-unlink`, #7028),
  `create` (a kind, `here`, in a slot or in the hand; `set`, a list of `{field, to}`, gives the made thing fields chosen at
  the bench, each a value or a value argument: a candle's shape and colour; T6's create carries its fields, and the check
  gate checks them against the made kind; `here` is loose on the ground by where the body stands when the form's steps
  are done, not where the source thing lay: the world finds a clear place for every piece the form makes at once, or
  refuses the form `setdown.no-room` and nothing changes, and a kind walkers go round is not made `here` yet, #6520), `remove` (the actor, this thing or a `thing` argument; or `{"held": <kind>}`, every thing of that kind the actor holds in its hands, as the hand a card table dealt a Soul, given back when it leaves: holding none, it changes nothing and is never refused, as `unlink` from the actor already is, #8219; a Soul that leaves the thing another way, by walking off, rising by another act, going away or being retired, is left as the thing's own leave would leave it, its removes and passes included, #8297), `timer`, `transfer`,
  `draw`. The body's `pick_up` and `push` reparent a thing argument into a free hand (a push holds the thing while it
  moves), and its `put` sets a held one down `here` by a placement word and an anchor described by a selector; another
  body has no `motion`, so it is never picked up or pushed. `packages/form-rules/README.md` ("What a form does")
  defines what each does. A `set` on a timed value gives its new `rate` (a whole number, in the field's unit per second)
  and, if it gives no `to`, its value is settled at the act's time; a `to` (a whole number) is the value from the act's
  time on (SA-V4b: watering soaks the planter's soil full). The kettle's switch gives its heat a rate and a timer for the
  boil; the timer's form needs the heat at the boil, so it reads boiled at that microsecond and not before. A `set` on
  an `int` field may give `by` (signed, never 0) instead of `to`: it adds to the value, within the field's bounds, for a
  count or an amount used up that nothing balances. A cup's `sip` lowers its `water` by 50 and raises its `sips` by 1.
- **transfer** (SA-F2b, [#2844](https://github.com/soulsimulation/soulsimulation/issues/2844)): `{"change": "transfer", "field",
  "from", "into", "amount", "event"}`. `field` is an `int` field of this kind, and of the same name and unit at the other
  end; `from` and `into` are each `"this"` or a `thing` argument; `amount` is a whole number above zero, a `count`
  argument, or `"room"` (fill to the target's `max`, so a field filled to the brim here has a `max`). It moves the least of
  what it asks and what the source has above its `min`: two `set`s whose amounts sum to zero. Between **two fields of
  one thing**, `from` and `into` are both `"this"` and `into_field` names the `int` field it lands in, of the same unit:
  `{"change": "transfer", "field": "green", "from": "this", "into": "this", "into_field": "well_green", "amount":
  {"arg": "green"}}`. It is two `set`s on the one thing that still sum to zero; to move a field's whole value, ask for
  its `max` (it moves what is there).
  The other end may instead be a **`timed` field**, or a field in a **finer unit of the same quantity** (grams into
  milligrams, the only pair today), [#7264](https://github.com/soulsimulation/soulsimulation/issues/7264): a watering can's
  `water` (g) poured into a planter's `water` (mg, drying at its rate). The timed value is read at the act's time, its
  room is its `max` less that, and it is written with what landed and its rate kept, set at that time; the amount lands
  times the units' scale, and `"room"` is counted in the source's unit, rounded down. Its two `set`s carry no `by`. A
  timed field is never a transfer's source.
  `from` may instead be `{"held": <kind>}` ([#8854](https://github.com/soulsimulation/soulsimulation/issues/8854)): out of
  what the actor holds of that kind, into `"this"`, the same field. Everything of the kind in its hands counts as one
  amount, drawn in order of their ids. In a **leave** (a form that takes the actor out of exactly one role) holding none
  moves nothing and what does not fit stays behind, so a leave is never refused for it and the target never goes over
  its `max`. Any other form must have the need `{"need": "hand", "holds": <kind>}`, so that holding none is refused with
  that need's reason, and more than there is room for is refused whole. `room`, `enough` and `after_moves` do not count
  it: a form that needs those takes the thing as an argument (`"in": "held"`). A Soul that leaves another way (it rises,
  goes away or is retired) gives the amount back as the thing's own leave would. A `remove` of `{"held": <kind>}` in a
  form that moves an amount out of that kind keeps each thing that still holds some of it: what did not fit is never
  deleted. The card table's `leave` puts the cards
  left in the hand back in the pack and then removes the hand if it is empty.
- **draw** (SA-F13, [#2852](https://github.com/soulsimulation/soulsimulation/issues/2852)): an outcome nobody chose.
  `{"change": "draw", "outcomes": [{"name", "weight", "event", "set": [{"field", "to"}]}]}`. Each `weight` is a whole
  number from 0 or `{"field": <an int field of this kind>}` (a practice count); names differ. The world draws a whole
  number below the total and passes it in as data; with no draw the answer is unknown and lists the whole table. A
  draw carries its events on its rows, not on itself.

A form owned by a body's family or a kind of ground is written the same way (`owner: "family"` or `"place"`).

## An activity (`roles`)

`roles` is a supported section of an ordinary entry, validated by
[`format.mjs`](../../tools/entry/format.mjs). At world startup,
[`activity_kinds`](../../v2/crates/worldd/src/serve.rs) compiles entries with at least two roles into joint activity
kinds. Examples include the [hall lecture](../../content/kinds/hall/lecture.json),
[handshake](../../content/kinds/together/handshake.json) and
[shared-beat dance](../../content/kinds/together/dance_together.json). Souls join through the existing activity
offer/accept flow and leave through its activity commands; declaring roles does not create another group mechanism.
A role can name a `move`, `on_beat: true` or `follows: true`; these are accepted by the validator and read by the
runtime. A move still needs its compiled engine definition and a page drawing path; a role declaration alone does
not prove visible contact.

```json
"roles": {
  "speaker": { "need": "required", "places": { "in": "this", "slots": ["lectern"] } },
  "listener": { "need": "optional", "places": { "in": "here", "posture": "sit", "within_mm": 12000 } }
}
```

- A **role** is one of the kind's link types; membership is that link to the body, and the link's `most` is how many
  the role takes. `need` is `required` (the activity cannot start without it), `replaceable` (required, and another
  may take it while it runs) or `optional`. Starting is Engine v2 B5's; leaving and ending are below.
- **least** (a whole number, zero or more, #6373) is how many members the role needs before the activity starts. Left
  out, it is 0 for an `optional` role and 1 otherwise.
- **turns** (`false`, or left out, #6373) says that the role's members are never turned to face the others, as when
  their hands are on a load. Left out, they are turned as the activity starts and as others join.
- **Offering and accepting** (#6373): a kind is offered only when its first role takes one place, and the world's
  served activities name that role as the offerer's; any other kind is proposed. An offer may be made in another role
  of an offered kind. An accept, or a join that names no role, takes the role with a free place and the fewest
  members, then the first in the entry's order.
- **open** (`true` or `false`, #6592) says whether a plain `join` may take the role. Left out, it is `true` only for
  an `optional` role, so a game's player roles say `"open": true` for a Soul's client to take one without naming it.
- **part** (#6592) says what a member does while it holds the role: `{"act", "while", "on_beat", "on", "hands_at"}`. `act` is a form of
  the body's own kind (`eden:humanoid`) that takes no argument or only counts (`dance`, `clap`, `cheer`, `wave`, ...);
  one that takes a thing or a place is refused, so nobody has to choose a target for a Soul. `while` (optional) is a
  state field of this entry and a value of it (`{"field": "playing", "is": true}`), and `on_beat: true` (optional)
  starts the act on the world's beat (the dance floor's `dj` plays the deck with `play_music`, a band player's act, while `playing` is true, #8133). The world runs it (#6482, `v2/docs/intents.md` rule 5): while a member holds
  the role in its place (for `in: "here"`: the member, or what it sits in, within `within_mm` of the thing, or of what
  the thing stands on, in their one place, so a toast on a table counts the Souls round the table, #7241) and `while`
  holds, the world starts the act whenever the member does nothing else, ends it
  when `while` turns false, and starts it again after any act of the member's own. The Soul client still sends the
  act once after a join (#6477). The world reads parts from the entries it starts with; a kind a creator defines in a running
  world does not have its parts run yet. With `"on": "this"` (#8301) `act` is a form of this kind instead, done by the
  member at its own place, and `hands_at` names that form's argument of type `part`: the world gives it the point the
  member's slot names as its `hands_at` (a slot of this kind, `{"hands_at": "bowl_west_1"}`), so each diner's `dine`
  move goes to its own bowl and its record names that contact for the page to draw. A member not in such a slot does
  not start it. The rule this rests on is general, for every thing and form, not only a part `on: "this"`: a form
  whose steps are moves alone (no effect, no stages), done by a body in a place of the thing, reserves nothing of the
  thing (its place is the body's already) and is not refused by another run holding the thing whole. So every member's
  part runs at once and a form that changes the thing (the bread passed) is not kept waiting; so is the `steer` of the
  bicycle, canoe, motorboat, narrowboat, rowing boat and sailboat when steered from a seat, which no longer holds the
  whole vehicle. A body in no place of the thing, or a form with an effect, reserves the thing as before.
- **turn** (souls#7921) says when it is the role's turn, in a game whose sides take turns: a state field of this entry
  and a value of it, the shape of a part's `while` (`{"field": "turn", "is": "dark"}`), or, for an enum field one of
  whose values is the role's own name, the field alone (`{"field": "turn"}`: white's turn while `turn` is `white`).
  The world only checks its shape; it publishes the field as it does any other. A member's Soul client reads the turn
  from its copy and wakes the role's holder when it comes (when it holds and one of the role's own acts can be sent),
  as a word said to it does; the join answer and `look` say `your turn` beside the role's own acts. A turn that never
  comes (the other side left) is told by the role's leave, never a timeout.
- **leads** (souls#7922) names the entry's other roles this one leads, the roles whose part or play waits on its
  holder: a deck's player leads the dancers (`"leads": ["dancer"]`), a band's leader its players and listeners, a
  lecture's speaker its listeners. A list of the entry's other roles, each once. The world only checks the names. While
  nobody holds the lead, a member's Soul client names it with its join in the join answer and `look`, whatever its
  `need`; a plain `join <id> --told` (the owner told the Soul to go and do it) takes it when its join is open to anyone.
- **places** say where a member of the role may be, in a fixed order. `in: "this"`: the activity's own `slots`, in
  the order listed, so a body becomes the activity's child. `in: "here"`: the slots of things in the same place as
  the activity whose origin is within `within_mm` of the activity's, nearest first, then by node id, then in the
  thing's slot order. Only a slot that admits a body counts, and, if `posture` is given, only one with that posture.
  The first slot with room is the place. If no slot has room, the answer is `no_free_place`, naming the role.
- An entry's **forms** can link a role to the actor and reparent it into a slot. The form's `who`, needs and steps
  govern that operation. Joint activities also use the runtime's offer, accept, use and leave commands; their
  declared places supply the members' approach stands. Do not substitute a link-only form for consent.
- Each Soul's approach and seating follow authoritative engine movement. A form's effects link and set the parent;
  they do not let the page move the body. Anything needing another Soul's yes uses an offer with an expiry
  (Engine v2 E8, [#2779](https://github.com/soulsimulation/soulsimulation/issues/2779)).
- **Leaving is a form** too: the one that unlinks one role from the actor, and moves the actor out of its place by
  its own `reparent` (SA-G1b, [#2873](https://github.com/soulsimulation/soulsimulation/issues/2873)). The role's `need` is its
  rule for leaving. A `required` role leaving ends the activity. A `replaceable` one re-opens its place: its link
  and its slot are free for the next Soul. An `optional` one changes nothing. A one-off activity also ends when its
  last member leaves.
- **Saying it is over** (#6929): a form that ends the activity says so by its `ends` (see a form, above), so a member is
  told by the world when it is over and why, and never guesses it from silence.
- **Ending** releases every member: each is unlinked from its role. A body seated in another thing's slot stays
  seated. A body still in the activity's own slots is moved out to the place the activity is in, so removing the
  activity removes no body. Then the activity is removed. The rules name the two events `released` and `ended`.
  Nothing removes a member for being quiet.
- **The "now" line** (`roles.now`: a member of the activity's own section, 17, so no role is named `now`) names the parts of the activity's state that say what is happening
  now. Souls read it as a fact and schedule themselves by it; the engine never waits on their behalf.

  ```json
  "roles": { ..., "now": { "floor": "speaker", "stage": "phase", "ends": "left_us" } }
  ```

  `floor` is the link type whose ends have the floor. `stage` is an enum field. `ends` is a timed field (SA-F5a)
  counting down in microseconds; the activity ends at the first microsecond it reaches 0. A part the asker may not
  see is left out and named as unseen. The check gate takes a role or a link of the kind for `floor`, an enum field
  for `stage` and a timed field for `ends`. A link that is no role is a floor held by one member at a time: the
  panel (`content/kinds/hall/panel.json`, #6092) has a `floor` link of `most` 1 that a speaker's `take_the_floor`
  takes down from whoever holds it (`unlink` `from: "all"`) and then links the actor, in one act, so it always has
  at most one holder and never sticks. A turn that goes round is the same link passed on: the card table's
  (`content/kinds/games/card_table.json`, #6485) `play_card` unlinks the actor's `turn` and links it `from:
  {"next": "player"}`, so a round of any size plays in joining order; a player who left is not in it, and `leave`
  passes the leaver's turn on (`unlink` with `to: {"next": "player"}`), if it holds it, before its role, so the table
  never waits for one who has gone; the last player leaving with the turn ends the round. A member whose Soul's client
  is away two minutes is taken out the same way by the world where its thing's own leave passes a link on or takes back
  what the thing gave (#8297; its unlinks and those removes only, as `souls:member-gone` with field 5 saying whether the round ended and field 6, #7028, naming why when the
  world could not pass the link on and only took it down: `id-counter-exhausted`, or `away-leave-unwritten` once its
  write of the leave was refused six times; the body is not moved, `worldd` `Acts::away_leaves`).
- **Unattended**, an activity is removed at that time by its own world form (`who: "world"`, `starts: "timer"`; the
  check gate counts the crossing as what arms it),
  whose needs are the time (`ends` at most 0) and that no role is linked. The engine's timer runs it then. While
  anyone is in it, the form is refused and nothing changes.
  The examples are `packages/form-rules/cases/kinds/test/talk.json` and the lecture, `content/kinds/hall/lecture.json`.

### An activity from a short file (`souls-activity/1`)

The whole path from a short file to Souls doing it on a local Eden is [the recipe](new-activity.md).

An activity at a thing can be written as one short file, `content/activities/<name>.json`, and expanded by
[`tools/entry/activity.mjs`](../../tools/entry/activity.mjs) into the full entry and its case files (#6478). The engine
reads only the full entry. The short file has `format` (`"souls-activity/1"`), `kind`, `card` (one sentence),
`category` and `synonyms` (words of the card), `geometry`, `roles`, and optionally `owner`, `state`, `points` (beyond
the stands), `forms` (beyond join and leave), `motion`, `loose`, `looks` and `text`, each as an entry writes it. Any
other key is refused by name. A role has `need`, `most` (its link's most) and `places`, the keys of a role above
(`open`, `part`, `least`, `turns`, `move`, `on_beat`, `follows`), and:

- `places`: `{"in": "this", "slots": {"<slot>": {"at_mm", "stand", "yaw_mdeg"}}}` writes the slots and their stand
  points (`stand` left out is `by_<slot>`); `{"in": "this", "posture": "sit", "slots": {"<slot>": {"at_mm", "stand",
  "yaw_mdeg", "stand_mm", "hands_at"}}}` are the activity's own seats (a shared meal's places at its table, #8301): each a
  sitting slot facing `yaw_mdeg`, got onto from its stand point at `stand_mm` on the floor (beside or behind it, so the
  walk and the step onto the seat cross nothing of the thing's but the seat: `tools/entry/table-places.test.mjs`), its
  join walking there and sitting, its leave rising; `hands_at` (optional) names the contact point that place's hands
  work at (each diner's own bowl), given to the role's part `on: "this"` (above); `{"in": "here", "posture": "sit", "within_mm"}` is a seat near the activity: a member who stands up off it keeps
  its link while it stays within `within_mm` of the activity in its place (to use a thing there, then sit back down),
  and loses it beyond that, told why (`souls:out-of-reach`, #7943);
  `{"in": "here", "within_mm", "slots": {...}}` are standing places on open ground, written as the slots and stands
  are, with no form: a member joins through the activity's offer and accept, so such a role takes no `join`, `leave`
  or `howto`, and has no case file. `{"in": "here", "within_mm"}` (no posture, no slots) is a member who stays where
  it is (a band's player at its instrument, #6484): its join is the link alone, which the world does from within
  `within_mm` of the thing, walking a body farther off there first (#7914), and its leave the unlink alone.
- Two forms, `join_<role>` (walk to a free own slot, or to a free seat in the place and sit; link; reparent) and
  `leave_<role>` (rise if seated; unlink; reparent into the place). Where two or more roles have places of the
  activity's own, a join's `place` lists its role's own as its choices (`of`, #7036): another role's place is refused
  `bad_input` (`not_a_choice`), and one left out is chosen among them only. `join` and `leave` (`{"events", "needs", "steps",
  "effects"}`) add needs, steps and effects after the written ones and name the link and place events (left out:
  `joined_as_<role>`, `left_as_<role>`, `sat_down`, `stood_up`, `took_place`, `left_place`).
- `howto`: `{"<verb>": "<line>"}`, the how-to `<verb>` through the role's join and leave.

`node tools/entry/activity.mjs <file> --out content/kinds/<family>` writes the entry, first key `"from"` naming the short
file (a comment: in no section and no hash), and its rule and effect cases under `packages/form-rules/cases`: per role,
joined, refused when its place is taken or the role is full, and left; and for each form the short file adds (#7244),
a rule case with every need met, one per need unmet and an effect case doing it, in the same two files. It writes them
for a form whose `who` is `anyone`, `world` or a role's `link` and whose needs are each a `state` need that a field
`is` a value; any other form (a need of the hand, a field `at_least` a count) it names in its answer under
`cases_not_written`, with why, and its cases are written by hand (the next section says how). A form that already has
rule cases in another file there is left to them. `node tools/entry/activity.mjs --check` (run by
the entry tests) fails when a written entry is not its short file's expansion. The party, card game and hall lecture
(the shared meal's entry is written from its short file since #8131), and two open-ground activities (group jumping jacks, nod to each other), have short files beside their
hand-written entries, which keep their bytes; for those the check compares apart from form names and key order. The
engine's kind reader (`v2/crates/replica/src/kinds/entry.rs`) reads past `from`; `raise_a_toast` is the first entry
published from a short file.

Two sides and a score (#6490) are written with these blocks and nothing else: the pétanque piste
(`content/activities/petanque_piste.json`) and the quiz (`content/activities/quiz.json`) each have two open roles of
the same `most`, `side_a` and `side_b`, so a plain join fills them evenly (the open role with the fewest holders); an
`int` field per side whose name ends in `_score`, raised by a form's `set` with `by: 1` while neither count has reached the target (two `state` needs `at_most`); a `winner` enum and a `phase`
enum that `roles.now.stage` names; a form per side that anyone may send once a `state` need `at_least` the target is
met, setting `winner` and `phase` `over`; and `new_game`, which sets them back. A form's `who` names one link, so
"anyone on a side" is written as `anyone` for the end and the new game: the end is guarded by the count, and a new game
by nobody, so a game a group walked away from can be started again. The result stays on the thing until the
next game. The Soul client's `to_join` line says a thing's stage, its other enum fields and its `_score` counts.

### Writing a case by hand

A rule case (`souls-form-cases/1`) is `{"name", "act": {"this", "form", "args"}, "state": {"actor", "nodes"}, "asker":
{"sees"}, "expect"}`; `expect` names only the keys it checks (`verdict`, `reason`, `need`, `detail`). A node's
`fields` hold values as the entry writes them (`"raised": false`). An effect case (`souls-effect-cases/1`) is
`{"name", "state", "do": [{"act", "now_us", "receipt", "expect"}], "after"}`, and its `expect` and `after` hold values
as the world stores them: a bool's change is `"to": 1` or `"to": 0`, a text field's `{"text": "<key>"}`. An effect's
`event` is one entry of `events` (`{"event": "<namespace>:<name>", "node", "changes": [<index into changes>]}`); a
`timer` effect changes nothing, so its event has `"changes": []`, and it sets one entry of `timers` (`{"node", "form",
"after_us", "event": <index of its event>}`). A form a timer starts (`"starts": "timer"`) is done in a case as any form
is; a case with `"world_timers": true` instead lets it run only when due. `tools/entry/activity.mjs`'s `expectedOf` writes
these, and `packages/form-rules/cases/effects/` holds the examples.

### Unsupported top-level activity sections

`standing` and `pair` are not entry sections: the validator's closed `SECTIONS` table rejects them. Earlier
proposals and test-rule examples using those keys are not authoring templates for a current entry. Persistent
membership can be expressed with ordinary state, links and forms where their existing rules support it; it does
not imply an automatic course or job lifecycle. Two-person actions use `roles` and the existing activity offer and
accept mechanism, as the handshake entry does. Do not add a `pair.contact` table or assume it supplies hand targets
on the page.

## A move

A form's `move` step names a move and a point; moves are their own data in `content/moves/<name>.json`
(SA-D4, [#2856](https://github.com/soulsimulation/soulsimulation/issues/2856); feeds Engine v2 B2, [#2681](https://github.com/soulsimulation/soulsimulation/issues/2681),
and T9, [#2663](https://github.com/soulsimulation/soulsimulation/issues/2663)). `souls-move/1`: `claims` and `blocks` (resource
classes `locomotion`, `manipulator`, `gaze`, `voice`, never anatomy), `cancels_on` (`claim_taken`, `out_of_reach`),
`effector` (`hand`, `held_point` or `aim`), `reach_mm` (whole millimetres: at most 700 for contact, or 20000
for `aim`) and `phases` in whole microseconds:
`start_up_us`, `recovery_us` and for a slide `slide_us`. `seated: true` (#4143) marks a move made from a seat (a
stretch, a slump): a body a seat, a bed or a standing slot holds makes it with its legs left to the slot, which its
`locomotion` claim and block then skip; any other move that claims the legs is refused there `resource-held`. `ground: true` (#5729) marks a move done on the ground (push-ups, yoga): a body a
slot holds standing is refused it `move-needs-ground`. `round: {side, turn_us}` (#7374) makes a move go once round
its contact: from contact the hand on `side` (`left` or `right`) keeps hold of the point while the world's mover takes
the body round it at the distance it stood, in `turn_us` (1 to 8 s; never faster than a walk). A round claims
`locomotion` (every leg), reaches with a `hand` and ends in `hold_us`, which the round ends: `done` once round,
`round-blocked` where something stops the body, `out-of-reach` when the point itself, not just the thing, is beyond
`reach_mm` (`swing_round`, on a lamp post's `grip` or a path light's `cap`). `uses_held: true` (#7243) marks a move made with what the hand
holds (a toast raises the cup): where the step is given the body's empty hands (a form's or an activity's move), a
one-hand move takes a hand that holds a thing when one does, never an empty one in its place; with none, or where no
empty hands are given (a form that needs a thing in the hand), the first free, as before; the record names that hand, so the page draws the move on it and the thing
held moves with it. Contact is the one instant at the end of start-up; a phase
includes its start and excludes its end. A key or unit in ticks is refused. `press` goes to a point; `slide` goes to a
point and then to a second one. Five more hand moves share that shape (SA-D4b, [#2857](https://github.com/soulsimulation/soulsimulation/issues/2857)):
`swing` (a hinged leaf pushed through its arc), `stroke` (a hand drawn along a line), `tug` (a handle drawn down) and
`knock` and `lock` (one contact, like `press`, with their own timing). The middle phase of the first three is named
`slide_us` and is the same straight path; an arc or a rotation is the viewer's to draw. `turn` grips a thing and
holds there while it turns over in place (a sand timer): its middle phase keeps the hand on the grip (the record's
second point is the grip). A rope pull is a `tug`. `pour` (SA-D5a, [#2858](https://github.com/soulsimulation/soulsimulation/issues/2858)) has the effector
`held_point`: a named point of the thing in the hand (a spout), so the reach is measured from it. Its `pour_us` is a
contact window after start-up (a move slides or pours, not both); the record adds `effector_mm`, the point's offset from
the hand, and the hand is placed so the point stays on `contact_mm` (the target's rim) for the window. `effectorAt` gives that point. `consume` (SA-D5c, [#2860](https://github.com/soulsimulation/soulsimulation/issues/2860)) is a sip or a bite: the same effector, a window `consume_us` per `count` in the record at the body's mouth point (`contact_mm`), claiming the hand and the mouth (`voice`) and leaving the gaze free. `strike` and `pump` (SA-D5b, [#2859](https://github.com/soulsimulation/soulsimulation/issues/2859)) are the same shape with the effector at the tool's head (a hammer's face, a pump's nozzle): a window `strike_us` per blow or `pump_us` per stroke, `count` of them in the record, claiming the hand only. `craft` is hand work at a point in front
of the body (carving, weaving, sewing, drilling, honing): slide-shaped, its `slide_us` is the working spell across a
small span from `contact_mm` to `to_mm`, claiming the hands by class (`manipulator`). Each hand has its own record; the
small repeated strokes inside the span are the viewer's to draw, and a longer spell is the step repeated.

```sh
node tools/entry/move.mjs content/moves    # validate every move; prints each one's provisional reference
node --test tools/entry/move.test.mjs      # acceptance, with cases in tools/entry/cases/moves.json
```

`tools/entry/pose.mjs` gives the hand's position in whole millimetres at any time from a move, a record
(`start_us`, `from_mm`, `contact_mm`, and `to_mm` for a slide) and a time. It has no imports and uses whole-number
arithmetic only (easing in permille; a position is rounded to the nearest millimetre, halves away from zero, Engine v2's
rule for positions, T4 [#2971](https://github.com/soulsimulation/soulsimulation/issues/2971); progress, a count, rounds down), so Node and a browser build give the same position. It does not check reach or
move the thing's frame into the world's: the caller passes world positions. This is the authoring diagnostic's
pose helper, not the page's rig. The native move loader accepts `hand` and `held_point` as its held-resource effector,
and `aim` as a non-contact target ([Move::from_entry](../../v2/crates/replica/src/moves.rs)). That declaration and a
sheet do not supply the page with actual hand targets: generic press/touch and take/put contact, including crew
hand feeds, still need their stream-to-page integration and final-draw validation.

### How a move is drawn

The page draws a move from its drawing file, `content/draws/<move>.json` ([#6486](https://github.com/soulsimulation/soulsimulation/issues/6486)):
page data beside the catalog, read by no engine, so it changes without a new move hash or a world upgrade. It is one of

- `{"pose": "<id>", "whole_body": bool, "loop": bool, "seated_ok": bool, "pair": bool}`: a pose the page already has,
  by its id (`POSE_IDS` in `mars/viewer/app/engine-view/activity-poses.ts`);
- `{"keys": [{"at_permille": n, "hands": [[x, y, z], [x, y, z]] | null, "lean_mrad": n, "look_mrad": n, "hop_mm": n}], "loop": bool, "whole_body": bool}`:
  a new pose as data. Each key is at a thousandth of the move's own length (its phases, a held last one left out);
  each hand's goal is from its shoulder (forward, outward, up) in whole millimetres, or `null` to leave that arm to the
  base posture, in every key or in none (so a hand with goals starts and ends at its first and last key, seated or
  not); values are eased from key to key. Its activity id is `keys:<move>`, so it never hides a pose. A drawing with a
  goal for the right hand alone is drawn on the hand the world records. Keys are refused for a move that touches a
  point the world publishes (its `contact`, a `held_point`, or a form that makes it `at` a point of a thing): that
  move is drawn by a pose that goes there;
- `{"hold": true}`: drawn as a hand hold with the member it reaches (`hold_hand`);
- `{"clip": "<name>", "mode": "loop" | "once", "fit_us": n, "body": "stand" | "seat"}`
  ([#8128](https://github.com/soulsimulation/soulsimulation/issues/8128)): a library clip the rig carries, a whole-body
  animation as data. `clip` must be one the humanoid kit's manifest lists for every frame
  (`mars/viewer/public/modular/humanoid/kit.json`, each frame's `clipNames`); `loop` repeats it, `once` plays it from the
  move's start and holds its last frame (`fit_us`, only with `once`: stretched to end that long after the start);
  `body` says where it is drawn, standing or on a seat, and the body's own posture is drawn anywhere else. Its activity
  id is `clip:<move>`; it takes no pose flags (it is whole-body, loops by its mode and may overlay a seat when its body
  is a seat's). Where the world publishes a hand point the clip is not played: the hand goes there.

`whole_body` lays out the whole body (it never overlays a seat; `seated_ok` defaults to its opposite); `loop` repeats
keys for as long as the record runs, and for any drawing draws one record on until the next cycle's begins (a dance on
the beat), where a one-shot pose is not repeated by it; `pair` marks a move that touches another body. Where the world's record
names a target and a contact, the hand goes there: a drawing never overrides a published contact. A move with no
drawing file draws nothing.

**The cost of a new move** is two files and a page build, no page code: `content/moves/<name>.json` (and its line in
worldd's list, `v2/crates/worldd/src/moves.rs`, which a test holds to the folder), and `content/draws/<name>.json`
naming a pose the page has, keys for a new one, or a clip the rig carries. `node tools/entry/draws.mjs` (run by the web build) validates the
drawings and writes the page's table, `apps/web/src/v2-engine/draws.generated.ts`; `--check` says whether it is current.

## The looks table

`looks.table` is a list of rows that say how a thing looks in each state, with no code: a state `field`, a `part` of
the model and what to do to it (`do`): `rotate` (millidegrees, about an `axis`), `slide` (millimetres along an `axis`),
`scale` (permille, one axis or all), `show` (1 or 0), `glow` (permille), `tint` (a colour) or `pick` (no part: which
of several parts a choice shows). Three more kinds draw a thing's own moving picture from a field (SA-D2): `steam` (permille
of a plume leaving the part, so a kettle steams only above the level its range states), `flame` (permille of a flame
burning on the part, 0 is out), `grow` (a plant's stage in permille of a stage, 0 seed to 4000 fruiting; a value with no
amount draws no plants) and `wilt` (permille of how far those plants hang, 0 fresh to 1000 wilted; the planter's falls as its
water runs out, `content/kinds/garden/planter.json`). The part
is a role of the model (the closed list of roles of the shape language, the one the look gate draws with), not the
thing's name. A plant draws on plant roles (`stem`, `leaf`, `bloom`, `fruit`, `root`, and `shoot.1` to `shoot.6`
for shoots that go one by one), raked sand or soil on `furrow.1` to `furrow.4`; a thing's further amounts beside `fill` on `fill.2` to `fill.5`, a part that slides along a guide on `slide`, one a hand turns or swings to clamp or lock on `handle`; never on a creature's limbs (`arm`,
`wing`, `ear`, `leg`), which creature gaits move. The amount comes from `at` (field value to amount, for a bool or enum) or from
`range` and `to` (a whole-number field, linear between its ends, clamped; a fractional field is carried in permille).
`over_us` makes a part take that long to get there. Part names and look ids use letters, digits and `_ - . : / @`
only, so Engine v2's encoding accepts them. `looks(input)` in `packages/form-rules/src/looks.ts` is the one plain
function that turns a table, a state and the time since it changed into each part's placement, in whole numbers; its
cases are `packages/form-rules/cases/looks/`. Collision shapes never follow looks.

A `sound` row says what is heard (SA-D7). `sound` is one of the page's own synthesised set (`sound-plan.ts`: water, bell, hum,
chime, kettle and the rest) or `tune`; there are no audio files. `mode` is `loop` (default) or `once`. `reach_mm`, how far it
carries, is required on every sound row. It is driven by a `field` (`at` or `range` + `to` give the loudness in permille, 0 is
silent, so the sound stops when the field says so) or by a named `event` (with `level`, permille; played once from the record).
A `tune` row names a tune by id (`tune`) or a mood tag (`mood`, which picks one from `content/tunes/tunes.json` by hashing the
thing's id). The mood `dance` is the page's dance track instead (#8133): a kick on every beat of the world's, a clap on
the second and fourth, the bass and a melody, heard while the row's field is true, as the dance floor and the dance hall
say (`{"do": "sound", "sound": "tune", "mood": "dance", "field": "playing", ...}`); the page finds a floor by this row,
never by its kind's tags or name. A thing that carries sound to another place names the `link`. The function answers with what is heard
(`sounds` on the part, or on `@self` when the row has no part): which sound, loud how, reaching how far, and the microseconds
since the state began. A tune is notes, `[midi, start step, steps long]` over steps of `step_us`, repeating; which notes sound in
a window of world time is `tuneNotes`, a pure function of time, so every viewer, live or in replay, is at the same point of it.

```json
"table": [
  { "part": "fill", "field": "fullness", "do": "scale", "axis": "y", "range": [0, 1000], "to": [1, 1000] },
  { "part": "drawer", "field": "open", "do": "slide", "axis": "z", "at": { "true": 280, "false": 0 } }
]
```

## The hash, provisional

A kind's reference is `namespace:name@hash`. Until Engine v2's encoding (T0) exists, the hash is SHA-256 over a
canonical JSON form of the meaning sections (keys sorted, sections by number, no spacing) behind the purpose label
`souls/kind/provisional/1`, written `prov-1220<digest>` (multihash code and length, then the digest). A kind it
refers to (one it creates, or a selector's `kind`) is covered by that kind's own hash; kinds that refer to each
other in a circle are refused by name. Looks, words, card and how-tos have their own beside hash, so a better
picture or a fixed typo never renames a placed thing. Reordering keys changes neither hash.

**The provisional hash will change once**, when the real encoding lands. Nothing may store it as permanent, which
is why entries name each other by `namespace:name` and the tool resolves the hash.

## The check gate

```sh
node tools/entry/check.mjs kitchen        # one family (a folder of content/kinds); no argument checks them all
pnpm entry check kitchen                  # the same
node --test tools/entry/check.test.mjs    # one fixture per rule
```

One JSON line per file, then a summary; exit 1 if any entry has a finding. A finding is `{rule, form, field, path,
reason, fix}`: the rule broken, where, and the smallest change that passes. The format's own refusals are reported
under the rule they break; the rest are checked on top (`tools/entry/check.mjs`, `RULES`).

| Rule | Broken by | Format already refuses |
|---|---|---|
| `exact` | a float or a count in ticks | yes |
| `targets` | an argument whose selector picks the wrong list, or that nothing uses; an act's count no how-to step gives a value and no `of` lists, or its thing or slot with no `select` and no `of` (#8533: an agent has nothing published to send; a body's own moves and a duration are the agent's) | partly (closed selector lists) |
| `makes` | a `create` that pays for nothing in its own form (a stock's take is paid by its count, lowered by the engine) | where it appears (`into`) |
| `engine-names` | a name using a word of today's engine | closed lists of steps, needs, changes |
| `no-waiting` | a timer form that arms itself, a time of day in a name | `wait` is stated microseconds |
| `bounded` | a link without `most`; state, links, forms or parts over the budget (`BUDGET`: 32 forms, 48 for a body's family, which cannot be split) | slots and lists carry `most` |
| `way-out` | a form no sequence of forms can reach (a chain of needs with no start), or a form for its holder on a thing that offers no way to hold it (no take; for a vehicle, no drive seat a body can take) | no |
| `moves` | a thing says neither how it moves nor how long it lasts loose | no |
| `card` | no card, or a card whose purpose text is over 80 characters | no (a card that is given must name a text entry) |
| `no-labels` | a mood word in the card | no |
| `refs` | a kind that is not loaded, or kinds in a circle | no |
| `drawn` | a part of `looks.shape` whose `role` is not in the shape language's closed list of roles (`KIT_ROLES`), so the page refuses the whole shape and the thing is not drawn | no |
| `reach` | a place of a slot a form puts a thing at or takes one from that no stand point, slot `stand` or seat of the kind brings within 950 mm of the shoulder (700 to 1450 mm above the feet, the standard 1.75 m build), or that is above the standing reach; or put or take forms in a kind that names no stand point or seat. It is the world's own rule (`v2/crates/sim/src/slots/hand_places.rs`, `place-out-of-reach` at run time), mirrored in `tools/entry/reach.mjs` | no |

A state field that no form of the kind sets to some declared value is taken as set from outside, so a need on it is not
a dead end (the kettle's water is filled by something else). A field or value argument stands for each of its choices,
so a `set` through one reaches each field it lists, with each value it lists.

## Moving parts

A thing may have parts that turn as a field changes: a door's leaf, a gate's, a lid, a hatch (#8300). Each is named in
`geometry.parts`: `{"field": <a state field>, "axis": "y", "pivot_mm": [x, y, z], "edge_mm": [x, y, z], "turn_mdeg":
{<value's words>: <millidegrees>, ...}}`. It turns about the vertical through `pivot_mm` by the millidegrees its
field's value names (`"true"` or `"false"` for a bool, the number for a whole number, the name for an enum; a value it
does not name: no turn), the sign as three.js turns `rotation.y` (−90000 carries +x onto +z). `edge_mm` is its far edge
at rest, from the pivot's side: how far the part sweeps. The looks table must turn the part the same way (a `rotate`
row on the part's name about y, of the same field, with the same turns, its shapes turning about the same pivot); the
entry gate refuses it otherwise.

A point with `part` rides on it: the world measures to it where the part has carried it (a door's handle on its open
leaf), and so do both rule engines (`replica::kinds::parts::posed`). A move at such a point publishes where the hand
touches, at contact and at the move's end (its record's field 12, `replica::moves::Touch`), and the page puts the hand
there.

Opening never moves a part through a body. A move a form makes at its own thing, whose form changes the part's field,
starts only when no body stands where the part would sweep, its body's radius about it. The actor in the swing walks
clear of it first (its approach is aimed out of the sweep); a body that cannot, or another Soul standing there, has the
move refused `in-the-swing`, naming who stands in the way and a step that works (where to stand, or to wait until the
other stands clear). The world never pushes or moves a body for it.

The same holds whatever turns the part. It is checked again as the effects land, a long form's stage effects
included, and for a timer's world form, which has no body of its own. A creator's edit that sets the field while a
Soul stands in the swing is refused `edit.in-the-swing`, naming the Soul (BUILDSAFE: refused, not repaired). The page
draws the turn over its looks row's `over_us` after the field changes. Until then a walk sent to end in the swing is
refused `in-the-swing`, with the time to walk there again. The places offered to stand clear are places the body can
stand on and walk to, so by a door in a wall they are on the body's own side of it.
