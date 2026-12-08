# Versioning and releases

Two repositories, one pin each way. This repository (souls) runs the worlds; `soulsimulation/soul` is the Soul client.
Each names the other's release by version and hash, and neither builds the other's code.

## The two pins

| Pin | Lives in | Names | Moved by |
|---|---|---|---|
| The client pin | `v2/client/release.json` here | a `soul` release: `{version, sha256, bytes, kit, minVersion, supported}` | a pull request here: `node v2/client/pin.mjs pin <x.y.z>` |
| The kit pin | soul's own pin file | a world kit, `kit-<protocol>.<n>`, published from here (`kit.yml`, or each Souls release) | a pull request in soul |

The kit carries what the client borrows from the world side (the replica library, the shared files); its first number
is the wire protocol, `PROTOCOL` in `v2/crates/replica/src/intents.rs`. A world serves a client only when the pinned
release's kit speaks the world's protocol (`pin.mjs` `checkProtocol`). The full design:
[the soul repository](../design/soul-repository.md).

## The window

The world owns the floor, in the client pin:

- `version` is the client the world recommends.
- `supported` is the one before it, each `{version, sha256, bytes}`.
- `minVersion` is the oldest client this Souls release accepts: that one's version.
- `hold: "<reason>"`, when present, says why the pin is held (a release on a pin behind soul goes on).

`pin.mjs pin <x.y.z>` moves all three at once: the release pinned before becomes `supported[0]` and `minVersion`.
Pinning the same version again changes nothing in the window.

Every release in the window is tested. The `pickup` job in `ci` (`.github/workflows/ci.yml`) runs on any change to the
pin or its tools: `pin.mjs check` fetches the pinned release and each `supported` one by hash, unpacks and checks
them file by file, and fails when one cannot be fetched or its bytes are not the pin's; then the compatibility tests
in `v2/client/test/compat/` run against each.

## Who moves what

- **A client release** is cut in soul: a GitHub release `v<x.y.z>` carrying `soul-client-<x.y.z>.tar` and its
  `release.json`.
- **A kit** is published here, by each Souls release or by `kit.yml` started on main.
- **The client pin and the window** move here, in a pull request that runs `pin.mjs pin`.
- **A Souls release** (`0.N`, patches `0.N.x`; 1.0 is kept for the first stable release) is named by the release
  owner. `release.sh bundle` lays the pinned client into the served set with a copy of the pin naming that release
  (`pin.mjs served --release <n>`); the tag `v<n>` and the GitHub Release follow ([release](../release.md)).

## Keeping the pins in step

`node v2/client/pin.mjs stale [--site <origin>]` answers three comparisons as JSON, each `equal`, `behind`, `ahead`
or `unknown`: the client pin against soul's newest release; what `<origin>/w/eden/v1/config` serves against the pin;
soul's kit pin against the newest kit here. A release's preflight (`release-v2.yml`) runs it on the release head's pin:
when soul has a newer release and the pin holds no `hold`, a real run stops with one line naming both versions and
`pin.mjs pin <x.y.z>`, and a dry run prints that line and goes on. The same release builds the kit for its commit
(`kit.yml`, called) and publishes it unless it is a dry run. Once a day `pin-watch.yml` runs the three against
soul.game; any difference opens or comments on the one issue titled "client and world are out of step", and it closes
that issue when all three are equal.

## How a home learns of it

Every world answers `GET /v1/config` (the front door, `tools/world-launcher/cutover.mjs`; the v2 origin,
`v2/client/served/serve.mjs`) with:

```json
{ "soulClient": { "version": "0.4.2", "sha256": "…", "minVersion": "0.4.0", "supported": [], "files": [] },
  "world": { "release": "0.158", "protocol": 2, "kit": "2.2" } }
```

`soulClient` is the served set's `soul-client.json` with the pin's `minVersion` and `supported` (as versions) laid
over it; `world` is the Souls release, its protocol and the pinned kit. A served set without the pin's copy (one a
machine's client switch laid alone) answers its `soul-client.json` as it is, with no `world`.

Holding to the window comes in two steps. First the client holds itself to what `/v1/config` says (soul, #6435).
Later, measured first, the gateway refuses an old client by itself (#6544).

## Changelog

1. Each pull request with something for users adds a fragment under `changes/` ([format](../../changes/README.md)), or
   carries `no-changelog`.
2. `tools/changelog/compile.mjs --version <v>` folds the fragments into a new section of `CHANGELOG.md` and the
   release notes, and deletes them.
3. The tag `v<version>` goes on the commit that shipped, and the GitHub Release takes those notes (`release-v2.yml`
   publish, or `publish.yml` for a release shipped another way).
