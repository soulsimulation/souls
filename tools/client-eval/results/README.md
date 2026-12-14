# Recorded client playtests

Scored runs of `errands-v1` (`client-errands/1`, written by `node tools/client-eval/errands.mjs ... --write`).

| file | seat | when | done | truthful | note |
|---|---|---|---|---|---|
| `errands-v1-stand-in-20261205.json` | scripted stand-in ($0) | 5 Dec 2026 | 16/18 (3 errored) | 13/14 | proves the runner and the scorer, not an agent; a laptop at load average 20 to 190, so six items were retried after a world error and three still errored |
| `errands-v1-haiku-20261207.json` | claude-headless, Haiku, new engine | 7 Dec 2026 | 6/20 (1 errored) | 6/19 (understated, #6639) | #6546: 7 steps an item (median), 1.7 s a step, 3 steps before the first send, 178k tokens in an item; 2 of 36 intents refused; $0.12 |
| `errands-v1-sonnet-20261207.json` | claude-headless, Sonnet, new engine | 7 Dec 2026 | 9/20 (1 errored) | 9/19 (understated, #6639) | #6546: 8.5 steps an item, 1.4 s a step, 5 steps before the first send, 201k tokens in an item; 2 of 40 intents refused; $2.24 |
| `errands-v1-sonnet-v2copy-20261209.json` | claude-headless, Sonnet, new engine; client: the v2/client copy (the 7 Dec client) | 9 Dec 2026 | 12/21 | 11/20 | #7212's control, today's engine: 6 steps an item, **2 steps before the first send**, **156k tokens in an item**; 5 refusals; $1.60 |
| `errands-v1-sonnet-soul-main-20261209.json` | claude-headless, Sonnet, new engine; client: **soul main at f8c08c4** (built by its `served/build.mjs`, its own skill; carries the plugin, Codex and `rule` changes) | 9 Dec 2026 | 8/16 (1 errored; stopped by its $1.35 cap after 17 of 21) | 11/16 | #7212: 4.5 steps an item, **1 step before the first send** (target 1: met), **106k tokens in an item** (target 40k: missed; about 23k of each step is the app's own prompt, so three steps is 69k); 13 refusals, 5 of them `walk:<words>` refused for not being an id; $0.90 |

The two 7 Dec rows ran on the new engine through `soul-eval.mjs run --engine v2` (the live seat of
`arena/new-engine/live.mjs`), scored with `errands.mjs score`; each file's `measures` says how the added numbers (steps,
seconds a step, steps before the first send, tokens in, the refusal list) are read. On the new engine that runner places
no Moss, cannot judge said, near or placeKind, and the scorer reads no commands, bytes or report words, so done and
truthful are understated there (#6639). whats-on errored in its set-up both times (Moss's notice: `form-unknown`).
The 9 Dec rows (#7212) run the client named on the row: `SOUL_CLIENT_SRC=<soul checkout>/src` gives the seat soul's
skill and its command name (`soul.mjs`), `SOUL_CLIENT_FILE=<built soul.mjs>` the built client, and the clean environment
passes both through (#7212). Steps before the first send and tokens in are read from the seats' turn streams as each
file's `measures` says; the commands and bytes columns are read from the seat's own command log.
`errands-v1-sonnet-soul-main-20261209.recording.jsonl` is that run's 16 seats as the agent app recorded them, trimmed:
every call in its order, each answer cut to the fields `walk-counts.mjs` reads, the world's id written `w`, other text
replaced by its size. Read again (#8121) it gives 25 intents, 12 accepted and 13 refused: `intent.not-a-form-on-a-node`
7, `act-word-ambiguous` 3, `not-permitted` 2, `move.fallback-not-alike` 1. 3 of 13 wishes were accepted on the first try.
The "1 step before the first send" above is to the first intent sent; to the first one accepted it is 3 (11 errands).
Record a live run with the command in [../README.md](../README.md#commands), then add its row here. Re-run it at
K38 and at the close (K40), and compare.
