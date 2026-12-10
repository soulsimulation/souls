// A body on a line of holds (#7373, #7453): where its hands and feet go, from the world's published contacts alone.
// Pure TS (no three.js). The world names, for each limb, the hold it takes and when (a climb's move record, field 11,
// `replica::moves::HoldLine`); the take carries that record in world metres (apps/web/src/v2-engine/take-holds.ts
// `HoldLineTake`). At each contact's time the limb is on the hold the world names; between two of its contacts it swings
// from one hold to the next over the last SWING seconds before the second (never later). No rung is guessed: a limb
// with no hold is a foot under the body (the floor or the place it stands on) or a free hand.
//
// Listed stand-ins (AGENTS.md "Drawing follows the world's contacts"): a hold is a point, so the two feet are drawn
// FOOT_LAT and the two hands HAND_LAT to either side of it across the climber's facing; the swing's arc (LIFT) between
// two holds; a crouch (at most CROUCH) when a hand's hold is low. None moves a limb off the hold the world names along
// the line, nor in height, nor the body from where the world has it.
import type { FramePose, Limb, V3 } from './frame-gait.ts';

/** The record a take carries (take-holds.ts `HoldLineTake`): world µs, world metres. `contacts` `[at, limb, hold]`,
 *  `hold` an index of `line` or null (let go); `from` the record's start, `to` its last contact; `keep` whether a hand
 *  still holds after `to` (a body standing at the top). */
export type HoldLineTake = { from: number; to: number; keep: boolean; line: V3[]; contacts: [number, string, number | null][] };

/** Seconds a limb swings from one hold to the next, at most (the gap between its contacts, at least). */
const SWING = { foot: 0.45, hand: 0.35 };
/** Seconds the layer blends in before the record starts and out after its last contact. */
export const RAMP = 0.3;
/** Across the facing (m): each foot and hand from the hold's point (a stand-in for the rung's width). */
const FOOT_LAT = 0.1, HAND_LAT = 0.14;
/** How low (m above the feet) a standing body's palm reaches without crouching, and how far it crouches at most. */
const REACH_LOW = 0.8, CROUCH = 0.6;
/** Height (m) of a swing's arc between two holds. */
const LIFT = 0.05;

const smooth = (x: number) => { const q = Math.max(0, Math.min(1, x)); return q * q * (3 - 2 * q); };

/** The body family's limb: which part and side (`souls:hand-left` → hand, left), or null for any other resource. */
export function limbOf(name: string): { part: 'hand' | 'foot'; side: 0 | 1 } | null {
  const part = /(^|[:-])hand/.test(name) ? 'hand' : /(^|[:-])(leg|foot)/.test(name) ? 'foot' : null;
  const side = name.endsWith('-left') ? 0 : name.endsWith('-right') ? 1 : null;
  return part && side !== null ? { part, side } : null;
}

/** Whether the layer draws the body at world µs `at`, and how much (0 … 1). */
export function holdWeight(r: HoldLineTake, at: number): number {
  const s = at / 1e6, from = r.from / 1e6, to = r.to / 1e6;
  if (s < from - RAMP) return 0;
  const inW = smooth((s - (from - RAMP)) / RAMP);
  return r.keep || s <= to ? inW : Math.min(inW, 1 - smooth((s - to) / RAMP));
}

/** Where one limb is at world µs `at`: on its hold (planted), swinging to its next one, or null (no hold). */
export function limbAt(r: HoldLineTake, limb: string, at: number, part: 'hand' | 'foot'): { p: V3; planted: boolean } | null {
  const mine = r.contacts.filter((c) => c[1] === limb);
  let k = -1;
  while (k + 1 < mine.length && mine[k + 1][0] <= at) k++;
  const point = (c: [number, string, number | null] | undefined) => (c && c[2] !== null ? r.line[c[2]] ?? null : null);
  const here = point(mine[k]), next = mine[k + 1], there = point(next);
  if (here && next && there) {
    const gap = (next[0] - (mine[k]?.[0] ?? -Infinity)) / 1e6, sw = Math.min(SWING[part], gap * 0.8);
    const f = sw > 0 ? 1 - (next[0] - at) / 1e6 / sw : 0;
    if (f > 0) {
      const e = smooth(f), arc = LIFT * Math.sin(Math.PI * Math.min(1, f));
      return { p: [here[0] + (there[0] - here[0]) * e, here[1] + (there[1] - here[1]) * e + arc, here[2] + (there[2] - here[2]) * e], planted: false };
    }
  }
  return here ? { p: here, planted: true } : null;
}

/** The facing (engine yaw, atan2(dz, dx)) of a body on this line: from its foot toward its place, or null when the line
 *  rises straight up (the body keeps the world's heading). */
export function holdFacing(r: HoldLineTake): number | null {
  const a = r.line[0], b = r.line[r.line.length - 1];
  if (!a || !b) return null;
  const dx = b[0] - a[0], dz = b[2] - a[2];
  return Math.hypot(dx, dz) < 0.15 ? null : Math.atan2(dz, dx);
}

/** The pose of a body at `p` (world m, its feet's point), heading `yaw`, on line `r` at world µs `at`; null when the
 *  layer does not draw it then. */
export function holdLinePose(r: HoldLineTake, at: number, p: V3, yaw: number): FramePose | null {
  const weight = holdWeight(r, at);
  if (weight <= 0) return null;
  const facing = holdFacing(r), f = facing ?? yaw, right: [number, number] = [-Math.sin(f), Math.cos(f)];
  const across = (q: V3, lat: number): V3 => [q[0] + right[0] * lat, q[1], q[2] + right[1] * lat];
  const feet: [Limb, Limb] = [{ p: across(p, -FOOT_LAT), planted: true }, { p: across(p, FOOT_LAT), planted: true }];
  const hands: [V3 | null, V3 | null] = [null, null];
  for (const name of new Set(r.contacts.map((c) => c[1]))) {
    const l = limbOf(name);
    if (!l) continue;
    const q = limbAt(r, name, at, l.part);
    const lat = (l.side === 0 ? -1 : 1) * (l.part === 'foot' ? FOOT_LAT : HAND_LAT);
    if (l.part === 'foot') { if (q) feet[l.side] = { p: across(q.p, lat), planted: q.planted }; }
    else if (q) hands[l.side] = across(q.p, lat);
  }
  // a hand on a hold below a standing body's reach (a line's top holds once the feet are near them) is reached by
  // crouching: the pelvis lowers, the feet stay on their holds
  const base = p[1], low = Math.min(...hands.map((q) => q?.[1] ?? Infinity));
  const crouch = Number.isFinite(low) ? Math.max(0, Math.min(CROUCH, base + REACH_LOW - low)) : 0;
  return { kind: 'ladder', facing, feet, hands, u: 0, exit: 0, weight, ...(crouch > 0 ? { crouch } : {}) };
}
