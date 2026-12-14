import { test } from 'node:test';
import assert from 'node:assert/strict';
import { relative } from 'node:path';
import { fileURLToPath } from 'node:url';
import { POLICY_PATH, globToRegExp, loadPolicy, tierFor, tierForFile } from './tier.mjs';
import { SCOPE_RULES, scopeFor } from '../test-harness/release-gate.mjs';

const policy = loadPolicy();
const tier = (files, labels) => tierFor(files, policy, labels).tier;

test('docs, process and CI changes are T0', () => {
  assert.equal(tier(['README.md', 'docs/TESTING.md', '.github/workflows/ci.yml', 'changes/x.md', 'tools/playtest/a.mjs']), 'T0');
  assert.equal(tier([]), 'T0');
});

test('body-authoring source of the pinned presets is T1; other tools stay T0', () => {
  assert.deepEqual(tierForFile('tools/body-authoring/pip/robot.mjs', policy), { tier: 'T1', rule: 'tools/body-authoring/' });
  assert.equal(tier(['tools/body-authoring/centaur/centaur.test.mjs', 'docs/a.md']), 'T1');
  assert.equal(tier(['tools/body-authoring-notes/x.md']), 'T0');
});

test('package logic is T1; visible UI is T2; engines and the shared protocol are T3', () => {
  assert.equal(tier(['packages/world-compiler/src/x.ts', 'pnpm-lock.yaml']), 'T1');
  assert.equal(tier(['apps/web/src/hud.ts', 'docs/a.md']), 'T2');
  for (const file of ['packages/engine-native/src/x.ts', 'packages/kernel/src/k.ts', 'packages/protocol/src/p.ts']) assert.equal(tier([file]), 'T3', file);
  assert.equal(tier(['packages/kernel/src/k.ts'], ['tier:T0']), 'T3', 'labels never lower protection');
});

test('a change to the proof policy itself is T3, and only the policy file', () => {
  const self = relative(fileURLToPath(new URL('../../', import.meta.url)), POLICY_PATH);
  assert.deepEqual(tierForFile(self, policy), { tier: 'T3', rule: self }, 'the rule names the file loadPolicy reads');
  assert.deepEqual(tierForFile('docs/process/PROOF-POLICY.yml', policy), { tier: 'T3', rule: 'docs/process/PROOF-POLICY.yml' });
  assert.equal(tier(['docs/process/PROOF-POLICY.yml', 'changes/x.md', 'docs/process/agent-workflow.md']), 'T3');
  assert.equal(tier(['docs/process/PROOF-POLICY.yml'], ['tier:T0']), 'T3', 'labels never lower it');
  for (const file of ['docs/process/agent-workflow.md', 'docs/process/PROOF-POLICY.md', 'docs/process/PROOF-POLICY.yml.bak']) {
    assert.deepEqual(tierForFile(file, policy), { tier: 'T0', rule: 'docs/' }, file);
  }
});

test('path policy keeps first-match precedence, independent of tier rank', () => {
  const custom = loadPolicy('paths:\n  - { prefix: "specific/", tier: T1 }\n  - { glob: "**", tier: T3 }\ndefault_tier: T1\n');
  assert.deepEqual(tierForFile('specific/file.ts', custom), { tier: 'T1', rule: 'specific/' });
});

test('the highest file wins and a label can raise but not lower', () => {
  assert.equal(tier(['docs/a.md', 'apps/web/x.ts']), 'T2');
  assert.equal(tier(['docs/a.md'], ['tier:T3']), 'T3');
  assert.equal(tier(['apps/web/x.ts'], ['tier:T0']), 'T2');
  assert.equal(tierFor(['docs/a.md'], policy, ['tier:T3']).raisedByLabel, 'T3');
});

test('unknown paths take default_tier', () => {
  assert.deepEqual(tierForFile('something-new/x', policy), { tier: policy.defaultTier, rule: 'default_tier' });
});

test('every release-gate scope prefix has its own rule (the two maps stay in step)', () => {
  for (const [prefix] of SCOPE_RULES) assert.notEqual(tierForFile(`${prefix}x/y.ts`, policy).rule, 'default_tier', prefix);
});

// K15 (#2637): Engine v2 is T1 until the cut-over, docs included, and never runs today's release gate.
test('a v2/-only change is T1 with gate scope none', () => {
  for (const file of ['v2/crates/seed/src/lib.rs', 'v2/docs/TRUNK.md', 'v2/Cargo.toml', 'v2/tools/ci.sh']) {
    assert.deepEqual(tierForFile(file, policy), { tier: 'T1', rule: 'v2/' }, file);
  }
  assert.equal(tier(['v2/crates/seed/src/lib.rs', 'v2/docs/TRUNK.md', 'changes/x.md']), 'T1');
  assert.equal(scopeFor(['v2/crates/seed/src/lib.rs', 'v2/docs/TRUNK.md']).resolved, 'none');
  assert.equal(scopeFor(['v2/x.rs', 'apps/web/src/hud.ts']).resolved, 'scoped', 'v2 adds nothing to another change\'s scope');
  assert.equal(tierForFile('v2-notes/x.md', policy).rule, 'default_tier', 'only the v2/ directory');
});

test('globs support *, ** and {a,b}', () => {
  assert.ok(globToRegExp('apps/server/src/{edge,soul}*').test('apps/server/src/soul-state.ts'));
  assert.ok(!globToRegExp('apps/server/src/{edge,soul}*').test('apps/server/src/x/soul.ts'));
  assert.ok(globToRegExp('packages/engine-*/**').test('packages/engine-toy/src/a/b.ts'));
  assert.ok(globToRegExp('*.md').test('README.md') && !globToRegExp('*.md').test('docs/a.md'));
});

test('malformed rules are rejected', () => {
  assert.throws(() => loadPolicy('paths:\n  - prefix: docs/\ndefault_tier: T1\n'));
  assert.throws(() => loadPolicy('paths:\n  - { prefix: "docs/", tier: T9 }\ndefault_tier: T1\n'));
});

// #928: a `when: tests-only` rule applies only when the change touches nothing but tests and T0 paths. The edge family
// that used it left with apps/server (#2839); the rule kind stays, checked on a policy of its own.
test('a tests-only rule computes its tier only when the change touches nothing but tests and T0 paths', () => {
  const own = loadPolicy(['paths:', '  - { prefix: "docs/", tier: T0 }', '  - { prefix: "changes/", tier: T0 }',
    '  - { glob: "lib/edge*.test.{ts,mjs}", tier: T1, when: tests-only }', '  - { glob: "lib/edge*", tier: T3 }',
    '  - { prefix: "lib/", tier: T1 }', 'default_tier: T1', ''].join('\n'));
  const t = files => tierFor(files, own).tier;
  assert.equal(t(['lib/edge-a.test.ts', 'changes/x.md']), 'T1');
  assert.equal(t(['lib/edge-x.test.mjs', 'docs/a.md', 'lib/edge-y.test.ts']), 'T1');
  assert.equal(t(['lib/edge-x.test.ts', 'lib/edge-x.ts']), 'T3', 'with product code under the family');
  assert.equal(t(['lib/edge-x.test.ts', 'lib/fixture.ts']), 'T3', 'with a shared fixture (T1, not a test)');
  assert.deepEqual(tierForFile('lib/edge-x.test.ts', own), { tier: 'T3', rule: 'lib/edge*' }, 'without the change context the T3 rule applies');
  assert.equal(tierForFile('lib/edge-x.test.ts', own, { testsOnly: true }).tier, 'T1');
  assert.equal(t(['lib/edge-x.spec.ts']), 'T3', 'only *.test.ts and *.test.mjs');
  assert.throws(() => loadPolicy('paths:\n  - { prefix: "a/", tier: T1, when: sometimes }\ndefault_tier: T1\n'), /unknown when/);
});
