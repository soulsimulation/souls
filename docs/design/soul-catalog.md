# The Soul catalog: what a row is, and how a creator's names reach it

**Design for the Soul client tranche ([#6050](https://github.com/soulsimulation/soulsimulation/issues/6050), task K01,
[#6051](https://github.com/soulsimulation/soulsimulation/issues/6051)), 5 December 2026.** It settles the data model the
build tasks K07 to K19 build against. It authorizes no work by itself: each task is its own issue. Read from the code
on main `45a7c9a1c`; where this page and the code differ, the code wins and this page is fixed.

Words: the **client** is the program an owner's agent runs to control a Soul. The **copy** is the client's local copy
of the world, held by its background process (the daemon). The **catalog** is that copy as the agent sees it. A
**row** is one node of the world as the catalog shows it. A **creator** is the one god of a world.

## Decisions of 6 Dec 2026

Binding, from the search lane's tracker [#6389](https://github.com/soulsimulation/soulsimulation/issues/6389). They add to this page; they withdraw nothing in it.

- Three layers of names meet in one search space: the world's own words for a kind and its parts; the god's labels
  for things and places; and the conventions of the god's agent ("also called", "used for", the place path).
- Two stored fields join section 9's list: a node's uses (field 109, #6447) and a world's own words for a kind
  (field 110, #6449). A kind's card carries its other names (`card.aka`) and its named parts (`card.parts`).
- Meaning is written when a thing is named, by the god's agent, which has a model. A Soul's `find` only matches
  and ranks: no model and no embedding at query time.
- The write side is the god's: `label --on <thing>`, `names todo`, `names apply`, `names export`, `names check`,
  and a `search` that reads the same copy a Soul would. A naming pass on a production world needs the owner's yes
  and is capped in bytes.

## 1. Decisions in short

1. **A row is a node.** There is no side table. Everything the catalog knows about a thing is a field on its node in
   the world, a fact the client works out from nodes, or its kind's entry. This is true today and stays true.
2. **A named place is an `eden:place` node under the open ground**, also when it is a room inside a building. It
   holds a name, aliases, a description, an outline in the world's frame and, inside a building, which building and
   which level. This needs no change to the world: the kind and the edit exist today.
3. **A labelled part is a thing of one new library kind, `eden:part`**, with no model and no solids. It may borrow
   another kind's acts ("this is a fridge"). This needs one content file in the kind library, no engine code.
4. **A description is a field any node may hold** (field 106), as public words, set by the creator.
5. **What is inside a named place is worked out in the client**, from the outline and the level, because imported
   mesh buildings have floors but no rooms. Nothing in the world's tree changes when a place is named.
6. **Scale, parents, verbs, state words and related rows are worked out, never stored.** They are facts read from
   nodes and kind entries, so they are right the moment a sync ends and need no migration.
7. **The copy is saved as the records it already holds, by hash**, and loaded by letting the copy ask its own saved
   records. The compiled library needs no export and no change.
8. **A read answers from the rows of the last finished sync, at once, with its age.** Only an act and `--fresh` wait.
9. **On the wire: nothing changes.** In the world's store: three new field numbers (106, 107, 108) and one library
   kind (6 Dec 2026: and fields 109 and 110, above). Section 9 lists them. The escape hatch (a change of more than a day) is not needed.

## 2. What a row is

`rowsOf` (`v2/client/src/brief/copy.mjs`) reads one row per node today. The row keeps every field it has and gains
the ones marked **new**. "Stored" means a field on the node; "worked out" means computed in the client when the row
is read, and again only when the node, a node above it, or a place around it changed.

| Field | Meaning | Where it comes from |
|---|---|---|
| `id` | `<scope hex>-<counter>`, for ever | the node (record key 1) |
| `name` | the name a Soul sees | stored: field 4 (a creator's words, or the import's name), a body's field 30, else kind and counter ("cup 7") |
| `aliases` | other names, up to 64 | stored: field 101, one a line |
| `what` (**new**) | a description, one paragraph, up to 2,000 bytes | stored: field 106 on any node; a body's own line is field 31 |
| `kind`, `entry` | its kind, and the kind whose acts it borrows | the node (key 2), field 27 |
| `scale` (**new**) | `region`, `building`, `place`, `thing`, `part` or `soul` | worked out, rule below |
| `parent`, `path`, `children` | its place in the tree | the node (keys 3, 10) |
| `up` (**new**) | the full chain of what it is in, nearest first: `[{id, name, scale, by}]`, `by` is `tree` or `outline` | worked out, rule below |
| `level` (**new** on all rows) | the storey it is on, as its floor numbers it | its nearest floor above it in the tree (field 5) |
| `pos`, `rot`, `moving`, `hours`, `soul`, `members` | as today | the node |
| `verbs` (**new**) | the act words it offers: `walk`, `sit`, `lie` and its entry's form names | worked out from the entry (`check/offers.mjs`), kept once per kind |
| `state` (**new**) | what a Soul can perceive of it now, `{field: value}` | worked out, rule below |

Not on the row, and answered when asked (`inspect`, `browse`): the **interfaces** in full and the **related rows**.

**Scale**, the first rule that fits. A node that fits none (a floor, a window, a doorway, a kind's record, an
activity) has no scale and is never offered as a place or a thing.

| Scale | The node is |
|---|---|
| `soul` | a Soul's body |
| `part` | an `eden:part` (a labelled part of a mesh) |
| `place` | an `eden:room`, or an `eden:place` that names a building (field 107) |
| `building` | a thing with a floor among its children |
| `region` | any other `eden:place`, an area or a path laid on the ground, the ground, the world |
| `thing` | every other thing |

**Parents (`up`).** Two sources, merged into one chain:

- *By tree:* the node's parents up to the world. A parent with no name of its own (a floor, the ground) is left out
  of the chain; its level is kept as `level`.
- *By outline:* every `eden:place` whose outline holds the row's point in the world's frame (`placeOf` in
  `daemon/reads.mjs` already gives that point). A place that names a building and a level holds only rows under that
  building whose `level` is that level; one that names a building and no level holds every row under it and inside
  the outline; one that names no building holds rows by outline alone.
- *Order:* a place that names a building sits just inside that building in the chain; a place with no building sits
  outside every building. Where several places hold a row, the smaller area is nearer (a stage inside a hall inside a
  camp). A room found by the tree and a named place in the same building are ordered the same way, by area.

`find` and `inspect` print `in` from `up` (the nearest three names), replacing today's `placeName(path)`.

**Interfaces.** A row's acts are its entry's: the kind entry on this machine (`<home>/kinds/`, fetched from the
world, so a new kind needs no client release). `inspect` answers each offer as `check/offers.mjs` builds it today:
`{name, act, who, params, usage, lasts}`, and adds `needs`, the entry's preconditions for that form (K12). They are
kept once per kind, not copied onto ten thousand rows; the row holds only `verbs`, for search.

**State.** Facts only, never a label the engine or the client invents:

- each state field the row's entry declares and its public record holds, by the entry's name for it and its value
  (`open: true`, `showing: "garden"`), read as `check/state.mjs` reads them today;
- four facts every row may have: `free` (body seats not taken, of how many: `{free: 2, of: 3}`), `heldBy` (the body
  that holds it), `moving` (it is on a course), `openNow` (its hours say open at the world's time).

The words `find` matches for a state are plain readings of those facts: a boolean field's name when true ("open",
"lit"), an enum's value, `free` when a seat is free and `taken` when none is, `held`. Nothing else.

As built (K09b, `v2/client/src/find/state.mjs`): bool and enum fields shown to everyone; a field the record has never
written reads as the entry's `default`; `open`, `on` and `locked` read "closed", "off" and "unlocked" when false;
`moving` reads "moving". `openNow` is not read yet: it needs the world's time, and `find` asks the world nothing.

**Related rows**, worked out when `inspect` asks, never stored:

- *part of:* `up`;
- *parts:* its children by tree, and the `eden:part` rows whose nearest thing above them in the tree is this row;
  for a named place, the rows whose `up` holds it;
- *near:* the nearest rows that share its nearest place in `up`, within 10 m, at most eight;
- *same kind:* the three nearest rows of its kind (by `entry`), with metres.

**What `find` searches.** One index, the one in `find/find.mjs`, with more fields per row: name, aliases, id, kind
and the kind's own words (today), and new: `what`, the names and aliases in `up`, `verbs`, and the state words. The
ranking is K10's; the only rule fixed here is that a description scores below a name and an alias.

## 3. A named place inside a building

A real node. Kind `eden:place`, the kind Eden's lakes and plazas already are. Its parent is always the open ground:
the world's rules admit a place there and nowhere else (`import-eden` `structural`: the ground admits
`"thing", "eden:place"`; a floor admits things and rooms). Putting it under the building would need a change to the
world's fixed rules; a room node would bring walls and doorways the walk reads. Neither is needed.

| Field | Number | Value |
|---|---|---|
| name | 4 | the creator's words, one line, up to 120 characters |
| aliases | 101 | the creator's words, one alias a line, up to 64 |
| description | 106 (**new**) | the creator's words, up to 2,000 bytes |
| outline | 11 | `[[x, z], ...]` in mm, the world's frame; a box and a circle are written as their points |
| derived from | 20 | `area`, as `creator/shapes.mjs` writes a place today |
| building and level | 107 (**new**) | `[[scope, counter], level]`: the building it is in and the storey; `[[scope, counter]]` for every storey; absent for a place on open ground |

**Who may write it:** the world's one creator, by an edit (`edit.not-the-creator` for anyone else). An edit is
checked, committed or refused whole, logged and undoable, as every edit is. The place has no solids and holds
nobody, so it cannot bury or cut off a Soul.

**One consequence to handle in the creator command:** a place does not ride with its building, because it is not
under it. When the creator moves or removes a node, the command adds, in the same batch, the same move or removal for
every place whose field 107 names it. A place whose building is gone is shown by `find` with no building, never
hidden.

## 4. A labelled part of a mesh

A real node. Kind `eden:part`, a new entry in the kind library (`content/kinds`): `owner: thing`, no `looks`, no
solids, no slots, a card with the synonyms "part", "feature". Many library kinds already have no model. It is placed
as any thing is: on a floor, in a room or on the ground.

| Field | Number | Value |
|---|---|---|
| name, aliases, description | 4, 101, 106 | as a named place |
| where a Soul stands | the node's pose | a point on the floor, facing the part; this is what `walk` goes to |
| the part's box | 108 (**new**) | `[cx, cy, cz, hx, hy, hz]` mm in the node's frame: the centre and half sizes of the geometry it labels, for the page's camera and for "look at" |
| acts as | 27 | optional: the kind whose entry it borrows (`eden:fridge`, `eden:television`), as a Mars chair borrows `eden:chair` today |

**Acts.** Every part offers `walk`. With field 27 it offers the borrowed entry's forms; their state lives in the
node's fields as for any thing. It offers no seat and no bed in this tranche: seat heights come from model geometry
(SEATDEF), and a part has none. The client leaves `sit` and `lie` out of a part's `verbs`. A form the world cannot
run without a model is refused by the world by name, as any refusal; the creator's skill page says which kinds were
tried.

**Who may write it:** the creator, as above. It moves and is removed like any thing, and it rides with its building
because it is under it.

**Why not a creator-defined kind per world, or an area in the building's kind entry:** a per-world kind has a
different name in every world and no shared upkeep; an entry's `areas` name parts of every building of that kind,
not of this one, and a change is a new kind revision.

## 5. How a creator points

A creator's agent has no body and no position, so "here" needs a referent. Every way below ends as coordinates in
the same edit; the node stores coordinates only. The verb names used on this page (`name-place`, `label`) are K14's and
K15's to change.

1. **By things** (the default in chat): `--around <id> [<id> ...] [--pad m]`. The agent finds things it can already
   name on its copy ("the projector and the rows of chairs") and the place is the box around them, padded 1.5 m. The
   building and level are those of the things.
2. **By a Soul standing there:** `--here <soul>`. The creator walks their own Soul in and says "this is the cinema".
   The command reads that body's point, floor and building from the creator's copy; `--size w,d` (default 6 by 6 m)
   for a place. For a part, the Soul stands where one would use it and faces it: `--box w,h,d --ahead m` gives the
   part's box.
3. **By coordinates:** `--rect`, `--circle` or `--area` in metres, with `--in <building> --level <n>`, as `place`
   takes shapes today. The creator's `where` and `look` give coordinates.
4. **By a click or a drawn box on the god-mode page:** not in K14. It needs the page and is its own task (K41 in
   the planner's audit); it writes the same node, so nothing here changes when it lands.

After any of them the command answers with the place's id, its outline and what it now holds, so the agent can show
the creator a picture and fix it with a reshape.

## 6. How names reach every copy and the page

1. The creator's agent sends one edit. Words in it (`{"words": ...}`) go to the world's text store as public words;
   the node's field holds their reference. This path exists for titles and aliases and takes any field.
2. The world commits on one tick and seals its sync copy within 250 ms.
3. Each Soul's daemon learns of it by its stream or by its own compare, which it makes every 3 to 5 s when nothing
   else asks. It fetches the changed records; the words arrive beside them (key 27 of the records answer, which
   carries the public words of any field of a public record).
4. `rowsOf` re-reads only the changed rows; the index and the outline parents follow the rows that changed.
5. The page reads the same nodes from the public stream and their words from the stream's text files (K18). The page
   that ships is `apps/web`: its stream worker (`v2-engine/source/worker.ts`) reads fields 4, 101, 106, 107 and 108,
   and Explore lists the stream's `eden:place` and `eden:part` nodes (`named-locations.ts`) before the places of the
   snapshot a moved world published when it moved (`/v1/world/context`), which never sees a creator's later names.

So a new name is in every connected Soul's `find` within about five seconds, usually under one, and on an open page
within seconds, with no restart and no release of the client or the world. A Soul that was away gets it at its next
sync. The one thing that needs a release once is the `eden:part` entry reaching each running world (section 9).

## 7. The copy on disk

Saved under the Soul's own folder (K23 names the path), as two files:

- **records**: every record the copy holds, appended as `hash, length, bytes`. A record never changes (its hash names
  it), so saving is appending the new ones.
- **head**, written beside and renamed in: `format: "souls-copy/1"`; the world (lineage, zone, epoch) and its
  gateway address; the last hashes answer of a finished sync, as it came; the stream cursor; the public names and
  words held (keys 26 and 27); the wall-clock time the copy was last confirmed; and how many bytes of **records**
  are valid.

**Saving:** after a sync that changed the roots, at most once every 30 s, and on a clean stop. Done in slices, off
the command path. When more than half of **records** is no longer reachable, it is rewritten whole beside and
renamed.

**Loading:** the daemon gives the saved hashes answer to a new copy (`onHashes`), answers each records request the
copy then makes (`next`) from the file (`onRecords`), and ends it (`finish`). The library checks every record
against its hash as it does for the world's, so a damaged file fails here. Then the daemon connects; the world's
hashes answer is compared as always and only what changed is fetched.

**A saved copy is ignored, set aside and rebuilt** when the format is not `souls-copy/1`, the world or gateway is
not the seat's, the head is missing or does not parse, or any record fails its hash. Rows, the index and the outline
parents are not saved in format 1: they are rebuilt from the records, a slice a turn. If a warm start on Eden then
misses one second, K07 may add a cache of rows that is safe to delete.

## 8. Reads while a sync runs, and what the age fields promise

The daemon keeps the rows of the **last finished sync**. `rowsOf` gives a new Map and never changes an old one, so
serving the last one is always a whole, consistent world. `look`, `find`, `inspect`, `query`, `catalog`, `context`
and `browse` answer from it at once and start a compare behind the answer if none is running. `act` and a read with
`--fresh` wait for the copy to be confirmed, as today (2 s at most for a read).

| Field | Promise |
|---|---|
| `age` | milliseconds since this copy was last confirmed equal to the world (a compare answered), on this machine's steady clock. After a load and before the first confirmation: wall-clock time since the saved copy was confirmed. |
| no `gap`, no `stale` | the copy was confirmed within 8 s (`FRESH_MS`). A connected daemon confirms every 3 to 5 s, so a connected read is not stale. |
| `unchangedMs` | the copy is current and the world itself has written nothing for that long. Not a stale copy. |
| `gap: {ms, why}` with `stale: true` | the copy is not known current, for how long, and why: `not-connected`, `no-answer`, `syncing`, `unconfirmed`, `replaced`, `behind` (today's), and **new** `loaded` (read from disk, not yet confirmed). |

The agent's rule stays one line: an answer with `stale` is the world as it was `age` ago; look again (or `--fresh`)
before choosing on it. An act never trusts a stale copy: it confirms first, as today.

## 9. What changes in the world and on the wire

**On the wire: nothing.** Edits carry any field and words today; a records answer carries the public words of any
field; the page's stream carries the nodes and their words.

**In the world's store**, the smallest set:

| Change | Size | Needed before |
|---|---|---|
| Field 106, a description, on any node | a number; works today through `set` | K14, K15, K17 |
| Field 107, a place's building and level | a number; works today | K14 |
| Field 108, a part's box | a number; works today | K15 |
| The three numbers listed in `v2/crates/replica/src/fields.rs` so no kind's state can take them | three lines and its test; ships with any world release; nothing waits for it | none |
| The `eden:part` entry in `content/kinds` | one content file; reaches a running world with the next release (`worldd entries stage`), no reseed, no restart of its own | K15 on production; local worlds seed it |

Named places work on production the day the creator command ships. Labelled parts work on a local world at once and
on production after the release that carries the entry.

Not changed: the world's kinds and rules, the edit checks, the safety rule, how the world admits or refuses acts.
Land-use zones (field 142 on the root) stay what they are and are not rows; a creator who wants one found names a
place over it.

## 10. Five Mars queries, from the creator's words to the row

Mars has one large mesh building: a thing with floors and no rooms. Ids, coordinates and names below are made up for
the walk; K19 proposes the real ones for the owner to correct. `B` is the main building's id.

**1. "movie theater" finds the cinema.**
- Creator: "The room with the projector and the rows of seats is the cinema. People also call it the movie theater.
  Films are shown there on Friday nights."
- Command: `name-place Cinema --around <projector> <seat 1> <seat 40> --alias 'movie theater' --alias theatre --what 'Films are shown here on Friday nights.'`
- Edit: one `place` of `eden:place` under the ground, fields 4, 101, 106 (words), 11 (the box's four points), 20,
  107 `[B, 0]`. Receipt: `c0ffee-501`.
- Row: `{id: c0ffee-501, name: Cinema, aliases: [movie theater, theatre], what: Films are shown..., kind: eden:place, scale: place, up: [{Main building, building, outline}]}`.
- A Soul: `find "movie theater"` matches both words in an alias. Answer: `Cinema`, `in: Main building`, scale place.

**2. "screen in the cinema" finds the part.**
- Creator, with their Soul standing in front of it: "That is the cinema's screen."
- Command: `label Screen --here <my soul> --box 6,3,0.2 --ahead 4 --as eden:television --alias 'movie screen'`
- Edit: one `place` of `eden:part` on the floor the Soul stands on, at its point, fields 4, 101, 27, 108.
- Row: `{name: Screen, kind: eden:part, entry: eden:television, scale: part, level: 0, up: [{Cinema, place, outline}, {Main building, building, tree}], verbs: [walk, switch_on, watch_garden, ...]}`. Cinema is in `up` because
  the node's point is inside its outline, on its level, under its building.
- A Soul: `find "screen in the cinema"`. "screen" hits the name, "cinema" hits a name in `up`. A television in the
  gallery also hits "screen" by its kind's words but has no Cinema in `up`, so it ranks below.

**3. "tool camp fridge".**
- Creator: "The fenced yard with the workbenches is the tool camp." then "The fridge by its door is the tool camp
  fridge."
- Commands: `name-place 'Tool camp' --rect 40,-12,18,14` (open ground: no building, no level), then
  `label Fridge --at 44.5,0,-9 --in <ground> --box 0.8,1.8,0.7 --as eden:fridge`.
- Rows: `Tool camp` is a region. `Fridge` is a part, `up: [{Tool camp, region, outline}]`.
- A Soul: `find "tool camp fridge"`. "fridge" hits the name; "tool" and "camp" hit `up`. The kitchen's fridge (a
  real thing borrowing `eden:fridge`) hits one word of three and ranks below. `inspect` shows `open` and the acts
  the fridge entry gives.

**4. "kitchen" prefers the place.**
- Creator: "This is the kitchen." Command: `name-place Kitchen --around <stove> <sink> <counter>`.
- Rows that hit "kitchen": the place `Kitchen` (its whole name), and `kitchen gear 12` (kind `eden:kitchen_gear`,
  no name of its own).
- A Soul: `find kitchen` returns the place first: a whole-name match on a row of scale place beats a kind word on a
  thing. `find "kitchen gear"` still returns the gear.

**5. "somewhere to sit in the gallery".**
- Creator: "The long room with the paintings is the gallery." Command: `name-place Gallery --here <my soul> --size 20,8`.
- No thing changes. The gallery's chairs are Mars things that borrow `eden:chair`; each one's point is inside the
  Gallery's outline on its level, so `Gallery` joins their `up` when the place's record arrives.
- A Soul: `find "somewhere to sit in the gallery"`. "sit" hits `verbs`, "gallery" hits `up`. Several chairs fit
  equally: the answer is a short group, free ones first, each with its metres and `free`.

## 11. The build tasks checked against this page

| Task | Verdict | What this page fixes for it |
|---|---|---|
| K07 copy on disk | game plan corrected | The library has no export or import and needs none: save records by hash and the last hashes answer; load by answering the copy's own requests (section 7). |
| K08 reads at once | game plan sharpened | Serve the rows of the last finished sync; the new gap reason `loaded`; the daemon's 3 to 5 s confirm already keeps a connected read fresh (section 8). |
| K09 parents, interfaces, state | game plan sharpened | The row's new fields and their rules: `what`, `scale`, `up`, `level`, `verbs`, `state` (section 2). The outline half of `up` is K16's. |
| K10 forgiving search | stands | Scale comes from `row.scale`; the tie-breaking facts are `in`, metres and `state`. |
| K11 browse | game plan sharpened | A named place has no children in the tree: its contents are the rows whose `up` holds it. Related rows as section 2 lists them. |
| K12 three gaps | stands | `needs` on an offer is the form of section 2's interfaces. |
| K13 act scorecard | stands | Not touched by the model. |
| K14 name a place | game plan corrected | Always an `eden:place` under the ground, never under the building; fields 106 and 107; the three ways to point; places ride with their building by the command (sections 3 and 5). No new node kind. |
| K15 label a part | game plan corrected | The library kind `eden:part`, not an invisible form of another kind; pose is where a Soul stands; field 108; field 27 for acts; no seats (section 4). |
| K16 containment | game plan sharpened | The exact rule, the order of nested places, and that it is computed in the world's frame for `eden:place` rows only (section 2). |
| K17 descriptions | game plan corrected | Field 106. A live world is never re-imported: the old titles, aliases and descriptions are applied as creator edits. |
| K18 the page | game plan corrected | The page reads field 4 only as an import name today, and Explore is a list built into the page; it must read words for 4, 101 and 106 and list `eden:place` and `eden:part` nodes. |
| K19 label Mars | game plan sharpened | Places by `--around` and coordinates; the labels script is a creator batch of the two verbs. |
