// #6110 (K45): the overhead map's facts, from a Soul's own copy (its client's rows): where its body stands, the other
// Souls' bodies near it and the named places around it, seen from above in metres (x east, z south: the world's frame,
// v2/docs/pose.md). A plain function of the rows: the client gives it with `status` and `map: true`, and the dashboard
// draws it (`map-app.mjs`). It asks the world nothing.
import { placeOf } from '../daemon/reads.mjs';

/** How far the map reaches from the Soul's body, metres, and the most of each it holds. */
export const MAP_RADIUS_M = 100, MAP_SOULS_MOST = 40, MAP_PLACES_MOST = 120, OUTLINE_MOST = 48;
const tenth = (v) => Math.round(v * 10) / 10;
const PLACE = /:place$/;
const BODY = /^souls:body/;

/** `[x, 0, z]` turned by quaternion `q` (`[w, x, y, z]`, any scale). */
function turned(q, x, z) {
  const n = Math.hypot(...q) || 1, w = q[0] / n, a = q[1] / n, b = q[2] / n, c = q[3] / n;
  const t = [2 * (b * z), 2 * (c * x - a * z), -2 * (b * x)];
  return [x + w * t[0] + b * t[2] - c * t[1], z + w * t[2] + a * t[1] - b * t[0]];
}

/** A place's outline (its row's `outline`, `[[x, z] mm]` in its own frame) in the world's frame, metres. */
function outlineOf(rows, row, memo) {
  const at = placeOf(rows, row.id, memo);
  if (!at || !Array.isArray(row.outline) || row.outline.length < 2) return null;
  const step = Math.ceil(row.outline.length / OUTLINE_MOST);
  return row.outline.filter((_, k) => k % step === 0).map(([x, z]) => {
    const [tx, tz] = turned(at.rot, x * 1000, z * 1000);
    return [tenth((at.pos[0] + tx) / 1e6), tenth((at.pos[2] + tz) / 1e6)];
  });
}

/**
 * The map around Soul `me`'s body: `{ radius, me: {id, name, at}, souls: [{id, name, at, m}], places: [{id, name,
 * kind, at, outline}], more: {souls, places}, unplaced }`, `at` `[x, z]` metres. `me` is null while the copy holds no
 * body of it. A place is a named `…:place` row whose outline reaches within the radius; `unplaced` counts the named
 * places the copy gives no outline for.
 */
export function mapOf(rows, me, { radius = MAP_RADIUS_M } = {}) {
  const memo = new Map(), all = [...rows.values()];
  const body = all.find((r) => r.soul === me);
  const here = body ? placeOf(rows, body.id, memo) : null;
  if (!here) return { radius, me: null, souls: [], places: [], more: { souls: 0, places: 0 }, unplaced: 0 };
  const cx = here.pos[0] / 1e6, cz = here.pos[2] / 1e6;
  const souls = [];
  for (const r of all) {
    if (r === body || !(r.soul !== undefined || BODY.test(r.kind))) continue;
    const p = placeOf(rows, r.id, memo)?.pos;
    const m = p ? Math.hypot(p[0] / 1e6 - cx, p[2] / 1e6 - cz) : Infinity;
    if (m <= radius) souls.push({ id: r.id, name: r.name, at: [tenth(p[0] / 1e6), tenth(p[2] / 1e6)], m: tenth(m) });
  }
  souls.sort((a, b) => a.m - b.m);
  const places = [];
  let unplaced = 0;
  for (const r of all) {
    if (!PLACE.test(r.kind) || !r.titled) continue;
    const outline = outlineOf(rows, r, memo);
    if (!outline) { unplaced++; continue; }
    const xs = outline.map((p) => p[0]), zs = outline.map((p) => p[1]);
    if (Math.min(...xs) > cx + radius || Math.max(...xs) < cx - radius || Math.min(...zs) > cz + radius || Math.max(...zs) < cz - radius) continue;
    const at = [tenth(xs.reduce((s, v) => s + v, 0) / xs.length), tenth(zs.reduce((s, v) => s + v, 0) / zs.length)];
    places.push({ id: r.id, name: r.name, kind: r.kind, at, outline, d: Math.hypot(at[0] - cx, at[1] - cz) });
  }
  places.sort((a, b) => a.d - b.d);
  return {
    radius, me: { id: body.id, name: body.name, at: [tenth(cx), tenth(cz)] },
    souls: souls.slice(0, MAP_SOULS_MOST), places: places.slice(0, MAP_PLACES_MOST).map(({ d: _d, ...p }) => p),
    more: { souls: Math.max(0, souls.length - MAP_SOULS_MOST), places: Math.max(0, places.length - MAP_PLACES_MOST) }, unplaced,
  };
}
