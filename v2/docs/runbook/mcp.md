# The MCP endpoint on the new engine

An app that takes only a URL (an MCP host, or a connector app) runs a Soul through `<origin>/w/<slug>/mcp`. The
service behind it is the client's `src/mcp/server.mjs` (Engine v2 R21, #3334), in production the pinned client
release's (`v2/client/release.json`, #7361). Its tools, `eden_status`,
`eden_look`, `eden_find`, `eden_act`, `eden_wait` and `eden_stop`, and since K31 (#6082) `eden_messages`
(`pending`), `eden_reply` (`ack`) and `eden_news` (`news`), are R7's daemon requests and the home's news one to one.
Each answers with exactly what the command `souls.mjs` prints for the same request; a second part of every answer
but `eden_stop`'s says what waits for the Soul (`{"waiting": {"messages": n}}`). The public page is
[v2/docs/site/mcp.md](../site/mcp.md), generated from the tool table in `v2/client/src/mcp/tools.mjs`.

It is also the limited mode for plain chat apps (recipe G of [the automation contract](../automation-contract.md)):
a chat app given only the address signs in by OAuth (`v2/client/src/mcp/oauth.mjs`), and the owner approves the Soul
once on the directory's pairing page. Nothing runs between the owner's turns. One screen (#7891): the sign-in's GET
asks the directory at once and sends the browser to `/pair?code=…&return=…` with a cookie naming the code
(`__Host-souls-pair-<code>`); on that browser `/pair` shows the world, the Soul's name (or one of the owner's Souls
there) and one button, and goes back to the sign-in, which hands the app its code. So the connector and `/pair` must
share one origin, as on soul.game; anywhere else (another browser, device or origin) `/pair` shows the code to match.

## Running it

```
node v2/client/src/mcp/server.mjs --listen <host:port> --worlds worlds.json --root <private folder> \
  --pkg <replica wasm-bindgen pkg> --origin https://soul.game --version <build> --max-mb 2048
```

- `worlds.json` maps each world's slug to its gateway: `{ "eden-2026": "ws://<gateway>/v2/ws" }`. Where the
  world's directory (pairing, for the chat sign-in) or its site (news) is not `--origin`, give them:
  `{ "eden-2026": { "gateway": "ws://…", "directory": "https://…", "site": "https://…" } }`.
- `--root` is a folder only this service's user can read (it is made with mode 0700). Each open session has a
  folder there. The chat sign-in keeps its key there (`oauth.key`, 0600) and its connectors (`connectors.json`, 0600):
  each approved chat app's Soul token, sealed with that key, which never leaves the service. A restart keeps both.
- `--origin` is required in production: without it the service takes its public origin from the request's `Host`
  header, and the sign-in's metadata, its `resource` check and the token binding would follow whatever a client sent.
- `--trust-proxy <addr,addr>` names a front door that is not on loopback; its `X-Forwarded-For` is then believed. An
  IPv4 address given here also matches the same proxy reported IPv4-mapped (`::ffff:…`); an IPv6 one matches that
  address alone, not its /64.
- It prints `mcp: listening <host:port>` once ready. SIGTERM closes every session and exits.

## What the front door routes here

Route `/w/<slug>/mcp` and `/w/<slug>/mcp/<token>` (POST) and `/.well-known/mcp/server.json` (GET) to the service,
unchanged. The owner's checklist (O19) lists these routes. For chat apps (K31), also route, unchanged:

- `/.well-known/oauth-protected-resource/w/<slug>/mcp`, `/.well-known/oauth-authorization-server/w/<slug>` and
  `/.well-known/openid-configuration/w/<slug>` (GET), and the same two server documents under `/w/<slug>/.well-known/`;
- `/w/<slug>/oauth/register`, `/w/<slug>/oauth/token` and `/w/<slug>/oauth/revoke` (POST),
  `/w/<slug>/oauth/authorize` (GET and POST).

**The front door replaces `X-Forwarded-For` with the client's address** on these routes, never appends to it (as
`soul-game.caddy` does: `header_up X-Forwarded-For {client_ip}`), so a client cannot name its own source. The service
believes that header only from loopback or from an address given to `--trust-proxy <addr,addr>`; from anyone else it
counts the connection's own address. A source is an IPv4 address, or an IPv6 address counted by its /64 (one network
could otherwise rotate through 2^64 addresses). The sign-in keeps at most five waiting sign-ins per source (a sixth
replaces that source's oldest) and 100,000 in all (past that, a source below its five is refused 429 and nothing is
let go), so one source cannot lock others out. App ids are not counted: they are free, and one vendor's users may
share one. **Rate-limit `/w/*/oauth/*` at the front door** as well, per client address, an IPv6 address by its /64:
about 30 requests a minute, bursts of 10, answered 429 past it. A person's sign-in takes about a dozen (metadata,
registration, the page, its refreshes every 5 s, the token). **Log `/w/*/oauth/*` without the query string**: the
authorization page's address carries the app's `state` and PKCE challenge, and the return carries the code.

The sign-in asks the directory for a Soul with `POST /v1/pair/request` and waits with `POST /v1/pair/poll`, as
`eden.mjs pair` does. The chat app never gets the Soul's token: it gets an access token for this endpoint alone (bound
to the world and the `/mcp` resource, an hour), and a refresh token, replaced at each use, which lapses after 30 days
unused. A refresh token presented again after it was replaced was copied: the connector is forgotten, for whoever
holds the newer one too, and the owner signs in again. A refresh names its app (`client_id`, as OAuth 2.1 asks of
public clients). Revoking either at `/oauth/revoke` forgets that connector and its sealed Soul token; the Soul, its
pairing and its other agents are untouched. When the world refuses the Soul token behind a connector (the owner
revoked it, or paired the Soul elsewhere), the call is 401 `error="invalid_token"` and the connector is forgotten, so
the app signs in again instead of renewing a key that can do nothing. An agent that pairs keeps sending the Soul's own
token, as before. The sign-in logs only `app registered`, `sign-in asked`, `sign-in approved`,
`sign-in refused: <name>`, `connector made`, `token refreshed`, `connector refresh reused`, `connector soul refused`
and `connector revoked`.

### Production (#6198)

Each Engine v2 release puts the service in production (`v2/tools/ops/release/release.sh` `move`, its very last step,
after the mailbox check: `mcp_move`): `mcp.tar` (`install.sh mcp`: the pinned client release, from the bundle's
served set unpacked as it unpacks for a person (#7361), the daemon's library and the release's version) goes to `/usr/local/lib/souls/mcp`, its unit `souls-mcp.service`
(`v2/tools/ops/units/`) is installed, it is restarted, and it must answer its card
(`GET 127.0.0.1:7360/.well-known/mcp/server.json`, 200) within 30 s; then it is enabled at boot.

**When it does not answer, the release goes on.** The move prints `warn: release.mcp-unhealthy: …` and exits 0: the
worlds, the page, the other services and the steps after the move (placement, news, tag, changelog) are not held. A
connector that was healthy before (its unit enabled) is put back on its previous copy and unit and restarted; one
that never was (not enabled: a first install, or a retry after one) gets its previous files back and is **stopped**,
never restarted on a copy that never passed. Other endings: `warn: release.mcp-failed: … status <n>` (its move broke
off; read the lines above it) and `warn: release.mcp-not-enabled: …` (it answers, but will not start at boot: run
`systemctl enable souls-mcp.service`). **To retry**, fix the cause (`journalctl -u souls-mcp`), then run the same
release's move again (`release-v2.yml` move, or `release.sh move <sha>` on the machine as root): it moves only what has
not moved, so only the connector is tried again. The next release tries it too.

The unit runs as `souls` in `souls.slice`, `MemoryMax=2G` with `--max-mb 1536` below it, `KillMode=mixed` and
`OOMPolicy=continue` (a daemon killed for memory leaves the others serving), its private folder the state directory `/var/lib/souls-mcp` (0700). Before each start, `mcp-worlds.mjs` writes its
`worlds.json` from the placement's record (`/var/lib/souls/routes/worlds.json`): each world not archived, at its own
gatewayd, on loopback or at the listed address of the machine its route names ([the machines list](../machines.md#the-machines-list)). A world placed after the start is reached after the next start (each release restarts it).
`/etc/souls/mcp.env` may set `MCP_ORIGIN` (default `https://soul.game`) and `MCP_MAX_MB`.

The front door is `v2/tools/ops/proxy/soul-game-moved.caddy` (the local world's is `soul-game.caddy`): every path
listed above goes to `localhost:7360` with `X-Forwarded-For` replaced by `{client_ip}`; the file writes no access log,
so no path or query is logged. One command installs it, `sudo bash frontdoor-install.sh` (same folder): it checks the
connector on loopback and the CDN's `trusted_proxies` in Caddy's global options, fills the file's world lines from the
routes table, says `unchanged` when the live file is already that file, and otherwise installs it and checks, through
the front door, each world's `/v2/ws` and `/v2/kinds`, the card and a tokenless `/w/<world>/mcp` (401); it prints one
last line, OK, unchanged, or what failed. The old server no longer answers 410 for MCP: a path that reaches it anyway is 404
`mcp.not-here`, never a world's. Caddy has no rate limiter of its own, so `/w/*/oauth/*` is not rate-limited at the
front door; the service's own limits per source (above) stand. `eden_news` needs nothing more: soul.game serves
`GET /v1/feed`.

**The front door must not log these paths.** The path form carries the Soul's token, for connector apps that
cannot send a header. A proxy's access log of `/w/*/mcp/*` would hold the token. Turn the access log off for these
routes, or log them without the path. The service itself logs no path, no token, no world and no hash. It logs only
what happened: `session opened (n open)`, `session closed: idle|stopped|gone|token refused`, `refused: 413`,
`refused: sessions-full`, `refused: a token the world refused`.

## Sessions

- One session per token in each world, keyed by the hash of the world and the token. The first call opens it. It
  closes after 10 minutes with no call, or when the host calls `eden_stop`.
- A session is the Soul's resident daemon (R6), in a folder of its own under `--root`. The token is written to that
  folder's `credentials.json` (mode 0600) until the daemon has read it at start, then removed. After that it is
  held only in memory.
- A token the world refuses gets 401 and is refused for a minute without opening another session.
- Open sessions are capped by memory (`--max-mb`). Each counts as its daemon's resident size when it opened. Past the
  cap a new session is refused with 503 `sessions-full`, never queued. One daemon measured 71 MB resident with a
  copy of 102 records, and 96 MB with 1,102.
- `eden_act` keeps the answers to its last 64 JSON-RPC ids, so a host's retry of the same request gets the first
  answer and sends nothing.

## Checking it

```
cd v2 && cargo build -p gatewayd -p worldd -p directoryd --locked && node --test client/src/mcp/*.test.mjs
```

Each of the six first tools runs against a local world, and each answer is compared with the thin command's. The test
also checks 401, 405 and 413, that no token or path reaches any log, and that the card and the page match the table.
`chat.test.mjs` signs in as a chat app would (OAuth with PKCE against the real directory's pairing), then looks,
finds, acts, reads messages and news, and closes a message so that a local agent of the same Soul does not answer it
again.
After changing the table, run `node v2/client/src/mcp/tools.mjs --write` to regenerate the page.
