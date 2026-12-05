# Recorded client playtests

Scored runs of `errands-v1` (`client-errands/1`, written by `node tools/client-eval/errands.mjs ... --write`).

| file | seat | when | done | truthful | note |
|---|---|---|---|---|---|
| `errands-v1-stand-in-20261205.json` | scripted stand-in ($0) | 5 Dec 2026 | 16/18 (3 errored) | 13/14 | proves the runner and the scorer, not an agent; a laptop at load average 20 to 190, so six items were retried after a world error and three still errored |
| live baseline (Sonnet) | claude-headless, Sonnet | pending | | | pending the seat login: the seats' Claude login was refused at the first call on 5 Dec (#6095) |

Record the live baseline with the command in [../README.md](../README.md#commands), then add its row here. Re-run it at
K38 and at the close (K40), and compare.
