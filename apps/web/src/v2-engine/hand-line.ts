// #8850: the dated changes of one thing that goes into or out of a hand, in order, so the picture shows each at its own
// tick. The stream's records reach the page 0.6 s or more before the picture does, a burst of them all at once: kept as one
// pending change (#8364), a set-down that the next take followed at once was lost, and the thing was in neither place.
// What is drawn is a function of the picture's time, so a picture that goes back shows the thing where it was then.
import { TICK_US } from './tick.ts';

/** The changes of a part in which some thing changes hands more than once, or changes and then leaves the world (`removed`),
 *  in order; null for every other part, whose records (one a thing, as at its end) say it all. */
export function quickTransfers<T extends { at: number; node: string; pose?: unknown }>(changes: readonly T[] | undefined, removed: readonly string[] = []): T[] | null {
  const posed = (changes ?? []).filter((c) => c.pose), seen = new Set<string>();
  return posed.some((c) => seen.size === seen.add(c.node).size || removed.includes(c.node)) ? posed.sort((a, b) => a.at - b.at) : null;
}

/** Puts `x` into a list in order of time, after those of the same time. */
export const inTime = <T extends { at: number }>(list: T[], x: T): void => { let i = list.length; while (i > 0 && list[i - 1].at > x.at) i--; list.splice(i, 0, x); };

/** How long a change is kept once the picture is past it, µs: as long as a chunk the page can still draw (bridge.ts). */
export const KEPT_US = 12_000_000;
/** The most changes kept of one thing. Past it the oldest goes: a picture that has not reached it yet shows the thing where
 *  that change put it from then on, and everything after it as it was. Where the thing ends up never depends on it. */
export const MOST_CHANGES = 64;

/** One change: from `at` (µs) the thing is no longer as `was` (the state before it). */
export type Change<S> = { at: number; was: S };

/** One thing's changes; `S` is a state of it. Its state after the last one is its newest, which the owner of the line has. */
export class HandLine<S> {
  readonly changes: Change<S>[] = [];
  /** Changes dropped from the front, so a change keeps its number. */
  private dropped = 0;
  /** How many changes the picture was past when its state was last handed on. */
  private told = 0;

  add(at: number, was: S): void {
    this.changes.push({ at: Math.max(at, this.changes.at(-1)?.at ?? -Infinity), was });
    if (this.changes.length > MOST_CHANGES) this.drop();
  }
  private drop(): void { this.changes.shift(); this.dropped++; }

  /** The state before the first change the picture at `t` has not reached; null once it is past them all. A change counts
   *  from its tick, as the bodies' takes have it, read to a millionth of a tick as they are (replay.ts sampleTake). */
  stateAt(t: number): S | null { return this.changes[this.passed(t)]?.was ?? null; }
  private passed(t: number): number {
    const tick = Math.round((t / TICK_US) * 1e6) / 1e6, i = this.changes.findIndex((c) => Math.ceil(c.at / TICK_US) > tick);
    return i < 0 ? this.changes.length : i;
  }

  /** Whether the picture at `t` shows another state than was last handed on; from then on it counts as handed on. */
  turned(t: number): boolean { const n = this.dropped + this.passed(t), is = n !== this.told; this.told = n; return is; }

  /** Lets go of what the picture at `t` is KEPT_US past; true once nothing is left. */
  forget(t: number): boolean { while (this.changes.length && this.changes[0].at < t - KEPT_US) this.drop(); return !this.changes.length; }
}
