// Garments by shape (looks T4): sleeves, hem, legs and feet cut or layered on the kit's parts, leg fit, and skirts.
// Cut by repainting: whole triangles of a part's cloth past a cut become skin (slot and role bytes only) and are pulled
// toward their bone line, so a bare limb is narrower than the cloth was; no triangle is added (a vertex shared with a kept
// triangle is split, so no triangle blends two palette slots). Add by layering: where the base part is already bare, a
// shell over its skin (props.ts `shell`, as gloves do) adds the cloth. Everything stays kit format and merges into the
// existing parts: no draw call, material or texture is added.
import * as THREE from 'three';
import {SLOTS, type Look} from './look.ts';

type Rig = {names: string[]; joints: THREE.Vector3[]; ends: (THREE.Vector3 | null)[]};
const SKIN = 0, SKIN_ROLE = 1, SKIN_ROUGH = 158, SOLE_ROLE = 5, PULL = 0.2;
const CLOTH = 2, DENIM = 3, BOTTOM = SLOTS.indexOf('bottom');
const SIDES = ['L', 'R'] as const;
const isSkinSlot = (s: number) => s === 0 || s === 1;
type Garments = Pick<Look, 'sleeves' | 'hem' | 'legs' | 'feet' | 'legFit' | 'skirt' | 'overshirt'>;
/** Cache-key parts: what changes the top's and the bottom's geometry. */
export const topGarments = (l: Garments) => [l.sleeves, l.hem, l.overshirt];
export const bottomGarments = (l: Garments) => [l.legs, l.legFit, l.skirt, l.hem, l.feet];

function dominant(g: THREE.BufferGeometry, i: number) {
  const J = g.attributes.skinIndex, W = g.attributes.skinWeight; let b = 0, bw = -1;
  for (let k = 0; k < 4; k++) { const w = W.getComponent(i, k); if (w > bw) { bw = w; b = J.getComponent(i, k); } }
  return b;
}
/** A limb chain: its bones, root joint and unit direction (T-pose bind space), and length to its end joint. */
type Chain = {bones: Set<number>; at: THREE.Vector3; dir: THREE.Vector3; len: number; part: number};
function chains(rig: Rig, upper: string, lower: string, end: string): Chain[] {
  return SIDES.map(s => {
    const u = rig.names.indexOf(upper + s), l = rig.names.indexOf(lower + s), e = rig.names.indexOf(end + s);
    const at = rig.joints[u], d = rig.joints[e].clone().sub(at);
    return {bones: new Set([u, l]), at, dir: d.clone().normalize(), len: d.length(), part: rig.joints[l].distanceTo(at)};
  });
}
const along = (c: Chain, p: THREE.Vector3) => p.clone().sub(c.at).dot(c.dir);
/** p moved by `k` (−0.2 pulls 20 % in) of its offset from the chain's line (limbs) or from the vertical axis at `axis` (trunk). */
function scaleFrom(p: THREE.Vector3, k: number, c: Chain | null, axis?: THREE.Vector3) {
  const off = c ? p.clone().sub(c.at).addScaledVector(c.dir, -along(c, p)) : new THREE.Vector3(p.x - axis!.x, 0, p.z - axis!.z);
  p.addScaledVector(off, k);
}

/** What a repaint turns: cloth (not soles unless `soles`) to skin, skin to the given cloth [slot, role], or the given
 *  palette slots to another slot (role and roughness kept: two-tone hair, hair-tone.ts). */
export type Paint = {from: 'cloth'; soles?: boolean} | {from: 'skin'; to: [number, number]} | {from: 'slots'; slots: readonly number[]; to: number};
const SKIN_PAINT: Paint = {from: 'cloth'};
/** Repaint whole triangles that `cut` picks (by centroid and the vertices' dominant bones) from cloth to skin (or skin to
 *  cloth), moving each repainted vertex by `move`. Vertices shared with kept triangles are split, so no triangle blends two
 *  palette slots; no triangle is added. Returns `g` itself when nothing is picked. */
export function repaint(g: THREE.BufferGeometry, cut: (centroid: THREE.Vector3, bones: number[]) => boolean, move: (p: THREE.Vector3, bone: number) => void, paint: Paint = SKIN_PAINT): THREE.BufferGeometry {
  const from = (i: number) => paint.from === 'slots' ? paint.slots.includes(g.attributes.hinfo.getX(i)) : paint.from === 'skin' ? isSkinSlot(g.attributes.hinfo.getX(i)) : !isSkinSlot(g.attributes.hinfo.getX(i)) && (paint.soles || g.attributes.hinfo.getY(i) !== SOLE_ROLE);
  const [slot, role, rough] = paint.from === 'slots' ? [paint.to, -1, -1] : paint.from === 'skin' ? [...paint.to, 230] : [SKIN, SKIN_ROLE, SKIN_ROUGH];
  const P = g.attributes.position, I = g.index!, n = P.count;
  const mark = new Uint8Array(n), cutTri = new Uint8Array(I.count / 3), c = new THREE.Vector3(), v = new THREE.Vector3();
  for (let t = 0; t < I.count; t += 3) {
    const ids = [I.getX(t), I.getX(t + 1), I.getX(t + 2)];
    const yes = ids.every(from) && cut(c.set(0, 0, 0).add(v.fromBufferAttribute(P, ids[0])).add(v.fromBufferAttribute(P, ids[1])).add(v.fromBufferAttribute(P, ids[2])).divideScalar(3), ids.map(i => dominant(g, i)));
    cutTri[t / 3] = yes ? 1 : 0; for (const i of ids) mark[i] |= yes ? 2 : 1;
  }
  const split: number[] = []; for (let i = 0; i < n; i++) if (mark[i] === 3) split.push(i);
  if (!cutTri.some(x => x)) return g;
  const dup = new Map(split.map((i, k) => [i, n + k])), m = n + split.length, out = kitGeometry(m);
  copy(g, out, Array.from({length: n}, (_, i) => i), 0); copy(g, out, split, n);
  const index = new (m < 65536 ? Uint16Array : Uint32Array)(I.count), moved = new Uint8Array(m), OP = out.attributes.position, OH = out.attributes.hinfo;
  for (let t = 0; t < I.count; t++) {
    const i = I.getX(t), j = cutTri[Math.floor(t / 3)] ? dup.get(i) ?? i : i; index[t] = j;
    if (!cutTri[Math.floor(t / 3)] || moved[j]) continue;
    moved[j] = 1; OH.setX(j, slot); if (role >= 0) { OH.setY(j, role); OH.setZ(j, rough); }
    v.fromBufferAttribute(OP, j); move(v, dominant(g, i)); OP.setXYZ(j, v.x, v.y, v.z);
  }
  out.setIndex(new THREE.BufferAttribute(index, 1)); out.userData = {...g.userData, cut: true};
  return out;
}
/** Where each option cuts, in metres along its chain from the root joint (arms: shoulder → wrist; legs: hip → foot). */
const SLEEVE = {long: (c: Chain) => c.len - 0.02, elbow: (c: Chain) => c.part + 0.03, short: (c: Chain) => c.part * 0.5, none: () => 0.03} as const;
const LEG = {long: (c: Chain) => c.len - 0.1, knee: (c: Chain) => c.part + 0.05, shorts: (c: Chain) => c.part * 0.45} as const;

/** A limb cut to `at` (metres along each chain): cloth past it repainted to skin and pulled in; bare skin short of it is the
 *  layer: repainted to the part's cloth and moved 6 mm out (in place of a shell over it, which would add triangles over
 *  skin that is then hidden). */
function limb(g: THREE.BufferGeometry, cs: Chain[], at: (c: Chain) => number, slot: number, role: number): THREE.BufferGeometry {
  const which = (bones: number[]) => cs.find(c => bones.every(b => c.bones.has(b))), chain = (b: number) => cs.find(c => c.bones.has(b));
  const cut = repaint(g, (p, bones) => { const c = which(bones); return !!c && along(c, p) > at(c); }, (p, b) => { const c = chain(b); if (c) scaleFrom(p, -PULL, c); });
  return repaint(cut, (p, bones) => { const c = which(bones); return !!c && along(c, p) < at(c); }, (p, b) => { const c = chain(b); if (c) outward(p, 0.006, c); }, {from: 'skin', to: [slot, role]});
}
/** p moved `d` metres away from the chain's line. */
function outward(p: THREE.Vector3, d: number, c: Chain) { const off = p.clone().sub(c.at).addScaledVector(c.dir, -along(c, p)), r = off.length(); if (r > 1e-6) p.addScaledVector(off, d / r); }
/** A copy without the triangles `hide` picks by centroid (what a skirt or tunic covers: they would never be seen). */
function without(g: THREE.BufferGeometry, hide: (centroid: THREE.Vector3, bones: number[]) => boolean) {
  const P = g.attributes.position, I = g.index!, keep: number[] = [], c = new THREE.Vector3(), v = new THREE.Vector3();
  for (let t = 0; t < I.count; t += 3) { const ids = [I.getX(t), I.getX(t + 1), I.getX(t + 2)];
    c.set(0, 0, 0); for (const i of ids) c.add(v.fromBufferAttribute(P, i)); c.divideScalar(3);
    if (!hide(c, ids.map(i => dominant(g, i)))) keep.push(...ids); }
  const out = g.clone(); out.setIndex(keep); return out;
}
/** An empty kit-format geometry of `n` vertices (position f32, normal i8n, skinIndex u8, skinWeight u8n, hinfo u8: compose.ts mergeParts). */
function kitGeometry(n: number) {
  const out = new THREE.BufferGeometry();
  for (const [name, T, size, norm] of [['position', Float32Array, 3, false], ['normal', Int8Array, 3, true], ['skinIndex', Uint8Array, 4, false], ['skinWeight', Uint8Array, 4, true], ['hinfo', Uint8Array, 4, false]] as const)
    out.setAttribute(name, new THREE.BufferAttribute(new T(n * size), size, norm));
  return out;
}
/** Copy vertices `ids` of `g` into `out` from vertex `at` on (component-wise, so any stored format converts). */
function copy(g: THREE.BufferGeometry, out: THREE.BufferGeometry, ids: number[], at: number) {
  for (const name of ['position', 'normal', 'skinIndex', 'skinWeight', 'hinfo']) { const a = g.getAttribute(name), b = out.getAttribute(name) as THREE.BufferAttribute;
    ids.forEach((i, k) => { for (let c = 0; c < b.itemSize; c++) b.setComponent(at + k, c, a.getComponent(i, c)); }); }
}
function merge(geos: THREE.BufferGeometry[]) {
  const n = geos.reduce((a, g) => a + g.attributes.position.count, 0), out = kitGeometry(n); let o = 0;
  for (const g of geos) { const c = g.attributes.position.count; copy(g, out, Array.from({length: c}, (_, i) => i), o); o += c; }
  const idx: number[] = []; let base = 0; for (const g of geos) { for (let i = 0; i < g.index!.count; i++) idx.push(g.index!.getX(i) + base); base += g.attributes.position.count; }
  out.setIndex(idx); out.userData = {...geos[0].userData}; return out;
}
/** The most common cloth role and slot of a part (a layer over its bare skin wears the part's own cloth). */
function clothOf(g: THREE.BufferGeometry, fallback: number): [number, number] {
  const H = g.attributes.hinfo, count = new Map<number, number>();
  for (let i = 0; i < H.count; i++) if (!isSkinSlot(H.getX(i)) && (H.getY(i) === CLOTH || H.getY(i) === DENIM)) { const k = H.getX(i) * 16 + H.getY(i); count.set(k, (count.get(k) ?? 0) + 1); }
  const best = [...count].sort((a, b) => b[1] - a[1])[0]?.[0] ?? fallback * 16 + CLOTH; return [best >> 4, best & 15];
}

/** The top cut or layered: sleeves (arms) and a cropped hem (the torso bared from a little below the chest to the waist). */
export function dressTop(top: THREE.BufferGeometry, look: Garments, rig: Rig, chestY: number): THREE.BufferGeometry {
  let g = top;
  if (look.sleeves !== 'auto') { const [slot, role] = clothOf(top, SLOTS.indexOf('top1')); g = limb(g, chains(rig, 'UpperArm', 'LowerArm', 'Wrist'), SLEEVE[look.sleeves], slot, role); }
  if (look.hem === 'crop') {
    const trunk = new Set(['Body', 'Hips', 'Abdomen', 'Torso', 'Chest'].map(n => rig.names.indexOf(n))), axis = rig.joints[rig.names.indexOf('Hips')];
    g = repaint(g, (p, bones) => bones.every(b => trunk.has(b)) && p.y < chestY - 0.09, p => scaleFrom(p, -0.12, null, axis));
  }
  if (look.overshirt === 'open') g = openOvershirt(g, rig);
  return g;
}
/** Looks T7 overshirt: an open shirt or cardigan over the top, in top2: the top's top1 cloth repainted into top2 except a
 *  front strip OPEN_HALF × 2 wide down the middle, where the top under it shows. No triangle is added. */
const OPEN_HALF = 0.07, TOP1 = SLOTS.indexOf('top1'), TOP2 = SLOTS.indexOf('top2');
function openOvershirt(g: THREE.BufferGeometry, rig: Rig) {
  const z = rig.joints[rig.names.indexOf('Chest')].z;
  return repaint(g, p => !(Math.abs(p.x) < OPEN_HALF && p.z > z), () => {}, {from: 'slots', slots: [TOP1], to: TOP2});
}

/** The convex hull of 2D points (monotone chain), counter-clockwise. */
function convexHull(pts: [number, number][]): [number, number][] {
  if (pts.length < 3) return pts.slice();
  const p = pts.slice().sort((a, b) => a[0] - b[0] || a[1] - b[1]), cross = (o: number[], a: number[], b: number[]) => (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
  const lower: [number, number][] = [], upper: [number, number][] = [];
  for (const q of p) { while (lower.length >= 2 && cross(lower[lower.length - 2], lower[lower.length - 1], q) <= 0) lower.pop(); lower.push(q); }
  for (let i = p.length - 1; i >= 0; i--) { const q = p[i]; while (upper.length >= 2 && cross(upper[upper.length - 2], upper[upper.length - 1], q) <= 0) upper.pop(); upper.push(q); }
  return lower.slice(0, -1).concat(upper.slice(0, -1));
}
/** The bottom cut, layered and fitted: legs and leg fit (a skirt or a tunic's hem goes on after shaping: withHems). */
export function dressBottom(bottom: THREE.BufferGeometry, look: Garments, rig: Rig): THREE.BufferGeometry {
  let g = bottom; const legs = chains(rig, 'UpperLeg', 'LowerLeg', 'Foot');
  if (look.legs !== 'auto') { const [slot, role] = clothOf(bottom, BOTTOM); g = limb(g, legs, LEG[look.legs], slot, role); }
  if (look.legFit !== 'regular') g = legFit(g, legs, look.legFit);
  return g;
}
/** True when the look wears a garment hanging from the waist to a hem (withHems). */
export const hasHem = (look: Garments) => look.skirt !== 'none' || look.hem === 'tunic';
/** Garments hanging from the waist to a hem: a skirt, and a tunic's hem (a short skirt in the top's colour: a shell over the
 *  trouser legs read as shorts). Built on the body as shaped (weight, hips, build), so each meets the body at the waist and
 *  follows the hips for every body; each drops the bottom's triangles it covers (hips and thighs from the waist ring to 6 cm
 *  above its hem), so it costs little or nothing. */
export function withHems(bottom: THREE.BufferGeometry, top: THREE.BufferGeometry, look: Garments, rig: Rig, hipsY: number): THREE.BufferGeometry {
  if (!hasHem(look)) return bottom;
  const body = bodyPoints(bottom, top, rig), extra: THREE.BufferGeometry[] = [], under = new Set(['Hips', 'Abdomen', 'UpperLegL', 'UpperLegR'].map(n => rig.names.indexOf(n)));
  let g = bottom;
  for (const [kind, slot, out] of [[look.skirt, BOTTOM, 0], [look.hem === 'tunic' ? 'tunic' : 'none', SLOTS.indexOf('top1'), 0.012]] as const) {
    if (kind === 'none') continue; const s = skirt(body, rig, kind, hipsY, slot, out), top = hipsY + 0.09, end = s.userData.end as number;
    g = without(g, (p, bones) => bones.every(b => under.has(b)) && p.y < top && p.y > end + 0.06); extra.push(s);
  }
  return merge([g, ...extra]);
}
/** The body a hem hangs over, as xyz triples along its triangles' edges (at most 2 cm apart, so a band of heights finds
 *  the body's outline even where the kit's vertices are sparse): the bottom, and the top's cloth and skin on the trunk and
 *  thighs (not its arms, nor props such as a bag at the hip). */
function bodyPoints(bottom: THREE.BufferGeometry, top: THREE.BufferGeometry, rig: Rig): number[] {
  const trunk = new Set(['Body', 'Hips', 'Abdomen', 'Torso', 'Chest', 'UpperLegL', 'UpperLegR'].map(n => rig.names.indexOf(n)));
  const worn = new Set([SKIN, SKIN_ROLE, SLOTS.indexOf('top1'), SLOTS.indexOf('top2')]), out: number[] = [], a = new THREE.Vector3(), b = new THREE.Vector3();
  for (const [g, all] of [[bottom, true], [top, false]] as const) { const P = g.attributes.position, H = g.attributes.hinfo, I = g.index!;
    const keep = (i: number) => all || (worn.has(H.getX(i)) && trunk.has(dominant(g, i)));
    for (let t = 0; t < I.count; t += 3) for (let e = 0; e < 3; e++) { const i = I.getX(t + e), j = I.getX(t + (e + 1) % 3); if (!keep(i) || !keep(j)) continue;
      a.fromBufferAttribute(P, i); b.fromBufferAttribute(P, j); const n = Math.max(1, Math.ceil(a.distanceTo(b) / 0.02));
      for (let k = 0; k < n; k++) out.push(a.x + (b.x - a.x) * k / n, a.y + (b.y - a.y) * k / n, a.z + (b.z - a.z) * k / n); } }
  return out;
}
/** Leg fit: cloth leg vertices moved off the hip–foot line, slim narrower, wide widening toward the ankle. */
function legFit(g: THREE.BufferGeometry, legs: Chain[], fit: 'slim' | 'wide') {
  const out = g.clone(), P = out.attributes.position, H = out.attributes.hinfo, p = new THREE.Vector3();
  out.setAttribute('position', P.clone()); const Q = out.attributes.position;
  for (let i = 0; i < Q.count; i++) {
    if (isSkinSlot(H.getX(i))) continue; const b = dominant(g, i), c = legs.find(c => c.bones.has(b)); if (!c) continue;
    p.fromBufferAttribute(Q, i); const t = Math.min(1, Math.max(0, along(c, p) / c.len));
    scaleFrom(p, fit === 'wide' ? 0.08 + 0.6 * t * t : -0.1 * (0.3 + 0.7 * t), c); Q.setXYZ(i, p.x, p.y, p.z);
  }
  return out;
}

/** Feet: bare repaints the shoe (upper and sole) to skin, pulled in 20 % (a boot's shaft becomes the calf: lowering it would open
 *  a gap the calf repair fills with up to 384 triangles); sandals keep the sole and a strap band in the shoe colour. */
export function dressShoes(shoes: THREE.BufferGeometry, feet: Look['feet'], rig: Rig): THREE.BufferGeometry {
  if (feet === 'shoes') return shoes;
  const P = shoes.attributes.position; let floor = Infinity; for (let i = 0; i < P.count; i++) floor = Math.min(floor, P.getY(i));
  const foot = new Set(SIDES.map(s => rig.names.indexOf('Foot' + s))), legs = chains(rig, 'UpperLeg', 'LowerLeg', 'Foot');
  const strap = (p: THREE.Vector3) => feet === 'sandals' && p.y > floor + 0.03 && p.y < floor + 0.055 && p.z > 0.09;
  return repaint(shoes, p => !strap(p), (p, b) => { const c = legs.find(c => c.bones.has(b)); if (c && !foot.has(b) && p.y > floor + 0.02) scaleFrom(p, -PULL, c); }, {from: 'cloth', soles: feet === 'bare'});
}

/** A skirt (or any hem hung from the waist): a 16-sided frustum from the waist to its length over the shaped body. Each
 *  of its 16 directions takes the body's own reach there: the top ring sits on the waist (HEM_SNUG), each lower ring clears
 *  the body between it and the ring above (HEM_CLEAR) and below the hips flares out by HEM_FLARE per metre, so it follows the
 *  hips and belly instead of a box around them. Top ring on Hips; lower rings blend Hips with each side's UpperLeg (below
 *  the knee toward LowerLeg) by direction, so it swings with the stride and turns smoothly from one leg to the other. */
const SKIRT_END = {tunic: (_k: number, h: number) => h - 0.17, mini: (k: number, h: number) => h - 0.27 + 0 * k, knee: (k: number) => k - 0.04, midi: (k: number) => k - 0.2, maxi: (_k: number, _h: number, f: number) => f + 0.09} as const;
const HEM_SHIN = 0.1, HEM_SNUG = 0.008, HEM_CLEAR = 0.02, HEM_BACK = 0.006, HEM_LAP = 0.01, HEM_FOLD = 0.06, HEM_FLARE = 0.1, HEM_BEND = 0.03, HEM_SIDES = 2;
export function skirt(body: number[], rig: Rig, kind: keyof typeof SKIRT_END, hipsY: number, slot: number, out = 0): THREE.BufferGeometry {
  const N = 16, idx = (n: string) => rig.names.indexOf(n), knee = rig.joints[idx('LowerLegL')].y, foot = 0.023, waist = hipsY + 0.1;
  const legY = rig.joints[idx('UpperLegL')].y, end = SKIRT_END[kind](knee, hipsY, foot), rings = Math.max(2, Math.round((waist - end) / 0.16) + 1), cz = rig.joints[idx('Hips')].z;
  // ring heights: even steps, except that a hem past the knee puts one ring at the knee's height (the same count), where the
  // hem turns from the thighs to the shins: no ring then spans the knee, so its bend cannot push it through
  const across = end < knee - 0.05 && rings > 2, s1 = across ? Math.min(rings - 2, Math.max(1, Math.round((rings - 1) * (waist - knee) / (waist - end)))) : rings - 1;
  const ys = Array.from({length: rings}, (_, r) => !across ? waist - (waist - end) * r / (rings - 1) : r <= s1 ? waist - (waist - knee) * r / s1 : knee - (knee - end) * (r - s1) / (rings - 1 - s1));
  /** The body's reach from the hips' axis in each direction over heights lo..hi: where a ray that way leaves the outline
   *  around it there (its convex hull), so between the legs the hem bridges them as cloth does, rather than standing out;
   *  unhulled (the waist, which a waistband follows closely), the farthest point in each direction's sector. */
  const sectors = (pts: [number, number][]) => {
    const r = new Array<number>(N).fill(0);
    for (const [x, z] of pts) { const k = ((Math.round(Math.atan2(x, z) / (Math.PI * 2) * N) % N) + N) % N; r[k] = Math.max(r[k], Math.hypot(x, z)); }
    for (let pass = 0; pass < N && r.includes(0); pass++) { const was = r.slice(); for (let k = 0; k < N; k++) if (!was[k]) r[k] = Math.max(was[(k + 1) % N], was[(k + N - 1) % N]); }
    return r;
  };
  const reach = (lo: number, hi: number, hulled = true) => {
    const pts: [number, number][] = [];
    for (let i = 0; i < body.length; i += 3) { const y = body[i + 1]; if (y >= lo && y <= hi) pts.push([body[i], body[i + 2] - cz]); }
    if (!hulled) return sectors(pts);
    const hull = convexHull(pts);
    return Array.from({length: N}, (_, k) => { const dx = Math.sin(k / N * Math.PI * 2), dz = Math.cos(k / N * Math.PI * 2); let best = 0;
      for (let e = 0; e < hull.length; e++) { const [px, pz] = hull[e], [qx, qz] = hull[(e + 1) % hull.length], ex = qx - px, ez = qz - pz, den = dx * ez - dz * ex;
        if (Math.abs(den) < 1e-9) continue; const t = (px * ez - pz * ex) / den, u = (px * dz - pz * dx) / den; if (t > best && u >= 0 && u <= 1) best = t; }
      return best || Math.max(0, ...pts.map(([x, z]) => x * dx + z * dz)); });
  };
  const knees = across ? reach(knee - HEM_SHIN, knee + HEM_SHIN) : [];
  const pos: number[] = [], si: number[] = [], sw: number[] = [], info: number[] = [], index: number[] = [];
  let prev: number[] = [];
  for (let r = 0; r < rings; r++) {
    const y = ys[r], step = r ? ys[r - 1] - y : 0, band = r ? reach(y, y + step) : reach(waist - 0.02, waist + 0.02, false), own = reach(y - 0.02, y + 0.02);
    // below the hips the hem follows the thighs (seated, the lap lies on them, the back is sat on: not a hoop; standing,
    // the hands hang outside its sides); below the knee it follows the shins and the front and sides flare out from the
    // knee, while the back follows the calves (seated, it falls from the knees and hangs behind them, not through the seat)
    const rad = band.map((b, k) => { if (!r) return b + HEM_SNUG + out; const c = Math.cos(k / N * Math.PI * 2);
      if (y >= hipsY) return Math.max(b + HEM_CLEAR + out, prev[k]);
      if (across && r === s1) return knees[k] + HEM_CLEAR + HEM_BEND + out; // the knee's ring clears the knee as it bends (a stride, a step)
      if (c < -0.5) return (own[k] || b) + HEM_BACK + out; // the back at its own height: seated, it lies under the thigh, not below it
      return y < knee ? b + HEM_CLEAR + out + HEM_FLARE * (knee - y) : b + (c > 0.5 ? HEM_LAP : HEM_CLEAR) + out; });
    prev = rad;
    const t0 = Math.min(1, Math.max(0, (waist - y) / (waist - knee))), u = Math.min(1, Math.max(0, (knee - y) / HEM_SHIN)); // below the knee the hem goes with the shins: seated, it falls from the knees
    for (let k = 0; k < N; k++) {
      const a = k / N * Math.PI * 2, x = Math.sin(a) * rad[k], z = cz + Math.cos(a) * rad[k], sL = 0.5 + 0.5 * Math.max(-1, Math.min(1, HEM_SIDES * Math.sin(a))); // each side follows its own leg, the front and back halfway between, with no fold where they meet
      pos.push(x, y, z);
      // the rear half is the buttocks' (Hips) down to the hip joint, then the thighs' within HEM_FOLD (fully at the back,
      // blending to the front's rule at the sides): seated, it lies under them on the seat, not left hanging below it
      const back = Math.min(1, Math.max(0, -2 * Math.cos(a))), t = back * Math.min(1, Math.max(0, (hipsY - y) / HEM_FOLD)) + (1 - back) * t0;
      const w: [number, number][] = u > 0 ? [[idx('UpperLegL'), sL * (1 - u)], [idx('UpperLegR'), (1 - sL) * (1 - u)], [idx('LowerLegL'), sL * u], [idx('LowerLegR'), (1 - sL) * u]]
        : [[idx('Hips'), 1 - t], [idx('UpperLegL'), t * sL], [idx('UpperLegR'), t * (1 - sL)], [0, 0]];
      const q = w.map(([, v]) => Math.round(v * 255)); q[q.indexOf(Math.max(...q))] += 255 - q.reduce((s, v) => s + v, 0);
      si.push(...w.map(([b]) => b)); sw.push(...q); info.push(slot, CLOTH, 230, 0);
    }
    if (r) for (let k = 0; k < N; k++) { const a = (r - 1) * N + k, b = r * N + k, a1 = (r - 1) * N + (k + 1) % N, b1 = r * N + (k + 1) % N; index.push(a, b, a1, a1, b, b1); }
  }
  const g = new THREE.BufferGeometry(); g.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3)); g.setIndex(index); g.computeVertexNormals();
  const nr = g.attributes.normal, nq = new Int8Array(nr.count * 3); for (let i = 0; i < nq.length; i++) nq[i] = Math.round((nr.array as Float32Array)[i] * 127);
  g.setAttribute('normal', new THREE.BufferAttribute(nq, 3, true)); g.setAttribute('skinIndex', new THREE.Uint8BufferAttribute(si, 4));
  g.setAttribute('skinWeight', new THREE.Uint8BufferAttribute(sw, 4, true)); g.setAttribute('hinfo', new THREE.Uint8BufferAttribute(info, 4));
  g.userData.end = end; return g;
}
