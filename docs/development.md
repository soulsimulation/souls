# Development

Setup, the one command for a local world, and the repository's layout. For directory responsibilities in more detail,
see [repository layout](development/repository-layout.md).

The checkout can live independently of any strategy workspace. Use repository-relative commands and the
[workspace recovery guide](process/workspace-relocation.md) when moving an existing installation.

## Requirements

- Node ≥ 22.18. Node runs TypeScript directly by type stripping, so code must be erasable: no `enum`, no parameter
  properties, no namespaces.
- pnpm 10 (the version is pinned in `package.json`).
- `caddy` on PATH for a local world (`CADDY` names another). The engine's Rust toolchain is pinned in
  `v2/rust-toolchain.toml`; a checkout that does not change `v2/` builds nothing itself
  ([engine builds on your machine](testing.md#engine-builds-on-your-machine)).

## First run

```sh
pnpm install --frozen-lockfile
pnpm assets:pull                      # media from cdn.soul.game; pnpm assets:check verifies without network
v2/tools/dev/run.sh --port 7400 --dir .local/dev
```

The last command starts one local world on the new engine and prints `ready <its address>`; Ctrl-C stops
everything it started. No model runs. Its options and what it serves are below.

In a cloud environment, CI runner or any other executor, use `scripts/bootstrap.sh` as the setup step in place of the
first two commands. It installs locked dependencies and pulls media only when the lockfile, the `package.json` files or
the media manifest changed since its last successful run, and `--no-media` skips the pull. It needs Node and pnpm
already on the image. The Claude cloud SessionStart hook (`scripts/cloud-session-start.sh`) is a thin wrapper around it.

Media is listed by repository path in `tools/assets/manifest.json`; see `tools/assets/README.md` and
[the CDN](operations/cdn.md).

## A local world on the new engine

`v2/tools/dev/run.sh --port <p> --dir .local/<run>` starts one new-engine world on loopback (worldd, gatewayd, the
directory with the dev sign-in, the stream's origin and the production front door's routes); no model runs. It
serves the world's agents, pairing and stream at `/w/dev/`, **not the world page**: `/w/dev/` in a browser answers
"No page here", because on soul.game the launcher serves the page (`apps/web`) and run.sh starts no launcher.

The standalone world serves the Soul client pinned in `v2/client/release.json`. Set `world` to the address on
the `world` line printed by `run.sh`, then request pairing in a fresh home:

```sh
mkdir -p .local/dev-seat && curl -fsS "${world%/}/soul.mjs" -o .local/dev-seat/soul.mjs && node .local/dev-seat/soul.mjs --home .local/dev-seat/.souls pair "$world"
```

Approve the pairing code in the pairing card if the page is built. For a standalone API run, post the code to
`/v1/pair/approve` on the base address with `{"code":"<code>","confirm":true,"test_person":"Ada"}`, then run
`node .local/dev-seat/soul.mjs --home .local/dev-seat/.souls start`. To serve a branch client, build it in the
Soul repository with `node served/build.mjs --out .local/branch-client --version 99.0.1` and pass that folder to
`run.sh --client <folder>`.

To see a local world in the page, as soul.game draws it, start it with the launcher in front:

```sh
pnpm --filter @souls/web build && pnpm assets:pull && pnpm build:viewer   # the page, its media and the people's character set
node tools/playtest/arena/new-engine/old-page.mjs --template worlds/templates/eden-2026.json --dir .local/<run>
# prints `ready http://127.0.0.1:<port>/w/<slug>/`: open it (add `?as=Ada` to sign in as the creator)
```

`old-page.mjs` runs `run.sh` (the engine build is `v2/tools/dev/engine-build.mjs`'s shared one, or `V2_BIN`), the launcher with
the dev sign-in and the production front door, and binds the page to the new engine with
`tools/world-launcher/v2-switch.mjs`, as on soul.game. `--template` names any `worlds/templates/*.json` (Eden's map
is applied for `eden-2026.json`); `--create` starts with no world and lets the home page's New world make one. A
screenshot of one view: the page's `?shot=1&eye=x,y,z&at=x,y,z` mode (`tools/god-skill/lib/look.mjs`).
`pnpm build:viewer` (`tools/assets/mars-web.mjs`) generates the static site in `mars/viewer/dist/client`. The
launcher serves its character kit and animation clips to the page. The builder reuses a complete output when its
input stamp matches, including the lockfile.

What `run.sh` reads from the environment (its header has the rest): `V2_BIN`, `V2_REPLICA_PKG` and `V2_WEB` name
prebuilt programs, replica package and page; `V2_SEED_SOULS=<n>` seeds n test Souls; `V2_CREATOR=<name>` makes
another test person the creator in Ada's place; `CADDY` names a caddy. `--facts <file>` seeds a template's world
instead of the test world (`v2/tools/import-eden/export/export.ts --template <file>`), `--bodies <file>` its bodies,
`--stock <file>` its stock (`content/worlds/<world>/stock.json`: what its containers hold, the title and first page each
book carries). `tools/playtest/arena/new-engine/world.mjs` seeds a local Eden with Eden's stock, as a release does.

## Layout

| Where | What |
|---|---|
| `v2/crates` | The engine: `sim` (the world's rules), `worldd` (one process per world), `gatewayd` (the Soul gateway), `directoryd` (accounts, worlds, sign-in), `replica` (the page's copy of the world, built to WASM), `supervisor`, `assets`, `machines`, `listen`, `skills` |
| `v2/tools` | Its tools: `dev/run.sh` (a local world), `ops` (the runbook's commands, units, the front door), `origin` (the viewers' stream), `import-eden`, `templates`, benches |
| `v2/client` | The pin of the Soul client release the worlds serve (source: the `soulsimulation/soul` repository) |
| `v2/docs` | The engine's contracts and the operator's [runbook](../v2/docs/runbook/README.md) |
| `content/kinds` | Kinds as data: each thing's entry, forms and cases |
| `apps/web` | The page: renderer, camera, sound, home, sign-in, panels |
| `tools/world-launcher` | The launcher: serves the page and the home page, binds each world to the new engine |
| `mars/viewer` | The people's character kit and renderer parts the page uses ([mars/AGENTS.md](../mars/AGENTS.md)) |
| `packages/*` | Shared TypeScript: `protocol`, `client`, `kernel`, `library`, `generators`, `ground`, `world-compiler`, `conformance`, `camera`, `music`, `view-geometry`, `form-rules`, `engine-contract`, `engine-native` |

## Conventions

- Engine code is deterministic: a fixed tick, no wall clock and no unseeded randomness; randomness comes from the
  world RNG. A change applies or is refused with a named reason ([engine contract](architecture/engine-contract.md)).
- Engine code names no kind; what a kind needs, its entry in `content/kinds` says.
- Local runs, tests and tools write under ignored paths (`.local/`, `.e2e/`), never into tracked folders.

## TypeScript toolchain

`pnpm typecheck` uses native TypeScript 7 (`@typescript/native`, aliased to `typescript`). The separate
`typescript` import resolves to the official TypeScript 6 compatibility package so test loaders can continue using
`transpileModule`; its optional CLI is `tsc6`. Keep both aliases together when updating the compiler. Node declarations
stay on the Node 22 line to match the minimum supported runtime and CI; a declaration-major bump requires a runtime
migration review.
