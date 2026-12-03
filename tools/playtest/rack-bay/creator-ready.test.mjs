import test from 'node:test';
import assert from 'node:assert/strict';
import {groundOf} from './rack-bay.mjs';
test('creator setup waits for its first copy before locating ground', async () => {
  let calls = 0;
  assert.equal(await groundOf(async () => ++calls === 1 ? {ok: true, nodes: []} : {ok: true, nodes: [{id: 'ground', kind: 'souls:ground'}]}), 'ground');
  assert.equal(calls, 2);
});
