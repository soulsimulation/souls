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
| `commons-things.json` | 253 | 0 | 207 | 0 | 0 | 5,908 |
| `east-crossroads-things.json` | 10 | 0 | 10 | 0 | 0 | 244 |
| **All** | **697** | **62** | **373** | **73** | **0** | **19,884** |

Bytes are a label, its other names, uses and description, without the import name every op keeps among its other
names (so batches and later passes still find the row by it). No node passes 150 bytes; none is marked `long`.

- **Places** (434): every `eden:place` row `names todo --scale place` listed, split by where its outline's middle
  lies: inside Commons Field or Eden Village (the district around the Commons, where new Souls arrive: Eden sets no
  arrival place), inside one of the named quarters (Old Town, Canal Quarter, Harbour, Abbey, …), or neither. Most of
  the countryside rows are clumps of trees and single avenue oaks; most of the quarters rows are a quarter's own area.
  A quarter's area and its zone are two rows: the template's about batch titled the zone, so the area takes the same
  label (62 rows; rule 7 counts places, and a zone is not one). Where the about batch's title belongs to a thing that
  stands on the area (a pier, a deck, a court, a beach), the area has its own label instead.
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

The 62 labels copied from a zone were copied, not written.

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

## Not here

- The 8 `Old Town North/South Arcade 1-4` titles are five words (rule 1, an error in `names check` with no file).
  They are the about batch's words, which a later batch keeps (`changed-since`), so they change there or in the
  template.
- The rest of Eden's things: souls#6573. soul.game: souls#6572, with the owner's yes.
