// K25 (#6076): the queue `next` reads (v2/docs/automation-contract.md section 2). Each item that needs a model turn
// (an owner's message, an act's end for an open one, an invitation, a name called) waits here, saved with the Soul's
// automation state, so nothing is lost between two runs of `next` or across a restart of the client's background
// process. An item is waiting, handed (written to a listener) or taken (a command of the turn showed it has it):
//
// - handed until taken: a handed item goes back to waiting after HAND_AGAIN_MS, and a listener that starts while
//   handed items exist is given them at once, with `again: true`;
// - taken is not handed again: a message an act serves is not printed again (its `act-end` is the next item); one
//   taken and neither served nor closed is handed once more after HAND_AGAIN_MS;
// - one message, one reader: `stream` claims a message from this queue before it prints it, so a harness that runs
//   `stream` and `next` both is handed it once;
// - not for ever: an item handed HANDS_MOST times and never taken is let go (a message is left to `automation`);
// - bounded: at most MOST items; the oldest words of others go first, the owner's messages never.
//
// Wakes are not here: the wake budget (../wake/wake.mjs) keeps its own handed and taken, and `next` asks it beside.

import { pickLines } from '../cli/fit.mjs';

export const HAND_AGAIN_MS = 600_000, HANDS_MOST = 3, MOST = 50;
/** The order a delivery is handed in: the owner first, then people, then events. */
const ORDER = ['mail', 'act-end', 'invite', 'called'];

export class NextQueue {
  /** `saved`: a former `snapshot()`, or nothing. */
  constructor(saved = null) {
    this.items = Array.isArray(saved?.items) ? saved.items.filter((i) => i && typeof i.id === 'string' && i.line) : [];
    this.n = Number.isSafeInteger(saved?.n) ? saved.n : 0;
  }
  snapshot() { return { items: this.items, n: this.n }; }

  /** Queues a line (a `stream` line: mail, act-end, invite, called). A message already here (any state) is not added
   *  again: the world gives open messages again at each sign-in. Returns whether it was added. */
  add(line, now = Date.now()) {
    if (!ORDER.includes(line?.kind)) return false;
    const id = line.kind === 'mail' ? line.id : `${line.kind}-${++this.n}`;
    if (this.items.some((i) => i.id === id)) return false;
    const { n: _n, replay: _r, ...rest } = line;
    this.items.push({ id, kind: line.kind, line: rest, state: 'waiting', at: now, hands: 0 });
    while (this.items.length > MOST) {
      const k = this.items.findIndex((i) => i.kind !== 'mail');
      if (k < 0) break;
      this.items.splice(k, 1);
    }
    return true;
  }

  /** Whether anything would be handed now (`start`: a new listener, which is given what was handed and not taken). */
  ready(now = Date.now(), opts = {}) { this.#expire(now); return this.items.some((i) => this.#due(i, now, opts)); }

  /**
   * Hands what is due, in delivery order, and marks it handed. Options: `start` (a new listener of reader `via`: what
   * was handed to the same reader and not taken is due again at once), `via` ('next' or 'stream': the two readers of
   * this queue, so a message one handed is not handed by the other until it is due again), `open(id)` (a message is
   * still open here; one the world has not given this process yet is kept back, not dropped) and `serving(id)` (an act
   * serves the message). Each line carries its `item` id and, when handed before, `again: true`.
   */
  hand(now = Date.now(), opts = {}) {
    this.#expire(now);
    const due = this.items.filter((i) => this.#due(i, now, opts));
    for (const i of due) this.#handed(i, now, opts.via);
    return due.sort((a, b) => ORDER.indexOf(a.kind) - ORDER.indexOf(b.kind))
      .map((i) => ({ ...i.line, item: i.id, ...(i.hands > 1 ? { again: true } : {}) }));
  }

  /** Whether reader `via` may print the owner's message `id` now (and it is marked handed if so): a message is
   *  printed once, by one reader, until it is due again. One the queue does not hold is printed while it is open (a
   *  closed one left the queue, and is never printed again). */
  claim(id, now = Date.now(), opts = {}) {
    this.#expire(now);
    const i = this.items.find((x) => x.id === id);
    if (!i) return opts.open ? opts.open(id) : true;
    if (!this.#due(i, now, opts)) return false;
    this.#handed(i, now, opts.via);
    return true;
  }

  #handed(i, now, via = 'next') { Object.assign(i, { state: 'handed', handedAt: now, via }); i.hands++; }

  /** Handed its last time and never taken, after ten minutes: words of others go; a message stays out of `next` (left
   *  to `automation`), not dropped, so a sign-in that gives it again does not queue it anew. */
  #expire(now) {
    for (const i of this.items) if (i.state === 'handed' && i.hands >= HANDS_MOST && now - i.handedAt >= HAND_AGAIN_MS) Object.assign(i, { state: 'taken', left: true });
    this.items = this.items.filter((i) => i.kind === 'mail' || i.state !== 'taken');
  }

  #due(i, now, { start = false, via = 'next', open = () => true, serving = () => false } = {}) {
    if ((i.kind === 'mail' && !open(i.id)) || i.hands >= HANDS_MOST) return false;
    if (i.state === 'waiting') return true;
    const ten = now - (i.state === 'handed' ? i.handedAt : i.takenAt ?? now) >= HAND_AGAIN_MS;
    if (i.state === 'handed') return ten || (start && (i.via ?? 'next') === via);
    // Taken, neither served nor closed: handed once more after ten minutes, at most HANDS_MOST times in all.
    return i.kind === 'mail' && !i.left && !serving(i.id) && ten;
  }

  /** K47 (#6181): items handed and left out of what the reader prints (its character budget) wait again, as if never
   *  handed: the next read hands them, in delivery order. Returns how many. */
  unhand(ids) {
    let k = 0;
    for (const i of this.items) if (ids.includes(i.id) && i.state === 'handed') { Object.assign(i, { state: 'waiting' }); delete i.handedAt; delete i.via; i.hands--; k++; }
    return k;
  }

  /** A command of the turn: everything handed is taken. Taken words of others go; a taken message stays until it
   *  closes (handed again only if no act serves it and it is still open ten minutes later). Returns how many. */
  take(now = Date.now()) {
    let k = 0;
    for (const i of this.items) if (i.state === 'handed') { Object.assign(i, { state: 'taken', takenAt: now }); k++; }
    this.items = this.items.filter((i) => i.kind === 'mail' || i.state !== 'taken');
    return k;
  }

  /** The message `id` closed: it leaves the queue, and so does an act's end for it (that needs a turn only while the
   *  message is open). */
  closed(id) {
    const before = this.items.length;
    this.items = this.items.filter((i) => i.id !== id && !(i.kind === 'act-end' && i.line.for === id));
    return before !== this.items.length;
  }

  /** Counts by state, for `status`. */
  view() {
    const c = { waiting: 0, handed: 0, taken: 0 };
    for (const i of this.items) c[i.state]++;
    return c;
  }
}

/**
 * K47 (#6181): one `next` read within a reader's character budget. `lines` were handed (queue items carry `item`,
 * wakes `wakeId`); those that do not fit go back, unhanded, to `queue` and `wakes`, so the next read hands them again
 * and none is lost or handed twice. Returns `{ lines, left }` (`left`: counts by kind, or null when nothing was cut).
 */
export function cutToFit(lines, chars, soul, { queue, wakes }) {
  const picked = pickLines(lines, chars, soul);
  if (!picked.cut.length) return { lines, left: null, wakesBack: 0 };
  queue.unhand(picked.cut.map((l) => l.item).filter(Boolean));
  const wakesBack = wakes?.unhand(picked.cut.map((l) => l.wakeId).filter(Boolean)) ?? 0;
  return { lines: picked.kept, left: picked.left, wakesBack };
}
