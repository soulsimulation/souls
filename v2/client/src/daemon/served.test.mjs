// #5670: an owner's message whose act this Soul's own newer act replaced is not closed as failed.

import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { REPLACED, servedClose } from './served.mjs';

test('#5670: a served act replaced by the same Soul\'s later act closes its message done, replaced; any other refusal or failure still closes it failed', () => {
  // Walk 7 served the message; walk 8 (the same Soul's, `gait=run`) took its claim: 7 ends claim-taken.
  assert.deepEqual(servedClose(2, 'claim-taken', 7, 8), { state: 'done', outcome: REPLACED });
  assert.deepEqual(servedClose(4, 'claim-taken', 7, 8), { state: 'done', outcome: REPLACED }, 'resolved so, too');
  assert.deepEqual(servedClose(2, 'left', 7, 9), { state: 'done', outcome: REPLACED }, 'a form\'s run the next act took the place of');
  // No newer act of its own: a claim taken otherwise is a failure, as before.
  assert.deepEqual(servedClose(2, 'claim-taken', 7, 7), { state: 'failed', outcome: 'claim-taken' });
  // Refused or failed for any other reason: failed, as before, even with a newer act sent.
  assert.deepEqual(servedClose(2, 'seat.taken', 7, 8), { state: 'failed', outcome: 'seat.taken' });
  assert.deepEqual(servedClose(4, 'goal-unreachable', 7, 8), { state: 'failed', outcome: 'goal-unreachable' });
  assert.deepEqual(servedClose(5, '-', 7, 8), { state: 'failed', outcome: 'unread' });
  // Done as before.
  assert.deepEqual(servedClose(1, '-', 7, 8), { state: 'done', outcome: 'receipt' });
  assert.deepEqual(servedClose(4, 'completed', 7, 7), { state: 'done', outcome: 'completed' });
});
