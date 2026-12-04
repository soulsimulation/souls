// How an owner's message an act served (`act ... --for <id>`) closes once that act ends (R13, #5670).

import { achievedOf } from '../stats/trace.mjs';
import { moveForm } from './moves.mjs';

/**
 * The outcome a message closes with when the act serving it was replaced by this Soul's own newer move serving
 * another message (#5920): the owner's request was not carried out, and the page says why.
 */
export const REPLACED = 'replaced-by-a-newer-request';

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
 * #5920: what `act ... --for <id>` says about its message: the act's end closes it, and words for the owner go while it
 * is open (`ack <id> "<words>"`); after the close, one reply within 10 minutes still shows (#5924), and more are
 * refused `mail-closed`. Nothing without `for`.
 */
export function closesOf(id) {
  if (id === undefined) return {};
  return { closes: { for: id, when: 'this act ends', say: `words for your owner go while it is open: ack ${id} "<words>"; after it closes, one reply within 10 minutes still shows, and more are refused (mail-closed)` } };
}

/**
 * The close of the message an act served, from the act's end: its answer `kind` (1 receipt, 2 refused, 4 resolved,
 * 5 unread) and `reason` (`-` for none). The mailbox closes a message only `done` or `failed`.
 */
export function servedClose(kind, reason) {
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

/**
 * What the end of an act serving message `id` does to it (#5920). Ended `claim-taken` or `left` with a `replacer`
 * (the agent's own newer move, `noteReplaced`), the owner's request goes on in that move: `{hand: replacer}`, so the
 * message closes with the replacer's own final outcome; nothing, when the replacer serves this same message already;
 * closed `failed`, `replaced-by-a-newer-request`, when it serves another; with its end, when that came first
 * (`ended`, `{kind, reason}`). Any other end, and a claim taken with no replacer (a crew's form, a reflex): closed
 * with that end (`servedClose`). `serves` is the message the replacer serves, if any.
 */
export function servedEnd(id, kind, reason, replacer, { serves, ended } = {}) {
  if (!((kind === 2 || kind === 4) && (reason === 'claim-taken' || reason === 'left') && replacer !== undefined)) return { close: servedClose(kind, reason) };
  if (serves === id) return {};
  if (serves !== undefined) return { close: { state: 'failed', outcome: REPLACED } };
  if (ended) return { close: servedClose(ended.kind, ended.reason) };
  return { hand: replacer };
}
