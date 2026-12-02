import assert from 'node:assert/strict';
import test from 'node:test';
import {mkdirSync, mkdtempSync, writeFileSync, symlinkSync, rmSync} from 'node:fs';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {planInputPath} from './input-path.mjs';

test('input policy rejects private subtrees and credential names before and after symlink resolution', () => {
  const scratch = fileURLToPath(new URL('../../../.local/', import.meta.url));
  mkdirSync(scratch, {recursive: true});
  const root = mkdtempSync(join(scratch, 'plan-path-fixture-'));
  try {
    for (const path of ['.local/plans/ok.json', 'content/kinds/sample.json',
      '.local/strangers-conference-tests/plan.json', '.local/_private/plan.json',
      '.local/plans/credentials.json', '.local/plans/.env', '.local/.souls/credentials.json']) {
      const target = join(root, path);
      mkdirSync(join(target, '..'), {recursive: true});
      writeFileSync(target, '{}');
    }
    for (const path of ['.local/plans/ok.json', 'content/kinds/sample.json'])
      assert.equal(planInputPath(root, path), join(root, path));
    for (const path of ['.local/strangers-conference-tests/plan.json', '.local/_private/plan.json',
      '.local/plans/credentials.json', '.local/plans/.env', '.local/.souls/credentials.json']) {
      assert.throws(() => planInputPath(root, path), /plan input/);
      const link = join(root, '.local/plans/link.json');
      symlinkSync(join(root, path), link);
      assert.throws(() => planInputPath(root, link), /plan input/);
      rmSync(link);
    }
    symlinkSync(join(root, '.local/plans/ok.json'), join(root, '.local/plans/credentials-link.json'));
    assert.throws(() => planInputPath(root, '.local/plans/credentials-link.json'), /plan input/);
    assert.throws(() => planInputPath(root, '../outside.json'), /plan input/);
  } finally { rmSync(root, {recursive: true, force: true}); }
});

test('runtime output stays in ignored local storage through existing ancestor symlinks', async () => {
  const {localOutputPath} = await import('./input-path.mjs');
  const scratch = fileURLToPath(new URL('../../../.local/', import.meta.url));
  const root = mkdtempSync(join(scratch, 'output-path-fixture-'));
  try {
    mkdirSync(join(root, '.local/allowed'), {recursive: true});
    mkdirSync(join(root, 'outside'), {recursive: true});
    mkdirSync(join(root, '.local/strangers-conference-tests'), {recursive: true});
    symlinkSync(join(root, 'outside'), join(root, '.local/escape'));
    symlinkSync(join(root, '.local/strangers-conference-tests'), join(root, '.local/hidden'));
    assert.equal(localOutputPath(root, '.local/allowed/new/deep'), join(root, '.local/allowed/new/deep'));
    for (const path of ['outside/new', '.local/escape/new/deep', '.local/hidden/new',
      '.local/_private/new', '.local/credentials/new', '.local/.env', '../outside'])
      assert.throws(() => localOutputPath(root, path), /runtime output/);
  } finally { rmSync(root, {recursive: true, force: true}); }
});

test('private runtime segments are rejected lexically without case sensitivity', async () => {
  const {localOutputPath} = await import('./input-path.mjs');
  const root = fileURLToPath(new URL('../../../', import.meta.url));
  for (const path of ['.local/_PRIVATE/unopened.json', '.local/STRANGERS-CONFERENCE-TESTS/unopened.json']) {
    assert.throws(() => planInputPath(root, path), /plan input/);
    assert.throws(() => localOutputPath(root, path), /runtime output/);
  }
});
