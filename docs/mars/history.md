# Legacy Mars year scenes and component ids

The standalone Mars Lab loads the retained [campus JSON scenes](../../mars/viewer/public/engine) for 2020–2026.
The 2020–2025 scenes were made from the studio's kit scenes and the 2026 scene came from CAD. The legacy loader
`publishCampusYear` publishes the protected `mars-<year>` checkpoint. See [campus-scene.md](campus-scene.md)
for the extraction record and the [Mars world template](../../worlds/templates/mars-two.json) for Souls.

## Component id scheme

Layouts, plans and replays address components by `component_id`. Procedural pieces get
`${assembly}-${kind}-${hash}`, for example `chiba-rack-upright-fd5a230a`:

- `assembly`: the `assembly_id` of the owning `Kit.assembly` group;
- `kind`: slug of the definition name (`'12 foot orange beam'` → `12-foot-orange-beam`);
- `hash`: FNV-1a (8 hex) of `kind | placement`, where placement is the transform relative to the assembly group, position
  quantized to 0.05 m and rotation-matrix entries to 0.0175 (about 1°), rounded off-centre so authored decimals never sit
  on a boundary;
- two pieces with the same kind and quantized placement in one assembly get `-2`, `-3`, … in build order (the only
  order-dependent case).

Ids are assigned by `Kit.finalize()` after the scene is built; 2020 goes through the same `assignStableIds`. Adding,
removing or reordering other pieces never changes an id; moving a piece ~2.5 cm, rotating it ~1° or changing its kind or
assembly does.

**Pinned names.** `k.named(piece, 'entry-sign')` gives `component_id === '<assembly>-entry-sign'`, stable however the piece
moves. Names are slugged, unique per scene (duplicates throw) and assigned before hashed ids. Plans should reference pinned
names, or hashed ids captured from the exact revision they were validated against.

## Legacy layouts

`app/history/id-migration.json` maps every legacy build-order serial id to its stable id
(`years[year][assembly] = { start, ids }`, `null` for a removed piece). `validateLayout(data, baseline, stock, year, migration)`
(`lib/layout.ts`) rewrites legacy ids before validating; a legacy id with no live target logs a warning and that edit is
dropped. **Never regenerate the table**: the old build order no longer exists. When a scene edit changes a targeted id,
point the entry at its successor (an alias) or set it to `null`. The retained
[campus history tests](../../mars/viewer/engine/test/campus-history.test.ts) cover the published checkpoints.

## Historical re-seeding procedure

The scene generator, geometry checks and take-recording tools were retired in #6402. The
[pre-removal checkout](https://github.com/soulsimulation/souls/tree/3747c0576ef42f0d273123580cf85e2e23054cbe)
holds that workflow. It preserved IDs for untouched pieces, recorded aliases for changed pieces, and compared
the reconstruction checkpoint's `physicalHash` with the re-published year. Site bearing was stored separately
as `northAzimuthOffset`.

Generated builds use `yearBuildSetup(year, assembly, file, opts)` and `yearBuildHouseSetup(year, house, file, opts)`
(`engine/scenarios/year-build.ts`); whole-house runs are opt-in with `YEAR_BUILD_FULL=1`.
