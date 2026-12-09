// day-soak.mjs's counts, from made-up events: stalls, losses, stream ends and the replay, restarts, growth, wakes.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { count, duration, rng, table } from './day-soak.mjs';

const M = 60_000;
const events = [
  { at: 0, ev: 'run' },
  { at: 0, ev: 'stream-start', run: 1 },
  { at: 0, ev: 'sample', daemon: { pid: 10, rssKb: 100 }, world: { worldd: 1000 }, disk: { homeKb: 5, worldKb: 50 } },
  // answered in 3 s
  { at: 1 * M, ev: 'owner', id: 'a', kind: 'look' }, { at: 1 * M + 500, ev: 'seen', run: 1, id: 'a' },
  { at: 1 * M + 3000, ev: 'answer', id: 'a', ok: true }, { at: 1 * M + 3100, ev: 'closed', id: 'a', state: 'done' },
  // a walk under way at 4 s, closed at its end after two minutes: answered, not a stall
  { at: 2 * M, ev: 'owner', id: 'b', kind: 'walk' }, { at: 2 * M + 400, ev: 'seen', run: 1, id: 'b' },
  { at: 2 * M + 4000, ev: 'answer', id: 'b', act: true, ok: true, phase: 'running' }, { at: 4 * M, ev: 'closed', id: 'b', state: 'done' },
  // the stream ends; a message sent while none runs is printed by the next one's replay, late: a stall
  { at: 5 * M, ev: 'stream-end', run: 1, code: 1, why: 'exit 1' },
  { at: 5 * M + 1000, ev: 'owner', id: 'c', kind: 'wave' },
  { at: 7 * M, ev: 'stream-start', run: 2 },
  { at: 7 * M + 100, ev: 'seen', run: 2, id: 'c' }, { at: 7 * M + 100, ev: 'seen', run: 2, id: 'c' },
  { at: 7 * M + 2000, ev: 'answer', id: 'c', act: true, ok: false, code: 'refused', cmd: 'wave' }, { at: 7 * M + 2100, ev: 'closed', id: 'c', state: 'failed' },
  // never printed
  { at: 8 * M, ev: 'owner', id: 'd', kind: 'find' },
  { at: 9 * M, ev: 'cmd', words: ['look'], ms: 120_000, code: null, hung: true },
  { at: 60 * M, ev: 'sample', daemon: { pid: 11, rssKb: 300 }, world: { worldd: 1600 }, disk: { homeKb: 15, worldKb: 80 } },
  ...[1, 2, 3, 4].map((k) => ({ at: (10 + k) * M, ev: 'line', kind: 'wake' })),
  { at: 15 * M, ev: 'line', kind: 'plan', raw: '{"kind":"plan","wakeId":"wake-3"}' }, { at: 16 * M, ev: 'line', kind: 'plan', raw: '{"kind":"plan"}' },
  { at: 17 * M, ev: 'line', kind: 'plan', raw: '{"kind":"plan","wakeId":"wake-3","replay":true}' },
  // sent just before the end: not judged
  { at: 60 * M + 10_000, ev: 'owner', id: 'e', kind: 'look' },
];

test('the counts: stalls, losses, the replay, restarts, growth and wakes', () => {
  const c = count(events, 60 * M + 30_000);
  assert.equal(c.messages, 5);
  assert.equal(c.seen, 3);
  assert.equal(c.stalls, 2); // c (2 min late) and d (never)
  assert.deepEqual(c.stalled.map((s) => s.id), ['c', 'd']);
  assert.equal(c.lost, 1);
  assert.equal(c.seenTwiceInOneStream, 1);
  assert.deepEqual(c.replay, { sentWhileDown: 1, seenAfter: 1, lost: 0 });
  assert.deepEqual(c.streams, { started: 2, ended: 1, why: { 'exit 1': 1 } });
  assert.equal(c.hangs, 1);
  assert.equal(c.daemon.restarts, 1);
  assert.deepEqual(c.memory.daemonKb, { first: 100, last: 300, max: 300, perHour: 200 });
  assert.equal(c.memory.worlddKb.perHour, 600);
  assert.deepEqual(c.acts, { asked: 2, accepted: 1, refused: ['wave: refused'] });
  assert.equal(c.wakes.n, 5);
  assert.equal(c.wakes.overHour, 1);
  assert.equal(c.wakes.printedAgain, 1);
  assert.match(table(c), /\| stalls \(no answer in 60 s\) \| 2: /);
});

test('durations and the seeded owner', () => {
  assert.equal(duration('90s'), 90_000);
  assert.equal(duration('5m'), 300_000);
  assert.equal(duration('1.5h'), 5_400_000);
  assert.throws(() => duration('5 minutes'));
  const a = rng(7), b = rng(7);
  assert.deepEqual([a(), a(), a()], [b(), b(), b()]);
});
