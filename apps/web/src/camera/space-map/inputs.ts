// C06 (#5346): the space map's items from public world data. From the stream's nodes (`source.ts` NodeRec: solids,
// field 12; floor surfaces, 14; outlines, 11; lines, 16 and 17; water levels, 18; terrain, 24 and 25; rooms' heights,
// 9; doorways, 22), each node's items in the world frame; or from an old world's SpatialScene, its obstacles. Pure:
// no page state, so the server can build the same map (C24).

import type { NodeRec } from '../../v2-engine/source/source.ts';
import type { SpatialScene } from '../../../../../mars/viewer/engine/spatial/types.ts';
import { TB, tileKey, type Terrain } from './space-map.ts';
import type { Box, Item } from './build.ts';

/** The node fields the map reads (a NodeRec, or a plain copy of one). */
export type MapNode = Pick<NodeRec, 'id' | 'kind' | 'parent' | 'slot' | 'pos' | 'rot' | 'soul' | 'solids' | 'slots' | 'outline' | 'surfaces' | 'line' | 'lineWidth' | 'waterLevel' | 'tileSize' | 'tiles' | 'fields' | 'origin' | 'doorways'>;

type Q4 = [number, number, number, number];
const QS = 2 ** 30, MDEG = Math.PI / 180000;
/** A roof's height over its top room's ceiling (the stream publishes no roof; a gable rises about this much). */
export const ROOF_RISE = 1.5;
/** A doorway's opening where the stream gives it no height, metres. */
export const DOOR_HEIGHT = 2;
/** Kinds whose solids are soft cover (a canopy one sees through in parts), by plain name. */
export const SOFT_KINDS = /(^|[:_-])(tree|woodland|forest|oak|pine|birch|willow|palm|bush|shrub|hedge|canopy|foliage|cypress|maple|fir|spruce)/;

const plain = (k: string) => k.split('@')[0];
const leaf = (k: string) => plain(k).split(':').pop() ?? '';
const isBody = (n: MapNode) => !!n.soul || /:(humanoid|body)$/.test(plain(n.kind));

/** A node's world pose (metres, unit quaternion), or null when a frame is missing or a body holds it. */
export function worldPose(nodes: ReadonlyMap<string, MapNode>, id: string): { p: [number, number, number]; q: Q4 } | null {
  let p: [number, number, number] = [0, 0, 0], q: Q4 = [1, 0, 0, 0];
  for (let n = nodes.get(id), depth = 0; ; depth++) {
    if (!n || !n.pos || !n.rot || depth > 32 || isBody(n)) return null;
    const nq: Q4 = n.rot.every((v) => v === 0) ? [1, 0, 0, 0] : [n.rot[0] / QS, n.rot[1] / QS, n.rot[2] / QS, n.rot[3] / QS];
    const r = rotate(nq, p);
    p = [n.pos[0] + r[0], n.pos[1] + r[1], n.pos[2] + r[2]]; q = mul(nq, q);
    if (n.parent === null) break;
    const slot = n.slot, up = nodes.get(n.parent), s = slot != null ? up?.slots?.find((x) => x[0] === slot) : undefined;
    if (s) p = [p[0] + s[1] * 1000, p[1] + s[2] * 1000, p[2] + s[3] * 1000];
    n = up;
  }
  return { p: [p[0] / 1e6, p[1] / 1e6, p[2] / 1e6], q };
}

export function rotate(q: Q4, v: [number, number, number]): [number, number, number] {
  const [w, x, y, z] = q, [vx, vy, vz] = v;
  const tx = 2 * (y * vz - z * vy), ty = 2 * (z * vx - x * vz), tz = 2 * (x * vy - y * vx);
  return [vx + w * tx + (y * tz - z * ty), vy + w * ty + (z * tx - x * tz), vz + w * tz + (x * ty - y * tx)];
}
export const mul = (a: Q4, b: Q4): Q4 => [a[0] * b[0] - a[1] * b[1] - a[2] * b[2] - a[3] * b[3], a[0] * b[1] + a[1] * b[0] + a[2] * b[3] - a[3] * b[2],
  a[0] * b[2] - a[1] * b[3] + a[2] * b[0] + a[3] * b[1], a[0] * b[3] + a[1] * b[2] - a[2] * b[1] + a[3] * b[0]];
/** The turn about +y of q (three's sense: x turns toward -z). */
const yawOf = (q: Q4) => { const v = rotate(q, [1, 0, 0]); return Math.atan2(-v[2], v[0]); };

/** A ring of `[x, z]` mm in a frame, as world metres (flat pairs). */
function ringOf(pts: number[][], pose: { p: [number, number, number]; q: Q4 } | null): Float64Array {
  const out = new Float64Array(pts.length * 2);
  pts.forEach(([x, z], i) => {
    const w = pose ? rotate(pose.q, [x / 1000, 0, z / 1000]) : [x / 1000, 0, z / 1000];
    out[2 * i] = w[0] + (pose?.p[0] ?? 0); out[2 * i + 1] = w[2] + (pose?.p[2] ?? 0);
  });
  return out;
}

/** The open ground's terrain (fields 24, 25: heights Int32 mm, little-endian, n × n corners per tile), or null. */
export function terrainOf(ground: MapNode | undefined): Terrain | null {
  if (!ground?.tiles?.length || !ground.tileSize) return null;
  const size = ground.tileSize / 1000, tiles = new Map<number, Float32Array>(), max = new Map<number, Float32Array>();
  let n = 0;
  for (const [tx, tz, bytes] of ground.tiles) {
    const count = bytes.byteLength / 4, side = Math.round(Math.sqrt(count));
    if (side * side !== count || side < 2) continue;
    n = side;
    const dv = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength), h = new Float32Array(count);
    for (let i = 0; i < count; i++) h[i] = dv.getInt32(i * 4, true) / 1000;
    // the highest sample of each block, its edges included
    const m = new Float32Array(TB * TB).fill(-Infinity), per = (side - 1) / TB;
    for (let j = 0; j < side; j++) for (let i = 0; i < side; i++) {
      const v = h[j * side + i];
      for (let bj = Math.max(0, Math.ceil(j / per) - 1); bj <= Math.min(TB - 1, Math.floor(j / per)); bj++)
        for (let bi = Math.max(0, Math.ceil(i / per) - 1); bi <= Math.min(TB - 1, Math.floor(i / per)); bi++) if (v > m[bj * TB + bi]) m[bj * TB + bi] = v;
    }
    tiles.set(tileKey(tx, tz), h); max.set(tileKey(tx, tz), m);
  }
  return n ? { size, n, tiles, max } : null;
}

/** One node's items in the world frame (none for a body, a thing in a hand, or a node with nothing solid). */
export function itemsOf(nodes: ReadonlyMap<string, MapNode>, n: MapNode): Item[] {
  if (isBody(n)) return [];
  const out: Item[] = [], kind = leaf(n.kind);
  const needsPose = n.solids?.length || n.surfaces?.length || kind === 'room' || n.doorways?.length;
  const pose = needsPose ? worldPose(nodes, n.id) : null;
  if (needsPose && !pose) return [];
  const shaped = !!(n.line?.length || n.outline?.length) && kind !== 'room';
  if (n.solids?.length && pose) {
    const yaw = yawOf(pose.q), soft = SOFT_KINDS.test(kind);
    for (const s of n.solids) {
      const [cx, cz, hx, hz, ymd, y0, y1, , abs] = s;
      if (!(hx > 0 && hz > 0 && y1 > y0)) continue;
      const c = rotate(pose.q, [cx / 1000, 0, cz / 1000]), rel = shaped && !abs;
      const b: Box = { t: 'box', x: pose.p[0] + c[0], z: pose.p[2] + c[2], hx: hx / 1000, hz: hz / 1000, yaw: yaw + ymd * MDEG, y0: y0 / 1000 + (rel ? 0 : pose.p[1]), y1: y1 / 1000 + (rel ? 0 : pose.p[1]) };
      if (rel) b.rel = true;
      if (soft) b.soft = true;
      out.push(b);
    }
  }
  if (n.surfaces?.length && pose) for (const [y, ring] of n.surfaces) if (ring?.length >= 3) out.push({ t: 'floor', y: y / 1000 + pose.p[1], ring: ringOf(ring, pose) });
  if (kind === 'room' && pose && n.outline && n.outline.length >= 3) {
    const h = Number(n.fields?.[9] ?? 0) / 1000 || 2.6;
    out.push({ t: 'room', id: n.id, ring: ringOf(n.outline, pose), y0: pose.p[1], y1: pose.p[1] + h, roof: pose.p[1] + h + ROOF_RISE });
  }
  // a thing's water (a pond, a river); a place's level (field 18 on a named place) is not water
  if (n.waterLevel !== undefined && kind !== 'room' && kind !== 'place' && kind !== 'floor') {
    if (n.outline && n.outline.length >= 3) out.push({ t: 'water', level: n.waterLevel / 1000, ring: ringOf(n.outline, null) });
    else if (n.line && n.line.length >= 2) out.push({ t: 'water', level: n.waterLevel / 1000, line: ringOf(n.line, null), width: (n.lineWidth ?? 4000) / 1000 });
  }
  if (n.doorways?.length && pose) {
    const yaw = yawOf(pose.q);
    for (const d of n.doorways) {
      const [x, z, ymd, width, height] = d; // [x, z, yaw mdeg, width, height] mm
      const c = rotate(pose.q, [x / 1000, 0, z / 1000]);
      out.push({ t: 'door', x: pose.p[0] + c[0], z: pose.p[2] + c[2], yaw: yaw + ymd * MDEG, width: width / 1000, y: pose.p[1], height: height > 0 ? height / 1000 : DOOR_HEIGHT });
    }
  }
  return out;
}

/** An old world's obstacles as boxes (mars spatial OBB2 turns the other way from three's yaw). */
export function itemsOfScene(scene: Pick<SpatialScene, 'obstacles'>): Item[] {
  const out: Item[] = [];
  for (const o of scene.obstacles) {
    if (o.door === 'pass' || !(o.y1 > o.y0)) continue;
    out.push({ t: 'box', x: o.obb.c[0], z: o.obb.c[1], hx: o.obb.half[0], hz: o.obb.half[1], yaw: -o.obb.yaw, y0: o.y0, y1: o.y1 });
  }
  return out;
}
