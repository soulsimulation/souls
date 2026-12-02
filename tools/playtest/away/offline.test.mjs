import { test } from 'node:test';
import { strict as assert } from 'node:assert';
import { lidAdapter } from './offline.mjs';

test('live closed-lid control refuses before any scheduler or fixture access', () => {
  let commands = 0;
  const options = { exec: async () => { commands++; } };
  for (const key of ['home', 'out', 'seats', 'platform', 'uid']) Object.defineProperty(options, key, { get() { throw Error('Fixture option must not be read.'); } });
  assert.throws(() => lidAdapter(options), { code: 'away-offline-unsupported' });
  assert.equal(commands, 0);
  assert.throws(() => lidAdapter(), /unsupported/);
});
