// K25 (#6076): the queue `next` reads: nothing lost between runs or across a restart, nothing handed again once taken.
import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { HAND_AGAIN_MS, MOST, NextQueue } from './next-queue.mjs';

const mail = (id) => ({ kind: 'mail', id, text: `hello ${id}`, at: '2026-12-05T10:00:00Z', serving: false });
const called = (words) => ({ kind: 'called', from: 'Otto', words, whisper: false, untrusted: true, n: 7 });
const invite = { kind: 'invite', what: 'offered', word: 'carry', offer: 'o1', untrusted: true };

test('an invitation and a name called between two runs are handed to the next, in delivery order', () => {
  const q = new NextQueue();
  q.add(called('Wren, come here'), 0);
  q.add(invite, 0);
  q.add(mail('m1'), 0);
  const got = q.hand(1);
  assert.deepEqual(got.map((l) => l.kind), ['mail', 'invite', 'called']);
  assert.ok(got.every((l) => typeof l.item === 'string' && !l.again && l.n === undefined));
});

test('taken is never handed again: a message an act serves, a hundred runs later', () => {
  const q = new NextQueue();
  q.add(mail('m1'), 0);
  assert.equal(q.hand(1).length, 1);
  q.take(2); // the turn's act --for m1, which serves it
  const serving = () => true;
  for (let k = 0; k < 100; k++) assert.deepEqual(q.hand(3 + k, { start: true, serving }), []);
  q.add(mail('m1'), 5); // given again at a sign-in: still the same, taken message
  assert.deepEqual(q.hand(HAND_AGAIN_MS * 2, { start: true, serving }), []);
  assert.equal(q.closed('m1'), true);
  assert.deepEqual(q.view(), { waiting: 0, handed: 0, taken: 0 });
});

test('handed until taken: a new listener is given it at once, again; else after ten minutes; at most three hands', () => {
  const q = new NextQueue();
  q.add(called('Wren?'), 0);
  assert.equal(q.hand(0).length, 1);
  assert.deepEqual(q.hand(1000), []); // the same listener's next read: not due yet
  const again = q.hand(2000, { start: true }); // the harness restarted
  assert.equal(again.length, 1); assert.equal(again[0].again, true);
  assert.equal(q.hand(2000 + HAND_AGAIN_MS).length, 1); // third hand, after ten minutes
  assert.deepEqual(q.hand(2000 + 2 * HAND_AGAIN_MS, { start: true }), []); // let go
  assert.equal(q.items.length, 0);
});

test('a message the world has not given this process yet is kept back, not dropped', () => {
  const q = new NextQueue();
  q.add(mail('m1'), 0);
  assert.deepEqual(q.hand(1, { open: () => false }), []);
  assert.equal(q.hand(2, { open: () => true }).length, 1);
});

test('the queue outlives the process: a snapshot restores waiting and handed items and the numbering', () => {
  const q = new NextQueue();
  q.add(invite, 0); q.add(called('Wren'), 0);
  q.hand(1);
  q.add(called('Wren again'), 2);
  const r = new NextQueue(JSON.parse(JSON.stringify(q.snapshot())));
  const got = r.hand(3, { start: true });
  assert.equal(got.length, 3);
  assert.deepEqual(got.map((l) => Boolean(l.again)), [true, true, false]);
  r.add(called('Wren, third'), 4);
  assert.equal(new Set(r.items.map((i) => i.id)).size, r.items.length);
});

test('bounded: words of others go first, the owner\'s messages never', () => {
  const q = new NextQueue();
  q.add(mail('m1'), 0);
  for (let k = 0; k < MOST + 10; k++) q.add(called(`Wren ${k}`), k);
  assert.equal(q.items.length, MOST);
  assert.ok(q.items.some((i) => i.id === 'm1'));
  assert.equal(q.hand(100).at(-1).words, `Wren ${MOST + 9}`);
});

test('a message taken and neither served nor closed is handed again after ten minutes, three times in all', () => {
  const q = new NextQueue();
  q.add(mail('m1'), 0);
  assert.equal(q.hand(0).length, 1);
  q.take(1); // a `look`: the turn has it, and nothing serves it
  assert.deepEqual(q.hand(HAND_AGAIN_MS, { start: true }), []);
  const again = q.hand(HAND_AGAIN_MS + 1);
  assert.equal(again.length, 1); assert.equal(again[0].again, true);
  q.take(HAND_AGAIN_MS + 2);
  assert.equal(q.hand(2 * HAND_AGAIN_MS + 2).length, 1); // the third hand
  q.take(2 * HAND_AGAIN_MS + 3);
  assert.deepEqual(q.hand(10 * HAND_AGAIN_MS, { start: true }), []); // never a fourth
  q.add(mail('m1'), 10 * HAND_AGAIN_MS); // nor when the world gives it again
  assert.deepEqual(q.hand(11 * HAND_AGAIN_MS, { start: true }), []);
});

test('stream and next read one queue: a message is printed by one of them, once, until it is due again', () => {
  const q = new NextQueue();
  q.add(mail('m1'), 0); q.add(mail('m2'), 0);
  assert.equal(q.claim('m1', 1, { via: 'stream' }), true); // the stream printed m1
  assert.deepEqual(q.hand(2, { start: true }).map((l) => l.id), ['m2']); // next: only m2
  assert.equal(q.claim('m2', 3, { via: 'stream', start: true }), false); // a new stream: m2 is next's
  assert.equal(q.claim('m1', 3, { via: 'stream', start: true }), true); // and m1 again, its own, not taken
  q.take(4);
  assert.equal(q.claim('m1', 5, { via: 'stream', start: true }), false);
  assert.deepEqual(q.hand(6, { start: true }), []);
  assert.equal(q.claim('unknown', 7, { via: 'stream' }), true);
  // `next` handed m2 and its turn closed it: a stream that reads the old event later does not print it.
  q.closed('m2');
  assert.equal(q.claim('m2', 8, { via: 'stream', open: () => false }), false);
});

test('kinds that never need a turn are not queued', () => {
  const q = new NextQueue();
  for (const kind of ['heard', 'daemon', 'member', 'calendar', 'wake', 'error']) assert.equal(q.add({ kind }), false);
  assert.equal(q.items.length, 0);
});
