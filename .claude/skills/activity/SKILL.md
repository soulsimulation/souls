---
name: activity
description: Add a group activity Souls do together (a toast, a bell, a class, a game round) as data, with a new move and its animation when none fits, and prove it end to end - the short file in content/activities, the move and its drawing, the cases, `pnpm entry prove`, a served test from the template, a still from the real page on a local Eden and a run with two live seats. Extends the `entry` skill. Use when a task says "add an activity", "a new activity", "a new move with its animation" or names a kind of thing Souls do together.
---

# activity: from one file to Souls doing it together

Follow [docs/soul-actions/new-activity.md](../../../docs/soul-actions/new-activity.md) step by step; it has every
command and what you should see. This skill is the order, the rules and when to stop. It extends the
[`entry` skill](../entry/SKILL.md): its loop (write, prove, look, revise up to three times, attach) applies to the entry
the short file writes.

## The steps, in order

0. **Set up** the checkout once (`pnpm install --frozen-lockfile`, `pnpm assets:pull`, the page and viewer builds,
   `npm --prefix v2/web ci`). Set `CARGO_BUILD_BUILD_DIR` to a folder in your worktree when worktrees share a build
   folder, for every step that builds. Cold, the first engine build takes about 3.5 min and the first world start
   about 2 min. Search `content/activities/` and `content/kinds/` for the activity and its synonyms first: if it exists
   (the toast does, twice), change it or name yours for how it differs. Choose the shape (a thing with roles, or open
   ground offered) and the move. Write down the clock time at the start of each step: the pull request states them.
1. **The short file**, `content/activities/<name>.json`, from the cheer bell in the page's step 1, never from
   `toast.json` (older than these rules: no `leads`, no `on_beat`, `within_mm` 15000). The role that starts things
   `leads` the others and is not `open`; parts are `on_beat`; `within_mm` is how close members gather. When each
   member needs a spot of its own, give the role the thing's own places (`"in": "this"`, as the shared meal's diners).
2. **A move and its drawing**, only when no body form fits: `content/moves/<move>.json`, its line in
   `v2/crates/worldd/src/moves.rs`, `content/draws/<move>.json` (a clip the rig carries is cheapest), the body's form in
   `content/kinds/body/humanoid.json`, then `node tools/entry/draws.mjs`. Never hand-edit `draws.generated.ts`.
3. **Expand and prove**: `node tools/entry/activity.mjs <file> --out content/kinds/<family>`, then
   `node tools/entry/prove.mjs <family>` (clean JSON; `pnpm entry prove` prints a banner first). Look at the sheet.
   Build the page again after any new kind, or it is drawn as a plain box.
4. **The quick checks**: your row of `activity.mjs --check`, `draws.mjs --check`, the move and activity tests,
   `take-draws.test.ts`.
5. **A served test** in `v2/crates/worldd/tests/acts/<name>.rs` from `toast_with`, registered at the end of
   `role_part.rs`; with 2 and 20 members, every one within the roles' `within_mm` (not the toast's layout), every
   part on the same beat. `cargo fmt`, then `v2/tools/ci.sh quick`, before pushing. A form's `says` is the world's
   refusal; a Soul whose client stops the act itself reads the client's words instead.
6. **A still on a local Eden**: a plan in `worlds/patches/eden-2026-showcase-<area>-<date>/batch.json` with one view
   (a real Eden plan: leave it uncommitted unless the task places the activity in Eden),
   an acts file with `shot` steps, `showcase.mjs --only <area> --bodies 2 --plain --act <file> --shots --exit`. Look at the
   picture yourself: the thing drawn as its shape (not a box), both Souls at it, mid-move, in step.
7. **Two seats** on the same local Eden, each in a folder outside the checkout. First play it yourself from the
   client's answers alone (`find`, `join`, `inspect`, `act`); a step no answer named is a defect in the activity.
   Then **two live seats**, each given a goal only. Only
   with the task's authorization and cap for a live model; otherwise say it is left for the train's proof issue.
8. **The pull request**: the verdict line, the sheet, the served test's line, the still (uploaded, never committed),
   the seats' counts and the time of each step.

## Rules that bind

- General names; no kind or role name in engine code; nothing a test driver knows that a Soul's facts do not say.
- Drawn or it is not an action: a picture from the real page, looked at, before you call it done.
- In step: members' parts `on_beat: true`; no page-side clock.
- Never edit a written case to make it pass; fix the short file and write again.
- **Stop** when the activity needs something the format cannot say (a new need, step, change or kind of place): file
  a task naming the missing block and what it is for, and hand back. Do not build an engine block inside an activity
  task.
