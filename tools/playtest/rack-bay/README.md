# Rack building entries

`make-plan.mjs` produces an ordinary plan entry using the existing row generator:

```sh
node tools/playtest/rack-bay/make-plan.mjs two_bays
node tools/playtest/rack-bay/make-plan.mjs '{"baysLong":1,"baysWide":1,"levels":2,"plywood":true,"stair":false}'
```

The stack uses touching deck strips and 400 mm stepped ends, keeping the raise
crew clear of the adjacent row's frame posts.

The presets are `two_bays`, `stack`, `corridor`, `single_bay`, and `one_wall`.
Those historical maker presets retain their original bytes, including low-first
single-bay ordering. `V1_PRESETS.single_bay` explicitly authors
`beamLevels: ['high', 'low']`; this maker-only option must contain each level
exactly once and never becomes an entry field. To reproduce the current draft
single-bay entry through the CLI, pass its complete V1 description:

```sh
node tools/playtest/rack-bay/make-plan.mjs '{"kind":"mars:deck_single","baysLong":1,"baysWide":1,"levels":2,"plywood":true,"stair":false,"beamLevels":["high","low"]}'
```

The 25-place V1 recipe also uses high-first beams and maker-only
`completeBays: true`: finish the first bay's 13 places, then add the next
frame, high/low beams, joists and sheets. Its first-bay stock piles reuse the
passing single-bay preparation translated by 1448 mm. Historical presets and
old 25-place hashes remain explicit controls. This new revision is not yet a
completed 25-place build.

The joined runtime selects the committed V1 revision separately.
`levels: 2` means ground plus the existing 1.8 m deck. Other storey counts and
beam heights return a named unsupported reason; this tool does not implement
handing parts between floors. Slots state arrival order and joins. A standing
slot's `approach_mdeg` selects local minus-Z (omitted/0) or plus-Z (180000) for
its lay pose. The reverse adds a vertical half turn before the canonical lying
turn and requires the existing front-back symmetry; it does not turn a load
over. Authored final turns and connector names remain unchanged.

Save output under ignored scratch before checking it. Do not redirect onto an
existing kind entry: the generator reads the library before producing output.

```sh
node tools/playtest/rack-bay/make-plan.mjs single_bay > .local/single-plan.json
node tools/playtest/rack-bay/check-plan.mjs .local/single-plan.json
```

The checker accepts only kind entries or ignored local plans, rejects private
subtrees and credential names, and checks the requested and resolved paths.
Its isolated Cargo build, temporary files and fake-world directories stay under
`.local/5737-plan-check`. No server, model or persisted world is started.

The Rust executable uses the engine's entry reader, support commit guard,
bracing/hold rules, grip reach, raise trajectory, carry/load sweeps, feed and
crew movement rules, and ground cut/exit rules. It scans unfilled places in authored numbering and fills the first currently
admitted place, deferring places whose supports are missing. Every candidate
uses isolated state; refusals do not retain holders, obstacles or crew costs.
After each success the scan restarts; a full round without progress reports
the first refused place and reason. Crew counts include holders
retained for unbraced frames while the next part arrives. The output identifies
the rule families used and the per-place crew counts.

Each admitted arrival includes an incoming loaded-crew path from outside the
built footprint, checked with the world's load sweeps and crew movement rules.
The reported `incomingPath` endpoints are millimetres in the plan's frame.
The tool tries eight straight incoming candidates; failure to prove one returns
`carry.arrival-unproven` and does not claim that every possible turning route is
blocked. It does not choose a material yard.

This is an authoring check, not a completed live build. Activity scheduling and
live handoffs still require a served run. A successful
check still needs the served build cases and real-speed visual proof.

Run its geometry and refusal cases with:

```sh
node --test tools/playtest/rack-bay/plans.test.mjs tools/playtest/rack-bay/input-path.test.mjs
```

The joined-build entrypoint requires prebuilt engine programs, a replica package,
and the checker executable, all in ignored local storage. Build those before a
reserved recording window. It never compiles at startup:

```sh
node tools/playtest/rack-bay/first-build.mjs --case single_bay --crew 4 \
  --bin .local/artifacts/bin --pkg .local/artifacts/pkg \
  --observer .local/5737-plan-check/target/debug/plan-check \
  --artifact-pin .local/artifacts/manifest.json \
  --fixture-pin .local/artifacts/fixture-reader.json \
  --dir .local/joined-single
```

These artifact paths are illustrative; supply existing, source-pinned artifacts.
This example is an integration run without recording. Add `--record` to film the
ordinary articulated default humanoids. Their existing model and animation assets
must be available on the current page. No replacement BODY catalogue is required.
For an optional historical custom-BODY control, supply `--bodies <local catalogue
directory>` and `--body-presets <comma-separated names>` with a distinct admitted
BODY revision for every builder and the setup proposer. These presets retain their
normal admission and asset requirements; five different revisions are not a V1
build acceptance requirement.
Both film runtimes require `--browser-cache <ignored local browser cache>`. Install
only Playwright's full bundled Chromium before reserving the window:

```sh
PLAYWRIGHT_BROWSERS_PATH="$PWD/.local/film-browsers" node node_modules/playwright/cli.js install --no-shell chromium
```

Pass `--browser-cache .local/film-browsers` when launching. The runtime uses
`channel: 'chromium'` with an isolated temporary profile under its local output,
and records only WebGL availability and the backend category in
`browser-backend.json`. A native backend is not a quiet-machine or performance
proof; the complete take still requires the sampled machine gates.
Recordings require a coordinated quiet window, uncut real-time video at least
1280×720, and measured FPS in the result.

Setup creates every part and uses a separate proposer before measurement. Each
measured participant sends exactly one build join. Later samples only observe.
The observer retains the public baseline and incremental parts, verifies the
public boot's entry and catalogue fingerprints, and uses the native public
player plus existing structure and ground queries. Its escape anchor is the
setup actor's actual public pose outside the worksite. Missing physical fields,
unknown kind revisions and unresolved transfers remain unproved. The world's
body catalogue resolver supplies its documented absent-hash default; present
unknown hashes never receive a size fallback. Lawful holders or lowering waits
are not classified as stuck merely because time passes.

A completed plan is reported as passing only when every sampled physical check
is proved and no decided hard fault occurred. Public capture and detailed raw
results stay in the ignored run directory. They require publication checks and
media inspection before sharing. Tool fixture tests do not constitute a live
build or an uncut real-speed film.

For a smaller prerequisite check, `public-world-smoke.mjs` takes an unused local
output folder, prebuilt engine directory, replica package and observer executable.
It starts the ordinary zero-Soul bootstrap with a minimal body catalogue, births
one Soul and sends one walk. It captures actual public baseline/parts and verifies
them against the world's own boot, entry and catalogue fingerprints. It creates
no build activity and records no film. Output remains ignored local data.

```sh
node tools/playtest/rack-bay/public-world-smoke.mjs .local/observer-smoke \
  .local/artifacts/bin .local/artifacts/pkg \
  .local/5737-plan-check/target/debug/plan-check
```

`first-build.mjs --case focused_frame --crew 2 --artifact-pin <local manifest>`
prepares one frame with the existing ordinary page launcher and native history.
It also requires the existing `--dir`, `--bin`, `--pkg` and `--observer` inputs.
All build cases require the complete `--artifact-pin`, including non-focused
cases. Both build and follower page launches use an owned short ignored-local
alias and refuse startup when the launcher path cannot fit its limit.
This focused case is separate from the full-build acceptance. Recording still
requires a coordinated quiet window; omit `--record` for an integration check.

The local pin uses `format: rack-focused-artifacts/1`, `engineHead` and
`rendererHead` commit hashes, and `checkout` naming the prepared renderer
checkout. `engine` maps the six prebuilt executable basenames (including
`register-world`) to SHA256; `replica` maps `replica.js` and `replica_bg.wasm` to
SHA256. `renderer` maps every file in `apps/web/dist`, `v2/web/dist`,
`mars/viewer/dist/client` and `content/kinds` to SHA256. `frame` contains `file`
(an ignored local copy of the exact owner entry), `sha256`, and `sourceHead`
matching `engineHead`. Source identities must come from the artifact owners;
a checksum alone does not establish how a binary was built.

The focused frame preserves every owner-entry field and its original kind
identity, including the bearing kinds’ references to it. An older two-holder revision is refused. The one-place plan is
added before ordinary seeding alongside the pinned frame, so the actual public boot hashes their bytes.
The output retains the supplied pin, derived entry hashes, exact public capture,
world boot and native history. An absent catalogue remains the engine's explicit
boot contract; no replacement catalogue or history header is invented. Two
builders join once; the setup proposer stays separate. The tool observes ten
seconds after seating and requires a public one-holder state and history header.
These checks do not replace the native physical observer or the page/contact
review of the eventual uncut recording.

Physical verdict coverage is sampled public state, not continuous carried motion:
every complete baseline and atomic public Part is checked and its verdict retained.
Setup-prefix verdicts are saved separately, including a not-yet-born anchor. A
clean current-state gate and explicit measurement-start marker precede the first
builder join; all subsequent measured verdicts contribute to failure. Native
Structure support and ground escape checks cannot prove unsampled intermediate
states. At each committed snapshot, published paired contacts are checked by the
native carrier reach rule, using the admitted body class and native scene transforms.
Resting parts are checked against bodies with the native final-site occupancy rule
and body-class radius. Carried frames use the exact public activity `F_RIDES` row only after checking
the started carry, load/slot relation and contact records. Missing or malformed
fixed slots, rider offsets or contacts leave the observation unproved. No fixed
slot or zero offset is invented. Native transforms compose every ancestor. The salvaged log reader retains any `souls:landed-on` record, but this
engine source has no producer of that event: an empty landing list does not
prove no collision. Holder proximity is an observation, not an additional
failure rule. Full continuous carried
support/geometry coverage and live build acceptance remain unproved.

The legacy scripted `raise-check.mjs` requires `--bin`, `--pkg`, and
`--artifact-pin` just like the focused runtime. It uses only those prebuilt
artifacts and an owned short alias in the repository's ignored local storage;
startup refuses when no such alias fits the launcher's path limit.

`quiet-proof.mjs` supplies local evidence for a complete visible take. Reserve a
quiet no-build window first, then call `monitorQuietTake` with the prebuilt
capture command, its arguments and `deadlineMs` for that reservation. An optional
`AbortSignal` lets the caller cancel and request owned-child cleanup. The helper
samples before launch, during the child lifetime and after exit or cancellation;
it returns the samples, interval coverage and cleanup signal results. Save them
only under ignored local output. Process identities are local evidence and must
be removed from anything published.

The existing load-under-10 and reclaimable-memory-at-least-6-GB gate applies to
every sample. Any observed compiler executable invalidates the take, including an owned
compiler. The probe reads executable names only, never command arguments, and
discards executable paths. A build running through Node or another interpreter
or wrapper cannot be identified from that name alone. Its competing activity
is explicitly unattributed review evidence; the coordinated no-build reservation
remains necessary even when no compiler executable is seen. Failed probes and gaps make it unproved. An idle foreign world is
recorded without invalidating the take; all positive competing CPU remains
review evidence, including activity below the informational 50-percent hot flag.
`observed-invalid`, `unknown-unproved` and `needs-review` are the only decisions:
there is no automatic quiet verdict. Review must attribute competing activity
and confirm the reserved window actually excluded other lane builds. Process
snapshots and historical `ps` CPU percentages cannot prove continuous inactivity
between samples. Cleanup signals only the spawned child and descendants whose
identities were observed; a signal result is not proof that a process exited.
This helper does not reserve a window, regenerate artifacts or authorize a film.

### Explicit V1 build fixtures

`--case timber_shade --crew 4` selects the exact five-place
`content/kinds/construction/timber_shade.json` non-rack fixture through the same
V1 selector, prejoin fixture check and original-joins-only runtime. It preserves
the existing shade site's slots and materials and adds the ordinary build child.
Preparation reuses the served shade fixture's standing loose bents, rails 500 mm
outside their targets, and cloth under its target. The existing prejoin guard
checks all three loaded material entries. Manual shade tests and the older
helper-modified joined case do not prove execution of these exact fixture bytes.

The joined runtime's `--case single_bay`, `two_bays` and `partial_deck` select
exact 13-, 25- and 23-place entry bytes through `v1-build-plan.mjs`. This runtime
selection is separate from the maker CLI's historical `two_bays` preset. The
31-place `corridor` entry is pinned too and has authored corridor stock placement.
The preserved preparation-only composition used tooling at `b6b0d71dddaa1cefce556f34cbcbd2f39b533091`,
engine/client/page at `9ef019ea7def3080788cb86a666a18e5e7c9d65e`, and plan input at
`79937521c9e80e90c9ce8a1189ace68b27aba5a5`. It passed native preparation with
31 stock records/geometries, measurement-start checks and zero build joins.
Earlier failed setup attempts and RED source remain historical evidence.
This result neither proves joined construction nor executes the current head.

The single-bay, two-bay and partial-deck fixtures retain the existing creator placement operations,
filtering only the omitted stair and sheets. This establishes input/fixture
preservation, not stock-to-stock, footprint or approach clearance, nor that the
runner can reach and take these parts. The strict entry-defined empty-template
observer and its pre-join physical gate remain unchanged; their snapshot coverage
does not certify all of those exclusions. The corridor preparation proof covers
stock envelopes, plan footprint and initial local arrival; pickup, full-build
routing, support faces and joined construction remain unproved.
No nominal bounding-box packing or native-source observer fallback is supplied.

Before ordinary seeding the runtime copies the exact selected plan into the
ignored seed entries and records `plan-pin.json`. A differing same-named plan in
the pinned launcher checkout is refused, preventing that launcher's copy step
from silently replacing the selected revision. The runtime reads other kinds
from that pinned checkout. No standard entry is rewritten. Actual construction,
two repetitions per V1 case and films remain unproved.

The current draft single-bay revision is
`25b40358da65b4dfdf6399146e89ae2353ba07c4364900533e7a4f65f3443d1f`:
frames, high-left, high-right, low-left, low-right, then unchanged joists/sheets.
Its generated preparation is
`2976fdc72b4671fbe7da0a79ea75bc10af0a6ed1602027ca95ed7f66c5f4ce4f`,
with final sheet stock at `[1.5, 0, 9.107]`. These are the plan and preparation
used by the thirteen-place native PASS at
`48df80536cfc0999e4f5510f87b281cfe15a5417`, including the existing physical
audits and replay. This source composition retains that accepted engine source
unchanged; a current-page film and larger-family acceptance remain open.
The plan revision is unchanged, and conflicting launcher revisions remain refused.

The earlier preparation
`8795fa4c277867dcd28ab4459cc43887f21fbbf5a360347f5e066ee8837aeba6`
is preserved with the same plan at Task 1 checkpoint
`73ccb7695524df7a923bde222f962f3c3dc67af2`.

The native full case at `f8074bb0e45cc886e592204d32783bbdcbbafbf3`
reached 12/13, safely refusing the last sheet at 5027 mm against a 2829 mm limit.
Its journal SHA256 is
`fbb27332194e57abbd918ace15a34506ac617fe69a8931f5005e95a836dcd8dc`;
receipt SHA256 is
`7e07f586ad0f60caf3691e2a92eb7bc8c986511f1d31efe948482174d82e2ffc`.
The pushed checkpoint above changes only formatting after that native source.
That historical alignment did not execute its own head or prove 13/13 or a film.

Historical bytes and failures remain attributable to their original sources:
`8d346af11c4ed3f0fbdffa1fea6ebdfb765fabed` preserves low-first plan
`9cceac3e9c9e7c8141741105f305374f6138f17b3d4804d20807e4707d54c62b`
and preparation `1ddaaba21058151263efe091cccfb5024db2be2d741d85dbfce97b21a8b596e2`
(the 4/13 RED at native `a99b23182015c0c6a737144ceb60ba858d04bd7c`).
The faithful original-layout four-place case at `684f9a9fe6b469b405108d64957fb342dee43e2f`
remains RED at 3/4 with its 4064/3743 mm refusal. The low-first five-place case
at `a7cea2a92cc188c85678ed9463ab367904eb3ca2` remains RED after four seats,
refusing high-left with `part.feed-unborne` (2953 mm direct placement).
The first full observer RED at `f7dccc0020682f4a90d0c4ecdb4cc18ab235c45c`
also remains preserved. The historical maker payload and all other preset bytes
are checked separately; none of these failures is relabelled as a pass.

The preparation reader requires actual stock geometry, stock separation, fixed-geometry
clearance, public authority and flat supported ground. It records synthetic standing
arrival verdicts under `standingArrivalHypotheses`, including blocked reasons and
`executionProved: false`; those poses are not the controller's actual pickup and
rotated-foot raise lay. Only admitted native execution proves those paths. The
previous footprint and frame-approach refusals remain retained historical results.
