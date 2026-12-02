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
