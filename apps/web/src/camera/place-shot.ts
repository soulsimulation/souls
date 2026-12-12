// #7925: where Explore's pick and a double-click ("fly there") set the camera down for a place or a thing. A place
// under a roof or inside a room is shot from under that cover, at eye height, looking at what it holds; a thing with a
// front (where its entry says a body stands to use it: a board's face) is shot from that side; any other place keeps
// its view, moved round it when a solid stands between the eye and the place. Never an eye inside a solid: every eye
// is reached from the place's own middle by a clear line.
//
// The world is asked through one probe over its drawn solids (how far a ray goes before it meets one), so this file
// has no page and no three.js, and names no kind: what a thing is for comes from its entry (`thingFront`). It only
// chooses a view; the camera that takes it observes and never moves a body.
export type V3 = readonly [number, number, number];
type Mut3 = [number, number, number];
/** How far a ray from `from` along the unit `dir` goes before it meets a drawn solid (m), or null within `far`. */
export type SolidProbe = (from: V3, dir: V3, far: number) => number | null;
export type PlaceView = { p: V3; target: V3; radius: number };
/** `under`: below a roof or ceiling; `front`: on a thing's front side; `around`: the given view turned round the
 *  place to a clear line; `kept`: the given view. */
export type PlaceShot = { p: Mut3; target: Mut3; how: 'under' | 'front' | 'around' | 'kept' };

export const PLACE_SHOT = {
  /** A body's eyes over the floor (m), and the least room kept under a roof or ceiling above the lens. */
  eye: 1.6, headroom: 0.35,
  /** What a place holds is looked at this far over its floor (a table, a bench, a stand), or this far `over` the top
   *  of what stands at its middle. */
  contents: 1, over: 0.15,
  /** A floor is a surface with this much clear height over it; floors are looked for this far under the target. */
  standing: 1.9, below: 6,
  /** Cover is looked for this far over the floor; it must stand over the floor at three of eight points round the
   *  middle, `ring` of the place's radius out (between `ringNear` and `ringFar` m), and at three in four of those with
   *  a floor: a sign's or a lamp's cap is no roof. */
  cover: 9, ring: 0.35, ringNear: 1, ringFar: 1.5,
  /** The eye keeps this far from any solid it walked out to, and is at least `near` from the middle. */
  clearance: 0.5, near: 1.2, step: 0.25, turns: 16,
  /** A gap narrower than twice this (solids within it on two opposite sides) is a doorway, not room to stand in. */
  gap: 0.6,
  /** The overhead dropping more than this in one step is the head of an opening, not the roof's own slope. */
  lintel: 0.3,
  /** A front shot: as far out as the thing is wide (at least `frontNear`), at its middle's height or eye height. */
  frontNear: 2.4,
  /** The frame checked for a solid filling it: rays this far off the line of sight (the tangent: 0.6 of a lens's
   *  half-width at 54 degrees across). */
  frame: 0.3,
} as const;

const add = (a: V3, b: V3, k = 1): Mut3 => [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k];
const len = (a: V3) => Math.hypot(a[0], a[1], a[2]);
const DOWN: V3 = [0, -1, 0], UP: V3 = [0, 1, 0];
const SIDES: readonly V3[] = [[1, 0, 0], [0, 0, 1], [Math.SQRT1_2, 0, Math.SQRT1_2], [Math.SQRT1_2, 0, -Math.SQRT1_2]];

/** The floors under `at`, highest first: each surface within `below` with standing room over it (a table top under a
 *  high roof may pass for one; the caller takes the lowest of several columns). */
function floorsUnder(probe: SolidProbe, at: V3): number[] {
  const out: number[] = [];
  let from: Mut3 = [at[0], at[1], at[2]];
  for (let i = 0; i < 8; i++) {
    const d = probe(from, DOWN, at[1] - from[1] + PLACE_SHOT.below);
    if (d === null) break;
    const y = from[1] - d;
    if (probe([at[0], y + 0.05, at[2]], UP, PLACE_SHOT.standing) === null) out.push(y);
    from = [at[0], y - 0.02, at[2]];
  }
  return out;
}
const floorUnder = (probe: SolidProbe, at: V3): number | null => floorsUnder(probe, at)[0] ?? null;

/** The height of the cover over (x, y, z), or null under the open sky. */
function coverOver(probe: SolidProbe, x: number, y: number, z: number, far: number = PLACE_SHOT.cover): number | null {
  const d = probe([x, y, z], UP, far);
  return d === null ? null : y + d;
}

/** The view under a roof or ceiling, or null when the place is not covered (or no eye under it sees it). */
function underCover(view: PlaceView, probe: SolidProbe, front: V3 | null): PlaceShot | null {
  const c = view.target, r = Math.max(1, view.radius), o = Math.min(PLACE_SHOT.ringFar, Math.max(PLACE_SHOT.ringNear, r * PLACE_SHOT.ring));
  const ring = Array.from({ length: 8 }, (_, i) => [c[0] + Math.sin(i * Math.PI / 4) * o, c[2] + Math.cos(i * Math.PI / 4) * o] as const);
  // each column's highest floor with cover over it (a flat roof's own top is open to the sky, so it is passed), and the
  // cover over that floor (#7962: never what is over the middle, where a table's underside is a hand over the floor).
  // Covered: three of the columns round the middle and three in four of those with a floor (furniture over a column
  // leaves it no floor: a market's stalls say nothing either way); the floor the lowest of them and the middle's
  const covered = (x: number, z: number): { floor: number; roof: number } | 'open' | null => {
    const floors = floorsUnder(probe, [x, c[1], z]);
    for (const f of floors) { const roof = coverOver(probe, x, f + PLACE_SHOT.contents, z); if (roof !== null) return { floor: f, roof }; }
    return floors.length ? 'open' : null;
  };
  const columns = ring.map(([x, z]) => covered(x, z)), middle = covered(c[0], c[2]);
  const around = columns.filter((v): v is { floor: number; roof: number } => v !== null && v !== 'open'), open = columns.filter((v) => v === 'open').length;
  if (around.length < 3 || open * 3 > around.length) return null;
  const mid = middle !== null && middle !== 'open' ? [middle.floor] : [];
  const floor = Math.min(...around.map((v) => v.floor), ...mid), roof = Math.min(...around.map((v) => v.roof));
  const eyeY = Math.max(floor + PLACE_SHOT.contents, Math.min(floor + PLACE_SHOT.eye, roof - PLACE_SHOT.headroom));
  // what the middle holds is looked at from over the highest top there under the eye (a table's, past a centrepiece
  // taller than that: a look under a table's top meets the top first)
  let look = floor + PLACE_SHOT.contents;
  for (let y = eyeY, i = 0; i < 4; i++) {
    const d = probe([c[0], y, c[2]], DOWN, y - floor - 0.02);
    if (d === null) break;
    if (y - d + PLACE_SHOT.over < eyeY) { look = Math.max(look, y - d + PLACE_SHOT.over); break; }
    y -= d + 0.02;
  }
  const target: Mut3 = [c[0], look, c[2]];
  const away = [view.p[0] - c[0], view.p[2] - c[2]], awayLen = Math.hypot(away[0], away[1]) || 1;
  // #7962: at eye height, else as high as the cover leaves room, else lower: the first height with an eye whose frame
  // no solid fills (a block standing through the middle's table may hide it from every eye under the roof: then the
  // place keeps its view from outside, which shows more than a wall)
  for (const y of [eyeY, roof - PLACE_SHOT.headroom, floor + PLACE_SHOT.contents + 0.3]) {
    if (y < floor + PLACE_SHOT.contents || y > roof - PLACE_SHOT.headroom || (y !== eyeY && Math.abs(y - eyeY) < 0.2)) continue;
    const p = eyeUnder(probe, c, r, o, y, floor, roof, target, front ? 2 : 0.3, front ?? [away[0] / awayLen, 0, away[1] / awayLen]);
    if (p) return { p, target, how: 'under' };
  }
  return null;
}

/** The farthest eye at height `y` walked out from the middle under the cover with a clear line to the place and a frame
 *  no solid fills, turned toward `toward` (weighted by `pull`), or null. */
function eyeUnder(probe: SolidProbe, c: V3, r: number, o: number, y: number, floor: number, roof: number, target: V3, pull: number, toward: V3): Mut3 | null {
  const overMiddle = coverOver(probe, c[0], y, c[2], roof - y + 1.5) ?? roof;
  // walk out from the middle, each way round, while the roof is still overhead (from what is over the middle: a market
  // stall's awning, then the hall's roof) and no solid is near
  let best: { p: Mut3; score: number } | null = null;
  for (let i = 0; i < PLACE_SHOT.turns; i++) {
    const a = (i / PLACE_SHOT.turns) * Math.PI * 2, dir: V3 = [Math.sin(a), 0, Math.cos(a)], reach = r * 1.25;
    const start: V3 = [c[0], y, c[2]], wall = probe(start, dir, reach) ?? reach;
    let out = 0;
    let over = overMiddle;
    for (let s = PLACE_SHOT.step; s <= wall - PLACE_SHOT.clearance; s += PLACE_SHOT.step) {
      const at = add(start, dir, s), down = probe(at, DOWN, y - floor + 0.5), up = coverOver(probe, at[0], y, at[2], roof - y + 1.5);
      // still under the cover, under no lintel (the head of a doorway or a window: the overhead drops at once), not off
      // the place's floor, and not in a gap between two solids: an opening leads out of the place, not to a view of it
      if (up === null || up < over - PLACE_SHOT.lintel) break;
      over = up;
      if (down === null || y - down < floor - PLACE_SHOT.step) break;  // off its edge (furniture on it is fine)
      if (SIDES.some((u) => probe(at, u, PLACE_SHOT.gap) !== null && probe(at, [-u[0], 0, -u[2]], PLACE_SHOT.gap) !== null)) break;
      out = s;
    }
    // back from a solid beside the eye too (a room's side wall: a lens against it shows only that wall on a narrow
    // screen), or round it: a solid's faces seen from outside, each way in, say the eye is in it (a drawn face is one-sided)
    const k = PLACE_SHOT.clearance, beside = (q: V3) => SIDES.some((u) => [u, [-u[0], 0, -u[2]] as V3].some((w) => probe(q, w, k) !== null || probe(add(q, w, k), [-w[0], 0, -w[2]], k) !== null));
    while (out >= PLACE_SHOT.near && beside(add(start, dir, out))) out -= PLACE_SHOT.step;
    if (out < PLACE_SHOT.near) continue;
    const p = add(start, dir, out), line: V3 = [target[0] - p[0], target[1] - p[1], target[2] - p[2]], l = len(line);
    // a clear line until the middle's own ring: what stands there (a table's dishes and chairs) is what it holds
    if (probe(p, [line[0] / l, line[1] / l, line[2] / l], l - o) !== null) continue;
    if (frameFilled(probe, p, target)) continue;
    // the farthest eye frames the most; the thing's front first when it has one, else the side the view was from
    const score = out + pull * (dir[0] * toward[0] + dir[2] * toward[2]);
    if (!best || score > best.score) best = { p, score };
  }
  return best ? best.p : null;
}

/** Whether a solid fills the frame from `p` looking at `target`: of a 3 by 3 grid of rays across the middle 60% of the
 *  frame, two (about a quarter) meet a solid short of the place. Only the rows at and over the line of sight count:
 *  the look is over what the place holds, so what the lower row meets is its floor and furniture, not a wall. */
function frameFilled(probe: SolidProbe, p: V3, target: V3): boolean {
  const f: V3 = [target[0] - p[0], target[1] - p[1], target[2] - p[2]], l = len(f), fw: V3 = [f[0] / l, f[1] / l, f[2] / l];
  const sl = Math.hypot(fw[0], fw[2]) || 1, side: V3 = [-fw[2] / sl, 0, fw[0] / sl];
  const up: V3 = [side[1] * fw[2] - side[2] * fw[1], side[2] * fw[0] - side[0] * fw[2], side[0] * fw[1] - side[1] * fw[0]];
  let filled = 0;
  for (const h of [-1, 0, 1]) for (const v of [0, 1]) {
    const k = PLACE_SHOT.frame, d: V3 = [fw[0] + (side[0] * h + up[0] * v) * k, fw[1] + (side[1] * h + up[1] * v) * k, fw[2] + (side[2] * h + up[2] * v) * k], dl = len(d);
    const u: V3 = [d[0] / dl, d[1] / dl, d[2] / dl];
    if (probe(p, u, (l - 0.3) * dl) !== null) filled++;  // short of the place's depth along the line of sight
  }
  return filled >= 2;
}

/** The given view turned round the place (same height and distance) to the first eye with a clear line; the given
 *  view when no turn clears. Clear: no solid between the eye and the place's own extent, either way along the line
 *  (an eye inside a solid meets that solid's outside on the way out from the place). */
function clearAround(view: PlaceView, probe: SolidProbe, front: V3 | null): PlaceShot {
  const t = view.target, off = [view.p[0] - t[0], view.p[1] - t[1], view.p[2] - t[2]];
  const flat = Math.hypot(off[0], off[2]) || 1, base = Math.atan2(off[0], off[2]), own = Math.max(0.3, view.radius * 0.8);
  const clear = (p: V3) => {
    const d: V3 = [p[0] - t[0], p[1] - t[1], p[2] - t[2]], l = len(d), u: V3 = [d[0] / l, d[1] / l, d[2] / l];
    return l <= own || (probe(add(t, u, own), u, l - own) === null && probe(p, [-u[0], -u[1], -u[2]], l - own) === null);
  };
  const at = (a: number): Mut3 => [t[0] + Math.sin(a) * flat, view.p[1], t[2] + Math.cos(a) * flat];
  const start = front ? Math.atan2(front[0], front[2]) : base;
  if (front) { const p = at(start); if (clear(p)) return { p, target: [...t], how: 'front' }; }
  else if (clear(view.p)) return { p: [...view.p], target: [...t], how: 'kept' };
  for (let k = 1; k <= 6; k++) for (const sign of [1, -1]) {
    const p = at(start + sign * k * (Math.PI / 6));
    if (clear(p)) return { p, target: [...t], how: front ? 'front' : 'around' };
  }
  return front ? { p: at(start), target: [...t], how: 'front' } : { p: [...view.p], target: [...t], how: 'kept' };
}

/** Where the camera stands for `view` (Explore's location, or what a double-click picked). `front`: the unit way the
 *  thing faces on the ground, when its entry says (`thingFront`). */
export function placeShot(view: PlaceView, probe: SolidProbe, front: V3 | null = null): PlaceShot {
  const under = underCover(view, probe, front);
  if (under) return under;
  if (!front) return clearAround(view, probe, null);
  // a thing seen from its front: out along it, as far as the thing is wide, at eye height or its middle's
  const t = view.target, out = Math.max(PLACE_SHOT.frontNear, view.radius * 2);
  const floor = floorUnder(probe, t), y = floor === null ? t[1] + 0.3 : Math.max(t[1], floor + PLACE_SHOT.eye);
  return clearAround({ p: [t[0] + front[0] * out, y, t[2] + front[2] * out], target: t, radius: view.radius }, probe, front);
}

/** A thing's front on the ground (unit, world): from its middle toward where its entry says a body stands to use it
 *  (`points` with role `stand`), turned by its heading. Null when its entry names no such point, or they surround it. */
export function thingFront(entry: { points?: Record<string, { role?: string; at_mm?: readonly number[] }> } | null | undefined, yaw: number): V3 | null {
  let x = 0, z = 0;
  for (const point of Object.values(entry?.points ?? {})) {
    if (point?.role !== 'stand' || !Array.isArray(point.at_mm) || point.at_mm.length < 3) continue;
    const l = Math.hypot(point.at_mm[0], point.at_mm[2]);
    if (l > 1e-6) { x += point.at_mm[0] / l; z += point.at_mm[2] / l; }
  }
  const l = Math.hypot(x, z);
  if (l < 0.5) return null;
  const c = Math.cos(yaw), s = Math.sin(yaw), lx = x / l, lz = z / l;
  return [lx * c + lz * s, 0, -lx * s + lz * c];
}
