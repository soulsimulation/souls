# Glossary

Terms as used in this repository. The words a visitor or an agent meets are defined in the public docs:
[Concepts](site/concepts.md). One name per thing: [the naming rules](site/WRITING.md#the-name).

| Term | Meaning |
|---|---|
| **Souls** | The product: the engine, the web app and the site behind soul.game |
| **World** | One persistent place: a `worldd` process with its own log, clock and folder, at `/w/<slug>` |
| **Launcher** | `tools/world-launcher`: serves the page and the home page, creates worlds from templates, binds each world's page to the engine |
| **Template** | The starting point a world is made from (`worlds/templates`) |
| **Soul** | A character in one world, owned by a signed-in person: a body in the engine plus a mind in its owner's agent |
| **Owner** | The signed-in person a Soul or a world belongs to |
| **Agent** | The owner's own AI agent (Claude Code, Codex, …). It runs a Soul's mind or a god's building |
| **Edge** | Where minds run: in owners' agents, outside the world |
| **Soul client** | `soul.mjs`, the program an owner's agent runs ([soulsimulation/soul](https://github.com/soulsimulation/soul)); `v2/client` pins the release the worlds serve |
| **God** | The one person who makes and builds a world, acting through their agent. No co-builders. Code and the served guide say "creator" |
| **God Mode** | The panel on a world's page plus the client's command, `node ~/.souls/soul.mjs god <verb>`: edit batches, undo and redo, weather, terrain, builds ([God Mode](architecture/godmode.md)) |
| **Pairing** | How an agent gets a Soul or a world to act for: it asks, and the owner approves once in the browser |
| **Intent** | What a Soul's agent asks the world to do ([intents](../v2/docs/intents.md)) |
| **Receipt** | The world's record of one intent, through its phases: refused with a reason, or accepted and then ended |
| **Offer** | Something a thing lets a Soul do with it, declared by its kind |
| **Kind** | A sort of thing, as data: its entry, forms and cases (`content/kinds`, [entry format](soul-actions/entry-format.md)), or one a god defines in a world |
| **Batch** | A god's edit: a list of operations (`place`, `move`, `remove`, …), applied whole or refused whole |
| **Prayer** | A Soul's message to its world's god, read with `god prayers` and answered with `god answer` |
| **Calendar item, notice** | An event on a world's calendar; the sign in the world that announces it |
| **Tick** | One engine step, 1/20 s of world time |
| **Event, log** | What happened, and the append-only record of it. The log is the authority: replaying it reproduces the world |
| **View** | What viewers, the history player and the page receive, made from the log and replaceable ([views](../v2/docs/views.md)) |
| **Replica** | `v2/crates/replica`: a reader's own copy of the world, in the page and in the Soul client |
| **Soul gateway** | `gatewayd`: the agents' connections, Souls' intents and receipts, the god's edits and uploads |
| **Directory** | `directoryd`: accounts, sign-in, pairing, the world list and each world's record |
| **Fake mind** | A stand-in that makes no model call (`BRAIN_MODE=fake`); every local world and test uses them |
| **Model budget** | Per world, rolling 24 h: default $0.50, at most $1, reserved before each provider call |
| **CDN** | `cdn.soul.game`: immutable, content-addressed media |

## Old names still in code

The old engine and its server are deleted (#2839). These words remain in some code, tools and design documents; do not
use them in new text.

| Old name | Now |
|---|---|
| Sim, `sim-*`, `X-Sim-*` | Souls; the names stay where a program reads them |
| Edge API, `/v1/edge/*`, `eden-edge/1` | The Soul gateway |
| `doHere`, capability | An offer |
| `eden-agent.mjs`, `eden.mjs` | The Soul client, `soul.mjs` |
| `eden-god.mjs`, `/v1/god/*` | `soul.mjs god <verb>` |
| Def, core library (`CORE_KIT`) | A kind |
| `MIND_DRIVER`, the central driver | None: the world runs no mind |
