# Add an activity: the recipe

This page takes one activity from nothing to Souls doing it together on a local Eden: the short file, a move and its
drawing when no move fits, the cases, the proof, a served test, a still from the real page and a run with two live
seats. It is followed step by step; each step says what to run and what you should see. The
[`activity` skill](../../.claude/skills/activity/SKILL.md) is the same path for an agent. The formats are the
[entry format](entry-format.md) (its sections "An activity", "An activity from a short file", "A move" and "How a move
is drawn"); this page does not repeat them.

A toast-sized activity (one thing, two roles, one shared move, a timer) takes about two hours by this page. The
clock times measured when it was followed are in [Times](#times).

## The house rules

- **General names.** Kinds, roles, forms, fields and events are named for what they are (`ringer`, `rung`, `crowd`),
  never for the engine (`server`, `tick`, `json`) or a time of day.
- **No kind in engine code.** Everything the activity needs is in its files under `content/`. If it needs something
  the format cannot say (a new need, step, change, or a new kind of place), **stop**: file a task naming the missing
  block and what it is for, and hand back. Never add a mechanism one activity would use.
- **Drawn, or it is not an action.** Every move a member makes has a drawing the page plays, and you look at it on
  the real page before you call it done. A case, a receipt or a sheet does not show a drawing.
- **In step.** Members of one activity are drawn on the world's beat (#8127): a role's `part` with `"on_beat": true`,
  or a role `move` with `"on_beat": true`, starts each member's move on the same beat. Nothing on the page is needed
  for it; do not add a page-side clock.
- **Agents act from facts.** A Soul finds the thing with `find`/`look`, joins with `join <id> [<role>]` and acts with
  the offers `inspect <id>` lists. Nothing in the recipe works only from a test driver.

## 0. Before you start (once per checkout)

```sh
pnpm install --frozen-lockfile
pnpm assets:pull                       # media is not in git
pnpm --filter @souls/web build         # the page (also writes the drawn-moves table)
pnpm build:viewer                      # the people's character set
npm --prefix v2/web ci                 # the body catalogue's tools (the local Eden of step 6)
```

When worktrees share a cargo build folder (a `build-dir` in a cargo config above them), set `CARGO_BUILD_BUILD_DIR`
to a folder in your own worktree now, and keep it for every step that builds, step 6's showcase too: without it #8131
once ran a `worldd` without its new moves, and the form was refused `move-unknown`.

On a cold checkout, expect the first engine build to take about 3.5 min and the first local world to start in about
2 min (#8130's trial); a warm one takes seconds.

**Look for it first.** Search `content/activities/` and `content/kinds/` for the activity's name and its synonyms
(`grep -ril toast content/activities content/kinds`). Eden already has some activities twice (a toast as `eden:toast`
and as `eden:raise_a_toast`). If one exists, change it, or give yours a name and a card that say how it differs;
never add a third copy of the same thing.

**Choose the shape.** Two shapes exist; copy the nearer example.

| Shape | When | Example short file | Members join by |
|---|---|---|---|
| A thing with roles | The activity is at a thing someone can find (a bell, a table, a tray) | the cheer bell in step 1; [`shared_meal.json`](../../content/activities/shared_meal.json) for places of the thing's own | `join <thing> <role>`; a form of the thing changes its state |
| Open ground, offered | Nothing to find: Souls stand together in a shape (a toast in a circle, jumping jacks) | [`raise_a_toast.json`](../../content/activities/raise_a_toast.json), [`group_jumping_jacks.json`](../../content/activities/group_jumping_jacks.json) | One offers the activity, the others accept |

The rest of this page follows the first shape, the commoner. The second differs only in step 1 (a role names its
`move`; there is no state and no form) and in how seats join (an offer and accepts).

**Choose the move.** A member's part is a form of the body's own kind, `eden:humanoid`
([`content/kinds/body/humanoid.json`](../../content/kinds/body/humanoid.json)), that takes no thing: `dance`, `clap`,
`cheer`, `toast`, `nod`, `wave`, `bow`, `stretch`, ... Use one that fits. Only when none does, add a move (step 2).

## 1. The short file

Write `content/activities/<name>.json`. Start from the cheer bell below (the recipe's own trial) and change it. Copy
its shape, not the toast's: `toast.json` is older than these rules and breaks them (no `leads`, no `on_beat`,
`within_mm` 15000), so do not copy those three from it.

```json
{
  "format": "souls-activity/1",
  "kind": "eden:cheer_bell",
  "card": "A hand bell on a post: one rings it and everyone joined celebrates.",
  "category": "celebration",
  "synonyms": ["bell", "cheer", "celebrate", "ring"],
  "geometry": { "bounds_mm": [300, 1200, 300] },
  "motion": { "how": "fixed" },
  "loose": { "ever": true },
  "state": { "rung": { "n": 28, "type": "bool", "default": false, "audience": { "rule": "everyone" } } },
  "roles": {
    "ringer": { "need": "replaceable", "most": 1, "leads": ["crowd"], "places": { "in": "here", "within_mm": 3000 },
      "part": { "act": "celebrate", "while": { "field": "rung", "is": true }, "on_beat": true } },
    "crowd": { "need": "optional", "open": true, "most": 30, "places": { "in": "here", "within_mm": 3000 },
      "part": { "act": "celebrate", "while": { "field": "rung", "is": true }, "on_beat": true } }
  },
  "forms": {
    "ring": { "who": { "link": "ringer" }, "starts": "act",
      "needs": [{ "need": "state", "field": "rung", "is": false }], "steps": [],
      "effects": [{ "change": "set", "field": "rung", "to": true, "event": "bell_rung" },
        { "change": "timer", "form": "hush", "after_us": 6000000, "event": "bell_timed" }] },
    "hush": { "who": "world", "starts": "timer",
      "needs": [{ "need": "state", "field": "rung", "is": true }], "steps": [],
      "effects": [{ "change": "set", "field": "rung", "to": false, "event": "bell_hushed" }] }
  },
  "looks": { "shape": { "round": 4, "shapes": [ ... ], "palette": { ... }, "tags": ["celebration", "bell", "object"] } }
}
```

What each part does, in one line each (the entry format has the rest):

- `card`: what it is and what can be done with it, in facts, at most 80 characters.
- `state`: the shared state the activity runs on. Field numbers (`n`) start at 28 in an entry's own fields.
- A role's `places`: `{"in": "here", "within_mm"}` keeps a member where it stands if it is that near, and walks one
  from farther off to it first, so `within_mm` is also how close members gather (3 m: round the thing; 12 m: anywhere
  in a room). Members walked there may end up close together; give the role places of its own when they must stand
  apart; `{"in": "here", "posture": "sit", "within_mm"}` seats it on a free seat near the thing;
  `{"in": "this", "slots": {...}}` gives the thing its own places. Members walked in from a few metres off end
  shoulder to shoulder at the thing; when each must have a spot (a seat at a table, a side of a game), give the role
  slots of the thing's own. The shared meal (#8343) is the example: each diner sits at one of six places of the
  table's own, each with where to sit, which way to face and where to stand up:

  ```json
  "places": { "in": "this", "posture": "sit", "slots": {
    "west_1": { "at_mm": [-720, 460, -400], "yaw_mdeg": 90000, "stand_mm": [-1300, 0, -400] },
    "east_1": { "at_mm": [720, 460, -400], "yaw_mdeg": 270000, "stand_mm": [1300, 0, -400] } } }
  ```
- A role's `part`: the body's form the world runs for each member while `while` holds, and starts again after any
  act of the member's own. `on_beat: true` puts it on the world's beat.
- `need`: `required` (no start without it), `replaceable` (another may take it while it runs) or `optional`;
  `open: true` lets a plain `join <thing>` take the role. A plain join takes an open role, so the role that starts
  things (the ringer) is usually not open.
- `leads`: the roles this one leads. Without it, a Soul that joins with a plain `join` lands in the crowd, nobody
  rings, and nothing tells it why; with it, while nobody holds the lead the join answer says so and names the command
  (`join <thing> ringer`).
- Forms beyond join and leave (here `ring`, and the world's `hush` on a timer). The tool writes `join_<role>` and
  `leave_<role>` for you.
- `slots`: places of the thing's own that no role takes, carried into the entry as written after the roles' places
  (so a seat's number never changes): a place a thing rests in. The shared meal's bread (#8301) is the example: the
  roll rests in a bread place between two diners; a diner takes it into its hand (`take_bread`) and sets it down in
  the place beyond it (`pass_bread`), so it moves only in a hand. The tool writes rule cases for state needs only:
  a form with hand or held needs brings its own cases (`packages/form-rules/cases/shared_meal_bread.json`).
- `looks.shape`: the parts the look gate draws and the page shows; copy a nearby kind's and change sizes. Whole
  millimetres only. A `cyl`'s `at` is its middle, not its foot: a post 1000 mm tall standing on the ground is
  `"at": [0, 500, 0], "h": 1000`.

## 2. A move and its drawing (only when no move fits)

Four files and one generated table. No page code, no engine code beyond one list line.

1. **The move**, `content/moves/<move>.json` (`souls-move/1`). Copy the nearest one; a gesture that touches nothing
   is `cheer`'s shape:

   ```json
   { "format": "souls-move/1", "move": "celebrate", "claims": ["manipulator", "voice"],
     "blocks": ["manipulator", "voice"], "cancels_on": ["claim_taken"], "effector": "hand", "reach_mm": 600,
     "phases": { "start_up_us": 500000, "recovery_us": 2500000 } }
   ```

   `reach_mm` is at most 700 (under a full arm). A move a thing's form makes (its step `{"step": "move", "move",
   "at"}`) needs no body form (item 4); only a role's `part.act` does.

2. **Its line in the world's list**, `v2/crates/worldd/src/moves.rs`, `CONTENT`: add
   `("<move>", include_str!("../../../../content/moves/<move>.json"))` in alphabetical order and raise the array's
   length by one. A test holds the list to the folder.

3. **Its drawing**, `content/draws/<move>.json` (#8128's format). The cheapest is a clip the rig already carries:

   ```json
   { "clip": "Celebration", "mode": "once", "fit_us": 3000000, "body": "stand" }
   ```

   The clips are each frame's `clipNames` in `mars/viewer/public/modular/humanoid/kit.json` (`Celebration`,
   `Yes`, `Drink`, `Idle_FoldArms_Loop`, `Interact`, `Farm_Watering`, ...). `mode` is `loop` or `once`; `fit_us`
   (only with `once`) stretches it to end that long after the move starts, so make it the move's length (its
   phases added up). `body` is `stand` or `seat`. Otherwise name a pose the page has (`{"pose": "<id>", ...}`,
   `POSE_IDS` in `mars/viewer/app/engine-view/activity-poses.ts`) or write keys. A move that touches a point the
   world publishes (a contact, a held point, a form's `at`) is drawn by a pose that goes there, never by keys. Today
   that pose is `operate`: it presses one hand to the form's `at` point and back (#8131's `serve`). `give`, `touch`
   and the other poses ignore the point (a `give` at a pot put the cook's hand on a diner's shoulder).

4. **The body's form**, in `content/kinds/body/humanoid.json`'s `forms`, beside `cheer`:

   ```json
   "celebrate": { "who": "anyone", "starts": "act", "needs": [],
     "steps": [{ "step": "move", "move": "celebrate" }], "effects": [] }
   ```

   This is what a role's `part.act` names, and what a Soul can `act` on its own.

5. **The page's table:** `node tools/entry/draws.mjs` rewrites `apps/web/src/v2-engine/draws.generated.ts`. Never
   edit that file by hand; after a merge with main, run it again. Then build the page again
   (`pnpm --filter @souls/web build`): step 6 draws from the page step 0 built. The build folder of step 0 holds here
   too.

## 3. Expand and prove

```sh
node tools/entry/activity.mjs content/activities/<name>.json --out content/kinds/<family>
node tools/entry/prove.mjs <family>
```

(`pnpm entry prove <family>` runs the same, but prints pnpm's banner before the JSON; call the script to read the
verdict as JSON.)

The first writes the entry (`content/kinds/<family>/<name>.json`, first key `"from"`) and its cases
(`packages/form-rules/cases/<name>.json` and `effects/<name>.json`): each role joined, refused when full, and left;
each form you added with every need met, each need unmet, and done. It answers `{"ok": true, "files": [...]}`; a
form it could not write cases for is listed under `cases_not_written`, and those you write by hand
([Writing a case by hand](entry-format.md#writing-a-case-by-hand)). Never edit a written case to make it pass; fix
the short file and write again.

An activity whose entry was written by hand (the party, the card game, the hall lecture: no `"from"` key) is refused:
"an entry not written from ... is there". To change it, remove the entry (`git rm`) and write it: its join and leave
forms become `join_<role>` and `leave_<role>`, so grep for the old form names first (tests in `v2/crates/worldd` and
`tools/playtest/join-once`, and `tools/entry/activity.test.mjs`'s list of hand-written entries). #8131 did this for the
shared meal.

`prove.mjs` answers one JSON verdict: `"ok": true` and `"failed": []` is a pass. Then open the sheet it names
(`gates.look.kinds[].sheet`, under `.local/look/`) and look at it: the thing reads as itself in each state. The sheet
is the authoring model, not the page; the real look is step 6. A kind in the family with no `looks.shape` shows a
`waits` line; that is not a failure of yours.

**Build the page again** (`pnpm --filter @souls/web build`) after any new kind, not only a new move: the page step 0
built does not know the kind, and draws it as a plain box.

A new humanoid form joins the body family: `pnpm entry prove body` passes on main (its cases are
`packages/form-rules/cases/body.json` and `effects/body.json`), so add your form's cases there and prove it.

## 4. The quick checks

```sh
node tools/entry/activity.mjs --check | grep '/<name>.json"'    # your row, exactly one: "differences":[]
node tools/entry/draws.mjs --check                                # exit 0
node --test tools/entry/move.test.mjs tools/entry/activity.test.mjs
node --import=./tools/test-harness/web-loader.mjs --test apps/web/src/v2-engine/take-draws.test.ts apps/web/src/v2-engine/take-gesture-hand.test.ts
```

No line from the first command is not a pass: the row is missing (check the short file's name). `take-draws.test.ts`
fails when a move in `content/moves` has no drawing; `take-gesture-hand.test.ts` when a new move's pose is drawn on the
right arm alone but cannot follow the hand the world records (`give` is one: draw the move with keys for the right hand,
as #8131's `pass`). With a new move, also run the world's list test (step 5's build
covers it): `cd v2 && cargo test -p worldd --test content_moves`.

## 5. A served test, from the template

The template is the toast's test, `toast_with` in
[`v2/crates/worldd/tests/acts/role_part.rs`](../../v2/crates/worldd/tests/acts/role_part.rs): the entry read as
written, its members placed round it, the joins and the activity's own form sent as intents, and the world's records
read back. Your activity gets its own file beside it:

1. Copy `toast_with` into `v2/crates/worldd/tests/acts/<name>.rs`, which starts `use super::*;`, and register it at
   the end of `role_part.rs` (`#[path = "<name>.rs"] mod <name>;`): as a child of `role_part` it uses its helpers
   (`part_runs`, `link_of`, `switched_on_at`, `SECOND`) unchanged.
2. Change the entry it reads (`include_str!("../../../../../content/kinds/<family>/<name>.json")`, renamed to
   `test:circle` as the toast is), the walker's own form to your part's act (a `wait` as long as your move), the
   form names (`test:join_<role>`, `test:<form>`) and the state field `switched_on_at` reads (field 28 set true).
3. Lay the members out for your roles, not the toast's. `toast_with` spreads members up to 14 m off and seats two
   on a sofa about 3.3 m away, and its "nobody moved" check holds only because the toast's `within_mm` is 15000.
   Drop the spread layout and the sofa, and place every member within your roles' `within_mm` (the trial put twenty
   in four rows of five, 0.7 m apart, within 2.2 m of a bell whose `within_mm` is 3000). A member beyond it walks
   on joining, and twenty doing that at once were refused `thing-reserved`. A role with places of the thing's own
   (`"in": "this"`) or a seat (`"posture": "sit"`) needs those places registered with the bodies, as a served world
   does (`b.add_place(sim::slots::PlaceAt { .. })`, as `sofa_places` and `circle_place` in `acts.rs`); without them
   the join is refused `arg-missing`. A seated role gets one seat per member (the shared meal's test,
   `acts/shared_meal.rs`, has two sofas for four diners), and its `most` may be under 20.
4. Assert what the activity promises: every member's part starts within a second of the state turning on, and ends
   when it turns off; every member's part starts on the same beat (the same tick for all, as `on_beat` promises);
   nothing but the acts' own records (`other == 0`); and, with 2 and with 20 members, the same.
   A form refused by a `state` need answers `field_differs`; its `says` is the world's line for it, not the reason.
   A Soul does not always read it: when its client stops the act itself, from its copy, before sending it, the Soul
   reads the client's words for the unmet need instead. Check what a seat reads in step 7, not only `says`.

Run it (a first build of worldd's tests takes minutes; a lane may run it on the farm instead, see the lane rules):

```sh
cd v2 && cargo test -p worldd --test acts <name> -- --nocapture
```

Before pushing a `v2/` change: `cd v2 && cargo fmt` (rustfmt; the quick gate fails on formatting first), then
`v2/tools/ci.sh quick`.

## 6. A still on a local Eden

The real page, on a local Eden with the activity placed by the world's creator, and two Souls doing it.

1. **Place it in a plan.** Make `worlds/patches/eden-2026-showcase-<area>-<yyyymmdd>/batch.json` (copy
   `eden-2026-showcase-exercise-20261205`'s shape): one `place` op on Eden's ground and one view. A plan there is a
   real Eden plan: the purpose audit reads it and it is applied to Eden by hand. Leave it uncommitted unless your
   task places the activity in Eden. A seated role takes the nearest free seat round the thing: place the plan's own
   seats with it, on open ground away from Eden's tables and benches (by Eden's outdoor dining table, #8131's diners
   sat at its chairs, out of the view).

   ```json
   { "schema": "souls-named-batch/1", "world": "eden-2026", "issue": <issue>,
     "note": "<one sentence: what is placed, where, and that it only adds things>",
     "views": [{ "name": "<name>", "from": [6, 3, 14], "at": [6, 1, 8], "fov": 50 }],
     "ops": [{ "op": "place", "name": "showcase-<area>-<name>", "kind": "eden:<name>", "in": "ground",
       "at": [6, 0, 8], "yaw": 0, "title": "<Title>" }] }
   ```

2. **Say what two Souls do**, in an acts file under `.local/` (`?<words>` is the first thing that Soul's own `find`
   gives for those words; `shot` saves a picture at that moment):

   ```json
   [{ "body": 1, "do": ["join", "?<words>", "<lead role>", "--wait"] },
    { "body": 2, "do": ["join", "?<words>", "<other role>", "--wait"] },
    { "do": ["shot"] },
    { "body": 1, "do": ["act", "<form>:?<words>", "--wait"] },
    { "do": ["sleep", 1] }, { "do": ["shot"] },
    { "do": ["sleep", 1] }, { "do": ["shot"] }]
   ```

3. **Run it** (one world, fake minds, loopback; the first run builds the engine for this checkout, a minute or two
   with the shared cache):

   ```sh
   node tools/playtest/eden-showcase/showcase.mjs --only <area> --bodies 2 --plain --act .local/<name>-acts.json --shots --exit
   ```

   `--plain` keeps the default body, the person the page draws with the humanoid rig: a clip or a pose plays only on
   it (`--presets` dresses bodies from the catalogue, most of which have no arms to move). With a `shot` step the page
   is opened on the plan's first view before the acts; each `shot` is `shots/<area>-<view>-act<n>.png` in the run
   folder it prints. Look at them: the thing stands where the plan put it, drawn as its shape, not a plain box (a box is a page built before
the kind: build it again, step 3), both Souls are at it, and after the form
   both are mid-move, in step. A part starts on the next beat after its start-up, so take one picture a second or
   two after the form. Only the plan's first view is held: put the view you want first. `act ... --wait` answers
   after a one-shot move has ended; to see one mid-move, send it without `--wait` and take a `shot` every
   `["sleep", 0.25]` for two seconds.

## 7. One local run with two live seats

Two real agents, each told only a goal, on the same local Eden. This spends model time: the task must say so, with
its cap. Start the world and leave it up:

```sh
node tools/playtest/eden-showcase/showcase.mjs --only <area>        # prints `ready <page>`; Ctrl-C stops it all
```

Then pair two seats, each in its own folder **outside the checkout** (a seat started under it writes into the
repository's own `.souls`), with the Soul client the world serves. `page` is the `ready` address; `world` is the
address before `/w/dev/` on its `new engine:` line:

```sh
seat=$TMPDIR/<name>-seat-1; mkdir -p $seat && cd $seat
curl -fsS "${page%/}/soul.mjs" -o soul.mjs
node soul.mjs --home $seat/.souls pair "$page"           # its last line holds "code"
curl -s -X POST -H 'content-type: application/json' \
  -d '{"code":"<code>","confirm":true,"test_person":"<name>-owner-1"}' "$world/v1/pair/approve"
node soul.mjs --home $seat/.souls start
```

Before the live seats, play it once yourself from the same seats, with nothing but what the client says: `find
<words>`, `join <id>` (read its `lead` line), `inspect <id>` (the offers), `act <form>:<id> --wait`. If any step
needed a command no answer named, fix the activity first. Then give each seat's harness one goal in plain words
("There is a cheer bell near you. Ring it with another Soul and celebrate together.") and nothing about commands: the
client's own `help` teaches them. Count what each seat sent until both took part, and how many were refused; the
activity passes when both did it from the facts alone. A seat that needed a command no fact gave is a defect in the
activity's card, roles or forms: fix it there.

## 8. The pull request

The PR closes the activity's task and says, under **How it was checked**: the `prove` verdict line and the sheet,
the served test's line (`cargo test ... -- --nocapture` prints it), the still (uploaded with
`node tools/proof/upload.mjs`, never committed), and the two seats' counts. Add the changelog fragment
(`changes/<issue>-<slug>.md`, one user-facing line). Run `node tools/proof/publication.mjs` on the text before posting.

## Times

Followed end to end for a trial activity (the cheer bell above, with a new move drawn by a clip), 13 Dec 2026:

| Step | Clock time | What it took |
|---|---|---|
| 0. Set up | 1 min | a warm checkout: installs, media and builds were cached; cold, the first engine build is about 3.5 min and the first world start about 2 min (#8130's trial) |
| 1. The short file | 2 min | written from the toast |
| 2. A move and its drawing | 1 min | four files and the table; a clip the rig carries |
| 3. Expand and prove | 1 min | `prove` itself 4 s; one look at the sheet |
| 4. The quick checks | 1 min | |
| 5. The served test | 3 min | written from `toast_with`; its first build and run 49 s |
| 6. The still | 9 min | four runs: the first build of the engine for the checkout (80 s), then three fixes found by looking (members too far off to walk over, bodies with no arms, the picture after the timer) that this page now says |
| 7. Two seats | 6 min | played from the client's answers alone, without a model: this found the missing `leads`; the live seats were not run (no model authorized for that task) |
| In all | about 25 min | by the agent that wrote this page; a fresh agent is timed by its own task |

Followed by a fresh agent for the shared meal (#8131: an existing activity with a hand-written entry, three new
moves, a seated role), 14 Dec 2026: set up under 1 min (warm); short file 3 min; moves and drawings 1 min; expand and
prove 1 min (the hand-written entry refused, removed); quick checks 2 min (a `reach_mm` over 700, the tests that
named the old form names); served test 5 min (the thing's slot and the seats not registered, the refusal's name,
`ci.sh quick`'s clippy); still 20 min (five runs: diners at the neighbouring table's chairs, the second view not
held, a `give` that ignored the pot, the page not rebuilt) and, after `ci`'s web job refused `pass` drawn by `give`,
about 15 min more (keys instead, and a run on an engine without the new moves); two seats: the live seats not run (no
model cap), and the five bodies' join answers named each next command (`yours to send here: serve`, the diner's part).
Each fault is now said above.

## When it goes wrong

- `activity.mjs` answers `{"ok": false, "errors": [...]}`: each error names its path and what is wanted.
- `prove` fails `check`: each finding carries its `fix`; `cases` and `look` are skipped until `check` passes.
- `draws.mjs` refuses a clip "is not a clip the rig carries": the name must be in every frame's `clipNames`.
- The served test's joins are refused `thing-reserved`: members placed beyond the role's `within_mm` walk to the thing
  on joining, and twenty joining at once from beyond it were refused so (13 Dec). Place the test's members within it.
- The still shows the Souls standing still: the picture was taken before the part's first beat or after the timer
  turned the field off; take one a second or two after the form. Check the part's act is a humanoid form.
- The thing is a plain box on the page: the page was built before its kind. Build it again
  (`pnpm --filter @souls/web build`) and run again.
- The bodies are round shapes with no arms: they wear catalogue bodies. Run with `--plain`.
- The Souls stay where they were: they were within `within_mm` already, so the join only linked them.
- A plain `join` put both seats in the crowd and the form is refused "who may: its ringer, and it has none now": add
  `leads` to the leading role.
