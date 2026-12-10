# The front door

The proxy's rules for `soul.game`. **Production runs one file, [`soul-game-moved.caddy`](soul-game-moved.caddy), and
one command installs it, [`frontdoor-install.sh`](frontdoor-install.sh).** The file names no world: its
`@@WORLD_LINES@@` line is filled at each install from the routes table (`/var/lib/souls/routes/worlds.json`, below),
one line per world that is not archived, each to the gateway the table names. What each rule does is in the file's
header; which public paths go where is [`front-paths.json`](front-paths.json), and
[`front-paths.test.mjs`](front-paths.test.mjs) holds every copy of those lists to it.

| File | Installed as | What it is |
|---|---|---|
| `soul-game-moved.caddy` | `/etc/caddy/sites/soul-game.caddy` | **production's `soul.game`**: no world named; its lines come from the routes table at install; files only from the live release, `/mars-assets` left to the blobs folder and the launcher ([operations](../../../../docs/operations.md#the-mars-web-files-mars-assets)) |
| `frontdoor-install.sh` | not installed | **the one command**: checks, renders, installs, checks through the front door, puts the file before back on a failure; `undo`; `render <out>` |
| `moved-install.sh` | not installed | its steps (`lines`, `render`, `install`, `undo`), run by `frontdoor-install.sh` |
| `front-paths.json`, `front-paths.test.mjs` | not installed | what goes where, and the test that holds both files, the launcher's `AGENT_PATH` and the origin's routes to it |
| `soul-game.caddy` | not installed on production | the local world's `soul.game`, which `v2/tools/dev/run.sh` and the cut-over rehearsal load |
| `souls-game.caddy` | `/etc/caddy/sites/souls-game.caddy`, by `frontdoor-install.sh` after `soul.game`'s file | `souls.game` redirects to `soul.game`, path and query kept (an older name, #4972); the install refuses while another file Caddy imports has a site for `souls.game`, naming it |
| `stream-soul-game.caddy` | `/etc/caddy/sites/stream-soul-game.caddy` | `stream.soul.game`, the live stream for the CDN: `/s/*` to the viewers' origin with CORS, nothing else ([cdn](../../../../docs/operations/cdn.md#the-stream-hostname), #4159) |
| `routes.mjs`, `souls-routes.service`, `.timer` | run each minute | the active map from the directory and the routes table: `/var/lib/souls-routes/slugs/<slug>` and `sitemap.xml` |
| `mcp-worlds.mjs` | run by the connector's unit | the chat-app connector's worlds from the routes table |
| `moved-standin.mjs`, `standin.mjs` | not installed | the local stand-ins that prove the production file and command, and the local world's file (below) |

`sim.eden.art` is an old domain the CDN redirects whole to `soul.game` (#4972); the machine never sees it, and
`tools/world-launcher/deploy/caddy/sim-eden-art.caddy` stays in the tree as history. `cdn-trust.snippet` stays in
Caddy's global options.

## Install (the owner, or a release's move, on the production host, as root)

From a copy of this folder (a checkout, or the live release):

```bash
sudo bash frontdoor-install.sh               # install; the last line is OK, unchanged, or what failed and whether anything changed
sudo bash frontdoor-install.sh undo          # put back the file the last install replaced, validated, reloaded
bash frontdoor-install.sh render <out>       # the file an install would write, at <out>; changes nothing
```

It stops with nothing changed unless it runs as root, the file renders (the routes table gives its lines; the first
original file, below, gives today's launcher's port and `trusted_proxies`, which never enter the repository), the chat-app connector
answers its card on loopback, and Caddy's global options trust the CDN (it prints the missing line if not). When the
rendered file is byte for byte the live one it says `unchanged` and does not reload. Otherwise `moved-install.sh
install` checks the directory's pairing card and, for each line, that the table names that gateway and the line's kind
matches the world's `canonical` and its gatewayd opens `/v2/ws`; keeps the live file; writes, validates and reloads. Then, through the front door: for every
world in the table `/w/<world>/v2/ws` opens and `/w/<world>/v2/kinds` is the new system's; the connector's card is
200 and a tokenless `POST /w/<world>/mcp` 401; `/v1/agent/feedback` and `/v1/agent/reports` are the directory's;
`/` and a world's page are the launcher's (`X-Souls-System: today`) and refuse framing. On any failure after the write
the file before is put back and Caddy reloaded. Only an install that passes every check makes the file it replaced the
undo point, `/etc/caddy/soul-game.caddy.before-last-install`; `undo` validates it before reloading, puts the live file
back if that fails, and refuses when there is nothing to undo.

A canonical world's line is `import moved-world <slug> <host:port>` (its bootstrap and agent paths move); any other's
`import moved-gateway <slug> <host:port>` (only its agent paths move). `bash moved-install.sh lines` prints them. A
world made since the last install has no line yet: its paths fall to today's launcher, which relays a world's agent
paths itself (#6553), until the next install gives it its line.

The first original from November, `/etc/caddy/soul-game.caddy.before-moved`, stays where it is; it is read only for the
launcher's port and `trusted_proxies`, and never put back.

## Prove it locally

Production's file and command (fake minds; `caddy` on the path; directoryd, gatewayd, worldd and testworld and
replica's package: `v2/target/debug` and `v2/target/wasm-load/pkg`, or `DIRECTORYD=...` and so on and
`SOULS_REPLICA_PKG=...`, for example from `node v2/tools/dev/engine-build.mjs`):

```sh
node v2/tools/ops/proxy/moved-standin.mjs
node --test v2/tools/ops/proxy/front-paths.test.mjs
```

The stand-in runs a scratch Caddy with a live-shaped file in front of real new-engine worlds, each with its own
gatewayd, the directory, the viewers' origin, the connector and a stand-in for today's launcher. It shows that
`moved-install.sh` refuses a line that sends one world to another's gateway or moves a bootstrap that is not canonical;
that after an install each world pairs through the front door and its join reaches its own gatewayd, while the old
paths stay on the launcher; and `frontdoor-install.sh` through each of its endings: not root, the connector down, no
CDN trust, a file whose check fails after the write (put back), OK, `unchanged` with no reload, a third world added to
the routes table and reached after the next install with no file edited, and `undo`.

Every point of `v2/tools/ops/front-check.mjs` against production's file, installed by `frontdoor-install.sh` (fake
minds; `caddy`, `curl` and `openssl` on the path; a built `apps/web` and the install's page folder; no Rust build):

```sh
BRAIN_MODE=fake node v2/tools/ops/proxy/standin.mjs --web <folder> --today-web apps/web/dist
```

It puts a real launcher behind a scratch Caddy that starts from the live-shaped file, with `souls-game.caddy` beside
it and stand-ins for the directory, a gatewayd and the connector. front-check fails before the install, passes every
point after `frontdoor-install.sh`; with the launcher stopped, a page gets "back in a moment" (503, `Retry-After`)
and an API path JSON naming `retry`, and the stream, gateway and pairing still answer; it fails again after
`frontdoor-install.sh undo`.

While what answers a path cannot (today's launcher stopped or restarting), the installed file sends a page request the
release's `tools/world-launcher/deploy/caddy/poster.html` as 503 with `Retry-After`, and anything else its status with
JSON naming `retry` (#6848). The install refuses, with nothing changed, when that page is missing.

## World gateway/bootstrap metadata (O19b)

The origin reads `SOULS_WORLD_ROUTES`, default `/var/lib/souls/routes/worlds.json`. This is trusted writable
placement metadata, owned and writable only by the placement/operator account. Published mode0644 permits both
the origin and the existing route-generator account to read it; the update lock is mode0700. It contains no session
or signing keys. Public requests cannot update it. Each entry in `schema: "souls/world-routes/1"`, `worlds` is:

```json
{"eden":{"gateway":"<native gateway HTTP loopback origin>","stream":"/s/<stream directory>/","history":"/s/<history directory>/","canonical":false}}
```

The file's `worlds` object supports any number of validated slugs. Gateway origins must be HTTP loopback origins,
with no credentials, path, query or fragment. Stream/history are public `/s/` paths; bootstrap never exposes native
addresses. Production's front door sends a world's agent paths straight to the gateway named here; the local world's goes
through the agents' relay (`v2/tools/origin/agents.mjs`, #4152), which forwards the original bearer and browser Origin,
never an identity header, and refuses a foreign Origin and public-address test bearers.

`/preview/w/eden/` loads the built viewer and fetches its own `v1/bootstrap`, with no manual query. Its creator panel
is `/preview/w/eden/src/panel/`. Canonical paths have the same shape without `/preview`. The built pairing card is
`/pair?code=…`, and its module comes from the built assets; pairing API calls stay with the directory. Account and
world-management pages remain under `/src/account/` and `/src/worlds/`.

`canonical` defaults to **false**. Preview bootstrap/relay is available for mapped worlds; canonical bootstrap/relay
also requires `canonical: true`. The slug generator additionally requires that the directory lists that world.
Thus installing preview routes must not activate Eden's canonical page. Do not add canonical slug files by hand.

Placement (W3b) and cutover (O19c) must both import `updateWorldRoute` from `route-config.mjs` and use this operation:

```js
await updateWorldRoute(file, world, { gateway, stream, history, canonical });
```

It obtains an exclusive per-file directory lock, reads the latest file, patches only the named world's supplied
fields, validates the complete result, fsyncs and atomically renames it. Concurrent updates preserve unrelated
worlds and fields. A busy/stale lock refuses by name after five seconds; never delete another live writer's lock.
The origin never writes. A newly public world's placement publishes `canonical: true`; Eden's preview publishes
`false`. A failed metadata validation leaves the prior file intact.

**Cutover handoff to O19c:** update only Eden's activation using this writer, then synchronously run the same
`routes.mjs` service to refresh canonical membership before confirming the switch. Its timer reads the same file,
so it must preserve the chosen activation. Undo patches Eden back to its prior activation and synchronously refreshes
the slug map, preserving worlds created meanwhile. Save the prior Eden entry/activation, not a whole-map snapshot
that could erase post-switch worlds. Remove preview exposure only after the release owner completes its required
walks. O19b does not perform or modify the cutover.
