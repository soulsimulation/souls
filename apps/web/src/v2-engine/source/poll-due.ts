// #6893, #7644: when the page's stream worker reads the pointer. The stream names a part every half second, a steady
// lag after that half second ends, and a fixed 250 ms poll finds each one up to 250 ms later: when the lag sits near a
// poll, one part comes on the poll after and the next on the poll before, 750 ms apart, and the page counts it late
// (bridge.ts LATE_PART_MS) though the world wrote both on time. So, once the page has played all the pointer names, the
// next read waits for the next part to be due: the end of its half second on the pointer's own anchor, plus the least
// lag this page has seen from a part's end to its arrival (the page's clock against the world's, so a skew between them
// is in the lag); then every RETRY_MS while it is late. The fixed POLL_MS poll stays as the fallback: it reads whenever
// no such read is pending (none come yet, one long overdue as in a still world, a part named but not yet played). A busy
// stream is read about once a part, against twice for the fixed poll.

/** The fixed cadence, used with no part due. */
export const POLL_MS = 250;
/** While a due part has not come: a part found on a retry is at most this much past its time, so two parts stay within
 *  LATE_PART_MS (600 ms) of each other (100 ms put them at 601 to 619 ms, measured). */
export const RETRY_MS = 50;
/** How long after a part was due the reads keep RETRY_MS. */
export const OVERDUE_MS = 300;
/** How many of the newest lags the least is taken from: a change of anchor or of the world's pace is followed. */
export const LAGS_KEPT = 16;

/** The pointer's fields read here (`readPointer`'s, as the worker keeps them). */
export type DuePointer = { newestTo: number | null; period: number; anchorWorld: number; anchorWallMs: number };

export class PollDue {
  private lags: number[] = [];

  /** The wall time (ms, the world's anchor) at which world time `us` falls. */
  static wallOf(p: DuePointer, us: number): number {
    return p.anchorWallMs + (us - p.anchorWorld) / 1000;
  }

  /** A read at `now` found a newer part than before, the pointer `p` naming it. */
  arrived(p: DuePointer, now: number): void {
    if (p.newestTo === null) return;
    this.lags.push(now - PollDue.wallOf(p, p.newestTo));
    if (this.lags.length > LAGS_KEPT) this.lags.shift();
  }

  /** When the next part is due (wall ms), the pointer last read being `p`; null when this page cannot tell (no pointer
   *  or lag yet, or one further off than a period from `now`: an anchor moved). */
  dueAt(p: DuePointer | null, now: number): number | null {
    if (!p || p.newestTo === null || !this.lags.length || !(p.period > 0)) return null;
    const due = PollDue.wallOf(p, p.newestTo + p.period) + Math.min(...this.lags);
    return due - now > p.period / 1000 + RETRY_MS ? null : due;
  }

  /** Ms from `now` to the read for the next part: at its due time, then every RETRY_MS while it is late; null with
   *  none due that the page can tell (see [`PollDue.dueAt`]), or one OVERDUE_MS late, when the fixed poll reads.
   *  `caught`: the page has played all `p` names (else a named part is still to be read, at the fixed poll). */
  dueIn(p: DuePointer | null, now: number, caught = true): number | null {
    const due = caught ? this.dueAt(p, now) : null;
    if (due === null || now >= due + OVERDUE_MS) return null;
    return now < due ? Math.ceil(due - now) : RETRY_MS;
  }
}
