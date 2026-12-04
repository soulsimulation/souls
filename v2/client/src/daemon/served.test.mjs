// #5670, #5920: an owner's message whose act this Soul's own newer move replaced follows that move: it closes with
// the move's own end, or as replaced when the move serves another message; never `done` for a request not carried out.

import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { REPLACED, closesOf, noteReplaced, servedClose, servedEnd } from './served.mjs';

test('#5920: a served act replaced by the same Soul\'s later move hands its message to that move', () => {
  // Walk 7 served m1 ("walk back inside, get some shade"); walk 8 (the agent's "run", no --for) took its claim.
  const serving = new Map([[7, 'm1']]), replacedBy = new Map();
  noteReplaced(serving, replacedBy, 8, 'eden:walk');
  assert.equal(replacedBy.get(7), 8);
  assert.deepEqual(servedEnd('m1', 2, 'claim-taken', 8), { hand: 8 }, 'refused claim-taken: the request goes on in 8');
  assert.deepEqual(servedEnd('m1', 4, 'claim-taken', 8), { hand: 8 }, 'resolved so, too');
  assert.deepEqual(servedEnd('m1', 2, 'left', 9), { hand: 9 }, 'a form\'s run the next move took the place of');
  // The message then closes with the replacer's own final outcome: 8 stopped ("stop") is not done.
  assert.deepEqual(servedClose(2, 'act.stopped'), { state: 'failed', outcome: 'act.stopped' });
  assert.deepEqual(servedClose(1, '-'), { state: 'done', outcome: 'receipt' }, 'and an arrival is done');
  // The replacer's end came first: the message closes with it at once.
  assert.deepEqual(servedEnd('m1', 2, 'claim-taken', 8, { ended: { kind: 2, reason: 'act.stopped' } }), { close: { state: 'failed', outcome: 'act.stopped' } });
});

test('#5920: a replacer serving another message closes the first as replaced; one serving the same message leaves it to it', () => {
  // Walk 8 was sent `--for m2`, a newer request: m1 was not carried out, and the page says why.
  assert.deepEqual(servedEnd('m1', 2, 'claim-taken', 8, { serves: 'm2' }), { close: { state: 'failed', outcome: REPLACED } });
  assert.equal(REPLACED, 'replaced-by-a-newer-request');
  // Walk 8 was sent `--for m1` itself: 7's end closes nothing, 8 serves m1 on.
  assert.deepEqual(servedEnd('m1', 2, 'claim-taken', 8, { serves: 'm1' }), {});
});

test('#5670: any other end, or a claim taken with no move of the agent\'s, closes with that end as before', () => {
  assert.deepEqual(servedEnd('m1', 2, 'seat.taken', 8), { close: { state: 'failed', outcome: 'seat.taken' } });
  assert.deepEqual(servedEnd('m1', 4, 'goal-unreachable', 8), { close: { state: 'failed', outcome: 'goal-unreachable' } });
  assert.deepEqual(servedEnd('m1', 5, '-', undefined), { close: { state: 'failed', outcome: 'unread' } });
  assert.deepEqual(servedEnd('m1', 1, '-', undefined), { close: { state: 'done', outcome: 'receipt' } });
  assert.deepEqual(servedEnd('m1', 4, 'completed', undefined), { close: { state: 'done', outcome: 'completed' } });
  // A crew's form (or a reflex) took the walk's claim: the owner's request did not go on, so failed.
  assert.deepEqual(servedEnd('m1', 2, 'claim-taken', undefined), { close: { state: 'failed', outcome: 'claim-taken' } });
});

test('#5670: a newer act that is not a move replaces nothing', () => {
  // Walk 7 served m1; the agent then waved (8) and spoke a word act (9): neither is a move of the body.
  const serving = new Map([[7, 'm1']]), replacedBy = new Map();
  for (const [s, verb] of [[8, 'eden:wave'], [9, 'life:say'], [10, 'life:look']]) noteReplaced(serving, replacedBy, s, verb);
  assert.equal(replacedBy.has(7), false);
  // The engine's own verbs are not the agent's moves.
  noteReplaced(serving, replacedBy, 11, 'souls:walk');
  assert.equal(replacedBy.has(7), false);
});

test('#5920: act --for says its end closes the message, and how to add words before it', () => {
  assert.deepEqual(closesOf(undefined), {});
  const c = closesOf('m9').closes;
  assert.deepEqual([c.for, c.when], ['m9', 'this act ends']);
  assert.match(c.say, /ack m9 "<words>"/);
  assert.match(c.say, /mail-closed/);
});
