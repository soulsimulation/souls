// #6357: the history reader keeps answers, never failures (history-keep.ts).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { dayKeeper, once } from './history-keep.ts';

test('once: a load that fails is not kept, so the next call loads again and that answer is kept', async () => {
  let calls = 0;
  const get = once(async () => { if (++calls === 1) throw new Error('503'); return 'header'; });
  await assert.rejects(get(), /503/);
  assert.equal(await get(), 'header', 'the second call reads again');
  assert.equal(await get(), 'header');
  assert.equal(calls, 2, 'kept once it succeeded');
});

test('once: callers while a load is under way share it; a load that throws at once is a rejection, not a throw', async () => {
  let calls = 0;
  const get = once(async (x: number) => { calls++; return x; });
  const [a, b] = await Promise.all([get(1), get(2)]);
  assert.deepEqual([a, b, calls], [1, 1, 1], 'the call that starts the load gives its arguments');
  let n = 0;
  const bad = once((): Promise<number> => { if (++n === 1) throw new Error('no'); return Promise.resolve(n); });
  await assert.rejects(bad(), /no/);
  assert.equal(await bad(), 2);
});

test('dayKeeper: a past day\'s index that fails once is asked again, then kept', async () => {
  let calls = 0;
  const day = dayKeeper(async (d: number) => { if (++calls === 1) throw new Error('503'); return [[d]]; }, () => 0);
  await assert.rejects(day(3, 10), /503/);
  assert.deepEqual(await day(3, 10), [[3]], 'asked again after the failure');
  assert.deepEqual(await day(3, 10), [[3]]);
  assert.equal(calls, 2, 'kept once it resolved');
});

test('dayKeeper: a past day that has no index (404, a true "none") is asked once', async () => {
  let calls = 0;
  const day = dayKeeper(async () => { calls++; return null; }, () => 0);
  assert.equal(await day(3, 10), null);
  assert.equal(await day(3, 10), null);
  assert.equal(calls, 1);
});

test('dayKeeper: today\'s index is kept five seconds, then read again', async () => {
  let calls = 0, clock = 0;
  const day = dayKeeper(async () => ++calls, () => clock);
  assert.equal(await day(10, 10), 1);
  clock = 4999;
  assert.equal(await day(10, 10), 1, 'within five seconds: kept');
  clock = 5000;
  assert.equal(await day(10, 10), 2, 'after: read again');
});
