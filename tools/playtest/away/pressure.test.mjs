import { test } from 'node:test';
import { strict as assert } from 'node:assert';
import { pressureSampler } from './pressure.mjs';
test('pressure sampling requests executable names only and does not classify a generic runtime as a known test', () => {
  const calls = [], sample = pressureSampler({ ps: (command, args) => { calls.push([command, args]); return '/bin/node\n/bin/vitest\n/bin/rustc\n'; } });
  const row = sample();
  assert.deepEqual(calls, [['ps', ['-axo', 'comm=']]]);
  assert.equal(row.competingBuilds, 1);
  assert.equal(row.namedTestExecutables, 1);
  assert.equal(row.genericRuntimes, 1);
  assert.equal(row.pressureFree, false);
  assert.ok(!JSON.stringify(row).includes('/bin/'));
});
