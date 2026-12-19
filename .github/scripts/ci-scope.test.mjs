import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { execFileSync } from 'node:child_process';
import { FULL_EVENTS, JOBS, V2_LEGS, V2_PATHS, changedFiles, ciRunsAt, deferredOnly, deferredReceipt, greenAtHead, greenCommand, lightOnly, jobsFor, runnerFor, smokeFor, bundleFor, windowFor, windowed } from './ci-scope.mjs';
import { SCOPE_RULES, scopeFor } from '../../tools/test-harness/release-gate.mjs';
import { BROWSER, LEFT_OUT, MEDIA, NIGHTLY, playtestSet, playtestTestFiles } from './playtest-tests.mjs';
import { REPORT_ONLY } from './nightly-report.mjs';
import { FAST_SECONDS, LAUNCHER_NAMED, OPS_PATHS, REPO_TESTS, launcherFastFiles, repoTestImports, unscopedFiles, deletedFiles } from './ci-scope.mjs';
import { legDurations, legTestFiles } from './test-legs.mjs';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';

const names = files => jobsFor(files).include.map(j => j.name);
/** Full scope from a diff: every job but the path-only ones (the kinds' case files, F1). */
const FULL = JOBS.filter(j => !j.pathsOnly && !j.fullOnly).map(j => j.name);
// Every job a diff can select: all but the full-run-only ones (v2-worldd-nightly, v2-worldd-slots, v2-worldd-rack, the facts legs).
const BY_DIFF = JOBS.filter(j => !j.fullOnly).map(j => j.name);
/** BY_DIFF less the pick-up check, the playtest, decoder and floaters tests, which only their own paths select (K36b, #6669, #5744, #8771). */
const BY_DIFF_NO_PIN = BY_DIFF.filter(n => n !== 'pickup' && n !== 'playtest' && n !== 'decoder' && n !== 'floaters');

/** A full run (daily, manual): every job but launcher-fast, whose files the launcher legs run (`within`, #6362). */
const FULL_RUN = JOBS.filter(j => !j.within).map(j => j.name);
/** The parallel legs of a kind split by test-legs.mjs (launcher-0 ...), in matrix order. */
const LEGS = kind => JOBS.filter(j => j.kind === kind).map(j => j.name);

test('docs and plain tools changes run no job', () => {
  assert.deepEqual(names(['README.md', 'docs/TESTING.md', 'tools/bugs/x.mjs']), []);
  assert.equal(jobsFor(['docs/a.md']).scope, 'none');
});

test('web changes run the typecheck/build, the web unit suite and the mars engine suite the page imports', () => {
  assert.deepEqual(names(['apps/web/src/main.ts']), ['types-web', ...LEGS('web'), 'mars-engine']);
  assert.deepEqual(LEGS('web'), ['web-0', 'web-1', 'web-2'], '#8363: the suite in parallel legs');
});

test('launcher and client-cli changes run their own unit tests', () => {
  const launcher = names(['tools/world-launcher/launcher.mjs']);
  assert.deepEqual(launcher.filter(n => n.startsWith('launcher')), ['launcher-0', 'launcher-1', 'launcher-2', 'launcher-fast'], launcher.join());
  assert.ok(!launcher.some(n => n.startsWith('web-')) && !launcher.includes('client-cli'));
  assert.deepEqual(names(['tools/client-eval/eval.mjs']), ['client-cli']);
  assert.deepEqual(names(['tools/edge-skill/soul.mjs']), [], '#1754: no job runs the legacy client');
});

// #6362: a pull request that changes the launcher, the sign-in glue or the release tools runs their tests.
const scopeCli = fileURLToPath(new URL('./ci-scope.mjs', import.meta.url));
/** The CLI's $GITHUB_OUTPUT for a change, as an object (matrix parsed). */
function outputsFor(files, event = 'pull_request') {
  const out = join(mkdtempSync(join(tmpdir(), 'ci-scope-6362-')), 'out');
  execFileSync(process.execPath, [scopeCli, '--files', files.join(','), '--event', event, '--draft', 'false'], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'], env: { ...process.env, GITHUB_OUTPUT: out, GITHUB_STEP_SUMMARY: '' } });
  const o = Object.fromEntries(readFileSync(out, 'utf8').split('\n').filter(Boolean).map(l => [l.slice(0, l.indexOf('=')), l.slice(l.indexOf('=') + 1)]));
  rmSync(dirname(out), { recursive: true, force: true });
  return { ...o, matrix: JSON.parse(o.matrix).include };
}
const LAUNCHER_DIR = 'tools/world-launcher/';

test('A1: a launcher change and a sign-in glue change run launcher-fast on a pull request (#6362)', () => {
  for (const f of ['tools/world-launcher/launcher.mjs', 'tools/world-launcher/clerk-session.mjs']) {
    const o = outputsFor([f]);
    assert.deepEqual(o.matrix.map(j => j.name), ['launcher-fast'], f);
    assert.equal(o.unscoped, '', f);
    const tests = o.matrix[0].tests.split(' ');
    for (const named of LAUNCHER_NAMED) assert.ok(tests.includes(LAUNCHER_DIR + named), named);
    assert.ok(tests.includes(f.replace(/\.mjs$/, '.test.mjs')), 'its own test file');
  }
  // the launcher legs stay daily, unchanged; the full and requested runs run them and not launcher-fast
  assert.deepEqual(outputsFor(['tools/world-launcher/launcher.mjs'], 'push').matrix.map(j => j.name), ['launcher-fast']);
  const job = JOBS.find(j => j.name === 'launcher-fast');
  assert.deepEqual([job.light, job.heavy, job.assets, job.within], [true, undefined, true, 'launcher']);
  for (const event of ['schedule', 'workflow_dispatch', 'request']) {
    const names = lightOnly(jobsFor(['tools/world-launcher/launcher.mjs']).include, event).include.map(j => j.name);
    assert.ok(!names.includes('launcher-fast') && names.includes('launcher-0'), event);
  }
});

test('launcher-fast files: measured under 10 s, the three named, and what the change touches; never an unmeasured one otherwise', () => {
  const files = legTestFiles('launcher'), seconds = legDurations('launcher'), at = f => seconds[f.slice(LAUNCHER_DIR.length)];
  const fast = launcherFastFiles([]);
  assert.deepEqual(fast, files.filter(f => at(f) < FAST_SECONDS || LAUNCHER_NAMED.includes(f.slice(LAUNCHER_DIR.length))));
  assert.ok(fast.length >= 60 && fast.length < files.length, `${fast.length} of ${files.length}`);
  const measured = fast.filter(f => at(f) !== undefined).reduce((a, f) => a + at(f), 0);
  assert.ok(measured < 400, `${measured} s measured`);
  const opts = { files: ['t/a.test.mjs', 't/b.test.mjs', 't/c.test.mjs', 't/soul/d.test.mjs', 't/e.test.mjs'], seconds: { 'a.test.mjs': 3, 'b.test.mjs': 40 }, base: 't/' };
  assert.deepEqual(launcherFastFiles([], opts), ['t/a.test.mjs'], 'unmeasured c, d and e wait for the daily run');
  assert.deepEqual(launcherFastFiles(['t/b.mjs', 't/soul/d.test.mjs', 't/e.ts', 't/gone.test.mjs', 'docs/x.md'], opts),
    ['t/a.test.mjs', 't/b.test.mjs', 't/soul/d.test.mjs'], 'a source brings its test; a changed test runs; a deleted one is not named');
});

test('A3: the release tools, v2\'s release and proxy tools and the release workflows run ops-tools (#6362)', () => {
  for (const f of ['tools/release/post-check.mjs', 'v2/tools/ops/release/release.sh', 'v2/tools/ops/proxy/routes.mjs', 'tools/ci/setup-runners.sh',
    '.github/workflows/release.yml', '.github/workflows/release-v2.yml', 'tools/kit/pack.mjs', '.github/workflows/kit.yml']) assert.ok(names([f]).includes('ops-tools'), f);
  assert.deepEqual(outputsFor(['tools/release/post-check.mjs']).matrix.map(j => j.name), ['ops-tools']);
  for (const f of ['v2/tools/ops/install.sh', 'v2/tools/ops/units/souls-mcp.service']) assert.ok(names([f]).includes('ops-tools'), f);   // the connector (0.159)
  for (const f of ['tools/releases/x.mjs', 'v2/tools/ops/other/x.sh', 'apps/web/src/main.ts']) assert.ok(!names([f]).includes('ops-tools'), f);
  // the case block runs every test file under the paths that select it
  const workflow = readFileSync(fileURLToPath(new URL('../workflows/ci.yml', import.meta.url)), 'utf8');
  const ops = workflow.slice(workflow.indexOf('            ops-tools)'), workflow.indexOf(';;', workflow.indexOf('            ops-tools)')));
  for (const glob of ['tools/release/**/*.test.mjs', 'tools/ci/*.test.mjs', 'v2/tools/ops/release/*.test.mjs', 'v2/tools/ops/proxy/*.test.mjs']) {
    assert.ok(ops.includes(glob), glob);
    assert.ok(OPS_PATHS.test(glob.replace(/\*\*\/|\*/g, 'x')), glob);
  }
  const fast = workflow.slice(workflow.indexOf('            launcher-fast)'), workflow.indexOf('            ops-tools)'));
  assert.match(fast, /read -ra files <<< "\$TESTS"/);
  assert.match(fast, /timeout 600 node --test --test-concurrency=1 "\$\{files\[@\]\}"/, 'one at a time, within 10 minutes');
  assert.match(workflow, /^          TESTS: \$\{\{ matrix\.tests \}\}$/m);
});

test('A4: ci-ok names what nothing checked, and fails when no job ran; a docs-only change passes (#6362)', () => {
  const workflow = readFileSync(fileURLToPath(new URL('../workflows/ci.yml', import.meta.url)), 'utf8');
  assert.match(workflow, /^      unscoped: \$\{\{ steps\.scope\.outputs\.unscoped \}\}$/m);
  const ok = workflow.slice(workflow.indexOf('\n  ci-ok:'));
  assert.match(ok, /UNSCOPED: \$\{\{ needs\.scope\.outputs\.unscoped \}\}/);
  // ci-ok's #6362 block on its own: the rest of the script has its own tests above
  const lines = ok.slice(ok.indexOf('        run: |\n', ok.indexOf('SCOPE:')) + 15).split('\n').filter(l => l.startsWith('          ')).map(l => l.slice(10));
  const from = lines.indexOf('if [ -n "$UNSCOPED" ]; then'), script = lines.slice(from, lines.indexOf('fi', from) + 1).join('\n');
  assert.ok(from > 0 && script.endsWith('\nfi'), script);
  const verdict = o => {
    const env = { PATH: process.env.PATH, ANY: o.any, SMOKE_SELECTED: o.smoke, GREEN: o.green, UNSCOPED: o.unscoped };
    try { return { verdict: 'pass', log: execFileSync('bash', ['-e', '-c', script], { env, encoding: 'utf8' }) }; }
    catch (e) { return { verdict: 'fail', log: e.stdout }; }
  };
  const code = outputsFor(['tools/bugs/state.mjs']);
  assert.deepEqual([code.any, code.unscoped], ['false', 'tools/bugs/state.mjs']);
  const red = verdict(code);
  assert.equal(red.verdict, 'fail');
  assert.match(red.log, /changed and checked by nothing:\n  tools\/bugs\/state\.mjs\n/);
  const docs = outputsFor(['docs/testing.md', 'README.md', 'changes/x.md', 'docs/media/a.png']);
  assert.deepEqual([docs.any, docs.unscoped, verdict(docs).verdict], ['false', '', 'pass']);
  // beside a change some job checks, it is printed and does not fail
  const mixed = outputsFor(['tools/bugs/state.mjs', 'tools/world-launcher/launcher.mjs']);
  assert.deepEqual([mixed.unscoped, verdict(mixed).verdict], ['tools/bugs/state.mjs', 'pass']);
  assert.match(verdict(mixed).log, /checked by nothing/);
  assert.equal(verdict({ ...code, green: 'true' }).verdict, 'pass', 'a head already green runs nothing and is not failed for it');
  // the old body's three cases (a launcher file, the sign-in glue, the release post-check) are each checked now
  assert.deepEqual(unscopedFiles(['tools/world-launcher/launcher.mjs', 'tools/world-launcher/clerk-session.mjs', 'tools/release/post-check.mjs'], 'pull_request'), []);
  // a heavy leg left to the daily run checks nothing on the pull request; the repo job's tests check their sources
  assert.deepEqual(unscopedFiles(['tools/body-authoring/a.mjs', 'tools/proof/tier.mjs', 'tools/proof/tier.test.mjs'], 'pull_request'), ['tools/body-authoring/a.mjs']);
  // tools/god-skill, which the page, its tests and the packages import, is checked by their jobs (#2839)
  assert.deepEqual(unscopedFiles(['tools/god-skill/a.mjs'], 'pull_request'), []);
  // and the sources they import from their own folder (#6679), not a sibling they do not import
  assert.deepEqual(unscopedFiles(['tools/first-day/report.mjs', 'tools/first-day/script.mjs', 'tools/first-day/no-such.mjs'], 'pull_request'), ['tools/first-day/no-such.mjs']);
  assert.deepEqual(repoTestImports('tools/x/x.test.mjs', () => "import { a } from './a.mjs';\nimport { b } from '../y/b.mjs';\n"), ['tools/x/a.mjs']);
  assert.deepEqual(unscopedFiles(['tools/god-skill/a.mjs'], 'schedule'), []);
  assert.deepEqual(unscopedFiles(null, 'pull_request'), [], 'no diff: a full run');
  const repo = workflow.slice(workflow.indexOf('\n  repo:'), workflow.indexOf('\n  codex-files:'));
  for (const t of REPO_TESTS) assert.ok(repo.includes(`          ${t}\n`), `${t} is in the repo job's list`);
});

test('every step the scope map can select is run by some job', () => {
  const selectable = new Set(SCOPE_RULES.flatMap(([prefix]) => scopeFor([`${prefix}x.ts`]).steps));
  const owned = step => JOBS.some(job => job.steps.some(s => s.endsWith('-') ? step.startsWith(s) : step === s));
  for (const step of selectable) assert.ok(owned(step), `${step} is selectable by --scope auto but no CI job runs it`);
  for (const step of ['V4-web', 'V3-launcher-unit', 'V3-client-cli']) assert.ok(selectable.has(step) && owned(step), step);
});

test('each job kind has a branch in ci.yml', () => {
  const workflow = readFileSync(fileURLToPath(new URL('../workflows/ci.yml', import.meta.url)), 'utf8');
  for (const job of JOBS) assert.match(workflow, new RegExp(`^\\s+${job.kind}\\)$`, 'm'), job.kind);
});

test('a package change runs packages and types-web; no old-server or mars engine job is left (#2839)', () => {
  const picked = names(['packages/kernel/src/x.ts']);
  for (const n of ['packages', 'types-web']) assert.ok(picked.includes(n), n);
  for (const kind of ['server', 'latency', 'native']) assert.ok(!JOBS.some(j => j.kind === kind), kind);
});

// The page imports mars/viewer/engine's modules: their suite (V3-mars-engine) runs on a page or mars change, not on others.
test('the freeze yardstick alone runs the web suite, which pins its numbers (#8087)', () => {
  for (const f of ['tools/smooth/holds.mjs', 'tools/smooth/traces.mjs']) assert.deepEqual(names([f]), ['types-web', ...LEGS('web')], f);
  assert.deepEqual(unscopedFiles(['tools/smooth/traces.mjs'], 'pull_request'), []);
});

test('the mars engine suite runs on apps/web and mars/ changes, and in the full runs; not on a tools change', () => {
  for (const f of ['apps/web/src/Shell.tsx', 'mars/viewer/engine/take/replay.ts']) assert.ok(names([f]).includes('mars-engine'), f);
  for (const f of ['tools/world-launcher/launcher.mjs', 'packages/kernel/src/x.ts', 'content/kinds/a.json']) assert.ok(!names([f]).includes('mars-engine'), f);
  assert.ok(names(null).includes('mars-engine'));
  assert.equal(JOBS.find(j => j.name === 'mars-engine').heavy, undefined, 'never heavy: its camera budgets are wall time (#1162)');
});

// tools/body-authoring builds the pinned shared presets (D028): the packages leg runs its renderer tests (ci.yml);
// nothing else, and no browser smoke.
test('body-authoring changes run the packages leg, and nothing else', () => {
  const files = ['tools/body-authoring/pip/robot.mjs'];
  assert.deepEqual(names(files), ['packages']);
  assert.equal(jobsFor(files).scope, 'scoped');
  assert.equal(smokeFor(files), false);
});

test('the types-web job, which runs the bundle comparison, covers what can move the bundle (#1117)', () => {
  for (const f of ['apps/web/src/App.tsx', 'packages/world-compiler/src/joints.ts', 'tools/test-harness/bundle-budget/baseline.json', 'tools/test-harness/bundle-budget/budget.mjs']) assert.ok(names([f]).includes('types-web'), f);
  assert.ok(!names(['docs/testing.md']).includes('types-web'));
  assert.match(readFileSync(new URL('../workflows/ci.yml', import.meta.url), 'utf8'), /types-web\)[^;]*@souls\/web build\n[^;]*budget\.mjs --check/);
});

test('routing: the long legs go to CI_HEAVY_RUNNER; the short legs and smoke stay hosted', () => {
  const heavy = JOBS.filter(j => j.heavy).map(j => j.name).sort();
  assert.deepEqual(heavy, [...LEGS('launcher'), 'packages'].sort());
  for (const job of JOBS) assert.deepEqual(runnerFor(job, '["self-hosted","souls-heavy"]'), job.heavy ? ['self-hosted', 'souls-heavy'] : 'ubuntu-latest', job.name);
  assert.equal(runnerFor(JOBS.find(j => j.kind === 'packages'), 'souls-ci'), 'souls-ci');
  assert.ok(jobsFor(['package.json']).include.some(j => j.heavy === true), 'the flag reaches the matrix');
});

test('routing: the short legs go to CI_LIGHT_RUNNER when set', () => {
  const light = JOBS.filter(j => j.light).map(j => j.name).sort();
  assert.deepEqual(light, ['client-cli', 'decoder', 'floaters', 'kinds', 'launcher-fast', 'ops-tools', 'pickup', 'playtest', 'playtest-nightly', 'soul-tools', 'types-web', 'web-0', 'web-1', 'web-2']);
  for (const job of JOBS) assert.deepEqual(runnerFor(job, 'souls-heavy', 'souls-light'), job.heavy ? 'souls-heavy' : job.light ? 'souls-light' : 'ubuntu-latest', job.name);
  assert.ok(jobsFor(['package.json']).include.some(j => j.light === true), 'the flag reaches the matrix');
});

test('routing fallback: with CI_HEAVY_RUNNER and CI_LIGHT_RUNNER unset every job is hosted', () => {
  for (const unset of ['', undefined]) for (const job of JOBS) assert.equal(runnerFor(job, unset, unset), 'ubuntu-latest', job.name);
});

test('ci.yml: qualify runs-on reads the matrix flag, and smoke stays hosted (#1162)', () => {
  const workflow = readFileSync(fileURLToPath(new URL('../workflows/ci.yml', import.meta.url)), 'utf8');
  const runsOn = /^  qualify:[\s\S]*?^    runs-on: (.*)$/m.exec(workflow)?.[1] ?? '';
  assert.equal(runsOn, "${{ matrix.heavy && vars.CI_HEAVY_RUNNER && (startsWith(vars.CI_HEAVY_RUNNER, '[') && fromJSON(vars.CI_HEAVY_RUNNER) || vars.CI_HEAVY_RUNNER) || matrix.light && vars.CI_LIGHT_RUNNER && (startsWith(vars.CI_LIGHT_RUNNER, '[') && fromJSON(vars.CI_LIGHT_RUNNER) || vars.CI_LIGHT_RUNNER) || 'ubuntu-latest' }}");
  assert.equal(/^  smoke:[\s\S]*?^    runs-on: (.*)$/m.exec(workflow)?.[1], 'ubuntu-24.04', 'GitHub-hosted, and 24.04: 26.04 lacks the fonts --with-deps asks apt for');
});

test('the soul-tools job runs on its own paths, full scope included, and on nothing else (#1111)', () => {
  for (const f of ['tools/soul-runtime/run.test.mjs', 'tools/soul-trace/tap.mjs', 'tools/lib/test-port.ts', 'tools/mars-fidelity/drop-node.mjs', 'tools/world-launcher/soul/eden.mjs', 'content/kinds/chair.json', 'packages/form-rules/src/index.ts']) assert.ok(names([f]).includes('soul-tools'), f);
  for (const f of ['apps/web/src/App.tsx', 'docs/testing.md', 'tools/world-launcher/launcher.mjs', 'tools/edge-skill/client.mjs']) assert.ok(!names([f]).includes('soul-tools'), f);
  assert.ok(names(['pnpm-lock.yaml']).includes('soul-tools'));
  assert.ok(!('paths' in jobsFor(['tools/soul-trace/x.test.mjs']).include.find(j => j.name === 'soul-tools')));
});

test('the physical manifest and its checker select the soul-tools leg', () => {
  for (const file of ['docs/design/physical-coordination-manifest.json', 'tools/physical-manifest/check.mjs', 'tools/physical-manifest/check.test.mjs']) {
    assert.deepEqual(names([file]), ['soul-tools']);
  }
  const workflow = readFileSync(fileURLToPath(new URL('../workflows/ci.yml', import.meta.url)), 'utf8');
  const tools = workflow.slice(workflow.indexOf('            soul-tools)'), workflow.indexOf('            kinds)'));
  assert.match(tools, /node --test tools\/physical-manifest\/check\.test\.mjs/);
});

test('the kinds job (case files) runs only when a kind, the form rules or the entry tools change; full scope never adds it (F1)', () => {
  for (const f of ['content/kinds/chair.json', 'packages/form-rules/cases/kettle.json', 'packages/form-rules/src/rules.ts', 'tools/entry/check.mjs', 'content/activities/party.json']) assert.ok(names([f]).includes('kinds'), f);
  for (const f of ['pnpm-lock.yaml', '.github/workflows/ci.yml', 'packages/kernel/src/x.ts', 'content/worlds/eden/map.json', 'content/asks/a.json', 'tools/world-launcher/soul/eden.mjs']) assert.ok(!names([f]).includes('kinds'), f);
  assert.ok(names(['pnpm-lock.yaml', 'content/kinds/chair.json']).includes('kinds'), 'full scope with a kind in it still runs the kinds');
  assert.ok(names(null).includes('kinds'), 'the daily and manual full runs run them');
  const job = jobsFor(['content/kinds/chair.json']).include.find(j => j.name === 'kinds');
  assert.ok(!('paths' in job) && !('pathsOnly' in job));
});

test('K36b: a pin-only change runs the pick-up check and the pinned client\'s walk, no other leg; the pick-up\'s own files add it', () => {
  // 0.159: and ops-tools, which starts the pinned release's chat-app connector as the release's move does; #7969: and
  // the client leg, whose walk drives the pinned release (and the kit it carries) against this world
  // #8840: and soul-tools, whose test holds docs/site/client to the client the pin names
  assert.deepEqual(names(['v2/client/release.json']).sort(), ['ops-tools', 'pickup', 'soul-tools', 'v2-client']);
  assert.deepEqual(names(['v2/client/release.json', 'changes/k36b.md']).sort(), ['ops-tools', 'pickup', 'soul-tools', 'v2-client']);
  assert.ok(V2_PATHS.client.test('v2/client/release.json') && !V2_PATHS.rust.test('v2/client/release.json'));
  for (const f of ['v2/client/pin.mjs', 'v2/client/pin.test.mjs', 'v2/client/test/compat/upgrade-compat.test.mjs', 'v2/client/test/compat/pinned/pinned.test.mjs', 'v2/client/served/switch.mjs']) assert.ok(names([f]).includes('pickup'), f);
  for (const f of ['v2/client/served/served.test.mjs', 'v2/crates/replica/src/intents.rs', 'pnpm-lock.yaml']) assert.ok(!names([f]).includes('pickup'), f);
  assert.ok(names(null).includes('pickup'), 'the daily and manual full runs run it');
});

test('#5744: the decoder job runs on a replica, lockfile or decoder-test change and in the full runs, never on other launcher or page files', () => {
  for (const f of ['v2/crates/replica/src/intents.rs', 'v2/Cargo.lock', 'tools/world-launcher/canonical-appearance.mjs', 'tools/world-launcher/canonical-appearance.test.mjs', 'apps/web/src/v2-engine/creator-build.ts', 'apps/web/src/v2-engine/creator-build.test.ts']) assert.ok(names([f]).includes('decoder'), f);
  for (const f of ['tools/world-launcher/server.mjs', 'apps/web/src/v2-engine/bridge.ts', 'v2/crates/sim/src/lib.rs', 'pnpm-lock.yaml', '.github/workflows/ci.yml']) assert.ok(!names([f]).includes('decoder'), f);
  assert.ok(names(null).includes('decoder'), 'the daily and manual full runs run it');
});

test('#8771: every file of tools/floaters is checked by the floaters job, which installs its lock file and runs the tools', () => {
  for (const f of ['package-lock.json', 'package.json', 'build-assets.mjs', 'sources.mjs', 'preview.mjs', 'preview-entry.ts', 'policy-table.mjs']) {
    const o = outputsFor([`tools/floaters/${f}`]);
    assert.deepEqual([o.matrix.map(j => j.name), o.any, o.unscoped], [['floaters'], 'true', ''], f);
  }
  for (const f of ['tools/floaters-x/a.mjs', 'mars/viewer/app/engine-view/floaters.ts', 'pnpm-lock.yaml']) assert.ok(!names([f]).includes('floaters'), f);
  assert.ok(names(null).includes('floaters'), 'the daily and manual full runs run it');
  const workflow = readFileSync(fileURLToPath(new URL('../workflows/ci.yml', import.meta.url)), 'utf8');
  const leg = /^\s+floaters\)\n[\s\S]*?;;/m.exec(workflow)?.[0] ?? '';
  assert.match(leg, /npm ci --prefix tools\/floaters --ignore-scripts/);
  assert.match(leg, /node --test tools\/floaters\/floaters\.test\.mjs/);
});

const V2_NAMES = ['v2-rust', 'v2-sim', 'v2-worldd', 'v2-worldd-long', 'v2-worldd-edit', 'v2-wasm', 'v2-client'];
test('a v2/-only change runs the v2 legs alone, scope none; v2 runs on nothing else (K15, #2637)', () => {
  // the lockfile also selects the decoder tests (#5744), which build the replica package it pins
  for (const [files, also] of [[['v2/x.rs'], []], [['v2/crates/seed/src/lib.rs', 'v2/docs/TRUNK.md', 'v2/Cargo.lock'], ['decoder']]]) {
    assert.deepEqual(names(files), [...V2_NAMES, ...also], files.join());
    assert.deepEqual(jobsFor(files).include.filter(j => j.kind === 'v2').map(j => j.leg), V2_LEGS);
    assert.equal(jobsFor(files).scope, 'none');
    assert.equal(smokeFor(files), true, 'the smoke draws a world of the new engine (#6564)');
  }
  for (const f of ['packages/kernel/src/x.ts', 'apps/web/src/App.tsx', 'docs/testing.md', 'tools/v2/x.mjs']) assert.ok(!names([f]).some(n => n.startsWith('v2')), f);
  for (const n of V2_NAMES) assert.ok(names(['pnpm-lock.yaml']).includes(n), `full scope includes ${n}`);
  assert.ok(!('paths' in jobsFor(['v2/x.rs']).include[0]));
});

// The affected-paths split (21 Nov): each v2 leg runs on its own inputs (V2_PATHS), in pull_request and merge_group runs
// alike; a changelog fragment beside code no longer reads as an unmapped path that runs every job.
const plan = (files, event = 'merge_group') => run('--files', files.join(','), '--event', event);
test('affected paths: a client-only change runs the client and rust legs, not sim, worldd or WASM', () => {
  for (const event of ['merge_group', 'pull_request']) {
    const p = run('--files', 'v2/client/served/calendar.test.mjs,changes/x.md', '--event', event, '--labels', '["merge:ready"]');
    assert.deepEqual([p.scope, p.matrix, p.smoke], ['none', ['v2-rust', 'v2-client'], 'true'], event);
  }
  // #7364: the pinned client's source module also runs WASM, whose tools/facts reads the pinned client's history
  assert.deepEqual(names(['v2/client/test/compat/pinned/source.mjs']), ['v2-rust', 'v2-wasm', 'v2-client', 'pickup']);
});
test('affected paths: a page-only change runs the client and rust legs; the page\'s hatch adds sim', () => {
  assert.deepEqual(plan(['v2/web/src/draw/main.ts', 'changes/x.md']).matrix, ['v2-rust', 'v2-client']);
  assert.deepEqual(names(['v2/web/src/hatch/hatch.browser.mjs']), ['v2-rust', 'v2-sim', 'v2-client']);
  assert.deepEqual(names(['v2/web/package-lock.json']), ['v2-rust', 'v2-client']);
  // #7672: the entries runner builds and its tests run on the rust leg; the kinds leg runs the rest of tools/entry.
  for (const f of ['tools/entry/v2/src/main.rs', 'tools/entry/v2.mjs', 'tools/entry/v2-runner.test.mjs']) assert.ok(V2_PATHS.rust.test(f) && names([f]).includes('v2-rust') && names([f]).includes('kinds'), f);
});
test('affected paths: a Rust, workspace or v2 tools change runs every v2 leg and nothing else', () => {
  for (const f of ['v2/crates/sim/src/lib.rs', 'v2/Cargo.lock', 'v2/Cargo.toml', 'v2/clippy.toml', 'v2/rust-toolchain.toml', 'v2/tools/ci.sh', 'v2/tools/ops/stores.json', 'v2/newdir/x.rs'])
    assert.deepEqual(plan([f, 'changes/x.md']).matrix, f === 'v2/Cargo.lock' ? [...V2_NAMES, 'decoder'] : V2_NAMES, f);
});
test('affected paths: content the v2 world loads runs every v2 leg; other content does not', () => {
  for (const f of ['content/kinds/seating/bench.json', 'content/moves/sit.json', 'content/worlds/eden/map.json']) assert.deepEqual(names([f]).filter(n => n.startsWith('v2')), V2_NAMES, f);
  assert.deepEqual(names(['content/asks/a.json']), ['soul-tools']);
  // content the v2 legs never read selects none of them (an unmapped folder still runs every job, through full scope)
  for (const f of ['content/asks/a.json', 'content/tunes/a.json', 'content/library/a.json']) assert.ok(V2_LEGS.every(leg => !V2_PATHS[leg].test(f)), f);
  // content/worlds stays unmapped for today's gate (today's server loads it), so every job runs
  assert.deepEqual(names(['content/worlds/eden/map.json']), FULL);
});
test('#7058: Eden\'s template and its showcase plans run the client leg, which applies every plan to current Eden', () => {
  for (const f of ['worlds/templates/eden-2026.json', 'worlds/patches/eden-2026-showcase-music-band-20261207/batch.json', 'v2/tools/import-eden/showcase/plans.test.mjs'])
    assert.ok(V2_PATHS.client.test(f) && names([f]).includes('v2-client'), f);
  assert.ok(!V2_PATHS.client.test('worlds/patches/mars-about-20261205/batch.json'));
});
test('#6399: a change to the gateway, the replica, the world, the directory or the kinds runs the pinned client\'s walk', () => {
  for (const f of ['v2/crates/gatewayd/src/lib.rs', 'v2/crates/replica/src/intents.rs', 'v2/crates/worldd/src/main.rs', 'v2/crates/directoryd/src/main.rs', 'content/kinds/doors/door.json'])
    assert.ok(names([f]).includes('v2-client'), f);
  const ci = readFileSync(fileURLToPath(new URL('../../v2/tools/ci.sh', import.meta.url)), 'utf8');
  assert.match(/^client_steps\(\) \{[\s\S]*?^\}/m.exec(ci)?.[0] ?? '', /node --test client\/test\/compat\/pinned\/walk\.test\.mjs/);
  // the pick-up job builds no engine: it runs the compatibility tests that need none
  const workflow = readFileSync(fileURLToPath(new URL('../workflows/ci.yml', import.meta.url)), 'utf8');
  assert.doesNotMatch(/^\s+pickup\)\n[\s\S]*?;;/m.exec(workflow)?.[0] ?? '', /pinned\/\*|walk\.test/);
});
test('affected paths: a Soul Actions case runs the rust and sim legs, which check it on the Rust rules (#6364)', () => {
  for (const f of ['packages/form-rules/cases/kettle.json', 'packages/form-rules/cases/who/vehicles.json'])
    assert.deepEqual(names([f]).filter(n => n.startsWith('v2')), ['v2-rust', 'v2-sim'], f);
  assert.equal(V2_PATHS.rust.test('packages/form-rules/src/rules.ts'), false);
});
test('affected paths: v2 docs run no leg (#7364: the pinned client carries its own MCP page)', () => {
  assert.deepEqual(names(['v2/docs/TRUNK.md']), []);
  assert.deepEqual(names(['v2/docs/site/mcp.md']), []);
});
test('affected paths: a changelog fragment beside code selects nothing itself; beside .github or the lockfile, everything runs', () => {
  assert.deepEqual(names(['apps/web/src/App.tsx', 'changes/x.md']), names(['apps/web/src/App.tsx']));
  assert.notEqual(jobsFor(['apps/web/src/App.tsx', 'changes/x.md']).scope, 'full');
  for (const f of ['.github/workflows/ci.yml', 'pnpm-lock.yaml', 'package.json'])
    assert.deepEqual(names([f, 'changes/x.md']), FULL, f);
  assert.deepEqual(names(['changes/x.md']), []);
});
test('affected paths: the leg map matches what v2/tools/ci.sh runs in each leg', () => {
  const ci = readFileSync(fileURLToPath(new URL('../../v2/tools/ci.sh', import.meta.url)), 'utf8');
  // rust leg: the origin tests import the pinned client and the page; sim leg: the hatch step; wasm leg: tools/facts
  assert.match(ci, /if on sim; then tests_sim; wasm_pkg; hatch; fi/);
  assert.match(ci, /node web\/src\/hatch\/hatch\.node\.mjs && node web\/src\/hatch\/hatch\.browser\.mjs/);
  const origin = readFileSync(fileURLToPath(new URL('../../v2/tools/origin/origin.test.mjs', import.meta.url)), 'utf8');
  assert.match(origin, /\.\.\/\.\.\/client\/test\/compat\/pinned\/source\.mjs/); assert.match(origin, /\.\.\/\.\.\/web\/src\//);
  const facts = readFileSync(fileURLToPath(new URL('../../v2/tools/facts/history.mjs', import.meta.url)), 'utf8');
  assert.match(facts, /client\/test\/compat\/pinned\/source\.mjs/);   // #7364: the pinned client's history
  assert.equal(V2_PATHS.worldd.test('v2/client/served/x.mjs') || V2_PATHS.wasm.test('v2/web/src/x.ts'), false);
});

test('ci.yml: the v2 job skips the pnpm install and runs v2/tools/ci.sh on the pinned toolchain', () => {
  const workflow = readFileSync(fileURLToPath(new URL('../workflows/ci.yml', import.meta.url)), 'utf8');
  const qualify = /^  qualify:[\s\S]*?(?=^  \S)/m.exec(workflow)?.[0] ?? '';
  assert.match(qualify, /if: matrix\.kind != 'v2' \|\| matrix\.pnpm\n\s+run: pnpm install --frozen-lockfile/);
  assert.match(qualify, /^\s+v2\)\n.*\n\s+bash v2\/tools\/ci\.sh "\$V2_LEG"$/m);
  assert.match(qualify, /V2_LEG: \$\{\{ matrix\.leg \}\}/);
  assert.match(qualify, /rust-toolchain\.toml/);
  assert.match(qualify, /key: v2-cargo-.*hashFiles\('v2\/rust-toolchain\.toml', 'v2\/Cargo\.lock'\)/);
});

test('unmapped paths (lockfile, .github, mars) run every job', () => {
  for (const f of ['pnpm-lock.yaml', '.github/workflows/ci.yml', 'mars/viewer/x.js']) assert.deepEqual(names([f]), FULL, f);
});

test('matrix entries keep the shape the workflow expects', () => {
  for (const job of jobsFor(['package.json']).include) {
    assert.ok(job.name && job.kind && typeof job.assets === 'boolean');
    assert.ok(!('steps' in job));
  }
});

test('no usable base means run everything', () => {
  assert.equal(changedFiles(''), null);
  assert.equal(changedFiles('0000000000000000000000000000000000000000'), null);
  assert.equal(changedFiles('abc', 'def', () => { throw Error('bad ref'); }), null);
  assert.deepEqual(changedFiles('abc', 'def', () => 'a\nb\n'), ['a', 'b']);
});

test('the local smoke runs for web, e2e, v2 and its start\'s changes, or with no base; not for the old server (#6564)', () => {
  for (const f of ['apps/web/src/main.ts', 'e2e/local-smoke.mjs', 'v2/crates/worldd/src/serve.rs', 'v2/web/src/main.ts', 'tools/playtest/arena/new-engine/old-page.mjs']) assert.equal(smokeFor([f]), true, f);
  for (const f of ['docs/testing.md', 'packages/kernel/src/x.ts', 'tools/playtest/x.mjs', 'apps/webby/x', 'v2x/y']) assert.equal(smokeFor([f]), false, f);
  assert.equal(smokeFor(null), true);
});

// Music source changes must retain the web generation/composition checks after leaving vendor/.
test('owned music source selects web build, web tests and package checks', () => {
  const names = jobsFor(['packages/music/source/site/pieces/pixel-town.js']).include.map(j => j.name);
  assert.deepEqual(names.sort(), ['packages', 'types-web', 'web-0', 'web-1', 'web-2']);
});

test('the daily run and manual runs check everything; pull request, merge group and push runs stay scoped', () => {
  const script = fileURLToPath(new URL('./ci-scope.mjs', import.meta.url));
  const plan = event => JSON.parse(execFileSync(process.execPath, [script, '--files', 'docs/a.md', '--event', event], { encoding: 'utf8', env: { ...process.env, GITHUB_OUTPUT: '', GITHUB_STEP_SUMMARY: '' } }));
  assert.deepEqual(FULL_EVENTS, ['schedule', 'workflow_dispatch']);
  for (const event of FULL_EVENTS) {
    const p = plan(event);
    assert.equal(p.scope, 'full', event);
    assert.deepEqual(p.matrix, FULL_RUN, event);
    assert.equal(p.smoke, 'true', event);
  }
  for (const event of ['pull_request', 'merge_group', 'push']) {
    const p = plan(event);
    assert.equal(p.scope, 'none', event);
    assert.deepEqual(p.matrix, [], event);
  }
  // ci.yml passes the event to the scope step, and only takes pushes to main.
  const workflow = readFileSync(fileURLToPath(new URL('../workflows/ci.yml', import.meta.url)), 'utf8');
  assert.match(workflow, /ci-scope\.mjs --base "\$BASE" --head "\$HEAD_SHA" --event "\$EVENT"/);
  assert.match(workflow, /push:\n\s+branches: \[main\]/);
});

// #6562: tools/god-skill keeps only what kept code imports (the furnish recipes and libraries); its tests went with the
// old god CLI, so no job runs them and none is left.
test('no job runs god-skill tests, and tools/god-skill holds none', async () => {
  assert.deepEqual(JOBS.filter(j => j.godSkill).map(j => j.name), []);
  const workflow = readFileSync(fileURLToPath(new URL('../workflows/ci.yml', import.meta.url)), 'utf8');
  assert.ok(!workflow.includes('GOD_SKILL'));
  const { readdirSync } = await import('node:fs');
  const root = fileURLToPath(new URL('../../tools/god-skill/', import.meta.url));
  assert.deepEqual(readdirSync(root, { recursive: true }).filter(f => /\.test\.mjs$/.test(f) && !f.includes('node_modules')), []);
});

// The CI window (#913, docs/testing.md#ci-window).
const script = fileURLToPath(new URL('./ci-scope.mjs', import.meta.url));
const run = (...args) => JSON.parse(execFileSync(process.execPath, [script, ...args], { encoding: 'utf8', env: { ...process.env, GITHUB_OUTPUT: '', GITHUB_STEP_SUMMARY: '' } }));

test('window: every ready PR is open with no label; only drafts are closed; other events are never windowed', () => {
  assert.equal(windowFor({ event: 'pull_request' }).open, true);
  assert.equal(windowFor({ event: 'pull_request', draft: false }).open, true);
  assert.equal(windowFor({ event: 'pull_request', draft: true }).open, false);
  for (const event of ['push', 'workflow_dispatch', 'merge_group', 'request']) assert.equal(windowFor({ event }).open, true, event);
});

test('window: closed with heavy jobs selected defers them all; nothing selected is never deferred', () => {
  const heavy = { include: jobsFor(['packages/kernel/src/x.ts']).include, smoke: true };
  const closed = windowFor({ event: 'pull_request', draft: true }), open = windowFor({ event: 'pull_request' });
  assert.deepEqual(windowed(heavy, closed), { include: [], smoke: false, deferred: true, why: closed.why });
  assert.deepEqual(windowed(heavy, open), { ...heavy, deferred: false, why: open.why });
  assert.equal(windowed({ include: [], smoke: false }, closed).deferred, false);
  assert.equal(windowed({ include: [], smoke: true }, closed).deferred, true, 'the smoke alone is heavy work too');
  const already = windowed(heavy, windowFor({ event: 'request' }), { greenAtHead: true });
  assert.deepEqual([already.include, already.smoke, already.deferred], [[], false, false]);
  assert.equal(windowed(heavy, closed, { greenAtHead: true }).deferred, true, 'an earlier green never opens a closed window');
});

test('window CLI: the outputs ci.yml reads, for a draft, a ready PR with no label and a requested run', () => {
  const server = ['--files', 'packages/kernel/src/x.ts'];
  const out = run(...server, '--event', 'pull_request', '--draft', 'true');
  assert.deepEqual([out.matrix, out.any, out.smoke, out.deferred], [[], 'false', 'false', 'true']);
  assert.ok(out.selected.includes('types-web'), 'the deferred jobs are still reported');
  assert.ok(out.daily.includes('packages'), 'and the heavy legs left to after the merge');
  const inside = run(...server, '--event', 'pull_request', '--draft', 'false');
  assert.deepEqual([inside.any, inside.smoke, inside.deferred], ['true', 'false', 'false'], 'a ready PR runs with no label');
  assert.deepEqual(inside.matrix, names(['packages/kernel/src/x.ts']).filter(n => !JOBS.find(j => j.name === n).heavy));
  const requested = run(...server, '--event', 'request');
  assert.deepEqual([requested.scope, requested.deferred, requested.matrix], ['scoped', 'false', names(['packages/kernel/src/x.ts'])], 'a request is path-scoped, not full');
  assert.deepEqual(run(...server, '--event', 'request', '--green-at-head', 'true').matrix, []);
  const docs = run('--files', 'docs/a.md', '--event', 'pull_request', '--draft', 'true');
  assert.deepEqual([docs.deferred, docs.any, docs.smoke], ['false', 'false', 'false']);
  for (const event of FULL_EVENTS) assert.equal(run('--files', 'docs/a.md', '--event', event).deferred, 'false', event);
});

test('greenAtHead: the newest uncancelled ci run at the head passed, and none newer is running', () => {
  const r = (id, status, conclusion = null) => ({ id, status, conclusion });
  assert.equal(greenAtHead([]), false);
  assert.equal(greenAtHead([r(1, 'completed', 'success')]), true);
  assert.equal(greenAtHead([r(1, 'completed', 'success'), r(2, 'completed', 'failure')]), false, 'a deferred or failed newer run');
  assert.equal(greenAtHead([r(1, 'completed', 'success'), r(2, 'completed', 'cancelled')]), true, 'cancelled says nothing');
  assert.equal(greenAtHead([r(1, 'completed', 'success'), r(2, 'in_progress')]), false, 'a newer run is still going');
  assert.equal(greenAtHead([r(1, 'completed', 'success'), r(2, 'in_progress')], 2), true, 'a run never counts itself');
});

// Gene, 18 Nov (startup mode): the heavy legs run in the daily full run on main and before a release, not per change.
const HEAVY = JOBS.filter(j => j.heavy).map(j => j.name);
const SERVER = ['--files', 'packages/kernel/src/x.ts'];

test('heavy legs: pull_request, merge_group and push runs select none; the daily, manual and requested runs select them', () => {
  assert.deepEqual(HEAVY, ['packages', ...LEGS('launcher')]);
  for (const event of ['pull_request', 'merge_group', 'push']) {
    assert.deepEqual(lightOnly(JOBS, event).daily, HEAVY, event);
    assert.equal(lightOnly(JOBS, event).include.some(j => j.heavy), false, event);
  }
  for (const event of ['schedule', 'workflow_dispatch', 'request']) assert.deepEqual(lightOnly(JOBS, event), { include: JOBS.filter(j => !j.within), daily: [] }, event);
  const light = ['types-web'];
  const pr = run(...SERVER, '--event', 'pull_request', '--draft', 'false', '--labels', '["merge:ready"]');
  assert.deepEqual(pr.matrix, light, 'the light legs the paths pick still run on the PR');
  assert.equal(pr.smoke, 'false', 'and not the smoke, which a package change does not select');
  assert.deepEqual(pr.daily, names(['packages/kernel/src/x.ts']).filter(n => HEAVY.includes(n)));
  const group = run(...SERVER, '--event', 'merge_group');
  assert.deepEqual([group.matrix, group.smoke, group.deferred], [light, 'false', 'false'], 'the queue runs the same light legs');
  assert.deepEqual(group.daily, pr.daily);
  const push = run(...SERVER, '--event', 'push');
  assert.deepEqual([push.matrix, push.smoke, push.daily], [light, 'false', pr.daily], 'a push to main runs the same light set as its merge group');
  for (const event of FULL_EVENTS) {
    const main = run(...SERVER, '--event', event);
    assert.deepEqual([main.matrix, main.daily], [FULL_RUN, []], `${event}: every heavy leg runs`);
  }
  // a change whose paths pick only heavy legs has nothing of its own to run, so it is never deferred
  const only = run('--files', 'tools/body-authoring/a.test.mjs', '--event', 'pull_request', '--draft', 'true', '--labels', '[]');
  assert.deepEqual([only.matrix, only.daily, only.deferred], [[], names(['tools/body-authoring/a.test.mjs']), 'false']);
  assert.deepEqual(run('--files', 'tools/body-authoring/a.test.mjs', '--event', 'merge_group').matrix, []);
});

test('ci-ok: a ready pull_request with only light legs green passes; a failed leg or a deferred run still fails', () => {
  const workflow = readFileSync(fileURLToPath(new URL('../workflows/ci.yml', import.meta.url)), 'utf8');
  const ok = workflow.slice(workflow.indexOf('\n  ci-ok:'));
  const script = ok.slice(ok.indexOf('        run: |\n', ok.indexOf('SCOPE:')) + 15).split('\n').filter(l => l.startsWith('          ')).map(l => l.slice(10)).join('\n');
  assert.match(script, /test "\$SCOPE" = success/);
  const verdict = env => { try { execFileSync('bash', ['-e', '-c', script], { env: { PATH: process.env.PATH, ...env }, stdio: 'ignore' }); return 'pass'; } catch { return 'fail'; } };
  const pr = run('--files', 'apps/web/src/main.ts', '--event', 'pull_request', '--draft', 'false', '--labels', '["ci:run"]');
  assert.equal(pr.deferred, 'false', 'the deferral step does not run');
  assert.equal(pr.smoke, 'true');
  const needs = { SCOPE: 'success', REPO: 'success', QUALIFY: 'success', ANY: pr.any, SMOKE: 'success', SMOKE_SELECTED: pr.smoke, BUNDLE: 'skipped', BUNDLE_SELECTED: pr.bundle };
  assert.equal(pr.bundle, 'false', 'a page change does not move the release bundle');
  assert.equal(verdict(needs), 'pass');
  assert.equal(verdict({ ...needs, BUNDLE_SELECTED: 'true', BUNDLE: 'success' }), 'pass');
  assert.equal(verdict({ ...needs, BUNDLE_SELECTED: 'true', BUNDLE: 'failure' }), 'fail', 'the release bundle check failed (#6367)');
  assert.equal(verdict({ ...needs, BUNDLE_SELECTED: 'true', BUNDLE: 'skipped' }), 'fail', 'a selected bundle check that did not run');
  assert.equal(verdict({ ...needs, QUALIFY: 'failure' }), 'fail', 'a light leg that failed');
  assert.equal(verdict({ ...needs, SMOKE: 'failure' }), 'fail');
  const none = run('--files', 'docs/a.md', '--event', 'pull_request', '--draft', 'false', '--labels', '["ci:run"]');
  assert.equal(verdict({ ...needs, ANY: none.any, QUALIFY: 'skipped', SMOKE_SELECTED: none.smoke, SMOKE: 'skipped' }), 'pass', 'nothing of its own to run');
  assert.match(ok, /if: needs\.scope\.outputs\.deferred == 'true'[\s\S]*?exit 1/, 'outside the window a deferred run still fails');
});

test('green at head: a requested run reads only requested runs, since a pull_request pass covers no heavy leg', () => {
  const r = (id, event, conclusion = 'success') => ({ id, event, status: 'completed', conclusion });
  const runs = [r(1, 'workflow_dispatch', 'failure'), r(2, 'pull_request')];
  assert.equal(greenAtHead(runs), true, 'a label run repeats the newest result');
  assert.equal(greenAtHead(runs, null, ['workflow_dispatch']), false);
  assert.equal(greenAtHead([r(1, 'workflow_dispatch'), r(2, 'pull_request', 'failure')], null, ['workflow_dispatch']), true);
  const workflow = readFileSync(fileURLToPath(new URL('../workflows/ci.yml', import.meta.url)), 'utf8');
  assert.match(workflow, /EVENTS: \$\{\{ github\.event_name == 'workflow_dispatch' && 'workflow_dispatch' \|\| '' \}\}/);
  assert.match(workflow, /--self "\$GITHUB_RUN_ID" --events "\$EVENTS"/);
});

test('ci.yml: a label starts no run; a push replaces the PR\'s older run (F1)', () => {
  const workflow = readFileSync(fileURLToPath(new URL('../workflows/ci.yml', import.meta.url)), 'utf8');
  const job = name => workflow.slice(workflow.indexOf(`\n  ${name}:\n`) + 1).split(/\n  [a-z-]+:\n/)[0];
  assert.doesNotMatch(workflow, /github\.event\.label\.name|labeled/);
  assert.equal(job('repo').match(/^    if: (.*)$/m)[1], "needs.scope.outputs.green != 'true'", 'repo skips only on a green head');
  const ok = job('ci-ok');
  assert.doesNotMatch(ok, /^    name: /m, 'the job is always named ci-ok');
  assert.equal(ok.match(/^    if: (.*)$/m)[1], 'always()');
  assert.match(workflow.match(/^  group: (.*)$/m)[1], /format\('ci-\{0\}', github\.event\.pull_request\.number \|\| inputs\.pr \|\| github\.ref\)/);
  assert.match(workflow, /cancel-in-progress: \$\{\{ github\.event_name == 'push' \|\| github\.event_name == 'pull_request' \}\}/);
  assert.match(job('scope'), /green --repo "\$GITHUB_REPOSITORY" --sha "\$HEAD_SHA" --self/);
});

test('green at the head does no heavy work in an open window, and a draft stays deferred', () => {
  const heavy = { include: [{ name: 'server-0' }], smoke: true };
  const win = windowFor({ event: 'pull_request' });
  assert.deepEqual(windowed(heavy, win, { greenAtHead: true }), { include: [], smoke: false, deferred: false, green: true, why: 'a ci run at this head already passed' });
  assert.deepEqual(windowed(heavy, win).include, heavy.include);
  assert.equal(windowed(heavy, windowFor({ event: 'pull_request', draft: true })).deferred, true, 'a draft stays deferred');
});

test('ci.yml: the window reaches the scope step, and a deferred run fails ci-ok', () => {
  const workflow = readFileSync(fileURLToPath(new URL('../workflows/ci.yml', import.meta.url)), 'utf8');
  assert.match(workflow, /--draft "\$DRAFT" --green-at-head "\$GREEN"/);
  // F1: every push to a ready PR runs once; a label starts no run
  assert.match(workflow, /types: \[opened, synchronize, reopened, ready_for_review\]/);
  assert.doesNotMatch(workflow, /labeled|LABELS/);
  const ok = workflow.slice(workflow.indexOf('\n  ci-ok:'));
  assert.match(ok, /if: needs\.scope\.outputs\.deferred == 'true'[\s\S]*?exit 1/);
});

test('ci.yml: a merge group runs no test again; ci-ok there waits only for group-check (F1, B1-8)', () => {
  const workflow = readFileSync(fileURLToPath(new URL('../workflows/ci.yml', import.meta.url)), 'utf8');
  const scope = workflow.slice(workflow.indexOf('\n  scope:'), workflow.indexOf('\n  repo:'));
  assert.match(scope, /if: github\.event_name != 'merge_group'/);
  // repo, qualify and smoke need scope with no status function in their `if`, so they skip with it
  for (const job of ['repo', 'qualify', 'smoke']) {
    const body = workflow.slice(workflow.indexOf(`\n  ${job}:`));
    assert.match(body.slice(0, body.indexOf('runs-on')), /needs: scope\n    if: needs\.scope\.outputs\./, job);
  }
  const ok = workflow.slice(workflow.indexOf('\n  ci-ok:'));
  const script = ok.slice(ok.indexOf('        run: |\n', ok.indexOf('SCOPE:')) + 15).split('\n').filter(l => l.startsWith('          ')).map(l => l.slice(10)).join('\n');
  const verdict = env => { try { execFileSync('bash', ['-e', '-c', script], { env: { PATH: process.env.PATH, ...env }, stdio: 'ignore' }); return 'pass'; } catch { return 'fail'; } };
  const skipped = { SCOPE: 'skipped', REPO: 'skipped', QUALIFY: 'skipped', SMOKE: 'skipped', ANY: '', SMOKE_SELECTED: '', GREEN: '' };
  assert.equal(verdict({ ...skipped, EVENT: 'merge_group', GROUP: 'success' }), 'pass');
  assert.equal(verdict({ ...skipped, EVENT: 'merge_group', GROUP: 'failure' }), 'fail', 'a group that does not compile fails');
  assert.equal(verdict({ ...skipped, EVENT: 'merge_group', GROUP: 'skipped' }), 'fail', 'a group-check that did not run fails');
  assert.equal(verdict({ ...skipped, EVENT: 'pull_request', GROUP: 'skipped' }), 'fail', 'everything skipped anywhere else fails');
});

// Low-risk paths (Gene, 17 Nov): a change confined to entry, content, form-rules, docs or changelog fragments runs no
// server, smoke (e2e), walk (packages) or bundle (types-web) job; it keeps repo (always), the entry tests and the
// form-rules tests (soul-tools).
const SKIPPED = JOBS.filter(j => ['packages', 'types-web', 'launcher', 'client-cli'].includes(j.kind)).map(j => j.name);
const LOW = ['tools/entry/check.mjs', 'content/kinds/seating/bench.json', 'content/asks/a.json', 'content/moves/a.json', 'packages/form-rules/cases/kettle.json', 'docs/testing.md', 'changes/a-fragment.md', 'README.md'];

test('low-risk: a diff confined to the allowlist runs soul-tools, kinds (and the v2 legs, which read content/kinds and moves) only: no server, smoke, walk or bundle job', () => {
  const plan = jobsFor(LOW);
  assert.equal(plan.scope, 'low-risk');
  assert.deepEqual(plan.include.map(j => j.name), ['soul-tools', 'kinds', ...V2_NAMES]);
  assert.deepEqual(names(LOW.filter(f => !/^(?:content\/(?:kinds|moves)|packages\/form-rules\/cases)\//.test(f))), ['soul-tools', 'kinds']);
  for (const n of SKIPPED) assert.ok(!names(LOW).includes(n), n);
  assert.equal(smokeFor(LOW), false);
  for (const f of LOW) assert.deepEqual(names([f]).filter(n => SKIPPED.includes(n)), [], f);
  assert.deepEqual(names(['changes/a.md']), [], 'a fragment alone runs no job');
  assert.deepEqual(names(['docs/site/limits.md']), [], 'no other docs page runs a job');
  assert.deepEqual(names(['docs/site/client/talk.md', 'tools/docs/lint.mjs']), ['soul-tools'], '#8840: the client\'s generated pages and the docs tools run their tests');
  // the soul-tools job runs the launcher test that reads content/kinds; the kinds job the entry and form-rules tests
  const workflow = readFileSync(fileURLToPath(new URL('../workflows/ci.yml', import.meta.url)), 'utf8');
  const tools = workflow.slice(workflow.indexOf('            soul-tools)'), workflow.indexOf('            kinds)'));
  const kinds = workflow.slice(workflow.indexOf('            kinds)'), workflow.indexOf('            v2)'));
  assert.ok(tools.includes('tools/world-launcher/soul/card-search.test.mjs'));
  for (const t of ['tools/entry/*.test.mjs', 'packages/form-rules/src/*.test.ts']) assert.ok(kinds.includes(t) && !tools.includes(t), t);
});

test('low-risk: form-rules source keeps the web jobs, because apps/web imports it', () => {
  assert.deepEqual(names(['packages/form-rules/src/looks.ts']).sort(), ['kinds', 'soul-tools', 'types-web', 'web-0', 'web-1', 'web-2']);
  const importer = readFileSync(fileURLToPath(new URL('../../apps/web/src/gen-mesh/vocab-look.ts', import.meta.url)), 'utf8');
  assert.match(importer, /packages\/form-rules\/src\/looks\.ts/);
});

test('low-risk: exact prefixes; one file outside the allowlist runs the full battery', () => {
  for (const f of ['content/other/a.json', 'contents/kinds/a.json', 'tools/entryx/a.mjs', 'packages/form-rules-x/a.ts', 'AGENTS.md', 'CLAUDE.md', 'apps/docs/a.md'])
    assert.notEqual(jobsFor([...LOW, f]).scope, 'low-risk', f);
  // a PR carries a changelog fragment, which the path map does not name: beside any outside file, every job runs
  for (const f of ['mars/viewer/x.js', 'tools/proof/tier.mjs', 'AGENTS.md', 'pnpm-lock.yaml', '.github/workflows/ci.yml'])
    assert.deepEqual(names([...LOW, f]), BY_DIFF_NO_PIN, f);
  assert.deepEqual(names(['tools/entry/check.mjs', 'mars/viewer/x.js']), BY_DIFF_NO_PIN, 'an unmapped path, no fragment');
  assert.equal(smokeFor([...LOW, 'apps/web/src/main.ts']), true);
  assert.equal(smokeFor([...LOW, 'packages/kernel/src/x.ts']), false, 'a package change does not select the smoke');
});

test('low-risk: an empty, missing or unreadable diff runs the full battery', () => {
  for (const files of [[], null, undefined]) {
    assert.equal(jobsFor(files).scope, 'full', String(files));
    assert.deepEqual(names(files), JOBS.map(j => j.name), String(files));
    assert.equal(smokeFor(files), true, String(files));
  }
  assert.equal(changedFiles('abc', 'def', () => { throw Error('bad object'); }), null);
  const light = JOBS.filter(j => !j.heavy && !j.fullOnly).map(j => j.name);
  for (const [event, matrix] of [['pull_request', light], ['merge_group', light], ['push', light], ['schedule', FULL_RUN]]) {
    const empty = run('--files', '', '--event', event, '--labels', '["ci:run"]');
    assert.deepEqual([empty.scope, empty.matrix, empty.smoke], ['full', matrix, 'true'], event);
  }
});

test('low-risk: a merge group of two allowlist PRs is scoped; one with an unmapped path in it runs every light leg', () => {
  const a = ['tools/entry/format.mjs', 'changes/sa-f6c.md'], b = ['content/kinds/kitchen/kettle.json', 'packages/form-rules/cases/kettle.json', 'changes/sa-d3.md'];
  const group = run('--files', [...a, ...b].join(','), '--event', 'merge_group');
  assert.deepEqual([group.scope, group.matrix, group.smoke, group.deferred, group.any], ['low-risk', ['soul-tools', 'kinds', ...V2_NAMES], 'false', 'false', 'true']);
  const mixed = run('--files', [...a, ...b, 'mars/viewer/x.js', 'changes/mars.md'].join(','), '--event', 'merge_group');
  assert.deepEqual([mixed.scope, mixed.matrix, mixed.smoke], ['full', JOBS.filter(j => !j.heavy && !j.fullOnly && BY_DIFF_NO_PIN.includes(j.name)).map(j => j.name), 'false'], 'an unmapped path outside the smoke paths selects no smoke');
});

test('v2-worldd-nightly, v2-worldd-slots, v2-worldd-rack and the facts legs run only in the daily and manual full runs, the runs where ci.sh runs their tests', () => {
  for (const leg of ['v2-worldd-nightly', 'v2-worldd-slots', 'v2-worldd-rack', 'v2-facts-sim-0', 'v2-facts-sim-1', ...[0, 1, 2, 3, 4, 5, 6].map(k => `v2-facts-worldd-${k}`), 'v2-facts-tools']) {
    for (const event of ['schedule', 'workflow_dispatch']) assert.ok(run('--files', '', '--event', event).matrix.includes(leg), event);
    for (const event of ['pull_request', 'merge_group', 'push', 'request']) assert.ok(!run('--files', '', '--event', event, '--labels', '["ci:run"]').matrix.includes(leg), event);
    for (const f of ['v2/crates/worldd/tests/edit_served.rs', 'v2/crates/sim/tests/routes.rs', 'v2/tools/import-eden/export/export.ts', '.github/workflows/ci.yml']) assert.ok(!names([f]).includes(leg), f);
  }
  // The facts legs export with the workspace's packages: the matrix carries `pnpm`, and ci.yml installs for it (#6365).
  for (const leg of ['v2-facts-sim-0', 'v2-facts-sim-1', ...[0, 1, 2, 3, 4, 5, 6].map(k => `v2-facts-worldd-${k}`), 'v2-facts-tools']) assert.equal(JOBS.find(j => j.name === leg).pnpm, true, leg);
});

test('v2-worldd-rack only reports (#6397): ci.yml lets it fail, ci-ok reads it only through qualify, the nightly report skips it', () => {
  assert.deepEqual(JOBS.filter(j => j.report).map(j => j.name), ['v2-worldd-rack']);
  assert.deepEqual(REPORT_ONLY, JOBS.filter(j => j.report).map(j => j.name));
  const rack = run('--files', '', '--event', 'schedule');
  assert.ok(rack.matrix.includes('v2-worldd-rack'));
  const workflow = readFileSync(fileURLToPath(new URL('../workflows/ci.yml', import.meta.url)), 'utf8');
  const qualify = /^  qualify:[\s\S]*?(?=^  \S)/m.exec(workflow)?.[0] ?? '';
  assert.match(qualify, /^    continue-on-error: \$\{\{ matrix\.report \|\| false \}\}$/m);
  assert.doesNotMatch(workflow.slice(workflow.indexOf('\n  ci-ok:')), /rack/, 'ci-ok names no rack job of its own');
  // ci.sh: the leg runs only in a full run, picks its tests by the `rack` reason, and fails only on the build.
  const ci = readFileSync(fileURLToPath(new URL('../../v2/tools/ci.sh', import.meta.url)), 'utf8');
  assert.match(ci, /^if on worldd-rack && \[\[ -n \$full \]\]; then tests_worldd_rack; fi$/m);
  const fn = /^tests_worldd_rack\(\) \{[\s\S]*?^\}/m.exec(ci)?.[0] ?? '';
  assert.match(fn, /#\\\[ignore = "rack/);
  assert.match(fn, /step tests-worldd-rack-build cargo test -p worldd --locked --test edit_served --no-run\n/);
  assert.match(fn, /\|\| true\n/);
});


// A label run at a head whose newest ci run passed: only scope and ci-ok run (18 Nov). The green step used the gh CLI,
// which the light self-hosted runners lack, so it always answered nothing and every label re-ran the light legs.
test('green at head: read with fetch and GH_TOKEN, no gh CLI; a failed read is not green', async () => {
  const runs = [{ id: 1, event: 'pull_request', status: 'completed', conclusion: 'success', head_sha: 'abc', path: '.github/workflows/ci.yml' }, { id: 2, event: 'pull_request', status: 'in_progress', conclusion: null }];
  let seen;
  const get = async (url, init) => { seen = { url, auth: init.headers.authorization }; return { ok: true, json: async () => ({ workflow_runs: runs }) }; };
  assert.deepEqual(await ciRunsAt('o/r', 'abc', { token: 't', api: 'https://api.example', fetch: get }), runs);
  assert.deepEqual(seen, { url: 'https://api.example/repos/o/r/actions/workflows/ci.yml/runs?head_sha=abc&per_page=100', auth: 'Bearer t' });
  assert.equal(await greenCommand({ repo: 'o/r', sha: 'abc', self: 2 }, { token: 't', fetch: get }), 'true', 'the label run itself never counts');
  assert.equal(await greenCommand({ repo: 'o/r', sha: 'abc', self: 9 }, { token: 't', fetch: get }), 'false', 'a newer run still going');
  const warn = console.error; console.error = () => {};
  try {
    assert.equal(await greenCommand({ repo: 'o/r', sha: 'abc' }, { fetch: async () => ({ ok: false, status: 403 }) }), 'false');
    assert.equal(await greenCommand({ repo: 'o/r', sha: 'abc' }, { fetch: async () => { throw new Error('offline'); } }), 'false');
  } finally { console.error = warn; }
  assert.doesNotMatch(readFileSync(fileURLToPath(new URL('./ci-scope.mjs', import.meta.url)), 'utf8'), /execFileSync\('gh'/);
});

// Shape retained from the actual sibling draft failure: scope/repo passed, the matrix and smoke never ran,
// and only the closed-window step failed. These are API metadata, not invented success statuses.
const RECEIPT_SHA = 'a'.repeat(40);
const receiptRun = (id, conclusion = 'failure') => ({ id, head_sha: RECEIPT_SHA, path: '.github/workflows/ci.yml', event: 'pull_request', status: 'completed', conclusion });
const receiptStep = (name, conclusion = 'success') => ({ name, status: 'completed', conclusion });
const aggregateName = 'Run echo "scope=$SCOPE repo=$REPO qualify=$QUALIFY jobs_selected=$ANY smoke=$SMOKE smoke_selected=$SMOKE_SELECTED green_at_head=$GREEN"';
const receiptJob = (id, name, conclusion = 'success', steps = [receiptStep('Run assigned checks')]) => ({ run_id: id, head_sha: RECEIPT_SHA, name, status: 'completed', conclusion, steps });
const deferredJobs = id => ({ total_count: 5, jobs: [receiptJob(id, 'scope'), receiptJob(id, 'repo'), receiptJob(id, 'matrix.name', 'skipped', []), receiptJob(id, 'smoke', 'skipped', []), receiptJob(id, 'ci-ok', 'failure', [receiptStep('Set up job'), receiptStep('Full CI deferred', 'failure'), receiptStep(aggregateName, 'skipped'), receiptStep('Complete job')])] });
const qualifiedJobs = id => ({ total_count: 4, jobs: ['scope', 'repo', 'ci-ok', 'v2-rust'].map(name => receiptJob(id, name)) });

test('deferred receipt: only verified closed-window siblings can precede an actual exact-head qualification', () => {
  const runs = [receiptRun(3), receiptRun(2), receiptRun(1, 'success')];
  const evidence = new Map([[3, deferredJobs(3)], [2, deferredJobs(2)], [1, qualifiedJobs(1)]]);
  assert.equal(deferredOnly(runs[0], evidence.get(3), RECEIPT_SHA), true);
  assert.deepEqual(deferredReceipt(runs, evidence, { sha: RECEIPT_SHA }), { green: true, receipt: 1, deferred: [3, 2] });
  assert.deepEqual(deferredReceipt(runs, new Map(), { sha: RECEIPT_SHA }), { inspect: 3 });
  for (const change of [r => r.head_sha = 'b'.repeat(40), r => r.path = 'other.yml', r => r.status = 'queued', r => r.status = 'in_progress', r => r.conclusion = 'cancelled', r => r.conclusion = 'skipped']) {
    const altered = structuredClone(runs); change(altered[0]);
    assert.deepEqual(deferredReceipt(altered, evidence, { sha: RECEIPT_SHA }), { green: false });
  }
  const many = [...Array.from({ length: 8 }, (_, i) => receiptRun(i + 2)), receiptRun(1, 'success')];
  const all = new Map(many.map(r => [r.id, r.conclusion === 'success' ? qualifiedJobs(r.id) : deferredJobs(r.id)]));
  assert.deepEqual(deferredReceipt(many, all, { sha: RECEIPT_SHA }), { green: false }, 'eight inspected deferrals never reach a ninth run');
});

test('deferred receipt: missing, mixed, genuine failure or mismatched job evidence blocks every older pass', () => {
  const variants = [
    e => e.jobs[0].conclusion = 'failure',
    e => e.jobs[1].steps.push(receiptStep('unexpected failure', 'failure')),
    e => e.jobs[2] = receiptJob(2, 'v2-rust', 'failure'),
    e => e.jobs[3].steps.push(receiptStep('unexpected work')),
    e => e.jobs[4].steps[1].name = 'actual qualification failed',
    e => e.jobs[4].steps[2].conclusion = 'failure',
    e => e.jobs[4].steps.pop(),
    e => e.jobs[0].run_id = 99,
    e => e.jobs[0].head_sha = 'b'.repeat(40),
    e => e.jobs[0].status = 'in_progress',
    e => e.jobs[0].steps = [],
    e => delete e.jobs[0].steps,
    e => e.jobs[0].name = 'repo',
    e => e.total_count++,
    e => e.jobs.pop(),
    e => e.jobs[0].steps[0].conclusion = null,
  ];
  const runs = [receiptRun(2), receiptRun(1, 'success')];
  for (const mutate of variants) {
    const newer = deferredJobs(2); mutate(newer);
    assert.deepEqual(deferredReceipt(runs, new Map([[2, newer], [1, qualifiedJobs(1)]]), { sha: RECEIPT_SHA }), { green: false }, String(mutate));
  }
  for (const mutate of [e => e.jobs.pop(), e => e.jobs[3].conclusion = 'failure', e => e.jobs[3].steps = [], e => e.jobs[3].head_sha = 'b'.repeat(40), e => e.jobs[0].run_id = 88]) {
    const older = qualifiedJobs(1); mutate(older);
    assert.deepEqual(deferredReceipt(runs, new Map([[2, deferredJobs(2)], [1, older]]), { sha: RECEIPT_SHA }), { green: false }, 'the older qualification itself needs complete proof');
  }
  const manual = { ...runs[0], event: 'workflow_dispatch' };
  assert.equal(deferredOnly(manual, deferredJobs(2), RECEIPT_SHA), false, 'requested runs cannot have a closed PR window');
  assert.deepEqual(deferredReceipt([runs[0], { ...runs[1], head_sha: 'b'.repeat(40) }], new Map([[2, deferredJobs(2)], [1, qualifiedJobs(1)]]), { sha: RECEIPT_SHA }), { green: false }, 'an older pass at another SHA is never reused');
  assert.deepEqual(deferredReceipt([manual, runs[1]], new Map([[2, deferredJobs(2)], [1, qualifiedJobs(1)]]), { sha: RECEIPT_SHA, events: ['workflow_dispatch'] }), { green: false }, 'requested-event separation still blocks a failed request');
});

test('green command: bounded metadata lookup reuses the receipt, annotates it and never writes a status', async () => {
  const calls = [], notices = [], original = console.error;
  const runs = [receiptRun(2), receiptRun(1, 'success')];
  const evidence = new Map([[2, deferredJobs(2)], [1, qualifiedJobs(1)]]);
  const get = async (url, init) => {
    calls.push({ url, method: init.method ?? 'GET' });
    const id = /\/runs\/(\d+)\/jobs\?/.exec(url)?.[1];
    return { ok: true, json: async () => id ? evidence.get(Number(id)) : { workflow_runs: runs } };
  };
  console.error = s => notices.push(s);
  try {
    assert.equal(await greenCommand({ repo: 'o/r', sha: RECEIPT_SHA, self: 3 }, { fetch: get }), 'true');
    assert.equal(calls.length, 3);
    assert.ok(calls.every(c => c.method === 'GET'));
    assert.match(notices[0], /Reused ci receipt 1; verified deferred runs 2/);
    assert.equal(await greenCommand({ repo: 'o/r', sha: 'b'.repeat(40), self: 3 }, { fetch: get }), 'false');
    evidence.delete(2);
    assert.equal(await greenCommand({ repo: 'o/r', sha: RECEIPT_SHA, self: 3 }, { fetch: get }), 'false');
    assert.equal(await greenCommand({ repo: 'o/r', sha: RECEIPT_SHA }, { fetch: async () => ({ ok: false, status: 403 }) }), 'false');
  } finally { console.error = original; }
});

test('green at head: a green head selects nothing and outputs green; a push, a closed window or a red head runs as today', () => {
  const ready = [...SERVER, '--event', 'pull_request', '--draft', 'false'];
  const green = run(...ready, '--green-at-head', 'true');
  assert.deepEqual([green.matrix, green.any, green.smoke, green.deferred, green.green], [[], 'false', 'false', 'false', 'true']);
  const red = run(...ready, '--green-at-head', 'false');
  assert.deepEqual([red.any, red.smoke, red.green], ['true', 'false', 'false'], 'a head that was not green runs its jobs (the old server selects no smoke, #6564)');
  const closed = run(...SERVER, '--event', 'pull_request', '--draft', 'true', '--green-at-head', 'true');
  assert.deepEqual([closed.deferred, closed.green], ['true', 'false'], 'an earlier green never opens a closed window');
  for (const event of ['merge_group', 'push']) assert.equal(run(...SERVER, '--event', event).green, 'false', event);
  // ci.yml only asks on a requested run: a pull_request, a merge group and a push never read green at head
  const workflow = readFileSync(fileURLToPath(new URL('../workflows/ci.yml', import.meta.url)), 'utf8');
  assert.match(workflow, /- id: green\n        name: Already green at this head\n        if: github\.event_name == 'workflow_dispatch' && inputs\.pr != ''\n/);
  assert.match(workflow, /^      green: \$\{\{ steps\.scope\.outputs\.green \}\}$/m);
});

test('ci-ok: on a green head it passes with repo, qualify and smoke skipped; a skipped repo fails anywhere else', () => {
  const workflow = readFileSync(fileURLToPath(new URL('../workflows/ci.yml', import.meta.url)), 'utf8');
  const ok = workflow.slice(workflow.indexOf('\n  ci-ok:'));
  assert.match(ok, /GREEN: \$\{\{ needs\.scope\.outputs\.green \}\}/);
  const script = ok.slice(ok.indexOf('        run: |\n', ok.indexOf('SCOPE:')) + 15).split('\n').filter(l => l.startsWith('          ')).map(l => l.slice(10)).join('\n');
  const verdict = env => { try { execFileSync('bash', ['-e', '-c', script], { env: { PATH: process.env.PATH, ...env }, stdio: 'ignore' }); return 'pass'; } catch { return 'fail'; } };
  const g = run(...SERVER, '--event', 'pull_request', '--draft', 'false', '--labels', '["merge:ready"]', '--green-at-head', 'true');
  const skipped = { SCOPE: 'success', REPO: 'skipped', QUALIFY: 'skipped', ANY: g.any, SMOKE: 'skipped', SMOKE_SELECTED: g.smoke, GREEN: g.green, BUNDLE: 'skipped', BUNDLE_SELECTED: g.bundle };
  assert.equal(g.bundle, 'false', 'a green head runs no bundle check');
  assert.equal(verdict(skipped), 'pass');
  assert.equal(verdict({ ...skipped, GREEN: 'false' }), 'fail', 'repo skipped without a green head');
  assert.equal(verdict({ ...skipped, SCOPE: 'failure' }), 'fail');
  assert.equal(verdict({ ...skipped, REPO: 'success', GREEN: '' }), 'pass', 'an ordinary run, green unset');
});

// B1-8: a merge group compiles its combined code (cargo check of v2, tsc of apps/web, by what changed); nothing else
// runs again, and a pull request or a push never runs it.
test('a merge group compiles what it changed: v2 with cargo check, the web app with tsc', async () => {
  const { groupChecks } = await import('./ci-scope.mjs');
  const g = (...files) => groupChecks(files);
  assert.deepEqual(g('v2/crates/worldd/src/acts.rs'), { rust: true, web: false });
  assert.deepEqual(g('v2/Cargo.lock'), { rust: true, web: false });
  assert.deepEqual(g('content/moves/nod.json'), { rust: true, web: false }, 'worldd includes the content moves');
  assert.deepEqual(g('apps/web/src/LiveWorld.tsx'), { rust: false, web: true });
  assert.deepEqual(g('v2/web/src/source/worker.ts'), { rust: false, web: true }, 'apps/web bundles the v2 reader');
  assert.deepEqual(g('pnpm-lock.yaml'), { rust: false, web: true });
  assert.deepEqual(g('docs/testing.md', 'v2/docs/TRUNK.md', 'v2/crates/sim/README.md'), { rust: false, web: false });
  assert.deepEqual(g('v2/client/served/serve.mjs'), { rust: false, web: false });
  assert.deepEqual(g('.github/workflows/ci.yml'), { rust: true, web: true });
  assert.deepEqual(groupChecks(null), { rust: true, web: true }, 'no diff: both');
  const workflow = readFileSync(fileURLToPath(new URL('../workflows/ci.yml', import.meta.url)), 'utf8');
  const job = workflow.slice(workflow.indexOf('\n  group-check:'), workflow.indexOf('\n  ci-ok:'));
  assert.match(job, /if: github\.event_name == 'merge_group'\n/, 'only in a merge group');
  assert.match(job, /cargo check --workspace --all-targets --locked/);
  assert.match(job, /npx tsc --noEmit -p apps\/web/);
  assert.match(job, /self-hosted/);
  assert.doesNotMatch(job, /cargo test|node --test|pnpm test/, 'compile only');
  const ok = workflow.slice(workflow.indexOf('\n  ci-ok:'));
  assert.match(ok, /needs: \[scope, repo, client-moved, qualify, smoke, release-bundle, group-check\]/, 'ci-ok waits for it');
  assert.match(ok, /merge_group \]; then [^\n]*test "\$GROUP" = success/, 'a merge group passes only when the group compiles');
});

test('client-moved (#6216): under v2/client/ a PR changes only the world\'s side; anything else fails with one line naming soul', () => {
  const workflow = readFileSync(fileURLToPath(new URL('../workflows/ci.yml', import.meta.url)), 'utf8');
  const job = workflow.slice(workflow.indexOf('\n  client-moved:'), workflow.indexOf('\n  qualify:'));
  const side = new RegExp(/WORLD_SIDE: '([^']+)'/.exec(job)[1].replace(/\\\\/g, '\\'));
  const refused = (f) => f.startsWith('v2/client/') && !side.test(f);
  for (const f of ['v2/client/release.json', 'v2/client/README.md', 'v2/client/pin.mjs', 'v2/client/pin.test.mjs', 'v2/client/served/serve.mjs',
    'v2/client/served/switch.mjs', 'v2/client/served/served.test.mjs', 'v2/client/served/switch.test.mjs', 'v2/client/test/compat/pinned/pinned.test.mjs', 'apps/web/src/main.tsx']) assert.equal(refused(f), false, f);
  for (const f of ['v2/client/src/cli/souls.mjs', 'v2/client/skill/SKILL.md', 'v2/client/skills/creator.md', 'v2/client/served/build.mjs', 'v2/client/served/eden.mjs',
    'v2/client/pin.mjs.bak', 'v2/client/test/other.test.mjs']) assert.equal(refused(f), true, f);
  assert.match(job, /select\(\.status != "removed"\)/, 'a deleted file is not client work (#7362)');
  assert.equal(job.match(/::error/g).length, 1, 'one line');
  assert.match(job, /::error[^\n]*soulsimulation\/soul/);
  assert.doesNotMatch(job, /label/i, 'by path, with no label');
  assert.match(workflow.slice(workflow.indexOf('\n  ci-ok:')), /case "\$CLIENT_MOVED" in failure\|cancelled\)/);
});

test('the playtest job runs on tools/playtest changes and the full runs; playtest-nightly only in the full runs (#6669)', () => {
  for (const f of ['tools/playtest/runs/cast.mjs', 'tools/playtest/scenarios/casts/smoke-duo.json']) assert.deepEqual(names([f]), ['playtest'], f);
  assert.ok(names(['.github/scripts/playtest-tests.mjs']).includes('playtest'), 'the list itself (and, as .github, every job)');
  for (const f of ['pnpm-lock.yaml', 'packages/kernel/src/x.ts', 'tools/coordinator/x.mjs']) assert.ok(!names([f]).includes('playtest'), f);
  assert.ok(jobsFor(null).include.some(j => j.name === 'playtest') && jobsFor(null).include.some(j => j.name === 'playtest-nightly'));
  assert.ok(!names(['tools/playtest/x.mjs', 'package.json']).includes('playtest-nightly'));
});

test('the media tools\' recording tests run in the playtest job, which installs ffmpeg, and a change to them picks it (#7684)', () => {
  const root = fileURLToPath(new URL('../..', import.meta.url));
  for (const f of MEDIA) { assert.ok(existsSync(join(root, f)), `${f} is gone`); assert.ok(playtestSet('ci', root).includes(f), f); assert.ok(names([f]).includes('playtest'), f); }
});

test('the proof tools\' page-reading tests run in the playtest job, which installs Chromium, and a change to them or their source picks it (#6497)', () => {
  const root = fileURLToPath(new URL('../..', import.meta.url));
  for (const f of BROWSER) {
    assert.ok(existsSync(join(root, f)), `${f} is gone`); assert.ok(playtestSet('ci', root).includes(f), f);
    for (const g of [f, f.replace(/\.test\.mjs$/, '.mjs')]) { assert.ok(names([g]).includes('playtest'), g); assert.deepEqual(unscopedFiles([g], 'pull_request'), [], g); }
  }
});

test('every tools/playtest test file is in exactly one of the playtest sets or left out with a reason (#6669)', () => {
  const root = fileURLToPath(new URL('../..', import.meta.url));
  const all = playtestTestFiles(root), ci = playtestSet('ci', root), nightly = playtestSet('nightly', root), out = Object.keys(LEFT_OUT);
  for (const f of [...NIGHTLY, ...out]) assert.ok(all.includes(f), `${f} is listed but does not exist`);
  for (const reason of Object.values(LEFT_OUT)) assert.ok(reason.length > 20);
  assert.deepEqual([...ci.filter(f => !MEDIA.includes(f) && !BROWSER.includes(f)), ...nightly, ...out].sort(), all);
  // a floor against a set emptied by mistake; #7806 deleted the old engine's playtest tests (89 left)
  assert.ok(ci.length > 80, `${ci.length} files in the playtest job`);
});

test('a PR that only deletes files passes scope; one that adds an unchecked file still fails (found on PR 7163)', () => {
  const gone = ['tools/soul-repo/stage.mjs', 'tools/soul-repo/stage.test.mjs'];
  assert.deepEqual(unscopedFiles(gone, 'pull_request', gone), [], 'deleted: nothing left to check');
  assert.deepEqual(unscopedFiles([...gone, 'tools/body-authoring/a.mjs'], 'pull_request', gone), ['tools/body-authoring/a.mjs'], 'an added unchecked file');
  assert.deepEqual(unscopedFiles(['tools/body-authoring/a.mjs'], 'pull_request'), ['tools/body-authoring/a.mjs']);
  const calls = [];
  const git = (...a) => { calls.push(a); return gone.join('\n') + '\n'; };
  assert.deepEqual(deletedFiles('main', 'HEAD', git), gone);
  assert.deepEqual(calls[0], ['diff', '--name-only', '--diff-filter=D', 'main...HEAD']);
  assert.deepEqual(deletedFiles('', 'HEAD', git), [], 'a new branch: a full run, nothing deleted');
});

test('the release bundle check runs on what the release bundle reads or installs, and with no diff (#6367)', () => {
  for (const f of ['packages/ground/src/forms.ts', 'v2/client/release.json', 'v2/tools/ops/release/release.sh', 'v2/tools/ops/install.sh',
    'v2/tools/import-body/prepare.mjs', 'v2/web/package-lock.json', '.github/workflows/release-v2.yml', '.github/workflows/ci.yml',
    'pnpm-lock.yaml', 'package.json', 'tools/world-launcher/canonical-appearance.mjs', 'tools/lib/is-main.mjs',
    'v2/tools/origin/origin.mjs', 'worlds/templates/park/facts.json']) assert.equal(bundleFor([f]), true, f);
  for (const f of ['apps/web/src/main.ts', 'v2/crates/sim/src/lib.rs', 'docs/testing.md', 'v2/web/src/main.ts', 'changes/x.md',
    'tools/world-launcher/server.mjs'])
    assert.equal(bundleFor([f]), false, f);
  assert.equal(bundleFor(null), true);
  assert.equal(bundleFor([]), true);
  assert.deepEqual(unscopedFiles(['v2/tools/ops/release/prepare.sh', 'v2/tools/ops/release/bundle-check.sh'], 'pull_request'), [],
    'the bundle check counts as checking the release scripts');
});

test('the release bundle check runs on what the release bundle reads or installs, and with no diff (#6367)', () => {
  for (const f of ['packages/ground/src/forms.ts', 'v2/client/release.json', 'v2/tools/ops/release/release.sh', 'v2/tools/ops/install.sh',
    'v2/tools/import-body/prepare.mjs', 'v2/web/package-lock.json', '.github/workflows/release-v2.yml', '.github/workflows/ci.yml',
    'pnpm-lock.yaml', 'package.json']) assert.equal(bundleFor([f]), true, f);
  for (const f of ['apps/web/src/main.ts', 'v2/crates/sim/src/lib.rs', 'docs/testing.md', 'v2/web/src/main.ts', 'changes/x.md'])
    assert.equal(bundleFor([f]), false, f);
  assert.equal(bundleFor(null), true);
  assert.equal(bundleFor([]), true);
  assert.deepEqual(unscopedFiles(['v2/tools/ops/release/prepare.sh', 'v2/tools/ops/release/bundle-check.sh'], 'pull_request'), [],
    'the bundle check counts as checking the release scripts');
});
