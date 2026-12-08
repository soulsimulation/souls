# Contracts

The interfaces other programs and other lanes depend on, the rules a change must keep, and where each is held by a test.

## Product contracts between lanes

Sixteen contracts join the lanes of the plan of 6 Dec 2026 ([#6385](https://github.com/soulsimulation/souls/issues/6385)). Each has one owner lane, a page, a test that holds it, and a rule for how it grows, so that the next tranche adds to it instead of reworking it. The engine's trunk contracts (T0 to T11 in [`v2/docs/TRUNK.md`](../../v2/docs/TRUNK.md)) sit under C3 to C6 and keep their own pages and goldens.

**The rule.** A pull request that changes a contract's files says `Contract: C<n>` in its description and updates that contract's page and test in the same pull request. Add, never change a meaning: a command, field, order, kind or route is added; a breaking change needs the owner lane's design and a version step (C13). When the owner is another lane, that lane's binding design holds, and a fresh reviewer checks the change against it before merge.

| | Contract | What crosses it | Owner lane | Held by | How it grows |
|---|---|---|---|---|---|
| C1 | **Soul commands** | What an agent types and reads back: the one command shape (rule 11 of the plan), each command's words and flags, and the fields of its JSON answer, including `help`. | Client package | `soul`: `src/cli/skill.test.mjs` (skill size and shape), `test/compat/` (an older home still works). No table of every command and answer field yet: [#6599](https://github.com/soulsimulation/souls/issues/6599). | A new command is a new module and at most one help page. Never remove a command or change what an answer field means; add fields. The skill's core stays an index ([#6426](https://github.com/soulsimulation/souls/issues/6426)). |
| C2 | **The Souls home** | Every file in a Souls home (the `.souls` folder): what it holds, which module writes it, and what an upgrade may change. | Client package | `soul`: `src/home/layout.test.mjs` fails when the client writes a file the table does not list. | A new file adds its row in the same pull request. Souls are data: a second Soul is new files, never a second client. |
| C3 | **Intents and receipts** | The intent envelope, the closed list of orders, refusal codes, and a receipt's phases (accepted or refused, started, completed, failed or replaced). | Engine | `v2/crates/replica/tests/intents.rs` and the `intents-goldens` step of `v2/tools/ci.sh`, over `fixtures/intents/`. | A new order or refusal code is additive and comes with a fixture. The engine holds no open-ended order (T10). |
| C4 | **History and the public stream** | Every byte of history (effects), the views made from it, and the stream files a browser or a local copy reads. | Engine | Effects and views goldens in `v2/crates/replica/tests/`; `v2/tools/origin/origin.test.mjs` for the headers a cache needs. | Every effect carries a generic change any viewer can apply, so a new named event needs no viewer change. A view is rebuilt from the log, never patched. |
| C5 | **Kinds and the world model** | What a kind is (`namespace:name@hash`, numbered fields, slots, what it offers), the tree and typed links, and the field numbers a god writes (`uses` 109, other names 110). | World model and search | `fixtures/world-model/` and `fixtures/kinds/` in `v2/crates/replica/tests/`; the catalog checks in `tools/entry/`. | A new kind is a data file under `content/`. A field is added by number and never renumbered; a new revision of a kind never changes a thing already placed. |
| C6 | **Bodies and the skill interface** | A body's resources and size classes, poses, the reach rule, and the one narrow interface every skill uses to read and change the world. | Engine | `fixtures/bodies/`, `pose/`, `moves/`; the sim tests in `v2/crates/sim/tests/`. | Built-in skills use the same interface a creator's module will. Behaviour data cannot express is a pure, metered function named by its hash. No scripting language. |
| C7 | **Activities as data** | The entry format: roles, slots and their arrangement, forms, timers, links and turns, from which every group activity, game and carry is made. | Group activities as data | `tools/entry/*.test.mjs`, `packages/form-rules/cases/`, `fixtures/activities/`, `packages/conformance/`. | A new activity is one short file under `content/` with no engine change; [#6487](https://github.com/soulsimulation/souls/issues/6487) (a toast in under an hour) is the proof. A new block of the format is added to the format and its check together. |
| C8 | **Creator edits** | The god command's verbs, an edit batch that applies whole or is refused, the safety rule (an edit never buries or cuts off a Soul), uploads and helper seats. | God capability | `soul`: `src/creator/*.test.mjs` (souls-god); `souls`: `v2/crates/gatewayd/tests/`. Its verbs join the command table of [#6599](https://github.com/soulsimulation/souls/issues/6599). | A new verb is a creator module that sends edits through the batch. The search lane's naming verbs ([#6453](https://github.com/soulsimulation/souls/issues/6453), [#6454](https://github.com/soulsimulation/souls/issues/6454), [#6450](https://github.com/soulsimulation/souls/issues/6450)) are god verbs: the god lane reviews them. |
| C9 | **World search** | What `find` reads from the local copy (names, uses, kinds, parts, places, people, what is on), how it ranks, and the reason it gives. | World model and search | `soul`: `src/find/find.test.mjs`; the labelled search set ([#6571](https://github.com/soulsimulation/souls/issues/6571)) with main's score as its floor. | A new thing to search is a field the index reads once; an answer names why it matched. No model is called at query time. |
| C10 | **Page feed and camera** | How the page turns the stream into the scene (the adapter), how moves and held things are drawn from data, and what the camera reads: it produces a viewpoint and never changes the scene. | Broadcast and the page | `apps/web/src/v2-engine/*.test.ts`. | The page draws the generic change, so a new kind needs only its media and a new move only its data file ([#6486](https://github.com/soulsimulation/souls/issues/6486)). Broadcast and Follow read the scene, never the engine. |
| C11 | **Identity, pairing and seats** | Sign-in, an agent paired to a Soul on its owner's yes, Soul and god tokens and seats, and the bounds on asking. | Server | `v2/crates/directoryd` tests; `v2/crates/gatewayd/tests/`. | A token binds one Soul in one world, or one god seat; revocation ends it. A new seat kind is a grant, never a second sign-in. |
| C12 | **World routes and the front door** | Every public address of soul.game, which process answers it, and the world list. | Release, front door and checks | `v2/tools/origin/site.test.mjs`, `origin.test.mjs`; from outside, the release check of [#6339](https://github.com/soulsimulation/souls/issues/6339). | A new route is a row in the routes table; the front-door file is made from it ([#6338](https://github.com/soulsimulation/souls/issues/6338)), never written by hand. |
| C13 | **Versions, releases and the client pin** | Which client a world recommends and the oldest it accepts, the client pin in `souls`, the kit the client pins in `soul` (`kit.pin.json`), and what a release carries. | Release, front door and checks | The version gate of [#6399](https://github.com/soulsimulation/souls/issues/6399): a world change cannot merge when the pinned client can no longer pair, look and act. | The Versions series ([#6398](https://github.com/soulsimulation/souls/issues/6398), [#6399](https://github.com/soulsimulation/souls/issues/6399), [#6559](https://github.com/soulsimulation/souls/issues/6559), [#6400](https://github.com/soulsimulation/souls/issues/6400)) is this contract being written. A breaking change raises the floor, with the old client refused by name, never silently. |
| C14 | **Checks, proof and publication** | What a pull request must pass, the nightly, the proof a task posts, and the publication guard on outgoing text. | Release, front door and checks | Itself: a change to a required check runs on its own pull request. | A lane adds its own tests to the set; only the release lane changes what is required. |
| C15 | **The speed budget** | The measured seconds from an owner's message to the first changed pixel, and from a world event to the agent's turn, and how much an agent reads before it can act. | Intent to screen | The yardstick of [#6545](https://github.com/soulsimulation/souls/issues/6545) and the read check of [#6547](https://github.com/soulsimulation/souls/issues/6547). | A lane that adds a step on that path states its cost against the budget. |
| C16 | **Operations** | How worlds are installed, watched, slept and woken, backed up and restored, and the runbook that says so. | Server | `v2/tools/ops/runbook-check.mjs`; the restore drill ([#6533](https://github.com/soulsimulation/souls/issues/6533)). | A new machine or world is a row and a command, never a hand edit on the machine. |

### Files that define each contract

One row per contract. A path is in this repository unless it starts with `soul:`, the client's repository. A path ending in `/` covers everything below it. [#6600](https://github.com/soulsimulation/souls/issues/6600)'s check reads this table: keep one backticked path per entry.

| Contract | Owner lane | Files |
|---|---|---|
| C1 | client | `soul: src/cli/`, `soul: skill/`, `soul: src/help/`, `soul: docs/commands.md`, `v2/docs/agent-skill.md`, `docs/site/for-agents.md`, `docs/site/run-a-soul.md` |
| C2 | client | `soul: src/home/`, `soul: src/upgrade/`, `v2/docs/home-layout.md` |
| C3 | engine | `v2/docs/intents.md`, `v2/crates/replica/src/intents.rs`, `v2/crates/replica/src/refusals.rs`, `v2/crates/replica/src/intent_decode.rs`, `v2/crates/replica/fixtures/intents/`, `v2/crates/gatewayd/src/receipts.rs` |
| C4 | engine | `v2/docs/effects.md`, `v2/docs/views.md`, `v2/docs/viewer-cache.md`, `v2/crates/replica/src/effects.rs`, `v2/crates/replica/src/views.rs`, `v2/crates/replica/src/stream/`, `v2/crates/replica/fixtures/effects/`, `v2/crates/replica/fixtures/views/`, `v2/tools/origin/origin.mjs`, `v2/tools/origin/cache.mjs` |
| C5 | search | `v2/docs/world-model.md`, `v2/docs/ids.md`, `v2/crates/replica/src/kinds/`, `v2/crates/replica/src/world_model.rs`, `v2/crates/replica/fixtures/world-model/`, `v2/crates/replica/fixtures/kinds/`, `content/kinds/` |
| C6 | engine | `v2/docs/bodies.md`, `v2/docs/pose.md`, `v2/crates/replica/src/bodies.rs`, `v2/crates/replica/src/pose.rs`, `v2/crates/replica/src/moves.rs`, `v2/crates/skills/src/` |
| C7 | activities | `docs/soul-actions/entry-format.md`, `tools/entry/format.mjs`, `tools/entry/check.mjs`, `packages/form-rules/`, `v2/crates/replica/src/activity.rs`, `v2/crates/replica/src/group/`, `v2/crates/replica/fixtures/activities/` |
| C8 | god | `soul: docs/creator-verbs.md`, `soul: src/creator/`, `v2/crates/replica/src/edit/`, `v2/crates/gatewayd/src/creator.rs`, `v2/crates/gatewayd/src/bulk.rs`, `v2/crates/gatewayd/src/uploads.rs` |
| C9 | search | `soul: src/find/`, `v2/crates/replica/src/query.rs`, `v2/crates/replica/src/select/`, `v2/crates/replica/src/index/` |
| C10 | page | `apps/web/src/v2-engine/`, `docs/architecture/camera-and-page.md` |
| C11 | server | `v2/crates/directoryd/`, `v2/crates/gatewayd/src/token.rs`, `v2/tools/origin/owner-auth.mjs` |
| C12 | release | `v2/tools/origin/world-routes.mjs`, `v2/tools/origin/site.mjs`, `v2/tools/ops/proxy/`, `tools/world-launcher/launcher.mjs` |
| C13 | release | `v2/client/release.json`, `.github/workflows/release-v2.yml`, `docs/release.md`, `v2/docs/release.md`, `soul: kit.pin.json` |
| C14 | release | `v2/tools/ci.sh`, `.github/workflows/ci.yml`, `.github/workflows/contracts.yml`, `.github/scripts/ci-scope.mjs`, `docs/testing.md`, `tools/proof/`, `tools/contracts/` |
| C15 | speed | `tools/speed/` |
| C16 | server | `v2/docs/runbook/`, `v2/tools/ops/install.sh`, `v2/tools/ops/runbook-check.mjs`, `v2/crates/supervisor/` |

### Who relies on which

| Contract | Lanes that read it without changing it |
|---|---|
| C1 Soul commands | First run, God capability, Group activities as data, World model and search, Rack bay demo |
| C2 The Souls home | First run, God capability, Release, front door and checks |
| C3 Intents and receipts | Client package, Group activities as data, Rack bay demo, God capability, Server, Release, front door and checks |
| C4 History and the public stream | Broadcast and the page, World model and search, Server, Release, front door and checks |
| C5 Kinds and the world model | Engine, Group activities as data, God capability, Rack bay demo, Broadcast and the page |
| C6 Bodies and the skill interface | Group activities as data, Rack bay demo, Broadcast and the page |
| C7 Activities as data | Engine, Rack bay demo, World model and search, Client package |
| C8 Creator edits | World model and search, Rack bay demo, First run, Release, front door and checks |
| C9 World search | Client package, God capability, First run |
| C10 Page feed and camera | Group activities as data, Rack bay demo, Intent to screen, Release, front door and checks |
| C11 Identity, pairing and seats | First run, Client package, God capability, Broadcast and the page |
| C12 World routes and the front door | Server, Broadcast and the page, First run, Client package |
| C13 Versions, releases and the client pin | Client package, First run, Server, God capability |
| C14 Checks, proof and publication | every lane |
| C15 The speed budget | Broadcast and the page, Engine, Server, Client package |
| C16 Operations | Release, front door and checks |

The rack bay lane owns no contract: it puts the others together, so its demo is the test that they compose.

## Surfaces from before the plan

The sections below predate the plan of 6 Dec 2026. The old server's surfaces (`apps/server`, `packages/engine-mars`, `mars/`) go with it ([#2839](https://github.com/soulsimulation/souls/issues/2839)); the launcher's (`local-worlds/1`, `my-souls/1`) stay, under C12.
Their types and structural schemas are in `packages/protocol/src`; producer-side checks are in
`apps/server/src/contracts.test.ts`.

### Versioned surfaces

| Contract | Where | Notes |
|---|---|---|
| WebSocket `PROTO = 1` | `packages/protocol/src/index.ts`, `apps/server/src/hub.ts` | `welcome` carries a process `epoch`; a new epoch invalidates batch-sequence resume |
| `eden-edge/1`, additive `eden-edge/1.1` | `apps/server/src/edge/contract.ts` | The Soul API. New fields are additive; boot responses declare `apiContract: 'eden-edge/1.1'` |
| `account-soul-approval/1` | `apps/server/src/accounts/` | Agent approval start/poll/cancel, advertised in `/v1/config` |
| `travel/1` | `apps/server/src/travel/travel.ts` | Passport and travel routes between worlds of one site |
| `local-worlds/1` | `tools/world-launcher/launcher.mjs` | The launcher's world list (`__sim/worlds.json`) |
| `my-souls/1` | `tools/world-launcher/my-souls.mjs` | The signed-in account's Souls across the launcher's worlds (`__sim/my-souls.json`, the homepage's My Souls) |
| `moderation/1` | `apps/server/src/moderation/routes.ts` | Hidden-content list read by viewers |
| `mars-take/4` | `mars/viewer/engine/take/` | Recorded pose takes; decoders also accept older /1–/3 shapes |
| `sim-mars-snapshot/1` | `packages/engine-mars/src/engine.ts` | Adapter snapshot format |

### Identity and routes

- Every HTTP, WebSocket, MCP and skill path is relative to the selected world's base (`/worlds/w/<slug>` or `/w/<key>`).
  A token belongs to one world; it is never valid in another.
- Soul ids (`s_…`) and body entity ids (`h_…`) are different. Owner routes use the Soul id; public world summaries use
  the entity id; public WebSocket Soul entries carry both.
- A Soul token binds one live Soul in one world. Revocation, retirement and handoff invalidate it. A god token binds one
  world; handoff revokes all of them.

### Recorded presentation

- `takes` messages are `{t: 'takes', serverTick, chunks: [{fromTick, toTick, take}]}`. `/v1/take?after=<tick>` gives
  the hot equivalent; `/v1/takes?from=&to=&limit=` gives stored chunks (limit 1–120) and a nullable `next` cursor.
  Stored reads may have gaps; a gap is never a reason to call a model or regenerate motion.
- `fromTick`, `toTick`, `serverTick` and `take.startTick` are absolute world ticks; `take.ticks` is a duration; pose
  samples, changes and events inside a take are relative to `startTick`.
- Units: metres, Y up, x–z ground, yaw 0 faces +X. Pose tracks store integer millimetres and milliradians
  (`[relativeTick, x, y, z, yaw]`; seven components add pitch and roll). Speed is cm/s. `null` in a change means a
  clear. Discrete fields hold their last value.
- A label is not authority: depiction never invents a gesture, contact, speech, consent or completion.
- `Engine.renderScene()` returns the `RenderScene` envelope validated by `scenePublicationSchema` (bounds, arrays,
  optional clock and ground). New takes may name a `renderSceneRef`, resolved at `/v1/scenes/:hash` (content-addressed,
  scoped to the world; unknown or foreign references are a uniform 404).
- Structural decoders (`recordedTakeSchema`, `recordedTakeChunkSchema`, `recordedTakeStreamSchema`,
  `recordedTakeHistorySchema`, `scenePublicationSchema`) validate shape and chunk origins. They do not verify hashes,
  physics, references or privacy. Unknown take schemas fail explicitly.

### Steering results

`steerReceiptSchema` and `SteerReceipt` (`packages/protocol/src/owner-views.ts`) describe the result of the older
mandate steering route: an accepted rule with `text, tick, seq, via, minted`, or a rejection with a reason. A rule being
accepted is not the same as its being carried out. `ownerSoulDashboardSchema` validates the owner dashboard's core
fields and preserves additive ones. On edge worlds, an action's lifecycle is its receipt (accepted → started →
completed / failed / replaced), read from `/v1/edge/receipts/:id` or the event stream. `started` (`startedTick`) means
the body program began executing, not that the body visibly moved: a walk from idle can read `started` for about ten
ticks before the first step. `firstMotionTick` is the first tick at or after it at which the body's engine activity changed
or its root moved more than 5 cm; it is absent until then, and on receipts with no body program. An act still
`waiting` or `started` when the world restarts ends `failed` with `receipt.lost-on-restart` before the world serves its
first request, and its body program is stopped (#2051; a share of a running shared carry is left to its crew's reconcile); an act whose bound effect had already landed (a hand-contact effect, a harvest pick, #2085) ends `completed`; a receipt that had already ended keeps its phase. An act handed to the world before its row is written answers HTTP
202 with phase `pending` ([souls.md](souls.md#the-edge-api)); `pending` is never stored.

### Privacy

Public surfaces (`/v1/world`, `/v1/kernel`, `/v1/log`, takes, scenes, public Soul records) carry physical and public
state only. Owner words, private rules, journals, prompts, provider credentials and recovery details never cross them;
the server produces the permitted projection before serialization (structural validation is not redaction). Prompt
lookups (`/v1/prompt/:hash`) require the current owner of a Soul in that call or an admin, and answer the same 404 for
missing, pruned and foreign references.

### Changing a contract

Add fields; do not change the meaning of existing ones. A behaviour change to the engine or a world's rules ships as a
new logged policy or rules fact adopted from a tick onward, so earlier history replays unchanged. Once a world has
adopted such a fact, rolling back requires a reader that understands it.
