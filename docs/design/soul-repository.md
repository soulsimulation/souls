# The `soul` repository: what moves, the world kit, and a release in minutes

**Done (#6216): client work happens in [soulsimulation/soul](https://github.com/soulsimulation/soul).** This
repository pins the release it serves (`v2/client/release.json`), and CI refuses other changes under `v2/client/`
([v2/client/README.md](../../v2/client/README.md)).

**Design intent and planning baseline, not implemented API documentation.** Task K05
([#6055](https://github.com/soulsimulation/soulsimulation/issues/6055)) of the Soul client tranche
([#6050](https://github.com/soulsimulation/soulsimulation/issues/6050)). Read from main `45a7c9a1c`, 5 December 2026. The
owner has decided that the client moves to its own repository with a simpler release; this page decides the boundary
and the release before anything moves. It authorizes no work by itself: K36a (#6087), K36b (#6094), K37 (#6088) and
K43 (#6099) build against it.

Words used here:

- **Client**: the program an owner's agent runs to control a Soul, one file, served today as `eden.mjs`, with its skill.
- **Library**: the compiled world-copy library, `replica.js` and `replica_bg.wasm`, built from the Rust crate
  `v2/crates/replica`. The client's background process loads it to keep its copy of the world.
- **World kit** (kit): one versioned download, published from this repository, holding everything the client borrows
  from the world side: the library, world programs already built for tests, and a few shared data files.
- **Pin**: one small file in this repository naming the client release the worlds serve, by version and hash.
- **Served set**: the files a world's address answers for agents (`eden.mjs`, `skill.md`, `soul-client.json`, …).

## 1. Decisions

1. **`soul` holds the whole client, the creator command included.** The creator command stays in the bundle: it runs
   in the same background process, over the same socket, from the same home.
2. **`soul` is plain JavaScript. It never builds Rust.** What it needs from the world side arrives as the world kit.
3. **One channel from this repository to `soul`: the kit.** One channel back: a `soul` release, taken here by the pin.
4. **A `soul` release is a tag.** The tag runs the client's tests and one walk, builds the served set and publishes
   it with its hash. Aim: under 10 minutes.
5. **A machine starts serving a new client by a switch of one folder, chosen by version and hash, with no restart
   and no Souls release.** This is small server work (hours, not a day), so **K43 goes ahead** and the escape hatch
   is not used. Until K43 lands, a Souls release picks up the pinned client.
6. **A change that needs both sides lands world first, additive, then client** (section 5).
7. **The client's file is `soul.mjs`** (the tranche's default; the owner may still choose another name before K37).
   Every address a released client fetches keeps answering (section 7).
8. **The `soul` version line starts at 1.0.0**, above every client served so far (0.155.0 today), so a home sees
   every later release as newer by plain number. It no longer follows the Souls version.

## 2. What moves and what stays

| Moves to `soul` | From here |
|---|---|
| The client: the thin command, the background process, upgrade, home, wake, away, find, memory, and the creator command | `v2/client/src/` (129 bundled files, 147 test files) |
| The skill, the creator's skill, and help pages | `v2/client/skill/`, `v2/client/skills/`, `v2/client/src/help/` |
| The bundle builder, the loader and the start page | `v2/client/served/build.mjs`, `loader.mjs`, `instructions.md` |
| The client's tests, with the released bundles they upgrade from | `v2/client/**/*.test.mjs`, `v2/client/served/e2e/`, `v2/client/test/compat/` |
| The client evaluation tools: search runner, act scorecard, harness kit, client playtest, creator evaluation | `tools/client-eval/` (K06, K13, K25, K39), `v2/tools/creator-eval/` |
| Code only the client uses | `v2/tools/terrain/patch.ts` and its test; a copy of `tools/lib/is-main.mjs` |
| Pages that describe only the client | `v2/docs/agent-skill.md`, `v2/docs/creator-verbs.md`, the automation contract (K03), the skill design (K04) |

| Stays here | Why |
|---|---|
| Worlds, gateway, directory, supervisor (`v2/crates/`), the engine (`mars/`) | The world side |
| The library's source, `v2/crates/replica` | It is Rust, and the page loads the same library |
| The site and the page (`v2/web/`, `apps/web/`), god mode's page | Not the client |
| How a world answers the served set: `v2/client/served/serve.mjs` (moves beside the origin, `v2/tools/origin/`), the release scripts | Serving is the world's job |
| The ground model `packages/ground`, the furnishing recipes `tools/god-skill/recipes/furnish/`, the kinds in `content/kinds` | The server, the page and the world compiler use them too. The creator command gets them through the kit, so there is one source |
| The earlier client line of the old engine, `tools/world-launcher/soul/`, and `eden-sync.yml` | Retired line; not part of this move |
| Playtests and tools that use a client (`tools/playtest/`, `tools/world-launcher/cutover.mjs`, the installer) | They take the pinned client release in place of building it from the tree |
| The catalog design (K01), this page, the tranche and its tasks | The agenda is here |

Where the creator command lives: **in the bundle, in `soul`.** The other choice (the creator command stays here as
a second served file) would cut the background process in two across repositories: `daemon.mjs` imports six creator
modules. Lane G's work then splits by side: the verbs a creator's agent types and what `look` and `find` show (K14 to K17, K19) land in `soul`;
what the world must accept, the kinds, the page and the site's search (K18, K41) land here, by the rule of section 5.

`soul` is public, in the same organization, beside this repository. The start page's source link points at `soul` at
the release's tag.

## 3. The world kit

Today the client reaches outside its folder in three ways, and the kit replaces each:

| The client needs | Today | In the kit |
|---|---|---|
| The library | built from Rust in the same checkout (`v2/target/wasm-load/pkg`), copied into the served set | `lib/replica.js`, `lib/replica_bg.wasm` |
| World programs to test against (45 of the 147 test files start real ones) | `cargo build -p worldd -p gatewayd -p directoryd -p testworld -p assets` in the client's CI leg | `bin/linux-x64/` with those programs and directoryd's `register-world`, built in release mode |
| Shared files the creator command bundles, and helpers its tests start | relative imports into `packages/ground/src` (8 files, with `zod`), 47 furnishing recipes, `v2/tools/origin/`, `v2/tools/teardown/stop.mjs`, `serve.mjs` | `share/`, same files |

**What a kit is.** One file, `souls-kit-<version>.tar.gz`, attached to a GitHub release of this repository tagged
`kit-<version>`, with `kit.json` beside it and inside it:

```json
{ "version": "2.14", "protocol": 2, "commit": "<40 hex>",
  "library": { "sha256": "<of replica_bg.wasm>", "exports": ["WasmReplica", "WasmCopy", "wire_hello", "..."] },
  "files": [{ "name": "lib/replica_bg.wasm", "bytes": 0, "sha256": "..." }] }
```

**Its version** is `<protocol>.<n>`. The first number is the wire protocol the library speaks (`PROTOCOL` in
`v2/crates/replica/src/intents.rs`, 2 today). The second counts kits, one up each time.

**When one is published.** Each Souls release publishes one from the programs it has already built (no extra
build). Between releases, `kit.yml` is started by hand on main when a client change is waiting for something
(section 5). Nothing publishes a kit on every merge.

**The compatibility rule**, three lines:

1. **Client and library are one pair.** A `soul` release names one kit and carries that kit's library in its served
   set; a home stores the two together (`bin/lib/<hash>`, as today). They cannot drift apart on any machine.
   `soul`'s checks fail when the client calls an export that `kit.json` does not list.
2. **A world serves a client only when the kit's first number equals the world's protocol.** The pick-up here
   refuses any other pin; a world already refuses such a client in its first frame.
3. **Inside one protocol number, any kit works with any world, older or newer.** That is what the number means
   (the note on `PROTOCOL` in the code: a change to any frame after the first raises it). So world changes inside a
   protocol number are additive, and a client that uses something new must cope with a world that does not have it
   yet.

On a Mac, where the kit's programs do not run, `SOULS_KIT=<folder>` points `soul`'s tests at a folder laid out the
same way from a local build of this repository. The same switch lets one lane try both halves of a paired change
before either is merged.

## 4. The `soul` release

**What one release is.** A tag `v<x.y.z>` on `soul`'s main. Its workflow, one job on a hosted Linux runner:

1. Fetch the pinned kit by hash (cached).
2. Run the client's own tests: the ones that need no world, then the ones that start the kit's world programs.
3. Run one walk on a local fake-mind world: from an empty folder, pair, be approved, see the Soul, `look`, `find`,
   `act`; then a home on the previous release upgrades to this one and rolls back, with every file of the owner's
   data byte-identical. The walk records first-try acceptance of acts (the tranche's measure 10).
4. Build the served set, stamped with the tag's version and commit: the client, its hash file, the skill, the
   creator's skill, the start page, the safety page, the kit's library and `soul-client.json`.
5. Publish a GitHub release with `soul-client-<x.y.z>.tar` and `release.json`:
   `{version, sha256, bytes, clientSha256, kit, commit, firstTryAcceptance}`.

No Rust, no page build, no GPU, no remote gate. The version is stamped by the tag, never in a pull request, as today.

**How long.** Aim: under 10 minutes from tag to published release. K36a states the measured time. If the tests that
start world programs push it over, they run as parallel jobs; they are not dropped.

**On a pull request** the same steps 1 to 3 run as the one required check. `soul` has no proof tiers, no changelog
fragments (release notes are the merged titles), no merge train: green merges. What still binds is short and goes in
its `AGENTS.md`: fake minds only, a home's data and credentials are never read, rewritten or deleted, no secrets, no
device details in anything published.

**How a world starts serving it.** Today the served set is one folder per machine
(`/usr/local/lib/souls/client`); every world on the machine answers from it, and it is read on each request, so
replacing the folder needs no restart. Three steps:

1. **Pin.** A pull request here changes one file, `v2/client/release.json`:
   `{version, sha256, bytes, kit, minVersion, supported: [...]}`. `minVersion`, the oldest client a world accepts, is
   the world's statement and stays here; the pick-up writes it into `soul-client.json`. A pin-only pull request runs
   one job, the pick-up check: fetch the release, verify the hash, compare the kit's protocol, run the compatibility
   tests of section 6 and the first-run walk with that client against the newest kit's world programs. No Rust
   build, so minutes.
2. **Switch (K43).** `client-ship.yml`, started by the release owner, reads the pin from main, fetches and verifies
   the release, stages it by hash and replaces the folder, keeping the one before. It then reads `/v1/config` on a
   production world and expects the new version and hash; otherwise it puts the earlier folder back. A wrong hash is
   refused before anything is touched. Worlds, gateways, the page and the directory are not touched.
3. **A Souls release** bundles whatever the pin names, in place of building the client, so both paths agree and a
   release that finds the same hash already served skips the step.

Expected time from tag to production serving it: about 20 minutes (release under 10, pin check and merge about 10,
switch about 2), none of it a Rust build. A rollback is the pin put back and the switch run again.

**Until K43 lands** (the interim, and its cost): step 3 alone. A client release then waits for the next Souls
release, which by the owner's cadence can be days, and the tranche's measure 11 is not met.

## 5. A change that needs both repositories

The audit asked how a pair lands when the client needs a change here. The rule:

1. **World first, alone, additive.** The change here (a new library export, a field number, a kind, a route) merges
   through this repository's normal queue with its own tests, and must leave every released client working.
2. **A kit.** `kit.yml` is run on main (or the next Souls release publishes one).
3. **Client second.** The `soul` pull request raises its kit and uses the new thing. It links the pull request
   here. Until the kit exists its check is red, so it is opened as a draft.
4. **If the new thing is in worlds, not only in the library,** production does not have it until a Souls release. The
   client asks the world, falls back with a plain sentence when it is missing, and never assumes it. A new library
   function that runs only on the owner's machine works at once in every world of the same protocol.
5. **One task may cover both halves.** Its Touches list files in both repositories; it is two linked pull requests;
   it is done when a client release with it is pinned here. The lane tries both together first with `SOULS_KIT`.
6. **A breaking change raises the protocol number** and is the one case that ships as a flag day: the change here,
   the client release on the new kit, and the pin with a raised `minVersion` all go out in one Souls release. Homes
   on the earlier client are told to upgrade through the frozen addresses, as today. Expected: rare.

**The audit's example, K07.** K01's page found that saving the copy on disk needs no library export, so K07 is not
a pair: it lands in `soul` alone. The real pairs in this tranche:

| Task | Here, first | In `soul`, after a kit |
|---|---|---|
| K14, K15, K17 | field numbers 106 to 108 reserved in `v2/crates/replica/src/fields.rs`; the `eden:part` kind in `content/kinds` | the verbs that name a place, label a part, write a description |
| K09b | only if a row's state needs a new library read | the row's `state` |
| K21 | the news feed the site serves (`tools/world-launcher/feed.mjs`) | `news` and `news --new` |
| K18, K41 | all of it (page and site) | nothing |

## 6. Pull requests, issues and compatibility tests at the move

**The move** happens in one sitting, with history (`git filter-repo` over the paths of section 2; `v2/client` has
307 commits), between K36a and K36b:

1. The coordinator stops dispatching client work. K36a lists every open pull request that touches `v2/client/`,
   `tools/client-eval/`, `v2/tools/terrain/` or `v2/tools/creator-eval/`.
2. Each listed pull request is merged first, or its lane re-opens it on `soul` after the move. Paths keep their
   shape (`v2/client/src/x` becomes `src/x`), so the commits carry over as patches. A pull request that touches
   both sides is split by the rule of section 5. Open today and touching the client: #6045, #6047, #6048, the K03
   and K04 design pages (#6101, #6103), and wave 1's builds (K12, K13, K20 to K23, K33, K39).
3. K36a makes the repository and one tagged release. K36b pins it, removes the client here, and leaves
   `v2/client/README.md` saying where it went, because start pages already released link to
   `tree/main/v2/client`. Links to a commit keep working: the history stays here too.

**Issues** are not transferred. The tranche and its tasks stay here, with the agenda; a `soul` pull request
names its task as `soulsimulation/soulsimulation#<n>`. Open client issues stay here until closed. After the move, a new
defect in the client alone is filed on `soul`.

**Compatibility tests against released clients** keep running, each where the thing it guards lives:

| Guards | Test | Runs |
|---|---|---|
| A new client takes over a home from any released client, data untouched | the released bundles (`test/compat/released/`, and every `soul` release) upgraded to the head client; today's `old-line.test.mjs` and `upgrade/*.test.mjs` | in `soul`, on every pull request and tag |
| The world keeps answering released clients: the frozen addresses, the upgrade refusal, pairing again by former ids | today's `upgrade-compat.test.mjs` and `frozen-world.mjs`, kept here in `v2/client/test/compat/` with the two 2.36 bundles, plus the pinned release and each one the pin lists as `supported`, fetched by hash | here, when world code, the origin or the pin changes |
| The first day works with the client the worlds will serve | the first-run walk with the pinned client | here, in the pick-up check and before a Souls release |

## 7. The file's name and the addresses that keep answering

The client's file is `soul.mjs` (K37). Homes and guides today use two names, `eden.mjs` and, in a home's folder,
`souls.mjs`; both keep working.

Under a world's address, for as long as any released client is supported:

- `/eden.mjs`: the same bytes as `/soul.mjs`, with its one-line `const VERSION = "x.y.z";`.
- `/eden.mjs.sha256`, in the form `shasum -a 256 -c` checks.
- `/skill.md` (still `name: souls`), `/creator.md`, `/instructions.md` and `/llms.txt`, `/safety.md`.
- `/replica.js`, `/replica_bg.wasm`.
- `/v1/config` with `soulClient` and its frozen fields; `source` now names `soul`.
- New beside them: `/soul.mjs`, `/soul.mjs.sha256`.

In a home: `.souls/bin/eden.mjs` stays the place an older copy hands off to (frozen in
`docs/architecture/api.md`, "Soul client upgrade"), and a folder's `eden.mjs` or `souls.mjs` forwards to `soul.mjs`.
Between K36a and K37 the `soul` bundle is still named `eden.mjs`; K37 renames it there and adds the new addresses
here.

## 8. What this means for the tasks

| Task | Verdict | What changes |
|---|---|---|
| A new task, the world kit | proposed to the coordinator | `kit.yml`, a small pack script and one step in the Souls release, here. About 2 h. K36a's checks cannot run without it; without the task, K36a's escape hatch (a pinned copy by hash) is used and the walk waits. |
| K36a (#6087) | game plan sharpened | The move list of section 2; history by `git filter-repo`; the release of section 4; version line from 1.0.0; the kit by hash and `SOULS_KIT`; its own short `AGENTS.md`. |
| K36b (#6094) | game plan sharpened; Touches too narrow | The pin file, the pick-up check, the Souls release taking the pinned release, compatibility tests kept here (section 6), `serve.mjs` beside the origin, the README left behind. It must also touch the tools that build the client from the tree today (`v2/tools/ops/`, `tools/playtest/`, `tools/world-launcher/cutover.mjs`, `install-v2.yml`): the coordinator's call. |
| K37 (#6088) | stands, sharpened | Section 7: three names in use, not two; the list of addresses; the hand-off place in a home is frozen. |
| K43 (#6099) | goes ahead, after K36b | Not a choice per world: one served folder per machine, switched by version and hash with no restart (section 4, step 2). Its three "Done when" items stand as written. |
| K07 | not a pair | Lands in `soul` alone (section 5). |
