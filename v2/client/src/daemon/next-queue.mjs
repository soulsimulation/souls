// K25 (#6076): the queue `next` reads (v2/docs/automation-contract.md section 2). Each item that needs a model turn
// (an owner's message, an act's end for an open one, an invitation, a name called) waits here, saved with the Soul's
// automation state, so nothing is lost between two runs of `next` or across a restart of the client's background
// process. An item is waiting, handed (written to a listener) or taken (a command of the turn showed it has it):
//
// - handed until taken: a handed item goes back to waiting after HAND_AGAIN_MS, and a listener that starts while
//   handed items exist is given them at once, with `again: true`;
// - taken is never handed again: a message an act serves is not printed again (its `act-end` is the next item);
// - not for ever: an item handed HANDS_MOST times and never taken is let go (a message is left to `automation`);
// - bounded: at most MOST items; the oldest words of others go first, the owner's messages never.
//
// Wakes are not here: the wake budget (../wake/wake.mjs) keeps its own handed and taken, and `next` asks it beside.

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
  ready(now = Date.now(), { start = false, open = () => true } = {}) { return this.#due(now, start, open).length > 0; }

  /**
   * Hands what is due, in delivery order, and marks it handed. `open(id)` says whether a message is still open here
   * (one the world has not given this process yet is kept back, not dropped). Each line carries its `item` id and,
   * when handed before, `again: true`.
   */
  hand(now = Date.now(), { start = false, open = () => true } = {}) {
    const due = this.#due(now, start, open);
    for (const i of due) { i.state = 'handed'; i.handedAt = now; i.hands++; }
    // An item handed its last time and never taken is let go after this hand (a message stays out of `next`).
    return due.sort((a, b) => ORDER.indexOf(a.kind) - ORDER.indexOf(b.kind))
      .map((i) => ({ ...i.line, item: i.id, ...(i.hands > 1 ? { again: true } : {}) }));
  }

  #due(now, start, open) {
    this.items = this.items.filter((i) => !(i.state === 'handed' && i.hands >= HANDS_MOST && now - i.handedAt >= HAND_AGAIN_MS));
    return this.items.filter((i) => (i.kind !== 'mail' || open(i.id)) && (i.state === 'waiting'
      || (i.state === 'handed' && i.hands < HANDS_MOST && (start || now - i.handedAt >= HAND_AGAIN_MS))));
  }

  /** A command of the turn: everything handed is taken. Taken words of others go; a taken message stays (so it is
   *  never handed again) until it closes. Returns how many were taken. */
  take() {
    let k = 0;
    for (const i of this.items) if (i.state === 'handed') { i.state = 'taken'; k++; }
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
