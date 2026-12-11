# The local worlds' proxy

What is left of the old engine's local edge worlds: the old world servers (`world-server.mjs`, `edge-server.mjs`,
`local-eden-expanded.mjs`) and the proofs that booted them went with #7806. Local worlds start on the new engine:
`v2/tools/dev/run.sh`, or `tools/playtest/arena/new-engine/world.mjs` from a tool.

## `proxy.mjs`

The loopback routing proxy the launcher and the client-eval day soak use. It routes HTTP, SSE streams, WebSocket
upgrades and query strings to the selected world. `/__sim/worlds.json` returns `local-worlds/1` metadata. Unknown world
prefixes get a 404 `world.not-served`, never another world's API. `proxy-artifact-ops.mjs` checks a proxy artifact's
start and rollback plans.

## Other scripts

| Script | Does |
| --- | --- |
| `verify-eden-data.py` | checks an Eden activity-spots file against its district solids |
| `public-cli-acceptance.mjs` | two synthetic owners make ordinary requests through the published CLI; exits non-zero on any required refusal, failure or time limit |

```sh
python3 tools/core/multiworld/verify-eden-data.py <activity-spots.v1.json> <eden-district-solids.v1.json>
node tools/core/multiworld/public-cli-acceptance.mjs <checkout>/tools/edge-skill/eden-agent.mjs http://127.0.0.1:<port> <proof-dir>
node --test tools/core/multiworld/*.test.mjs
```

Run the acceptance script only against a private server configured for scripted execution. It keeps credential files
inside its own proof folders; never print or commit them.
