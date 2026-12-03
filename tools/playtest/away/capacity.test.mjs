import assert from 'node:assert/strict';
import test from 'node:test';
import { fixtureCast } from './capacity.mjs';

test('default cast preserves the eight profiles and two owner homes', () => {
  const cast = fixtureCast();
  assert.deepEqual(cast.map(s => s.name), ['Alder', 'Birch', 'Cedar', 'Dogwood', 'Elm', 'Fern', 'Grove', 'Hazel']);
  assert.deepEqual(cast.map(s => s.homeFolder), [...Array(5).fill('owner-one'), ...Array(3).fill('owner-two')]);
  assert.deepEqual([...new Set(cast.map(s => s.owner))], ['away-owner-one', 'away-owner-two']);
});

test('twenty-one Souls use independent owner homes with at most five per owner', () => {
  const cast = fixtureCast(21);
  assert.equal(cast.length, 21);
  assert.equal(new Set(cast.map(s => s.label)).size, 21);
  assert.equal(new Set(cast.map(s => s.name)).size, 21);
  const homes = Map.groupBy(cast, s => s.homeFolder);
  assert.deepEqual([...homes.values()].map(group => group.length), [5, 5, 5, 5, 1]);
  for (const group of homes.values()) assert.equal(new Set(group.map(s => s.owner)).size, 1);
  assert.equal(new Set(cast.map(s => s.owner)).size, homes.size);
  assert.deepEqual(cast.slice(0, 8), fixtureCast());
});

test('capacity rejects malformed or reduced casts before any fixture creation', () => {
  for (const value of [0, 7, -1, 8.5, NaN, Infinity, '21', Number.MAX_SAFE_INTEGER + 1]) {
    assert.throws(() => fixtureCast(value), { code: 'away-soul-count' });
  }
});
