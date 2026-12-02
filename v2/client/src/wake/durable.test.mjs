import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { Wakes, HELD_MS } from './wake.mjs';

test('rules, queued and held reasons survive a serialized restart without resetting budget or IDs', () => {
  const first = new Wakes('me');
  first.add({ when: { event: 'souls:said' }, why: 'check who spoke' }, 100);
  first.onEvent({ name: 'souls:said', actor: 'other' }, 200);
  const handed = first.deliver(200);
  first.onEvent({ name: 'souls:said', actor: 'other' }, 300);
  const next = new Wakes('me', { saved: JSON.parse(JSON.stringify(first.snapshot())) });
  assert.equal(next.rules.length, 1);
  assert.equal(next.held.length, 1);
  assert.equal(next.queue.length, 1);
  assert.equal(next.delivered.length, 1);
  assert.deepEqual(next.held[0].wakes, handed);
  assert.notEqual(next.queue[0].wakeId, handed[0].wakeId);
  assert.equal(next.add({ when: { event: 'souls:other' } }, 400).id, 'w2');
  next.expire(200 + HELD_MS);
  assert.equal(next.queue.reduce((n, w) => n + w.count, 0), 2);
});

test('defaults cap wake deliveries at four hourly and twenty-four daily', () => {
  const w = new Wakes('me');
  assert.equal(w.perHour(), 4);
  assert.equal(w.budget.day, 24);
});

test('bounded wake retention keeps people and promises before routine events and reports loss', () => {
  const w = new Wakes('me');
  w.merge([{ rule: 'person', why: 'Ada spoke', count: 1, at: 1, priority: 'people' }, { rule: 'promise', why: 'dinner', count: 1, at: 2, priority: 'promises' }]);
  for (let n = 0; n < 60; n++) w.merge([{ rule: `routine-${n}`, why: 'event', count: 1, at: n + 3, priority: 'events' }]);
  assert.equal(w.queue.length, 50);
  assert.ok(w.queue.some(x => x.rule === 'person'));
  assert.ok(w.queue.some(x => x.rule === 'promise'));
  assert.equal(w.view(100).discarded, 12);
  assert.deepEqual(w.queue.slice(2, 5).map(x => x.rule), ['routine-0', 'routine-1', 'routine-2']);
});
