# The Soul client

The client an owner's agent runs to control a Soul (`eden.mjs`, its skill and its library) is released from its own
repository, [soulsimulation/soul](https://github.com/soulsimulation/soul), as `soul-client-<x.y.z>.tar` with a
`release.json` (docs/design/soul-repository.md). Released start pages link here: the client's source is there, at
the release's tag.

What stays here:

- **`release.json`, the pin.** The one release every world of this repository serves, by version and by the
  SHA-256 and length of its file, with its kit (`{version, protocol}`), the oldest client a world accepts
  (`minVersion`) and earlier releases the compatibility tests keep (`supported`). A pull request that changes only
  this file runs one CI job, the pick-up check.
- **`pin.mjs`, the pick-up.** `node v2/client/pin.mjs check` fetches each named release by hash (`gh`, signed in or
  `GH_TOKEN`, while that repository is internal), checks its kit's protocol against this repository's worlds and
  every file of it; `served --out <dir>` writes the served set a Souls release bundles (`release.sh bundle`);
  `pin <x.y.z>` writes the pin for a release. `SOUL_RELEASE_FROM=<file or address>` takes the pinned file from a
  local build of soul's release workflow; its hash must still be the pin's.
- **`served/serve.mjs` and `served/switch.mjs`**: how a world answers the served set, and how a machine switches to
  a release by version and hash with no Souls release (K43).
- **`test/compat/`**: the world keeps answering released clients: the two 2.36 bundles, and the pinned release
  with each supported one (`test/compat/pinned/`), fetched by hash.

**Client work goes to soul** (owner, 5 Dec; #6216). The client's source still here (`src/`, `skill/`, `skills/`,
`served/build.mjs`) is the tree soul was carried from and is no longer changed here: CI's `client-moved` job fails a
pull request that changes anything under `v2/client/` but `release.json` and this README, and names soul. A
world-side fix to the files above that the coordinator allows carries the label `client:souls-ok`. What worlds
serve is the pinned release, not a build of this tree. Releases start at `soul` 0.1.0, on the `soul` line: a home on
it never takes a client built from this tree (0.15x).

To serve a new release: tag it in soul, then `node v2/client/pin.mjs pin <x.y.z>` and `node v2/client/pin.mjs check`
here, and open a pull request with the new `release.json`. Production serves it with the next Souls release, or at
once by K43's switch.
