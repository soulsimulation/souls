// How an owner's message an act served (`act ... --for <id>`) closes once that act ends (R13, #5670).

import { achievedOf } from '../stats/trace.mjs';

/** The outcome a message closes with when the act serving it was replaced by this Soul's own newer act. */
export const REPLACED = 'replaced-by-a-newer-act';

/**
 * The close of the message act `sequence` served, from the act's end: its answer `kind` (1 receipt, 2 refused,
 * 4 resolved, 5 unread) and `reason` (`-` for none). `newest` is the newest sequence this client sent. An act that
 * ended `claim-taken` (or a form's run `left`) once a newer act of this Soul was sent was replaced by it, as the
 * driver counts it (`tools/driver`): the owner's request goes on in that act, so it closes `done`, saying it was
 * replaced, never `failed` (the mailbox closes a message only `done` or `failed`). Any other end closes as before.
 */
export function servedClose(kind, reason, sequence, newest) {
  if ((kind === 2 || kind === 4) && (reason === 'claim-taken' || reason === 'left') && newest > sequence) return { state: 'done', outcome: REPLACED };
  return { state: achievedOf(kind, reason) ? 'done' : 'failed', outcome: reason !== '-' ? reason : ['', 'receipt', 'refused', '', 'resolved', 'unread'][kind] || 'answered' };
}
