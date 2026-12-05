import test from 'node:test';
import assert from 'node:assert/strict';
import { parseUnits, namesOf, running, extra, line } from './running-worlds.mjs';

const A = 'a'.repeat(32) + '-' + 'b'.repeat(32) + '-0', B = 'c'.repeat(32) + '-' + 'd'.repeat(32) + '-0';
const units = (...ids) => ids.map((i) => `worldd@${i}.service loaded active running Souls world ${i}`).join('\n') + '\n';

test('parseUnits reads worldd@ instances from list-units, and nothing else', () => {
  assert.deepEqual(parseUnits(units(B, A) + 'souls-gateway@x.service loaded active running gw\n'), [A, B]);
  assert.deepEqual(parseUnits(''), []);
});

test('running names a world by the placement registry, else by its instance', () => {
  const registry = { format: 'souls/world-authority/1', worlds: { 'walk-0152': { instance: B } } };
  assert.equal(namesOf(registry).get(B), 'walk-0152');
  const got = running({ systemctl: () => units(A, B), registry });
  assert.deepEqual(got, [{ instance: A, name: null }, { instance: B, name: 'walk-0152' }]);
});

test('extra names each world running after that was not before; equal lists have none', () => {
  const before = { worlds: [{ instance: A, name: 'eden' }] };
  const after = { worlds: [{ instance: A, name: 'eden' }, { instance: B, name: 'walk-0152' }] };
  assert.deepEqual(extra(before, before), []);
  assert.deepEqual(extra(before, after).map(line), [`release.extra-world: walk-0152 (${B})`]);
  assert.deepEqual(extra(after, before), [], 'a world fewer (archived, or one the release skipped) is not an extra one');
});
