# soul.game's Eden: rows pinned to live ids (souls#6572)

Copies of five files from the folder above. They differ only in the `id` of the rows that did not resolve on soul.game's Eden by
their name or template id:

| File | Rows pinned | Why |
| --- | --- | --- |
| `abbey-things.json` | 3 of 8 | live Eden holds a second altar, lectern and piano under the same names, 440 m away |
| `canal-quarter-things.json` | 4 of 6 | the shops' counters share one name |
| `old-town-things.json` | 4 of 34 | the shops' displays share one name |
| `vineyard-things.json` | 2 of 4 | live Eden holds a second pair of `kitchen-chair-1` and `-2` 60 m away |
| `shores-places.json` | 7 of 7 | the shores are named by id alone, and live Eden's ids differ from the template's |

Each pinned id is taken from an export of soul.game's Eden on 10 Dec 2026:
- a thing: the one of that name nearest the row's `at` (0.2 to 5 m; the next nearest is 9.6 m or more away);
- a shore: the shore place whose outline's centre is the centre of the template's water body of that title (0 to 1 m).

These copies are for soul.game's Eden only. A local Eden built from the template applies the files above, which resolve
there by their template ids.
