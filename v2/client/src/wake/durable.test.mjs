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
