// #6812: where the world moves a thing's seats round a ring (a ride's seats on their own courses, N14), the page draws
// the thing's turning part at the angle the world's seats give, not by its own clock. The live bridge (bridge.ts
// `seatTurn`) answers, for a drawn thing, the turn of its seats at a world time; the live view (LiveWorld) hands it to
// the thing's object each frame (WorldEntityLayer.seatTurn), and its spin (gen-mesh/motion.ts `animate`) uses it.
// Read from the seats' declared points and their courses only: no kind is named here.

export type Axis = 'x' | 'y' | 'z';
/** A turn about one of the thing's own axes, radians, right-handed about the positive axis (three.js rotation). */
export type SeatTurn = { axis: Axis; angle: number };
type V3 = readonly [number, number, number];

const sub = (a: V3, b: V3): [number, number, number] => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const cross = (a: V3, b: V3): [number, number, number] => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const dot = (a: V3, b: V3) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const AXES: Axis[] = ['x', 'y', 'z'];

/** The turn that takes a ring of seats from their declared points (`rests`, the thing's frame) to where their courses
 *  have them now (`now`, the same order and frame): about the ring's centre, about the axis its plane is square to.
 *  Null when the seats make no ring (fewer than three, or all in a line), the ring is not square to one of the thing's
 *  axes, or a seat has left the ring's plane. */
export function ringTurn(rests: readonly V3[], now: readonly V3[]): SeatTurn | null {
  if (rests.length < 3 || now.length !== rests.length) return null;
  const hub = [0, 1, 2].map((i) => rests.reduce((s, p) => s + p[i], 0) / rests.length) as unknown as V3;
  let normal: [number, number, number] = [0, 0, 0];
  for (let i = 0; i < rests.length; i++) {
    const c = cross(sub(rests[i], hub), sub(rests[(i + 1) % rests.length], hub));
    // every pair turns the same way round a ring: summed, the normal of its plane
    normal = [normal[0] + c[0], normal[1] + c[1], normal[2] + c[2]];
  }
  const size = Math.hypot(...normal);
  if (!(size > 0)) return null;
  const k = normal.map((v) => Math.abs(v) / size), i = k.indexOf(Math.max(...k));
  if (k[i] < 0.99) return null;
  const axis: V3 = [i === 0 ? 1 : 0, i === 1 ? 1 : 0, i === 2 ? 1 : 0];
  // the mean of each seat's turn (sines and cosines summed, so a ring passing half a turn does not average to nothing)
  let s = 0, c = 0;
  for (let j = 0; j < rests.length; j++) {
    const a = sub(rests[j], hub), b = sub(now[j], hub);
    if (Math.abs(dot(b, axis) - dot(a, axis)) > 0.05 * Math.max(Math.hypot(...a), 1)) return null;
    const ap: V3 = [a[0] * (1 - axis[0]), a[1] * (1 - axis[1]), a[2] * (1 - axis[2])], bp: V3 = [b[0] * (1 - axis[0]), b[1] * (1 - axis[1]), b[2] * (1 - axis[2])];
    const ra = Math.hypot(...ap), rb = Math.hypot(...bp);
    if (!(ra > 0) || !(rb > 0)) return null;
    s += dot(cross(ap, bp), axis) / (ra * rb); c += dot(ap, bp) / (ra * rb);
  }
  return { axis: AXES[i], angle: Math.atan2(s, c) };
}

let source: { at: (entity: string, t: number) => SeatTurn | null; entities: () => readonly string[] } | null = null;
/** The live bridge registers its answer (null when it stops). */
export function setSeatTurns(s: typeof source): void { source = s; }
/** The drawn things whose seats the world moves round a ring (their page entity ids). */
export function seatTurnEntities(): readonly string[] { return source?.entities() ?? []; }
/** The turn of thing `entity`'s seats at world time `t` (µs); null when the world moves none of its seats. */
export function seatTurnAt(entity: string, t: number): SeatTurn | null { return source?.at(entity, t) ?? null; }
