// A thing two or more Souls use together keeps its ground clear (#8374): no other solid thing on the open ground stands
// on its footprint or on a point where one of its members stands. From a world's exported facts (export.ts, with the
// world's map so each thing names its entry) and the entries in content/kinds; no kind is named here. A thing is used
// together when its entry has a role whose places hold two or more bodies (a see-saw's two ends, a chess table's two
// seats). Footprints are each thing's entry bounds across x and z, turned by its yaw, in the world frame, mm.
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';

/** Every entry under `dir` (content/kinds), by its kind name. */
export function entriesIn(dir) {
  const out = new Map();
  const walk = (d) => {
    for (const f of readdirSync(d)) {
      const p = join(d, f);
      if (statSync(p).isDirectory()) walk(p);
      else if (f.endsWith('.json')) {
        let e; try { e = JSON.parse(readFileSync(p, 'utf8')); } catch { continue; }
        if (e && typeof e.kind === 'string') out.set(e.kind, e);
      }
    }
  };
  walk(dir);
  return out;
}

/** How many bodies the places of an entry's roles hold, at most, in all (a slot's `most`, 1 when unset). */
export function placesForBodies(entry) {
  const slots = entry?.slots ?? {};
  let n = 0;
  for (const role of Object.values(entry?.roles ?? {}))
    for (const s of role?.places?.slots ?? []) if (slots[s]?.admits === 'body') n += slots[s].most ?? 1;
  return n;
}

/** A thing's footprint: the four corners of its entry's bounds across x and z, turned by its yaw, in the world (mm). */
export function footprint(world, bounds, scalePpm = 1_000_000) {
  const [x, , z, yawMdeg] = world, a = (yawMdeg / 1000) * (Math.PI / 180), s = scalePpm / 1_000_000;
  const hw = (bounds[0] / 2) * s, hd = (bounds[2] / 2) * s, c = Math.cos(a), n = Math.sin(a);
  return [[-hw, -hd], [hw, -hd], [hw, hd], [-hw, hd]].map(([u, v]) => [x + u * c + v * n, z - u * n + v * c]);
}
/** A point (mm, in the thing's frame) in the world, as `footprint` turns it. */
export function pointAt(world, at, scalePpm = 1_000_000) {
  const [x, , z, yawMdeg] = world, a = (yawMdeg / 1000) * (Math.PI / 180), s = scalePpm / 1_000_000;
  const u = at[0] * s, v = at[2] * s;
  return [x + u * Math.cos(a) + v * Math.sin(a), z - u * Math.sin(a) + v * Math.cos(a)];
}

const axes = (p) => p.map((q, i) => { const r = p[(i + 1) % p.length]; return [-(r[1] - q[1]), r[0] - q[0]]; });
const span = (p, [ax, az]) => { const d = p.map(([x, z]) => x * ax + z * az); return [Math.min(...d), Math.max(...d)]; };
/** Whether two convex outlines overlap by more than `slack` mm (separating axes). */
export function overlaps(a, b, slack = 1) {
  for (const ax of [...axes(a), ...axes(b)]) {
    const len = Math.hypot(ax[0], ax[1]); if (!len) continue;
    const u = [ax[0] / len, ax[1] / len], [a0, a1] = span(a, u), [b0, b1] = span(b, u);
    if (a1 <= b0 + slack || b1 <= a0 + slack) return false;
  }
  return true;
}
/** Whether a point lies inside a convex outline. */
export const inside = (p, pt) => overlaps(p, [pt, [pt[0] + 0.5, pt[1]], [pt[0] + 0.5, pt[1] + 0.5], [pt[0], pt[1] + 0.5]], 0);

/** What crowds each thing used together, on the open ground of `facts`: [{thing, by, on: 'footprint' | <point name>}].
 *  `entryOf(thing)`: its entry (a Map lookup by the map's def → entry), or null. Only solid point things are counted,
 *  as the exporter's kinds say (`form` point, `layer` solid): an area (a lawn, a zone, a lake) is ground, not a thing. */
export function crowded(facts, entryOf) {
  const kind = new Map(facts.kinds.map((k) => [k.ref, k]));
  const solid = (t) => kind.get(t.ref)?.form === 'point' && kind.get(t.ref)?.layer === 'solid';
  const ground = facts.things.filter((t) => t.parent == null && Array.isArray(t.world) && solid(t))
    .map((t) => ({ t, e: entryOf(t) })).filter(({ e }) => e?.geometry?.bounds_mm)
    .map(({ t, e }) => ({ t, e, p: footprint(t.world, e.geometry.bounds_mm, t.scale_ppm) }));
  const out = [];
  for (const a of ground) {
    if (placesForBodies(a.e) < 2) continue;
    const stands = Object.entries(a.e.points ?? {}).filter(([, q]) => q.role === 'stand').map(([n, q]) => [n, pointAt(a.t.world, q.at_mm, a.t.scale_ppm)]);
    for (const b of ground) {
      if (b === a) continue;
      if (overlaps(a.p, b.p)) out.push({ thing: a.t.name, by: b.t.name, on: 'footprint' });
      for (const [n, pt] of stands) if (inside(b.p, pt)) out.push({ thing: a.t.name, by: b.t.name, on: n });
    }
  }
  return out;
}
