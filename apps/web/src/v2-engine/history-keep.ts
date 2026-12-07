// #6357: what the history reader keeps between seeks. A read that failed is not kept: the viewer's next seek asks again
// (that is the retry; nothing retries behind it). A read that truly found nothing (a 404) is an answer and may be kept.
// Used by the history worker (the header, the engine library, the day indexes) and the page's reader (the first moment).

/** The kept promise of `load`, forgotten when it rejects, so the next call loads again. The call that starts a load
 *  gives its arguments; while one is kept, later calls' arguments are not read. */
export function once<A extends unknown[], T>(load: (...a: A) => Promise<T>): (...a: A) => Promise<T> {
  let kept: Promise<T> | null = null;
  return (...a) => {
    if (kept) return kept;
    const p = (kept = (async () => load(...a))());
    p.catch(() => { if (kept === p) kept = null; });
    return p;
  };
}

/** A world day's index, kept: today's (the day of the world's now, still being written) only `fresh` ms, as now; a past
 *  day's for good once it resolved, to an index or to a true "none". A rejection is forgotten, so the next ask reads it
 *  again. `now` is the wall clock in ms. */
export function dayKeeper<A extends unknown[], T>(load: (day: number, ...a: A) => Promise<T>, now: () => number, fresh = 5000):
  (day: number, today: number, ...a: A) => Promise<T> {
  const days = new Map<number, { p: Promise<T>; at: number }>();
  return (day, today, ...a) => {
    const kept = days.get(day);
    if (kept && (day < today || now() - kept.at < fresh)) return kept.p;
    const entry = { p: (async () => load(day, ...a))(), at: now() };
    days.set(day, entry);
    entry.p.catch(() => { if (days.get(day) === entry) days.delete(day); });
    return entry.p;
  };
}
