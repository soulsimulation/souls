import test from 'node:test';
import assert from 'node:assert/strict';
import {evidenceJson} from './evidence-json.mjs';
test('public evidence preserves large integer facts without rounding', () => {
  assert.deepEqual(JSON.parse(evidenceJson({tick: 9007199254740993n, samples: [2n]})), {tick: {$bigint: '9007199254740993'}, samples: [{$bigint: '2'}]});
});
