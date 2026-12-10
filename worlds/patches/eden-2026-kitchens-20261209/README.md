# Eden's kitchens a body can work in (#7464)

#7365's no-reach fact (`worldd::no_reach`) listed 367 forms of Eden's things whose walk point no standard body
reaches. 208 of them were the four forms of 52 kitchen counters the template placed as workbenches
(`core/workbench@1`, entry `eden:workbench`). Another 58 were the `pull_out` and `push_in` of 29 cottage kitchen
chairs. This batch fixes the content. The reach rule is unchanged.

## What changes

`worlds/templates/eden-2026.json` carries every change. `batch.json` applies the same change to a world born before
it, in room frames and metres, with each node named `<building>/<thing>`.

- **Kitchen counters are counters.** All 81 kitchen counters that were placed as workbenches (`kitchen-counter`, and
  `kitchen-1-counter` in the courtyard halls) become `core/counter@1` (`eden:counter`: `wipe`, `take`, `restock`).
  - In 13 cottages only the counter's back faces a floor a body can stand on, so the counter is turned to face the
    room (`r` + π).
  - Live, each one is removed and placed again as `eden:counter`, titled "Kitchen counter", because a thing's kind is
    not something a move can change.
- **Townhouses (24):** the kitchen table and its two chairs move 0.4 m away from the counter. The chair that stood at
  the table's end in front of the counter goes to its other end, facing the table.
- **Cottages with a kitchen table (24 chairs):** a `kitchen-chair-1` that stood with its back to the wall, and a
  `kitchen-chair-2` that stood in front of the counter, sit at the table's east side, facing it.
- **Small cottages with no table (7):** the two chairs that faced each other across the counter's floor stand side by
  side against the wall behind them, facing the counter.

## How it was measured

The measure is #7365's `the_walk_points_no_body_reaches_on_eden_are_published` (`v2/crates/worldd/tests/eden.rs`),
run on facts exported from this template (`node v2/tools/import-eden/export/export.ts --map
content/worlds/eden/map.json`):

| | Before | After |
|---|---|---|
| Forms no body reaches | 367 | 5 |
| Kitchen counters a body cannot work at | 52 | 0 |
| Chairs a body cannot pull out | 29 | 0 |
| Chair seats whose stand point no body reaches | 23 | 0 |

Five forms remain, none of them a chair or a counter:
- `open` and `close` of `int-chapel`'s `window-1`, a window of the hall itself, has `no-place-to-stand`.
- `wipe` of `hillside-home-9/kitchen-table` has `no-place-to-stand`: the table stands against the kitchen's wall,
  so its side is in the wall.
- `open` and `close` of `eden-barn-1/barn-barrel-3` is `not-reached`. The barrel stands in the barn's corner, behind
  `barn-barrel-1`, `barn-barrel-2` and the pottery shelf, so no walk from the barn's door gets to it.

The 49 windows dropped to 1 as a side effect: the workbenches had stood in front of them.

The export's own overlap check (`overlap.solid`) passes for every new spot.
