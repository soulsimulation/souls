// How an owner's message an act served (`act ... --for <id>`) closes once that act ends (R13, #5670).

import { achievedOf } from '../stats/trace.mjs';
import { moveForm } from './moves.mjs';

/** The outcome a message closes with when the act serving it was replaced by this Soul's own newer act. */
export const REPLACED = 'replaced-by-a-newer-act';

/**
 * An agent's act just sent (`sequence`, its first verb `verb`, from the `act` command) replaces each older act still
 * serving a message when it is a move of the same body (a walk, sit, lie or rise: the world gives it the body and ends
 * the older one `claim-taken`, or a form's run `left`). Recorded in `replacedBy` (older sequence → newer). A word, a
 * look, a gesture, a reflex or a scheduled act replaces nothing here.
 */
export function noteReplaced(serving, replacedBy, sequence, verb) {
  if (!moveForm(verb)) return;
  for (const s of serving.keys()) if (s < sequence) replacedBy.set(s, sequence);
}

/**
 * The close of the message an act served, from the act's end: its answer `kind` (1 receipt, 2 refused, 4 resolved,
 * 5 unread) and `reason` (`-` for none). `replacer` is the agent's own newer move that replaced it (`noteReplaced`),
 * if any. Ended `claim-taken` or `left` with a replacer, the owner's request goes on in that move, so it closes
 * `done`, saying it was replaced, never `failed` (the mailbox closes a message only `done` or `failed`). Any other end,
 * and a claim taken with no replacer (a crew's form, a reflex), closes as before.
 */
export function servedClose(kind, reason, replacer) {
  if ((kind === 2 || kind === 4) && (reason === 'claim-taken' || reason === 'left') && replacer !== undefined) return { state: 'done', outcome: REPLACED };
  return { state: achievedOf(kind, reason) ? 'done' : 'failed', outcome: reason !== '-' ? reason : ['', 'receipt', 'refused', '', 'resolved', 'unread'][kind] || 'answered' };
}

/** #5924: how long after its close a message takes one reply (the gateway's `CLOSED_REPLY_US`). */
export const REPLY_AFTER_CLOSE_MS = 10 * 60_000;
/** The closes kept for a reply after them, newest. */
const ENDS_KEPT = 200;

/** #5924: a message this daemon closed: its close, when, and whether it carried a reply already. */
export function keepEnd(ends, id, state, outcome, replied, now) {
  ends.delete(id);
  ends.set(id, { state, outcome, at: now, replied });
  if (ends.size > ENDS_KEPT) ends.delete(ends.keys().next().value);
}

/**
 * #5924: the agent's reply to message `id` after its close: the close frame again, the same state and outcome, now
 * with the reply, which the gateway passes to the owner's page once. Null when this daemon did not close it, the
 * close carried a reply or one was sent already, or the close is 10 minutes old.
 */
export function replyAfterClose(ends, id, reply, now) {
  const c = ends.get(id);
  if (!c || c.replied || now - c.at >= REPLY_AFTER_CLOSE_MS) return null;
  c.replied = true;
  return JSON.stringify({ close: { id, state: c.state, outcome: c.outcome, reply } });
}
