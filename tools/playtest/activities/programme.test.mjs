// #6483: the programme playtest's policy and verdict, without a world; and the two programme files' shape.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { shortened, stepFor, verdict } from './programme.mjs';

const file = (name) => JSON.parse(readFileSync(new URL(`../../../content/programmes/${name}.json`, import.meta.url), 'utf8'));

test('the programme files: a title and parts, each a title, a place by name and whole minutes', () => {
  for (const [name, minutes] of [['party', [20, 15, 30]], ['conference', [15, 15, 20, 10]]]) {
    const p = file(name);
    assert.equal(typeof p.title, 'string');
    assert.deepEqual(p.parts.map((x) => x.for_min), minutes, name);
    let at = 0;
    for (const x of p.parts) {
      assert.ok(x.title && x.place && Number.isInteger(x.in_min), JSON.stringify(x));
      assert.equal(x.in_min, at, `${name}: parts back to back`);
      at += x.for_min;
    }
  }
  assert.deepEqual(shortened(file('party'), 1).parts.map((x) => [x.place, x.in_min, x.for_min]),
    [['Shared meal table', 0, 1], ['Party table', 1, 1], ['Dance floor', 2, 1]]);
});

test('a seat does whatson\'s first command: the join of the part on now, leaving where it is first', () => {
  assert.deepEqual(stepFor({ in: null }, { next: 'join aa-1' }), [['join', 'aa-1']]);
  assert.deepEqual(stepFor({ in: 'aa-1', toGo: 'leave aa-1' }, { next: 'join aa-1' }), [], 'already there');
  assert.deepEqual(stepFor({ in: 'aa-1', toGo: 'leave aa-1' }, { next: 'join aa-2' }), [['leave', 'aa-1'], ['join', 'aa-2']]);
  assert.deepEqual(stepFor({ in: 'aa-1' }, { next: 'calendar interest <id>   (say you will come)' }), [], 'nothing on: stay');
});

test('the verdict: the meal before the dance, one thing at a time', () => {
  const ok = { name: 'Ama', log: [{ did: 'join', id: 'm', ok: true }, { did: 'leave', id: 'm', ok: true }, { did: 'join', id: 'p', ok: true },
    { did: 'leave', id: 'p', ok: true }, { did: 'join', id: 'd', ok: true }] };
  const twice = { name: 'Bea', log: [{ did: 'join', id: 'm', ok: true }, { did: 'join', id: 'd', ok: true }] };
  const skipped = { name: 'Cai', log: [{ did: 'join', id: 'd', ok: true }] };
  const v = verdict([ok, twice, skipped], { meal: 'm', dance: 'd' });
  assert.deepEqual(v.seats.map((s) => [s.name, s.ok, s.overlap]), [['Ama', true, false], ['Bea', false, true], ['Cai', false, false]]);
  assert.equal(v.ok, false);
});
