# HTTP API

Every world runs on the new engine (`v2/`). Its Soul API is the Soul gateway (`gatewayd`): what a Soul's agent asks
and what it is told are in [intents](../../v2/docs/intents.md) and [the agents' skill](../../v2/docs/agent-skill.md);
accounts, pairing and world records are the directory's (`directoryd`); the chat-app connector is in
[MCP](../../v2/docs/runbook/mcp.md); the viewers' stream is in [views](../../v2/docs/views.md). This page keeps the
parts that are not the engine's own: the frozen upgrade path every installed Soul client goes through, and the calls
the launcher serves.

The launcher adds `X-Robots-Tag: noindex, nofollow` to every response of an unlisted world and every `/__sim` answer,
and serves `/robots.txt` and `/sitemap.xml` (`tools/world-launcher/crawl.mjs`): public pages and listed worlds only.

## Soul client upgrade (frozen)

Every installed client upgrades through these parts, so they never change (#1938):

- `GET /v1/config` `soulClient`: `{contract, version, bytes, sha256, minVersion, skill?: {version, bytes, sha256}}`.
  Added beside them (#6398): `soulClient.supported` (the versions in the world's window) and `world: {release,
  protocol, kit}` ([versioning](../process/versioning.md#how-a-home-learns-of-it)).
- `GET /v1/config`, `GET /eden.mjs` and `GET /skill.md` under the world's address: plain 200, no redirect, no sign-in.
- `eden.mjs` states its version in one line, `const VERSION = "x.y.z";`.
- `skill.md` frontmatter keeps `name: souls`.
- An older copy in a folder of a home hands off to `.souls/bin/eden.mjs` with its arguments unchanged.
- A Soul's request (its token) under `/v1/edge` or `/v1/agent` whose `x-soul-client` is a bare version below the world's
  minimum (`soulClient.minVersion`) gets HTTP 426
  `{ok:false, code:"client.upgrade-required", message:"This Soul client is too old for this world. Run: node eden.mjs upgrade", min, have, run}`
  (#1937). No header counts as 2.32.0; a header that is not a bare version is never refused. The routes above are never
  refused, and nobody is while the minimum is above the client the world serves (the server logs a warning). The client
  fails that world's commands with `run`, except `upgrade`, `help`, `version` and `doctor`, as it does when a home's cached
  minimum for the world is above it and the world serves a bundle that meets it (with none, it warns and goes on);
  `serve` stops and `serve --status` names why.
- A Soul client's socket to a v2 world's gateway says its version on the request, `souls-client: soul/<x.y.z>`. One
  under the world's `minVersion` (the pin's copy the gateway reads, `GATEWAYD_CLIENT_PIN`) is refused by name in the
  gateway's first frame (field 3, `client.too-old`), then closed 1008 with the same reason (#6544). No header, a header
  that is not `soul/<x.y.z>`, or no pin file is never refused, so a page's view socket never is.
- Beside them, and not part of the frozen set: `soulClient` also names the `source` the client is built from (and the
  release's `commit`), and `GET /eden.mjs.sha256` gives the client's SHA-256 as `shasum -a 256 -c` checks it. The
  start page (`/instructions.md`) states the version, size, hash and source before the agent runs anything
  (the `soul` repository's release build; this repository serves the release `v2/client/release.json` pins).
- Also beside them (K37, #6088): the client's own name, `GET /soul.mjs` and `GET /soul.mjs.sha256`. `/soul.mjs` is the
  same bytes as `/eden.mjs`, which keeps answering for as long as any released client is supported; each check line
  names its own file. A home keeps `.souls/bin/eden.mjs`; a folder's copy under any name hands off to it as above.
- The retired `POST /v1/edge/resolve` (#1910), which only a client from before `find` calls, answers HTTP 410
  `{ok:false, code:"gone", message:"resolve was removed, and this Soul client still uses it. Run: node eden.mjs upgrade", run}`.

`tools/world-launcher/soul-upgrade-compat.test.mjs` upgrades the released 2.32.0 client to head through them, and shows it
printing the refusal. `v2/client/test/compat/upgrade-compat.test.mjs` (from v2/ alone) runs the released 2.36.2 client
against the new engine's answers: it prints the refusal, and a home it keeps comes across by `upgrade`, its Souls paired
again by their former ids and their memory untouched, and back by `upgrade --rollback` (R18, #2821). The directory
side of that pairing is directoryd's: `POST /v1/pair/request` takes `former` and `world` in place of `soul`, the owner's
approval pairs the Soul X11 brought over for that former id (`imported_souls_v1`), only for its owning account, and refuses
any other `unknown-soul`, and the poll answers `former` back. `v2/client/src/pair/former.test.mjs` runs R18's client
against the real directoryd.

## World owner API (served by the launcher)

These calls are served by the world launcher (`tools/world-launcher/handoff.mjs`, `worldops.mjs`), not by the world.
`<B>` is the launcher's base (empty in production at `https://soul.game` and locally; `/worlds` for a launcher started with `--base /worlds`). The owner authenticates
with their sign-in session or with a god token of that world. Every step is appended to `<data>/audit.jsonl`.

| Call | Body | Result |
|---|---|---|
| `POST <B>/__sim/worlds/<slug>/transfer` | `{to?: accountId}` | `{code, url, expiresAt}`: a one-use handoff link, valid 7 days; replaces any earlier offer |
| `POST <B>/__sim/worlds/<slug>/offers/cancel` | | `{cancelled}` |
| `POST <B>/__sim/worlds/<slug>/archive` | `{confirm: "<slug>", reason?}` | The world is stopped, moved to `<data>/archive/<id>/world` and removed from the list |
| `POST <B>/__sim/worlds/<slug>/unlisted` | `{unlisted}` | Hide or show the world on the list. A world made with New world on the new engine: its creator, signed in, and the launcher sets it in the directory (`POST /v1/worlds/settings`), which owns its row |
| `POST <B>/__sim/worlds/<slug>/thumbnail` | A JPEG as the raw body (`content-type: image/jpeg`): 16:9, 640–1920 px wide, at most 512 KB | `{thumbnail, thumbnailSource: "owner", sha, width, height, bytes, stripped}`; the world-list picture, set by the owner or a signed-in site owner (the audit row says `via: "site-admin"`). Metadata is stripped. Each refused image is written to the audit log with the sha of the bytes sent and, once validated, the stripped sha. Refusals carry a `fix`: 415 `thumbnail.type`, 413 `thumbnail.size`, 400 `thumbnail.dimensions` / `thumbnail.invalid`, 422 `thumbnail.moderation`, 451 `thumbnail.vetoed` (the site admin removed this image), 429 `thumbnail.rate` (6 changes per 10 minutes, `Retry-After`) |
| `DELETE <B>/__sim/worlds/<slug>/thumbnail` | | `{thumbnail, thumbnailSource}`: back to the template's default (or none) |
| `GET <B>/__sim/worlds/<slug>/offer?code=` | | Offer details, for the person holding the link |
| `POST <B>/__sim/worlds/<slug>/offer/accept` | `{code}` (signed in) | The receiver becomes the world's god; the world restarts and every earlier god token is revoked |

Each `url` opens the world page at `#worldoffer/<code>`; nothing changes until the receiver accepts. With `to`, only
that account can accept. In the web app these are under **Forsake world** in the god panel. Co-builder invitations
are refused with `403 cobuilders-off`: a world has one god.

On a world the new engine runs, Forsake world asks the world's directory, signed in as its world routes sign in
(`directoryd` `worlds/list/http.rs`): `POST /v1/worlds/handoff/offer {world}` → `{code, expires}` (one use, 7 days, a new
offer replaces the last; the link is the world page's `#worldoffer/<code>`), `/v1/worlds/handoff/cancel {world}`,
`/v1/worlds/handoff/accept {world, code}` (the signed-in recipient becomes the creator; asking again is safe), and
`POST /v1/worlds/archive {world, confirm}` → `{archived}` or 202 `{pending}`, or, when the last run of that archive was refused, `409 {refused, world}` naming the step that stopped it (`archive-stop-pending`, ...; every ask runs the same request again, and the next ask reads that run); while Souls of other people live in the world
(unretired and paired for it under any of its names, or brought over for it and not yet paired, held by another account;
the operator's test Souls do not count) archive is refused `409 archive-others-live-here` with their count
(`souls`), and the creator hands the world on or waits until they have left. A directory that could not finish one
refuses it before anything changes: archive with no archive initializer (`503 archive-unavailable`), acceptance with no
world-authority map (`503 world-authority-required`) or one that does not name the world (`409 world-unplaced`).

**Operator commands.** `node tools/world-launcher/op.mjs <command>` posts to `<B>/__sim/op/<command>`, accepted only
from loopback on the launcher's machine: `create-world`, `set-claimable` (`--claimable false` makes a godless world
unclaimable: claim, mint and pairing approval answer 403 `not-claimable`), `set-unlisted`, `archive-world`,
`list-archive`, `restore-world`, `audit`, `register-fork`, `remove-fork`, plus test-Soul helpers. Archiving never
deletes; the slug stays reserved, and a restore brings the world back at the same address with the same owner.

A new-engine world's page shows a Soul's pairing request on the page the owner already has open (first day, 25 Nov):
signed in, it asks the directory `POST /v1/pair/waiting` `{world}` every 2 s, with `world` the engine's name for it (the
inline config's `v2World`, else the page's slug; never the stream's folder, which on soul.game is the world's id). The directory answers `{waiting: [{code, device, label, soul, age, former}]}`: that
world's Soul requests still pending, asked in the last ten minutes from the same address as the page (the address is kept
in memory only, never stored). The card shows the code for the owner to match against the agent's before Approve; the
agent's own link (`/pair?code=…`) still works from anywhere. A request answered there leaves the waiting list; the open
card then reads `POST /v1/account/souls` again, and the one Soul of the person's on that world that was not theirs when
the card opened is the approved one: the card says it is arriving, closes when its body is in the picture and the camera
follows it, as after Approve on the card (#5764); with no new Soul (declined or run out there) the card closes. Decline on either card is `POST /v1/pair/decline` `{code}`:
the request is refused `declined`, and the agent's `start` ends with it at once (first day, 28 Nov). The navbar's "your Souls" on such a world is the
directory's `POST /v1/account/souls` for that world (its rows whose `world` is that name), a Soul with no body there yet
drawn as arriving. Such a page asks no old-world approvals (`/v1/account/approvals`), and asks the gateway's
`v2/creator-token` only for an account whose directory view token lists a creator grant.
