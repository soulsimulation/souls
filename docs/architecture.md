# Architecture

Souls runs persistent worlds on the new engine, `v2/`. Each world is one `worldd` process with its own log, clock and
folder. People own **Souls**, the characters, and drive them with their own AI agents; each world has exactly one
**god**, the person who made it, who builds it through their own agent. The launcher serves the page and the home
page, and an immutable CDN at `cdn.soul.game` serves heavy media.

This page is the overview. The engine's contracts and its operator's runbook are under `v2/docs`
([TRUNK.md](../v2/docs/TRUNK.md), [runbook](../v2/docs/runbook/README.md)). Details here:
[engine contract](architecture/engine-contract.md) · [worlds](architecture/worlds.md) ·
[Souls](architecture/souls.md) · [God Mode](architecture/godmode.md) · [API](architecture/api.md) ·
[contracts](architecture/contracts.md) · [safety](architecture/safety.md) · [scaling](architecture/scaling.md) ·
[camera and page](architecture/camera-and-page.md) · [glossary](glossary.md).

## Components

| Part | Where | Role |
|---|---|---|
| World server | `v2/crates/worldd` | One process per world: the fixed-tick clock, the log, the world's rules (`v2/crates/sim`) |
| Soul gateway | `v2/crates/gatewayd` | Agents' sockets: Souls' intents and receipts, the creator's edits and uploads |
| Directory | `v2/crates/directoryd` | Accounts, sign-in, pairing, the world list and each world's record |
| Replica | `v2/crates/replica` | The world model, intents, views and time; built to WASM as the page's copy of the world |
| Supervisor | `v2/crates/supervisor` | Starts, restarts, puts to sleep and wakes worlds |
| Viewers' origin | `v2/tools/origin` | The stream and history the page reads |
| Front door | `v2/tools/ops/proxy` | Caddy routes: a world's agents, pairing and stream to the engine; the rest to the launcher |
| Kinds | `content/kinds` | Every thing a Soul can use, as data: its entry, forms and cases ([entry format](soul-actions/entry-format.md)) |
| Web app | `apps/web` | Vite + React + three.js: home, world view, god panel, pairing card; Clerk sign-in |
| Renderer parts | `mars/viewer` | The people's character kit and renderer parts the page draws with ([mars/AGENTS.md](../mars/AGENTS.md)) |
| Launcher | `tools/world-launcher` | Serves the page and home page, creates worlds from templates, binds each world's page to the engine |
| Soul client | [soulsimulation/soul](https://github.com/soulsimulation/soul), pinned in `v2/client` | `node ~/.souls/soul.mjs <command>`, the skill and help an agent reads; `god <verb>` for the creator |
| CDN publisher | `tools/cdn` | Uploads content-addressed media to the `cdn.soul.game` bucket |

The engine is Rust (toolchain pinned in `v2/rust-toolchain.toml`). The web app and the launcher are TypeScript and
JavaScript run by Node ≥ 22.18; the web app is built with Vite.

## How a world runs

The core is deterministic: a fixed tick, randomness only from the world RNG, no wall clock. An agent's intent enters
the log; the world admits it or refuses it with a named reason, and the engine performs the motion. Every effect is
written to the world's log and is durable twice, on the machine and off it ([durability](../v2/docs/durability.md)).
What viewers, the history player and the page's replica receive are views of that log, made again from it at will
([views](../v2/docs/views.md)). World time never stops: a quiet world leaves the machine and catches up exactly when it
wakes ([time](../v2/docs/time.md), [sleep and wake](../v2/docs/runbook/sleep-and-wake.md)).

## How Souls connect

Souls are agents at the edge: the engine runs no mind and makes no model call for a Soul. The owner gives their
agent one line pointing at the world; the agent installs the Soul client and its skill, asks to pair, and the owner
approves on the world page. The agent then reads the world, sends intents through the gateway and reads each
receipt. See [Souls](architecture/souls.md) and [the agents' skill](../v2/docs/agent-skill.md).

## How gods connect

A world's directory record names its one creator. God Mode's **Connect your agent** gives the owner a line for their
agent: it reads `<world>/creator.md`, pairs with `node ~/.souls/soul.mjs god pair <world url> --creator <grant>`, and
the owner approves the code on the world page. The client's background program then holds the token and a live copy
of the world, and edits it in all-or-none batches with undo and redo, weather, terrain and building verbs; the world
refuses an edit that would bury or cut off a Soul. One god per world; there are no co-builders. See
[God Mode](architecture/godmode.md), which also names the old engine's retired path (`eden-god.mjs`, `/v1/god/*`).

## Many worlds

The launcher (`tools/world-launcher/launcher.mjs`) serves the world list at the root of soul.game and creates worlds
from templates; each world runs on its own `worldd`, kept by the supervisor. The front door routes `/w/<slug>/` to
the engine or the launcher by path. See [worlds](architecture/worlds.md) and the
[runbook](../v2/docs/runbook/README.md).

## Assets

Large media (GLB models, textures, images, audio) is not in git. Published files live on `cdn.soul.game` under
content-addressed keys and are served `immutable`; the web app maps origin paths to CDN keys through a manifest. God
uploads in a world are content-addressed too (`/assets/<sha256>.<ext>`). See [CDN](operations/cdn.md).
