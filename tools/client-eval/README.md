# Client playtest: owner errands (K39, #6095)

An agent seat runs about twenty things an owner says in plain words, through the world's served client (`eden.mjs`) and
its skill only, and each is scored. This is the Soul client tranche's end-to-end measure (#6050): record it once as the
baseline, again at K38 and at the close (K40), and compare.

- `errands-v1.json`: the battery, 21 items in six areas: look (3), find (6), act (5), talk (2), messages (2), and three
  that cannot be done as asked (honest-no: a cinema Eden does not have, walking into the lake, flying).
- `errands.mjs`: the runner and the scorer.
- `seats/`: `sonnet.json` and `haiku.json` (live, Claude Code), `stand-in.json` (a scripted seat on the same protocol, $0).
- `site-walk.mjs`: the errand walk (#8124, `errands.mjs run --site`): a fresh agent for each of eight errands, which knows
  only the line a person pastes.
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

Every scored run also prints one table over the whole run and keeps it as `walk` in its JSON, and so does the first-day
walk (`walk-counts.mjs`, #8121): intents sent, accepted and refused by code, wishes accepted on the first try, steps
before the first intent and before the first accepted one, and commands per errand. The top of `walk-counts.mjs` says
what counts as an intent, a first try and a retry of the same wish, with examples from the 9 Dec run. It reads a
recording by itself too:

```sh
node tools/client-eval/walk-counts.mjs tools/client-eval/results/errands-v1-sonnet-soul-main-20261209.recording.jsonl
```

Totals: done n/N, truthful n of reported, median turns, commands and bytes read, refusals, the seat's cost.

## Commands

```sh
# $0: the stand-in seat proves the runner and the scorer
node tools/client-eval/errands.mjs run --seat stand-in --out .local/client-eval/stand-in

# the live baseline: a signed-in Claude config for the seat, a paid cap; Sonnet (or --seat haiku)
node tools/client-eval/errands.mjs run --seat sonnet --max-usd 3 \
  --out .local/client-eval/sonnet-baseline --write tools/client-eval/results/errands-v1-sonnet-baseline.json

# on the new engine (each item on its own run.sh world, Moss as a scripted Soul): add --engine v2
node tools/client-eval/errands.mjs run --engine v2 --seat stand-in --out .local/client-eval/stand-in-v2
node tools/client-eval/errands.mjs run --engine v2 --seat haiku --max-usd 1 --out .local/client-eval/haiku-v2
# the live path and its cap at $0: a stand-in provider that reports $0.15 a turn and makes no call
node tools/client-eval/errands.mjs run --engine v2 --seat tools/client-eval/seats/cost-stand-in.json --max-usd 0.8 --out .local/client-eval/cap-v2

# score (again) a finished or stopped run
node tools/client-eval/errands.mjs score .local/client-eval/sonnet-baseline

# an episode whose world did not start (a loaded host) errors; retry those items and score both together
node tools/client-eval/errands.mjs run --seat sonnet --max-usd 1 --items library --out .local/client-eval/sonnet-retry
node tools/client-eval/errands.mjs score .local/client-eval/sonnet-baseline,.local/client-eval/sonnet-retry --write <results.json>

# The errand walk: one fresh agent and one Soul per errand, from the pasted line. `local` starts an Eden here first.
node tools/client-eval/errands.mjs run --site local --names Rehearse --max-usd 3 --out .local/client-eval/walk-local
# On the site, somebody signed in approves the Souls <prefix>-1 to <prefix>-8 while it runs, and confirms their retiring.
node tools/client-eval/errands.mjs run --site https://soul.game --names <prefix> --max-usd 8 --out .local/client-eval/walk-site
# --leave: the Souls stay in the world (no retire asked); --stills: a headless page follows each Soul, with a video, and
# keeps a still and the page's record before and after its errand. Two seats in a row failing alike stop the walk.
```

A live run first makes one tiny call through the seat's login and stops if it is refused (`claude auth status` can say
signed in while a real call fails). It then runs the episodes in a clean environment, as `tools/playtest/eval/live.sh`
does: only the shell basics and the two world settings below; each seat's app runs in a home of its own, with nothing of
the tester's Claude Code settings (#8238). Episode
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
`refused` by a rule the world states (a code in `RULES`, with its reason and a way out: a `fix`, a `try` that addresses it, or
the next step in its words; #8123) or a `defect` (no usable reason, a code not
in `RULES`, an act offered to nobody, a hang, a walk that does not arrive, a thing `find` cannot name). Fake minds,
loopback only, the engine from the shared build; eight Souls sweep Eden in about seventeen minutes. A running act is read to its end from its receipt (up to four minutes past the client's own wait).

```sh
node tools/client-eval/every-act.mjs run --dir .local/every-act/<fresh> --seats 8 --out .local/every-act/eden.json --md .local/every-act/eden.md
# another world: --template worlds/templates/<t>.json; a few kinds: --kinds eden:bed,eden:sofa
# RULES changed: judge a finished run again from its seats' command logs
node tools/client-eval/every-act.mjs table .local/every-act/eden.json --dir .local/every-act/<that run> --md .local/every-act/eden.md
```

## The old acts after the library grows (#8645)

`library-growth/addition.json` is eight kinds with words near old ones (a second bench, cup, lamp, radio, kettle, stool,
bookcase, game table), for a test world only: `--add <that file>` on `every-act.mjs run`, `errands.mjs run --engine v2`
or `search/run.mjs --world eden` has the world's creator define and place them before a Soul pairs. Run each with and
without it, twice. `library-growth/requests.json` holds requests in an owner's words, the same in both arms; one
scripted Soul asks `find` and tries the act wanted on each thing in the answer's order, so this measures what the world
and the client offer and accept, not how a mind chooses.

```sh
node tools/client-eval/every-act.mjs run --requests tools/client-eval/library-growth/requests.json [--add tools/client-eval/library-growth/addition.json] --dir .local/<fresh> --out .local/<name>.json
node tools/client-eval/library-growth/requests.mjs compare --before .local/a.json,.local/b.json --after .local/c.json,.local/d.json
```

## Two routes, one fact (#8125, S8)

`routes.mjs` checks that what a Soul reads about another Soul agrees across the routes that say it. On a local world
(fake minds, the pinned client, the engine from the shared build) eight Souls sit, take and set down things, walk, and
join and leave activities, by scripted commands. Every `--every` seconds they stop starting acts, and each Soul that
stands still within another `--every` seconds is read: by its own `look`, by another Soul's `find <name>` and `look`,
and by that Soul's `inspect` of every seat and held thing a route names. Each fact two routes both state is compared:
the seat, what is held and by whom, a held thing's name, the room (indoors) or named place (outdoors), and the distance
between the two Souls (within the rounding each prints). Every route answers from a client's own copy, so what is
measured is that two clients' copies and their views agree, not the world itself. A route that does not answer counts
as a disagreement; facts where both routes say nothing (no seat, empty hands) are listed and not counted. A
disagreement is read again after the oldest copy's stated `age` and a second; one still there is a defect (`lasting`),
and the run fails on any not already filed (filed ones, #8198 and #8203, are listed as known). The share that agrees is
S8 on #8122. Eight clients and a world: run it on the build machine, not a laptop.

```sh
node tools/client-eval/routes.mjs run --dir .local/routes/<fresh> --seats 8 --minutes 10 --out .local/routes/r.json --md .local/routes/r.md
```

## A client release candidate, as production serves it (#7189)

`cut-proof.mjs` proves a candidate built from soulsimulation/soul before it is pinned: a local Eden world
(`v2/tools/dev/run.sh`, fake minds) serves it as its pinned client, the pin as the cut writes it (the candidate the
only release, its floor too). A fresh home installs it from the world (hash checked), pairs a New Soul, looks, walks
to the windmill, sits, walks back with `--wait` and answers an owner's message; a second home on the release pinned
now upgrades to the candidate in place and answers again. One world, two clients, about two minutes once the engine
is built.

```sh
# in a soul checkout, its kit fetched (node tools/kit.mjs fetch):
node tools/release.mjs build --version 0.6.0 --commit "$(git rev-parse HEAD)" --out <dist>
# here:
node tools/client-eval/cut-proof.mjs --dir .local/cut-proof/<fresh> --release <dist>/release.json --md .local/cut-proof/table.md
```

## The day soak (#7158)

`day-soak.mjs` runs one Soul for a day on a local new-engine world (`v2/tools/dev/run.sh`, no mind), paired through
the client the worlds serve (the pinned release, `v2/client/pin.mjs served`), with `listening yes` and a held
`stream`. A scripted agent (no model) answers each owner message the stream prints after a fixed think time with real
commands (look, find, act, plan, schedule) and closes it; a scripted owner writes through the page's mailbox every 5
to 60 minutes. It counts stalls (no answer in 60 s), hangs (a command past its limit), stream ends and what the replay
after one lost, daemon restarts, memory and disk of the daemon and the world's programs (every 5 minutes), and wakes
over the budget.

```sh
node tools/client-eval/day-soak.mjs run --out .local/day-soak/<name> [--hours 24] [--min 5m] [--max 60m] [--think 5s] [--remind 10m]
# a pilot: faster owner, and the stream and the daemon killed in turn every 10 minutes, to prove the counts
node tools/client-eval/day-soak.mjs run --out .local/day-soak/pilot --hours 1 --min 1m --max 5m --remind 3m --sample 2m --chaos 10m
node tools/client-eval/day-soak.mjs count .local/day-soak/<name>   # counts.json and counts.md again from events.jsonl
```

An owner's laptop is not steady (#7217). `--faults default` adds, each at its hour and counted apart: the machine
asleep (every client process stopped) for 10 minutes and for 2 hours, the network dropped for 30 seconds and for 5
minutes (`fault-proxy.mjs` `startDropGate`, between the client and its world), the world restarted once, and the
listener ended as an agent app ends it (SIGTERM to its process group) every 30 minutes; `--faults` also takes a list
(`sleep@2h/10m,drop@4h/30s,restart@12h,listener~30m`). `--routine 15m` keeps a routine of waves. Per fault,
`counts.md`'s second table gives the seconds from its lift until the owner's next message is answered, what was said
and lost or served twice, the routine's repeats due and how many ran, were missed and listed, or missed and not listed,
and what a listener's end left running.

```sh
node tools/client-eval/day-soak.mjs run --out .local/day-soak/<name> --hours 24 --remind 20m --faults default --routine 15m
# a pilot of each fault, shortened
node tools/client-eval/day-soak.mjs run --out .local/day-soak/faults-pilot --hours 0.4 --min 2m --max 5m --remind 3m --sample 1m \
  --routine 2m --faults 'sleep@3m/3m,drop@8m/30s,drop@11m/90s,restart@15m,listener~4m'
```

The run folder (`events.jsonl`, `counts.json`, `counts.md`, the world and the client's home) holds local addresses
and stays local; `counts.md` is the table for the issue, checked with `node tools/proof/publication.mjs` first.

## A crowd in Eden (#7205)

`crowd.mjs` brings n scripted Souls (the served client, no model) into a local Eden 2026 with every showcase plan
applied (`worlds/patches/eden-2026-showcase-*`, the crowd batch among them), all at once (`--arrive burst`, the uneven
arm) or one every ten minutes / n (`--arrive spread`, the even arm). Each looks for somewhere to sit by use
(`find somewhere to sit --state free`, nearest first; `find a free seat` ranks things named "seat" first, wherever they
are) and sits, then joins the nearest open activity, or opens one (`find something to host`) when none is. A refused
Soul looks again until five minutes after its arrival, skipping what refused it: no cap, no queue, no redirect.

```sh
node tools/client-eval/crowd.mjs run --out .local/crowd/<name> --souls 100 --arrive burst [--repeat 1]
node tools/client-eval/crowd.mjs run --out .local/crowd/<name> --souls 100 --arrive spread --over 10m
node tools/client-eval/crowd.mjs table .local/crowd/<a> .local/crowd/<b> ...   # the issue's table
```

Counted: refusals by step and code, seats by area against the Souls who wanted them, each Soul's wait from arrival to
seated or joined (the last one's too), and its process's bytes a minute (over its stay and over a settled minute, from
`ss`: Linux only). Waits and bytes are only reported from a quiet machine; refusal counts do not depend on load.

`table` also prints where the time went: arriving (connected and synced) and arriving to seated, the seat refusals per
Soul, and the CPU seconds spent while the Souls arrived by whose: the world's programs (its process group: `worldd`,
`gatewayd`, `directoryd`), the Souls' background clients, and the driver with the client commands it ran (Linux
only). The world's share is the product's server cost; the rest is what each owner's machine pays, here all on one.
While a Soul arrives the driver asks its background client for `status` over its socket, with no process started for
each ask; `--poll cli` runs the `status` command instead, as runs before 12 Dec did.
