// #8398: a page that opens before a fresh world's first stream flush waits for the pointer instead of failing.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { FIRST_POINTER_MAX_MS, FIRST_POINTER_MS, firstPointer } from './first-pointer.ts';

test('a missing pointer is asked again, 250 ms doubling to 5 s, until it is there', async () => {
  const pointer = new Uint8Array([1, 2, 3]);
  const waits: number[] = [];
  let reads = 0;
  const got = await firstPointer(
    async () => {
      reads += 1;
      if (reads === 3) throw new Error('the network failed');
      return reads < 10 ? null : pointer;
    },
    async (ms) => void waits.push(ms),
  );
  assert.equal(got, pointer);
  assert.equal(reads, 10);
  assert.equal(waits[0], FIRST_POINTER_MS);
  assert.deepEqual(waits, [250, 500, 1000, 2000, 4000, 5000, 5000, 5000, 5000]);
  assert.ok(waits.every((ms) => ms <= FIRST_POINTER_MAX_MS));
});

test('a pointer already there is read once, with no wait', async () => {
  const waits: number[] = [];
  const got = await firstPointer(async () => new Uint8Array([7]), async (ms) => void waits.push(ms));
  assert.deepEqual([...got], [7]);
  assert.deepEqual(waits, []);
});
