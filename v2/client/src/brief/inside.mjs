// K16 (#6066): what a place holds by its outline (docs/design/soul-catalog.md, section 2, "Parents", by outline). A
// named place stands under the open ground (K14), so nothing in the tree is "in the cinema": here a row is held by
// every `eden:place` whose outline holds the row's point in the world's frame and, when the place names a building
// (field 107), only when the row is under that building and, when it names a storey, on that storey (its nearest floor
// above it in the tree). Where several places hold a row the order is nearest first: a place in a building before one
// with none (which sits outside every building), a place in a deeper building (a kiosk on a hall's floor) before one
// in the building around it, then the smaller area before the larger (a stage inside a hall inside a camp).
//
// Worked out when `find` or `look` asks, once per set of rows, never during a sync. Each row's frame and answer are
// kept by its id and reused while its pose, its parents' poses and the places are the same, so a moving body costs
// its own test and a few outlines (the places are kept in a grid of GRID_MM cells by their boxes), not the world's.

const ONE = 2 ** 30;
/** A place's grid cell, mm; a place covering more than WIDE_CELLS cells is tested by its box for every row instead. */
export const GRID_MM = 16_000, WIDE_CELLS = 256;
const NOT_HELD = /:(ground|floor|world|extent)$/;
const isPlace = (r) => /:place$/.test(r.kind) && Array.isArray(r.outline) && r.outline.length >= 3;
const isFloor = (r) => /:floor$/.test(r?.kind ?? '');

/** `v` turned by the quaternion `q` ([w, x, y, z], any scale). */
function turn(q, v) {
  const n = Math.hypot(...q) || 1, [w, x, y, z] = q.map((c) => c / n);
  const t = [2 * (y * v[2] - z * v[1]), 2 * (z * v[0] - x * v[2]), 2 * (x * v[1] - y * v[0])];
  return [v[0] + w * t[0] + y * t[2] - z * t[1], v[1] + w * t[1] + z * t[0] - x * t[2], v[2] + w * t[2] + x * t[1] - y * t[0]];
}
function times(a, b) {
  const q = [a[0] * b[0] - a[1] * b[1] - a[2] * b[2] - a[3] * b[3], a[0] * b[1] + a[1] * b[0] + a[2] * b[3] - a[3] * b[2],
    a[0] * b[2] - a[1] * b[3] + a[2] * b[0] + a[3] * b[1], a[0] * b[3] + a[1] * b[2] - a[2] * b[1] + a[3] * b[0]];
  const n = Math.hypot(...q) || 1;
  return q.map((c) => c / n);
}
const same = (a, b) => a === b || (Array.isArray(a) && Array.isArray(b) && a.length === b.length && a.every((v, k) => v === b[k]));

/** Whether (x, z) is inside the ring `pts` ([[x, z], ...], the same units). */
export function inRing(pts, x, z) {
  let yes = false;
  for (let i = 0, j = pts.length - 1; i < pts.length; j = i++) {
    const [xi, zi] = pts[i], [xj, zj] = pts[j];
    if ((zi > z) !== (zj > z) && x < ((xj - xi) * (z - zi)) / (zj - zi) + xi) yes = !yes;
  }
  return yes;
}
/** How far (x, z) is from the ring `pts`, the same units: 0 inside it. */
export function fromRing(pts, x, z) {
  if (inRing(pts, x, z)) return 0;
  let d = Infinity;
  for (let i = 0, j = pts.length - 1; i < pts.length; j = i++) {
    const [xi, zi] = pts[i], [xj, zj] = pts[j], dx = xj - xi, dz = zj - zi, l = dx * dx + dz * dz;
    const t = l ? Math.max(0, Math.min(1, ((x - xi) * dx + (z - zi) * dz) / l)) : 0;
    d = Math.min(d, Math.hypot(x - xi - t * dx, z - zi - t * dz));
  }
  return d;
}

// Kept from the last read, by id, checked by value before each use (so any set of rows, a copy's or one `find` named
// differently, reads right; reuse only saves the work). `frames`: id -> {up, pos, rot, level, f}; `held`: id -> {f,
// self, list}; `geo`: place id -> {f, own, g}; `all`: the places' geometries.
let kept = { frames: new Map(), held: new Map(), geo: new Map(), all: new Set() };
const DONE = new WeakMap();
let serial = 0;

/**
 * What the places hold in `rows` (a Map by id, `rowsOf`'s or one built from it): `{ places, of(id), holds(placeId) }`.
 * `places` by id: `{ id, row, ring ([x, z] mm, the world's frame), box [x0, z0, x1, z1], area m², in?, level?, depth }`;
 * `of(id)` the places holding a row, nearest first (the rule at the head of this file), `[]` for none; `holds(id)` the
 * ids of the rows a place holds. Worked out once per Map.
 */
export function insideOf(rows) {
  const done = DONE.get(rows);
  if (done) return done;
  const was = kept, frames = new Map();
  /** A row's frame in the world's (µm, a unit quaternion), the same object while its pose and its parents' are. */
  const frameOf = (id, depth = 0) => {
    const has = frames.get(id);
    if (has) return has.f;
    const r = rows.get(id);
    if (!r || depth > 64) return null;
    const up = r.parent ? frameOf(r.parent, depth + 1) : null, pos = r.pos, rot = r.rot, level = r.level;
    const old = was.frames.get(id);
    if (old && old.up === up && old.level === level && same(old.pos, pos) && same(old.rot, rot)) { frames.set(id, old); return old.f; }
    const p = pos ?? [0, 0, 0], q = rot ?? [ONE, 0, 0, 0];
    const f = up ? { pos: turn(up.rot, p).map((c, k) => c + up.pos[k]), rot: times(up.rot, q) } : { pos: p, rot: times([1, 0, 0, 0], q) };
    frames.set(id, { up, pos, rot, level, f });
    return f;
  };
  // The places, each with its ring in the world's frame, kept while its record and frame are the same.
  const places = new Map(), geo = new Map();
  for (const r of rows.values()) {
    if (!isPlace(r)) continue;
    const f = frameOf(r.id);
    if (!f) continue;
    const old = was.geo.get(r.id);
    const g = old && old.f === f && old.own === r.own ? old.g : placeGeo(r, f, rows);
    geo.set(r.id, old?.g === g ? old : { f, own: r.own, g });
    places.set(r.id, g);
  }
  // The places that changed since the last read (made, removed or changed): only a row in one of their boxes, before
  // or now, is tested again.
  const all = new Set(places.values()), changed = [...all].filter((g) => !was.all.has(g)).concat([...was.all].filter((g) => !all.has(g)));
  const inChanged = (x, z) => changed.some((g) => x >= g.box[0] && x <= g.box[2] && z >= g.box[1] && z <= g.box[3]);
  // Each place in the grid's cells its box covers, or among the wide ones.
  const grid = new Map(), wide = [];
  for (const g of places.values()) {
    const [cx0, cz0, cx1, cz1] = [g.box[0], g.box[1], g.box[2], g.box[3]].map((v) => Math.floor(v / GRID_MM));
    if ((cx1 - cx0 + 1) * (cz1 - cz0 + 1) > WIDE_CELLS) { wide.push(g); continue; }
    for (let cx = cx0; cx <= cx1; cx++) for (let cz = cz0; cz <= cz1; cz++) { const k = `${cx},${cz}`; (grid.get(k) ?? grid.set(k, []).get(k)).push(g); }
  }
  /** The storey a row stands on (its nearest floor's level) and whether `building` is above it. */
  const under = (r, building) => {
    let level, n = 0;
    for (let at = rows.get(r.parent); at && n < 64; at = rows.get(at.parent), n++) {
      if (level === undefined && isFloor(at)) level = at.level;
      if (at.id === building) return { yes: true, level };
    }
    return { yes: false };
  };
  const holdsRow = (g, r, x, z) => {
    if (g.id === r.id || x < g.box[0] || x > g.box[2] || z < g.box[1] || z > g.box[3] || !inRing(g.ring, x, z)) return false;
    if (g.in === undefined) return true;
    if (r.id === g.in) return false;
    // A place in a building stands under the open ground (K14): it is where its field 107 says.
    const self = places.get(r.id);
    if (self) return self.in === g.in && (g.level === undefined || self.level === g.level);
    const u = under(r, g.in);
    return u.yes && (g.level === undefined || u.level === g.level);
  };
  const held = new Map(), NONE = [];
  for (const r of rows.values()) {
    if (NOT_HELD.test(r.kind)) continue;
    const self = places.get(r.id), f = frameOf(r.id);
    if (!f) continue;
    // A place's own point is its box's middle (it stands at the ground's origin); it is held only by larger places.
    const x = self ? (self.box[0] + self.box[2]) / 2 : f.pos[0] / 1000, z = self ? (self.box[1] + self.box[3]) / 2 : f.pos[2] / 1000;
    const old = was.held.get(r.id);
    if (old && old.f === f && old.self === self && !inChanged(x, z)) { held.set(r.id, old); continue; }
    const near = grid.get(`${Math.floor(x / GRID_MM)},${Math.floor(z / GRID_MM)}`) ?? NONE;
    const list = [...near, ...wide].filter((g) => holdsRow(g, r, x, z) && (!self || g.area > self.area)).sort(nearer);
    held.set(r.id, { f, self, list: list.length ? list : NONE });
  }
  kept = { frames, held, geo, all };
  let holds = null;
  const out = {
    places,
    of: (id) => held.get(id)?.list ?? NONE,
    /** The ids of the rows a place holds, worked out when first asked. */
    holds: (id) => {
      if (!holds) { holds = new Map(); for (const [row, h] of held) for (const g of h.list) (holds.get(g.id) ?? holds.set(g.id, []).get(g.id)).push(row); }
      return holds.get(id) ?? NONE;
    },
    /** The row's point in the world's frame, `[x, z]` mm (a place's: its box's middle), or null. */
    point: (id) => {
      const g = places.get(id), f = frames.get(id)?.f;
      return g ? [(g.box[0] + g.box[2]) / 2, (g.box[1] + g.box[3]) / 2] : f ? [f.pos[0] / 1000, f.pos[2] / 1000] : null;
    },
  };
  DONE.set(rows, out);
  return out;
}

/** Nearest first: a place in a building before one with none, a deeper building first, then the smaller area. */
const nearer = (a, b) => (b.depth - a.depth) || (a.area - b.area) || (a.id < b.id ? -1 : 1);

/** A place's ring in the world's frame (mm), its box and area (m²), its building and storey, and its building's depth. */
function placeGeo(r, f, rows) {
  const ring = r.outline.map(([x, z]) => { const p = turn(f.rot, [x * 1000, 0, z * 1000]); return [(p[0] + f.pos[0]) / 1000, (p[2] + f.pos[2]) / 1000]; });
  const xs = ring.map((p) => p[0]), zs = ring.map((p) => p[1]);
  let a = 0;
  for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) a += (ring[j][0] + ring[i][0]) * (ring[j][1] - ring[i][1]);
  const w = r.within, building = w?.in !== undefined ? rows.get(w.in) : null;
  let depth = -1;
  if (building) { depth = 0; for (let at = building; at?.parent && depth < 64; at = rows.get(at.parent)) depth++; }
  return {
    n: ++serial, id: r.id, row: r, ring, box: [Math.min(...xs), Math.min(...zs), Math.max(...xs), Math.max(...zs)], area: Math.abs(a) / 2 / 1e6, depth,
    ...(w?.in !== undefined ? { in: w.in } : {}), ...(w?.level !== undefined ? { level: w.level } : {}),
  };
}

/**
 * The named places around row `id` (a Soul's body), nearest first, at most `most` within `metres`: `[{ place, m }]`, `m`
 * the distance in metres from its point to the outline (0 inside). A place named by its kind and counter ("place 7")
 * is none; nor is one on another storey of the building the row is in.
 */
export function placesAround(rows, id, { metres = 50, most = 4 } = {}) {
  const i = insideOf(rows), at = i.point(id), r = rows.get(id);
  if (!at || !r) return [];
  const out = [];
  for (const g of i.places.values()) {
    if (g.id === id || !g.row.titled) continue;
    if (g.in !== undefined && g.level !== undefined) {
      let level, n = 0, mine = false;
      for (let p = rows.get(r.parent); p && n < 64; p = rows.get(p.parent), n++) { if (level === undefined && isFloor(p)) level = p.level; if (p.id === g.in) { mine = true; break; } }
      if (mine && level !== g.level) continue;
    }
    const m = fromRing(g.ring, at[0], at[1]) / 1000;
    if (m <= metres) out.push({ place: g, m });
  }
  return out.sort((a, b) => a.m - b.m || nearer(a.place, b.place)).slice(0, most);
}
