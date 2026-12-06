import test from 'node:test';
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
test('joined build entrypoint reaches artifact admission without a circular top-level await', () => {
  const result = spawnSync(process.execPath, ['tools/playtest/rack-bay/first-build.mjs'], {encoding: 'utf8'});
  assert.equal(result.status, 1);
  assert.doesNotMatch(result.stderr, /unsettled top-level await/);
  assert.match(result.stderr, /local joined-build setup or observation failed/);
});

test('preparation and recording conflict before artifact admission or launch', async () => {
  const {main} = await import('./build-runtime.mjs');
  await assert.rejects(main(['--prepare-only','--record']),/recording and preparation-only cannot be combined/);
});

test('recording with default humanoids reaches native artifact admission without BODY arguments', async () => {
  const {main} = await import('./build-runtime.mjs');
  await assert.rejects(main(['--record']), /prebuilt engine and replica artifacts are required/);
});

test('entrypoint retains the failing source location without publishing raw error details', () => {
  const result = spawnSync(process.execPath, ['tools/playtest/rack-bay/first-build.mjs','--prepare-only','--record'], {encoding: 'utf8'});
  assert.equal(result.status,1);
  const diagnostic=JSON.parse(result.stderr.slice(result.stderr.indexOf('{')));
  assert.equal(diagnostic.name,'Error');assert.match(diagnostic.source,/^tools\/playtest\/rack-bay\/build-runtime\.mjs:\d+:\d+$/);
  assert(!result.stderr.includes(process.cwd()));assert(!Object.hasOwn(diagnostic,'message'));assert(!Object.hasOwn(diagnostic,'stack'));
});
