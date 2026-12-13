// A climb along a line of holds (#7373, #7453), as the take carries it: the world's record of the line and of when each
// limb takes a hold or lets go (a move record's field 11, source/move-record.ts), its line moved into the world frame,
// so the page draws each hand and foot on the hold the world names (mars/viewer/app/engine-view/hold-line-pose.ts). Pure.

import type { HoldLineRec } from './source/source.ts';
import type { HoldLineTake } from '../../../../mars/viewer/app/engine-view/hold-line-pose.ts';
import { RAMP } from '../../../../mars/viewer/app/engine-view/hold-line-pose.ts';

/** One climb of a body: its record's start (world µs), its line in world mm (foot to top, then the place or the point at
 *  the foot), and its contacts. */
export type HoldClimb = { start: number; line: [number, number, number][]; contacts: HoldLineRec['contacts'] };

/** A node's world transform: µm, unit quaternion [w, x, y, z]. */
type Mat = { p: readonly number[]; q: readonly number[] };

/** Vector `v` turned by unit quaternion `q` ([w, x, y, z]). */
function turn(q: readonly number[], v: readonly number[]): number[] {
  const [w, x, y, z] = q, [a, b, c] = v;
  const tx = 2 * (y * c - z * b), ty = 2 * (z * a - x * c), tz = 2 * (x * b - y * a);
  return [a + w * tx + (y * tz - z * ty), b + w * ty + (z * tx - x * tz), c + w * tz + (x * ty - y * tx)];
}

/** A move record's line of holds in the world frame (mm), or null when the copy cannot place its node. */
export function holdClimbFrom(start: number, h: HoldLineRec, world: (id: string) => Mat | null): HoldClimb | null {
  const w = world(h.on);
  if (!w) return null;
  const line = h.line.map((p) => { const v = turn(w.q, p); return [(w.p[0] + v[0]) / 1000, (w.p[1] + v[1]) / 1000, (w.p[2] + v[2]) / 1000] as [number, number, number]; });
  return { start, line, contacts: h.contacts };
}

/** Adds a climb, or (the same move's record again: at contact, cut, or ended) replaces it with the newer. */
export function recordHoldClimb(climbs: HoldClimb[], c: HoldClimb): void {
  const i = climbs.findIndex((x) => x.start === c.start);
  if (i >= 0) climbs[i] = c; else { climbs.push(c); climbs.sort((a, b) => a.start - b.start); }
}

/** When its first and its last contact are, world µs: the body is on the line between them. */
const firstAt = (c: HoldClimb) => c.contacts.reduce((m, x) => Math.min(m, x.at), Infinity);
const lastAt = (c: HoldClimb) => c.contacts.reduce((m, x) => Math.max(m, x.at), c.start);

/** Whether a hand of the body still holds a hold after the climb's last contact (it stands at the top, holding on). */
function keeps(c: HoldClimb): boolean {
  const now = new Map<string, number | undefined>();
  for (const x of [...c.contacts].sort((a, b) => a.at - b.at)) now.set(x.limb, x.hold);
  return [...now].some(([limb, hold]) => hold !== undefined && /(^|[:-])hand/.test(limb));
}

/** The climb the page draws at world µs t, as the take carries it (metres), or null: from RAMP before its first contact
 *  to RAMP after its last, or, while a hand still holds at the top, until the body's next climb. */
export function holdLineAt(climbs: readonly HoldClimb[] | undefined, t: number): HoldLineTake | null {
  if (!climbs?.length) return null;
  const ramp = RAMP * 1e6;
  let i = -1;
  while (i + 1 < climbs.length && Math.min(climbs[i + 1].start, firstAt(climbs[i + 1])) - ramp <= t) i++;
  const c = climbs[i];
  if (!c) return null;
  const from = firstAt(c), to = lastAt(c), keep = keeps(c);
  if (!Number.isFinite(from) || !keep && t > to + ramp) return null;
  return { from, to, keep, line: c.line.map((p) => [p[0] / 1000, p[1] / 1000, p[2] / 1000]),
    contacts: c.contacts.map((x) => [x.at, x.limb, x.hold ?? null]) };
}

/** Whether the body is on the line's holds at world µs t (between its climb's first and last contact): the drawing
 *  climbs. `up`: whether it climbs toward the place (the legs' last
 *  hold is the line's last point). */
export function climbingAt(climbs: readonly HoldClimb[] | undefined, t: number): { up: boolean } | null {
  if (!climbs?.length) return null;
  let c: HoldClimb | undefined;
  for (const x of climbs) if (x.start <= t) c = x;
  if (!c || t < firstAt(c) || t > lastAt(c)) return null;
  const legs = c.contacts.filter((x) => /(^|[:-])(leg|foot)/.test(x.limb));
  return { up: legs.at(-1)?.hold === c.line.length - 1 };
}

/** Whether the body is on a line it climbed at world µs t (#8013): on its holds ([`climbingAt`]), or up it after its
 *  last contact with a hand still holding (a body standing at the top holding on). What the page calls what it does
 *  there is the climb's word, never the posture of the place the line leads to. */
export function onLineAt(climbs: readonly HoldClimb[] | undefined, t: number): { up: boolean } | null {
  const now = climbingAt(climbs, t);
  if (now) return now;
  const held = holdLineAt(climbs, t);
  return held?.keep && t > held.to ? { up: true } : null;
}
