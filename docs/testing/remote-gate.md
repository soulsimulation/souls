# Remote gate

The release gate qualifies the full CPU test contract for a candidate: the steps CI already ran identically on the
exact commit come from that CI run ([CI evidence](#ci-evidence)), the rest run on [Modal](https://modal.com)
containers and are compared with a baseline, and it writes a receipt. Nothing runs locally except `git archive`, the
Modal client and read-only GitHub API calls. The gate
never merges, pushes or deploys. A release attaches its receipt; see [release](../release.md).

Requirements: `pip install modal && modal token new`, and a committed checkout (only committed files are shipped).
`remote-suite.sh` builds the image with Modal's image builder 2025.06 unless `MODAL_IMAGE_BUILDER_VERSION` is set;
current Modal clients refuse the older 2023.12 builder.

## The contract

| Step | Covers |
| --- | --- |
| V1 | workspace type checks |
| V2 | both web builds (root base and `/worlds/` base) |
| V3 | package test trees, native Mars engine, client CLI, launcher unit tests, harness self-tests, walk audit, bundle checks |
| V4 | web unit tests, including TSX |
| V5 | recursive server tests |
| V6 | fake-mind API scenarios: god, Souls, party, joins (Clerk and dev auth), two-Soul Mars and Little Martians |
| V7 | real-Chrome walks (GPU); run separately with `v7-walks.sh` |
| V8 | local production-history boots; never leaves the machine that holds the data |

`REQUIRED_STEPS` in `tools/test-harness/release-gate.mjs` is the exact list of step ids. V7 and V8 are excluded
from the CPU gate.

## CI evidence

Every PR, the merge queue and each push to `main` run CI's light legs on the exact commits, and the daily scheduled
run (06:23 UTC) and manual runs on `main` run every `ci.yml` job. A full gate (#1463) takes the fullest successful
`ci.yml` run whose head is exactly the candidate (`CI_EVENTS` order: `schedule` or `workflow_dispatch` on `main`, then
`push` to `main`, then `merge_group`; the last two run no `heavy: true` leg, so their evidence covers fewer steps; an
older push the queue covered, which ran `merge-group-covered` instead of the qualify jobs, defers to its merge-group
run, [CI on main](../testing.md#ci-window)) as evidence for the steps CI runs with the same command,
and runs only the rest on Modal. A step counts
as covered only when all of these hold (`CI_COVERED` and `ciEvidence` in `release-gate.mjs`):

- every CI job that runs it succeeded in that run, and the commit's `ci.yml` runs the step's command;
- the CI definitions it depends on are identical at the candidate and at the baseline, the live release: `ci.yml`
  (without comments and the `repo` and `smoke` jobs, which run no contract step), `.github/scripts/ci-scope.mjs`, and
  per step the `typecheck` or `test:client` script in `package.json`, `tools/test-harness/web-suite.sh` and
  `web-loader.mjs`, `.github/scripts/test-legs.mjs` (the launcher and web legs), or `.github/scripts/server-test-files.mjs`. The gate runs from the candidate's harness, so a
  candidate that weakens CI (`|| true`, `continue-on-error`, a test-name filter, an `echo` of the command) cannot have
  it counted; any change to these files since the baseline runs the affected steps on Modal for that release;
- each covered job's log has complete node test summaries, and every test it skipped or marked todo is in
  `quarantine.json` for the step. A skip passes CI, but the gate counts it as unproved, so an unquarantined one sends
  the step to Modal, whose comparison reports it.

A run that went green on a re-run of failed jobs counts (it ran at this sha); `ciEvidence.run.attempt` records it.
CI runs everything a covered step needs: the `launcher` job installs the gate's pinned restic for
`backup-restic.test.mjs` (x86_64 runners; elsewhere it skips and the step goes to Modal) and each `web-<n>` job builds the
root web app before its share of the web tests, as V2-build-root does in the gate. A harness test fails if `ci.yml` drifts from the
table.

| Step | Source | Why |
| --- | --- | --- |
| V1-types | CI `types-web` | same command, `pnpm typecheck` |
| V2-build-root | CI `types-web` | same web build |
| V3-client-cli | CI `client-cli` | same command, `pnpm test:client` |
| V3-launcher-unit | CI `launcher` | same command |
| V4-web | CI `web-0` … `web-2` | same script, `web-suite.sh`, each leg its share (`test-legs.mjs web`) |
| V5-server-full | CI `server-0` … `server-<SERVER_SHARDS-1>` and `latency` | the same recursive server inventory, sharded |
| V2-build-worlds | Modal | CI builds only the root base |
| V3-harness, V3-walk | Modal | no CI job runs them |
| V3-bundle | Modal | CI runs the budget comparison, not the bundle tests |
| V3-packages | Modal | CI's `pnpm -r test` does not run `protocol` and `engine-native` |
| V3-mars-engine | Modal | CI skips the full campus re-extraction |
| V6 (every scenario) | Modal | no CI job runs the scenarios |
| V7 | local, required | Playwright Chromium on a hardware GPU ([below](#v7-and-the-ship-receipt)) |

The Modal steps run with `--only` and are compared assertion by assertion with the baseline: removed assertions,
renames, new failures, skips and quarantine work as before. For the CI-covered steps a green CI means every test
passed and the log check above found no unquarantined skip or todo. A deleted or renamed test is not visible in a
green run; it is caught when the PR is made, by the [renames](#renames) check (#1462). Titles built at run time are
outside that check, so on the CI-covered steps their removal is not seen at release. From the 0.120.1 gate's step timings the Modal part is about 30 minutes (the longest
container: V3-walk 138 s, V3-mars-engine 578 s and the V6 scenarios about 840 s, plus image and install), against about
75 to 90 minutes for the whole contract; V5 alone was 46 minutes in its longest shard.

No usable evidence (no such run, not successful, another sha, a job that did not succeed, `--node 26`, a GitHub read
that fails) runs the full contract on Modal as before, with the reason in the receipt's `ciEvidence.reason`. Per step,
the reason a step was not covered is in `ciEvidence.notCovered`. `--no-ci-evidence` forces the full contract. Scoped
gates (`--scope auto`) and imports take no CI evidence. Reading CI needs `gh` authenticated for the repository
(`GH_TOKEN` in `gate.yml`).

## `release-gate.sh`

```sh
tools/test-harness/release-gate.sh <candidate-ref> [--baseline <ref>] [--out <dir>] [--node 22|26]
    [--scope full|auto] [--cache <dir> | --no-cache] [--dry-run]
    [--baseline-results <dir> [--candidate-results <dir>]] [--baseline-bundle-carry <cache-dir>] [--no-ci-evidence]
tools/test-harness/release-gate.sh cache-add <completed-run-dir> [--cache <dir>]
```

The gate pins the baseline (default `main`), the candidate and the invoking checkout's harness
(`tools/test-harness`). Both source archives get the identical committed harness. A dirty harness blocks. The gate
prints one `RELEASE_GATE` line and writes `receipt.json` to `--out` (default `.lane/release-gate/<timestamp>`). The
receipt holds source, harness, archive and quarantine hashes, actual Node and pnpm versions, raw-log hashes, and the
fixed, quarantined and new failures. It never overwrites an output directory that already holds a receipt.

- Exit 1: `blocked`.
- Exit 0: `pass`, `quarantined` (only known, listed failures; inspect them before shipping) or `not-gated`.
- `--dry-run` prints the plan (refs, scope, the CI evidence with covered and executed steps, cache hit or miss, Modal
  runs) without contacting Modal or writing.

The receipt keeps its format and verdict. A CI-evidence gate still has `scope.resolved: full` and `scope.steps` the
whole contract, and adds `scope.executed` (the Modal steps), `scope.ciCovered` and `ciEvidence` (run id, event, sha,
job conclusions, covered and not-covered steps). `ship-receipt.mjs` and ship.sh's preflight read it unchanged.

### Running it from GitHub Actions

`.github/workflows/gate.yml` runs the same command on a hosted runner with the repository's Modal secrets, so a gate
no longer needs the maintainer's terminal:

```sh
gh workflow run gate.yml -f sha=<full sha> [-f baseline=<ref>] [-f scope=auto] [-f dry_run=true]
```

With no `baseline`, it gates against the last release tag reachable from the candidate (`release-pin.mjs last`:
`git describe --tags --abbrev=0 --match 'v0.*' <sha>`), so a pinned candidate behind main compares with the release
it builds on. It shares release.yml's `release` concurrency group (one gate at a time), refuses a non-dry run once the day's runs of
both workflows reach `modal_gates_per_day` (PROOF-POLICY.yml), keeps the baseline cache across runs with
`actions/cache` keyed by baseline commit and Node version, and uploads `gate.log`, `receipt.json` and the last 200
lines of each Modal driver's log (`gate-driver.tail.txt`, also printed in the job log, Modal URLs removed) as the
`gate-<sha>` artifact. The cache is saved whatever the job's result, passed, blocked, failed or cancelled, whenever
the gate stored something new in it (the receipt's `cache.stored`): a fresh baseline that validated is stored even
when the candidate is blocked. If the job ends before the gate writes its receipt (cancelled, or the time limit), a
baseline side that finished is validated and stored with `release-gate.sh cache-add` first (#5817). A blocked gate also
writes `new-failures.txt` beside the receipt: each new failing test's TAP block from the candidate's step log (for a
V6 scenario, the log lines around its name), Modal URLs removed; it is in the artifact and decides nothing. Before a real run it fetches the two pinned campus inputs (`campus-assets.json`) from the public
asset CDN, checks bytes and sha256 and sets `CAMPUS_ASSETS_SRC`; without them `remote-suite.sh` exits 2 before
contacting Modal (#1303). It ships nothing; the ship step is tracked by #519.

### What blocks

- A failure not listed in `quarantine.json`, even one added to the list in the same change.
- Missing steps or logs, cancellations, timeouts (each V5 shard has a fixed time envelope).
- Changed skips or TODOs, removed baseline assertions (unless a reviewed [rename](#renames) is satisfied), test files
  that fail to load, dropped V6 scenarios. A test new since the baseline may skip or be TODO only when `quarantine.json`
  lists it with that status and a reason; the receipt then counts it as quarantined.

A blocked receipt never ships as is. When the maintainer accepts its removed assertions or unexpected skips, the release
owner records that in an [accepted-exceptions](../release.md#accepted-exceptions) file bound to the receipt's sha256;
the receipt itself is never edited, and new failures are never accepted.

Failures are identified by raw TAP leaf ids, so a second failure in an already failing file cannot hide.

### Quarantine

`tools/test-harness/quarantine.json` lists every retained failure, skip and TODO with its step, exact test id,
status, reason and owner. Add an entry only for a known, explained failure; remove it when the test is fixed (the
receipt reports it as fixed).

### Renames

`tools/test-harness/renames.json` lists reviewed renames and replacements of baseline assertions, with the same
discipline as the quarantine. Each entry has `step`, `from` (the baseline's test id exactly as the receipt prints it:
package prefix and ` > `-joined ancestors for a nested test, `\#` for a `#`), `to` (the replacement
id, or a list of ids when one assertion became several), `reason` and `pr` (`#<number>`). The gate validates it
strictly: a known step, never a V6 scenario step, non-empty fields and one entry per step and `from`.

A baseline id that is gone from the candidate counts as `renamed`, not removed, only when every `to` id is new (absent
from the baseline) and ran and passed in the candidate's same step. If a replacement is missing, failing, skipped or
TODO, or already ran in the baseline, the id stays under `removed` with `rename.notPassing` or `rename.inBaseline`
naming it, and the gate still blocks. Several old ids may name the same new replacement (tests merged into one). Anything unlisted blocks as before. The receipt lists
`renamed` and records `renamesSha256` beside `quarantineSha256`.

**Recorded removals (#5539).** A test deleted on purpose, with nothing replacing it (for example one that tests only the
old engine), gets an entry with `removed: true` in place of `to`, plus `step`, `from`, `reason` and `pr`. The reason is
required, so nothing disappears silently. The gate lists the id under `retired`, with its reason, and does not block on
it. The PR check accepts the entry as it accepts a rename.

**Declared in the PR (#1462).** CI's `repo` job runs `.github/scripts/gate-renames.mjs` on every pull request and merge
group. It reads the literal titles of `test()`, `it()`, `describe()`, `suite()` and `t.test()` in each changed test file
the gate runs (the step follows `one-validation.sh`), at the merge base and at the head. A title that is gone from its
step fails the check until `renames.json` at the head has an entry for that step whose `from` ends with it (a
V3-packages `from` starts with its package). A suite title that is gone needs entries for the tests under it. A test
that newly gets an unconditional `skip` or `todo` fails until `quarantine.json` lists it. Titles built at run time are
listed as unchecked; when a step's changed files build titles at run time at the head (a table loop that replaced
literal tests), the literal titles gone from the base are listed as unchecked too, since they may still run under the
same name. Replacement titles that no changed file declares are noted. Known limits: a test moved from one `describe`
to another keeps its last segment, so the check passes it and the gate reports the changed id at release; a regex
literal containing a quote or backtick can mislead the reader for that file. To check a branch locally:
`node .github/scripts/gate-renames.mjs --base origin/main`. The gate's own comparison stays the backstop.

Add an entry in the PR that renames or replaces the test, or when a gate reports the removal, citing the PR that made
it. An entry whose `from` still runs has no effect, and because a replacement must be absent from the baseline, an old
entry cannot later excuse deleting a test that happens to reuse its `from` name. `renames.json` executes nowhere: only
the driver reads it, to compare results. It is left out of the suite tree (`COMPARISON_ONLY`), so adding a rename keeps
the cached baseline.

### Scope

`--scope full` (default) runs the whole contract. Only full gates qualify a release or fill the cache.

`--scope auto` picks steps from `git diff --name-only <baseline> <candidate>` using `SCOPE_RULES`:

| Changed path | Steps |
| --- | --- |
| `apps/web/` | V1, V2, V3-bundle, V4 |
| `packages/` | V1, V3-packages, V3-mars-engine, V3-walk, V5 |
| `tools/world-launcher/` | V3-launcher-unit, V6 |
| `tools/client-eval/` | V3-client-cli |
| `tools/god-skill/` | V6 |
| `tools/body-authoring/` (the source of the pinned shared presets) | V5 |
| other `tools/`, `docs/`, root `*.md`, `LICENSE` | none |
| anything else (lockfile, `mars/`, `worlds/`, `vendor/`, `e2e/`, `.github/`, root files) | full contract |

If nothing maps to a step, the gate exits 0 with status `not-gated` and makes no Modal call. A scoped run executes
only its steps against the full baseline and never enters the cache.

### Baseline cache

The baseline is not re-run when the cache holds a validated run of it. The cache key is
`<baselineSha>-<suiteTree>-node<major>`. `suiteTree` hashes the `tools/test-harness` entries that execute inside the
containers, leaving out the driver-only files (`DRIVER_ONLY` in `release-gate.mjs`) and the files that only say how
results are compared (`COMPARISON_ONLY`: `renames.json`). A driver or renames change therefore does not invalidate
cached baselines; a change to anything the containers read, `quarantine.json` included, does. An entry stored under an
earlier suite-tree definition is still found when its own harness commit recomputes to the current suite tree (the
receipt marks it `legacyKey`). A hit requires unchanged file hashes and a complete, matching run. If the candidate
runs a different Node or pnpm version than the cached run, the baseline is re-run. A CI-evidence gate takes a cached
full run, else a cached run of exactly its executed steps (keyed `…-node<major>-only-<hash of the steps>`), else runs
the baseline once on those steps only; its passing candidate is cached under the steps key, never as a full run. A later gate that needs that sha as a full
baseline (no CI evidence, `--node 26`) or with other steps runs its baseline once. A miss runs the baseline once
beside the candidate and caches it when it validates. Every passing full gate caches its candidate, which becomes the
next gate's baseline once it is on `main`.

The cache directory comes from `--cache`, else `SIM_GATE_CACHE`, else `.lane/gate-cache` in the checkout.
`--no-cache` disables reads and writes. `cache-add <run-dir>` seeds the cache from a passed gate's `candidate`
directory or from a bare `remote-suite.sh` run, after validating the same identity an import requires.

### Imports

`--baseline-results <dir>` imports a completed baseline run (same harness tree, Node and pnpm, complete contract)
and runs only the candidate. Adding `--candidate-results <dir>` imports a completed pair, which must share the exact
harness commit, tree and archive. Runs restricted with `--server-files` or `--skip` never qualify a release.

## V7 and the ship receipt

From a clean checkout of the same candidate commit:

```sh
tools/test-harness/v7-walks.sh <out>-v7          # prints RELEASE_GATE_V7, writes v7-receipt.json
node tools/test-harness/ship-receipt.mjs <out>/receipt.json <out>-v7/v7-receipt.json   # writes ship-receipt.json
```

`v7-walks.sh` builds the web app (or installs prebuilt release bundles from `SIM_PREBUILT_WEB_ROOT`, verified by
the same checker the release uses). It needs a real GPU Chrome, the Mars web asset overlay in `.lane/mars-web`, and
free ports 5870–5879. It walks the existing worlds, a launcher-created world, the God modal, and the two approval
flows (approval link stays on top; in-window approval).

`ship-receipt.mjs` combines the two receipts. The result has the gate's status only when the V7 source equals the
gate's candidate, the V7 checkout was clean, every V7 check passed, the gate was not blocked and its scope was
`full`. Otherwise it is `blocked` (exit 1). It records both input hashes and the remaining exclusion (V8).

`--public <release-receipt.json>` also writes the release receipt, the one that may leave the machine (the release
workflow reads it, [release](../release.md#the-release-workflow)): shas, build id, statuses, counts, timestamps and the
sha256 of both raw receipts, nothing else. It is written only when it passes `tools/proof/publication.mjs`.

## `remote-suite.sh` (raw runner)

```sh
tools/test-harness/remote-suite.sh <outDir> [--ref HEAD] [--baseline-ref main|none] [--harness-ref HEAD]
    [--skip V7,V8] [--node 22] [--only <steps>] [--server-files "<files>"]
```

It ships `git archive <ref>` (plus the baseline for V4's failure-set comparison) and the committed harness to
`modal_suite.py`, which builds a `node:<version>-bookworm` image with pinned pnpm. Each container runs
`pnpm install --frozen-lockfile` and `one-validation.sh` with V7 and V8 skipped. Frozen fixtures also get a Git
object pack with exactly the historical source files they declare (`historical-inputs.mjs`). The archive has no
tags, so the latest `v*` release tag's client `SOURCES.json` is staged beside it as `release-sources.json`;
V3-launcher-unit reads it through `SOUL_RELEASE_SOURCES` to check that a changed frozen client file moved its
version. The ref's
`pnpm-lock.yaml` keys a prebuilt dependency layer, so an unchanged lockfile installs offline from it.

The steps run as groups in parallel containers (`GROUPS`, `LARGE`, `V5_SHARDS` in `modal_suite.py`): one larger
container for the builds and web tests, one task for the long serial steps and four shorter V5 tasks. The small
tasks keep one 4-CPU container for the serial steps and two 4-CPU containers for queued V5 tasks; the larger container
has its separate one-container cap. Increasing the task count does not increase simultaneous resources.
`merge()` rebuilds the serial output layout
and retains each group's preflight and assets diagnostics. A missing group or shard, a duplicated row, an unexpected
file collision or an inexact shard cover fails closed. V5 shards
are balanced by `v5-durations.json`; after large test changes, regenerate it from a run's
`out/groups/v5-*/V5-server-full-files.jsonl` and check the split with `node tools/test-harness/v5-shard.mjs`.
The V5 summary's seconds column reports the longest task, not elapsed time across queued waves; each task's
duration remains in its group summary, and the Modal log records the full run's elapsed time.

Results: `<outDir>/out/suite/SUMMARY.tsv` and one log per step, install logs in `<outDir>/out/`, per-group output in
`<outDir>/out/groups/<name>/`, the Modal client log in `<outDir>/modal.log`. The raw runner returns artifacts even
for failing assertions; use `release-gate.sh` to judge a release.

Useful bounded runs:

```sh
# install + preflight only
tools/test-harness/remote-suite.sh <out> --baseline-ref none --skip V1,V2,V3,V4,V5,V6,V7,V8
# reproduce specific server test files
tools/test-harness/remote-suite.sh <out> --server-files "src/foo.test.ts" --skip V1,V2,V3,V4,V6,V7,V8
```

Run V7 or V8 locally with `tools/test-harness/one-validation.sh <out> --skip V1,V2,V3,V4,V5,V6`.

Modal spend rules (one full gate per release head, cached baselines) are in
[modal policy](../process/modal-policy.md).
