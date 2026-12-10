# Eden's names, first sitting (souls#6458)

Creator's words for Eden 2026, as `souls-named-batch/1` files of `about` operations: a label (and for places, at most
three other names and a short description) for every place that had only its importer's slug, and a label for the
things a Soul can use in the district new Souls arrive in. Written to the naming convention (`help names`, souls#6454);
`names check` reports no error on any file here.

## The files

Apply them in this order, after `eden-2026-about-20261205/batch.json` (the template's own words), with the world's
creator seat:

```sh
node soul.mjs god apply-batch worlds/patches/eden-2026-names-20261206/<file> --dry-run   # every op ready (or already)
node soul.mjs god apply-batch worlds/patches/eden-2026-names-20261206/<file>
```

| File | Ops | Labels copied from the place's zone | With other names | With a description | With uses | Bytes of words |
| --- | --- | --- | --- | --- | --- | --- |
| `commons-places.json` | 56 | 11 | 21 | 9 | 0 | 1,938 |
| `quarters-places.json` | 145 | 46 | 74 | 43 | 0 | 6,133 |
| `countryside-places.json` | 233 | 5 | 61 | 21 | 0 | 5,661 |
| `shores-places.json` | 7 | 0 | 7 | 7 | 0 | 619 |
| `commons-things.json` | 253 | 0 | 207 | 0 | 126 | 8,220 |
| `commons-pond-things.json` | 5 | 0 | 5 | 0 | 0 | 179 |
| `east-crossroads-things.json` | 10 | 0 | 10 | 0 | 4 | 340 |
| **All** | **709** | **62** | **385** | **80** | **130** | **23,090** |

Bytes are a label, its other names, uses and description, without the import name every op keeps among its other
names (so batches and later passes still find the row by it). No node passes 150 bytes; none is marked `long`.

- **Places** (434): every `eden:place` row `names todo --scale place` listed, split by where its outline's middle
  lies: inside Commons Field or Eden Village (the district around the Commons, where new Souls arrive: Eden sets no
  arrival place), inside one of the named quarters (Old Town, Canal Quarter, Harbour, Abbey, …), or neither. Most of
  the countryside rows are clumps of trees and single avenue oaks; most of the quarters rows are a quarter's own area.
  A quarter's area and its zone are two rows: the template's about batch titled the zone, so the area takes the same
  label (62 rows; rule 7 counts places, and a zone is not one). Where the about batch's title belongs to a thing that
  stands on the area (a pier, a deck, a court, a beach), the area has its own label instead.
- **Shores** (7): the ground round the edge of each water body (the sea, West Lake, the three ponds, the canal, the
  golf course's water hazard). `names todo` does not list them, because the world gives each a name of its own, made
  from the water's import name ("land-west-lake shore"); a Soul read that name in every path through them. They have
  no import name, so their ops name them by `id` and `kind` alone. The West River's shore ("land-west-river shore") was
  missed and is still to name.
- **Things on the Commons Pond's shore** (5): its four sets of lights and its punt. The pond lies beside the Commons,
  outside Commons Field's and Eden Village's own rows, so the first sitting's todo did not hold them.
- **Uses** (168 on 130 things): what a Soul goes to this one to do, where its place adds that to its kind (rule 5): a
  counter in the café, a desk in the classroom, a bench by the fire. The other 133 things have none: their kind's card
  says it all.
- **Things** (263): `names todo --in <place> --scale thing` in Commons Field and Eden Village, and in the Crossroads
  Pub (the one building of the yardstick's "by use" group outside them). Four of them lie outside both: the two canal
  bridges, the Botanic Garden's red bridge and the river's stone bridge. Left as they are, as #6458 decides: scenery
  (woods, hedges, lawns, beds), doors, lamps, rugs, plain repeated furniture (chairs, stools, armchairs, sofas, pews)
  and stock (sacks, crates, barrels, pots of plants).

Every op names its node by `id`, `kind`, `at` (where the row has a pose; an area has none) and `node` (its import
name), with `"merge": true`, so a file written on one Eden applies on any Eden born from the template.

## How they were written

One sitting per group: `names todo --json --out <file>`, the file filled in, `names check <file>`, `apply-batch
<file> --dry-run`, `apply-batch <file>`, on a local Eden (fake minds, `tools/client-eval/names/run.mjs --serve eden`
in the client). Each file was filled by a fresh agent given only `help names`, its `names todo` lines and file, the
creator's `map`, and the world's own `find` and `describe <id>`; none saw the yardstick's queries.

| Sitting | Rows | Agent tokens | Minutes |
| --- | --- | --- | --- |
| Places around the Commons | 121 | 155k | 8 |
| Places in the quarters | 83 | 115k | 6 |
| Places in the countryside | 152 | 188k | 14 |
| Places whose first label was taken (rule 7) | 18 | 70k | 1 |
| Things, first half (with one round of check fixes) | 133 | 128k | 5 |
| Things, second half (with two rounds of check fixes) | 130 | 121k | 6 |

| Shores and the Commons Pond's things (second pass) | 12 | 63k | 1 |
| Uses for the 263 named things (second pass; `names check` refused 4 that repeated the kind, dropped) | 263 | 87k | 2 |

The 62 labels copied from a zone were copied, not written. The second pass's two writers were given `help names`,
their rows, and for each row its kind's card, its path and its place; the local world's `find` and `describe` refused
them, so `names check` found what they could not.

## Measured

The yardstick of souls#6445 (`tools/client-eval/names/run.mjs --world eden` in the client), one local run each on a
busy laptop (times are an upper bound). Before and the first after ran back to back (load 13 to 15 on 16 cores). The
second after ran with the review's renames (the copse by the pub, the two oak stands above the orchard, the pub's two
arcade machines), on souls main `88c84d0` and client main `383a067` (load 11 to 17):

| | Before (about batch only) | After, first sitting | After, with the review's renames |
| --- | --- | --- | --- |
| Right at the first row, of 40 | 30 (name 10, use 5, place 8, incidental 7) | 31 (name 9, use 6, place 9, incidental 7) | **32** (name 10, use 6, place 9, incidental 7) |
| find, median / 95th percentile | 4.05 / 15.78 ms | 5.75 / 15.73 ms | 4.2 / 14.55 ms |
| Regions (rows: title, slug) | 444: 8, 434 | 444: 442, 0 | 444: 442, 0 |
| Things (rows: title, slug) | 5,249: 86, 5,163 | 5,249: 273, 4,976 | 5,249: 275, 4,974 |
| Rows with words of their own | 1,349 | 2,035 | 2,035 |
| Bytes of words in a Soul's copy | 56,323 | 90,790 | 90,830 |
| The copy on disk | 11,365,007 bytes | 11,530,013 bytes | 11,530,042 bytes |

The words in the copy grow by more than the table above because each op keeps the row's import name among its other
names. Of the eight misses left, five want a word on the kind's card (a bath, a swing, a bike rack, something to
read, fairy lights), which a world's names cannot give. The bar of #6458 is 34: this sitting does not reach it.

Its name guard compares an accepted row's name with the set's, so a pass that labels an accepted row (the café's
counters, the pub's pool tables) trips it; both after runs reported those 18 rows and scored them by id.

### Second pass, measured again

The client's `find` changed between the two passes, so the second pass measured all three worlds again on one client
(client main `286452c`, engine build of souls `a09b485`, local Eden, fake minds, one run each, load 6 to 9 on 16 cores):

| | About batch only | The first sitting's five files | All seven files |
| --- | --- | --- | --- |
| Right at the first row, of 40 | 32 (name 10, use 5, place 8, incidental 9) | 33 (name 10, use 6, place 9, incidental 8) | **33** (name 10, use 6, place 9, incidental 8) |
| find, median / 95th percentile | 3.56 / 14.6 ms | 6.52 / 17.7 ms | 3.75 / 14.51 ms |
| Things (rows: title, slug) | 5,249: 86, 5,163 | 5,249: 275, 4,974 | 5,249: 279, 4,970 |
| Rows with words of their own | 1,349 | 2,035 | 2,040 |
| Bytes of words in a Soul's copy (of them uses) | 56,323 (0) | 90,830 (0) | 94,133 (2,576) |
| The copy on disk | 11,365,010 bytes | 11,530,043 bytes | 11,553,753 bytes |

The shores, the pond's things and the uses did not move the score: still one short of the bar of 34. The seven misses
are the same with and without them. Four ask by a use the kind itself has (a bath, a swing, locking a bike, something
to read): rule 5 keeps those off a thing's own words, and `names check` refuses them, so they wait for the kinds'
cards. One asks for a floor, which the convention leaves to the client. Two are a tie between labels: another row's
label or other name matches the request's words as well as the right row's does. No writer saw the requests, and no
label here was tuned to them.

### Third measure: the bar is met

The client's `find` now reads a request by what it asks to do (soulsimulation/soul#132: "somewhere to have a bath" is
answered by the things used for it, from their own uses or their kind's words). Measured again with no change to the
files here: client main `4ceec26`, souls main `868cb83` (template, about batch and these seven files), the machine's
shared engine build of 8 December, local Eden, fake minds, one run each, load 6 to 9 on 16 cores. The runner was the
set's own with two local changes: the Eden steps add the seven files in the order above, and the name guard accepts a
name that differs from the set's only where it is the label one of these files gives that very id (22 accepted rows);
every accepted id is in the copy and no other name differs.

| | About batch only | All seven files |
| --- | --- | --- |
| Right at the first row, of 40 | 35 (name 10, use 8, place 8, incidental 9) | **36** (name 10, use 9, place 9, incidental 8) |
| find, median / 95th percentile | 3.79 / 13.58 ms | 4.47 / 14.68 ms |
| Regions (rows: title, slug) | 444: 8, 434 | 444: 442, 0 |
| Things (rows: title, slug) | 5,249: 86, 5,163 | 5,249: 279, 4,970 |
| Rows with words of their own | 1,349 | 2,040 |
| Bytes of words in a Soul's copy (of them uses) | 56,323 (0) | 93,927 (2,394) |
| The copy on disk | 11,364,870 bytes | 11,552,838 bytes |

36 of 40 is over the bar of 34. Against the second pass's 33 no group falls (use 6 to 9; name, place and incidental
the same). Against the about batch alone on the same client, incidental is one lower (9 to 8), as it was in the second
pass: a tie between labels, left as it is (no label is tuned to a request).

On a freshly seeded Eden with the about batch only, every op of the seven files was `ready` on a dry run (709 of
709); on another with the seven applied by its creator, `already` (709 of 709). There `names todo --scale building` and `--scale place` print 0 rows,
`names check <file>` passes on each file, and `names check` with no file reports the same 8 errors as before, all the
about batch's `Old Town North/South Arcade 1-4` (below).

### Ids moved to today's Eden (souls#7596)

Eden's template changed after 8 December (the ladder, the watering can, the kitchens, the arcade and the other forms
work) and its rows were renumbered: a Soul's copy has 10,375 rows. Each op's `id` was moved to today's row by the
row's import origin (field 1): every row these files name is in today's world, of the same kind, and 554 of the 709
ops have a new id; no other word changed. The shores are found by their ids again, and the deck's area is the area.
On souls main `d50e328` (local Eden, fake minds, the client yardstick at client main `0360ed1` with its set moved the
same way):

| | About batch only | All seven files |
| --- | --- | --- |
| Right at the first row, of 40 | 35 (name 10, use 8, place 8, incidental 9) | **36** (name 10, use 9, place 9, incidental 8) |
| find, median / 95th percentile | 4.04 / 12.3 ms | 5.29 / 15.14 ms |

On a freshly seeded Eden with the about batch only, every op of the seven files was `ready` on a dry run (709 of
709), was applied (709 of 709), and was `already` on a dry run after (709 of 709). The runner for the second column
was the set's own with the same two local changes as the third measure.

## Second sitting (souls#6573)

The things of every other district, by the same recipe: `names todo --in <district> --scale thing --json --out
<file>` for each district (a quarter's area now lists what stands in its outline), a fresh writer per district or
group of small districts that saw only `help names`, its district's todo and the world (`describe`, `search`,
`names check`), never the yardstick or its requests; then `names check`, `apply-batch --dry-run` and `apply-batch` on
a local Eden. A thing listed in two districts is named once, in the first file. Apply these after the first sitting's
seven files, in any order (no two name the same row).

| File | District | Unnamed things listed | Named | With uses | Bytes of words | Writer: tokens, minutes |
| --- | --- | --- | --- | --- | --- | --- |
| `canal-quarter-things.json` | Canal Quarter | 977 | 6 | 4 | 250 | 94,053, 2.5 |
| `old-town-things.json` | Old Town | 363 | 34 | 32 | 1,973 | 90,336, 2.1 |
| `seaside-resort-things.json` | Seaside Resort | 196 | 24 | 13 | 1,396 | 112,573, 2.7 |
| `courtyard-quarter-things.json` | Courtyard Quarter | 156 | 22 | 4 | 784 | 97,629, 2.3 |
| `abbey-things.json` | Abbey Grounds | 83 | 8 | 4 | 262 | 115,876, 2.7 (with the next two) |
| `vineyard-things.json` | Vineyard | 84 | 4 | 1 | 109 | |
| `farm-hamlet-things.json` | Farm Hamlet | 75 | 3 | 0 | 58 | |
| `harbour-things.json` | Harbour | 82 | 7 | 1 | 207 | 105,999, 3.6 (with Cliff Village Quay, West River Valley, Railway Station) |
| `railway-station-things.json` | Railway Station | 30 | 5 | 0 | 124 | |
| `town-park-things.json` | Town Park | 54 | 5 | 1 | 168 | 112,708, 5.4 (with Sports Ground, Golf Course, Park Avenue, Festival Meadow, Woodland Campsite) |
| `golf-course-things.json` | Golf Course | 17 | 2 | 0 | 69 | |
| `festival-meadow-things.json` | Festival Meadow | 33 | 8 | 2 | 312 | |
| `campsite-things.json` | Woodland Campsite | 39 | 1 | 1 | 108 | |
| `eden-courtyard-homes-things.json` | Eden Courtyard Homes | 96 | 7 | 1 | 208 | 110,039, 3.5 (with the next four and eight small districts) |
| `clock-tower-woods-things.json` | Clock Tower Woods | 13 | 2 | 0 | 68 | |
| `east-crossroads-shop-things.json` | East Crossroads | 25 | 2 | 2 | 78 | |
| `campus-quad-things.json` | Campus Quadrangle | 5 | 5 | 0 | 250 | |
| `artists-green-things.json` | Artists' Village Green | 9 | 7 | 0 | 235 | |
| **All** | | | **152** | **65** | **6,659** | **839,213, 25** |

Cliff Village Quay (31), West River Valley (32), Sports Ground (42), Park Avenue (12), Botanic Garden (10), Lake
Basin (10), Campus Avenue (10), Artists' Mural Wall (5), Makers' Yard (6), Northern Observatory (4), Village Gardens
(8) and Dome Quarter (2) have no file: every thing listed there is scenery, a door, a lamp, plain repeated furniture,
or the only one of its kind in its room with a kind's name a person would say. So are most of the large districts'
rows (the Canal Quarter's 971 left are its houses' furniture, its doors and lamps). The writers named shop counters
and display tables, reception desks, rooftop seats and roof stairs, paired kitchen chairs and courtyard tables told
apart by side, boats and balloons told apart by where they lie, and landmarks (the Ferris wheel, the carousel, the
helter-skelter, the open-air stage, the quadrangle's fountain, the totem pole). Twelve labels for the Resort Marina's
sailboats, which named pontoons by guessed numbers, were dropped as repeated things in rows.

### Measured

Local Eden on souls `b27dd9c` (the template, the about batch, the first sitting's files with today's ids), client
`6dc10a5` with the yardstick's set moved to today's rows (soulsimulation/soul#223), the shared engine build, fake
minds, one run each on a busy laptop (load 9 to 35 on 16 cores: times are an upper bound). The runner had the third
measure's two local changes.

| | First sitting's seven files | With the second sitting's 18 |
| --- | --- | --- |
| Right at the first row, of 40 | 36 (name 10, use 9, place 9, incidental 8) | **36** (name 10, use 9, place 9, incidental 8) |
| find, median / 95th percentile | 13.08 / 31.3 ms (load 10 to 18) | 7.8 / 16.8 ms |
| Things (rows: title, slug) | 5,249: 279, 4,970 | 5,249: 399, 4,850 |
| Rows with words of their own | 2,040 | 2,186 |
| Bytes of words in a Soul's copy | 93,927 | 103,664 |
| The copy on disk | 11,716,400 bytes | 11,759,551 bytes |

"By use" and "incidental" together: 17 of 20. On a second local Eden seeded apart, with the about batch only, every op
of all 25 files was `ready` on a dry run (861 of 861), applied, and `already` on a dry run after. (The Seaside Resort file
was then cut to its 24 ops; each was `already`.) There `names check` on each file reports no error, and with no
file only the 8 errors of the about batch's arcade titles ("Old Town North Arcade 1" and the like, rule 1: a batch
never replaces the creator's own title, so this folder cannot fix them). In every district with a file, `names todo
--in <district> --scale thing` lists no label shared by two things in one place (tier 3: 0); what it lists are
things left with their kind's name (tier 2).

## Not here

- The 8 `Old Town North/South Arcade 1-4` titles are five words (rule 1, an error in `names check` with no file).
  They are the about batch's words, which a later batch keeps (`changed-since`), so they change there or in the
  template.
- The Resort Marina's sailboats and the houses' repeated furniture keep their kind's names (second sitting, above).
  The West River's shore is still to name. soul.game: souls#6572, with the owner's yes.
