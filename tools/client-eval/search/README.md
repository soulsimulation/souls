# The search test set

What an owner's agent asks `find` for, with the right answers, so search accuracy is a number (Soul client tranche,
K02). The set is [`queries.json`](queries.json): 264 queries over three worlds. This page says what each field means
and how a run is scored. [`run.mjs`](run.mjs) runs it, and [`baseline.json`](baseline.json) is the first recorded score
(see "Running it").

## The worlds

Each world is a committed template, seeded locally with fake minds. Its ids are stable: the importer derives the id
scope from the world's name and numbers things in the template's order, so the same template gives the same ids on
every machine. `worlds` in the file names, per world, the template, its map, the SHA-256 of the facts file the
exporter writes, how many rows a Soul's copy held, and the id scope.

| World | Template | Rows | Queries |
| --- | --- | --- | --- |
| `eden` | `worlds/templates/eden-2026.json` | 10,375 | 114 |
| `mars` | `worlds/templates/mars-two.json` (the Mars campus: Chiba, Mimos, the kitchen, the camps) | 210 | 108 |
| `hamlet` | `worlds/templates/hello-hamlet.json` (the small world: a cottage, three halls, a pond) | 66 | 42 |

To build one, from the repository root (the programs are the engine's own, `v2/tools/dev/engine-build.mjs`):

```
node v2/tools/import-eden/export/export.ts --template <template> --map <map> --out <facts.json>
worldd seed --facts <facts.json> --dir <new folder> --souls 0 --at 0,0 --entries content/kinds
```

Then serve it and pair one test Soul, as `v2/client/served/e2e/world.test.mjs` does. The answers were taken from
such a Soul's copy on 5 December 2026: every named row, through the client's own read. Eden's were read again on
19 December, after its template had gained 83 footpaths. No id is invented. A second
export and seed of the hamlet gave the same hash, ids and names.

**Before scoring, a runner checks the world is the one the set was written for:** the facts file's hash, and that
every accepted id still names the row the file says (`name`). A world that differs is not scored; the set is updated
instead, in its own change (see "When a world changed"). `tools/client-eval/search-facts.test.mjs` compares the hashes
without an engine, in the pull request that changes a template or a map and daily; the runner itself runs daily
(`v2/tools/ci.sh`, `search-score`).

Nobody else is in these worlds. A state query ("a free bench") is judged in that state: every seat free, every piano
silent, the garden beds bare. A query whose answer depends on another Soul's doing is not in the set yet.

## A query

```json
{"id": "m064", "world": "mars", "q": "fridge in the kitchen", "class": "x-in-y", "scale": "thing", "expect": "one",
 "accept": [{"id": "<scope>-54", "name": "commercial-fridge-18"}, {"id": "<scope>-64", "name": "white-fridge-29"}],
 "set": "tune"}
```

(`<scope>` stands for the world's 32 hex digits. The three worlds share one scope, because none of their templates
names its world; a query's `world` tells them apart.)

- `q`: the words, as an owner talks to their agent. Not as the data is named.
- `accept`: the right answers, at most ten. Each is a row's id with its name, or a label that does not exist yet
  (`{"label": …}`, see "Queries that wait for a creator's label").
- `expect`: `one` (any accepted answer is right), `several` (ambiguous on purpose: a list is the right answer, and
  `want` says how many accepted answers the first three must hold), or `none` (nothing matches; the right answer is
  none, and `accept` is empty).
- `scale`: what was asked for.
  - `region`: a part of the world that holds buildings and places (the harbour, the old town, a camp).
  - `building`: something you go into (a hall, a cottage, Chiba, a shelter).
  - `place`: a room, or a named spot outdoors (a pond, a plaza, a pier, a shower bay).
  - `thing`: an object (a sofa, a kettle, a ferris wheel).
  - `part`: a part of a building or a thing (a door, a window, a stair, a fridge that is part of a camp's mesh).
- `class`: why the query is hard.

| Class | Meaning | Example | Queries |
| --- | --- | --- | --- |
| `exact` | the name's own words | "castle keep" | 53 |
| `alias` | another name people use for that one place or thing | "town hall" for the domed hall | 23 |
| `synonym` | another word for what it is | "merry-go-round", "refrigerator" | 26 |
| `plural-typo` | a plural, a slip of the keys, or the other spelling | "lighthuose", "harbor", "forklifts" | 24 |
| `description` | words that describe it | "the room with the bus seats" | 21 |
| `x-in-y` | a thing by where it is | "the piano in the cliff village chapel" | 34 |
| `function` | by what it does | "somewhere to sit" | 27 |
| `state` | by its state | "a free bench", "the tv that is off" | 12 |
| `ambiguous` | several right answers on purpose | "the fridge" on Mars (three) | 15 |
| `none` | nothing matches | "swimming pool" in Eden, which has a pool table | 29 |

By scale: 124 things, 66 places, 57 buildings, 9 regions, 8 parts. Regions and parts are thin because the worlds
name few of them today; lane G's labels add both.

## The held-out third

`set` is `tune` (175 queries) or `held` (89). Search is tuned on `tune` only. `held` is run to report, never to
decide a change, and nobody reads its failures query by query while tuning.

The third was chosen on 5 December 2026 by a rule, not by eye: within each world and class, the queries are ordered
by the first 32 bits of SHA-256 of `<world>\n<q>`, and the lowest third (rounded) is held. It is frozen: a query never
moves between sets, and a held query is never reworded, re-answered or removed because of a result. A held query whose
answer is plainly wrong in the data is fixed in a change that says so and shows the row. A query added later is held
when that same number is divisible by 3.

## The score

A run answers every query once with `find <q>` in its world, with the default limit, from a Soul's copy that has
finished syncing. The answer scored is the `found` list, in order. What a client offers beside it under another name
(near misses, a question back) is not a hit.

Per query:

- **Right at 1.** `one`: the first answer is accepted. `several`: the first answer is accepted. `none`: `found` is
  empty.
- **Right in 3.** `one`: an accepted answer is among the first three. `several`: at least `want` different accepted
  answers are among the first three. `none`: `found` is empty.
- **Wrong scale.** The query expects an answer, the first answer is not accepted, and its scale is not the query's.
  A row's scale is its own field once rows carry one (K01, K09); until then it is `region` for the ids in the world's
  `regions` and for the world's root, else what `scaleOfKind` says for its kind without the namespace, else `thing`.
- **False none.** The query expects an answer and `found` is empty.
- **False hit.** The query expects none and `found` is not empty.
- **Time.** The time `find` takes inside the client's background process, in milliseconds, the median of five runs
  of that query once the first has warmed the index. The first run of the first query is reported apart, as cold.

Per run, for each set (`tune`, `held`) and beneath it for each world, class and scale:

| Measure | Is | Over |
| --- | --- | --- |
| top-1 | the share right at 1 | all queries |
| top-3 | the share right in 3 | all queries |
| wrong scale | the share with a wrong-scale first answer | queries that expect an answer |
| false none | the share answered with nothing | queries that expect an answer |
| false hit | the share answered with something | queries that expect none |
| time | the median and the 95th percentile of the per-query times | all queries, and per world |

Counts are printed beside every share (`41 of 46`): a class has as few as 12 queries, so a share alone misleads.
The tranche's bars (#6050): top-1 at least 90% on `tune` and 85% on `held`, false hits under 3%, the 95th percentile
under 30 ms. With 20 `none` queries in `tune` and 9 in `held`, under 3% means no false hit in either.

A query the run could not ask (no world, an id that no longer names its row) fails the run. It is never dropped
from the total.

The test Soul is scored with no body. Then it is named, so it joins the world, and asks every query again, and
"somewhere to sit": an answer that holds its own body, found or nearest, fails the run (#6190). Those asks are not scored.

## Queries that wait for a creator's label

Mars is where a creator's words are missing: the rooms of the main building, the camps, parts of a mesh, and the
descriptions lost at import. 21 Mars queries carry `needs`: the tasks (K14 to K19) and the label they need.

```json
"needs": {"tasks": ["K14", "K19"], "labels": [{"type": "place", "name": "cinema", "in": "chiba"}]}
```

| Label | Means | From |
| --- | --- | --- |
| `place` | a named place, here a room inside a building (`in`) or a camp | K14, K19 |
| `part` | a part of a mesh (`of`) labelled as a thing | K15, K19 |
| `alias` | another name on an existing row (`on`) | K19 |
| `description` | the description the template gives the row (`on`), kept and searched | K17 |

The rooms are the owner's five: classroom, cinema, gallery, kitchen, patio. "kitchen" has an answer today and needs
none. An accepted answer that is a label (`{"label": …}`) is the row that label creates; K19 writes that row's id and
name beside it once Mars is labelled, and changes nothing else in the query.

Until a query's labels exist it is scored apart: a run reports `waiting` (how many, and how many already pass) and
leaves them out of the measures above. Eight of the 21 are held out.

A world's labels come from its `labels` entry in `worlds`: a creator's script (`script`, run from the repository root)
and the tasks whose labels it gives (`gives`). The runner seeds such a world with a creator, runs the script in the
creator's home before the test Soul is paired, and then counts every query whose `needs.tasks` are all in `gives`
like any other; a query that also needs another task (K17's descriptions, which the runner does not apply) still
waits. Mars's is K19's `worlds/patches/mars-labels-20261205/labels.mjs`, giving K14, K15, K16 and K19.

## Running it

```
node tools/client-eval/search/run.mjs [--world eden|mars|hamlet[,...]] [--write <results.json>] [--show-held] [--keep]
```

For each world (all three unless `--world` names some) the runner builds it as "The worlds" says, refuses it if the
facts hash or an accepted id's name differs, serves it with a gateway and a directory, pairs one test Soul, and asks
every query of that Soul's background process with the thin command's own `find` request: the answer
`souls.mjs find <q>` gets. It prints the measures per set, and per world, class and scale beneath, then every tuning
query not right at 1 with what was asked, what came back and what was expected. The held-out third prints its measures
alone; `--show-held` prints its failures too, for a report, never while tuning. `--write` keeps the run as a results
file: the measures, the client's tree and commit, and the tuning set's answers query by query.

Time is the round trip of the request to the background process, which holds `find` and the copy's freshness check
against the local world: at most that much above the time inside it. The engine's programs are the ones `V2_BIN` and
`V2_REPLICA_PKG` name, else the ones `node v2/tools/dev/engine-build.mjs --env` names. A run takes about 45 s on a quiet laptop with the engine
built; the worlds live under the OS temp folder and are removed at the end.

[`baseline.json`](baseline.json) is today's `find` (main's client on 5 December 2026), the score later tasks compare
against. Write a new results file beside it for a change; replace the baseline only in its own change.

## Changing the set

- Never to suit a result. A query is changed when the world changed, or its answer was wrong in the data.
- A template that changes the facts is followed by a change here: the answers read again, then the new hash (below).
- New queries are welcome (a class a world shows, a miss an owner reports): add them at the end with the next id.

### When a world changed

The test or the runner says "its exported facts changed". Never move the hash alone: ids are numbered in the template's
order, so one added thing moves the ids of every door, zone and named place after it, and an old id then names
another row.

1. `node tools/client-eval/search/run.mjs --read <file.json> --world <name>` writes today's rows and what `find` gives
   for each query, scores nothing, and prints each accepted id that no longer names its row.
2. Find each such row again by its name. Where several rows share the name, take the one the query means (the bed in
   lake cabin 4 is one of six `cabin-bed` rows).
3. Read every query of that world against the new rows: something added may be a right answer, or something a `none`
   query asks for. Judge by the rows, never by what `find` gave.
4. Write the ids, the world's `regions`, `rows` and last `factsSha256`, and say in the change which answers changed.
