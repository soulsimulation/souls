// #7924: Broadcast never holds a shot with nothing to see. A few times a second the shot on screen is measured on the
// drawn scene (WorldRenderedVisibility.depths and a line to its lead's head), whatever path filmed it (the planner, the
// group tracker, a ride, a town view). A frame has nothing to see when:
// - `near`: most of it is one surface close to the lens (a wall, a stair, a cabinet): half or more of the depth grid
//   meets a surface nearer than EMPTY.near m and well short of the look point, floors seen from above aside;
// - `hidden`: the shot is of Souls and its lead's head is out of the frame or behind something opaque;
// - `wall`: the shot is of no Soul and nearly all of it is wall-like surface within EMPTY.wall m (no sky, no ground,
//   no depth: a facade filling the frame);
// - `none` (#7964): no Soul is in view: none spans EMPTY.least of the frame's height inside it and in clear sight (a
//   high wide over empty ground, a view of a place nobody is in);
// - `cover` (#7980, #7991): the shot is of Souls and EMPTY.cover or more of the frame's area is solid between the lens
//   and its lead, in the nearer part of the way and facing the lens (an open door, a post, a cabinet beside the Soul):
//   the planner is asked for another place for the same subject (BroadcastStage.screened), and the shot is left if it
//   is still covered EMPTY.screen s on. The area is read on COVER_GRID, cast only when the depth grid already meets
//   such a solid (most frames meet none and pay nothing more).
// #7964: `hidden` reads the lead's whole body, not its head alone: a grid of points (bodyPoints) of which at least
// EMPTY.clear are in clear sight, so a nearer solid that covers the body with the head beside it (a speaker on its
// stand) hides it too.
// A shot whose frames have had nothing to see for EMPTY.hold s is left at once (WorldBroadcast: the director rejects
// the choice; the cut limiter does not hold it); one with no Soul in view is an establishing beat, left after
// EMPTY.establish s, and the director's next shots go to Souls (WorldDirector.restViews). Nothing here names a place or
// a kind: it reads depths, lines and where the Souls are.
// #7991: a shot of Souls left for a reason about the camera's place gives that place up for its subject for EMPTY.rest s
// (BroadcastStage.screen): chosen again, the subject is filmed from elsewhere, or another is.
// `?empty=keep` measures without leaving (the before arm of a capture).

/** The depth grid (NDC across and up), 9 by 7 over the frame (#7980: fine enough to tell a sixth of it). */
export const EMPTY_GRID: readonly (readonly [number, number])[] = [-.86, -.57, -.29, 0, .29, .57, .86].flatMap(y => [-.89, -.67, -.44, -.22, 0, .22, .44, .67, .89].map(x => [x, y] as const));
/** #7991: the cover sample: the frame cut in 16 by 9 equal cells, the centres of its middle 12 columns. Each point stands
 *  for a sixteenth of the width and a ninth of the height, so the points covered tell the share of the frame's area
 *  covered (coverShare with COVER_AREA). The depth grid's columns are a ninth of the width apart, too coarse to tell a
 *  leaf a fifth of the width from one a ninth (a point on its edge meets the frame beside it). The outer eighth on each
 *  side is left out: there a near wall is framing (a jamb, the wall a room is seen along), not something between the
 *  lens and a subject set in the picture; in the showcase such a wall read as cover and the shot was left. */
export const COVER_GRID: readonly (readonly [number, number])[] = Array.from({ length: 9 }, (_, j) => -1 + (j + .5) * 2 / 9).flatMap(y => Array.from({ length: 12 }, (_, i) => -.75 + (i + .5) / 8).map(x => [x, y] as const));
/** The share of the frame's area COVER_GRID samples. */
export const COVER_AREA = .75;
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
  /** #7964: a Soul is in view when it spans this share of the frame's height (a body a viewer can make out); a frame with
   *  none in view is an establishing beat of at most `establish` s. */
  least: .04, establish: 4,
  /** #7964: the share of a Soul's body points (bodyPoints) in clear sight for it to be seen, and how many Souls in the
   *  frame are looked for (the largest first). */
  clear: .6, look: 4,
  /** #7980: a solid in the nearer `short` of the way to the subject, facing the lens (the cosine of its face to the line
   *  of sight at least `facing`: a side wall met edge on is none), over `cover` of the frame's area, stands between the
   *  lens and the subject. #7991: 0.12, not a sixth: an open leaf beside the Soul a fifth of the frame wide and two thirds
   *  high (0.145 of the area) fills that side of the picture on film, and it measured just under a sixth. */
  cover: .12, facing: .6,
  /** #7980: how long a covered shot may stay covered (the planner's time to take another place) before it is left. */
  screen: 3,
  /** #7991: a shot of Souls left for a reason about the camera's place (`cover`, `near`, `hidden`, `wall`; not `none`,
   *  which is about the subject) is not filmed from that place again for this long (s): the planner takes another, or
   *  the director another subject (BroadcastStage.screen). */
  rest: 60,
};
export type EmptyWhy = 'near' | 'hidden' | 'wall' | 'none' | 'cover';

/** #7964: points over a body standing at `p`, `height` tall, as the lens at `eye` sees it: head, chest and hips, each at
 *  its middle and a shoulder's width to either side across the line of sight. */
export function bodyPoints(p: readonly number[], height: number, eye: readonly number[]): [number, number, number][] {
  const dx = p[0] - eye[0], dz = p[2] - eye[2], d = Math.hypot(dx, dz) || 1, sx = -dz / d * .2, sz = dx / d * .2;
  const out: [number, number, number][] = [];
  for (const k of [.92, .7, .5]) for (const s of [-1, 0, 1]) out.push([p[0] + s * sx, p[1] + height * k, p[2] + s * sz]);
  return out;
}

/** #7980: the share of the frame a solid between the lens and a subject `subject` m off covers near the lens, facing it
 *  (`depths` as emptyWhy's, over a sample of `area` of the frame: on COVER_GRID, COVER_AREA). */
export function coverShare(depths: readonly number[], subject: number, area = 1): number {
  const n = depths.length / 3, before = EMPTY.short * subject;
  let cover = 0;
  for (let i = 0; i < depths.length; i += 3) if (depths[i] <= before && Math.abs(depths[i + 1]) < EMPTY.floor && depths[i + 2] >= EMPTY.facing) cover++;
  return n ? cover / n * area : 0;
}
/** Why a frame has nothing to see, or null. `depths`: flat `d, ny, facing` per grid point
 *  (WorldRenderedVisibility.depths); `look`: the eye's distance to its look point; `lead`: null for a shot of no Soul,
 *  else whether its lead's head is in the frame and its body in clear sight; `souls` (#7964): whether any Soul is in
 *  view (null: not measured); `subject` (#7980): the eye's distance to the subject (the look point when none); `cover`
 *  (#7991): the share of the frame's area covered (coverShare on COVER_GRID; by default read on the depth grid). */
export function emptyWhy(depths: readonly number[], look: number, lead: boolean | null, souls: boolean | null = null, subject = look, cover?: number): EmptyWhy | null {
  const n = depths.length / 3;
  if (!n) return lead === false ? 'hidden' : souls === false ? 'none' : null;
  const near = Math.min(EMPTY.near, EMPTY.short * look);
  let close = 0, wall = 0;
  for (let i = 0; i < depths.length; i += 3) {
    const d = depths[i], ny = depths[i + 1];
    if (d <= near && ny < EMPTY.floor) close++;
    if (d <= EMPTY.wall && Math.abs(ny) < EMPTY.floor) wall++;
  }
  if (close / n >= EMPTY.nearShare) return 'near';
  if (lead === false) return 'hidden';
  if (lead === null && wall / n >= EMPTY.wallShare) return 'wall';
  if (lead !== null && (cover ?? coverShare(depths, subject)) >= EMPTY.cover) return 'cover';
  return souls === false ? 'none' : null;
}

/** The time a shot has had nothing to see: `update` with each measure of the framing `key`; true once it has had
 *  nothing to see for EMPTY.hold s running, or (#7964) no Soul in view for EMPTY.establish s (a frame with something to
 *  see, or another framing, starts it again). */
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
    return now - this.since >= (why === 'none' ? EMPTY.establish : why === 'cover' ? EMPTY.screen : EMPTY.hold);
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
