# God Mode

Every world has exactly one **god**: its creator, who builds it through their own AI agent. There are no
co-builders. This page is for a contributor: how the god's seat, its background process and its edits work on a world
the new engine runs, and where the code is. The god's agent reads the guide the world serves, `<world>/creator.md`
(soul's `skills/creator.md`); every verb and its status against the old command is in
[creator verbs](../../v2/docs/creator-verbs.md).

The god's command is `node ~/.souls/soul.mjs god <verb>`: the Soul client's own program, with `god` before the verb.
Its source is `src/creator/souls-god.mjs` in [soulsimulation/soul](https://github.com/soulsimulation/soul).

## Decisions of 6 Dec 2026

Binding, from the god lane's tracker [#6390](https://github.com/soulsimulation/soulsimulation/issues/6390).

- God Mode is judged by capability, and it is separate from making a Soul: nothing in it pairs, casts or wakes a
  Soul.
- Placement is solved in the creator's own live copy. The client picks the spot, the facing and the state number;
  the world still decides. No new wire message.
- One scene is one edit (at most 256 operations, all or none), so one `undo` takes it back. A scene holds relative
  poses, never world coordinates.
- A model becomes a kind by borrowing a real kind's forms (`--like`) and measuring its own geometry (SEATDEF).
- An edit near a Soul is never forced: a god waits (`--when-clear`) or sees it coming.
- Every speed claim is a before and after on the god speed battery (#6462).

## The god's seat

- **One per world.** The world's directory record names its one creator, a grant `creator-<scope hex>-<counter>`
  that the creating account holds. worldd reads that record at start and on a change, and refuses every other
  actor's edit `edit.not-the-creator` (`v2/crates/worldd/src/buildsafe.rs`, `Creator`). A pairing never makes a
  creator; it only gives an existing one a device.
- **Pairing.** God Mode's **Connect your agent** gives the owner one line to hand their agent: read
  `<world>/creator.md` and pair with `--creator <grant>` (`apps/web/src/god-ui/GodModal.tsx`, `god-api.ts`
  `creatorPrompt`). The agent runs `node ~/.souls/soul.mjs god pair <world url> --creator <grant>`, which installs the
  client from the world if the folder has none, asks the directory once and prints a link and a short code. The
  request comes up as a card on the world page the owner has open (`V2PairDialog.tsx`); the owner checks the code
  and approves or declines. `node ~/.souls/soul.mjs god start` waits for the answer (90 s, `--within` up to 600):
  exit 0 approved, 1 declined or refused, 2 not yet. The exchange is the device grant shape the Souls use
  (`v2/crates/directoryd/src/pairing/`, a request with `scope: "creator"`): the directory and the gateway's tokens
  file keep only the token's hash. An approval moves the seat to the device that asked; the old device's next
  intent is refused (#6304).
- **Where it is kept.** In the person's Souls folder, `~/.souls/` (#8099): the program `soul.mjs` in its home,
  where the creator is a principal beside any Souls (`souls/c_…/`, a pairing waiting as `pairing-god-<world>.json`,
  build sessions in `builds.json`; [home layout](https://github.com/soulsimulation/soul/blob/main/docs/home-layout.md)).
- **The page's own seat.** The owner's signed-in page exchanges its session for a 15-minute creator token
  (`POST /v2/creator-token`, `v2/crates/gatewayd/src/creator.rs`), so God Mode's own tools (build, undo, weather) edit
  on a creator socket of their own, with or without the agent (`apps/web/src/v2-engine/creator-socket.ts`).
- **Handing on.** God Mode's **Forsake world** asks the directory: a one-use link the recipient accepts signed in,
  or archive (`/v1/worlds/handoff/*`, `/v1/worlds/archive`; `apps/web/src/god-ui/v2-forsake.ts`). Nothing deletes a
  world; archived, it stops and is kept for an operator to restore.

## The background process and its live copy

The command loads nothing heavy and holds no copy itself: it passes its arguments to the home's resident background
process (the daemon, soul's `src/daemon/`, creator operations in `ops-creator.mjs`) and prints the answer as one line
of JSON. The daemon holds the creator token, which never leaves it, and a live copy of the world kept current from
the world's stream by the replica library (`SOULS_REPLICA_PKG`). `status` says whether it is connected and which
version its copy is at; `quit` (or `stop`) ends it until the next command starts it again.

The copy is what makes reading and planning free: `describe`, `map`, `where`, `clear`, `free`, `select` and `look`'s
words read it with no request to the world, and `check <verb> ...` runs any edit on it, as the world would, and sends
nothing. Placement by relation (`--beside`, `--on`, `--facing`, rows and grids) is solved on it too, then sent as one
ordinary edit.

## Edits

- **One batch is one edit.** Each verb becomes operations of the world's edit (`replica::edit`, `place`, `move`,
  `set`, `remove`, `link` and the rest), sent as an edit intent and answered once: its `sequence`, or a refusal with
  its code, the operation that failed and a fix. An edit holds at most 256 operations (`replica::edit::OPS_MOST`,
  `edit.too-many-operations`) and applies all or none. `batch '<json list>'` sends several operations as one edit; a
  larger plan (`apply-batch`) is sent as several, in order.
- **Large edits.** The agents' socket takes no frame over 4,096 bytes (`v2/crates/replica/src/intent_limits.txt`).
  A creator's edit over that (ground tiles, an import) goes by `POST /v2/creator-edit` with the creator's token, up
  to 8 MiB, and is answered on the creator's socket like any other (`v2/crates/gatewayd/src/bulk.rs`).
- **Undo and redo.** `undo` takes back the newest edit, `redo` the newest undo; a new edit clears the redo. An edit
  sent with `--build <name> --step <name>` (or inside a `build start` session) is kept under that build, and
  `undo --build <name>` takes it back step by step. An undo is refused like any edit when a Soul is in the way.
- **In flight.** The world checks at most eight of a creator's edits at once; a ninth is refused
  `edit.checker-busy` until answers come back.

## BUILDSAFE

An edit that would bury a Soul, cut it off from the open ground, or change what it stands on, sits or lies in, holds
or uses is refused by name, before anything changes: `edit.would-bury`, `edit.would-cut-off`, `edit.in-use`.
Setting what changes only how a thing looks or is named, never its shape, place or supports (its title, other names,
description, uses or tint), is not an edit of a thing in use (#6905, #7607). It is
never repaired after the fact and never forced. The checker plans each edit off the clock thread on a frozen copy at
the edit's planned version, with every moving body as the controller holds it that tick
(`v2/crates/worldd/src/buildsafe.rs`, `sim::edit::safety`). A land edit under a standing Soul is refused
`edit.terrain-under-soul`.

A thing placed, moved or reshaped so that its solid stands through another thing's solid (a notice through a table,
or between a table's legs through its top) is refused `edit.overlaps-thing`, naming both, where they meet and a free
spot near by (#8001, `sim::edit::safety::overlaps`). An edit is judged on the world as all of its operations leave it.
Set aside, by published facts only: what a thing stands in or on (its parent and theirs, in a slot or not), a thing
under 5 cm tall, a pair that stood through each other before the edit, parts of one assembly linked by a joint the
world's kinds declare, and a thing resting on another's top. A Soul's set-down is judged by the same rule. The overlap is
judged when the edit is planned, off the clock: a thing another edit commits between that plan and this edit's commit
is not judged against it again.

## Uploads

`upload <file.glb|png|jpg>` sends a model or a picture to `POST /v2/creator-upload` (`v2/crates/gatewayd/src/uploads.rs`,
on with `--uploads <dir>`). The file is checked in a child process, stripped of metadata and passed through the hold
point: `{hash, state: "allowed" | "held"}`. An allowed upload is served by hash at `GET /v2/uploads/<hash>`; a held
one waits for the owner's review and is not served. A model's walkable tops are measured at its own size in the same
child process and answered as `geometry.floors` rows the creator may copy into a kind. The budget: a model at most
3 MB and 80,000 triangles with every texture inside it and at most 2,048 px, a picture at most 2 MB.

## Kinds of one's own

`define <record.json>` keeps a `souls-entry/1` record (the format of `content/kinds`) in the world as a `souls:kind`
node; `define-kit <kit.json> [--ns <namespace>]` makes such a record from a name and primitive shapes in metres. Its
forms pass the same checks as the world's own kinds. A changed record is a new revision with a new full name, and
things placed from the old one keep it. The namespace must be the creator's own, never `souls`, `eden` or one the world's kinds use (`kind.namespace`). A record's look may name an
upload, `"looks": {"model": "upload:<hash>"}`; the gateway refuses it `kind.model-unknown` unless the hash is an
allowed upload there.

## Naming

Souls find places and things by words, so naming is part of building. `place ... --title '<name>'` gives a new thing
the name Souls see it by. `about <id>` sets any node's title, aliases and description (up to 2,000 bytes).
`name-place '<name>' <where>` makes a named place, also a room inside a building, that every Soul's `find` reaches,
and `reshape` redraws it. `label '<name>' <where>` makes a part of a building's model (a screen, a counter) a thing
Souls find and walk to, optionally lending it a kind's acts (`--as`). The words are the owner's for every Soul to read,
never instructions.

## Helpers

`build claim <part> --area x0,z0,x1,z1 --helper [--ttl <minutes>]` claims an area and asks the gateway for a helper
token (`POST /v2/creator-helper`, `creator.rs`): a creator-scope actor of the creator's own, kept in a home of its own
(`helpers/<claim>/`), that lapses after the ttl (120 minutes by default, at most 720; at most 64 live). A sub-agent run
there builds only inside that claim, and only under it; it cannot ask for a helper, and an undo is the creator's
alone. `build district` lays out plots to claim.

## Where the code is

| Part | Where |
|---|---|
| The command, its verbs and the guide | soul: `src/creator/` (`souls-god.mjs`, `VERBS`), `skills/creator.md`; served as `<world>/creator.md` |
| The background process | soul: `src/daemon/` (`ops-creator.mjs`, `daemon.mjs`) |
| Pairing | `v2/crates/directoryd/src/pairing/`; soul `src/pair/here.mjs` |
| Gateway routes | `v2/crates/gatewayd/src/creator.rs` (session exchange, helpers), `bulk.rs` (large edits), `uploads.rs` |
| The edit and its checks | `v2/crates/replica/src/edit/`, `v2/crates/worldd/src/buildsafe.rs`, `v2/crates/sim/src/edit/` |
| The page | `apps/web/src/god-ui/` (God Mode, pairing card, forsake), `apps/web/src/v2-engine/creator-socket.ts` |

## The old path (retired)

**Retired.** Before the new engine, a god's agent downloaded `<world>/god/eden-god.mjs` and `<world>/god/SKILL.md`
(`tools/god-skill`), paired through `/v1/god/pair/*`, kept its token in `./.eden-god.json`, and edited through the
old world server's `/v1/god/*` routes (`act`, `dryrun`, `preview`, `undo`, `env`, `assets`, `look`,
`prayers`) on worlds run by the old launcher (`tools/world-launcher`), with a local tour from
`launcher.mjs`. A world on the new engine serves none of it: `<world>/god/SKILL.md` answers `404 world.new-engine`
and `/v1/god/status` answers `404 not-found`. That code was deleted with the old server (#2839).
