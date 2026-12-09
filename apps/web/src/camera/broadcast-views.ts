// #6511 (live director 6): the views Broadcast draws from, in every world. Three sources make one list of TourViews:
//   1. the world's named places and landmarks, as before (Eden's town views, a god world's own, `hints.views`);
//   2. areas where Souls are: each cluster of AREA_MIN or more Souls (a 30 m grid, neighbours merged) gives an aerial,
//      AERIAL_LOW to AERIAL_HIGH metres up and looking down about AERIAL_DOWN, from the side the view rose says has the
//      lowest skyline and the deepest background, never with the sun within SUN_CLEAR of the lens on any of the moves
//      the tour can make of it;
//   3. the world itself: where a world has no named place, an orbit over what is built (the arrival picture's framing,
//      entity-arrival.ts), so every world has at least one view; and a view of each of its largest built places (up to
//      BUILT_MOST groups of BUILT_MIN or more things, 8 m blocks of the space map, on a BUILT_CELL grid, so each house is its own place), framed as a named landmark is.
// Each view carries its night rank (`rank`): lit things first, then the rest, water and open ground last (#5182's
// narrowing to views with a Soul near stays the director's, WorldDirector.drawLandmark). An aerial's id is
// `area:<cell>` (the 30 m cell holding the cluster's middle), so the memory of #6507 tells areas apart and an area's
// view keeps its id while its Souls mill about. Pure logic over plain data; its own lazy chunk (WorldBroadcast loads it).
import { makeMove, type MoveType, type TourView } from '../WorldTour.ts';
import { entityArrivalPose } from '../entity-arrival.ts';

export type ViewKind = 'named' | 'area' | 'world';
/** `rank`: the night order, 0 lit, 1 the rest, 2 water and open ground. */
export type FoundView = TourView & { kind: ViewKind; rank: number };
/** The view rose's answer for a spot (space-map/rose.ts, as the planner's Space.backdrop gives it): for a subject at
 *  (x, z) seen from `bearing` (atan2(z, x) from it to the camera), into `out`: metres a camera can sit back, metres of
 *  background behind the subject, the skyline behind it in degrees above level. False when it cannot say. */
export type Backdrop = (x: number, z: number, bearing: number, out: number[]) => boolean;
export type ViewsIn = {
  named: readonly TourView[];
  bodies: readonly { p: readonly number[] }[];
  /** [x0, z0, x1, z1] of what is built, and how many things; null: nothing known. */
  bounds: readonly [number, number, number, number] | null;
  built: number;
  /** Where things are built (each one's middle, on the ground, and its top): the built places' views. */
  things?: readonly { p: readonly number[]; top: number }[];
  ground?: (x: number, z: number) => number | null;
  /** 0 night … 1 noon; null unknown. */
  daylight: number | null;
  /** Toward the sun, a unit vector; null when there is none (night, or not known). */
  sun: readonly number[] | null;
  backdrop?: Backdrop | null;
};

export const BUILT_MIN = 2, BUILT_MOST = 3, BUILT_CELL = 12;
export const AREA_CELL = 30, AREA_MIN = 3, AERIAL_LOW = 35, AERIAL_HIGH = 60, AERIAL_DOWN = 40, SUN_CLEAR = 25;
/** Between these daylights the light is low: a view with the sun to its side is chosen (golden skylines). */
export const LOW_LIGHT: readonly [number, number] = [.2, .5];
const DEG = Math.PI / 180, DIRS = 16;
const LIT = /night|town|street|plaza|square|canal|homes|house|courtyard|market|fountain|tea|tower|kiosk|bandstand|caf|bar|hall|library|shop|stall|lamp|light/i;
const WATER = /lake|sea|pier|harbour|harbor|river|beach|pond|shore|water|pool|bay|canal-side|ocean/i;

/** The night order of a named view: lit things 0, water 2, the rest 1. */
export function nightRank(v: { id: string; label: string }): number {
  const s = `${v.label} ${v.id}`;
  return WATER.test(s) ? 2 : LIT.test(s) ? 0 : 1;
}

/** Whether the sun is within `deg` of the line from `eye` to `target`. */
export function sunInLens(eye: readonly number[], target: readonly number[], sun: readonly number[] | null, deg = SUN_CLEAR): boolean {
  if (!sun) return false;
  const vx = target[0] - eye[0], vy = target[1] - eye[1], vz = target[2] - eye[2], l = Math.hypot(vx, vy, vz) || 1, s = Math.hypot(sun[0], sun[1], sun[2]) || 1;
  return Math.acos(Math.max(-1, Math.min(1, (vx * sun[0] + vy * sun[1] + vz * sun[2]) / (l * s)))) < deg * DEG;
}

/** The moves WorldTour can make of a view (its `types`, both sides), sampled: is the sun clear of the lens on all? */
export function sunClear(view: TourView, sun: readonly number[] | null): boolean {
  if (!sun) return true;
  const h = view.p[1] - view.target[1], r = Math.hypot(view.p[0] - view.target[0], view.p[1] - view.target[1], view.p[2] - view.target[2]);
  const types: MoveType[] = h > 30 || /panorama|overview/i.test(view.label) ? ['flyover', 'crane-down', 'orbit'] : h < 8 ? ['glide', 'dolly', 'orbit', 'push'] : ['orbit', 'crane-up', 'crane-down', 'dolly', 'push'];
  if (r > 14 && h < 30) types.push('detail');
  for (const t of types) for (const side of [1, -1] as const) { const m = makeMove(view, t, 15, side);
    for (const k of [0, .25, .5, .75, 1]) { const q = m.at(k); if (sunInLens(q.position, q.target, sun)) return false; } }
  return true;
}

export type Cluster = { cell: string; c: [number, number, number]; n: number; r: number };
/** Souls together: AREA_CELL cells holding anyone, neighbouring cells merged; a cluster of AREA_MIN or more. The cell
 *  named is the one holding the cluster's middle. */
export function clusters(bodies: readonly { p: readonly number[] }[], min = AREA_MIN, size = AREA_CELL): Cluster[] {
  const cells = new Map<string, number[]>();
  bodies.forEach((b, i) => { if (!b.p.every(Number.isFinite)) return; const k = `${Math.floor(b.p[0] / size)},${Math.floor(b.p[2] / size)}`; (cells.get(k) ?? cells.set(k, []).get(k)!).push(i); });
  const seen = new Set<string>(), out: Cluster[] = [];
  for (const k of [...cells.keys()].sort()) {
    if (seen.has(k)) continue;
    const group: number[] = [], todo = [k]; seen.add(k);
    while (todo.length) { const at = todo.pop()!, [cx, cz] = at.split(',').map(Number); group.push(...cells.get(at)!);
      for (let dx = -1; dx <= 1; dx++) for (let dz = -1; dz <= 1; dz++) { const n = `${cx + dx},${cz + dz}`; if (cells.has(n) && !seen.has(n)) { seen.add(n); todo.push(n); } } }
    if (group.length < min) continue;
    const c: [number, number, number] = [0, 0, 0];
    for (const i of group) { c[0] += bodies[i].p[0]; c[1] += bodies[i].p[1]; c[2] += bodies[i].p[2]; }
    c[0] /= group.length; c[1] /= group.length; c[2] /= group.length;
    const r = Math.max(...group.map(i => Math.hypot(bodies[i].p[0] - c[0], bodies[i].p[2] - c[2])));
    out.push({ cell: `${Math.floor(c[0] / size)},${Math.floor(c[2] / size)}`, c, n: group.length, r });
  }
  return out;
}

/** How square to the side the sun stands, seen along a horizontal bearing from the camera (1 at 90°, 0 ahead or behind). */
const sideLight = (vx: number, vz: number, sun: readonly number[] | null) => { if (!sun) return 0; const l = Math.hypot(vx, vz) || 1, s = Math.hypot(sun[0], sun[2]); return s < 1e-6 ? 0 : 1 - Math.abs((vx * sun[0] + vz * sun[2]) / (l * s)); };

/** An aerial over a cluster: the eye AERIAL_LOW to AERIAL_HIGH up (higher for a wider cluster), about AERIAL_DOWN below
 *  level, from the side with the lowest skyline and deepest background (the rose) whose moves keep the sun out of the
 *  lens; with the light low, the side with the sun across the view. Null when no side keeps the sun out. */
export function aerial(cl: Cluster, daylight: number | null, sun: readonly number[] | null, backdrop?: Backdrop | null): FoundView | null {
  const h = Math.min(AERIAL_HIGH, Math.max(AERIAL_LOW, AERIAL_LOW + cl.r)), flat = h / Math.tan(AERIAL_DOWN * DEG);
  const target: [number, number, number] = [cl.c[0], cl.c[1] + 1, cl.c[2]];
  const low = daylight !== null && daylight >= LOW_LIGHT[0] && daylight < LOW_LIGHT[1], rose = [0, 0, 0];
  let best: FoundView | null = null, bestScore = -Infinity;
  for (let d = 0; d < DIRS; d++) {
    // from the south-west first (the arrival's side), then round: ties keep the earlier
    const bearing = Math.atan2(1.1, -.9) + (d * 2 * Math.PI) / DIRS, ex = cl.c[0] + Math.cos(bearing) * flat, ez = cl.c[2] + Math.sin(bearing) * flat;
    const view: FoundView = { id: `area:${cl.cell}`, label: `Where ${cl.n} Souls are`, p: [ex, target[1] + h, ez], target, kind: 'area', rank: 1 };
    if (!sunClear(view, sun)) continue;
    let score = 0;
    if (backdrop?.(cl.c[0], cl.c[2], bearing, rose)) score += Math.min(1, rose[1] / 100) - Math.min(1, rose[2] / 30);
    if (low) score += sideLight(target[0] - ex, target[2] - ez, sun);
    if (score > bestScore + 1e-9) { bestScore = score; best = view; }
  }
  return best;
}

/** The world itself: the arrival's framing of what is built (entity-arrival.ts), turned to the first side round from the
 *  arrival's own whose moves keep the sun out of the lens. */
export function worldOrbit(bounds: readonly [number, number, number, number] | null, built: number, ground: (x: number, z: number) => number | null, sun: readonly number[] | null): FoundView {
  const a = entityArrivalPose(bounds ?? [NaN, NaN, NaN, NaN], built, ground, 45, 16 / 9);
  const t = a.target, dx = a.eye[0] - t[0], dz = a.eye[2] - t[2];
  let first: FoundView | null = null;
  for (let k = 0; k < 8; k++) {
    const r = (k * Math.PI) / 4, c = Math.cos(r), s = Math.sin(r);
    const view: FoundView = { id: 'world:overview', label: 'Overview', p: [t[0] + dx * c - dz * s, a.eye[1], t[2] + dx * s + dz * c], target: [t[0], t[1], t[2]], kind: 'world', rank: 2 };
    first ??= view;
    if (sunClear(view, sun)) return view;
  }
  return first!;
}

/** The largest built places (BUILT_MIN or more things together, `clusters` over them), up to BUILT_MOST, each framed
 *  as world-env.ts frames a named landmark (back 1.9 × its size + 6 m, up 0.38 of that), from the first side round from
 *  the south-west whose moves keep the sun out of the lens. Ids `built:<cell>`. */
export function builtPlaces(things: readonly { p: readonly number[]; top: number }[], sun: readonly number[] | null): FoundView[] {
  const out: FoundView[] = [];
  for (const cl of clusters(things, BUILT_MIN, BUILT_CELL).sort((a, b) => b.n - a.n).slice(0, BUILT_MOST)) {
    const top = Math.max(...things.filter(t => Math.hypot(t.p[0] - cl.c[0], t.p[2] - cl.c[2]) <= cl.r + 1e-6).map(t => t.top - cl.c[1]), 2);
    const size = Math.max(2 * cl.r, top), dist = Math.max(10, Math.min(70, size * 1.9 + 6)), ty = cl.c[1] + Math.min(top, 8) * .45;
    for (let k = 0; k < 8; k++) {
      const a = Math.atan2(1.1, -.9) + (k * Math.PI) / 4;
      const v: FoundView = { id: `built:${cl.cell}`, label: 'Built place', p: [cl.c[0] + Math.cos(a) * dist, ty + 2 + dist * .38, cl.c[2] + Math.sin(a) * dist], target: [cl.c[0], ty, cl.c[2]], kind: 'world', rank: 1 };
      if (sunClear(v, sun)) { out.push(v); break; }
    }
  }
  return out;
}

/** The list Broadcast draws views from: the named ones, an aerial for each cluster of Souls, and the world orbit where
 *  nothing is named. */
export function viewsFor(i: ViewsIn): FoundView[] {
  // (the world orbit before the areas: with nothing named it is the world's opening view)
  const out: FoundView[] = i.named.map(v => ({ ...v, kind: 'named' as const, rank: nightRank(v) }));
  if (!i.named.length) { out.push(worldOrbit(i.bounds, i.built, i.ground ?? (() => null), i.sun)); out.push(...builtPlaces(i.things ?? [], i.sun)); }
  for (const cl of clusters(i.bodies)) { const a = aerial(cl, i.daylight, i.sun, i.backdrop); if (a) out.push(a); }
  return out;
}

/** What is built in a drawn scene, for the world orbit: the bounds of its obstacles (else the scene's own) and how many. */
export function builtOf(scene: { bounds: readonly number[]; obstacles: readonly { obb: { c: readonly number[]; half: readonly number[] }; y0: number; y1: number }[] }): { bounds: [number, number, number, number] | null; built: number; things: { p: [number, number, number]; top: number }[] } {
  let x0 = Infinity, z0 = Infinity, x1 = -Infinity, z1 = -Infinity;
  const things = scene.obstacles.map(o => ({ p: [o.obb.c[0], o.y0, o.obb.c[1]] as [number, number, number], top: o.y1 }));
  for (const o of scene.obstacles) { const r = Math.hypot(o.obb.half[0], o.obb.half[1]); x0 = Math.min(x0, o.obb.c[0] - r); x1 = Math.max(x1, o.obb.c[0] + r); z0 = Math.min(z0, o.obb.c[1] - r); z1 = Math.max(z1, o.obb.c[1] + r); }
  if (Number.isFinite(x0)) return { bounds: [x0, z0, x1, z1], built: scene.obstacles.length, things };
  const b = scene.bounds;
  return { bounds: b.length === 4 && b.every(Number.isFinite) ? [b[0], b[1], b[2], b[3]] : null, built: 0, things };
}

/** The bridge: of `views`, the one whose target is nearest `place` (the next story's, on the ground). */
export function nearestTo<T extends { target: readonly number[] }>(views: readonly T[], place: readonly [number, number]): T | null {
  let best: T | null = null, d = Infinity;
  for (const v of views) { const e = Math.hypot(v.target[0] - place[0], v.target[2] - place[1]); if (e < d) { d = e; best = v; } }
  return best;
}

type LightLike = { isDirectionalLight?: boolean; castShadow?: boolean; intensity?: number; position: { x: number; y: number; z: number }; target: { position: { x: number; y: number; z: number } } };
type NodeLike = { parent: NodeLike | null; children: readonly unknown[] };
/** Toward the scene's sun (the directional light that casts shadows), a unit vector; null when it is out or not found. */
export function sunOf(roots: readonly NodeLike[]): [number, number, number] | null {
  let top: NodeLike | null = roots[0] ?? null;
  while (top?.parent) top = top.parent;
  const l = top?.children.find(c => (c as LightLike).isDirectionalLight && (c as LightLike).castShadow) as LightLike | undefined;
  if (!l || !((l.intensity ?? 0) > .05)) return null;
  const dx = l.position.x - l.target.position.x, dy = l.position.y - l.target.position.y, dz = l.position.z - l.target.position.z, n = Math.hypot(dx, dy, dz);
  return n > 1e-6 ? [dx / n, dy / n, dz / n] : null;
}

/** The space map's tiles as the found views read them (space-map/space-map.ts `Tile`; its layout, repeated here so this
 *  chunk does not take the map's module: 64 × 64 cells of 0.5 m per 32 m tile, centimetres above `base`, flag 2 soft). */
type TileLike = { tx: number; tz: number; base: number; ground: Int16Array; bottom: Int16Array; top: Int16Array; flags: Uint8Array };
const MAP_N = 64, MAP_CELL = .5, MAP_TILE = 32, MAP_SOFT = 2, BLOCK = 8, BLOCK_CELLS = 8, STANDING = 150;
/** Where things are built, from the space map (a world drawn by the new engine gives Broadcast no obstacles, only its
 *  open ground): each 8 m block with at least BLOCK_CELLS cells of hard cover standing STANDING cm or more above the
 *  ground, at the block's middle, with its top. */
export function builtFromMap(tiles: Iterable<TileLike>): { p: [number, number, number]; top: number }[] {
  const out: { p: [number, number, number]; top: number }[] = [], per = MAP_N / (BLOCK / MAP_CELL), count = new Int32Array(per * per), top = new Float32Array(per * per), ground = new Float32Array(per * per);
  for (const t of tiles) {
    count.fill(0); top.fill(-Infinity); ground.fill(0);
    for (let j = 0; j < MAP_N; j++) for (let i = 0; i < MAP_N; i++) {
      const c = j * MAP_N + i, b = Math.floor(j / (MAP_N / per)) * per + Math.floor(i / (MAP_N / per));
      if (t.bottom[c] > t.top[c] || (t.flags[c] & MAP_SOFT) || t.top[c] - t.ground[c] < STANDING) continue;
      count[b]++; if (t.base + t.top[c] / 100 > top[b]) top[b] = t.base + t.top[c] / 100; ground[b] += t.base + t.ground[c] / 100;
    }
    for (let b = 0; b < per * per; b++) if (count[b] >= BLOCK_CELLS)
      out.push({ p: [t.tx * MAP_TILE + ((b % per) + .5) * BLOCK, ground[b] / count[b], t.tz * MAP_TILE + (Math.floor(b / per) + .5) * BLOCK], top: top[b] });
  }
  return out;
}
