// #8089: when the page's stream worker asks for the next part by its number, without waiting for the pointer to name it.
// An edge keeps the pointer for a second, so a page that waits for it learns of parts two or three at a time, every
// 1.25 s (#8085), and it holds 0.6 s of motion. A part is asked for when it is due: the end of its half second on the
// pointer's anchor, plus a lag this page learns. The pointer goes on being read for what only it says, and everything
// here falls back to it. Only timing is here: worker.ts asks, plays and keeps the one lock.
//
// What a cache never keeps, the origin answers: an ask that is too early reaches it, from every viewer. So asks are
// rarely early (the lag settles where about one part in thirty is), and a part that is late gets at most five, spread.
import { LAGS_KEPT, PollDue, type DuePointer } from './poll-due.ts';

/** The lag starts this much over the least lag a pointer read has shown, ms. */
export const START_MS = 40;
/** A part not there at its first ask adds this to the lag, up to OVER_MS over the least. */
export const EARLY_MS = 20, OVER_MS = 200;
/** This many parts in a row there at their first ask take GOOD_MS off it. */
export const GOOD = 8, GOOD_MS = 5;
/** Until the first part that is not there, each that is takes this off: the least lag a second-old pointer shows can be
 *  most of a second too long, and GOOD_MS every four seconds would take minutes to find that. */
export const FIND_MS = 20;
/** The waits before a part that was not there is asked for again, ms, each varied by a fifth so viewers do not ask in
 *  step. After them the page stops asking ahead until the pointer names a new part. */
export const WAITS = [60, 120, 240, 480] as const;
/** A world is moving while its newest part ended less than this many periods ago, this page's least lag taken off. */
export const MOVING = 3;
/** This many asks answered "not there" with no part there at its first ask between them, more than one late part can
 *  have: the world's pace or this machine's clock has moved, and the lag is learned again from the pointer. */
export const SHIFTED = 8;
/** #8096: at what may be the end of a generation the origin's own pointer is asked for, in place of a part that may never be
 *  written: this share of a part's length before that part would be due, anywhere between the two. The world names the new
 *  generation just after the old one's last part, and the viewers of a world, who all meet it at once, are spread by it. */
export const LOOK_FROM = 0.9, LOOK_TO = 0.5;
/** After this many asks in a row for a part that is not there, the origin's pointer is asked for in place of the next one:
 *  the generation may have ended where the page did not expect it. */
export const UNSURE = 2;

/** `ms` a fifth less to a fifth more. */
export const varied = (ms: number, random: () => number = Math.random): number => ms * (0.8 + 0.4 * random());

export type AskPointer = DuePointer & { quietUntil: number | null };

export class PartAsk {
  /** Counted on the page, never sent: asks made, those answered "not there", and times the safety net switched asks off. */
  asked = 0;
  early = 0;
  fallbacks = 0;
  /** #8096: reads of the origin's pointer, and generations whose first part was played over LATE_MS after it was due. */
  looks = 0;
  lateTurns = 0;
  /** The last part asked for came: the pointer is then needed only for what it alone says. */
  going = false;
  private lag: number | null = null;
  private lags: number[] = [];
  private finding = true;
  private good = 0;
  /** Asks answered "not there" since a part was last there at its first ask. */
  private earlyRow = 0;
  /** Asks answered "not there" for the part now asked for, and when it is asked for again (wall ms). */
  private tries = 0;
  private again = 0;
  /** No ask until the pointer names a new part. */
  private stopped = false;
  /** #8096: the part in whose place the origin's pointer is asked for, when, and how often it was; and the last part that was settled so. */
  private look: { n: number; at: number; tries: number } | null = null;
  private settled = -1;
  private off = false;
  private readonly random: () => number;
  private readonly find: number;
  constructor(random: () => number = Math.random, find = FIND_MS) { this.random = random; this.find = find; }

  /** The lag it asks with, ms. */
  lagNow(): number { return this.lag ?? 0; }

  private least(): number { return Math.min(...this.lags); }
  /** How long ago `p`'s newest part ended, ms, by the anchor less this page's own lag: a machine whose clock is wrong by
   *  seconds sees the world move too. */
  private ended(p: DuePointer, now: number): number { return now - PollDue.wallOf(p, p.newestTo!) - this.least(); }

  /** A pointer read at `now` named a part the page did not have, `p` naming it. */
  named(p: DuePointer, now: number): void {
    if (p.newestTo === null) return;
    // newly named, yet past what counts as moving: the world or this machine's clock is not where it was
    if (this.lags.length && this.ended(p, now) >= MOVING * p.period / 1000) this.learnAgain();
    const was = this.least();
    this.lags.push(now - PollDue.wallOf(p, p.newestTo));
    if (this.lags.length > LAGS_KEPT) this.lags.shift();
    const start = this.least() + START_MS;
    if (this.lag === null || (this.least() < was && start < this.lag)) { this.lag = start; this.finding = true; this.good = 0; }
    this.tries = 0;
    this.stopped = false;
  }

  /** The page is in a new generation, whose parts are numbered from 0: the lag holds, the part asked for does not. */
  crossed(): void { this.tries = 0; this.stopped = false; this.look = null; this.settled = -1; }

  /** #8096: when to ask for the origin's pointer (wall ms) in place of part `n`, the one after `p`'s newest, due at `due`;
   *  null: ask for the part. `count`: how many parts the generation before this one had, which the pointer says. This one
   *  most likely ends there too. */
  lookAt(p: AskPointer, n: number, count: number | undefined, due: number): number | null {
    if (this.settled === n) return null;
    if (this.look?.n === n) return this.look.at;
    if (n === count && !this.tries) this.look = { n, at: due - p.period / 1000 * (LOOK_TO + (LOOK_FROM - LOOK_TO) * this.random()), tries: 0 };
    // at a random moment in the wait before the ask it stands for
    else if (this.tries === UNSURE) this.look = { n, at: due - WAITS[UNSURE - 1]! * 0.8 * this.random(), tries: 0 };
    return this.look?.n === n ? this.look.at : null;
  }

  /** The origin's pointer, asked for at `sent`, names the generation still. If it names every part before `n`, this is not
   *  the generation's end and `n` is asked for as any other; else the pointer has not been written since the last part, and
   *  is asked for again. */
  looked(n: number, newest: number, sent: number, now: number): void {
    const has = newest >= n - 1;
    if (!has && this.look && this.look.tries < WAITS.length) { this.look.at = now + varied(WAITS[this.look.tries++]!, this.random); return; }
    this.look = null;
    this.settled = n;
    if (!has) this.stop();
    // it stood for one of the five asks: the part is asked for at once if it is named, else after the next wait
    else if (this.tries) { const wait = varied(WAITS[this.tries++]!, this.random); this.again = newest >= n ? now : Math.max(now, sent + wait); }
  }

  /** When to ask for the part after `p`'s newest (wall ms, in the past when it is overdue); null: not by its number now. */
  at(p: AskPointer, now: number): number | null {
    if (this.off || this.stopped || this.lag === null || p.newestTo === null || !(p.period > 0)) return null;
    // still: nothing happened in the whole of the next half second, so no part is coming for it, and the first after it
    // comes by the pointer. Quiet for less is no stillness: with few Souls the world says so many times a second, whenever
    // the half second it is in has nothing in it yet (worldd view_out PUBLIC_QUIET_EVERY_US), and an edge keeps that
    if (p.quietUntil !== null && p.quietUntil >= p.newestTo + p.period) { this.tries = 0; return null; }
    if (this.tries) return this.again;
    const period = p.period / 1000;
    if (this.ended(p, now) >= MOVING * period) return null;
    const due = PollDue.wallOf(p, p.newestTo + p.period) + this.lag;
    return due - now > 2 * period ? null : due;   // further off than that: the anchor or this machine's clock has moved
  }

  /** The part asked for was there. */
  got(): void {
    if (!this.tries && this.lag !== null) {
      this.earlyRow = 0;
      if (this.finding) this.lag -= this.find;
      if (++this.good >= GOOD) { this.good = 0; this.lag -= GOOD_MS; }
    }
    this.tries = 0;
    this.going = true;
  }

  /** The part asked for was not there, at `now`. */
  missed(now: number): void {
    this.early++;
    if (!this.tries) {
      this.finding = false;
      this.good = 0;
      if (this.lag !== null) this.lag = Math.min(this.lag + EARLY_MS, Math.max(this.lag, this.least() + OVER_MS));
    }
    if (++this.earlyRow >= SHIFTED) { this.learnAgain(); return; }
    if (this.tries < WAITS.length) { this.again = now + varied(WAITS[this.tries++]!, this.random); return; }
    this.stop();
  }

  /** No more asks until the pointer names a new part. */
  stop(): void { this.stopped = true; this.going = false; this.tries = 0; this.look = null; }

  private learnAgain(): void { this.stop(); this.lag = null; this.lags = []; this.earlyRow = 0; }

  /** A part that was not there is still not there though the pointer names it: a cache keeps that answer. No more asks. */
  fallback(): void { if (!this.off) this.fallbacks++; this.off = true; this.going = false; }
}
