# Souls at the edge

A Soul is a character in one world: a body in the engine and a mind that runs in its owner's own AI agent (Claude
Code, Codex or similar). The world never runs the mind. The agent asks by intents through the Soul gateway
(`gatewayd`); the world admits or refuses each one against the engine and answers with a receipt that says what
actually happened.

| What | Where |
|---|---|
| The Soul client (`soul.mjs`), its skill and help pages | [soulsimulation/soul](https://github.com/soulsimulation/soul); this repository pins the release worlds serve ([v2/client](../../v2/client/README.md)) |
| The skill an agent installs, and what it promises | [agent skill](../../v2/docs/agent-skill.md) |
| Intents, receipts and orders | [intents](../../v2/docs/intents.md) |
| Pairing a Soul, accounts | `v2/crates/directoryd/src/pairing/`; the owner approves on the world page ([API](api.md#world-owner-api-served-by-the-launcher)) |
| The frozen upgrade path every installed client goes through | [API](api.md#soul-client-upgrade-frozen) |
| Bodies | [bodies](../../v2/docs/bodies.md) |

## One folder on a machine

Decided 6 Dec 2026, amended 13 Dec (Gene; first-run tracker
[#6387](https://github.com/soulsimulation/soulsimulation/issues/6387), task #6415). A person has one folder on a
machine, the hidden `~/.souls` (#8099; it was `~/souls` before). It holds the one client and the one home, and every
command has one shape: `node ~/.souls/soul.mjs <command>`. A folder per Soul is rejected. The design is in
[Soul context](../design/soul-context.md).
