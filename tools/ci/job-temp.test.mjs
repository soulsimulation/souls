import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import test from 'node:test';

test('Linux job temporary lifecycle and ownership fixtures', { skip: process.platform !== 'linux' }, () => {
  const result = spawnSync('python3', [fileURLToPath(new URL('./job-temp.test.py', import.meta.url))], {
    encoding: 'utf8', timeout: 30_000, env: { ...process.env, PYTHONDONTWRITEBYTECODE: '1' },
  });
  assert.equal(result.status, 0, result.stderr || String(result.error));
  assert.match(result.stderr, /Ran 8 tests/);
});
