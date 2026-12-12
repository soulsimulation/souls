// #7924: Broadcast never holds a shot with nothing to see. A few times a second the shot on screen is measured on the
// drawn scene (WorldRenderedVisibility.depths and a line to its lead's head), whatever path filmed it (the planner, the
// group tracker, a ride, a town view). A frame has nothing to see when:
// - `near`: most of it is one surface close to the lens (a wall, a stair, a cabinet): half or more of the depth grid
//   meets a surface nearer than EMPTY.near m and well short of the look point, floors seen from above aside;
// - `hidden`: the shot is of Souls and its lead's head is out of the frame or behind something opaque;
// - `wall`: the shot is of no Soul and nearly all of it is wall-like surface within EMPTY.wall m (no sky, no ground,
//   no depth: a facade filling the frame).
// A shot whose frames have had nothing to see for EMPTY.hold s is left at once (WorldBroadcast: the director rejects
// the choice; the cut limiter does not hold it). Nothing here names a place or a kind: it reads depths and a line.
// `?empty=keep` measures without leaving (the before arm of a capture).

/** The depth grid (NDC across and up), 5 by 3 over the frame. */
export const EMPTY_GRID: readonly (readonly [number, number])[] = [-.6, 0, .6].flatMap(y => [-.8, -.4, 0, .4, .8].map(x => [x, y] as const));
export const EMPTY = {
  /** A surface nearer than this (m), and nearer than `short` of the distance to the look point, is in the lens's way. */
  near: 3, short: .75,
  /** The share of the grid that makes a frame mostly one near surface. */
  nearShare: .5,
  /** A view of no Soul that is wall-like within this (m) over this share of the grid is a blank wall. */
  wall: 20, wallShare: .85,
  /** A floor seen from above has a normal this far up: it never fills a frame on its own. */
  floor: .7,
  /** Seconds between measures, and how long a shot may have nothing to see before it is left. */
  every: .25, hold: 2,
};
export type EmptyWhy = 'near' | 'hidden' | 'wall';

/** Why a frame has nothing to see, or null. `depths`: flat `d, ny` per grid point (WorldRenderedVisibility.depths);
 *  `look`: the eye's distance to its look point; `lead`: null for a shot of no Soul, else whether its lead's head is
 *  in the frame and in clear sight. */
export function emptyWhy(depths: readonly number[], look: number, lead: boolean | null): EmptyWhy | null {
  const n = depths.length / 2;
  if (!n) return lead === false ? 'hidden' : null;
  const near = Math.min(EMPTY.near, EMPTY.short * look);
  let close = 0, wall = 0;
  for (let i = 0; i < depths.length; i += 2) {
    const d = depths[i], ny = depths[i + 1];
    if (d <= near && ny < EMPTY.floor) close++;
    if (d <= EMPTY.wall && Math.abs(ny) < EMPTY.floor) wall++;
  }
  if (close / n >= EMPTY.nearShare) return 'near';
  if (lead === false) return 'hidden';
  if (lead === null && wall / n >= EMPTY.wallShare) return 'wall';
  return null;
}

/** The time a shot has had nothing to see: `update` with each measure of the framing `key`; true once it has had
 *  nothing to see for EMPTY.hold s running (a frame with something to see, or another framing, starts it again). */
export class EmptyWatch {
  private key: string | null = null;
  private since: number | null = null;
  private at = -Infinity;
  /** Whether a measure is due at `now` (seconds). */
  due(now: number): boolean { return now - this.at >= EMPTY.every || now < this.at; }
  update(now: number, key: string, why: EmptyWhy | null): boolean {
    this.at = now;
    if (key !== this.key) { this.key = key; this.since = null; }
    if (!why) { this.since = null; return false; }
    this.since ??= now;
    return now - this.since >= EMPTY.hold;
  }
  reset(): void { this.key = null; this.since = null; this.at = -Infinity; }
}

/** #7924: whether the page keeps time: the p95 of its frame times over the last `window` s is at most `p95` s. The
 *  empty-shot check (and its gathering of the drawn meshes) runs only while it does, so a slow device never pays it. */
export const PACE = { window: 2, p95: .033, least: 10 };
export class FramePace {
  private readonly at: number[] = [];
  private readonly dt: number[] = [];
  private last: number | null = null;
  /** The p95 frame time over the window at the last frame (seconds; 0 before there are `least` frames). */
  p95 = 0;
  /** Each frame's clock (seconds); returns whether the page keeps time now. */
  frame(now: number): boolean {
    if (this.last !== null && now > this.last) { this.at.push(now); this.dt.push(now - this.last); }
    else if (this.last !== null && now < this.last) { this.at.length = this.dt.length = 0; }
    this.last = now;
    let k = 0; while (k < this.at.length && now - this.at[k] > PACE.window) k++;
    if (k) { this.at.splice(0, k); this.dt.splice(0, k); }
    if (this.dt.length < PACE.least) { this.p95 = 0; return true; }
    const s = [...this.dt].sort((a, b) => a - b);
    this.p95 = s[Math.min(s.length - 1, Math.floor(.95 * s.length))];
    return this.p95 <= PACE.p95;
  }
}
