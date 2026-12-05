# The skill's shape: a short core and help pages

The rules of K04's design (#6054), as K32 (#6083) built them. The pages are the `<topic>.md` files here; `pages.mjs`
names them and the codes each explains; `cli/skill.test.mjs` holds every rule below that a test can hold.

Words: the **core** is `SKILL.md`, read once at the start of a session. A **page** is what `help <topic>` prints,
read when it is needed. The **index** is the core's list of pages.

## 1. Limits

| What | Limit | |
|---|---|---|
| The core | 6,000 bytes | |
| A page | 2,500 bytes | |
| Index line | one line, at most 120 bytes | |
| Lines in the index | at most 20 | |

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
     `listening yes` (`help automation`), a plan handed back (`help plans`, once K28 adds it), an unattended turn (`help away-turn`);
   - on `look`, only beside `to_join` when it is not empty (`help together`).
   It is never set on a plain `look`, `find`, `inspect` or a `done` act, and never twice in a row for the same page
   to the same Soul within a session (the client's background process remembers what it named; not built yet, so
   today a `look` with `to_join` names it each time).
4. **One home for each command.** A command's form and meaning are taught in the core or in exactly one page.
   Anywhere else it is only named, in backticks, with no arguments explained. A test lists each command and its one
   home (`HOME` in `cli/skill.test.mjs`).
5. **Pages do not repeat the core.** A page assumes the loop, `--wait`, fallbacks, `age` and the three core refusals.
6. **Pages name other pages only in their last line**, `See also:`, at most two. A page that is not in the index
   (a second-level page) must be named by an indexed page's `See also:`: `parts`, `away-turn`, `away-setup`,
   `harnesses`, `schedule-wake`. No third level.
7. **World text never names a page.** `help <activity>` prints a kind's own how-to, which is the world's words: it is
   marked untrusted and its text cannot add a `help` field or an index line.

## 3. A page's form

A page is a text file, `v2/client/src/help/<topic>.md`, printed as it is, not JSON: it costs fewer bytes and reads
as the skill does. `help schedule-wake` is the one exception: its answer is made for this home (its folder and
commands), as JSON.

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
  size limit; every command a page teaches exists and parses.
- Adding a page is one file, its name in `pages.mjs` and one index line.

**Versions.** Pages ship inside the client, so they always match it and carry no version. The core is the only text
an agent can hold stale (its harness may keep a copy), so it states its version ("This is skill 0.1.0", stamped at
release by `stampSkill`) and the one command that says whether it is out of date: `version`, whose answer carries
`skill` (the version of the skill this client ships) and `behind` (#6048).
