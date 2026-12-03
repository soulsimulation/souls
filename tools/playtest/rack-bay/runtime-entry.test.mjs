import test from 'node:test';
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
test('joined build entrypoint reaches artifact admission without a circular top-level await', () => {
  const result = spawnSync(process.execPath, ['tools/playtest/rack-bay/first-build.mjs'], {encoding: 'utf8'});
  assert.equal(result.status, 1);
  assert.doesNotMatch(result.stderr, /unsettled top-level await/);
  assert.match(result.stderr, /local joined-build setup or observation failed/);
});
