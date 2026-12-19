#!/usr/bin/env node
// Picks the CI jobs a change needs, from the same path map the release gate uses (`release-gate.mjs --scope auto`).
//
//   node .github/scripts/ci-scope.mjs --base <ref|sha> [--head <ref|sha>] [--event <name>]   (or --files a,b,c for tests)
//
// The daily scheduled run on main and a manual run check everything, whatever changed: those are the full-scope runs the
// merge train reads as proof that main is green (mainCiState in merge-train.mjs). Pull request, merge_group and push
// runs (ci.yml only takes pushes to main) stay scoped to their paths (a merge group's diff is every PR in it).
// A diff confined to the low-risk paths (LOW_RISK: entry, content, form-rules, docs, changelog fragments) runs only
// their own tests; any other diff goes through the path map, where paths no rule names (root files, the lockfile, mars/,
// worlds/, vendor/, .github/ ...) run every job; docs and tools-only changes run none (ci-ok still reports). A changelog
// fragment beside other files selects nothing itself. The v2 legs each run on their own inputs (V2_PATHS).
// No diff, an unreadable one or an empty one runs every job. Writes `matrix`, `any`, `scope` and `smoke` to $GITHUB_OUTPUT.
// `smoke` (the browser local smoke, e2e/local-smoke.mjs) runs when apps/web, e2e, v2/ (the world's programs and page) or
// the start it uses (tools/playtest/arena/new-engine) change, or with no diff (#6564: no longer apps/server).
// `bundle` (the release bundle check, v2/tools/ops/release/bundle-check.sh) runs when BUNDLE_PATHS change, or with no
// diff; it is light, so the CI window does not defer it, and a head already green skips it.
//
// The CI window (docs/testing.md#ci-window): a pull request run does its heavy jobs (the qualify matrix and the smoke)
// whenever the PR is not a draft (--draft from the event), with no label, or when CI was requested for it by hand (--event request: `gh workflow run ci.yml --ref <branch> -f pr=<n>`, scoped by the PR's paths
// against main). Outside the window a run that selected heavy jobs is deferred: none run and ci-ok fails,
// so a skipped job never reads as a pass. A requested run whose head already has a green requested
// ci run (--green-at-head) has nothing left to do: no qualify leg, no smoke and no repo job (output `green`). `green --repo o/r --sha <sha> [--self <run id>] [--events a,b]` prints whether
// the head's newest ci run (of those events, when given) passed; it reads GH_TOKEN and needs no gh CLI.
// Pull request, merge_group and push runs never run the legs JOBS marks `heavy: true` (lightOnly): they run once a day
// in the scheduled full run on main, on a manual run, and before a release in the remote gate, not per change.
import { execFileSync } from 'node:child_process';
import { appendFileSync, readFileSync } from 'node:fs';
import { join, posix, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { REQUIRED_STEPS, scopeFor } from '../../tools/test-harness/release-gate.mjs';
import { TOOL_DIRS } from './tool-tests.mjs';
import { TEST_LEGS, legDurations, legTestFiles } from './test-legs.mjs';

// The qualify matrix. `steps` are the gate steps that make a job relevant, and the job runs the same command as that
// step in tools/test-harness/one-validation.sh (web: V4-web, launcher: V3-launcher-unit, client-cli: V3-client-cli);
// `assets` says whether the job pulls media first. Keep this list and the case block in ci.yml in step;
// ci-scope.test.mjs checks that every step the scope map can select has a job.
// `heavy: true` sends the job to the self-hosted pool CI_HEAVY_RUNNER when that variable is set (runnerFor, ci.yml's
// qualify runs-on): the legs whose hosted median is over about 8 minutes. The short legs stay on ubuntu-latest, so one
// run uses both pools at once (docs/testing.md#self-hosted-runners).
/** v2/tools/ci.sh's legs: lints and every package's tests but sim's and worldd's; sim's tests; worldd's tests but
 * tests/edit_served.rs and the long files (ci.sh WORLDD_LONG); those long files (about 16 minutes on 7 Dec: with them
 * the worldd leg's tests took 30, #6793); tests/edit_served.rs on its own (about 23 minutes on 29 Nov, so worldd's tests
 * in one job ran into the v2 jobs' 45-minute limit); the WASM build against the native answers; the client and page
 * tests against the built binaries. */
export const V2_LEGS = ['rust', 'sim', 'worldd', 'worldd-long', 'worldd-edit', 'wasm', 'client'];

/** What each v2 leg reads, so a change runs only the legs it can affect (when in doubt, a path runs the leg).
 * Every leg: the Rust workspace (v2/crates, v2/tools, the files at v2/'s root, any v2 folder not named below) and the
 * content the Rust tests and the served world load (content/kinds, moves, worlds). On top of that:
 * rust: its node steps import the pinned client and the page (tools/origin, web/src/home); sim: the hatch step runs
 * web/src/hatch; wasm: tools/facts reads the pinned client's history (client/test/compat/pinned/source.mjs); client:
 * the client and page steps and the served e2e. v2/docs is read by no leg (#7364: the pinned client carries its own
 * docs/site/mcp.md; the old copy in this repository that read this one is gone).
 * Files outside v2/ and content/ that a few v2 tests import (tools/world-launcher/soul) select no leg, as before; the daily full run on main runs every leg. */
const V2_EVERY = String.raw`v2/(?!(?:client|web|docs)/)|content/(?:kinds|moves|worlds)/`;
const v2Paths = extra => new RegExp(`^(?:${V2_EVERY}${extra ? `|${extra}` : ''})`);
// The client pin (v2/client/release.json, K36b #6094, with the kit it carries) names a `soul` release, which the pick-up
// job checks (PICKUP_PATHS). The client leg walks the pinned release against this checkout's world (#6399), so a pin
// runs it too (#7969: a pin once merged with its walk unrun); the other legs never read the pin.
// rust and sim also read the Soul Actions cases (packages/form-rules/cases): replica's rules and who-may tests and
// sim's who-may test check each case on the Rust rules (#6364).
const FORM_CASES = String.raw`packages/form-rules/cases/`;
export const V2_PATHS = {
  // rust also builds the entries runner and runs its tests (tools/entry/v2, v2.mjs and v2-runner.test.mjs; #7672).
  rust: v2Paths(String.raw`v2/(?:client/(?!release\.json$)|web/)|${FORM_CASES}|tools/entry/v2`),
  sim: v2Paths(String.raw`v2/web/src/hatch/|${FORM_CASES}`),
  worldd: v2Paths(''),
  'worldd-long': v2Paths(''),
  'worldd-edit': v2Paths(''),
  wasm: v2Paths(String.raw`v2/client/test/compat/pinned/source\.mjs$`),
  // client also applies the Eden showcase plans to current Eden (ci.sh showcase-plans, #7058): Eden's template and the plans
  client: v2Paths(String.raw`v2/(?:client/|web/)|worlds/(?:templates/eden-2026\.json$|patches/eden-2026-showcase-)`),
};
/** What the pick-up job reads: the pin, the pick-up, K43's switch and the served addresses it uses, and the
 * compatibility tests against released clients (docs/design/soul-repository.md, section 6). */
/** What the ops-tools job tests (#6362): the release tools, the runner setup, v2's release and proxy tools, the world
 * kit's pack, and the release and kit workflows; the connector's install, its unit and the client pin (0.159). */
export const OPS_PATHS = /^(?:tools\/release\/|tools\/ci\/|tools\/kit\/|v2\/tools\/ops\/(?:release|proxy|tests)\/|v2\/tools\/ops\/(?:install\.sh|units\/souls-mcp\.service)$|v2\/client\/release\.json$|\.github\/workflows\/(?:release(?:-v2)?|kit)\.yml$)/;
export const PICKUP_PATHS = /^v2\/client\/(?:release\.json$|pin(?:\.test)?\.mjs$|test\/compat\/|served\/(?:switch|serve)\.mjs$)/;

export const JOBS = [
  // paths: a baseline or budget change is tools-only, so no step selects it, and this job is what compares it (#1117).
  { name: 'types-web', kind: 'types-web', light: true, assets: true, steps: ['V1-types', 'V2-build-root', 'V2-build-worlds', 'V3-bundle'], paths: /^tools\/test-harness\/bundle-budget\// },
  { name: 'packages', kind: 'packages', assets: true, heavy: true, steps: ['V3-packages', 'V3-walk'] },
  // V4-web in TEST_LEGS.web.legs duration-balanced legs (test-legs.mjs, #8363): one job ran 14 to 18 minutes of its 20.
  ...Array.from({ length: TEST_LEGS.web.legs }, (_, shard) => ({ name: `web-${shard}`, kind: 'web', shard, light: true, assets: true, steps: ['V4-web'] })),
  // V3-launcher-unit in TEST_LEGS.launcher.legs duration-balanced legs (test-legs.mjs), each file one at a time as before.
  ...Array.from({ length: TEST_LEGS.launcher.legs }, (_, shard) => ({ name: `launcher-${shard}`, kind: 'launcher', shard, assets: true, heavy: true, steps: ['V3-launcher-unit'] })),
  // #6362: the launcher's light leg, on every change under tools/world-launcher (and every full-scope diff), so a pull
  // request that changes the launcher or the sign-in glue runs its tests: the files launcherFastFiles picks. `within`:
  // a run that keeps the launcher legs (the daily, manual and requested runs) runs those instead (lightOnly).
  { name: 'launcher-fast', kind: 'launcher-fast', light: true, within: 'launcher', assets: true, steps: [], paths: /^tools\/world-launcher\// },
  // #6362: the release and operations tools' own tests, when they or the release workflows change, and in the full runs.
  { name: 'ops-tools', kind: 'ops-tools', light: true, assets: false, steps: [], paths: OPS_PATHS },
  { name: 'client-cli', kind: 'client-cli', light: true, assets: true, steps: ['V3-client-cli'] },
  // V3-mars-engine (`pnpm test:mars`): the page imports the renderer's engine modules under mars/viewer/engine. Picked by
  // apps/web (the scope map) and mars/ (unmapped: every job), and in the full runs. Never heavy: as the native leg it
  // replaces (#1162), its camera budgets are wall time, which a shared host under load misses.
  { name: 'mars-engine', kind: 'mars-engine', assets: true, steps: ['V3-mars-engine'] },
  // Also no gate step (#1111). soul-trace drives the thin CLI in tools/world-launcher/soul. It runs the tools' own tests
  // too (tool-tests.mjs, #8840); one holds docs/site/client to the client the pin names, so the pin picks it.
  { name: 'soul-tools', kind: 'soul-tools', light: true, assets: false, steps: [], paths: new RegExp(String.raw`^(?:(?:tools/(?:soul-runtime|soul-trace|world-launcher/soul|physical-manifest)|content|packages/form-rules|docs/site/client|${TOOL_DIRS.join('|')})/|docs/design/physical-coordination-manifest\.json$|v2/client/release\.json$)`) },
  // The kinds' case files (packages/form-rules/cases) and the entry gates that run them (tools/entry): only when a kind,
  // an activity's short file (content/activities, #6478), a case, the form rules or the entry tools change (`pathsOnly`:
  // full scope on a pull request, merge group or push never adds it), and in the daily full run on main.
  { name: 'kinds', kind: 'kinds', light: true, assets: false, steps: [], pathsOnly: true, paths: /^(content\/kinds|content\/activities|packages\/form-rules|tools\/entry)\// },
  // tools/playtest's own unit tests (#6669; .github/scripts/playtest-tests.mjs): `pathsOnly`, so only a change under
  // tools/playtest (or the list itself) and the daily full run add it. The slow ones run in playtest-nightly below. It
  // also runs the media tools' tests (MEDIA), which need its ffmpeg or models, so a change to their folders adds it (#7684),
  // and the proof tools' page-reading tests (BROWSER), which need the Chromium it installs (#6497).
  { name: 'playtest', kind: 'playtest', light: true, assets: true, steps: [], pathsOnly: true, paths: /^(tools\/playtest\/|tools\/(camera-reel|cdn|launch-video|mars-fidelity|mesh-floors|recording-meta|stream)\/|tools\/proof\/clip-(meta|privacy)|\.github\/scripts\/playtest-tests\.mjs$)/ },
  // The playtest tests over a minute each (NIGHTLY in playtest-tests.mjs): only the daily and manual full runs.
  { name: 'playtest-nightly', kind: 'playtest-nightly', light: true, assets: true, steps: [], fullOnly: true },
  // tools/floaters (#8771): its own npm package, outside the pnpm workspace, so no other job installs its lock file.
  // `pathsOnly`: only a change in the folder and the full runs.
  { name: 'floaters', kind: 'floaters', light: true, assets: false, steps: [], pathsOnly: true, paths: /^tools\/floaters\// },
  // Engine v2 (#2635, K15 #2637): no gate step (v2/ is scope `none`), picked by its own paths. It builds and tests the
  // Rust workspace with v2/tools/ci.sh, on the toolchain v2/rust-toolchain.toml pins, without the pnpm install, in
  // V2_LEGS parallel legs (`ci.sh <leg>`): together the same checks as one `ci.sh` run, in about half the wall time.
  // Each leg by its own inputs (V2_PATHS): a client or page change skips the sim, worldd and WASM legs.
  ...V2_LEGS.map(leg => ({ name: `v2-${leg}`, kind: 'v2', leg, assets: false, steps: [], paths: V2_PATHS[leg] })),
  // The pick-up check (K36b #6094): the `soul` release the pin names, fetched and checked by hash, its kit's protocol
  // the world's, and the compatibility tests with it. No Rust build. `pathsOnly`: only its own paths and the full runs.
  { name: 'pickup', kind: 'pickup', light: true, assets: false, steps: [], pathsOnly: true, paths: PICKUP_PATHS },
  // The decoder tests (#5744): the two tests that read a built replica WASM package (SOULS_REPLICA_PKG), the launcher's
  // pinned editKinds decoder and the page's K41 edit batch. The job builds the package and fails if either skips.
  // `pathsOnly`: only the replica crate, the lockfile and the two tests' own files select it, and the full runs.
  { name: 'decoder', kind: 'decoder', light: true, assets: false, steps: [], pathsOnly: true, paths: /^(v2\/crates\/replica\/|v2\/Cargo\.lock$|tools\/world-launcher\/canonical-appearance|apps\/web\/src\/v2-engine\/creator-build)/ },
  // worldd's nightly tests (`ci.sh worldd-nightly`: the real-grips step-out, about 15 minutes), on
  // their own runner so neither they nor tests/edit_served.rs (about 23 minutes, v2-worldd-edit) runs into the v2 jobs'
  // 45-minute limit. `fullOnly`: no diff selects it, and only the daily and manual full runs (FULL_EVENTS) run it, the
  // runs where ci.sh runs those tests.
  { name: 'v2-worldd-nightly', kind: 'v2', leg: 'worldd-nightly', assets: false, steps: [], fullOnly: true },
  // worldd's served slot exits (`ci.sh worldd-slots`: tests/slot_exits.rs's ignored tests, one at a time, about 14
  // minutes), full runs only like the nightly leg: on the worldd leg they took it past its 45-minute limit on 7 Dec (#6793).
  { name: 'v2-worldd-slots', kind: 'v2', leg: 'worldd-slots', assets: false, steps: [], fullOnly: true },
  // The rack tests set aside from the blocking set (`ci.sh worldd-rack`: `#[ignore = "rack: ..."]`, a3 and a4 on 7 Dec,
  // #6397), full runs only. `report`: ci.yml lets the job fail and ci-ok does not count it, and the nightly report names
  // no failure of it (REPORT_ONLY in nightly-report.mjs); each test's result is a line in the run's summary.
  { name: 'v2-worldd-rack', kind: 'v2', leg: 'worldd-rack', assets: false, steps: [], fullOnly: true, report: true },
  // The tests that read a world's exported facts file (#6365: `ci.sh facts-sim-<k>`, `facts-worldd-<k>`, sim's in two
  // parts and worldd's in seven, and `facts-tools` for the tools' crates (#7648), so each leg keeps about 15 minutes under the 45-minute limit), each on its own runner. `pnpm`: the leg
  // exports the facts with the workspace's packages, so it runs the install the v2 legs skip.
  ...['sim-0', 'sim-1', ...[0, 1, 2, 3, 4, 5, 6].map(k => `worldd-${k}`), 'tools'].map(p => ({ name: `v2-facts-${p}`, kind: 'v2', leg: `facts-${p}`, pnpm: true, assets: false, steps: [], fullOnly: true })),
];

/** The runner a qualify job gets, as ci.yml's runs-on computes it: a heavy job goes to CI_HEAVY_RUNNER (one label, or a
 * JSON array of labels) when it is set; a `light` job (short, no wall-time budget) goes to CI_LIGHT_RUNNER when that is
 * set; every other job goes to ubuntu-latest. */
export function runnerFor(job, heavyRunner = '', lightRunner = '') {
  const pool = job.heavy ? heavyRunner : job.light ? lightRunner : '';
  if (!pool) return 'ubuntu-latest';
  return pool.startsWith('[') ? JSON.parse(pool) : pool;
}

/** Events whose runs leave the `heavy: true` legs to the daily full run (Gene, 18 Nov: startup mode, merge no slower than
 * lanes implement). The scheduled run on main (06:23 UTC) and manual runs check every job (FULL_EVENTS), and the remote
 * gate runs everything before a release (docs/testing.md#ci-window). Scheduled, manual and requested runs keep them. */
export const LIGHT_EVENTS = ['pull_request', 'merge_group', 'push'];

/** The jobs a run of `event` does itself (`include`), and the names of the heavy legs it leaves to the daily run. */
export function lightOnly(include, event) {
  if (!LIGHT_EVENTS.includes(event)) return { include: include.filter(j => !j.within || !include.some(h => h.kind === j.within)), daily: [] };
  return { include: include.filter(j => !j.heavy), daily: include.filter(j => j.heavy).map(j => j.name) };
}

/** The jobs a run of `event` does, less the `fullOnly` ones unless it is a full run (FULL_EVENTS): a pull request with
 * no usable base checks every job too, but its run would find nothing to do on a full-only leg. */
export const fullOnly = (include, event) => FULL_EVENTS.includes(event) ? include : include.filter(j => !j.fullOnly);

const relevant = (job, steps) => job.steps.some(s => steps.some(step => s.endsWith('-') ? step.startsWith(s) : step === s));

const strip = ({ steps, paths, pathsOnly, ...job }) => job;
/** launcher-fast's matrix entry carries its files (`tests`, space-separated), picked from the change. */
const withTests = files => job => job.kind === 'launcher-fast' ? { ...job, tests: launcherFastFiles(files).join(' ') } : job;

/** The low-risk paths: a change confined to them (every file) needs no browser smoke, walk or bundle job. Exact
 * prefixes, plus Markdown at the root other than the agent rules. Nothing in the packages the walk audits or the e2e
 * reads them; the readers outside them are the entry and form-rules tests and card-search.test.mjs, which the
 * soul-tools job runs (ci.yml), and apps/web, which imports packages/form-rules/src (LOW_RISK_WEB). */
export const LOW_RISK = /^(?:tools\/entry|content\/(?:kinds|asks|moves|activities)|packages\/form-rules|docs|changes)\//;
const LOW_RISK_ROOT = file => /^[^/]+\.md$/.test(file) && !['AGENTS.md', 'CLAUDE.md'].includes(file);
export const lowRisk = files => Array.isArray(files) && files.length > 0 && files.every(f => LOW_RISK.test(f) || LOW_RISK_ROOT(f));
/** apps/web/src/gen-mesh/vocab-look.ts imports packages/form-rules/src/looks.ts: a change there keeps the web
 * typecheck, build and bundle comparison (types-web) and the web unit suite. */
export const LOW_RISK_WEB = /^packages\/form-rules\/src\//;

/** Changelog fragments (changes/README.md). */
export const FRAGMENT = /^changes\//;

/** The jobs a diff needs. No diff (null: no usable base, or an unreadable one) and an empty diff run every job. A diff
 * confined to the low-risk paths runs only the jobs their own `paths` pick (soul-tools, the v2 legs for
 * content/kinds and moves) and, for form-rules source, the web jobs; any other diff is picked by the release gate's path
 * map, where an unmapped path (the lockfile, .github, content/ outside the low-risk folders ...) runs every job. */
export function jobsFor(all, reason = all === null ? 'no usable base' : 'an empty diff') {
  if (!all?.length) return { scope: 'full', steps: [...REQUIRED_STEPS], include: JOBS.map(strip).map(withTests(all)), diff: { reason } };
  // A changelog fragment beside code selects nothing itself (the repo job checks fragments on every run); left in, the
  // gate's map reads changes/ as unmapped and every PR with a fragment ran every job.
  const files = all.some(f => !FRAGMENT.test(f)) ? all.filter(f => !FRAGMENT.test(f)) : all;
  if (lowRisk(files)) {
    const web = files.some(f => LOW_RISK_WEB.test(f)) ? ['types-web', 'web'] : [];
    const include = JOBS.filter(job => web.includes(job.kind) || files.some(f => job.paths?.test(f))).map(strip).map(withTests(files));
    return { scope: include.length ? 'low-risk' : 'none', steps: [], include, diff: { files: files.length, lowRisk: true } };
  }
  const scope = scopeFor(files);
  const byPaths = job => files.some(f => job.paths?.test(f));
  const include = JOBS.filter(job => job.pathsOnly ? byPaths(job) : !job.fullOnly && (scope.resolved === 'full' || relevant(job, scope.steps) || byPaths(job)));
  return { scope: scope.resolved, steps: scope.steps, include: include.map(strip).map(withTests(files)), diff: scope.diff };
}

/** The local smoke job: changes under apps/web, e2e, v2 or the new-engine start; no diff or an empty one runs it too. */
export const SMOKE_PATHS = /^(apps\/web|e2e|v2|tools\/playtest\/arena\/new-engine)\//;
export const smokeFor = files => !files?.length || files.some(f => SMOKE_PATHS.test(f));

/** The release bundle check (#6367: release.sh bundle with the release's own install, no cargo): changes to what the
 *  bundle reads or installs, the release scripts and workflows; no diff or an empty one runs it too. */
export const BUNDLE_PATHS = /^(?:v2\/client\/|packages\/|v2\/tools\/ops\/|v2\/tools\/origin\/|v2\/tools\/import-body\/|v2\/web\/package(?:-lock)?\.json$|tools\/world-launcher\/(?:canonical-appearance|world-machines|owner-overview-data)\.mjs$|tools\/world-launcher\/deploy\/|tools\/lib\/|worlds\/templates\/|\.github\/workflows\/(?:release|release-v2|ci)\.yml$|package\.json$|pnpm-(?:lock|workspace)\.yaml$)/;
export const bundleFor = files => !files?.length || files.some(f => BUNDLE_PATHS.test(f));

/** Events whose runs check everything regardless of the changed paths. */
export const FULL_EVENTS = ['schedule', 'workflow_dispatch'];

/** launcher-fast (#6362): every launcher test file measured under FAST_SECONDS (test-leg-durations.json), the
 * LAUNCHER_NAMED ones, and any launcher test file the change touches, itself or through its source of the same name
 * (x.mjs brings x.test.mjs). An unmeasured file can be slow: it runs here only when the change touches it, and the
 * daily run measures it. The files are the launcher legs' own (test-legs.mjs), so a deleted file is never named. */
export const FAST_SECONDS = 10;
export const LAUNCHER_NAMED = ['launcher.test.mjs', 'cutover.test.mjs', 'create-new-engine.test.mjs'];
const ROOT = fileURLToPath(new URL('../../', import.meta.url));
export function launcherFastFiles(changed, { files = legTestFiles('launcher', ROOT), seconds = legDurations('launcher'), base = TEST_LEGS.launcher.base } = {}) {
  const touched = new Set((changed ?? []).map(f => f.endsWith('.test.mjs') ? f : f.replace(/\.mjs$/, '.test.mjs')));
  return files.filter(f => seconds[f.slice(base.length)] < FAST_SECONDS || LAUNCHER_NAMED.includes(f.slice(base.length)) || touched.has(f));
}

/** What no check reads, so `unscoped` leaves it out: Markdown, docs, changelog fragments and images. */
export const UNCHECKED = /\.md$|^docs\/|^changes\/|\.(?:png|jpe?g|gif|webp|avif|svg|ico)$/i;
/** The tool tests the repo job runs (ci.yml) outside .github/ (which every job reads): each covers its source too. */
export const REPO_TESTS = ['tools/assets/manifest.test.mjs', 'tools/assets/mars-web.test.mjs', 'tools/test-harness/browser-channel.test.mjs',
  'tools/proof/tier.test.mjs', 'tools/proof/gate.test.mjs', 'tools/proof/acceptance.test.mjs', 'tools/proof/upload.test.mjs',
  'tools/coordinator/status.test.mjs', 'tools/changelog/compile.test.mjs', 'tools/playtest/conference/owned-seats.test.mjs', 'e2e/local-smoke.test.mjs',
  'tools/speed/intent.test.mjs', 'tools/speed/texture-storage.test.mjs', 'tools/speed/profile-arrival.test.mjs', 'tools/first-day/first-day.test.mjs',
  'tools/first-day/break.test.mjs', 'tools/worlds/purpose.test.mjs', 'tools/test-harness/e2e-controls/controls.test.mjs',
  'v2/tools/ops/runbook-check.test.mjs'];
/** The sources a repo test imports from its own folder (`from './x.mjs'`, or data `from './x.json'`): it checks them too (#6679: first-day.test.mjs
 * tests report.mjs and script.mjs, which were called checked by nothing). */
export function repoTestImports(t, read = (f) => readFileSync(join(ROOT, f), 'utf8')) {
  let text = ''; try { text = read(t); } catch { return []; }
  return [...text.matchAll(/from '\.\/([\w.-]+\.(?:mjs|json))'/g)].map((m) => `${posix.dirname(t)}/${m[1]}`);
}
const repoChecks = f => REPO_TESTS.includes(f) || REPO_TESTS.includes(f.replace(/\.mjs$/, '.test.mjs')) || REPO_TESTS.some(t => repoTestImports(t).includes(f));
/** `unscoped` (#6362): the changed files that no job a run of `event` does checks: no qualify job (heavy legs left to the
 * daily run do not count), not the smoke and not the repo job's tests. ci-ok prints them, and fails when there are
 * some and no qualify job or smoke ran. No diff means a full run: nothing is unscoped. A file the diff deletes
 * (`deleted`, from `deletedFiles`) has nothing left to check, so it is never unscoped. */
export function unscopedFiles(files, event, deleted = []) {
  if (!files?.length) return [];
  const checked = f => smokeFor([f]) || bundleFor([f]) || repoChecks(f) || lightOnly(fullOnly(jobsFor([f]).include, event), event).include.length > 0;
  return files.filter(f => !UNCHECKED.test(f) && !deleted.includes(f) && !checked(f));
}

/** Whether a run may do heavy work. Only pull_request runs are windowed, and only a draft's window is closed: every push to
 * a ready PR runs its jobs, with no label (0.132, F1). A requested run is open by definition. */
export function windowFor({ event, draft = false }) {
  if (event === 'request') return { open: true, why: 'requested for this PR' };
  if (event !== 'pull_request') return { open: true, why: `${event} runs are not windowed` };
  return draft ? { open: false, why: 'the PR is a draft' } : { open: true, why: 'a ready PR' };
}

/** Applies the window to a plan: closed with heavy work selected defers it all; nothing selected is never deferred. */
export function windowed({ include, smoke }, win, { greenAtHead = false } = {}) {
  if (win.open && greenAtHead) return { include: [], smoke: false, deferred: false, green: true, why: 'a ci run at this head already passed' };
  if (win.open || (!include.length && !smoke)) return { include, smoke, deferred: false, why: win.why };
  return { include: [], smoke: false, deferred: true, why: win.why };
}

/** The head's newest ci run (other than `self`, and of `events` when given) concluded success, and no newer one is
 * still running. A requested run reads only other requested runs: a pull_request run at the head left its heavy legs
 * to the daily run (lightOnly), so its pass says nothing about them. */
export function greenAtHead(runs = [], self = null, events = []) {
  const others = runs.filter(r => String(r.id) !== String(self ?? '') && !['cancelled', 'skipped'].includes(r.conclusion)
    && (!events.length || events.includes(r.event))).sort((a, b) => b.id - a.id);
  return others[0]?.status === 'completed' && others[0].conclusion === 'success';
}

const AGGREGATE_STEP = 'Run echo "scope=$SCOPE repo=$REPO qualify=$QUALIFY jobs_selected=$ANY smoke=$SMOKE smoke_selected=$SMOKE_SELECTED green_at_head=$GREEN"';
const RECEIPT_LOOKUP_LIMIT = 8;

function completeJobs(run, evidence, sha) {
  const jobs = evidence?.jobs;
  if (!Array.isArray(jobs) || !Number.isInteger(evidence.total_count) || evidence.total_count !== jobs.length
    || !jobs.length || jobs.length > 100 || new Set(jobs.map(j => j.name)).size !== jobs.length) return null;
  if (jobs.some(j => j.run_id !== run.id || j.head_sha !== sha || j.status !== 'completed'
    || !Array.isArray(j.steps) || (j.conclusion === 'success' && !j.steps.length)
    || j.steps.some(s => s.status !== 'completed'))) return null;
  return jobs;
}

/** Only this workflow's five-job closed-window shape proves deferral, without downloading logs. */
export function deferredOnly(run, evidence, sha) {
  const jobs = completeJobs(run, evidence, sha);
  if (!jobs || run.event !== 'pull_request' || run.conclusion !== 'failure' || jobs.length !== 5
    || jobs.map(j => j.name).sort().join(',') !== 'ci-ok,matrix.name,repo,scope,smoke') return false;
  for (const job of jobs) {
    if (['scope', 'repo'].includes(job.name)) {
      if (job.conclusion !== 'success' || job.steps.some(s => !['success', 'skipped'].includes(s.conclusion))) return false;
    } else if (['matrix.name', 'smoke'].includes(job.name)) {
      if (job.conclusion !== 'skipped' || job.steps.length) return false;
    } else {
      const expected = new Map([['Set up job', 'success'], ['Full CI deferred', 'failure'], [AGGREGATE_STEP, 'skipped'], ['Complete job', 'success']]);
      if (job.conclusion !== 'failure' || job.steps.length !== expected.size
        || new Set(job.steps.map(s => s.name)).size !== expected.size
        || job.steps.some(s => expected.get(s.name) !== s.conclusion)) return false;
    }
  }
  return true;
}

function qualifiedSuccess(run, evidence, sha) {
  const jobs = completeJobs(run, evidence, sha);
  return !!jobs && run.conclusion === 'success'
    && ['scope', 'repo', 'ci-ok'].every(name => jobs.some(j => j.name === name && j.conclusion === 'success'))
    && jobs.some(j => JOBS.some(q => q.name === j.name) && j.conclusion === 'success'
      && j.steps.some(s => s.name === 'Run assigned checks' && s.conclusion === 'success'))
    && jobs.every(j => ['success', 'skipped'].includes(j.conclusion)
      && j.steps.every(s => ['success', 'skipped'].includes(s.conclusion)));
}

/** A strict fallback only: every newer run must be proved deferred before an actual qualification receipt. */
export function deferredReceipt(runs, evidence, { sha, self = null, events = [] }) {
  const ordered = runs.filter(r => String(r.id) !== String(self ?? '') && (!events.length || events.includes(r.event)))
    .sort((a, b) => b.id - a.id);
  const deferred = [];
  for (const run of ordered.slice(0, RECEIPT_LOOKUP_LIMIT)) {
    if (!sha || run.head_sha !== sha || run.path !== '.github/workflows/ci.yml' || run.status !== 'completed'
      || !Number.isSafeInteger(run.id) || !['success', 'failure'].includes(run.conclusion)) return { green: false };
    if (!evidence.has(run.id)) return { inspect: run.id };
    if (run.conclusion === 'success') return deferred.length && qualifiedSuccess(run, evidence.get(run.id), sha)
      ? { green: true, receipt: run.id, deferred } : { green: false };
    if (!deferredOnly(run, evidence.get(run.id), sha)) return { green: false };
    deferred.push(run.id);
  }
  return { green: false };
}

/** The ci runs at `sha`, read from the REST API with `token` (GH_TOKEN). It uses fetch, not the gh CLI: the light
 * self-hosted runners have no gh, so a gh call failed there and every label run re-ran its jobs at a green head. An
 * unreadable answer throws; the caller reads that as not green, so the run does its jobs as before. */
export async function ciRunsAt(repo, sha, { token = process.env.GH_TOKEN || process.env.GITHUB_TOKEN, api = process.env.GITHUB_API_URL || 'https://api.github.com', fetch: get = fetch } = {}) {
  const res = await get(`${api}/repos/${repo}/actions/workflows/ci.yml/runs?head_sha=${sha}&per_page=100`, {
    headers: { accept: 'application/vnd.github+json', 'x-github-api-version': '2022-11-28', ...(token ? { authorization: `Bearer ${token}` } : {}) },
  });
  if (!res.ok) throw new Error(`ci runs at ${sha}: HTTP ${res.status}`);
  return (await res.json()).workflow_runs ?? [];
}

export async function ciJobsFor(repo, id, { token = process.env.GH_TOKEN || process.env.GITHUB_TOKEN, api = process.env.GITHUB_API_URL || 'https://api.github.com', fetch: get = fetch } = {}) {
  const res = await get(`${api}/repos/${repo}/actions/runs/${id}/jobs?filter=latest&per_page=100`, {
    headers: { accept: 'application/vnd.github+json', 'x-github-api-version': '2022-11-28', ...(token ? { authorization: `Bearer ${token}` } : {}) },
  });
  if (!res.ok) throw new Error(`ci jobs for ${id}: HTTP ${res.status}`);
  return res.json();
}

/** The `green` subcommand's answer: 'true' or 'false', never a throw (a failed read is 'false', with a warning). */
export async function greenCommand({ repo, sha, self, events = [] }, opts = {}) {
  try {
    const runs = await ciRunsAt(repo, sha, opts);
    if (greenAtHead(runs, self, events)) {
      const passed = runs.filter(r => String(r.id) !== String(self ?? '') && !['cancelled', 'skipped'].includes(r.conclusion)
        && (!events.length || events.includes(r.event))).sort((a, b) => b.id - a.id)[0];
      return String(passed.head_sha === sha && passed.path === '.github/workflows/ci.yml');
    }
    const evidence = new Map();
    for (let read = 0; read <= RECEIPT_LOOKUP_LIMIT; read++) {
      const selected = deferredReceipt(runs, evidence, { sha, self, events });
      if (selected.inspect && read < RECEIPT_LOOKUP_LIMIT) {
        evidence.set(selected.inspect, await ciJobsFor(repo, selected.inspect, opts));
      } else {
        if (selected.green) console.error(`::notice::Reused ci receipt ${selected.receipt}; verified deferred runs ${selected.deferred.join(', ')}`);
        return String(selected.green === true);
      }
    }
    return 'false';
  }
  catch (e) { console.error(`::warning::green at head unknown, so this run does its jobs: ${e.message}`); return 'false'; }
}

/**
 * B1-8: what a merge group compiles (no tests). Two PRs green at their own heads can still combine into code that does
 * not build (#4220 + #4291), so a merge group checks that the combined code compiles: `cargo check` of the v2
 * workspace when a file it builds from changed (v2's crates and tools, and the content and packages they include), and
 * `tsc -p apps/web` when a file the web app type-checks changed. No diff (null), the workflows or this script: both.
 */
export const GROUP_RUST = /^(v2\/(?!web\/|client\/|docs\/)|content\/(moves|kinds)\/|tools\/ops\/)/;
export const GROUP_WEB = /^(apps\/web\/|packages\/|mars\/|v2\/web\/src\/|tsconfig[^/]*\.json$|package\.json$|pnpm-lock\.yaml$)/;
const GROUP_BOTH = /^\.github\/(workflows\/ci\.yml|scripts\/ci-scope\.mjs)$/;
export function groupChecks(files) {
  if (!files) return { rust: true, web: true };
  const code = files.filter((f) => !/\.md$/.test(f));
  const both = code.some((f) => GROUP_BOTH.test(f));
  return { rust: both || code.some((f) => GROUP_RUST.test(f)), web: both || code.some((f) => GROUP_WEB.test(f)) };
}

const ZERO = /^0+$/;
export function changedFiles(base, head = 'HEAD', git = (...a) => execFileSync('git', a, { encoding: 'utf8' })) {
  if (!base || ZERO.test(base)) return null; // a new branch or a missing base: run everything
  try { return git('diff', '--name-only', `${base}...${head}`).split('\n').filter(Boolean); }
  catch { return null; }
}

/** The files the diff deletes (found on PR 7163): nothing is left of them to check, so `unscopedFiles` leaves them out. */
export function deletedFiles(base, head = 'HEAD', git = (...a) => execFileSync('git', a, { encoding: 'utf8' })) {
  if (!base || ZERO.test(base)) return [];
  try { return git('diff', '--name-only', '--diff-filter=D', `${base}...${head}`).split('\n').filter(Boolean); }
  catch { return []; }
}

async function main(argv) {
  const opt = k => { const i = argv.indexOf(k); return i >= 0 ? argv[i + 1] : undefined; };
  if (argv[0] === 'group') {
    const files = opt('--files') !== undefined ? opt('--files').split(',').filter(Boolean) : changedFiles(opt('--base'), opt('--head'));
    const out = groupChecks(files);
    console.log(JSON.stringify({ ...out, files: files?.length ?? 'all' }));
    if (process.env.GITHUB_OUTPUT) appendFileSync(process.env.GITHUB_OUTPUT, `rust=${out.rust}\nweb=${out.web}\n`);
    return;
  }
  if (argv[0] === 'green') {
    console.log(await greenCommand({ repo: opt('--repo'), sha: opt('--sha'), self: opt('--self'), events: (opt('--events') ?? '').split(',').filter(Boolean) }));
    return;
  }
  const event = opt('--event');
  const files = FULL_EVENTS.includes(event) ? null
    : opt('--files') !== undefined ? opt('--files').split(',').filter(Boolean) : changedFiles(opt('--base'), opt('--head'));
  const full = FULL_EVENTS.includes(event) ? jobsFor(null, `${event} runs check everything`) : jobsFor(files);
  const win = windowFor({ event, draft: opt('--draft') === 'true' });
  const unscoped = unscopedFiles(files, event, opt('--files') !== undefined ? [] : deletedFiles(opt('--base'), opt('--head')));
  const own = lightOnly(fullOnly(full.include, event), event);
  const plan = { ...full, ...windowed({ include: own.include, smoke: smokeFor(files) }, win, { greenAtHead: opt('--green-at-head') === 'true' }) };
  const out = { matrix: JSON.stringify({ include: plan.include }), any: String(plan.include.length > 0), scope: plan.scope, smoke: String(plan.smoke), deferred: String(plan.deferred), green: String(plan.green === true), window: plan.why, bundle: String(plan.green !== true && bundleFor(files)) };
  console.log(JSON.stringify({ ...out, matrix: plan.include.map(j => j.name), selected: own.include.map(j => j.name), daily: own.daily, diff: plan.diff }, null, 2));
  if (process.env.GITHUB_OUTPUT) appendFileSync(process.env.GITHUB_OUTPUT, Object.entries(out).map(([k, v]) => `${k}=${v}\n`).join(''));
  console.error(`unscoped: ${unscoped.join(' ') || 'none'}`);
  if (process.env.GITHUB_OUTPUT) appendFileSync(process.env.GITHUB_OUTPUT, `unscoped=${unscoped.join(' ')}\n`);
  if (process.env.GITHUB_STEP_SUMMARY) appendFileSync(process.env.GITHUB_STEP_SUMMARY,
    `### CI scope: ${plan.scope}\n\nJobs: ${plan.include.map(j => '`' + j.name + '`').join(', ') || 'none (docs/tools only)'}; local smoke: ${out.smoke}; release bundle: ${out.bundle}\n` +
    (own.daily.length ? `\nLeft to the daily full run on main (06:23 UTC) and the release gate: ${own.daily.map(n => '`' + n + '`').join(', ')}\n` : '') +
    (plan.deferred ? `\n**Full CI deferred** (${plan.why}): ${own.include.length} job(s) selected, none run. Mark the PR ready for review to run them (docs/testing.md#ci-window).\n` : ''));
  if (process.env.GITHUB_STEP_SUMMARY && unscoped.length) appendFileSync(process.env.GITHUB_STEP_SUMMARY, `\nChanged and checked by nothing: ${unscoped.map(f => '`' + f + '`').join(', ')}\n`);
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) main(process.argv.slice(2));
