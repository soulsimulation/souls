# Eden's walkways joined into one network (#6715)

The #6524 measure (`v2/tools/bench/tests/walkways.rs`) found Eden 2026's footpaths, piers and bridges in 12 separate
parts, 547 of its 1,000 walks between named outdoor places starting more than 8 m from any walkway, and 106 ways by
the walkway graph failing at a corner or join that was not on dry open ground. This plan fixes the content.

## What changes

`spec.json` holds every line, in metres (+x east, +z south):

- **22 walkways reshaped** (`moves`, by template name), each only where the measure's own test said a corner or a join
  was not on or by dry open ground (`Map::spot_near` within 1.5 m):
  - footpath ends that ran into a building or a shop row pulled back to the open ground in front of it (the abbey
    approach, the golf approach, the hill village lane, the quays under the old town's north arcade, and others), and
    corners that stood inside a building moved to the nearest dry ground beside it (the campsite lodge on the forest
    lane, an artists' studio on the artists' lane);
  - the campus quad's two paths turn round its fountain rather than through it, the garden lane ends at the dome's
    door rather than inside the dome, and the resort promenade passes north of the carousel that stands on it;
  - the canal quays stand 1.5 m (west) and 2.5 m (east) further from the canal, and the paths that met the canal and
    river bridges stop short of them, so each bridge is met at its dry end, not along its span over the water;
  - the lighthouse breakwater reaches the lighthouse's island (it stopped 5 m short, in the sea).
- **83 footpaths added** (`paths`, 2.38 km, 2 m gravel, as Eden's own trails): to each named outdoor area or
  landmark that had no walkway within 7 m (`to` names them), and to each walkway that was a part of its own
  (`walk-join-<walkway>`: the pontoons, the railway bed, the alpine paths). Each runs over dry open ground with at
  least 1.2 m to spare on either side, never over a bed, flower garden, reed bed, court, pitch, lawn or sand (they are
  drawn on the ground as a path is), and ends within 4 m of its place's middle, or as near as those allow. They were
  laid by a one-off planner (shortest ways over that ground, grown from the network one place at a time, nearest
  first) and are kept here as data.
- **Drawn as paths, not as junctions.** The page draws a footpath that ends on another as a junction: it stops at the
  other's edge and flares into it with 2.5 m corner fillets (`apps/web/src/gen-mesh/roads.mesh.ts`). A chain of short
  pieces, each starting where the last ended, or a stub a few metres long, drew as a cluster of blocky fillets. So a
  chain of pieces that runs on is one footpath (54 pieces joined into the ones they continue), and the allotments,
  where 15 stubs of 1 to 9 m reached the beds, have two lanes instead: one north to south between the west and middle
  blocks of beds, from the garden lane, and one east from it between the middle and east blocks. The garden lane now
  starts on the gate path, so it needs no 2 m link.

Left out: places a path on the open ground cannot reach (three courtyards closed inside their houses, the abbey's
cloister, the northern mountains, groves deep in woods) and places that are themselves a bed, a lawn or a pitch
larger than a path can stop beside within 8 m (the farm fields, the commons lawn, the football pitch, the middle
column of allotment beds, whose 1.3 m gaps take no path). They are why 9.2 % of the measure's walks still start more
than 8 m from a walkway.

## The two homes, and why the template is one

`build.mjs` writes the same lines to both, and is re-run whenever `spec.json` changes:

1. **`worlds/templates/eden-2026.json`**, one batch at its end (group `eden-6715-walkways`: `move` ops that reshape,
   `place` ops of `core/footpath@1`). Every new Eden is born from the template, and so are the facts the import and
   the measure read (`v2/tools/import-eden/export/export.ts`). Eden's walkways are read from those facts by the #6524
   measure now and by the walkway graph (#6576) next; a patch kept only beside the template would leave both measuring
   the old paths. A pier can only be reshaped here: its deck is baked from its line when the template is replayed,
   and a creator's edit cannot rebuild it.
2. **`batch.json`** (`souls-named-batch/1`), for an Eden already born from the template before this batch, applied by
   its creator through the world's own creator path. It places each new footpath as a thing laid along a line (its
   line, field 16, its width, 17, and the ribbon they make, 11, as `place --path` does), and removes each reshaped
   footpath and places it again as `<name>-joined` (a place finds a thing by its name, so under the old name it would
   read as already there). The lighthouse breakwater's end is not in it (above).

## Apply to a world born before this batch

On a local Eden (never production Eden without the owner's yes), in its creator's paired folder:

```sh
node ~/.souls/soul.mjs god apply-batch worlds/patches/eden-2026-walkways-20261207/batch.json --dry-run
node ~/.souls/soul.mjs god apply-batch worlds/patches/eden-2026-walkways-20261207/batch.json
```

A second run sends nothing (`already`).

## The measure, before and after

`node v2/tools/import-eden/export/export.ts`, then in the v2 folder:
`cargo test -p bench --release --test walkways -- --ignored --nocapture`.

| | before | after |
|---|---|---|
| walkways (footpaths, piers, bridges) | 64, 9, 4 | 147, 9, 4 |
| separate parts | 12 | 1 |
| walks starting more than 8 m from a walkway | 547 of 1,000 | 92 of 1,000 |
| an ask's start to the nearest walkway (median) | 9.5 m | 3.6 m |
| ways by the graph failing at a corner or join off dry open ground | 106 | 0 |
| walked metres on walkways, by the graph at the 1.25 bound | 13.0 % | 19.5 % |
| the same with no bound | 21.5 % | 59.4 % |
| widths from the line's own width (field 17) | 0 of 77 | 160 of 160 |
