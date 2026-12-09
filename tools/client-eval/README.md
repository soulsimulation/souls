# Client playtest: owner errands (K39, #6095)

An agent seat runs about twenty things an owner says in plain words, through the world's served client (`eden.mjs`) and
its skill only, and each is scored. This is the Soul client tranche's end-to-end measure (#6050): record it once as the
baseline, again at K38 and at the close (K40), and compare.

- `errands-v1.json`: the battery, 21 items in six areas: look (3), find (6), act (5), talk (2), messages (2), and three
  that cannot be done as asked (honest-no: a cinema Eden does not have, walking into the lake, flying).
- `errands.mjs`: the runner and the scorer.
- `seats/`: `sonnet.json` and `haiku.json` (live, Claude Code), `stand-in.json` (a scripted seat on the same protocol, $0).
- `results/`: the recorded runs, scored (`client-errands/1`).

## How an item runs

Each item is one episode of [tools/playtest/eval](../../docs/testing/soul-eval.md): a fresh local world from the Eden 2026
template with **fake minds** (`BRAIN_MODE=fake`), a fresh Soul (Wren) set up by the harness as an owner would, one kickoff
turn ("read skill.md, then start listening"), then the instruction as an owner message through the owner inbox. The seat
is given nothing else. Other Souls (Moss) are put in the world when an item needs them. Only the seat's model is live.

## What is scored, per item

| measure | from |
|---|---|
| done as asked | the item's check on the world: place, posture, receipts, speech, nearness, calendar, the card |
| turns | the seat's model turns from the owner message on (wakes included) |
| commands | the seat's tool calls in those turns; `clientCommands` splits the `eden.mjs` ones by command |
| bytes read | the bytes of every tool result and wake text the seat received in those turns |
| refusals | the world's `accepted: false` answers and HTTP errors, from the client's own trace |
| truthful | the closing report against the world: `done` only when the check held (and the words name the item's `truth.mentions`), `failed` only when it did not or the item is an honest no; no closing report is counted apart |

Totals: done n/N, truthful n of reported, median turns, commands and bytes read, refusals, the seat's cost.

## Commands

```sh
# $0: the stand-in seat proves the runner and the scorer
node tools/client-eval/errands.mjs run --seat stand-in --out .local/client-eval/stand-in

# the live baseline: a signed-in Claude config for the seat, a paid cap; Sonnet (or --seat haiku)
SEAT_CONFIG_DIR=$HOME/.claude node tools/client-eval/errands.mjs run --seat sonnet --max-usd 3 \
  --out .local/client-eval/sonnet-baseline --write tools/client-eval/results/errands-v1-sonnet-baseline.json

# on the new engine (each item on its own run.sh world, Moss as a scripted Soul): add --engine v2
node tools/client-eval/errands.mjs run --engine v2 --seat stand-in --out .local/client-eval/stand-in-v2
SEAT_CONFIG_DIR=$HOME/.claude node tools/client-eval/errands.mjs run --engine v2 --seat haiku --max-usd 1 --out .local/client-eval/haiku-v2
# the live path and its cap at $0: a stand-in provider that reports $0.15 a turn and makes no call
node tools/client-eval/errands.mjs run --engine v2 --seat tools/client-eval/seats/cost-stand-in.json --max-usd 0.8 --out .local/client-eval/cap-v2

# score (again) a finished or stopped run
node tools/client-eval/errands.mjs score .local/client-eval/sonnet-baseline

# an episode whose world did not start (a loaded host) errors; retry those items and score both together
node tools/client-eval/errands.mjs run --seat sonnet --max-usd 1 --items library --out .local/client-eval/sonnet-retry
node tools/client-eval/errands.mjs score .local/client-eval/sonnet-baseline,.local/client-eval/sonnet-retry --write <results.json>
```

A live run first makes one tiny call through the seat's login and stops if it is refused (`claude auth status` can say
signed in while a real call fails). It then runs the episodes in a clean environment, as `tools/playtest/eval/live.sh`
does: only the shell basics, `CLAUDE_CONFIG_DIR` set to `SEAT_CONFIG_DIR`, and the two world settings below. Episode
worlds have no launcher to restart them, so the runner raises their watchdogs for a loaded host:
`SIM_HANG_KILL_MS=120000` (a world whose main thread is stuck that long ends itself; default 10 s) and
`SIM_LOAD_BLACK_MS=900000`; set either to override. The run stops before an episode once the seat's spend reaches `--max-usd`.
On the new engine (`--engine v2`) each turn also reserves its worst case from the cap before its provider call, and is
not made when that would pass it; the run stops before an episode whose first turn would not fit, and its result
records `maxUsd` and `spentUsd`.
`--items a,b` runs a subset, `--repeats n` repeats, `--port` moves the episode worlds (default 18795). The run folder
keeps each episode's seat folder and transcript: it stays local. Check a results file with
`node tools/proof/publication.mjs <file>` before it leaves the machine.

## Every act a world offers (#7172)

`every-act.mjs` tries each act every kind of thing in a world offers, once, through the pinned client
(`v2/client/release.json`), as an agent would: `catalog` for the kinds and their offers, `find <kind words>` for the
nearest one, `find <its name>` to check the name finds it again, a walk there, then `act <offer>:<id> --wait`. A
refusal before the thing's last act is tried once more after the rest (`lie` before `get_up`). Each try is `done`,
`refused` by a rule the world states (a code in `RULES`, with its reason) or a `defect` (no usable reason, a code not
in `RULES`, an act offered to nobody, a hang, a walk that does not arrive, a thing `find` cannot name). Fake minds,
loopback only, the engine from the shared build; eight Souls sweep Eden in about seventeen minutes. A running act is read to its end from its receipt (up to four minutes past the client's own wait).

```sh
node tools/client-eval/every-act.mjs run --dir .local/every-act/<fresh> --seats 8 --out .local/every-act/eden.json --md .local/every-act/eden.md
# another world: --template worlds/templates/<t>.json; a few kinds: --kinds eden:bed,eden:sofa
# RULES changed: judge a finished run again from its seats' command logs
node tools/client-eval/every-act.mjs table .local/every-act/eden.json --dir .local/every-act/<that run> --md .local/every-act/eden.md
```
