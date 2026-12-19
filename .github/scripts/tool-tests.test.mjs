// #8840: every test file is run by some job, and a planted one that no job runs is named.
import test from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { BY_HAND, GOING } from './tests-not-run.mjs';
import { SLOW, commands, glob, named, rendererTests, startsItself, toolTests, unrun } from './tool-tests.mjs';

const root = fileURLToPath(new URL('../..', import.meta.url));
const tracked = execFileSync('git', ['ls-files'], { cwd: root, encoding: 'utf8', maxBuffer: 64 << 20 }).split('\n').filter(Boolean);

test('every test file is run by a job', () => {
  assert.deepEqual(unrun(root, tracked), [], 'no job runs these: put each beside the tests of a job (.github/scripts/tool-tests.mjs says how they are found)');
});

test('a new test file that no job runs is named; one in a folder a job runs whole is not', () => {
  const planted = ['tools/new-tool/new.test.mjs', 'v2/tools/ops/new.test.mjs', 'apps/web/new.test.ts', 'packages/new/src/new.test.ts',
    'tools/new-tool/new.e2e.mjs', 'apps/web/new.spec.ts', 'tools/new-tool/new.test.sh', 'tools/new-tool/new_test.py', 'tools/edge-skill/new.test.mjs', 'tools/context-views/new.test.mjs'];
  assert.deepEqual(unrun(root, [...tracked, ...planted]), planted);
  assert.deepEqual(unrun(root, [...tracked, 'tools/lib/new.test.mjs', 'mars/viewer/app/new.test.ts', 'v2/web/src/new.test.ts']), []);
});

test('a name in a comment, or in a workflow started only by hand, runs nothing', () => {
  assert.deepEqual(named('  # node --test a/b.test.mjs\n  node --test c/*.test.mjs # and d.test.mjs\n', ['.', 'v2']), ['c/*.test.mjs', 'v2/c/*.test.mjs']);
  assert.equal(commands('# a\nb'), 'b');
  assert.ok(startsItself('on:\n  # why\n  workflow_dispatch:\n  schedule:\n    - cron: x\n'));
  assert.ok(startsItself('on: [push, workflow_dispatch]\n'));
  assert.ok(!startsItself('on:\n  workflow_dispatch:\n  workflow_call:\njobs:\n  push:\n'));
});

test('a glob is read as the shell reads it', () => {
  assert.ok(glob('a/*.test.mjs').test('a/x.test.mjs') && !glob('a/*.test.mjs').test('a/b/x.test.mjs'));
  assert.ok(glob('a/**/*.test.{ts,mjs}').test('a/x.test.ts') && glob('a/**/*.test.{ts,mjs}').test('a/b/c/x.test.mjs'));
});

test('the lists hold files that exist, each once: a file that is gone leaves its list, and what a person runs has its reason', () => {
  const all = [...toolTests(tracked), ...rendererTests(tracked), ...SLOW, ...GOING, ...Object.keys(BY_HAND)];
  for (const why of Object.values(BY_HAND)) assert.ok(why.length > 20, why);
  assert.equal(new Set(all).size, all.length);
  for (const f of all) assert.ok(existsSync(`${root}/${f}`), `${f} is listed but does not exist: take it off its list`);
});
