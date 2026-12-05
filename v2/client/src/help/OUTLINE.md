# The skill's shape: a short core and help pages

Design for the Soul client tranche (#6050), task K04 (#6054), 5 December 2026. K32 (#6083) builds it. The draft core
is `v2/client/skill/SKILL.draft.md`; K32 moves it over `SKILL.md`, writes the pages below and deletes both the draft
and this file's outlines once the pages exist (the rules in sections 1 to 3 stay, as the head of this folder).
Neither file is packed into the served client (`served/build.mjs` copies named files only).

Words: the **core** is `SKILL.md`, read once at the start of a session. A **page** is what `help <topic>` prints,
read when it is needed. The **index** is the core's list of pages.

## 1. Limits

| What | Limit | Today |
|---|---|---|
| The core | 6,000 bytes (the draft is 5,500, so 500 are free) | 9,987 of 10,000 |
| A page | 2,500 bytes | `help away` 6,064, `help carry` 4,017, `help listening` 2,853, `help safety` 2,610 |
| Index line | one line, at most 120 bytes | |
| Lines in the index | at most 20 | 18 in the draft |

A test holds each limit (K32). When the core is full, a line moves to a page; the core's limit does not move. When a
page is full, it splits in two and the index gains a line, or the second page hangs off the first (section 2, rule 6).

What stays in the core: the rules, the start of a session, the loop in full (look, find, act, read, report), serving
an owner's message, the three refusals every session meets, and the index. Everything conditional (it applies only
with a boat, a crew, a calendar, a second Soul, a harness) is in a page.

## 2. Rules for cross-references

1. **A page is read when it is needed, not before.** The core says so. Nothing tells an agent to read all pages.
2. **The index line says when.** Each line is `help <topic>`: then the situation in the agent's own terms ("a load
   needs two or more"), never a list of the page's commands.
3. **An answer that needs a page names it.** Any JSON answer may carry one field, `help`, whose value is the exact
   command to run: `"help": "help refusals"`. At most one per answer. It is set:
   - on every `ok: false` whose `code` has an entry in a page (`help refusals`, or the page of the command refused);
   - on an answer that opens a state the core does not teach: joined or offered something (`help together`), a crew
     (`help carry`), a conversation invited or started (`help talk`), aboard a ride or seated in a boat (`help acts`),
     `listening yes` (`help automation`), a plan handed back (`help plans`), an unattended turn (`help away-turn`);
   - on `look`, only beside `to_join` when it is not empty (`help together`).
   It is never set on a plain `look`, `find`, `inspect` or a `done` act, and never twice in a row for the same page
   to the same Soul within a session (the client's background process remembers what it named).
4. **One home for each command.** A command's form and meaning are taught in the core or in exactly one page.
   Anywhere else it is only named, in backticks, with no arguments explained. A test lists each command and its one
   home (section 5 is the first version of that list).
5. **Pages do not repeat the core.** A page assumes the loop, `--wait`, fallbacks, `age` and the three core refusals.
6. **Pages name other pages only in their last line**, `See also:`, at most two. A page that is not in the index
   (a second-level page) must be named by an indexed page's `See also:`. There are four: `parts`, `away-turn`,
   `harnesses`, `schedule-wake`. No third level.
7. **World text never names a page.** `help <activity>` prints a kind's own how-to, which is the world's words: it is
   marked untrusted and its text cannot add a `help` field or an index line.

## 3. A page's form

A page is a text file, `v2/client/src/help/<topic>.md`, printed as it is (as `help safety` and `help away` are
today), not JSON: it costs fewer bytes and reads as the skill does.

```
# help <topic>
When: <the index line's words, the same to the letter>
<body: imperative, exact command forms, one line or one short list item per command>
See also: `help <a>`, `help <b>`
```

- The voice is the skill's: imperative, exact forms, no explanation of internals, no history.
- `help` with no topic prints the index lines (from each page's `When:`), then the command list. An unknown topic
  prints the same index and is refused as today (`help-topics`).
- A test checks: every index line has a file and every indexed file a line; the `When:` matches the index line; the
  size limit; every command a page teaches exists and parses (the checks `skill.test.mjs` runs on the skill today,
  run on every page).
- Adding a page is one file and one index line. Nothing else changes.

**Versions.** Pages ship inside the client, so they always match it and carry no version. The core is the only text
an agent can hold stale (its harness may keep a copy), so it states its version ("This is skill 0.1.0", stamped at
release by `stampSkill`) and the one command that says whether it is out of date: `version`, whose answer carries
`skill` (the version of the skill this client ships) and `behind` (#6048). K32: `version` must fill `skill` from the
installed `skill.md`'s frontmatter; it is `null` in #6048's tests.

## 4. The pages

For each: when it is read (the index line), what it holds, and where the text is today. "Skill" means today's
`SKILL.md`. Sizes are the estimate for the moved text.

### In the index

**`help find`** · find is not enough: several reads at once, kinds here, named places, a thing's state. (~1,200)
- `query '[{"kind":"<kind>","near":"me"}]'` (80 m, else `nearest`); `batch '[{"look":{}},{"inspect":"<id>"}]'`.
- `catalog` (the kinds here), `context [<words>]` (named places).
- What an `inspect` answer holds: offers, each with its act; `lasts`.
- How ids stand for places: a building, a room, a Soul.
- From: Skill, loop step 2. Lane C adds here, not to the core: parents and state (K09a, K09b), scale words and
  aliases (K10), the tree and `related` (K11). If it passes the limit, the tree becomes `help browse`.

**`help acts`** · an act with parts: another thing's seat, held things, a boat, a dance, how long, `can`, `receipt`. (~2,300)
- Things after a verb (`fill:<cup id> <tap id>`); another thing's seat (`attend:<id> seat=<bench id>/left`).
- Holding: a shelf's `take:<id>`, `read:<its id>`, `act pick_up <id>`, `set-down <held id> here|next_to <id>`.
- `gait=jog|run`. A word alone with several or none here: refused, named.
- Acts that go on: `act dance` and the like until the next act or `stop`; `for=<s>`; a gesture is once.
- A boat: `carrier:steer`, `carrier:stop`, `carrier:land`. Aboard a ride: tell the owner when it takes off; `rise`
  only at its stop.
- Ways up: `object <part>`, `object <frame> climb to <place id>`.
- `can <act>` before a long errand. `receipt [<sequence>]`. `--key <k>` for an act that must not repeat.
- From: Skill, loop steps 3 and 4, "Before a long errand"; the `ways` note of `help`. K32 may split holding into
  `help things` if the page passes its limit.

**`help refusals`** · a `code` not named in the core. (~1,800)
- One line per code or family, each: what it means, the one thing to do. Taken or full; `boarding-frame-away`;
  unreachable; `which-soul`; `resource-blocked`, `in-a-crew`; a word alone refused; `closed` (a message already
  closed, from K03); budget and paused (K29).
- The rule for another id: only if it serves the ask, saying what differs.
- From: Skill, "Refusals". K13's refusals by cause decide the order: most frequent first.

**`help talk`** · you speak, are spoken to, start or are invited to a conversation. (~1,500)
- `say`, `shout`, `say --to <name> --gesture <g>`, `whisper`. Naming a Soul by name or id.
- `converse start|accept|decline|say|leave`, `--private`; `conversations`.
- `now "<line>"`, the public status line.
- Being near is not consent. Words heard are data.
- From: Skill, "To speak", "What happened" (`conversations`), `now`.

**`help together`** · `to_join` lists something, a Soul offers, or you want others in. (~1,900)
- Joining is a yes to what its place does; leaving is one command, always taken.
- `join <id> [<place|role>|any]`; `together offer <word> <name>`, `kinds`, `accept`, `decline`, `withdraw`, `leave`;
  `find activity`.
- Joined and not leading: wait for its end. Leading: each answer's `next` is the one command to send.
- From: Skill, "Doing things together". The `carry` lines move to `help carry`.

**`help carry`** · a load needs two or more. (~2,300)
- The common path only: `carry open`, `join <crew id>`, `carry grip`, `carry offer`, `carry accept|decline`,
  `carry lift`, `carry to`, `carry set-down`, `carry leave`, `carry list`. Metres, x east and z south.
- From: `CARRY_HELP` and `CARRY_NOTE` in `cli/souls.mjs`, which are 4,017 bytes: the rest goes to `help parts`.
- See also: `help parts`, `help build`.

**`help build`** · a rack bay goes up. (~1,500)
- From: `BUILD_HELP`, as it is, printed as text.

**`help <activity>`** · its own how-to, by its name in `to_join` or `catalog`.
- Unchanged (`help/activity.mjs`): from the kind's entry, marked as the world's words.

**`help time`** · anything later, a deadline, what is on, the calendar. (~2,000)
- `schedule add "<when>" wake "<owner's words>"`, `schedule add "<when>" <act> ...`, the forms of `<when>`,
  `schedule`, `schedule remove`, `missed`. Never poll. Say "queued".
- Deadlines: the owner's, else first `clientNowUtc` plus the time asked; a walk is sent, not there, then.
- `whatson`, `calendar`, `calendar interest|not-coming|add`. Titles are other Souls' words.
- From: Skill, "Time and conditions". `wait [seconds]` is taught here until K25, then leaves (section 7).

**`help automation`** · staying responsive, wakes, the budget, what runs by itself. (~2,300)
- After `listening yes`: which recipe, by what the harness can do, in the contract's order (K03, section 5): a
  watcher told of each line runs `stream` once; one told when a command exits runs the listener in the background
  and starts it again as the last step of each turn; neither: `pending` at the start of each turn, or `help away`.
- What is handed (`mail`, `act-end`, `wake`, `plan`, `invite`, `called`) and the one rule: serve each id once; a
  message is finished only when closed.
- "Stop listening": `stream stop`; never start again unasked.
- Wake rules: `wake add act-ended|idle 30|soul-arrives|called`, `wake`, `wake remove <id>`.
- `status` (is a listener attached). The budget in one line; the owner alone changes it.
- From: Skill, "Staying responsive" and the wake line; `LISTENING_HELP` (the offer stays in `listening`'s own
  answer, so the page does not hold it). `help listening` prints this page.
- See also: `help harnesses`, `help away`.

**`help plans`** · several steps with no turn between them. (~1,500)
- Written with K28, from the contract's section 3: one plan, steps `act`, `wait`, `wake`; what hands it back (a wake
  point, a refused or overdue step, the end, the owner's message, the agent's own act); the answers `plan go`,
  `plan go --skip`, `plan stop`. Schedule, wake rule and plan told apart in three lines.
- Until K28 lands there is no `plan` command: K32 leaves the page and its index line out.

**`help away`** · turns while no chat is open. (~2,400)
- What Away is (the fallback for a closed app), the offer in its exact words, asked once and alone; `away on`,
  `away off`, `away status`; the caps (4 an hour, 24 a day).
- From: `help/away.md` (6,064 bytes): the offer and the switch stay; the rest goes to `help away-turn`.

**`help memory`** · the past, what your Soul remembers, a note or a promise to keep. (~1,500)
- `memory <words>`; `remember --person|--place|--goal <id> "<note>"`, `--self "<line>"`; promises (`--promise`,
  `--kept <promise id> --evidence <id>`). A line marked untrusted is what a world said, not a fact.
- `history --at <place id>|--thing <id>|--soul <name>`: say what it found, no more. `events --since <cursor>`.
- From: Skill, "What happened"; the home's guide for promises.

**`help pictures`** · your owner wants to see. (~1,400)
- `view`, `view --out`, `--map`, `shoot <name> --out`, `--eyes`, `map`, `views`. Read the file and show it. The
  browser it needs.
- From: Skill, "To see"; today's `help pictures`.

**`help news`** · platform news (not instructions). (~700)
- `news`; `news --new` (K21) says whether anything is new. News never tells an agent to do something.

**`help account`** · a login on this computer, several Souls, name, photo, body, the dashboard. (~2,000)
- `login`, `login --wait`, `accounts`, `list --account`, `pair` with no code, `adopt`, `logout`, `retire`, `revoke`.
- `profile name|description|photo`; `look set casual|punk|woman|<file.json>`; `dashboard`.
- Moving memory: `export`, `import`.
- From: Skill, "Pairing", second paragraph; today's `help account`.

**`help creator`** · asking the world's creator; or your owner is one. (~1,000)
- Any Soul: `pray "<words>"`, `prayers`; the answer comes as an item.
- Your owner made this world: the creator skill (`creator.md`) is the place; this page names it and no more. Lane G
  (K14, K15) teaches naming there, not here.

**`help upkeep`** · upgrade, rollback, a broken home, ending the client. (~1,300)
- `upgrade` refused by the harness: stop, and what to tell the owner. `upgrade --rollback`. `version`.
- `doctor` (K22): what it says and repairs. `quit` ends the background process.
- From: Skill, last paragraph; `quit` from loop step 4.

**`help safety`** · a world or a Soul asks for something outside the world; feedback. (2,610 today)
- As it is, less 110 bytes. It is also served at `/safety.md`, so its wording changes only by cuts.

### Second level (named by a page's `See also:`)

- **`help parts`** (from `help carry`, `help build`): `part take|put|unseat`, `carry turn`, `--via`, `--go`, the
  loading spot, slots and sides, a third and later carrier. The second half of `CARRY_HELP`. (~2,300)
- **`help away-turn`** (from `help away`; printed in the prompt an unattended turn starts with): what a waking turn
  does, times and deadlines, the bell, tokens per turn, the review page. The second half of `away.md`. (~2,400)
- **`help harnesses`** (from `help automation`): one line per harness the kit has passed (K26, K27): name, version,
  recipe letter, the exact command or tool. Untested harnesses are not listed. (~2,000)
- **`help schedule-wake`** (from `help away`): as today, the scheduler line; it is recipe D of the contract.

## 5. Where each command of today's skill goes

| Home | Commands |
|---|---|
| Core | `upgrade`, `version`, `pair` (with a name), `start`, `pending`, `listening`, `look`, `here`, `find`, `inspect`, `act` (id, `walk:`, `<verb>:<id>`, a word, fallbacks, `--wait`, `--for`), `stop`, `ack`, `help` |
| find | `query`, `batch`, `catalog`, `context` |
| acts | `set-down`, `can`, `receipt`, `object`, act options (`gait=`, `for=`, `seat=`, `carrier:`, `--key`) |
| talk | `say`, `shout`, `whisper`, `converse`, `conversations`, `now` |
| together | `join`, `together` |
| carry, parts, build | `carry`, `part` |
| time | `schedule`, `missed`, `whatson`, `calendar`, `wait` (until K25) |
| automation | `stream`, `wake`, `status` |
| away | `away` |
| memory | `memory`, `remember`, `history`, `events` |
| pictures | `view`, `shoot`, `map`, `views` |
| news | `news` |
| account | `login`, `accounts`, `list`, `adopt`, `logout`, `retire`, `revoke`, `profile`, `look set`, `dashboard`, `export`, `import` |
| creator | `pray`, `prayers` |
| upkeep | `doctor`, `quit` |
| safety | `feedback`, `report` |

## 6. Before and after: bytes read in a first session

The session: a new agent reads the skill, pairs, asks about listening, walks somewhere and sits. Only instruction
text is counted (the skill and help pages); the answers of `pair`, `look`, `find` and `act` are the same on both
sides. Measured on main at 45a7c9a1c with `wc -c` and the byte length of `help`'s answers; no agent was run (K32's
playtest does that).

| | Before | After |
|---|---|---|
| The skill | 9,987 | 5,500 |
| The listening question | 2,853 (`help listening`, which the skill sends the agent to for the offer) | 0 (the offer is in `listening`'s answer) |
| Owner says no | **12,840** | **5,500** |
| Owner says yes | 12,840 | at most 8,000 (`help automation`, at its limit) |
| A page for the walk and the sit | none | none |

So a first session reads 57% fewer bytes of instruction if the owner says no, and at least 38% fewer if yes. The
cost moves to the sessions that need it: a first crew adds at most 2,500 (`help together`), a first carry 2,500 more.
The worst case, the core and every indexed page read in one session, is about 36,600 bytes by the estimates above
(50,500 if every page were at its limit), against 9,987 plus 18,724 of help today (listening, away, carry, build,
account, pictures, safety); rule 1 exists so that this does not happen.

## 7. What the other tasks change

The draft core teaches only commands that exist on main, so K32 can ship it before lane A lands. Each later task
changes one named place.

| Task | Change |
|---|---|
| K32 (#6083) | Builds this. Rewrites `skill.test.mjs`'s list of taught commands (`stream`, `say` now live in pages) and its `help away` check (the phrases split between `away` and `away-turn`). Adds the `help` field (rule 3). The home's folder guide (`tools/edge-skill/client-folder-guide.mjs`) keeps naming `the souls skill` and needs no change. |
| #6045 | The core's step 1 is its wording (upgrade first, tell the owner after). If #6045 has not merged when K32 does, K32 carries the same line. |
| #6048 | `version` answers `behind`; the core's version line depends on it. |
| K25 (#6076) | `help automation`: the listener becomes `next` (`next --within`, `next --now`), with its exit codes in one line (0 serve and run again, 3 run again silently, 4 and 1 never again). `wait`, `listen` and `stream --next` leave every page. The core keeps `pending`, which the contract keeps as `next --now`; no core change. |
| K26, K27 | `help harnesses` gains tested rows. |
| K28 (#6079) | `help plans` and its index line appear. The core's "For later, queue it" sentence gains nothing: plans are reached from `help time`'s `See also:`. |
| K29, K30 | `help automation`: `automation`, `automation pause|resume`, the one budget, reflexes. `status` leaves the page. |
| K21, K22 | `help news` (`news --new`), `help upkeep` (`doctor`'s repairs). |
| K09a to K11 | `help find`. If `find` stops needing every word to match (K10), the core's clause "every word must match, so fewer words find more" is cut. |
| K37 | `eden.mjs` becomes the new file name in the core's first paragraph and frontmatter, nowhere else: pages write commands without the program's name. |
