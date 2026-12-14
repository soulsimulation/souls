# Creator verbs: the old god command to `soul.mjs god`

Every verb of the old engine's god command (skill 1.9, retired with that engine) and what a world on
the new engine offers instead: the creator's command, run as `node ~/.souls/soul.mjs god <verb>`. Its source is
`src/creator/souls-god.mjs` in [soulsimulation/soul](https://github.com/soulsimulation/soul), and its own verb list
is `VERBS` there (line 199, checked at soul main `90d77ea`, 7 Dec 2026). `node ~/.souls/soul.mjs god` with no
arguments prints every verb with its flags; the guide a world serves is `<world>/creator.md` (soul's
`skills/creator.md`).

Each row says **has**, **partial** (and what is missing), **gap**, or **retired** (an old verb deliberately not
carried, with the reason), and names the open task where there is one. Every edit goes through the world's safety
rule (BUILDSAFE): an edit that would bury a Soul, cut it off or change what it uses is refused by name
(`edit.would-bury`, `edit.would-cut-off`, `edit.in-use`), never repaired after the fact. A seat placed or moved with its stand point in a doorway's or a stair's clearance, where no walk
ends, has its stand point adjusted on the post-edit map. When no legal endpoint lies within reach of that final stand point, the edit is
refused `edit.place-in-passage` (#7820), naming the seat and its slot. A thing whose solid would stand through
another thing's is refused `edit.overlaps-thing` (#8001), naming both and a free spot; a batch is judged on its final state. How it fits together:
[God mode](../../docs/architecture/godmode.md).

## Seat and session

| Old command | `soul.mjs god` | Status |
|---|---|---|
| `register`, `mint`, `pair` | `pair <world url> --creator <grant>` asks the world's directory once and prints the link and code for the owner; `start [--within <s>]` waits for the answer | has |
| `status` | `status` (the background process: connected, copy version); `quit` (or `stop`) ends it | has |
| `doctor [--fix]` | `status`, `quit`; the background process holds the token and the copy, so there is no lock file to repair | retired: no locks |
| `help`, `schema [--md]` | no arguments prints the usage; `describe` lists each kind and what it admits | has |
| `trace` | `trace [n]`: the creator's last commands (the process keeps 200, across restarts), each with its time, verb, result and refusal | has |
| `request <clientRef>` | each edit is answered once with its `sequence` and, on a refusal, its code, op and fix | retired: one answer per edit |
| `listen`, `ack` | `listen [<seconds>] [--follow]`, `pending`, `ack <message id> "<reply>" [--close done\|failed]`: the owner's messages from God Mode's command box | has |
| `prayers`, `answer` | `prayers [--all]`, `answer <prayer id> "<words>"` | has |
| `flags`, `flag` | gated off on soul.game (`godFeature("flags")`) | retired: not offered today |

## Reading the world

| Old command | `soul.mjs god` | Status |
|---|---|---|
| `describe <ref>`, `map`, `history`, `resolve` | `describe` (every node and kind), `describe <id>` (one thing in full), `map` (the world at a glance), `history --at \| --thing \| --soul`; a name resolves through `where <name>` and `select --name` | has |
| `mirror`, `snapshot`, `query`, `follow`, `stream` | the background process keeps a live copy; `describe`, `select` and `where` read it | retired: the copy is local |
| `defs <words>`, `catalog`, `find`, `recommend`, `taxonomy` | `catalog`, `find <words>`, `recommend <what>`, `taxonomy`, from the kinds kept in the home | has |
| `where`, `reach`, `clear`, `free`, `verify-use` | `where`, `clear` and `free`, read from the copy with no browser; `check` runs any edit on the copy and names the refusal | partial: no `reach` read |
| `look`, `thumbnail`, `kit look` | `look`: a picture drawn here from the public stream, or with no picture the copy's words for it | partial: no `thumbnail` or `kit look` |
| `examples`, `gallery`, `parts` | the creator guide teaches by example | retired: docs |

## Building

| Old command | `soul.mjs god` | Status |
|---|---|---|
| `place <def> --at x,z` | `place <kind> --in <id> --at x,y,z` (metres in the parent), `--title '<name>'` | has |
| `place --near/--inside/--on/--along/--against/--between/--facing/--count/--row/--grid` | `place --beside/--on/--facing/--near/--inside/--against/--between`, `--along <path or id> --count n [--step m]`, each chosen on the copy and sent as one edit; `--row n --gap m [--along x\|z]` and `--grid CxR --gap m`, each one all-or-none batch | has (#6463) |
| `place <path-def> --from --to`, `place <area-def> --rect/--circle/--area` | `place <kind> --path '[[x,z],...]' [--width m]`, `--area`, `--rect`, `--circle` | has |
| `move <ref> --by / relations / --in` | `move <id> --at`, `move <id> [<id> ...] --by dx,dz [--yaw r]`, `move ... --beside/--facing/--near/--inside/--against/--between`, `move <id> --in <parent> [--at x,y,z]` (one batch of remove and place: a new id, its words, state and marks kept; refused `move.has-contents` with things in it) | has (soulsimulation/soul#99, #6464) |
| `set --param --state` | `set <id> <name or number> <value>`, `place ... --state name=v`, `place ... --stocked [n]`, `stock <id> [n]`: a state field by its kind's name for it (`state.unknown` lists them) | has (soulsimulation/soul#99, #6464) |
| `recolor` | `recolor <id> '#rrggbb' [--part <part>]`: a tint on the thing or one named part (field 145); `undo` takes it back | has |
| `remove` | `remove <id>` (and its subtree) | has |
| `clone`, `select [filters] [--remove ...]` | `clone <id> [--at x,z] [--count n] [--step dx,dz] [--yaw r]`; `select [--kind] [--name] [--in] [--area] [--near --radius] [--remove \| --by dx,dz]`, one edit | has |
| `plan`, `preview`, `commit`, `act`, `dryrun` | `check <verb> ...` (on the copy, free) and `batch` (all or none); a reviewed plan as a file, `apply-batch` (below) | has |
| `group`, `undo`, `redo` | `undo`, `redo`; any edit verb `--build <name> --step <name>` groups it, and `undo --build <name>` takes a build back step by step | has |
| `build start/step/check/show/wait/resume/continue/pause/done/abandon` | `build start <name> --steps a,b,c [--brief]`, `build step`, `build show`, `build done`, kept in the home; every edit carries the session's build and step | partial: `check`, `wait`, `resume`, `continue`, `pause` and `abandon`, no task |
| `build district` | `build district [<id>]`, `build district <id> --file plan.json` | has |
| `build claim/release`, `--helper` | `build claim <part> --area ... \| --district <id> [--helper [--ttl m]]`, `build claims`, `build release <claim>`; edits `--claim <claim>` | has |
| `build rewind` | `build rewind <build> --to <step> [--dry]` | has |
| `about` | `about <id> [--title] [--alias ...] [--what] \| --set '{..}' \| --clear` | has |
| none | `name-place '<name>' <where>` and `reshape <place id> <where>`: a named place every Soul's `find` reaches | has (new) |
| none | `label '<name>' <where> [--box] [--as <kind>]`: a part of a building's model as a thing Souls find and walk to | has (new) |
| none | `arrival <place> \| --clear`: where new Souls arrive | has (new) |

### Reviewed plans: `apply-batch`

`node ~/.souls/soul.mjs god apply-batch <file> [--dry-run]` applies a committed `souls-named-batch/1` file
(`worlds/patches/<plan>/batch.json`). It names things by their template names, never by live ids, so one file works
on a local copy and on the live world (`src/creator/named.mjs` in soul). Its ops are `move`, `turn`,
`move-to-ground`, `set-param`, `about`, and (S01, #6218) these two:

- **`place`** `{"op": "place", "name": "showcase-dome-jukebox", "kind": "eden:jukebox", "in": "eden-dome/Living",
  "at": [2, 0, -2], "yaw": 3.1416, "title": "Jukebox", "aliases": [..], "fields": {"<n>": value}}`. `name` is the
  file's own name for the thing. It is kept as the thing's first alias (field 101), so a second run finds it and
  sends nothing (`already`). `in` is a template name, `<building>/<thing>` or `<building>/<room>`, `ground` (the
  open ground) or the `name` of a place earlier in the file. `at` is metres in that parent's frame; on `ground`,
  `y` is the height over the ground there; in a thing, with no `slot`, a point inside one of its boxes (its solids) is raised to
  rest on that box's top (#7503); a thing whose top is a slot (Eden's tables) is put on it with `on`. `on` (instead of `in`) takes the parent's first free slot that admits the
  kind, as `place --on` does, and `slot` names one. `yaw` is radians about +y. `title` is the name Souls see it by.
- **`remove`** `{"op": "remove", "node": "<name>"}` removes the thing and everything in it. If nothing has that name
  any more, the op is `already`. A thing a Soul owns (an owner mark, field 143, on it or in it) is refused before
  anything is sent (`edit.owned`). The world refuses a thing a Soul stands on, sits or lies in, holds or uses
  (`edit.in-use`, BUILDSAFE). Setting a thing's words (an `about`) is not an edit of a thing in use, so it applies.

A name that matches several things is reported and skipped, never guessed. A file of more than one edit (256
operations) is sent as several all-or-none edits, in file order. A place whose parent an earlier edit placed is sent
with the id that edit's answer gave the parent. If the world refuses an edit, its ops are sent again one at a time,
so each op gets its own outcome. A place whose parent was refused is not sent (`parent-unplaced`). `--dry-run` sends
nothing: it checks each edit on the creator's copy as the world would. Each op's line gives what would be sent
(`sends`) and, on a refusal, its code (`edit.kind-unknown`, `edit.would-bury`, `edit.in-use`,
`edit.would-cut-off`, `edit.overlaps-thing`).

## The world

| Old command | `soul.mjs god` | Status |
|---|---|---|
| `land raise/lower/.../water/extend` | `land <shape> ...`, `land water <id> --level \| --by`, `land extend --toward \| --bounds` | has |
| `weather`, `sky`, `strike` | `weather [--kind] [--minutes]`, `sky --palette <name>`, `strike <x,z \| id>` | has |
| `time [--speed/--pause]` | `time <HH:MM \| live>`: the hour the page shows the sky at (field 91 on the world node, display only); world time never stops or changes speed | has (speed and pause retired: parity row 97) |
| `expand`, `furnish`, `export`, `import` | `expand <m>`, `furnish <id> [--style s]`, `export [file]`, `import <file>` | has |
| `define`, `define-kit`, `upload` | `define <record.json>`, `define-kit <kit.json> [--ns]`, `upload <file.glb\|png\|jpg>` | has |
| hide an upload; hide a world | the world's upload store hides and shows an upload, and the directory keeps a world `unlisted` (#3698) | partial: no verb of the command |
| welcome message, visitor list | `welcome '<words>'`, `visitors` | has |
| `hours`, `event` | `hours <id> --open ... \| --closed`, `event <room or ground id> '<words>' --when ...` | has |
| `own`, `access`, `zone`, `zone-suggest`, `layers` | `own`, `access`, `zone`, `zone-suggest`, `layers` | has |
| `secret` | `secret` answers `secret.off`: every place is on every Soul's map (#1262) | retired: no place is secret |
| `price`, `currency`, `give`, `pay`, `relate` | only where a world opts in (`LAYERS=1`) | retired unless the coordinator says a world uses them |
| `constitution`, `amendments`, `decide`, `governance` | gated off on soul.game (`godFeature("constitution")`) | retired: not offered today |
