# Recorded client playtests

Scored runs of `errands-v1` (`client-errands/1`, written by `node tools/client-eval/errands.mjs ... --write`).

| file | seat | when | done | truthful | note |
|---|---|---|---|---|---|
| `errands-v1-stand-in-20261205.json` | scripted stand-in ($0) | 5 Dec 2026 | 16/18 (3 errored) | 13/14 | proves the runner and the scorer, not an agent; a laptop at load average 20 to 190, so six items were retried after a world error and three still errored |
| `errands-v1-haiku-20261207.json` | claude-headless, Haiku, new engine | 7 Dec 2026 | 6/20 (1 errored) | 6/19 (understated, #6639) | #6546: 7 steps an item (median), 1.7 s a step, 3 steps before the first send, 178k tokens in an item; 2 of 36 intents refused; $0.12 |
| `errands-v1-sonnet-20261207.json` | claude-headless, Sonnet, new engine | 7 Dec 2026 | 9/20 (1 errored) | 9/19 (understated, #6639) | #6546: 8.5 steps an item, 1.4 s a step, 5 steps before the first send, 201k tokens in an item; 2 of 40 intents refused; $2.24 |

The two 7 Dec rows ran on the new engine through `soul-eval.mjs run --engine v2` (the live seat of
`arena/new-engine/live.mjs`), scored with `errands.mjs score`; each file's `measures` says how the added numbers (steps,
seconds a step, steps before the first send, tokens in, the refusal list) are read. On the new engine that runner places
no Moss, cannot judge said, near or placeKind, and the scorer reads no commands, bytes or report words, so done and
truthful are understated there (#6639). whats-on errored in its set-up both times (Moss's notice: `form-unknown`).
Record a live run with the command in [../README.md](../README.md#commands), then add its row here. Re-run it at
K38 and at the close (K40), and compare.
