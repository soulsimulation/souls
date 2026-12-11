import test from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { existsSync, mkdtempSync, mkdirSync, writeFileSync, renameSync, readFileSync, symlinkSync } from 'node:fs';
import { tmpdir, homedir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { execFileSync, spawnSync } from 'node:child_process';
import { CI_COVERED, CI_EVENTS, ciEvidence, ciLogSkips, cacheAdd, cacheKey, COMPARISON_ONLY, compareRuns, lookupCache, prepareBundleBaselineCarry, readSuiteRun, suiteTree, DRIVER_ONLY, main, newFailureOutput, parseArgs, parseTap, readRun, scopeFor, storeCache, validateQuarantine, validateRenames, REQUIRED_PACKAGES, REQUIRED_STEPS } from './release-gate.mjs';
import { combineReceipts, publicReceipt } from './ship-receipt.mjs';
import { receiptProblems, releaseReceiptProblems } from '../world-launcher/deploy/ship/root-release.mjs';
import { JOBS } from '../../.github/scripts/ci-scope.mjs';

// Preserve fixture artifacts under the same no-delete rule as release work.
const retireFixture = dir => { const trash = join(homedir(), '.Trash'); mkdirSync(trash, { recursive: true }); renameSync(dir, join(trash, dir.split('/').at(-1) + '-' + Date.now())); };
const manifest = (entries = []) => ({ schemaVersion: 1, entries, scopeExclusions: ['V7', 'V8'].map(step => ({ step, owner: 'gate test fixture', reason: 'Separately owned explicit scope exclusion' })) });
const entry = (id, extra = {}) => ({ step: 'V4-web', id, owner: 'gate test fixture', reason: 'Known fixture failure, isolated by exact assertion', ...extra });
function tap(nodes, { prefix = '', omitEnd = false } = {}) {
  const lines = [prefix, 'TAP version 13'].filter(Boolean), counts = { tests: 0, suites: 0, pass: 0, fail: 0, cancelled: 0, skipped: 0, todo: 0 };
  function render(n, i, depth) {
    const indent = ' '.repeat(depth * 4), status = n.status || 'pass';
    lines.push(`${indent}# Subtest: ${n.name}`);
    if (n.children) { n.children.forEach((c, j) => render(c, j + 1, depth + 1)); lines.push(`${indent}    1..${n.children.length}`); }
    const failure = status === 'fail';
    lines.push(`${indent}${failure ? 'not ok' : 'ok'} ${i} - ${n.name}${['skip', 'todo'].includes(status) ? ` # ${status.toUpperCase()}${n.directive ? ` ${n.directive}` : ''}` : ''}`);
    lines.push(`${indent}  ---`, `${indent}  duration_ms: 1`, `${indent}  type: '${n.suite ? 'suite' : 'test'}'`);
    if (n.source) lines.push(`${indent}  location: '/work/head/${n.source}:4:2'`);
    if (failure) lines.push(`${indent}  failureType: '${n.children ? 'subtestsFailed' : 'testCodeFailure'}'`, `${indent}  error: 'fixture assertion failed'`);
    if (n.loader) lines.push(`${indent}  exitCode: 1`, `${indent}  code: 'ERR_TEST_FAILURE'`);
    lines.push(`${indent}  ...`);
    if (n.suite) counts.suites++;
    else { counts.tests++; counts[status === 'skip' ? 'skipped' : status]++; }
  }
  nodes.forEach((n, i) => render(n, i + 1, 0));
  lines.push(`1..${nodes.length}`);
  if (!omitEnd) { for (const [k, v] of Object.entries(counts)) lines.push(`# ${k} ${v}`); lines.push('# duration_ms 2'); }
  return lines.join('\n') + '\n';
}
function run(raw, step = 'V4-web') {
  const parsed = parseTap(raw, step);
  return { errors: parsed.errors, steps: { [step]: { exit: parsed.tests.some(t => t.status === 'fail') ? '1' : '0', tests: parsed.tests } } };
}
function pair(baselineNodes, candidateNodes, entries = [], sourceFiles = [], executedFiles = []) {
  const candidate = run(tap(candidateNodes)); candidate.steps['V4-web'].executedFiles = executedFiles;
  return compareRuns(run(tap(baselineNodes)), candidate, manifest(entries), new Set(sourceFiles));
}

test('complete passing proof is green', () => {
  const r = pair([{ name: 'passes' }], [{ name: 'passes' }, { name: 'new passing assertion' }]);
  assert.equal(r.status, 'pass'); assert.equal(r.added.length, 1); assert.deepEqual(r.blockers, []);
});
test('an unchanged failure needs exact owner/reason quarantine and is honestly labelled', () => {
  const bad = [{ name: 'known failure', status: 'fail', source: 'apps/web/src/widget.test.ts' }];
  assert.equal(pair(bad, bad).status, 'blocked');
  const r = pair(bad, bad, [entry('known failure')]);
  assert.equal(r.status, 'quarantined'); assert.equal(r.quarantined.length, 1); assert.equal(r.newFailures.length, 0);
});
test('repairing a baseline failure is fixed without adding an obsolete quarantine', () => {
  const r = pair([{ name: 'fixed now', status: 'fail' }], [{ name: 'fixed now' }]);
  assert.equal(r.status, 'pass'); assert.equal(r.fixed.length, 1);
});
test('a newly failing test fails even if someone pre-added it to quarantine', () => {
  const r = pair([{ name: 'old' }], [{ name: 'old' }, { name: 'regression', status: 'fail' }], [entry('regression')]);
  assert.equal(r.status, 'blocked'); assert.equal(r.newFailures[0].id, 'regression');
});
test('an extra failed assertion inside the same already failing suite cannot hide', () => {
  const before = [{ name: 'same failed suite', suite: true, status: 'fail', children: [{ name: 'known', status: 'fail' }, { name: 'previous pass' }] }];
  const after = [{ name: 'same failed suite', suite: true, status: 'fail', children: [{ name: 'known', status: 'fail' }, { name: 'previous pass', status: 'fail' }] }];
  const r = pair(before, after, [entry('same failed suite > known')]);
  assert.equal(r.status, 'blocked'); assert.deepEqual(r.newFailures.map(t => t.id), ['same failed suite > previous pass']);
  assert.equal(r.quarantined.length, 1);
});
test('same failing title moved to a different file is a new failure', () => {
  const r = pair([{ name: 'same title', status: 'fail', source: 'src/old.test.ts' }], [{ name: 'same title', status: 'fail', source: 'src/new.test.ts' }], [entry('same title')]);
  assert.equal(r.status, 'blocked'); assert.equal(r.newFailures.length, 1);
});
test('removing either a passing or a failing baseline assertion blocks coverage loss', () => {
  for (const status of ['pass', 'fail']) {
    const r = pair([{ name: 'keep' }, { name: 'deleted', status }], [{ name: 'keep' }], [entry('deleted')]);
    assert.equal(r.status, 'blocked'); assert.equal(r.removed[0].id, 'deleted'); assert.equal(r.fixed.length, 0);
  }
});
const rename = (from, to, extra = {}) => ({ step: 'V4-web', from, to, reason: 'Fixture: the same check under its reviewed new name', pr: '#1', ...extra });
const renamesOf = (...entries) => validateRenames({ schemaVersion: 1, entries });
const pairRenamed = (baselineNodes, candidateNodes, renames, entries = []) => compareRuns(run(tap(baselineNodes)), run(tap(candidateNodes)), manifest(entries), new Set(), { renames });
test('renames: a listed rename is satisfied only when every replacement ran and passed; anything unlisted still blocks', () => {
  const ok = pairRenamed([{ name: 'keep' }, { name: 'old name' }], [{ name: 'keep' }, { name: 'new name' }], renamesOf(rename('old name', 'new name')));
  assert.equal(ok.status, 'pass', ok.blockers.join('\n')); assert.deepEqual(ok.removed, []);
  assert.deepEqual(ok.renamed, [{ step: 'V4-web', from: 'old name', to: ['new name'], reason: 'Fixture: the same check under its reviewed new name', pr: '#1' }]);
  // one old assertion replaced by several: all of them must pass
  const many = renamesOf(rename('old name', ['new a', 'new b']));
  assert.equal(pairRenamed([{ name: 'old name' }], [{ name: 'new a' }, { name: 'new b' }], many).status, 'pass');
  const missing = pairRenamed([{ name: 'old name' }], [{ name: 'new a' }], many);
  assert.equal(missing.status, 'blocked'); assert.deepEqual(missing.removed, [{ step: 'V4-web', id: 'old name', rename: { to: ['new a', 'new b'], notPassing: ['new b'], inBaseline: [] } }]);
  // a replacement the baseline already ran is not a rename: deleting A and pointing it at the existing B is coverage loss
  const folded = pairRenamed([{ name: 'old name' }, { name: 'existing' }], [{ name: 'existing' }], renamesOf(rename('old name', 'existing')));
  assert.equal(folded.status, 'blocked'); assert.deepEqual(folded.removed[0].rename.inBaseline, ['existing']); assert.deepEqual(folded.renamed, []);
  for (const status of ['fail', 'skip', 'todo']) {
    const r = pairRenamed([{ name: 'old name' }], [{ name: 'new name', status }], renamesOf(rename('old name', 'new name')));
    assert.equal(r.status, 'blocked'); assert.equal(r.removed[0].rename.notPassing[0], 'new name'); assert.equal(r.renamed.length, 0);
  }
  // unlisted, another step's entry, or no list at all: still a removed assertion
  assert.equal(pairRenamed([{ name: 'old name' }], [{ name: 'new name' }], renamesOf(rename('other', 'new name'))).removed[0].id, 'old name');
  assert.equal(pairRenamed([{ name: 'old name' }], [{ name: 'new name' }], renamesOf(rename('old name', 'new name', { step: 'V2-build-root' }))).status, 'blocked');
  assert.equal(pair([{ name: 'old name' }], [{ name: 'new name' }]).status, 'blocked');
  // an entry whose old id still runs changes nothing
  const stale = pairRenamed([{ name: 'old name' }], [{ name: 'old name' }, { name: 'new name' }], renamesOf(rename('old name', 'new name')));
  assert.equal(stale.status, 'pass'); assert.deepEqual(stale.renamed, []);
});
test('renames: a recorded removal (removed: true, its reason and PR) retires the id without blocking; only that id (#5539)', () => {
  const retire = renamesOf({ step: 'V4-web', from: 'old name', removed: true, reason: 'Fixture: tests code nothing live runs', pr: '#2' });
  const r = pairRenamed([{ name: 'keep' }, { name: 'old name' }], [{ name: 'keep' }], retire);
  assert.equal(r.status, 'pass', r.blockers.join('\n')); assert.deepEqual(r.removed, []); assert.deepEqual(r.renamed, []);
  assert.deepEqual(r.retired, [{ step: 'V4-web', id: 'old name', reason: 'Fixture: tests code nothing live runs', pr: '#2' }]);
  assert.equal(pairRenamed([{ name: 'other' }], [], retire).status, 'blocked', 'an unrecorded removal still blocks');
  for (const bad of [{ reason: '' }, { removed: false }, { to: 'x' }]) assert.throws(() => renamesOf({ step: 'V4-web', from: 'a', removed: true, reason: 'r', pr: '#2', ...bad }), /recorded removal needs/);
  assert.throws(() => renamesOf({ step: 'V4-web', from: 'a', removed: true, reason: 'r' }), /pr must be/);
});
test('renames: the list is strict about its fields, steps, PR and duplicates', () => {
  assert.throws(() => validateRenames({ entries: [] }), /schemaVersion 1/);
  for (const bad of [{ reason: ' ' }, { to: [] }, { to: ['ok', ''] }, { from: undefined }]) assert.throws(() => renamesOf(rename('a', 'b', bad)), /step, from, to/);
  for (const pr of ['867', '#', 1, undefined]) assert.throws(() => renamesOf(rename('a', 'b', { pr })), /pr must be/);
  assert.throws(() => renamesOf(rename('a', 'b', { step: 'V9-nope' })), /unknown rename step/);
  assert.throws(() => renamesOf(rename('a', 'b', { step: REQUIRED_STEPS.find(s => s.startsWith('V6-')) })), /V6 scenarios/);
  assert.throws(() => renamesOf(rename('a', ['b', 'a'])), /distinct/);
  assert.throws(() => renamesOf(rename('a', ['b', 'b'])), /distinct/);
  assert.throws(() => renamesOf(rename('a', 'b'), rename('a', 'c')), /duplicate rename/);
  assert.deepEqual(renamesOf(rename('a', 'b')).get(`V4-web\u0000a`).to, ['b']);
});
test('renames: the committed list validates, and is left out of the suite cache key, unlike quarantine.json (#1461)', () => {
  const list = JSON.parse(readFileSync(new URL('./renames.json', import.meta.url), 'utf8'));
  assert.ok(validateRenames(list).size >= 1);
  assert.ok(COMPARISON_ONLY.includes('renames.json') && !COMPARISON_ONLY.includes('quarantine.json') && !DRIVER_ONLY.includes('quarantine.json'));
});
test('skip and TODO changes cannot turn failures into success', () => {
  for (const status of ['skip', 'todo']) {
    const r = pair([{ name: 'working' }], [{ name: 'working', status }], [entry('working', { status })]);
    assert.equal(r.status, 'blocked'); assert.equal(r.unexpectedSkips.length, 1);
  }
});
test('unchanged documented skip is quarantined; missing reason/owner never accepted', () => {
  const nodes = [{ name: 'explicit skip', status: 'skip', directive: 'CPU test cannot exercise Metal GPU' }];
  assert.equal(pair(nodes, nodes).status, 'blocked');
  assert.equal(pair(nodes, nodes, [entry('explicit skip', { status: 'skip' })]).status, 'quarantined');
  assert.throws(() => validateQuarantine(manifest([entry('explicit skip', { reason: '' })])), /reason and owner/);
});
test('changing a known skip reason also requires review', () => {
  const r = pair([{ name: 'skipped', status: 'skip', directive: 'old reason' }], [{ name: 'skipped', status: 'skip', directive: 'different reason' }], [entry('skipped', { status: 'skip' })]);
  assert.equal(r.status, 'blocked');
});
test('a test new since the baseline that skips is expected only when quarantine.json lists it with its status', () => {
  const nodes = [{ name: 'old' }, { name: 'new skip', status: 'skip', directive: 'root writes anywhere' }];
  assert.equal(pair([{ name: 'old' }], nodes).unexpectedSkips.length, 1);
  assert.equal(pair([{ name: 'old' }], nodes, [entry('new skip', { status: 'todo' })]).status, 'blocked');
  const r = pair([{ name: 'old' }], nodes, [entry('new skip', { status: 'skip' })]);
  assert.equal(r.status, 'quarantined'); assert.deepEqual(r.quarantined.map(q => q.id), ['new skip']);
});
test('truncated TAP fails closed even when the last visible assertion passes', () => {
  const broken = run(tap([{ name: 'passes' }], { omitEnd: true }));
  assert.match(broken.errors.join('\n'), /incomplete TAP/);
  assert.equal(compareRuns(run(tap([{ name: 'passes' }])), broken, manifest()).status, 'blocked');
});
test('Node TAP nested cancellation and bailout are infrastructure failures', () => {
  assert.match(parseTap(tap([{ name: 'cancelled', status: 'fail' }]).replace("failureType: 'testCodeFailure'", "failureType: 'cancelledByParent'")).errors.join('\n'), /cancelled/);
  assert.match(parseTap('TAP version 13\nBail out! process died\n').errors.join('\n'), /bailout/);
});
test('failed file loaders cannot be quarantined or mask a candidate regression', () => {
  const loader = [{ name: '/work/head/apps/web/src/widget.test.ts', status: 'fail', loader: true }];
  const r = pair(loader, loader, [entry('/work/head/apps/web/src/widget.test.ts')], ['apps/web/src/widget.test.ts']);
  assert.equal(r.status, 'blocked'); assert.match(r.blockers.join('\n'), /did not load/);
});
test('a baseline loader repair is fixed only while the source test file still exists', () => {
  const loader = [{ name: '/work/head/apps/web/src/widget.test.ts', status: 'fail', loader: true }];
  assert.equal(pair(loader, [{ name: 'widget works' }], [], ['apps/web/src/widget.test.ts'], ['apps/web/src/widget.test.ts']).status, 'pass');
  const r = pair(loader, [{ name: 'unrelated' }]);
  assert.equal(r.status, 'blocked'); assert.equal(r.removed.length, 1);
});
test('empty-but-present and undiscovered test files cannot masquerade as baseline loader repairs', () => {
  const loader = [{ name: '/work/head/apps/web/src/widget.test.ts', status: 'fail', loader: true }];
  for (const nodes of [[{ name: '/work/head/apps/web/src/widget.test.ts' }], [{ name: 'unrelated passed' }]]) {
    const r = pair(loader, nodes, [], ['apps/web/src/widget.test.ts']);
    assert.equal(r.status, 'blocked'); assert.match(r.blockers.join('\n'), /no executed test attribution/);
  }
});
test('duplicate assertion names keep separate identities', () => {
  const before = [{ name: 'same', status: 'fail' }, { name: 'same' }];
  const after = [{ name: 'same', status: 'fail' }, { name: 'same', status: 'fail' }];
  const r = pair(before, after, [entry('same')]);
  assert.equal(r.status, 'blocked'); assert.equal(r.newFailures[0].id, 'same [duplicate 2]');
});
test('a new failure keeps its own TAP block, Modal URLs removed; a step without TAP gets the log lines around it (#5817)', () => {
  const before = [{ name: 'ledger.test.ts', suite: true, children: [{ name: 'hug' }, { name: 'wave' }] }];
  const after = [{ name: 'ledger.test.ts', suite: true, status: 'fail', children: [{ name: 'hug', status: 'fail' }, { name: 'wave' }] }];
  const raw = tap(after).replace("error: 'fixture assertion failed'", "error: 'see https://modal.com/apps/ws/main/ap-123 for logs'");
  const candidate = run(raw), r = compareRuns(run(tap(before)), candidate, manifest());
  assert.deepEqual(r.newFailures.map(f => f.id), ['ledger.test.ts > hug']);
  const logs = { '/run/V4-web.log': raw, '/run/V6-a.log': 'boot\nscenario rack-bay: step 3 lifted nothing\nend\n' };
  const receipt = { ...r, newFailures: [...r.newFailures, { step: 'V6-a', id: 'rack-bay' }, { step: 'V5-server-full', id: 'gone' }],
    runs: { candidate: { steps: { 'V4-web': { log: '/run/V4-web.log' }, 'V6-a': { log: '/run/V6-a.log' } } } } };
  const text = newFailureOutput(receipt, path => logs[path]);
  const hug = text.split('\n\n')[0];
  assert.match(hug, /^=== V4-web \| ledger\.test\.ts > hug\n\(TAP block\)\n {4}# Subtest: hug\n/);
  assert.match(hug, /not ok 1 - hug/); assert.match(hug, /see <modal-url> for logs/); assert.match(hug, /\.\.\.$/);
  assert.doesNotMatch(text, /modal\.com|wave/);
  assert.match(text, /=== V6-a \| rack-bay\n\(step log lines around its name\)\nboot\nscenario rack-bay: step 3 lifted nothing/);
  assert.match(text, /=== V5-server-full \| gone\n\(no output: no step log\)/);
  assert.deepEqual(Object.keys(r).sort(), Object.keys(compareRuns(run(tap(before)), run(tap(after)), manifest())).sort(), 'no new receipt field');
});
test('package names prevent equal test names in different packages from colliding', () => {
  const p = parseTap(tap([{ name: 'same', status: 'fail' }], { prefix: '## engine-mars' }) + '## engine-mars exit=1\n' + tap([{ name: 'same' }], { prefix: '## kernel' }) + '## kernel exit=0\n');
  assert.deepEqual(p.errors, []);
  assert.deepEqual(p.tests.map(t => t.id), ['engine-mars > same', 'kernel > same']);
  assert.equal(p.packageExits['engine-mars'], 1);
});
test('actual Node TAP catches an additional failure in the same already failing file', t => {
  const dir = mkdtempSync(join(process.env.GATE_TEST_TMPDIR || tmpdir(), 'souls-release-tap-real-'));
  t.after(() => retireFixture(dir));
  const path = join(dir, 'real.test.mjs');
  const env = { ...process.env }; delete env.NODE_TEST_CONTEXT;
  const execute = extra => {
    writeFileSync(path, `import {describe,it} from 'node:test'; describe('real suite',()=>{it('known',()=>{throw Error('known')});it('second',()=>{${extra ? "throw Error('regression')" : ''}});});\n`);
    const result = spawnSync(process.execPath, ['--test', '--test-reporter=tap', path], { encoding: 'utf8', env });
    assert.equal(result.status, 1); assert.equal(result.stderr, '');
    const parsed = run(result.stdout); assert.deepEqual(parsed.errors, []); return parsed;
  };
  const before = execute(false), after = execute(true);
  const proof = compareRuns(before, after, manifest([entry('real suite > known')]));
  assert.equal(proof.status, 'blocked');
  assert.deepEqual(proof.newFailures.map(t => t.id), ['real suite > second']);
});

const expected = { schemaVersion: 1, sourceSha: 'a'.repeat(40), harnessRef: 'b'.repeat(40), harnessTree: 'c'.repeat(40), harnessArchiveSha256: 'd'.repeat(64), node: '22' };
function fixture(t, { exit = '0', step = 'V4-web', metadata = {}, log = tap([{ name: 'works' }]), summary = true, attribution = [{ event: 'test:pass', file: '/work/head/apps/web/src/widget.test.ts', name: 'works', type: 'test' }, { event: 'test:summary' }] } = {}) {
  const dir = mkdtempSync(join(process.env.GATE_TEST_TMPDIR || tmpdir(), 'souls-release-gate-'));
  t.after(() => retireFixture(dir));
  mkdirSync(join(dir, 'out/suite'), { recursive: true });
  writeFileSync(join(dir, 'out/RUN-METADATA.json'), JSON.stringify({ ...expected, baselineSha: null, suiteCompleted: true, skip: ['V7', 'V8'], serverFiles: [], nodeVersion: 'v22.23.0', pnpmVersion: '10.27.0', ...metadata }));
  if (summary) writeFileSync(join(dir, 'out/suite/SUMMARY.tsv'), `step\texit\tseconds\tlog\n${step}\t${exit}\t2\t/out/suite/${step}.log\nV8-history-boot\tSKIP\t0\t-\n`);
  if (log !== null) writeFileSync(join(dir, `out/suite/${step}.log`), log);
  if (attribution) {
    const c = parseTap(log || '').counts;
    const counts = { tests: c.tests, suites: c.suites, passed: c.pass, failed: c.fail, cancelled: c.cancelled, skipped: c.skipped, todo: c.todo, topLevel: c.topLevel };
    writeFileSync(join(dir, `out/suite/${step}-files.jsonl`), attribution.map(e => JSON.stringify(e.event === 'test:summary' && e.counts === undefined ? { ...e, counts } : e)).join('\n') + '\n');
  }
  return dir;
}
test('missing summaries or logs fail closed', t => {
  const missingSummary = readRun(fixture(t, { summary: false }), expected, manifest(), ['V4-web']);
  const missingLog = readRun(fixture(t, { log: null }), expected, manifest(), ['V4-web']);
  assert.match(missingSummary.errors.join('\n'), /summary/);
  assert.match(missingLog.errors.join('\n'), /missing log/);
});
test('the actual package runner and gate reader share the complete ordered package inventory', t => {
  // Execute the real shell loop, stubbing only node's test process: no package tests or remote gate run here.
  const log = execFileSync('bash', ['-c',
    'node() { printf \'%s\' "$GATE_PACKAGE_STUB_TAP"; }; export -f node; exec bash tools/test-harness/package-suite.sh',
  ], { cwd: fileURLToPath(new URL('../../', import.meta.url)), encoding: 'utf8',
    env: { ...process.env, GATE_PACKAGE_STUB_TAP: tap([{ name: 'stubbed package assertion' }]) } });
  assert.deepEqual(parseTap(log, 'V3-packages').packages, REQUIRED_PACKAGES);
  assert.deepEqual(readRun(fixture(t, { step: 'V3-packages', log }), expected, manifest(), ['V3-packages']).errors, []);
});
test('music package output remains mandatory and duplicate or unexpected packages fail closed', t => {
  assert.ok(REQUIRED_PACKAGES.includes('music'));
  const output = p => tap([{ name: 'works' }], { prefix: `## ${p}` }) + `## ${p} exit=0\n`;
  const full = REQUIRED_PACKAGES.map(output).join('');
  for (const log of [REQUIRED_PACKAGES.filter(p => p !== 'music').map(output).join(''), full + output('music'), full + output('unexpected-package')]) {
    const r = readRun(fixture(t, { step: 'V3-packages', log }), expected, manifest(), ['V3-packages']);
    assert.match(r.errors.join('\n'), /missing\/duplicate package test output/);
  }
  const missingExit = full.replace('## music exit=0\n', '');
  assert.match(readRun(fixture(t, { step: 'V3-packages', log: missingExit }), expected, manifest(), ['V3-packages']).errors.join('\n'), /missing package exit for music/);
});
test('all package TAP documents and explicit package exits are mandatory', t => {
  const dir = fixture(t, { step: 'V3-packages', log: tap([{ name: 'one package passed' }], { prefix: '## engine-mars' }) });
  const r = readRun(dir, expected, manifest(), ['V3-packages']);
  assert.match(r.errors.join('\n'), /missing\/duplicate package test output/);
  assert.match(r.errors.join('\n'), /missing package exit/);
});
test('package output: the EF4 package counts as conformance under its old name catalog (runs before 2026-10-16), never twice', t => {
  const all = (last) => ['music', 'engine-mars', 'world-compiler', 'generators', 'ground', 'kernel', 'brain', 'engine-toy', 'engine-contract', 'protocol', 'engine-native', last]
    .map(p => tap([{ name: 'ok' }], { prefix: `## ${p}` }) + `## ${p} exit=0\n`).join('');
  for (const last of ['conformance', 'catalog']) {
    const r = readRun(fixture(t, { step: 'V3-packages', log: all(last) }), expected, manifest(), ['V3-packages']);
    assert.doesNotMatch(r.errors.join('\n'), /package/, last);
  }
  const twice = readRun(fixture(t, { step: 'V3-packages', log: all('catalog') + tap([{ name: 'ok' }], { prefix: '## conformance' }) + '## conformance exit=0\n' }), expected, manifest(), ['V3-packages']);
  assert.match(twice.errors.join('\n'), /missing\/duplicate package test output/);
});
test('a timeout cannot be waived by the same failing test identity', t => {
  const dir = fixture(t, { exit: '142', log: tap([{ name: 'known', status: 'fail' }]) });
  assert.match(readRun(dir, expected, manifest([entry('known')]), ['V4-web']).errors.join('\n'), /timeout/);
});
test('missing/truncated executed-file evidence blocks a loader-repair claim', t => {
  for (const attribution of [null, [{ event: 'test:pass', file: '/work/head/foo.test.ts', name: 'foo', type: 'test' }]]) {
    const dir = fixture(t, { attribution });
    assert.match(readRun(dir, expected, manifest(), ['V4-web']).errors.join('\n'), /executed-files attribution/);
  }
});
test('harness loader repair requires real executed-file reporter evidence', t => {
  const step = 'V3-harness', source = 'tools/test-harness/repaired.test.mjs';
  const dir = fixture(t, { step, attribution: null });
  const folder = join(dir, 'work/head/tools/test-harness'); mkdirSync(folder, { recursive: true });
  const file = join(dir, 'work/head', source); writeFileSync(file, "import test from 'node:test'; test('real harness assertion', () => {});\n");
  const attribution = join(dir, 'out/suite', `${step}-files.jsonl`);
  const env = { ...process.env }; delete env.NODE_TEST_CONTEXT;
  const actual = spawnSync(process.execPath, ['--test', '--test-reporter=tap', `--test-reporter=${new URL('./file-reporter.mjs', import.meta.url).href}`, '--test-reporter-destination=stdout', `--test-reporter-destination=${attribution}`, file], { encoding: 'utf8', env });
  assert.equal(actual.status, 0, actual.stderr); writeFileSync(join(dir, 'out/suite', `${step}.log`), actual.stdout);
  const candidate = readRun(dir, expected, manifest(), [step]);
  assert.deepEqual(candidate.errors, []); assert.deepEqual(candidate.steps[step].executedFiles, [source]);
  const baseline = run(tap([{ name: '/work/base/' + source, status: 'fail', loader: true }]), step);
  const result = compareRuns(baseline, candidate, manifest(), new Set([source]));
  assert.equal(result.status, 'pass'); assert.equal(result.fixed[0].kind, 'repaired-loader');
  renameSync(attribution, attribution + '.retained');
  assert.match(readRun(dir, expected, manifest(), [step]).errors.join('\n'), /executed-files attribution/);
});
test('a passing empty-file wrapper and skipped tests do not prove test execution', t => {
  const file = '/work/head/apps/web/src/widget.test.ts';
  const attribution = [{ event: 'test:pass', file, name: file, type: 'test' }, { event: 'test:pass', file, name: 'skipped', type: 'test', skip: true }, { event: 'test:summary' }];
  const dir = fixture(t, { attribution });
  const r = readRun(dir, expected, manifest(), ['V4-web']);
  assert.deepEqual(r.errors, []); assert.deepEqual(r.steps['V4-web'].executedFiles, []);
});
test('different runtime patch versions cannot be compared as the same runner', t => {
  const b = readRun(fixture(t), expected, manifest(), ['V4-web']);
  const c = readRun(fixture(t, { metadata: { nodeVersion: 'v22.24.0' } }), expected, manifest(), ['V4-web']);
  assert.match(compareRuns(b, c, manifest()).blockers.join('\n'), /runtime mismatch/);
});
test('missing step output and unexpected suite skips fail closed', t => {
  const dir = fixture(t, { metadata: { skip: ['V7', 'V8', 'V5'] } });
  const r = readRun(dir, expected, manifest(), ['V4-web', 'V5-server-full']);
  assert.match(r.errors.join('\n'), /missing mandatory step/); assert.match(r.errors.join('\n'), /unexpected suite skips/);
});
test('strong source and runner identities are mandatory for imported results', t => {
  for (const field of Object.keys(expected)) {
    const dir = fixture(t, { metadata: { [field]: 'wrong' } });
    assert.match(readRun(dir, expected, manifest(), ['V4-web']).errors.join('\n'), new RegExp(`metadata mismatch: ${field}`));
  }
  const incomplete = fixture(t, { metadata: { suiteCompleted: false } });
  assert.match(readRun(incomplete, expected, manifest(), ['V4-web']).errors.join('\n'), /did not complete/);
});
test('zero process exit cannot hide failed TAP assertions', t => {
  const dir = fixture(t, { log: tap([{ name: 'bad', status: 'fail' }]) });
  assert.match(readRun(dir, expected, manifest(), ['V4-web']).errors.join('\n'), /hidden by zero exit/);
});
test('no step may be excluded whole: V6-launcher left the CPU gate for V7, and a row for it is unexpected', t => {
  const reason = 'Metal GPU proof belongs to the V7 owner';
  assert.equal(REQUIRED_STEPS.includes('V6-launcher'), false);
  assert.throws(() => validateQuarantine(manifest([{ step: 'V6-launcher', kind: 'step', id: '*', owner: 'L1', reason }])));
  const dir = fixture(t, { step: 'V6-launcher', exit: 'QUARANTINE', log: reason });
  assert.match(readRun(dir, expected, manifest(), ['V4-web']).errors.join('\n'), /unexpected\/duplicate step: V6-launcher/);
  assert.throws(() => validateQuarantine(manifest([{ ...entry('*'), kind: 'step' }])));
  assert.throws(() => validateQuarantine(manifest([entry('*')])));
});
test('a non-TAP infrastructure failure cannot be quarantined at step granularity', t => {
  const dir = fixture(t, { step: 'V1-types', exit: '1', log: 'compiler crashed' });
  assert.match(readRun(dir, expected, manifest(), ['V1-types']).errors.join('\n'), /infrastructure failure/);
});
function scenarioFixture(t, cases, exit = '0') {
  const dir = fixture(t, { step: 'V6-join-dev', exit, log: 'scenario finished' });
  if (cases !== null) writeFileSync(join(dir, 'out/suite/V6-join-dev-cases.json'), JSON.stringify({ schemaVersion: 1, completed: true, steps: cases, harnessFailures: [], sourceReport: '.lane/e2e-party/fixture/report.json' }));
  return readRun(dir, expected, manifest(), ['V6-join-dev']);
}
test('removed scenario checks cannot hide behind the same zero exit code', t => {
  const b = scenarioFixture(t, [{ id: 'scenario 1', status: 'pass' }, { id: 'scenario 2', status: 'pass' }]);
  const c = scenarioFixture(t, [{ id: 'scenario 1', status: 'pass' }]);
  const r = compareRuns(b, c, manifest());
  assert.equal(r.status, 'blocked'); assert.equal(r.removed[0].id, 'scenario 2');
});
test('missing or empty scenario reports fail closed even with a zero exit', t => {
  for (const cases of [null, []]) assert.match(scenarioFixture(t, cases).errors.join('\n'), /scenario case inventory/);
});
test('a represented baseline scenario failure can be fixed, but never quarantined', t => {
  const b = scenarioFixture(t, [{ id: 'scenario 1', status: 'fail' }], '1');
  const c = scenarioFixture(t, [{ id: 'scenario 1', status: 'pass' }]);
  assert.deepEqual(b.errors, []);
  const r = compareRuns(b, c, manifest());
  assert.equal(r.status, 'pass'); assert.equal(r.fixed.length, 1);
  assert.throws(() => validateQuarantine(manifest([entry('scenario 1', { step: 'V6-join-dev' })])), /cannot be quarantined/);
  assert.equal(compareRuns(b, b, manifest()).status, 'blocked');
});
test('opaque V6 script failures without represented cases remain infrastructure blockers', t => {
  const r = scenarioFixture(t, [{ id: 'scenario 1', status: 'pass' }], '1');
  assert.match(r.errors.join('\n'), /without scenario failure evidence/);
});
test('the manifest must explain exactly the two separately owned scope exclusions', () => {
  assert.throws(() => validateQuarantine({ ...manifest(), scopeExclusions: [] }), /scopeExclusions/);
  assert.throws(() => validateQuarantine({ ...manifest(), scopeExclusions: [...manifest().scopeExclusions, { step: 'V5', reason: 'bad', owner: 'bad' }] }), /scopeExclusions/);
});
test('receipt evidence hashes change when returned log contents change', t => {
  const dir = fixture(t);
  const before = readRun(dir, expected, manifest(), ['V4-web']);
  const path = join(dir, 'out/suite/V4-web.log');
  writeFileSync(path, readFileSync(path, 'utf8') + '# extra diagnostic\n');
  const after = readRun(dir, expected, manifest(), ['V4-web']);
  assert.notEqual(before.evidence[path], after.evidence[path]);
});
test('the fixed release contract includes every package/server/web/harness step', () => {
  for (const s of ['V3-packages', 'V3-harness', 'V3-walk', 'V3-bundle', 'V4-web', 'V5-server-full', 'V6-join-clerk', 'V6-join-dev']) assert.ok(REQUIRED_STEPS.includes(s));
  for (const s of ['V6-party', 'V6-mars-two', 'V6-lm-two', 'V6-scenarios', 'V6-souls-r2']) assert.ok(!REQUIRED_STEPS.includes(s), `#7806: ${s} went with the old server`);
});

// ── Baseline cache (MODAL-POLICY rule 1): fake Modal runs in a throwaway git repository ────────────────────────────
const shaOf = b => createHash('sha256').update(b).digest('hex');
const gitIn = (dir, ...a) => execFileSync('git', ['-C', dir, ...a], { encoding: 'utf8' }).trim();
function gateRepo(t) {
  const dir = mkdtempSync(join(process.env.GATE_TEST_TMPDIR || tmpdir(), 'souls-gate-repo-'));
  t.after(() => retireFixture(dir));
  gitIn(dir, 'init', '-q', '-b', 'main');
  const commit = (path, text) => {
    mkdirSync(dirname(join(dir, path)), { recursive: true }); writeFileSync(join(dir, path), text);
    gitIn(dir, 'add', '-A'); gitIn(dir, '-c', 'user.email=gate@test', '-c', 'user.name=gate test', 'commit', '-qm', path);
    return gitIn(dir, 'rev-parse', 'HEAD');
  };
  commit('.gitignore', '.lane/\n');
  commit('tools/test-harness/quarantine.json', JSON.stringify(manifest()));
  return { dir, commit, base: commit('README.md', 'base\n') };
}
/** A complete, passing run of every REQUIRED_STEPS row, shaped like a merged Modal run. */
function writeFullRun(dir, meta, { nodeVersion = 'v22.23.0', steps = REQUIRED_STEPS } = {}) {
  mkdirSync(join(dir, 'out/suite'), { recursive: true });
  writeFileSync(join(dir, 'out/RUN-METADATA.json'), JSON.stringify({ baselineSha: null, suiteCompleted: true, skip: ['V7', 'V8'], serverFiles: [], nodeVersion, pnpmVersion: '10.27.0', ...meta }));
  const rows = ['step\texit\tseconds\tlog'];
  for (const step of steps) {
    let log = tap([{ name: 'works', source: 'apps/web/src/widget.test.ts' }]);
    if (['V1-types', 'V2-build-root', 'V2-build-worlds'].includes(step)) log = 'built\n';
    if (step === 'V3-packages') log = REQUIRED_PACKAGES.map(p => tap([{ name: 'works' }], { prefix: `## ${p}` }) + `## ${p} exit=0\n`).join('');
    if (step.startsWith('V6-')) { log = 'scenario ok\n'; writeFileSync(join(dir, `out/suite/${step}-cases.json`), JSON.stringify({ schemaVersion: 1, completed: true, steps: [{ id: 'case', status: 'pass' }], harnessFailures: [], sourceReport: 'report.json' })); }
    if (step === 'V4-web' || step === 'V3-harness') {
      const c = parseTap(log).counts;
      writeFileSync(join(dir, `out/suite/${step}-files.jsonl`), [{ event: 'test:pass', file: '/work/head/apps/web/src/widget.test.ts', name: 'works', type: 'test' },
        { event: 'test:summary', counts: { tests: c.tests, suites: c.suites, passed: c.pass, failed: c.fail, cancelled: c.cancelled, skipped: c.skipped, todo: c.todo, topLevel: c.topLevel } }].map(e => JSON.stringify(e)).join('\n') + '\n');
    }
    writeFileSync(join(dir, `out/suite/${step}.log`), log); rows.push(`${step}\t0\t1\t/out/suite/${step}.log`);
  }
  rows.push('V8-history-boot\tSKIP\t0\t-');
  writeFileSync(join(dir, 'out/suite/SUMMARY.tsv'), rows.join('\n') + '\n');
}
function fakeModal(calls, nodeVersionFor = () => 'v22.23.0', onlys = []) {
  return async (out, sourceSha, harnessRef, node, root, only = []) => {
    calls.push(sourceSha); onlys.push(only);
    const archive = execFileSync('git', ['-C', root, 'archive', '--format=tar.gz', harnessRef, 'tools/test-harness']);
    writeFullRun(out, { schemaVersion: 1, sourceSha, harnessRef, harnessTree: gitIn(root, 'rev-parse', `${harnessRef}:tools/test-harness`), harnessArchiveSha256: shaOf(archive), node, ...(only.length ? { only } : {}) },
      { nodeVersion: nodeVersionFor(sourceSha), steps: only.length ? only : REQUIRED_STEPS });
    return { exit: 0, timedOut: false, log: join(out, 'gate-driver.log'), logSha256: '' };
  };
}
const gate = async (repo, args, remoteRun, lines = [], extra = {}) => ({ rc: await main(args, { root: repo.dir, remoteRun, log: l => lines.push(l), repo: null, ...extra }), lines });
const receiptOf = out => JSON.parse(readFileSync(join(out, 'receipt.json'), 'utf8'));

function collisionFixture(t) {
  const repo = gateRepo(t);
  // This recovery exception belongs to the original collector, not whichever collector is current.
  // historical-inputs.mjs transports this public producer file into source-archive test runs.
  const collector = execFileSync('git', ['show', '5dc672b8d53607e79f8d16eb9ec24c616f238e37:tools/test-harness/modal_suite.py'],
    { cwd: fileURLToPath(new URL('../../', import.meta.url)), encoding: 'utf8' });
  repo.commit('tools/test-harness/modal_suite.py', collector);
  repo.commit('apps/server/src/one.test.ts', '// first server file\n');
  const ref = repo.commit('apps/server/src/two.test.ts', '// second server file\n'), dir = join(repo.dir, '.lane/collision');
  const meta = { schemaVersion: 1, sourceSha: ref, harnessRef: ref, harnessTree: gitIn(repo.dir, 'rev-parse', `${ref}:tools/test-harness`),
    harnessArchiveSha256: shaOf(execFileSync('git', ['-C', repo.dir, 'archive', '--format=tar.gz', ref, 'tools/test-harness'])),
    sourceArchiveSha256: shaOf('retained source archive'), node: '22', suiteExit: 0 };
  writeFullRun(dir, meta);
  const plans = {
    a: ['V1-types,V2-build-root,V2-build-worlds,V3-harness,V3-bundle,V3-packages,V4-web,V4-web-baseline,V6-scenarios,V6-join-clerk,V6-join-dev,V7-old-worlds,V7-new-world,V7-camera-dpr2,V7-god-modal,V8-history-boot', null],
    s: ['V3-walk,V3-mars-engine,V3-client-cli,V3-launcher-unit,V6-party,V6-souls-r2,V6-souls-ux,V6-mars-two,V6-lm-two', null],
    'v5-1': ['V5-server-full', '1/2'], 'v5-2': ['V5-server-full', '2/2'],
  };
  const file = p => join(dir, 'out', p), load = p => JSON.parse(readFileSync(file(p), 'utf8'));
  const original = load('RUN-METADATA.json');
  const rawRows = readFileSync(file('suite/SUMMARY.tsv'), 'utf8').trimEnd().split('\n'), header = rawRows.shift();
  const rows = new Map(rawRows.map(r => [r.split('\t')[0], r]));
  const logs = [], attrs = [];
  for (const [name, [only, shard]] of Object.entries(plans)) {
    mkdirSync(file(`groups/${name}`), { recursive: true });
    writeFileSync(file(`groups/${name}/RUN-METADATA.json`), JSON.stringify(original));
    writeFileSync(file(`groups/${name}/SUMMARY.tsv`), header + '\n' + only.split(',').filter(s => rows.has(s)).map(s => rows.get(s)).join('\n') + '\n');
    if (!shard) continue;
    const src = name === 'v5-1' ? 'src/one.test.ts' : 'src/two.test.ts';
    const log = tap([{ name: src, source: 'apps/server/' + src }]), counts = parseTap(log).counts;
    const summary = { event: 'test:summary', counts: {
      tests: counts.tests, suites: counts.suites, passed: counts.pass, failed: counts.fail, cancelled: counts.cancelled, skipped: counts.skipped, todo: counts.todo, topLevel: counts.topLevel,
    } };
    const attr = [{ event: 'test:pass', file: '/work/head/apps/server/' + src, name: src, type: 'test' }, summary, summary].map(e => JSON.stringify(e)).join('\n') + '\n';
    for (const [f, bytes] of Object.entries({ 'V5-all-files.txt': 'src/one.test.ts\nsrc/two.test.ts\n', 'V5-shard-files.txt': src + '\n', 'V5-server-full.log': log, 'V5-server-full-files.jsonl': attr })) writeFileSync(file(`groups/${name}/${f}`), bytes);
    logs.push(log); attrs.push(attr);
  }
  writeFileSync(file('suite/V5-server-full.log'), logs.join('')); writeFileSync(file('suite/V5-server-full-files.jsonl'), attrs.join(''));
  writeFileSync(file('suite/V0-assets.log'), '');
  const raw = { ...original, suiteCompleted: false, fanout: { groups: Object.fromEntries(Object.entries(plans).map(([name, [only, shard]]) => [name, { only, shard, suiteExit: 0 }])), problems: ['s', 'v5-1', 'v5-2'].map(g => `group ${g}: file collision V0-assets.log`) } };
  writeFileSync(file('RUN-METADATA.json'), JSON.stringify(raw));
  const read = () => readSuiteRun(dir, { sourceSha: ref, suiteTree: suiteTree(repo.dir, ref), node: '22' }, manifest(), repo.dir);
  return { repo, dir, ref, file, load, raw, read, edit: (p, fn) => writeFileSync(file(p), fn(readFileSync(file(p), 'utf8'))),
    json: (p, fn) => writeFileSync(file(p), JSON.stringify(fn(load(p)))) };
}
test('known informational collisions recover only from full retained execution, preserving raw false and assertion failures', t => {
  const f = collisionFixture(t), before = readFileSync(f.file('RUN-METADATA.json'));
  const r = f.read(); assert.deepEqual(r.errors, []); assert.equal(r.metadata.suiteCompleted, false);
  assert.equal(r.collectionRecovery.rawSuiteCompleted, false); assert.equal(r.collectionRecovery.serverFiles, 2);
  assert.equal(r.evidence[f.file('groups/v5-1/V5-server-full.log')], shaOf(readFileSync(f.file('groups/v5-1/V5-server-full.log'))));
  assert.deepEqual(readFileSync(f.file('RUN-METADATA.json')), before);
  writeFileSync(f.file('suite/V3-bundle.log'), tap([{ name: 'real baseline budget failure', status: 'fail' }]));
  for (const p of ['suite/SUMMARY.tsv', 'groups/a/SUMMARY.tsv']) f.edit(p, s => s.replace('V3-bundle\t0', 'V3-bundle\t1'));
  const failed = f.read(); assert.deepEqual(failed.errors, []); assert.equal(failed.steps['V3-bundle'].tests[0].status, 'fail');
  assert.equal(compareRuns(failed, failed, manifest()).status, 'blocked');
  const refused = cacheAdd(f.dir, { root: f.repo.dir, cacheDir: f.file('unused-cache') });
  assert.equal(refused.stored, false); assert.match(refused.reason, /baseline failure has no quarantine: real baseline budget failure/);
});
test('collection recovery fails closed on missing, altered or incomplete retained evidence', async t => {
  const cases = {
    'missing group': f => renameSync(f.file('groups/s'), f.file('retained-s')),
    'extra group': f => mkdirSync(f.file('groups/extra')),
    'other collision': f => f.json('RUN-METADATA.json', m => { m.fanout.problems[0] = 'group s: file collision V3-walk.log'; return m; }),
    'extra collision': f => f.json('RUN-METADATA.json', m => { m.fanout.problems.push(m.fanout.problems[0]); return m; }),
    'wrong group plan': f => f.json('RUN-METADATA.json', m => { m.fanout.groups.s.only = 'V3-walk'; return m; }),
    'incomplete group': f => f.json('groups/s/RUN-METADATA.json', m => ({ ...m, suiteCompleted: false })),
    'failed group': f => f.json('groups/s/RUN-METADATA.json', m => ({ ...m, suiteExit: 1 })),
    'group runtime': f => f.json('groups/s/RUN-METADATA.json', m => ({ ...m, nodeVersion: 'v22.99.0' })),
    'group source': f => f.json('groups/s/RUN-METADATA.json', m => ({ ...m, sourceSha: 'a'.repeat(40) })),
    'group archive': f => f.json('groups/s/RUN-METADATA.json', m => ({ ...m, harnessArchiveSha256: 'a'.repeat(64) })),
    'bounded group': f => f.json('groups/s/RUN-METADATA.json', m => ({ ...m, serverFiles: ['src/one.test.ts'] })),
    'scoped group': f => f.json('groups/s/RUN-METADATA.json', m => ({ ...m, only: ['V3-walk'] })),
    'missing summary': f => renameSync(f.file('groups/a/SUMMARY.tsv'), f.file('retained-summary')),
    'missing group row': f => f.edit('groups/a/SUMMARY.tsv', s => s.replace(/^V3-bundle.*\n/m, '')),
    'duplicate group row': f => f.edit('groups/a/SUMMARY.tsv', s => s + 'V3-bundle\t0\t1\t/out/suite/V3-bundle.log\n'),
    'root elapsed mismatch': f => f.edit('suite/SUMMARY.tsv', s => s.replace('V1-types\t0\t1', 'V1-types\t0\t2')),
    'root exit mismatch': f => f.edit('suite/SUMMARY.tsv', s => s.replace('V1-types\t0', 'V1-types\t1')),
    'V8 duplicate': f => f.edit('suite/SUMMARY.tsv', s => s + 'V8-history-boot\tSKIP\t0\t-\n'),
    'truncated inventory': f => f.edit('groups/v5-1/V5-all-files.txt', () => 'src/one.test.ts\n'),
    'duplicate shard': f => f.edit('groups/v5-2/V5-shard-files.txt', () => 'src/one.test.ts\n'),
    'merged log differs': f => f.edit('suite/V5-server-full.log', s => s + '\n'),
    'invalid UTF-8 cannot collapse bytes': f => writeFileSync(f.file('suite/V5-server-full.log'), Buffer.from([0xff])),
    'merged attribution differs': f => f.edit('suite/V5-server-full-files.jsonl', s => s + '\n'),
    'shard exits cannot mask one another': f => {
      const p = 'groups/v5-1/V5-server-full.log';
      writeFileSync(f.file(p), tap([{ name: 'src/one.test.ts', source: 'apps/server/src/one.test.ts', status: 'fail' }]));
      f.edit('groups/v5-1/V5-server-full-files.jsonl', s => s.replaceAll('"event":"test:pass"', '"event":"test:fail"').replaceAll('"passed":1', '"passed":0').replaceAll('"failed":0', '"failed":1'));
      f.edit('groups/v5-2/SUMMARY.tsv', s => s.replace('V5-server-full\t0', 'V5-server-full\t1'));
      f.edit('suite/SUMMARY.tsv', s => s.replace('V5-server-full\t0', 'V5-server-full\t1'));
      for (const suffix of ['.log', '-files.jsonl']) writeFileSync(f.file(`suite/V5-server-full${suffix}`), [1, 2].map(n => readFileSync(f.file(`groups/v5-${n}/V5-server-full${suffix}`), 'utf8')).join(''));
    },
    'missing assets diagnostic': f => renameSync(f.file('suite/V0-assets.log'), f.file('retained-assets')),
    'symlink diagnostic': f => { renameSync(f.file('suite/V0-assets.log'), f.file('retained-assets')); symlinkSync(f.file('retained-assets'), f.file('suite/V0-assets.log')); },
    'truncated TAP': f => f.edit('suite/V3-walk.log', s => s.replace(/# duration_ms.*\n/, '')),
    'missing scenario inventory': f => renameSync(f.file('suite/V6-join-dev-cases.json'), f.file('retained-cases')),
    'scoped run': f => f.json('RUN-METADATA.json', m => ({ ...m, only: REQUIRED_STEPS })),
    'forged harness archive': f => f.json('RUN-METADATA.json', m => ({ ...m, harnessArchiveSha256: 'a'.repeat(64) })),
    'unsupported collector': f => {
      const ref = f.repo.commit('tools/test-harness/modal_suite.py', '# unsupported collector\n');
      for (const p of ['RUN-METADATA.json', ...['a', 's', 'v5-1', 'v5-2'].map(g => `groups/${g}/RUN-METADATA.json`)])
        f.json(p, m => ({ ...m, harnessRef: ref, harnessTree: gitIn(f.repo.dir, 'rev-parse', `${ref}:tools/test-harness`),
          harnessArchiveSha256: shaOf(execFileSync('git', ['-C', f.repo.dir, 'archive', '--format=tar.gz', ref, 'tools/test-harness'])) }));
    },
  };
  for (const [name, mutate] of Object.entries(cases)) await t.test(name, t => {
    const f = collisionFixture(t); mutate(f); const r = f.read(); assert.ok(r.errors.length, name);
    if (name === 'unsupported collector') assert.match(r.errors.join('\n'), /unsupported collector/);
    if (name === 'shard exits cannot mask one another') assert.match(r.errors.join('\n'), /v5-1: exit\/assertion mismatch/);
  });
});

test('solo baseline imports reuse only the verified executed suite, retain driver attribution and block runtime changes without reruns', async t => {
  const repo = gateRepo(t), imported = join(repo.dir, '.lane/import'), base = repo.base;
  await fakeModal([])(imported, base, base, '22', repo.dir);
  repo.commit('tools/test-harness/release-gate.mjs', '// driver-only change\n');
  const head = gitIn(repo.dir, 'rev-parse', 'HEAD'), calls = [], out = join(repo.dir, '.lane/import-gate');
  const args = [head, '--baseline', base, '--baseline-results', imported, '--no-cache'];
  const result = await gate(repo, [...args, '--out', out], fakeModal(calls));
  assert.equal(result.rc, 0, receiptOf(out).blockers.join('\n')); assert.deepEqual(calls, [head]); assert.equal(receiptOf(out).baseline.driverTestsChanged, true);
  const mismatch = join(repo.dir, '.lane/runtime'); calls.length = 0;
  await gate(repo, [...args, '--out', mismatch], fakeModal(calls, () => 'v22.99.0'));
  assert.equal(receiptOf(mismatch).status, 'blocked'); assert.deepEqual(calls, [head]);
  repo.commit('tools/test-harness/one-validation.sh', '# changed execution\n');
  const changed = join(repo.dir, '.lane/changed');
  await gate(repo, [gitIn(repo.dir, 'rev-parse', 'HEAD'), ...args.slice(1), '--out', changed], fakeModal([]));
  assert.match(receiptOf(changed).blockers.join('\n'), /suiteTree/);
});

test('baseline reuse: a miss runs main once and caches it; the next gate on the same harness tree runs only the candidate', async t => {
  const repo = gateRepo(t), tmp = dirname(repo.dir), cache = mkdtempSync(join(tmp, 'souls-gate-cache-')); t.after(() => retireFixture(cache));
  const c1 = repo.commit('apps/web/src/a.ts', 'one\n'), calls = [];
  const out1 = join(repo.dir, '.lane/g1');
  const first = await gate(repo, [c1, '--baseline', repo.base, '--out', out1, '--cache', cache], fakeModal(calls));
  const r1 = receiptOf(out1);
  assert.equal(first.rc, 0, r1.blockers.join('\n')); assert.deepEqual(calls.sort(), [c1, repo.base].sort());
  assert.equal(r1.baseline.source, 'run'); assert.match(r1.baseline.cacheMiss, /no cached run/);
  assert.deepEqual(r1.cache.stored.map(s => s.label), ['baseline', 'candidate']);
  assert.match(first.lines.at(-1), /baseline_source=run/);
  // a later commit with the identical harness tree: other harness commit and archive bytes, same suite
  const c2 = repo.commit('apps/web/src/b.ts', 'two\n'); calls.length = 0;
  const out2 = join(repo.dir, '.lane/g2');
  const second = await gate(repo, [c2, '--baseline', c1, '--out', out2, '--cache', cache], fakeModal(calls));
  const r2 = receiptOf(out2);
  assert.equal(second.rc, 0, r2.blockers.join('\n')); assert.deepEqual(calls, [c2]);
  assert.equal(r2.baseline.source, 'cached'); assert.equal(r2.baseline.dir, join(cache, `${c1}-${r2.harness.suiteTree}-node22`));
  assert.equal(r2.baseline.suiteTree, r2.harness.suiteTree); assert.equal(r2.baseline.driverTestsChanged, false);
  assert.equal(r2.runs.baseline.metadata.harnessRef, c1); assert.notEqual(r2.runs.baseline.metadata.harnessArchiveSha256, r2.harness.archiveSha256);
  assert.deepEqual(r2.cache.stored.map(s => s.label), ['candidate']); assert.equal(r2.status, 'pass');
  assert.ok(existsSync(join(cache, `${c2}-${r2.harness.suiteTree}-node22/CACHE.json`)));
});
test('a blocked gate still caches its fresh baseline and writes each new failure\'s output beside the receipt (#5817)', async t => {
  const repo = gateRepo(t), cache = mkdtempSync(join(dirname(repo.dir), 'souls-gate-cache-')); t.after(() => retireFixture(cache));
  const c1 = repo.commit('apps/web/src/a.ts', 'one\n'), calls = [], out = join(repo.dir, '.lane/blocked'), modal = fakeModal(calls);
  const failing = async (dir, sourceSha, ...rest) => {
    const d = await modal(dir, sourceSha, ...rest);
    if (sourceSha === c1) {
      writeFileSync(join(dir, 'out/suite/V5-server-full.log'), tap([{ name: 'works', status: 'fail', source: 'apps/web/src/widget.test.ts' }]).replace("'fixture assertion failed'", "'hug lost, see https://ws--app.modal.run/x'"));
      const summary = join(dir, 'out/suite/SUMMARY.tsv');
      writeFileSync(summary, readFileSync(summary, 'utf8').replace('V5-server-full\t0\t', 'V5-server-full\t1\t'));
    }
    return d;
  };
  const r = await gate(repo, [c1, '--baseline', repo.base, '--out', out, '--cache', cache], failing);
  const receipt = receiptOf(out);
  assert.equal(r.rc, 1); assert.equal(receipt.status, 'blocked'); assert.deepEqual(receipt.newFailures.map(f => `${f.step} ${f.id}`), ['V5-server-full works']);
  assert.deepEqual(receipt.cache.stored.map(s => s.label), ['baseline'], 'the fresh baseline is cached although the candidate is blocked');
  const text = readFileSync(join(out, 'new-failures.txt'), 'utf8');
  assert.match(text, /^=== V5-server-full \| works \| apps\/web\/src\/widget\.test\.ts\n\(TAP block\)\n# Subtest: works\nnot ok 1 - works\n/);
  assert.match(text, /hug lost, see <modal-url>/); assert.doesNotMatch(text, /modal\.run/);
});
test('the receipt hashes the harness rename list, and an invalid list stops the gate before Modal', async t => {
  const repo = gateRepo(t), list = JSON.stringify({ schemaVersion: 1, entries: [{ step: 'V4-web', from: 'gone', to: 'works', reason: 'fixture rename', pr: '#2' }] }) + '\n';
  repo.commit('tools/test-harness/renames.json', list);
  const c1 = repo.commit('apps/web/src/a.ts', 'one\n'), calls = [], out1 = join(repo.dir, '.lane/r1');
  const first = await gate(repo, [c1, '--baseline', repo.base, '--out', out1, '--no-cache'], fakeModal(calls));
  assert.equal(first.rc, 0, receiptOf(out1).blockers.join('\n')); assert.equal(receiptOf(out1).renamesSha256, shaOf(Buffer.from(list)));
  repo.commit('tools/test-harness/renames.json', JSON.stringify({ schemaVersion: 1, entries: [{ step: 'V4-web', from: 'gone', to: 'works', reason: 'no pr' }] }));
  calls.length = 0; const out2 = join(repo.dir, '.lane/r2');
  const second = await gate(repo, [c1, '--baseline', repo.base, '--out', out2, '--no-cache'], fakeModal(calls));
  assert.equal(second.rc, 1); assert.deepEqual(calls, []); assert.match(receiptOf(out2).blockers.join('\n'), /pr must be/);
});
test('a modified cache entry or another harness tree is a miss, never a silent reuse', async t => {
  const repo = gateRepo(t), cache = mkdtempSync(join(dirname(repo.dir), 'souls-gate-cache-')); t.after(() => retireFixture(cache));
  const c1 = repo.commit('apps/web/src/a.ts', 'one\n'), calls = [];
  await gate(repo, [c1, '--baseline', repo.base, '--out', join(repo.dir, '.lane/g1'), '--cache', cache], fakeModal(calls));
  const tree = suiteTree(repo.dir, 'HEAD'), m = manifest(), at = { root: repo.dir };
  const look = (identity) => lookupCache(cache, identity, m, REQUIRED_STEPS, {}, at.root);
  assert.equal(look({ sourceSha: c1, suiteTree: tree, node: '22' }).hit, true);
  const log = join(cache, cacheKey({ sourceSha: c1, suiteTree: tree, node: '22' }), 'out/suite/V5-server-full.log');
  writeFileSync(log, readFileSync(log, 'utf8').replace('ok 1 - works', 'ok 1 - works # edited'));
  assert.match(look({ sourceSha: c1, suiteTree: tree, node: '22' }).reason, /changed since it was stored: suite\/V5-server-full.log/);
  assert.match(look({ sourceSha: c1, suiteTree: 'f'.repeat(64), node: '22' }).reason, /no cached run/);
  assert.match(look({ sourceSha: c1, suiteTree: tree, node: '26' }).reason, /no cached run/);
  // the tampered entry is not reused: the gate runs the baseline again and keeps the existing entry untouched
  const c2 = repo.commit('apps/web/src/b.ts', 'two\n'); calls.length = 0;
  const out = join(repo.dir, '.lane/g2');
  await gate(repo, [c2, '--baseline', c1, '--out', out, '--cache', cache], fakeModal(calls));
  const r = receiptOf(out);
  assert.equal(r.baseline.source, 'run'); assert.match(r.baseline.cacheMiss, /changed since/); assert.deepEqual(calls.sort(), [c1, c2].sort());
  assert.equal(r.cache.notStored.find(s => s.label === 'baseline').reason, 'already cached');
});
test('a cached baseline on another Node patch is run again, never compared across runtimes', async t => {
  const repo = gateRepo(t), cache = mkdtempSync(join(dirname(repo.dir), 'souls-gate-cache-')); t.after(() => retireFixture(cache));
  const c1 = repo.commit('apps/web/src/a.ts', 'one\n'), calls = [];
  await gate(repo, [c1, '--baseline', repo.base, '--out', join(repo.dir, '.lane/g1'), '--cache', cache], fakeModal(calls));
  const c2 = repo.commit('apps/web/src/b.ts', 'two\n'); calls.length = 0;
  const out = join(repo.dir, '.lane/g2');
  const { rc } = await gate(repo, [c2, '--baseline', c1, '--out', out, '--cache', cache], fakeModal(calls, () => 'v22.24.0'));
  const r = receiptOf(out);
  assert.equal(rc, 0, r.blockers.join('\n')); assert.deepEqual(calls, [c2, c1]);
  assert.equal(r.baseline.source, 'run'); assert.match(r.baseline.cacheRejected, /runtime v22.23.0\/10.27.0 differs/);
  assert.equal(r.runs.baseline.metadata.nodeVersion, 'v22.24.0');
});
test('--baseline-results alone imports the baseline and runs only the candidate; --candidate-results alone is refused', async t => {
  assert.throws(() => parseArgs(['abc', '--candidate-results', '/x']), /needs --baseline-results/);
  assert.throws(() => parseArgs(['abc', '--dry-run', '--dry-run']), /duplicate option/);
  const repo = gateRepo(t), c1 = repo.commit('apps/web/src/a.ts', 'one\n'), calls = [];
  const first = join(repo.dir, '.lane/g1');
  await gate(repo, [c1, '--baseline', repo.base, '--out', first, '--no-cache'], fakeModal(calls));
  assert.equal(receiptOf(first).cache, undefined);
  const c2 = repo.commit('apps/web/src/b.ts', 'two\n'); calls.length = 0;
  const out = join(repo.dir, '.lane/g2');
  const { rc } = await gate(repo, [c2, '--baseline', c1, '--baseline-results', join(first, 'candidate'), '--out', out, '--no-cache'], fakeModal(calls));
  const r = receiptOf(out);
  assert.equal(rc, 0, r.blockers.join('\n')); assert.deepEqual(calls, [c2]); assert.equal(r.baseline.source, 'imported');
  // the import must be a run of the named baseline
  const wrong = join(repo.dir, '.lane/g3');
  assert.equal((await gate(repo, [c2, '--baseline', repo.base, '--baseline-results', join(first, 'candidate'), '--out', wrong, '--no-cache'], fakeModal([]))).rc, 1);
  assert.match(receiptOf(wrong).blockers.join('\n'), /baseline: metadata mismatch: sourceSha/);
});
test('cache-add stores only a validated run named by a passing gate receipt', async t => {
  const repo = gateRepo(t), cache = mkdtempSync(join(dirname(repo.dir), 'souls-gate-cache-')); t.after(() => retireFixture(cache));
  const c1 = repo.commit('apps/web/src/a.ts', 'one\n');
  const out = join(repo.dir, '.lane/g1');
  await gate(repo, [c1, '--baseline', repo.base, '--out', out, '--no-cache'], fakeModal([]));
  const added = cacheAdd(join(out, 'candidate'), { root: repo.dir, cacheDir: cache });
  assert.equal(added.stored, true, added.reason); assert.equal(cacheAdd(join(out, 'candidate'), { root: repo.dir, cacheDir: cache }).reason, 'already cached');
  const entry = JSON.parse(readFileSync(join(added.dir, 'CACHE.json'), 'utf8'));
  assert.equal(entry.provenance.label, 'candidate'); assert.equal(entry.provenance.receiptSha256, shaOf(readFileSync(join(out, 'receipt.json'))));
  // a blocked gate's run, or a run whose metadata no longer matches its harness, is refused
  const receipt = receiptOf(out); writeFileSync(join(out, 'receipt.json'), JSON.stringify({ ...receipt, status: 'blocked' }));
  assert.match(cacheAdd(join(out, 'baseline'), { root: repo.dir, cacheDir: mkdtempSync(join(dirname(repo.dir), 'souls-gate-cache-')) }).reason, /status blocked/);
  writeFileSync(join(out, 'receipt.json'), JSON.stringify(receipt));
  const meta = join(out, 'baseline/out/RUN-METADATA.json'), m = JSON.parse(readFileSync(meta, 'utf8'));
  writeFileSync(meta, JSON.stringify({ ...m, harnessArchiveSha256: 'e'.repeat(64) }));
  assert.match(cacheAdd(join(out, 'baseline'), { root: repo.dir, cacheDir: cache }).reason, /metadata mismatch: harnessArchiveSha256/);
});
test('a dry run prints the plan without Modal and without writing an output directory', async t => {
  const repo = gateRepo(t), cache = mkdtempSync(join(dirname(repo.dir), 'souls-gate-cache-')); t.after(() => retireFixture(cache));
  const c1 = repo.commit('apps/web/src/a.ts', 'one\n');
  const never = async () => { throw Error('Modal contacted'); };
  const out = join(repo.dir, '.lane/dry');
  const miss = await gate(repo, [c1, '--baseline', repo.base, '--out', out, '--cache', cache, '--dry-run'], never);
  assert.equal(miss.rc, 0); assert.ok(!existsSync(out));
  assert.match(miss.lines.at(-1), /RELEASE_GATE_PLAN .*baseline_source=run modal_runs=2/);
  assert.deepEqual(JSON.parse(miss.lines[0]).modalRuns, ['candidate', 'baseline']);
  await gate(repo, [c1, '--baseline', repo.base, '--out', join(repo.dir, '.lane/g1'), '--cache', cache], fakeModal([]));
  const hit = await gate(repo, ['HEAD', '--baseline', c1, '--out', out, '--cache', cache, '--dry-run'], never);
  assert.match(hit.lines.at(-1), /baseline_source=cached modal_runs=1/); assert.ok(!existsSync(out));
  const help = await gate(repo, ['--help'], never);
  assert.equal(help.rc, 0); assert.match(help.lines[0], /usage: release-gate.sh/);
});

// ── Scoped candidate gates (MODAL-POLICY rule 4) ──────────────────────────────────────────────────────────────────
test('scope: steps follow the changed areas; docs/tools never gate; anything unnamed takes the full contract', () => {
  const V6 = REQUIRED_STEPS.filter(s => s.startsWith('V6-'));
  assert.deepEqual(scopeFor(['apps/web/src/a.ts']).steps, ['V1-types', 'V2-build-root', 'V2-build-worlds', 'V3-bundle', 'V4-web']);
  assert.deepEqual(scopeFor(['apps/server/src/a.ts']).steps, ['V1-types', 'V3-packages', 'V3-walk', 'V5-server-full', ...V6]);
  assert.deepEqual(scopeFor(['packages/kernel/src/a.ts']).steps, ['V1-types', 'V3-packages', 'V3-mars-engine', 'V3-walk', 'V5-server-full']);
  assert.deepEqual(scopeFor(['tools/world-launcher/launcher.mjs']).steps, ['V3-launcher-unit', ...V6]);
  assert.deepEqual(scopeFor(['tools/client-eval/b.mjs']).steps, ['V3-client-cli']);
  assert.equal(scopeFor(['tools/edge-skill/a.mjs']).resolved, 'none', '#1754: the gate runs no legacy client test');
  assert.deepEqual(scopeFor(['tools/body-authoring/pip/robot.mjs']), { resolved: 'scoped', steps: ['V5-server-full'], diff: { files: 1, byArea: { 'tools/body-authoring/': 1 }, unmapped: [], unmappedCount: 0 } });
  const none = scopeFor(['docs/a.md', 'tools/test-harness/x.mjs', 'tools/ops/y.sh', 'README.md', '']);
  assert.equal(none.resolved, 'none'); assert.deepEqual(none.steps, []); assert.deepEqual(none.diff.byArea, { 'docs/': 2, 'tools/': 2 });
  for (const f of ['pnpm-lock.yaml', 'package.json', 'mars/viewer/engine/x.ts', 'worlds/eden/a.json', 'vendor/x.js', '.github/workflows/ci.yml']) {
    const r = scopeFor(['apps/web/src/a.ts', f]);
    assert.equal(r.resolved, 'full', f); assert.deepEqual(r.steps, REQUIRED_STEPS); assert.deepEqual(r.diff.unmapped, [f]);
  }
  // all three product areas: everything but the client CLI, launcher and harness self-tests
  assert.deepEqual(REQUIRED_STEPS.filter(s => !scopeFor(['apps/web/a.ts', 'apps/server/b.ts', 'packages/c/d.ts']).steps.includes(s)), ['V3-client-cli', 'V3-launcher-unit', 'V3-harness']);
  assert.throws(() => parseArgs(['abc', '--scope', 'some']), /--scope is full or auto/);
});
test('scope auto: a web-only candidate runs only its steps against the cached full baseline and is never cached', async t => {
  const repo = gateRepo(t), cache = mkdtempSync(join(dirname(repo.dir), 'souls-gate-cache-')); t.after(() => retireFixture(cache));
  const c1 = repo.commit('apps/server/src/a.ts', 'one\n'), calls = [];
  await gate(repo, [c1, '--baseline', repo.base, '--out', join(repo.dir, '.lane/g1'), '--cache', cache], fakeModal(calls));
  const c2 = repo.commit('apps/web/src/b.ts', 'two\n'); calls.length = 0; const onlys = [];
  const out = join(repo.dir, '.lane/g2');
  const { rc, lines } = await gate(repo, [c2, '--baseline', c1, '--out', out, '--cache', cache, '--scope', 'auto'], fakeModal(calls, undefined, onlys));
  const r = receiptOf(out);
  assert.equal(rc, 0, r.blockers.join('\n')); assert.deepEqual(calls, [c2]);
  assert.deepEqual(onlys, [['V1-types', 'V2-build-root', 'V2-build-worlds', 'V3-bundle', 'V4-web']]);
  assert.equal(r.scope.mode, 'auto'); assert.equal(r.scope.resolved, 'scoped'); assert.deepEqual(r.scope.diff.byArea, { 'apps/web/': 1 });
  assert.equal(r.scope.diff.range, `${c1}..${c2}`); assert.equal(r.baseline.source, 'cached'); assert.equal(r.status, 'pass');
  assert.deepEqual(r.cache.stored, []); assert.match(lines.at(-1), /scope=scoped/);
  // a scoped run is never a full-gate run: not as a baseline, not in the cache
  const full = readRun(join(out, 'candidate'), { schemaVersion: 1, sourceSha: c2, harnessTree: r.harness.tree, node: '22' }, manifest());
  assert.match(full.errors.join('\n'), /scoped run .* is not a full gate run/);
  assert.match(storeCache(cache, { ...full, errors: [] }, {}, repo.dir).reason, /scoped run/);
  // the full default on the same head runs every step again
  onlys.length = 0;
  const fullOut = join(repo.dir, '.lane/g3');
  await gate(repo, [c2, '--baseline', c1, '--out', fullOut, '--cache', cache], fakeModal([], undefined, onlys));
  assert.deepEqual(onlys, [[]]); assert.equal(receiptOf(fullOut).scope.resolved, 'full'); assert.equal(receiptOf(fullOut).cache.stored[0].label, 'candidate');
});
test('scope auto: docs/tools-only candidates are not gated (exit 0, no Modal); an unnamed path runs the full contract', async t => {
  const repo = gateRepo(t), cache = mkdtempSync(join(dirname(repo.dir), 'souls-gate-cache-')); t.after(() => retireFixture(cache));
  const c1 = repo.commit('docs/notes.md', 'notes\n');
  const c2 = repo.commit('tools/ops/tool.sh', 'echo\n');
  const out = join(repo.dir, '.lane/none'), never = async () => { throw Error('Modal contacted'); };
  const { rc, lines } = await gate(repo, [c2, '--baseline', repo.base, '--out', out, '--cache', cache, '--scope', 'auto'], never);
  const r = receiptOf(out);
  assert.equal(rc, 0); assert.equal(r.status, 'not-gated'); assert.equal(r.scope.resolved, 'none'); assert.deepEqual(r.blockers, []);
  assert.deepEqual(r.scope.diff.byArea, { 'docs/': 1, 'tools/': 1 }); assert.match(lines.at(-1), /RELEASE_GATE NOT-GATED .*scope=none/);
  const dry = await gate(repo, [c2, '--baseline', repo.base, '--cache', cache, '--scope', 'auto', '--dry-run'], never);
  assert.match(dry.lines.at(-1), /scope=none modal_runs=0/);
  const c3 = repo.commit('pnpm-lock.yaml', 'lock\n'), onlys = [];
  const fullOut = join(repo.dir, '.lane/full');
  await gate(repo, [c3, '--baseline', c1, '--out', fullOut, '--cache', cache, '--scope', 'auto'], fakeModal([], undefined, onlys));
  const f = receiptOf(fullOut);
  assert.equal(f.scope.resolved, 'full'); assert.deepEqual(f.scope.diff.unmapped, ['pnpm-lock.yaml']); assert.deepEqual(onlys, [[], []]);
});
test('cache-add stores a bare remote-suite run (no gate receipt) only when it passes on its own quarantine', async t => {
  const repo = gateRepo(t), cache = mkdtempSync(join(dirname(repo.dir), 'souls-gate-cache-')); t.after(() => retireFixture(cache));
  const c1 = repo.commit('apps/web/src/a.ts', 'one\n'), head = gitIn(repo.dir, 'rev-parse', 'HEAD');
  const runs = join(repo.dir, '.lane/runs'), bare = join(runs, 'bare'), failing = join(runs, 'failing');
  await fakeModal([])(bare, c1, head, '22', repo.dir);
  await fakeModal([])(failing, c1, head, '22', repo.dir);
  assert.ok(!existsSync(join(runs, 'receipt.json')));
  // an unquarantined test failure in an otherwise complete run is refused
  writeFileSync(join(failing, 'out/suite/V5-server-full.log'), tap([{ name: 'works', status: 'fail', source: 'apps/server/src/a.test.ts' }]));
  writeFileSync(join(failing, 'out/suite/SUMMARY.tsv'), readFileSync(join(failing, 'out/suite/SUMMARY.tsv'), 'utf8').replace('V5-server-full\t0', 'V5-server-full\t1'));
  const refused = cacheAdd(failing, { root: repo.dir, cacheDir: cache });
  assert.equal(refused.stored, false); assert.match(refused.reason, /run: V5-server-full: baseline failure has no quarantine: works/);
  const added = cacheAdd(bare, { root: repo.dir, cacheDir: cache });
  assert.equal(added.stored, true, added.reason);
  assert.equal(added.key, `${c1}-${suiteTree(repo.dir, 'HEAD')}-node22`);
  const entry = JSON.parse(readFileSync(join(added.dir, 'CACHE.json'), 'utf8'));
  assert.deepEqual(entry.provenance, { via: 'cache-add-bare', receipt: null });
  assert.equal(entry.harnessTree, gitIn(repo.dir, 'rev-parse', 'HEAD:tools/test-harness')); assert.equal(entry.suiteTree, suiteTree(repo.dir, 'HEAD'));
  assert.equal(lookupCache(cache, { sourceSha: c1, suiteTree: entry.suiteTree, node: '22' }, manifest(), REQUIRED_STEPS, {}, repo.dir).hit, true);
  // a wrong harness identity is still refused without a receipt
  const meta = join(failing, 'out/RUN-METADATA.json'), m = JSON.parse(readFileSync(meta, 'utf8'));
  writeFileSync(meta, JSON.stringify({ ...m, harnessTree: 'a'.repeat(40) }));
  assert.match(cacheAdd(failing, { root: repo.dir, cacheDir: cache }).reason, /metadata mismatch: harnessTree/);
});
test('cache-add stores a steps-only run (a CI-evidence baseline) under its steps key, never as a full run', async t => {
  const repo = gateRepo(t), cache = mkdtempSync(join(dirname(repo.dir), 'souls-gate-cache-')); t.after(() => retireFixture(cache));
  const c1 = repo.commit('apps/web/src/a.ts', 'one\n'), head = gitIn(repo.dir, 'rev-parse', 'HEAD');
  const only = REQUIRED_STEPS.filter(step => !['V1-types', 'V2-build-root', 'V3-client-cli', 'V3-launcher-unit', 'V4-web'].includes(step));
  const bare = join(repo.dir, '.lane/runs/only');
  await fakeModal([])(bare, c1, head, '22', repo.dir, only);
  const added = cacheAdd(bare, { root: repo.dir, cacheDir: cache });
  assert.equal(added.stored, true, added.reason);
  const suite = suiteTree(repo.dir, 'HEAD');
  assert.equal(added.key, cacheKey({ sourceSha: c1, suiteTree: suite, node: '22', only }));
  const entry = JSON.parse(readFileSync(join(added.dir, 'CACHE.json'), 'utf8'));
  assert.deepEqual(entry.only, only); assert.deepEqual(entry.provenance, { via: 'cache-add-bare', receipt: null, ciEvidence: true, only });
  assert.equal(lookupCache(cache, { sourceSha: c1, suiteTree: suite, node: '22', only }, manifest(), only, {}, repo.dir).hit, true, 'a gate executing the same steps reads it');
  assert.equal(lookupCache(cache, { sourceSha: c1, suiteTree: suite, node: '22' }, manifest(), REQUIRED_STEPS, {}, repo.dir).hit, false, 'never read as a full run');
  const other = only.slice(1);
  assert.equal(lookupCache(cache, { sourceSha: c1, suiteTree: suite, node: '22', only: other }, manifest(), other, {}, repo.dir).hit, false, 'nor for another step set');
  // a step the run claims but did not return is refused
  const short = join(repo.dir, '.lane/runs/short');
  await fakeModal([])(short, c1, head, '22', repo.dir, only);
  const meta = join(short, 'out/RUN-METADATA.json');
  writeFileSync(meta, JSON.stringify({ ...JSON.parse(readFileSync(meta, 'utf8')), only: [...only, 'V1-types'] }));
  assert.equal(cacheAdd(short, { root: repo.dir, cacheDir: mkdtempSync(join(dirname(repo.dir), 'souls-gate-cache-')) }).stored, false);
});
test('suite tree: a driver-only edit keeps the cache key and reuses the baseline; a container-side edit changes it', async t => {
  const repo = gateRepo(t), cache = mkdtempSync(join(dirname(repo.dir), 'souls-gate-cache-')); t.after(() => retireFixture(cache));
  repo.commit('tools/test-harness/modal_suite.py', 'V5_SHARDS = 2\n'); repo.commit('tools/test-harness/release-gate.mjs', '// driver v1\n');
  const c1 = repo.commit('apps/web/src/a.ts', 'one\n'), before = suiteTree(repo.dir, 'HEAD'), full = gitIn(repo.dir, 'rev-parse', 'HEAD:tools/test-harness');
  await gate(repo, [c1, '--baseline', repo.base, '--out', join(repo.dir, '.lane/g1'), '--cache', cache], fakeModal([]));
  assert.ok(DRIVER_ONLY.includes('release-gate.mjs') && !DRIVER_ONLY.includes('modal_suite.py') && !DRIVER_ONLY.includes('quarantine.json'));
  for (const f of DRIVER_ONLY) repo.commit(`tools/test-harness/${f}`, `// driver edit ${f}\n`);
  assert.equal(suiteTree(repo.dir, 'HEAD'), before); assert.notEqual(gitIn(repo.dir, 'rev-parse', 'HEAD:tools/test-harness'), full);
  const c2 = repo.commit('apps/web/src/b.ts', 'two\n'), calls = [];
  const out = join(repo.dir, '.lane/g2');
  const { rc } = await gate(repo, [c2, '--baseline', c1, '--out', out, '--cache', cache], fakeModal(calls));
  const r = receiptOf(out);
  assert.equal(rc, 0, r.blockers.join('\n')); assert.deepEqual(calls, [c2]); assert.equal(r.baseline.source, 'cached');
  assert.equal(r.baseline.harnessTree, full); assert.notEqual(r.harness.tree, full); assert.equal(r.baseline.suiteTree, r.harness.suiteTree);
  assert.equal(r.baseline.driverTestsChanged, true); assert.deepEqual(r.driverTestsRemoved, []);
  // anything a container runs changes the key: the next gate runs its baseline again
  repo.commit('tools/test-harness/modal_suite.py', 'V5_SHARDS = 3\n');
  assert.notEqual(suiteTree(repo.dir, 'HEAD'), before);
  repo.commit('tools/test-harness/one-validation.sh', 'echo\n'); const c3 = repo.commit('apps/web/src/c.ts', 'three\n'); calls.length = 0;
  const out3 = join(repo.dir, '.lane/g3');
  await gate(repo, [c3, '--baseline', c2, '--out', out3, '--cache', cache], fakeModal(calls));
  assert.equal(receiptOf(out3).baseline.source, 'run'); assert.deepEqual(calls.sort(), [c2, c3].sort());
});
test('suite tree: a renames-only change keeps the cached baseline; a quarantine change still re-runs it (#1461)', async t => {
  const repo = gateRepo(t), cache = mkdtempSync(join(dirname(repo.dir), 'souls-gate-cache-')); t.after(() => retireFixture(cache));
  const list = entries => JSON.stringify({ schemaVersion: 1, entries }) + '\n';
  repo.commit('tools/test-harness/renames.json', list([]));
  const c1 = repo.commit('apps/web/src/a.ts', 'one\n'), before = suiteTree(repo.dir, 'HEAD');
  await gate(repo, [c1, '--baseline', repo.base, '--out', join(repo.dir, '.lane/g1'), '--cache', cache], fakeModal([]));
  repo.commit('tools/test-harness/renames.json', list([{ step: 'V4-web', from: 'old', to: 'works', reason: 'fixture rename', pr: '#3' }]));
  assert.equal(suiteTree(repo.dir, 'HEAD'), before);
  const c2 = repo.commit('apps/web/src/b.ts', 'two\n'), calls = [], out = join(repo.dir, '.lane/g2');
  const { rc } = await gate(repo, [c2, '--baseline', c1, '--out', out, '--cache', cache], fakeModal(calls));
  const r = receiptOf(out);
  assert.equal(rc, 0, r.blockers.join('\n')); assert.deepEqual(calls, [c2]); assert.equal(r.baseline.source, 'cached');
  assert.equal(r.renamesSha256, shaOf(Buffer.from(list([{ step: 'V4-web', from: 'old', to: 'works', reason: 'fixture rename', pr: '#3' }]))));
  // a file the containers read (quarantine.json, read by the harness self-tests) changes the key: the baseline runs again
  repo.commit('tools/test-harness/quarantine.json', JSON.stringify({ ...manifest(), note: 'edited' }));
  assert.notEqual(suiteTree(repo.dir, 'HEAD'), before);
  const c3 = repo.commit('apps/web/src/c.ts', 'three\n'); calls.length = 0;
  const out3 = join(repo.dir, '.lane/g3');
  await gate(repo, [c3, '--baseline', c2, '--out', out3, '--cache', cache], fakeModal(calls));
  assert.equal(receiptOf(out3).baseline.source, 'run'); assert.deepEqual(calls.sort(), [c2, c3].sort());
});
test('cache: an entry stored under the old suite-tree definition is found when its harness recomputes to the current tree (#1461)', async t => {
  const repo = gateRepo(t), cache = mkdtempSync(join(dirname(repo.dir), 'souls-gate-cache-')); t.after(() => retireFixture(cache));
  const c1 = repo.commit('apps/web/src/a.ts', 'one\n'), tree = suiteTree(repo.dir, 'HEAD');
  await gate(repo, [c1, '--baseline', repo.base, '--out', join(repo.dir, '.lane/g1'), '--cache', cache], fakeModal([]));
  // what an entry keyed before #1461 looks like: the same run under another suite-tree hash in its name and CACHE.json
  const now = cacheKey({ sourceSha: c1, suiteTree: tree, node: '22' }), oldKey = cacheKey({ sourceSha: c1, suiteTree: 'e'.repeat(64), node: '22' });
  renameSync(join(cache, now), join(cache, oldKey));
  const entryPath = join(cache, oldKey, 'CACHE.json'), entry = JSON.parse(readFileSync(entryPath, 'utf8'));
  writeFileSync(entryPath, JSON.stringify({ ...entry, key: oldKey, suiteTree: 'e'.repeat(64) }));
  const hit = lookupCache(cache, { sourceSha: c1, suiteTree: tree, node: '22' }, manifest(), REQUIRED_STEPS, {}, repo.dir);
  assert.equal(hit.hit, true, hit.reason); assert.equal(hit.legacyKey, true); assert.equal(hit.key, oldKey);
  assert.match(lookupCache(cache, { sourceSha: c1, suiteTree: 'f'.repeat(64), node: '22' }, manifest(), REQUIRED_STEPS, {}, repo.dir).reason, /no cached run/);
  assert.match(lookupCache(cache, { sourceSha: c1, suiteTree: tree, node: '26' }, manifest(), REQUIRED_STEPS, {}, repo.dir).reason, /no cached run/);
  // through the gate: the old-key entry is the baseline, no baseline run
  const c2 = repo.commit('apps/web/src/b.ts', 'two\n'), calls = [], out = join(repo.dir, '.lane/g2');
  const { rc } = await gate(repo, [c2, '--baseline', c1, '--out', out, '--cache', cache], fakeModal(calls));
  const r = receiptOf(out);
  assert.equal(rc, 0, r.blockers.join('\n')); assert.deepEqual(calls, [c2]); assert.equal(r.baseline.source, 'cached'); assert.equal(r.baseline.legacyKey, true);
});
// ── CI evidence (#1463) ──
const CI_STEPS = ['V1-types', 'V2-build-root', 'V3-client-cli', 'V3-launcher-unit', 'V4-web', 'V5-server-full'];
const here = p => readFileSync(new URL(p, import.meta.url), 'utf8');
const tapLog = (names = ['works'], skipped = []) => [...names.map((n, i) => `2026-11-09T02:37:10.7160585Z ok ${i + 1} - ${n}`),
  ...skipped.map((n, i) => `2026-11-09T02:37:10.7160585Z ok ${names.length + i + 1} - ${n} # SKIP fixture`),
  `2026-11-09T02:37:10.7Z # tests ${names.length + skipped.length}`, '2026-11-09T02:37:10.7Z # pass 1', `2026-11-09T02:37:10.7Z # skipped ${skipped.length}`, '2026-11-09T02:37:10.7Z # todo 0'].join('\n');
const allJobs = { 'types-web': 'success', 'client-cli': 'success', 'launcher-0': 'success', 'launcher-1': 'success', 'launcher-2': 'success', web: 'success', latency: 'success', 'server-0': 'success', 'server-1': 'success', 'server-2': 'success', packages: 'success', native: 'success' };
function fakeGithub({ sha, runs, jobs, logs = {} }) {
  const calls = [];
  const ids = {};
  const api = path => { calls.push(path);
    if (path.includes('/workflows/ci.yml/runs?head_sha=')) return { workflow_runs: runs };
    const id = Number(/\/runs\/(\d+)\/jobs/.exec(path)?.[1]); return { jobs: Object.entries(jobs[id] || {}).map(([name, conclusion], i) => { ids[1000 + i] = name; return { id: 1000 + i, name, conclusion }; }) }; };
  const log = id => { const name = ids[id]; if (logs[name] instanceof Error) throw logs[name]; return logs[name] ?? tapLog(); };
  const files = { '.github/workflows/ci.yml': here('../../.github/workflows/ci.yml'), '.github/scripts/server-test-files.mjs': 'export const SERVER_SHARDS = 3;\n',
    '.github/scripts/ci-scope.mjs': '// picker\n', '.github/scripts/test-legs.mjs': here('../../.github/scripts/test-legs.mjs'), 'package.json': here('../../package.json'), 'tools/test-harness/web-suite.sh': here('./web-suite.sh'), 'tools/test-harness/web-loader.mjs': '// loader\n' };
  const base = { ...files };
  return { api, log, calls, files, base, args: (extra = {}) => ({ repo: 'o/r', api, log, file: p => files[p] ?? null, baselineFile: p => base[p] ?? null, ...extra }) };
}
const ciRun = (sha, extra = {}) => ({ id: 7, head_sha: sha, event: 'push', head_branch: 'main', status: 'completed', conclusion: 'success', path: '.github/workflows/ci.yml', html_url: 'https://github.com/o/r/actions/runs/7', ...extra });

test('CI evidence: the covered table is exact, and ci.yml still runs each covered command with those jobs', () => {
  assert.deepEqual(Object.keys(CI_COVERED).sort(), [...CI_STEPS].sort());
  const ci = here('../../.github/workflows/ci.yml'), names = new Set(JOBS.map(j => j.name));
  for (const [step, c] of Object.entries(CI_COVERED)) {
    for (const line of [c.command].flat()) assert.ok(ci.includes(line), `${step}: ci.yml runs ${line}`);
    for (const j of c.jobs) assert.ok(names.has(j.replace('*', '0')), `${step}: CI job ${j}`);
  }
  // the package.json scripts CI calls are the gate's commands today (one-validation.sh)
  const scripts = JSON.parse(here('../../package.json')).scripts, ov = here('./one-validation.sh').replaceAll(' --test-reporter=tap', '');
  assert.ok(ov.includes(scripts.typecheck)); assert.ok(ov.includes(scripts['test:client']));
  // the gate commands CI does not run the same way (one-validation.sh) stay on Modal
  for (const step of ['V2-build-worlds', 'V3-harness', 'V3-walk', 'V3-bundle', 'V3-packages', 'V3-mars-engine', ...REQUIRED_STEPS.filter(s => s.startsWith('V6-'))]) assert.ok(!CI_COVERED[step], step);
});

test('CI evidence: only a successful push-to-main or merge_group ci.yml run at the exact sha, and only steps whose jobs all succeeded', () => {
  const sha = 'a'.repeat(40);
  const full = fakeGithub({ sha, runs: [ciRun(sha)], jobs: { 7: allJobs } });
  const r = ciEvidence(sha, full.args());
  assert.deepEqual(r.covered, CI_STEPS, JSON.stringify(r.notCovered)); assert.equal(r.run.id, 7); assert.equal(r.run.event, 'push');
  assert.match(full.calls[1], /runs\/7\/jobs\?filter=latest/);
  const again = fakeGithub({ sha, runs: [ciRun(sha, { run_attempt: 2 })], jobs: { 7: allJobs } });
  assert.equal(ciEvidence(sha, again.args()).run.attempt, 2);
  // a failed or missing server shard keeps V5 on Modal; other steps stay covered
  const shard = fakeGithub({ sha, runs: [ciRun(sha)], jobs: { 7: { ...allJobs, 'server-2': 'cancelled' } } });
  const s2 = ciEvidence(sha, shard.args());
  assert.ok(!s2.covered.includes('V5-server-full')); assert.match(s2.notCovered['V5-server-full'], /server-2=cancelled/);
  // every launcher leg counts: one failed or missing leg keeps V3-launcher-unit on Modal
  const legs = Number(/launcher: \{ legs: (\d+)/.exec(here('../../.github/scripts/test-legs.mjs'))[1]);
  assert.deepEqual(Object.keys(allJobs).filter(j => j.startsWith('launcher-')), Array.from({ length: legs }, (_, i) => `launcher-${i}`));
  const leg = fakeGithub({ sha, runs: [ciRun(sha)], jobs: { 7: { ...allJobs, 'launcher-1': 'failure' } } });
  const l1 = ciEvidence(sha, leg.args());
  assert.deepEqual(l1.covered, CI_STEPS.filter(s => s !== 'V3-launcher-unit')); assert.match(l1.notCovered['V3-launcher-unit'], /launcher-1=failure/);
  const { 'launcher-2': _gone, ...twoLegs } = allJobs;
  assert.match(ciEvidence(sha, fakeGithub({ sha, runs: [ciRun(sha)], jobs: { 7: twoLegs } }).args()).notCovered['V3-launcher-unit'], /launcher-2=absent/);
  // a path-scoped merge-group run covers what it ran
  const mg = fakeGithub({ sha, runs: [ciRun(sha, { id: 8, event: 'merge_group', head_branch: 'gh-readonly-queue/main/pr-1' })], jobs: { 8: { 'types-web': 'success', web: 'success' } } });
  assert.deepEqual(ciEvidence(sha, mg.args()).covered, ['V1-types', 'V2-build-root', 'V4-web']);
  // a push run is preferred over a newer merge-group run
  const both = fakeGithub({ sha, runs: [ciRun(sha), ciRun(sha, { id: 9, event: 'merge_group', head_branch: 'gh-readonly-queue/main/pr-1' })], jobs: { 7: allJobs, 9: {} } });
  assert.equal(ciEvidence(sha, both.args()).run.id, 7);
  // refused: failed, in progress, another sha, a pull_request run, a push to another branch, another workflow file
  for (const bad of [{ conclusion: 'failure' }, { status: 'in_progress', conclusion: null }, { head_sha: 'b'.repeat(40) }, { event: 'pull_request' },
    { head_branch: 'feature' }, { path: '.github/workflows/other.yml' }]) {
    const g = fakeGithub({ sha, runs: [ciRun(sha, bad)], jobs: { 7: allJobs } });
    const e = ciEvidence(sha, g.args());
    assert.deepEqual(e.covered, [], JSON.stringify(bad)); assert.match(e.reason, /no successful schedule\/workflow_dispatch\/push\/merge_group ci.yml run/);
  }
  // 18 Nov: a push runs only the light legs; the daily or a manual run on main checks every job, so it is preferred
  assert.deepEqual(CI_EVENTS, ['schedule', 'workflow_dispatch', 'push', 'merge_group']);
  for (const event of ['schedule', 'workflow_dispatch']) {
    const daily = fakeGithub({ sha, runs: [ciRun(sha, { id: 5, event }), ciRun(sha, { id: 8 })], jobs: { 5: allJobs, 8: {} } });
    const d = ciEvidence(sha, daily.args());
    assert.deepEqual([d.run.id, d.covered], [5, CI_STEPS], event);
    const elsewhere = fakeGithub({ sha, runs: [ciRun(sha, { id: 5, event, head_branch: 'agent/1-x' })], jobs: { 5: allJobs } });
    assert.deepEqual(ciEvidence(sha, elsewhere.args()).covered, [], `${event} off main (a requested PR run) never counts`);
  }
  assert.match(ciEvidence(sha, full.args({ repo: null })).reason, /no GitHub repository/);
  assert.match(ciEvidence(sha, full.args({ api: () => { throw Error('HTTP 403'); } })).reason, /could not read CI runs: HTTP 403/);
});

test('CI evidence is bound to the baseline\'s CI definitions: each weakening probe falls back to Modal (#1463 review)', () => {
  const sha = 'a'.repeat(40);
  const probe = edit => { const g = fakeGithub({ sha, runs: [ciRun(sha)], jobs: { 7: allJobs } }); edit(g.files); return ciEvidence(sha, g.args()); };
  const yml = f => f['.github/workflows/ci.yml'];
  const workflowProbes = {
    'web-suite.sh || true': f => { f['.github/workflows/ci.yml'] = yml(f).replace('bash tools/test-harness/web-suite.sh', 'bash tools/test-harness/web-suite.sh || true'); },
    'continue-on-error': f => { f['.github/workflows/ci.yml'] = yml(f).replace('    timeout-minutes: ${{ matrix.kind', '    continue-on-error: true\n    timeout-minutes: ${{ matrix.kind'); },
    'test name filter': f => { f['.github/workflows/ci.yml'] = yml(f).replace('node --test --test-concurrency=1 "${files[@]}"', 'node --test --test-name-pattern=nothing --test-concurrency=1 "${files[@]}"'); },
    'echo of the command': f => { f['.github/workflows/ci.yml'] = yml(f).replace('              pnpm typecheck\n', '              echo "pnpm typecheck"\n'); },
  };
  for (const [name, edit] of Object.entries(workflowProbes)) {
    const r = probe(edit);
    assert.deepEqual(r.covered, [], name);
    for (const step of CI_STEPS) assert.match(r.notCovered[step], /CI definitions differ from the baseline's: ci\.yml|does not run/, `${name}: ${step}`);
  }
  // a file one step depends on drops only that step
  const one = (edit, step, why) => { const r = probe(edit); assert.deepEqual(r.covered, CI_STEPS.filter(s => s !== step), step); assert.match(r.notCovered[step], why); };
  one(f => { f['tools/test-harness/web-suite.sh'] += 'exit 0\n'; }, 'V4-web', /web-suite\.sh/);
  one(f => { f['tools/test-harness/web-loader.mjs'] += '// changed\n'; }, 'V4-web', /web-loader\.mjs/);
  one(f => { f['.github/scripts/server-test-files.mjs'] = 'export const SERVER_SHARDS = 4;\n'; }, 'V5-server-full', /server-test-files\.mjs/);
  one(f => { f['.github/scripts/test-legs.mjs'] += '// changed\n'; }, 'V3-launcher-unit', /test-legs\.mjs/);
  one(f => { f['package.json'] = JSON.stringify({ scripts: { ...JSON.parse(f['package.json']).scripts, typecheck: 'true' } }); }, 'V1-types', /package\.json#typecheck/);
  one(f => { f['package.json'] = JSON.stringify({ scripts: { ...JSON.parse(f['package.json']).scripts, 'test:client': 'true' } }); }, 'V3-client-cli', /package\.json#test:client/);
  // the job picker and a missing baseline definition drop everything; comments and the repo job do not count
  assert.deepEqual(probe(f => { f['.github/scripts/ci-scope.mjs'] += '// changed\n'; }).covered, []);
  const g = fakeGithub({ sha, runs: [ciRun(sha)], jobs: { 7: allJobs } }); delete g.base['.github/workflows/ci.yml'];
  assert.deepEqual(ciEvidence(sha, g.args()).covered, []);
  assert.deepEqual(probe(f => { f['.github/workflows/ci.yml'] = yml(f).replace('  repo:\n', '  repo:\n    # a comment\n').replace('timeout-minutes: 10\n', 'timeout-minutes: 11\n'); }).covered, CI_STEPS);
});

test('CI evidence refuses a covered job whose log shows an unquarantined skip or todo, or no complete test summary', () => {
  const sha = 'a'.repeat(40);
  const real = here('../world-launcher/backup-restic.test.mjs').includes("'backup, version history, restore by night, retention, off-box copy'");
  assert.ok(real, 'the launcher test the CI job used to skip');
  const skip = 'backup, version history, restore by night, retention, off-box copy';
  const g = fakeGithub({ sha, runs: [ciRun(sha)], jobs: { 7: allJobs }, logs: { 'launcher-1': tapLog(['works'], [skip]), 'server-1': '2026-11-09T02:37:10.7Z no tests ran\n' } });
  const r = ciEvidence(sha, g.args());
  assert.match(r.notCovered['V3-launcher-unit'], /unquarantined skip "backup, version history/);
  assert.match(r.notCovered['V5-server-full'], /server-1: incomplete node test summaries/);
  assert.deepEqual(r.covered, ['V1-types', 'V2-build-root', 'V3-client-cli', 'V4-web']);
  // a quarantined skip is evidence, and is listed
  const q = { entries: [{ step: 'V3-launcher-unit', id: skip, status: 'skip', reason: 'fixture', owner: 'fixture' }] };
  const ok = ciEvidence(sha, g.args({ quarantine: q }));
  assert.ok(ok.covered.includes('V3-launcher-unit')); assert.equal(ok.quarantinedSkips['V3-launcher-unit'][0].id, skip);
  // a summary that does not add up, or an unreadable log, is not evidence
  const odd = fakeGithub({ sha, runs: [ciRun(sha)], jobs: { 7: allJobs }, logs: { web: tapLog(['a']).replace('# skipped 0', '# skipped 2'), 'client-cli': new Error('HTTP 410 gone') } });
  const o = ciEvidence(sha, odd.args());
  assert.match(o.notCovered['V4-web'], /incomplete/); assert.match(o.notCovered['V3-client-cli'], /log unreadable \(HTTP 410 gone\)/);
  // the real CI log shapes (TAP behind timestamps, nested and escaped titles) parse
  const parsed = ciLogSkips(['2026-11-09T02:37:10.7Z     ok 3 - \\#12 nested # TODO later', '2026-11-09T02:37:10.7Z not ok 4 - flaky # SKIP off', '2026-11-09T02:37:10.7Z # tests 4', '2026-11-09T02:37:10.7Z # skipped 1', '2026-11-09T02:37:10.7Z # todo 1'].join('\n'));
  assert.deepEqual(parsed, { skipped: [{ id: '\\#12 nested', status: 'todo' }, { id: 'flaky', status: 'skip' }], summaries: 1, complete: true });
});

test('CI evidence gate: Modal runs only the uncovered steps against the cached full baseline; the receipt keeps its verdict and ships', async t => {
  const repo = gateRepo(t), cache = mkdtempSync(join(dirname(repo.dir), 'souls-gate-cache-')); t.after(() => retireFixture(cache));
  const c1 = repo.commit('apps/web/src/a.ts', 'one\n');
  await gate(repo, [c1, '--baseline', repo.base, '--out', join(repo.dir, '.lane/g1'), '--cache', cache], fakeModal([]));
  const c2 = repo.commit('apps/web/src/b.ts', 'two\n'), calls = [], onlys = [], seen = [], out = join(repo.dir, '.lane/g2');
  const evidence = sha => { seen.push(sha); return { covered: CI_STEPS, notCovered: {}, run: { id: 7, event: 'push', headSha: sha }, jobs: {} }; };
  const executed = REQUIRED_STEPS.filter(s => !CI_STEPS.includes(s));
  const { rc } = await gate(repo, [c2, '--baseline', c1, '--out', out, '--cache', cache], fakeModal(calls, undefined, onlys), [], { ciEvidence: evidence });
  const r = receiptOf(out);
  assert.equal(rc, 0, r.blockers.join('\n')); assert.deepEqual(seen, [c2]); assert.deepEqual(calls, [c2]); assert.deepEqual(onlys, [executed]);
  assert.equal(r.status, 'pass'); assert.equal(r.scope.resolved, 'full'); assert.deepEqual(r.scope.steps, REQUIRED_STEPS);
  assert.deepEqual(r.scope.executed, executed); assert.deepEqual(r.scope.ciCovered, CI_STEPS); assert.equal(r.ciEvidence.run.id, 7);
  assert.equal(r.baseline.source, 'cached'); assert.deepEqual(Object.keys(r.runs.candidate.steps).sort(), [...executed].sort());
  for (const k of ['blockers', 'newFailures', 'removed', 'unexpectedSkips']) assert.deepEqual(r[k], [], k);
  // the ship receipt and ship.sh's preflight accept it unchanged; V7 stays required
  const v7 = { schemaVersion: 1, step: 'V7', status: 'pass', dirty: false, source: c2, at: '2026-11-08T00:00:00.000Z', checks: [{ id: 'walk', ok: true }], failed: [] };
  const combined = combineReceipts(r, v7);
  assert.equal(combined.status, 'pass', combined.blockers.join('\n')); assert.deepEqual(combined.remainingExclusions, ['V8']);
  assert.deepEqual(receiptProblems(r, { ...combined, gate: { sha256: 'g' } }, c2, 'g'), []);
  assert.deepEqual(releaseReceiptProblems(publicReceipt(r, 'a'.repeat(64), v7, 'b'.repeat(64)), c2), []);
  assert.equal(combineReceipts(r, { ...v7, status: 'fail', checks: [{ id: 'walk', ok: false }] }).status, 'blocked');
  // the partial candidate is cached under a key naming its steps, and is the next gate's baseline for those steps
  const partKey = cacheKey({ sourceSha: c2, suiteTree: r.harness.suiteTree, node: '22', only: executed });
  assert.ok(existsSync(join(cache, partKey, 'CACHE.json'))); assert.ok(!existsSync(join(cache, cacheKey({ sourceSha: c2, suiteTree: r.harness.suiteTree, node: '22' }))));
  const c3 = repo.commit('apps/web/src/c.ts', 'three\n'); calls.length = 0; onlys.length = 0;
  const out3 = join(repo.dir, '.lane/g3');
  const third = await gate(repo, [c3, '--baseline', c2, '--out', out3, '--cache', cache], fakeModal(calls, undefined, onlys), [], { ciEvidence: evidence });
  const r3 = receiptOf(out3);
  assert.equal(third.rc, 0, r3.blockers.join('\n')); assert.deepEqual(calls, [c3]); assert.equal(r3.baseline.source, 'cached'); assert.deepEqual(r3.baseline.only, executed);
  assert.equal(r3.baseline.cacheKey, partKey);
  // a steps-only cached run never stands in for a full baseline
  assert.match(lookupCache(cache, { sourceSha: c2, suiteTree: r.harness.suiteTree, node: '22' }, manifest(), REQUIRED_STEPS, {}, repo.dir).reason, /no cached run/);
});

test('CI evidence gate: none (or --no-ci-evidence, or another Node) runs the full contract; a miss runs the baseline on the same steps', async t => {
  const repo = gateRepo(t), cache = mkdtempSync(join(dirname(repo.dir), 'souls-gate-cache-')); t.after(() => retireFixture(cache));
  const c1 = repo.commit('apps/web/src/a.ts', 'one\n'), calls = [], onlys = [], out = join(repo.dir, '.lane/n1');
  await gate(repo, [c1, '--baseline', repo.base, '--out', out, '--cache', cache], fakeModal(calls, undefined, onlys), [], { ciEvidence: () => ({ covered: [], reason: 'no successful push/merge_group ci.yml run' }) });
  const r = receiptOf(out);
  assert.deepEqual(onlys, [[], []]); assert.deepEqual(r.scope.executed, REQUIRED_STEPS); assert.match(r.ciEvidence.reason, /no successful/); assert.equal(r.status, 'pass');
  let asked = 0; const evidence = () => { asked++; return { covered: CI_STEPS, notCovered: {}, run: { id: 1 }, jobs: {} }; };
  const c2 = repo.commit('apps/web/src/b.ts', 'two\n'); onlys.length = 0;
  await gate(repo, [c2, '--baseline', c1, '--out', join(repo.dir, '.lane/n2'), '--no-cache', '--no-ci-evidence'], fakeModal([], undefined, onlys), [], { ciEvidence: evidence });
  assert.equal(asked, 0); assert.deepEqual(onlys, [[], []]); assert.equal(receiptOf(join(repo.dir, '.lane/n2')).ciEvidence, undefined);
  onlys.length = 0;
  await gate(repo, [c2, '--baseline', c1, '--out', join(repo.dir, '.lane/n3'), '--no-cache', '--node', '26'], fakeModal([], () => 'v26.1.0', onlys), [], { ciEvidence: evidence });
  assert.equal(asked, 0); assert.match(receiptOf(join(repo.dir, '.lane/n3')).ciEvidence.reason, /CI runs Node 22/);
  // a baseline with no cached run of either shape runs once, on exactly the executed steps, and is cached under that key
  const executed = REQUIRED_STEPS.filter(s => !CI_STEPS.includes(s)); onlys.length = 0; calls.length = 0;
  const out4 = join(repo.dir, '.lane/n4');
  const c3 = repo.commit('apps/web/src/c.ts', 'three\n');
  const c4 = repo.commit('apps/web/src/d.ts', 'four\n');
  const fourth = await gate(repo, [c4, '--baseline', c3, '--out', out4, '--cache', cache], fakeModal(calls, undefined, onlys), [], { ciEvidence: evidence });
  const r4 = receiptOf(out4);
  assert.equal(fourth.rc, 0, r4.blockers.join('\n')); assert.deepEqual(calls.sort(), [c3, c4].sort()); assert.deepEqual(onlys, [executed, executed]);
  assert.equal(r4.baseline.source, 'run'); assert.deepEqual(r4.baseline.only, executed); assert.match(r4.baseline.cacheMiss, /steps-only: no cached run/);
  assert.deepEqual(r4.cache.stored.map(s => s.label), ['baseline', 'candidate']);
  // the dry run says what CI covers and what Modal runs
  const lines = [];
  await gate(repo, [c4, '--baseline', c3, '--cache', cache, '--dry-run'], fakeModal([]), lines, { ciEvidence: evidence });
  const plan = JSON.parse(lines[0]);
  assert.deepEqual(plan.candidate.steps, executed); assert.deepEqual(plan.scope.ciCovered, CI_STEPS); assert.equal(plan.ciEvidence.run.id, 1);
  assert.match(lines.at(-1), new RegExp(`executed=${executed.length} ci_covered=${CI_STEPS.length} baseline_source=cached modal_runs=1`));
});

test('against a cached baseline with other driver files, only their own removed self-tests are not lost coverage', () => {
  const harness = (names, source) => { const p = parseTap(tap(names.map(name => ({ name, source }))), 'V3-harness');
    return { errors: [], steps: { 'V3-harness': { exit: '0', tests: p.tests, executedFiles: [] } } }; };
  const driver = 'tools/test-harness/release-gate.test.mjs', other = 'tools/test-harness/harness.test.mjs';
  const renamed = compareRuns(harness(['old name'], driver), harness(['new name'], driver), manifest(), new Set(), { driverTestsChanged: true });
  assert.equal(renamed.status, 'pass'); assert.equal(renamed.driverTestsRemoved[0].id, 'old name');
  assert.equal(compareRuns(harness(['old name'], driver), harness(['new name'], driver), manifest()).status, 'blocked');
  assert.equal(compareRuns(harness(['old name'], other), harness(['new name'], other), manifest(), new Set(), { driverTestsChanged: true }).status, 'blocked');
});

// A carry fixture models a genuinely qualified full run and keeps its executed
// TAP separate from the deliberately new bundle expectation assertion.
const carryOldBudget = () => ({ schema: 'bundle-budget/1', note: ['fixture original limits'], source: { sha: 'original' },
  total: { files: 2, bytes: 200000, gzip: 100000 }, chunks: { 'assets/old.js': { files: 1, bytes: 150000, gzip: 75000 } } });
const carryMeasurement = () => ({ total: { files: 2, bytes: 190000, gzip: 90000 }, chunks: {
  'assets/old.js': { files: 1, bytes: 100000, gzip: 50000 }, 'assets/shared.js': { files: 1, bytes: 90000, gzip: 40000 } } });
function writeCarryRun(out, meta, budget, current, nodeVersion = 'v22.23.0') {
  writeFullRun(out, meta, { nodeVersion });
  const names = ['budget comparator behavior', 'bundle total within +10% of baseline',
    'bundle: no new chunk of 100 KB or more without a baseline entry',
    ...Object.keys(budget.chunks).map(key => `bundle chunk ${key} within +10% of baseline`)];
  writeFileSync(join(out, 'out/suite/V3-bundle.log'), tap(names.map(name => ({ name }))));
  mkdirSync(join(out, 'out/suite/bundle'), { recursive: true });
  writeFileSync(join(out, 'out/suite/bundle/current.json'), JSON.stringify(current));
}
function carryFixture(t) {
  const repo = gateRepo(t), prefix = 'tools/test-harness/bundle-budget/';
  for (const name of ['budget.mjs', 'bundle-gate.test.mjs']) repo.commit(prefix + name, readFileSync(new URL('./bundle-budget/' + name, import.meta.url), 'utf8'));
  repo.commit('tools/lib/is-main.mjs', readFileSync(new URL('../lib/is-main.mjs', import.meta.url), 'utf8'));   // budget.mjs imports it
  const before = carryOldBudget(), source = repo.commit(prefix + 'baseline.json', JSON.stringify(before));
  const originalGate = join(repo.dir, '.lane/original-gate'), originalOut = join(originalGate, 'candidate');
  const meta = { schemaVersion: 1, sourceSha: source, harnessRef: source,
    harnessTree: gitIn(repo.dir, 'rev-parse', `${source}:tools/test-harness`),
    harnessArchiveSha256: shaOf(execFileSync('git', ['-C', repo.dir, 'archive', '--format=tar.gz', source, 'tools/test-harness'])),
    sourceArchiveSha256: shaOf('original-source-archive-' + source), node: '22' };
  writeCarryRun(originalOut, meta, before, carryMeasurement());
  const original = readRun(originalOut, meta, manifest()); assert.deepEqual(original.errors, []);
  writeFileSync(join(originalGate, 'receipt.json'), JSON.stringify({ schemaVersion: 1, status: 'pass', refs: { candidate: { sha: source } },
    scope: { resolved: 'full', steps: REQUIRED_STEPS }, blockers: [], newFailures: [], removed: [], unexpectedSkips: [], runs: { candidate: original } }));
  const cacheRoot = mkdtempSync(join(dirname(repo.dir), 'souls-carry-cache-')); t.after(() => retireFixture(cacheRoot));
  const stored = storeCache(cacheRoot, original, { via: 'gate', label: 'candidate', gate: originalGate, status: 'pass' }, repo.dir);
  assert.equal(stored.stored, true, stored.reason);
  const after = structuredClone(before); after.note.push('reviewed new-key registration');
  after.chunks['assets/shared.js'] = { files: 1, bytes: 110000, gzip: 45000 };
  const head = repo.commit(prefix + 'baseline.json', JSON.stringify(after));
  const options = () => ({ sourceSha: source, harnessRef: gitIn(repo.dir, 'rev-parse', 'HEAD'), node: '22', manifest: manifest(), root: repo.dir });
  const runRemote = (calls, runtime = 'v22.23.0', mutate = () => {}) => async (out, sourceSha, harnessRef, node) => {
    calls.push(sourceSha);
    writeCarryRun(out, { schemaVersion: 1, sourceSha, harnessRef, harnessTree: gitIn(repo.dir, 'rev-parse', `${harnessRef}:tools/test-harness`),
      harnessArchiveSha256: shaOf(execFileSync('git', ['-C', repo.dir, 'archive', '--format=tar.gz', harnessRef, 'tools/test-harness'])),
      sourceArchiveSha256: shaOf('candidate-source-archive-' + sourceSha), node }, after, carryMeasurement(), runtime);
    mutate(); return { exit: 0, timedOut: false, log: 'fixture', logSha256: '' };
  };
  return { repo, source, head, before, after, dir: stored.dir, cacheRoot, options, runRemote };
}

test('bundle baseline carry: original full execution stays immutable and candidate alone executes', async t => {
  const f = carryFixture(t), manifestPath = join(f.dir, 'CACHE.json'), cacheBefore = readFileSync(manifestPath),
    rawTapPath = join(f.dir, 'out/suite/V3-bundle.log'), tapBefore = readFileSync(rawTapPath);
  const proof = await prepareBundleBaselineCarry(f.dir, f.options());
  assert.equal(proof.provenance.unchangedStages.length, REQUIRED_STEPS.length - 1);
  assert.equal(proof.originalRun.metadata.harnessRef, f.source);
  assert.equal(proof.originalRun.metadata.harnessTree, gitIn(f.repo.dir, 'rev-parse', `${f.source}:tools/test-harness`));
  assert.equal(proof.originalRun.steps['V3-bundle'].tests.some(x => x.id.includes('assets/shared.js')), false);
  assert.ok(proof.comparisonRun.steps['V3-bundle'].tests.find(x => x.id.includes('assets/shared.js')).executed === false);
  assert.equal(proof.provenance.derivedAssertionsExecuted, false);
  const calls = [], out = join(f.repo.dir, '.lane/carry-gate');
  const result = await gate(f.repo, [f.head, '--baseline', f.source, '--baseline-bundle-carry', f.dir, '--cache', f.cacheRoot, '--out', out], f.runRemote(calls));
  const receipt = receiptOf(out);
  assert.equal(result.rc, 0, receipt.blockers.join('\n')); assert.deepEqual(calls, [f.head]);
  assert.equal(receipt.baseline.source, 'cached'); assert.equal(receipt.baseline.suiteTree, suiteTree(f.repo.dir, f.source));
  assert.notEqual(receipt.baseline.suiteTree, receipt.harness.suiteTree);
  assert.equal(receipt.baseline.bundleExpectationCarry.originalExecutionMetadata.harnessRef, f.source);
  assert.equal(receipt.runs.baseline.steps['V3-bundle'].tests.some(x => x.id.includes('assets/shared.js')), false);
  assert.deepEqual(readFileSync(manifestPath), cacheBefore); assert.deepEqual(readFileSync(rawTapPath), tapBefore);
  assert.deepEqual(receipt.cache.stored.map(x => x.label), ['candidate']);
  const ship = combineReceipts(receipt, { schemaVersion: 1, step: 'V7', status: 'pass', dirty: false, source: f.head, checks: [{ ok: true }] });
  assert.equal(ship.status, 'pass'); assert.deepEqual(ship.blockers, []);
  assert.equal(ship.baseline, f.source);
});

test('bundle baseline carry: opt-in forbids imports, disabled cache and partial scope', () => {
  for (const args of [['--baseline-results', '/x'], ['--candidate-results', '/x', '--baseline-results', '/y'], ['--no-cache'], ['--scope', 'auto']])
    assert.throws(() => parseArgs(['HEAD', '--baseline-bundle-carry', '/cache', ...args]), /requires full scope\/cache/);
});

test('bundle baseline carry: only the original qualified full-gate candidate is eligible', async t => {
  for (const change of ['bare-cache', 'partial-gate', 'execution-metadata']) {
    const f = carryFixture(t), cachePath = join(f.dir, 'CACHE.json'), entry = JSON.parse(readFileSync(cachePath));
    if (change === 'bare-cache') {
      entry.provenance.via = 'cache-add'; writeFileSync(cachePath, JSON.stringify(entry));
    } else {
      const path = join(entry.provenance.gate, 'receipt.json'), receipt = JSON.parse(readFileSync(path));
      if (change === 'partial-gate') receipt.scope.resolved = 'scoped';
      else receipt.runs.candidate.metadata.sourceArchiveSha256 = 'f'.repeat(64);
      writeFileSync(path, JSON.stringify(receipt));
    }
    const calls = [], out = join(f.repo.dir, '.lane/provenance-refused');
    const result = await gate(f.repo, ['HEAD', '--baseline', f.source, '--baseline-bundle-carry', f.dir, '--out', out], f.runRemote(calls));
    assert.equal(result.rc, 1); assert.deepEqual(calls, []);
    assert.match(receiptOf(out).blockers.join('\n'), /provenance required|full baseline|metadata differs/);
  }
});

test('bundle baseline carry: any other executed harness byte or quarantine change refuses before a candidate call', async t => {
  for (const file of ['one-validation.sh', 'quarantine.json', 'bundle-budget/budget.mjs', 'bundle-budget/bundle-gate.test.mjs']) {
    const f = carryFixture(t), path = 'tools/test-harness/' + file;
    const previous = existsSync(join(f.repo.dir, path)) ? readFileSync(join(f.repo.dir, path), 'utf8') : '';
    f.repo.commit(path, file === 'quarantine.json' ? JSON.stringify({ ...manifest(), unrelated: true }) : previous + '\n// changed suite byte\n');
    const calls = [], out = join(f.repo.dir, '.lane/refused');
    const result = await gate(f.repo, ['HEAD', '--baseline', f.source, '--baseline-bundle-carry', f.dir, '--out', out], f.runRemote(calls));
    assert.equal(result.rc, 1); assert.deepEqual(calls, []); assert.match(receiptOf(out).blockers.join('\n'), /only bundle-budget\/baseline.json/);
  }
});

test('bundle baseline carry: existing limits cannot be relaxed or removed, including the total', async t => {
  for (const change of ['total', 'old-chunk', 'removed-chunk', 'source']) {
    const f = carryFixture(t), budget = structuredClone(f.after);
    if (change === 'total') budget.total.bytes++;
    if (change === 'old-chunk') budget.chunks['assets/old.js'].bytes++;
    if (change === 'removed-chunk') delete budget.chunks['assets/old.js'];
    if (change === 'source') budget.source.sha = 'relabelled';
    f.repo.commit('tools/test-harness/bundle-budget/baseline.json', JSON.stringify(budget));
    await assert.rejects(prepareBundleBaselineCarry(f.dir, f.options()), /existing baseline|existing chunk/);
  }
});

test('bundle baseline carry: changed raw files or failed new expectations refuse, never relabelled as a valid cache', async t => {
  const badRaw = carryFixture(t);
  writeFileSync(join(badRaw.dir, 'out/suite/bundle/current.json'), '{}');
  await assert.rejects(prepareBundleBaselineCarry(badRaw.dir, badRaw.options()), /original cache invalid/);
  const badBudget = carryFixture(t), next = structuredClone(badBudget.after); next.chunks['assets/shared.js'] = { files: 1, bytes: 100, gzip: 100 };
  badBudget.repo.commit('tools/test-harness/bundle-budget/baseline.json', JSON.stringify(next));
  await assert.rejects(prepareBundleBaselineCarry(badBudget.dir, badBudget.options()), /does not satisfy/);
});

test('bundle baseline carry: runtime mismatch after candidate has no fallback baseline invocation', async t => {
  const f = carryFixture(t), calls = [], out = join(f.repo.dir, '.lane/runtime-mismatch');
  const result = await gate(f.repo, [f.head, '--baseline', f.source, '--baseline-bundle-carry', f.dir, '--out', out], f.runRemote(calls, 'v22.24.0'));
  assert.equal(result.rc, 1); assert.deepEqual(calls, [f.head]);
  assert.match(receiptOf(out).blockers.join('\n'), /runtime.*baseline fallback forbidden/);
});

test('bundle baseline carry: original evidence changing during candidate execution blocks without a baseline retry', async t => {
  const f = carryFixture(t), calls = [], out = join(f.repo.dir, '.lane/changed-during-candidate');
  const result = await gate(f.repo, [f.head, '--baseline', f.source, '--baseline-bundle-carry', f.dir, '--out', out],
    f.runRemote(calls, 'v22.23.0', () => writeFileSync(join(f.dir, 'out/suite/bundle/current.json'), '{}')));
  assert.equal(result.rc, 1); assert.deepEqual(calls, [f.head]); assert.match(receiptOf(out).blockers.join('\n'), /original cache invalid/);
});

test('bundle baseline carry: dry-run validates provenance but executes and writes nothing', async t => {
  const f = carryFixture(t), calls = [], out = join(f.repo.dir, '.lane/carry-dry-run');
  const result = await gate(f.repo, [f.head, '--baseline', f.source, '--baseline-bundle-carry', f.dir, '--out', out, '--dry-run'], f.runRemote(calls));
  assert.equal(result.rc, 0); assert.deepEqual(calls, []); assert.equal(existsSync(out), false);
  const plan = JSON.parse(result.lines[0]); assert.deepEqual(plan.modalRuns, ['candidate']);
  assert.equal(plan.baseline.bundleExpectationCarry.derivedAssertionsExecuted, false);
});
