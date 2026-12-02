// #5670: an owner's message whose act this Soul's own newer move replaced is not closed as failed.

import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { REPLACED, noteReplaced, servedClose } from './served.mjs';

test('#5670: a served act replaced by the same Soul\'s later move closes its message done, replaced; any other refusal or failure still closes it failed', () => {
  // Walk 7 served m1; walk 8 (the agent's, `gait=run`) took its claim: 7 ends claim-taken.
  const serving = new Map([[7, 'm1']]), replacedBy = new Map();
  noteReplaced(serving, replacedBy, 8, 'eden:walk');
  assert.equal(replacedBy.get(7), 8);
  assert.deepEqual(servedClose(2, 'claim-taken', replacedBy.get(7)), { state: 'done', outcome: REPLACED });
  assert.deepEqual(servedClose(4, 'claim-taken', 8), { state: 'done', outcome: REPLACED }, 'resolved so, too');
  assert.deepEqual(servedClose(2, 'left', 9), { state: 'done', outcome: REPLACED }, 'a form\'s run the next move took the place of');
  // Refused or failed for any other reason: failed, as before, even after a replacing move.
  assert.deepEqual(servedClose(2, 'seat.taken', 8), { state: 'failed', outcome: 'seat.taken' });
  assert.deepEqual(servedClose(4, 'goal-unreachable', 8), { state: 'failed', outcome: 'goal-unreachable' });
  assert.deepEqual(servedClose(5, '-', undefined), { state: 'failed', outcome: 'unread' });
  // Done as before.
  assert.deepEqual(servedClose(1, '-', undefined), { state: 'done', outcome: 'receipt' });
  assert.deepEqual(servedClose(4, 'completed', undefined), { state: 'done', outcome: 'completed' });
});

test('#5670: a newer act that is not a move replaces nothing: a claim taken from another cause still closes failed', () => {
  // Walk 7 served m1; the agent then waved (8) and spoke a word act (9): neither is a move of the body.
  const serving = new Map([[7, 'm1']]), replacedBy = new Map();
  for (const [s, verb] of [[8, 'eden:wave'], [9, 'life:say'], [10, 'life:look']]) noteReplaced(serving, replacedBy, s, verb);
  assert.equal(replacedBy.has(7), false);
  // A crew's form (or a reflex) then took the walk's claim: the owner's request did not go on, so failed.
  assert.deepEqual(servedClose(2, 'claim-taken', replacedBy.get(7)), { state: 'failed', outcome: 'claim-taken' });
  // The engine's own verbs are not the agent's moves.
  noteReplaced(serving, replacedBy, 11, 'souls:walk');
  assert.equal(replacedBy.has(7), false);
});
