// Hairstyles from recipes (looks T3): each style is one line of a recipe table, built in code from a few pieces fitted to the
// face part and the frame, and emitted in kit format (position f32, normal i8n, skinIndex u8, skinWeight u8n, hinfo u8;
// palette slot `hair`, role hair) so it merges into the head part and still draws once. The kit's own hairstyles stay.
//
// Pieces (this file): the cap (a lat/long ellipsoid shrink-wrapped onto the face part, cut by a hairline), the fringe (full,
// side, curtain) and the texture (applyTexture: straight, wavy, curly, coily; run on every hair piece after it is made).
// A second table (hair-long.ts: fall, knots, locs) plugs in through `HairTable`; its recipes name the same hairline and
// fringe presets and its builder receives the same HairFit.
//
// HairFit, what every piece builder is given (all positions in kit/bind space, metres; the body faces +z, +x is its left):
//   head      HeadFit: the face part's landmarks (cz, rx, rz, top, eye, eyeX, templeX)
//   face      the face part's geometry (the shrink-wrap target)
//   centre    the skull ellipsoid's centre (Vector3); radii its semi-axes (Vector3: x across, y up, z front-back)
//   eyeY      the eye line's height
//   shell     true when the face part has no back of the skull (the women's pack and `soft`/`pierced`): the cap closes it
//   bones     bone indices {head, neck, chest}
//   joints    rest joints {head, neck, chest, shoulderL, shoulderR} ([x, y, z])
//   back      the top part's back landmark (z of the garment's back, for a fall that lies on it)
//   hairline  the resolved Hairline (heights above the eye line at front, temple, side, nape; optional shaved side)
//   texture   the look's texture and its factors {id, volume, length}
//   seed      a stable number per style (noise)
//   hat       true when a hat (or a face's own headgear) covers the top of the head
//   lineY(phi)          the hairline's height at azimuth phi (0 = front, +pi/2 = the body's left, ±pi = back)
//   dir(theta, phi)     the unit ray from the centre through the ellipsoid point at polar theta (0 = crown), azimuth phi
//   polarAt(y)          the polar angle at which the ellipsoid reaches height y
//   wrap(d, offset)     the outermost face-skin point along ray d from the centre, pushed out by offset; the ellipsoid
//                       point (plus offset) where the ray misses the face part
import * as THREE from 'three';
import {SLOTS, type Look} from './look.ts';
import type {HeadFit} from './props.ts';

export const HAIR_TEXTURES = ['straight', 'wavy', 'curly', 'coily'] as const;
export type HairTexture = typeof HAIR_TEXTURES[number];
/** Per texture: displacement noise (frequency 1/m, amplitude m, wave or noise), volume factor and drawn length factor. */
export const TEXTURE: Readonly<Record<HairTexture, {volume: number; length: number; amp: number; freq: number; wave: boolean}>> = {
  straight: {volume: 1, length: 1, amp: 0, freq: 0, wave: false},
  wavy: {volume: 1.05, length: 1, amp: 0.006, freq: 38, wave: true},
  curly: {volume: 1.15, length: 1, amp: 0.008, freq: 48, wave: false},
  coily: {volume: 1.35, length: 0.7, amp: 0.012, freq: 62, wave: false},
};

export type HairlineName = 'full' | 'high' | 'receding' | 'side-shave' | 'buzz';
/** Heights above the eye line (m) where the hair stops: front centre, temples, above the ears, nape; `shaved` lifts the
 *  body's left side (temple to behind the ear) to that height. */
export type Hairline = {front: number; temple: number; side: number; nape: number; shaved?: number};
export const HAIRLINES: Readonly<Record<HairlineName, Hairline>> = {
  full: {front: 0.072, temple: 0.06, side: 0.012, nape: -0.075},
  high: {front: 0.09, temple: 0.08, side: 0.02, nape: -0.06},
  receding: {front: 0.088, temple: 0.112, side: 0.012, nape: -0.07},
  'side-shave': {front: 0.072, temple: 0.06, side: 0.012, nape: -0.075, shaved: 0.085},
  buzz: {front: 0.07, temple: 0.058, side: 0.008, nape: -0.06},
};
export type FringeName = 'full' | 'side' | 'curtain';

/** One style: a hairline, a cap (thickness and where it is fuller), an optional fringe and the style's own texture (used when
 *  the look's texture is straight, the default). */
export type Recipe = {
  hairline: HairlineName;
  /** thick: m over the skin; top: extra at the crown; front: extra at the front top (a quiff); side: extra (negative = tighter)
   *  on the sides and back; drop: m the rim hangs below the hairline at sides and back (volume over the ears); jag: m the rim's
   *  teeth hang; ridges: rows running front to back (cornrows); rows/cols: grid cells */
  cap: {thick: number; top?: number; front?: number; side?: number; drop?: number; jag?: number; part?: number; ridges?: boolean; spikes?: number; rows?: number; cols?: number};
  fringe?: FringeName;
  texture?: HairTexture;
  /** Locks over the cap (locksPiece): tapered blades rooted in the cap, laid along a direction field. */
  locks?: Locks;
};
/** flow: where the locks point (up: to the crown, standing out like gelled spikes; back: over the crown to the nape; mess:
 *  every lock its own way; part: away from a side part on the body's left); rows/cols: the grid of roots (cols at the widest
 *  row); len, width (m); lift: how far the tip stands off the cap, as a share of len; reach: share of the way from the crown
 *  to the hairline the roots cover; arc: roots only within this azimuth of the front (default all round); front: extra len and
 *  lift at the front top (a quiff's lift); jitter: 0..1 randomness. A part leaves its line free of roots (a visible parting). */
export type Locks = {flow: 'up' | 'back' | 'mess' | 'part'; rows: number; cols: number; len: number; width: number; lift: number; reach: number; front?: number; jitter?: number; arc?: number};
export const HAIR_STYLES: Readonly<Record<string, Recipe>> = {
  crop: {hairline: 'full', cap: {thick: 0.012, top: 0.01, front: 0.008, side: -0.004, jag: 0.014, spikes: 0.008, cols: 24}},
  buzz: {hairline: 'buzz', cap: {thick: 0.0065, side: -0.0012}},
  receding: {hairline: 'receding', cap: {thick: 0.01, top: 0.004, side: -0.005, jag: 0.006}},
  'side-shave': {hairline: 'side-shave', cap: {thick: 0.016, top: 0.01, front: 0.008, jag: 0.01}, fringe: 'side'},
  pixie: {hairline: 'full', cap: {thick: 0.012, top: 0.008, side: -0.003, jag: 0.012, spikes: 0.005, cols: 24}, fringe: 'side'},
  'textured-top': {hairline: 'high', cap: {thick: 0.01, top: 0.02, front: 0.022, side: -0.007, jag: 0.01, spikes: 0.012, cols: 24}},
  'slick-back': {hairline: 'high', cap: {thick: 0.012, top: 0.012, front: 0.012, side: -0.002}},
  'curly-top': {hairline: 'full', cap: {thick: 0.016, top: 0.024, front: 0.014, side: -0.011, jag: 0.008, rows: 14, cols: 28}, texture: 'curly'},
  halo: {hairline: 'full', cap: {thick: 0.055, top: 0.02, front: -0.02, side: 0.025, drop: 0.11, jag: 0.02, rows: 16, cols: 30}, texture: 'curly'},
  afro: {hairline: 'full', cap: {thick: 0.045, top: 0.025, front: -0.03, side: 0.004, drop: 0.035, rows: 16, cols: 30}, texture: 'coily'},
  cornrows: {hairline: 'full', cap: {thick: 0.004, ridges: true, cols: 28}},
  shaved: {hairline: 'buzz', cap: {thick: 0.003}},
  // Gene's review (short men's styles): spiky, tousled, quiff and side part, each a short cap under locks
  spiky: {hairline: 'full', cap: {thick: 0.01, top: 0.008, side: -0.004, jag: 0.008, cols: 24}, locks: {flow: 'up', rows: 4, cols: 13, len: 0.036, width: 0.032, lift: 0.6, reach: 0.72, front: 0.35, jitter: 0.35}},
  tousled: {hairline: 'full', cap: {thick: 0.012, top: 0.012, front: 0.006, side: -0.003, jag: 0.012, cols: 24}, locks: {flow: 'mess', rows: 5, cols: 13, len: 0.06, width: 0.038, lift: 0.25, reach: 0.9, front: 0.2, jitter: 1}},
  quiff: {hairline: 'full', cap: {thick: 0.01, top: 0.014, front: 0.042, side: -0.004, jag: 0.006, cols: 24}, locks: {flow: 'back', rows: 4, cols: 13, len: 0.08, width: 0.05, lift: 0.08, reach: 0.95, front: 0.7, jitter: 0.05, arc: 0.7}},
  'side-part': {hairline: 'full', cap: {thick: 0.011, top: 0.008, front: 0.006, side: -0.003, jag: 0.004, cols: 24, part: 0.5}, locks: {flow: 'part', rows: 3, cols: 12, len: 0.08, width: 0.052, lift: 0, reach: 0.8, front: 0.2, jitter: 0, arc: 1.4}},
};
/** One line per style for the agents' catalogue (T6). */
export const HAIR_DESCRIPTIONS: Readonly<Record<string, string>> = {
  crop: 'short messy crop, a little longer on top',
  buzz: 'buzz cut, very short all over',
  receding: 'receding hairline with short sides',
  'side-shave': 'one side shaved, the rest swept over',
  pixie: 'pixie cut with a side-swept fringe',
  'textured-top': 'short textured top, short sides',
  'slick-back': 'slicked back from a high hairline',
  'curly-top': 'curly on top, short sides',
  halo: 'big curly volume all round',
  afro: 'afro, round and coily',
  cornrows: 'cornrows, close rows front to back',
  shaved: 'shaved head, just a shadow of hair',
  spiky: 'short spiky hair, gelled tufts pointing up and out',
  tousled: 'messy short hair, a few centimetres, tousled every way with volume on top',
  quiff: 'quiff: short sides, the front swept up and back',
  'side-part': 'classic short cut combed over from a side part',
};

/** Kit hairstyles whose mesh carries a piece the style is not (Gene's review: the kit's `short` hangs a low ponytail behind
 *  the head, so every short-haired person read as tied back): at load, each connected piece of the style that reaches
 *  farther back than `behind` (z, kit space; the body faces +z) and lies wholly below `below` (y) is dropped. The rest of the
 *  style already covers the back of the skull down to the nape, so no hole opens. */
export const KIT_HAIR_TRIM: Readonly<Record<string, {behind: number; below: number}>> = {
  short: {behind: -0.11, below: 1.7},
};
/** A kit hair part without its trimmed pieces (KIT_HAIR_TRIM); the part itself when the style has none. */
export function trimKitHair(id: string, geo: THREE.BufferGeometry): THREE.BufferGeometry {
  const cut = KIT_HAIR_TRIM[id]; if (!cut || !geo.index) return geo;
  const P = geo.attributes.position, I = geo.index, root = new Map<string, string>();
  const key = (i: number) => `${Math.round(P.getX(i) * 1e4)},${Math.round(P.getY(i) * 1e4)},${Math.round(P.getZ(i) * 1e4)}`;
  const find = (k: string): string => { let r = k; while (root.get(r) !== r) r = root.get(r)!; root.set(k, r); return r; };
  for (let i = 0; i < P.count; i++) { const k = key(i); if (!root.has(k)) root.set(k, k); }
  for (let t = 0; t < I.count; t += 3) { const a = find(key(I.getX(t))); for (const j of [1, 2]) { const b = find(key(I.getX(t + j))); if (a !== b) root.set(b, a); } }
  const box = new Map<string, {minZ: number; maxY: number}>();
  for (let i = 0; i < P.count; i++) { const r = find(key(i)), b = box.get(r) ?? {minZ: Infinity, maxY: -Infinity}; b.minZ = Math.min(b.minZ, P.getZ(i)); b.maxY = Math.max(b.maxY, P.getY(i)); box.set(r, b); }
  const keep: number[] = [];
  for (let t = 0; t < I.count; t += 3) { const b = box.get(find(key(I.getX(t))))!; if (!(b.minZ < cut.behind && b.maxY < cut.below)) keep.push(I.getX(t), I.getX(t + 1), I.getX(t + 2)); }
  const out = geo.clone(); out.setIndex(keep); return out;
}

export type HairFit = {
  head: HeadFit; face: THREE.BufferGeometry; centre: THREE.Vector3; radii: THREE.Vector3; eyeY: number; shell: boolean;
  bones: {head: number; neck: number; chest: number};
  joints: Record<'head' | 'neck' | 'chest' | 'shoulderL' | 'shoulderR', [number, number, number]>;
  back: number; hairline: Hairline; texture: {id: HairTexture; volume: number; length: number}; seed: number; hat: boolean;
  lineY(phi: number): number; dir(theta: number, phi: number): THREE.Vector3; polarAt(y: number): number; wrap(d: THREE.Vector3, offset: number): THREE.Vector3;
};
/** What compose.ts knows of the frame (kit.json frames[frame]) and the top part. */
export type HairRig = {bones: HairFit['bones']; joints: HairFit['joints']; back: number};
/** A second recipe table (hair-long.ts) and its piece builder; its styles may name a hairline and a fringe of this file. The
 *  builder is given the cap already made for the style (empty under a hat), to fit its pieces around it. */
export type HairTable = {styles: Readonly<Record<string, {hairline?: HairlineName; fringe?: FringeName; texture?: HairTexture}>>; pieces: (id: string, fit: HairFit, cap: THREE.BufferGeometry[]) => THREE.BufferGeometry[]};

const HAIR_SLOT = SLOTS.indexOf('hair'), SKIN_SLOT = SLOTS.indexOf('skin'), ROLE_HAIR = 6, ROUGH = 0.58;
const SKIN_ROLE = 0;
/** True for a recipe style (this table or the second one). */
export const isRecipeHair = (id: string, extra?: HairTable) => Object.hasOwn(HAIR_STYLES, id) || !!extra && Object.hasOwn(extra.styles, id);

const lerp = (a: number, b: number, t: number) => a + (b - a) * t;
const smooth = (t: number) => t * t * (3 - 2 * t);
/** Azimuth keys of the hairline: front 0, temple ±0.62, above the ear ±pi/2, nape ±pi. */
function lineAt(h: Hairline, phi: number) {
  const a = Math.abs(phi), keys: [number, number][] = [[0, h.front], [0.62, h.temple], [Math.PI / 2, h.side], [2.3, h.side * 0.4 + h.nape * 0.6], [Math.PI, h.nape]];
  let y = h.nape;
  for (let i = 1; i < keys.length; i++) if (a <= keys[i][0]) { const [a0, y0] = keys[i - 1], [a1, y1] = keys[i]; y = lerp(y0, y1, smooth((a - a0) / (a1 - a0))); break; }
  if (h.shaved !== undefined && phi > 0.45 && phi < 2.7) { const w = Math.sin(Math.PI * (phi - 0.45) / 2.25); y = Math.max(y, lerp(y, h.shaved, Math.min(1, w * 1.6))); }
  return y;
}

/** The face part's skin triangles on the head bone, for the shrink-wrap rays. */
function skinTriangles(face: THREE.BufferGeometry, headBone: number): Float32Array {
  const P = face.attributes.position, H = face.attributes.hinfo, J = face.attributes.skinIndex, W = face.attributes.skinWeight, I = face.index!, out: number[] = [];
  const onHead = (i: number) => { let best = -1, bw = -1; for (let k = 0; k < 4; k++) { const w = W.getComponent(i, k); if (w > bw) { bw = w; best = J.getComponent(i, k); } } return best === headBone; };
  for (let t = 0; t < I.count; t += 3) {
    const v = [I.getX(t), I.getX(t + 1), I.getX(t + 2)];
    if (!v.every(i => (H.getX(i) === 0 || H.getX(i) === 1) && onHead(i))) continue;
    for (const i of v) out.push(P.getX(i), P.getY(i), P.getZ(i));
  }
  return Float32Array.from(out);
}
/** Farthest hit along o + t·d (t > 0) over the triangles, or -1. */
export function farthestHit(tris: Float32Array, o: THREE.Vector3, d: THREE.Vector3) {
  let best = -1;
  for (let i = 0; i < tris.length; i += 9) {
    const ax = tris[i], ay = tris[i + 1], az = tris[i + 2], e1x = tris[i + 3] - ax, e1y = tris[i + 4] - ay, e1z = tris[i + 5] - az, e2x = tris[i + 6] - ax, e2y = tris[i + 7] - ay, e2z = tris[i + 8] - az;
    const px = d.y * e2z - d.z * e2y, py = d.z * e2x - d.x * e2z, pz = d.x * e2y - d.y * e2x, det = e1x * px + e1y * py + e1z * pz;
    if (Math.abs(det) < 1e-12) continue;
    const inv = 1 / det, sx = o.x - ax, sy = o.y - ay, sz = o.z - az, u = (sx * px + sy * py + sz * pz) * inv; if (u < 0 || u > 1) continue;
    const qx = sy * e1z - sz * e1y, qy = sz * e1x - sx * e1z, qz = sx * e1y - sy * e1x, v = (d.x * qx + d.y * qy + d.z * qz) * inv; if (v < 0 || u + v > 1) continue;
    const t = (e2x * qx + e2y * qy + e2z * qz) * inv; if (t > best) best = t;
  }
  return best;
}
const Y = new THREE.Vector3(0, 1, 0), X = new THREE.Vector3(1, 0, 0), RING = [[0.05, 0], [-0.05, 0], [0, 0.05], [0, -0.05]] as const;
const fits = new WeakMap<THREE.BufferGeometry, Map<number, Float32Array>>();

/** The HairFit of a look's head: the skull ellipsoid (the men's full skull, scaled to this face's width; centred over the head
 *  joint), the hairline, the texture and the wrap helpers. */
export function hairFit(style: string, look: Pick<Look, 'hat'> & {hairTexture?: string}, face: THREE.BufferGeometry, fit: HeadFit, rig: HairRig, opts: {hairline?: HairlineName; texture?: HairTexture; hat?: boolean} = {}): HairFit {
  let cache = fits.get(face); if (!cache) fits.set(face, cache = new Map());
  let tris = cache.get(rig.bones.head); if (!tris) cache.set(rig.bones.head, tris = skinTriangles(face, rig.bones.head));
  const eyeY = fit.eye[1], k = Math.max(0.85, Math.min(1.12, fit.templeX / 0.107));
  const centre = new THREE.Vector3(0, eyeY + 0.022, rig.joints.head[2] - 0.006), radii = new THREE.Vector3(0.109 * k, 0.108, 0.104 * k);
  const back = farthestHit(tris, centre, new THREE.Vector3(0, 0.15, -1).normalize());
  // where a ray misses (the open back of a face shell) the cap sits on the ellipsoid scaled by how far the face's own forehead
  // and temples lie inside it, so it does not stand off the face as a helmet
  const ratios: number[] = [];
  for (let th = 0.5; th < 1.6; th += 0.25) for (let ph = -1.2; ph <= 1.21; ph += 0.4) { const d = new THREE.Vector3(radii.x * Math.sin(th) * Math.sin(ph), radii.y * Math.cos(th), radii.z * Math.sin(th) * Math.cos(ph)).normalize(), t = farthestHit(tris, centre, d); if (t > 0) ratios.push(t / (1 / Math.sqrt((d.x / radii.x) ** 2 + (d.y / radii.y) ** 2 + (d.z / radii.z) ** 2))); }
  ratios.sort((a, b) => a - b); const miss = back < 0 && ratios.length ? Math.max(0.8, Math.min(1, ratios[Math.floor(ratios.length / 2)])) : 1;
  const hairline = HAIRLINES[opts.hairline ?? 'full'];
  const lt = (look.hairTexture ?? 'straight') as HairTexture, tid = lt === 'straight' && opts.texture ? opts.texture : lt, tx = TEXTURE[tid] ?? TEXTURE.straight;
  let seed = 2166136261; for (const c of style) seed = Math.imul(seed ^ c.charCodeAt(0), 16777619) >>> 0;
  const dir = (theta: number, phi: number) => new THREE.Vector3(radii.x * Math.sin(theta) * Math.sin(phi), radii.y * Math.cos(theta), radii.z * Math.sin(theta) * Math.cos(phi)).normalize();
  const ellipse = (d: THREE.Vector3) => 1 / Math.sqrt((d.x / radii.x) ** 2 + (d.y / radii.y) ** 2 + (d.z / radii.z) ** 2);
  return {head: fit, face, centre, radii, eyeY, shell: back < 0, bones: rig.bones, joints: rig.joints, back: rig.back, hairline,
    texture: {id: tid, volume: tx.volume, length: tx.length}, seed, hat: opts.hat ?? look.hat !== 'none',
    lineY: phi => eyeY + lineAt(hairline, phi), dir, polarAt: y => Math.acos(Math.max(-1, Math.min(1, (y - centre.y) / radii.y))),
    wrap(d, offset) {
      // the envelope of five rays (the direction and four 0.05 rad around it), so a skull vertex between grid points stays under the cap
      const u = new THREE.Vector3().crossVectors(d, Math.abs(d.y) < 0.9 ? Y : X).normalize(), v = new THREE.Vector3().crossVectors(d, u);
      let t = farthestHit(tris, centre, d);
      if (t >= 0) for (const [a, b] of RING) { const h = farthestHit(tris, centre, d.clone().addScaledVector(u, a).addScaledVector(v, b).normalize()); if (h > t) t = h; }
      const r = Math.max(t, t < 0 ? miss * ellipse(d) : 0.6 * ellipse(d)); return centre.clone().addScaledVector(d, r + offset);
    }};
}

/** Kit-format geometry from an indexed mesh: flat-shaded (three vertices per triangle), one or two bones per vertex. */
export function hairGeometry(pos: ArrayLike<number>, index: ArrayLike<number>, skin: (v: number) => [number, number][], slot = HAIR_SLOT, role = ROLE_HAIR, rough = ROUGH, weight?: ArrayLike<number>): THREE.BufferGeometry {
  const n = index.length, P = new Float32Array(n * 3), J = new Uint8Array(n * 4), W = new Uint8Array(n * 4), info = new Uint8Array(n * 4), hw = new Float32Array(n);
  for (let i = 0; i < n; i++) {
    const v = index[i]; P.set([pos[v * 3], pos[v * 3 + 1], pos[v * 3 + 2]], i * 3);
    const s = skin(v); let rest = 255;
    s.slice(0, 4).forEach(([b, w], k) => { const q = k === s.length - 1 ? rest : Math.round(w * 255); J[i * 4 + k] = b; W[i * 4 + k] = q; rest -= q; });
    info.set([slot, role, Math.round(rough * 255), 0], i * 4); hw[i] = weight ? weight[v] : 1;
  }
  const g = new THREE.BufferGeometry();
  g.setAttribute('position', new THREE.BufferAttribute(P, 3)); g.setAttribute('normal', new THREE.BufferAttribute(new Int8Array(n * 3), 3, true));
  g.setAttribute('skinIndex', new THREE.BufferAttribute(J, 4)); g.setAttribute('skinWeight', new THREE.BufferAttribute(W, 4, true));
  g.setAttribute('hinfo', new THREE.BufferAttribute(info, 4)); g.setIndex(Array.from({length: n}, (_, i) => i));
  g.userData.hairWeight = hw; flatNormals(g); return g;
}
/** Face normals into the i8 normal attribute. */
function flatNormals(g: THREE.BufferGeometry) {
  const P = g.attributes.position, N = g.attributes.normal, I = g.index!, a = new THREE.Vector3(), b = new THREE.Vector3(), c = new THREE.Vector3();
  for (let t = 0; t < I.count; t += 3) {
    const ia = I.getX(t), ib = I.getX(t + 1), ic = I.getX(t + 2);
    a.fromBufferAttribute(P, ia); b.fromBufferAttribute(P, ib); c.fromBufferAttribute(P, ic);
    const n = b.sub(a).cross(c.sub(a)).normalize();
    for (const i of [ia, ib, ic]) N.setXYZ(i, n.x, n.y, n.z);
  }
  N.needsUpdate = true;
}
/** Seeded 3D value noise in [-1, 1]. */
function noise3(x: number, y: number, z: number, seed: number) {
  const h = (i: number, j: number, k: number) => { let n = Math.imul(i, 374761393) + Math.imul(j, 668265263) + Math.imul(k, 2147483647) + Math.imul(seed, 1274126177); n = Math.imul(n ^ (n >>> 13), 1274126177); return ((n ^ (n >>> 16)) >>> 0) / 2147483648 - 1; };
  const xi = Math.floor(x), yi = Math.floor(y), zi = Math.floor(z), u = smooth(x - xi), v = smooth(y - yi), w = smooth(z - zi);
  const l = (a: number, b: number, t: number) => a + (b - a) * t;
  return l(l(l(h(xi, yi, zi), h(xi + 1, yi, zi), u), l(h(xi, yi + 1, zi), h(xi + 1, yi + 1, zi), u), v), l(l(h(xi, yi, zi + 1), h(xi + 1, yi, zi + 1), u), l(h(xi, yi + 1, zi + 1), h(xi + 1, yi + 1, zi + 1), u), v), w);
}
/** Texture on a made hair piece, in place: each vertex moves along the normal averaged over the vertices at its position (so
 *  flat-shaded pieces stay closed) by a wave (wavy) or noise (curly, coily), plus volume ((volume - 1) × 0.05 m, scaled by
 *  the piece's per-vertex `userData.hairWeight`, 0 at a hairline edge that must stay on the skin). Normals are redone. */
export function applyTexture(geo: THREE.BufferGeometry, texture: HairTexture, seed: number): THREE.BufferGeometry {
  const tx = TEXTURE[texture]; if (!tx || texture === 'straight') return geo;
  const P = geo.attributes.position, N = geo.attributes.normal, n = P.count, weight = geo.userData.hairWeight as Float32Array | undefined;
  const key = (i: number) => `${Math.round(P.getX(i) * 1e4)},${Math.round(P.getY(i) * 1e4)},${Math.round(P.getZ(i) * 1e4)}`;
  const avg = new Map<string, THREE.Vector3>(), keys: string[] = [];
  for (let i = 0; i < n; i++) { const k = key(i); keys.push(k); const v = avg.get(k) ?? new THREE.Vector3(); avg.set(k, v.add(new THREE.Vector3(N.getX(i), N.getY(i), N.getZ(i)))); }
  const moved = new Map<string, [number, number, number]>(), ph = (seed % 1000) / 159;
  for (let i = 0; i < n; i++) {
    const k = keys[i]; let m = moved.get(k);
    if (!m) {
      const x = P.getX(i), y = P.getY(i), z = P.getZ(i), d = avg.get(k)!.clone().normalize(), w = weight ? weight[i] : 1;
      const wob = tx.wave ? Math.sin(y * tx.freq + ph + 0.5 * noise3(x * 12, y * 12, z * 12, seed)) : noise3(x * tx.freq, y * tx.freq, z * tx.freq, seed) * 1.1 + noise3(x * tx.freq / 3, y * tx.freq / 3, z * tx.freq / 3, seed + 7) * 1.6;
      const off = w * (tx.amp * wob + (tx.volume - 1) * 0.05);
      moved.set(k, m = [x + d.x * off, y + d.y * off, z + d.z * off]);
    }
    P.setXYZ(i, m[0], m[1], m[2]);
  }
  P.needsUpdate = true; flatNormals(geo); return geo;
}

/** The cap: a grid from the crown (polar 0) down to the hairline (per azimuth), shrink-wrapped over the face part; with
 *  `drop` the rim hangs lower at the sides and back. On a face part without a back of the skull, a skin-coloured band closes
 *  the head from the hairline down to the neck. Under a hat only that band is made. */
/** The thinnest a cap is drawn (m over the skin): the face part's low-poly corners stand up to about this far out of the flat
 *  triangles between wrapped points, so a thinner cap (a shaved head's shadow of hair) shows skin through it. */
const MIN_CAP = 0.006;
export function capPiece(r: Recipe['cap'], f: HairFit): THREE.BufferGeometry[] {
  const rows = r.rows ?? 10, cols = r.cols ?? 22, out: THREE.BufferGeometry[] = [];
  const phiOf = (c: number) => -Math.PI + (2 * Math.PI * c) / cols;
  const bottom = (c: number) => { const phi = phiOf(c), drop = (r.drop ?? 0) * smooth(Math.min(1, Math.max(0, (Math.abs(phi) - 0.5) / 0.9))); return f.lineY(phi) - drop - (r.jag && c % 2 ? r.jag : 0); };
  if (!f.hat) {
    const pos: number[] = [], idx: number[] = [], wt: number[] = [];
    pos.push(...f.wrap(new THREE.Vector3(0, 1, 0), r.thick + (r.top ?? 0)).toArray()); wt.push(1);
    for (let c = 0; c < cols; c++) {
      const phi = phiOf(c), t1 = f.polarAt(bottom(c)), front = Math.max(0, Math.cos(phi)), sideness = 1 - front;
      for (let i = 1; i <= rows; i++) {
        const s = i / rows, theta = t1 * s, d = f.dir(theta, phi), crown = Math.cos(Math.min(theta, Math.PI / 2));
        // thickness: base, fuller at the crown and at the front top, tighter (or fuller) on the sides; thinning to the rim so the edge lies on the skin
        let t = r.thick + (r.top ?? 0) * crown * crown + (r.front ?? 0) * front * front * Math.sin(Math.min(theta * 1.6, Math.PI)) + (r.side ?? 0) * sideness * Math.sin(theta);
        if (r.ridges) t *= c % 2 ? 0.25 : 1.6;
        if (r.part !== undefined && theta < 1.1 && Math.abs(phi - r.part) < 0.12) t *= 0.25; // a side part: a groove from the hairline back
        if (r.spikes && i > 1 && i < rows) t += r.spikes * ((c + i) % 2) * Math.sin(theta);
        t *= 1 - 0.75 * front * front * s ** 3; // thinner toward the forehead's hairline (no visor)
        const rim = i === rows && !(r.drop && sideness > 0.4) ? 0.5 : 1;
        pos.push(...f.wrap(d, Math.max(MIN_CAP, t * rim)).toArray()); wt.push(i === rows ? 0.3 : 1);
      }
    }
    const at = (c: number, i: number) => i === 0 ? 0 : 1 + ((c + cols) % cols) * rows + (i - 1);
    for (let c = 0; c < cols; c++) for (let i = 0; i < rows; i++) {
      if (i === 0) { idx.push(0, at(c, 1), at(c + 1, 1)); continue; }
      idx.push(at(c, i), at(c, i + 1), at(c + 1, i + 1), at(c, i), at(c + 1, i + 1), at(c + 1, i));
    }
    out.push(hairGeometry(pos, idx, () => [[f.bones.head, 1]], HAIR_SLOT, ROLE_HAIR, ROUGH, wt));
  }
  if (f.shell) out.push(scalpBand(f, Math.min(...Array.from({length: cols}, (_, c) => bottom(c))) + 0.005));
  return out;
}
/** Skin over the open back of a face part: the ellipsoid from `top` (the hairline, or the hat's rim) down to the neck, back half. */
function scalpBand(f: HairFit, top: number): THREE.BufferGeometry {
  const cols = 18, rows = 5, pos: number[] = [], idx: number[] = [], y1 = f.eyeY - 0.105, top0 = f.hat ? f.eyeY + 0.07 : top;
  for (let c = 0; c <= cols; c++) {
    const phi = Math.PI / 2 - 0.7 + (Math.PI + 1.4) * c / cols; // from in front of one ear round the back to the other
    for (let i = 0; i <= rows; i++) { const y = lerp(Math.max(top0, f.lineY(phi) + 0.01), y1, i / rows), d = f.dir(f.polarAt(Math.max(y, f.centre.y - f.radii.y * 0.97)), phi), p = f.wrap(d, 0.0); if (y < f.centre.y - f.radii.y * 0.97) p.y = y; pos.push(...p.toArray()); }
  }
  for (let c = 0; c < cols; c++) for (let i = 0; i < rows; i++) { const a = c * (rows + 1) + i, b = a + rows + 1; idx.push(a, a + 1, b + 1, a, b + 1, b); }
  return hairGeometry(pos, idx, () => [[f.bones.head, 1]], SKIN_SLOT, SKIN_ROLE, 0.6);
}
/** Locks: tapered blades (a ridged triangular section narrowing to a point) rooted inside the cap and laid along the flow over
 *  the shrink-wrapped head, the tip standing off by `lift`; roots on a staggered grid from the crown to `reach` of the way to
 *  the hairline. Under a hat none are made. */
export function locksPiece(k: Locks, cap: Recipe['cap'], f: HairFit): THREE.BufferGeometry[] {
  if (f.hat) return [];
  const pos: number[] = [], idx: number[] = [], wt: number[] = [], SEG = 3, part = 0.5;
  let n = 0; const rnd = () => { n++; let h = Math.imul(f.seed ^ Math.imul(n, 0x9e3779b1), 0x85ebca6b); h ^= h >>> 13; h = Math.imul(h, 0xc2b2ae35); return ((h ^ (h >>> 16)) >>> 0) / 4294967296; };
  const jit = k.jitter ?? 0, c0 = f.centre, out = new THREE.Vector3(), tmp = new THREE.Vector3();
  // the flow at a point (p relative to the centre, phi its azimuth): a world direction, made tangent below
  const flow = (p: THREE.Vector3, phi: number, r: THREE.Vector3) => {
    if (k.flow === 'up') return new THREE.Vector3(0, 1, 0).addScaledVector(r, 0.6 * jit);
    if (k.flow === 'back') return new THREE.Vector3(0, 0.3, -1).addScaledVector(r, 0.5 * jit);
    if (k.flow === 'part') return (phi > part && phi < 2.6 ? new THREE.Vector3(1, -0.7, -0.2) : new THREE.Vector3(-1.4 * Math.max(0, Math.cos(phi) + 0.3), -0.25, -0.3)).addScaledVector(r, 0.4 * jit);
    return new THREE.Vector3(0, -0.35, p.z > 0 ? 0.3 : -0.2).addScaledVector(r, 1.4 * jit); // mess
  };
  const tri = (a: number, b: number, c: number, ref: THREE.Vector3) => {
    // outward winding: the face normal points away from the blade's axis
    const A = new THREE.Vector3().fromArray(pos, a * 3), B = new THREE.Vector3().fromArray(pos, b * 3), C = new THREE.Vector3().fromArray(pos, c * 3);
    const nrm = B.clone().sub(A).cross(C.clone().sub(A)), mid = A.add(B).add(C).divideScalar(3).sub(ref);
    if (nrm.dot(mid) < 0) idx.push(a, c, b); else idx.push(a, b, c);
  };
  const capT = (theta: number, phi: number) => { const front = Math.max(0, Math.cos(phi)), crown = Math.cos(Math.min(theta, Math.PI / 2)); return cap.thick + (cap.top ?? 0) * crown * crown + (cap.front ?? 0) * front * front * Math.sin(Math.min(theta * 1.6, Math.PI)) + (cap.side ?? 0) * (1 - front) * Math.sin(theta); };
  const theta0 = (i: number) => f.polarAt(f.lineY(part)) * k.reach * (i + 0.6) / k.rows;
  for (let i = 0; i < k.rows; i++) {
    const v = (i + 0.6) / k.rows, cols = Math.max(4, Math.round(k.cols * Math.sin(Math.min(Math.PI / 2, 0.25 + 1.3 * v))));
    for (let c = 0; c < cols; c++) {
      const phi = -Math.PI + 2 * Math.PI * (c + (i % 2) * 0.5 + (rnd() - 0.5) * 0.6 * jit) / cols;
      if (Math.abs(phi) > (k.arc ?? 4) || k.flow === 'part' && Math.abs(phi - part) < 0.22 && theta0(i) < 1.1) continue;
      const t1 = f.polarAt(f.lineY(phi)) * k.reach, theta = Math.max(0.12, t1 * Math.min(1, v + (rnd() - 0.5) * 0.25 * jit));
      const front = Math.max(0, Math.cos(phi)) ** 2 * Math.min(1, theta / (t1 / k.reach)) ** 1.5, len = k.len * (1 + 0.4 * (k.front ?? 0) * front) * (0.8 + 0.4 * rnd()), lift = k.lift * (1 + 2 * (k.front ?? 0) * front);
      const w = k.width * (0.8 + 0.4 * rnd()), r = new THREE.Vector3(rnd() - 0.5, rnd() - 0.5, rnd() - 0.5).multiplyScalar(2);
      // the path: SEG steps over the surface along the flow, each re-wrapped onto the head
      const path: THREE.Vector3[] = [f.wrap(f.dir(theta, phi), 0)], base = capT(theta, phi);
      for (let s = 1; s <= SEG; s++) {
        const p = path[s - 1], radial = p.clone().sub(c0).normalize(), d = flow(p.clone().sub(c0), phi, r);
        d.addScaledVector(radial, -d.dot(radial)); if (d.lengthSq() < 1e-6) d.set(0, 0, -1).addScaledVector(radial, -radial.z);
        d.normalize().multiplyScalar(len / SEG * (1 - 0.6 * lift));
        path.push(f.wrap(tmp.copy(p).add(d).sub(c0).normalize(), 0));
      }
      const first = pos.length / 3, refs: THREE.Vector3[] = [];
      for (let s = 0; s <= SEG; s++) {
        const u = s / SEG, p = path[s], radial = p.clone().sub(c0).normalize(), along = (path[Math.min(SEG, s + 1)].clone().sub(path[Math.max(0, s - 1)])).normalize();
        const side = new THREE.Vector3().crossVectors(along, radial).normalize(), off = base * (0.55 + 0.45 * Math.min(1, u * 3)) + lift * len * (k.flow === 'back' ? u * (2 - u) : u * u) + 0.004 * Math.sin(Math.PI * u);
        const half = w * 0.5 * (k.flow === 'part' ? 1 - 0.75 * u : (1 - u) ** 0.8), ridge = Math.max(0.003, 0.45 * w * (1 - u)), at = out.copy(p).addScaledVector(radial, off);
        if (s === SEG) { pos.push(...at.toArray()); wt.push(1); refs.push(at.clone().addScaledVector(radial, -0.002)); break; }
        pos.push(...at.clone().addScaledVector(side, -half).toArray(), ...at.clone().addScaledVector(radial, ridge).toArray(), ...at.clone().addScaledVector(side, half).toArray()); wt.push(s ? 1 : 0.3, s ? 1 : 0.3, s ? 1 : 0.3);
        refs.push(at.clone().addScaledVector(radial, ridge * 0.3));
      }
      // faces: the two upper sides of each segment (the underside lies in the cap), then to the tip
      for (let s = 0; s < SEG - 1; s++) {
        const a = first + s * 3, b = a + 3, ref = refs[s].clone().add(refs[s + 1]).multiplyScalar(0.5);
        tri(a, a + 1, b + 1, ref); tri(a, b + 1, b, ref); tri(a + 1, a + 2, b + 2, ref); tri(a + 1, b + 2, b + 1, ref);
      }
      const a = first + (SEG - 1) * 3, tip = a + 3, ref = refs[SEG - 1].clone().add(refs[SEG]).multiplyScalar(0.5);
      tri(a, a + 1, tip, ref); tri(a + 1, a + 2, tip, ref); tri(a, a + 2, tip, ref);
    }
  }
  return [hairGeometry(pos, idx, () => [[f.bones.head, 1]], HAIR_SLOT, ROLE_HAIR, ROUGH, wt)];
}
/** The fringe: a sheet from under the cap's front rim down over the forehead to a jagged edge of pointed locks (full: straight
 *  above the brows; side: sweeping from mid-forehead low to the body's right; curtain: two flaps from a centre part to the
 *  cheekbones). */
export function fringePiece(kind: FringeName, thick: number, f: HairFit): THREE.BufferGeometry[] {
  if (f.hat) return [];
  const cols = kind === 'curtain' ? 12 : 10, rows = 4, w = kind === 'full' ? 0.78 : kind === 'side' ? 0.9 : 1.0, ey = f.eyeY;
  const edge = (u: number) => kind === 'full' ? ey + 0.032 : kind === 'side' ? ey + lerp(0.052, 0.016, smooth((u + 1) / 2)) : ey + lerp(0.075, 0.0, smooth(Math.abs(u)));
  const pos: number[] = [], idx: number[] = [], wt: number[] = [];
  for (let c = 0; c <= cols; c++) {
    const u = -1 + 2 * c / cols, phi = u * w, top = f.lineY(phi) + 0.025, bot = edge(u) - (c % 2 ? (kind === 'curtain' ? 0.01 : 0.015) : 0);
    for (let i = 0; i <= rows; i++) {
      const s = i / rows, y = lerp(top, Math.min(bot, top - 0.01), s), off = thick + lerp(0.006, 0.004, s) + 0.004 * Math.sin(Math.PI * s);
      pos.push(...f.wrap(f.dir(f.polarAt(y), phi), off).toArray()); wt.push(1 - 0.6 * s);
    }
  }
  for (let c = 0; c < cols; c++) for (let i = 0; i < rows; i++) { const a = c * (rows + 1) + i, b = a + rows + 1; idx.push(a, a + 1, b + 1, a, b + 1, b); }
  return [hairGeometry(pos, idx, () => [[f.bones.head, 1]], HAIR_SLOT, ROLE_HAIR, ROUGH, wt)];
}

/** A recipe style's pieces for one head, textured, in kit format (merged into the head by compose.ts). A style of `extra`
 *  (the second table) gets this file's cap (when it names a hairline) and fringe, then its own pieces. Under a hat the cap and
 *  fringe are left out (until T2's hat table: every hat hides the top). */
export function hairPieces(style: string, look: Pick<Look, 'hat'> & {hairTexture?: string}, face: THREE.BufferGeometry, fit: HeadFit, rig: HairRig, extra?: HairTable, hat?: boolean): THREE.BufferGeometry[] {
  const own = HAIR_STYLES[style], other = !own && extra && Object.hasOwn(extra.styles, style) ? extra.styles[style] : undefined;
  if (!own && !other) return [];
  const recipe = own ?? other!, f = hairFit(style, look, face, fit, rig, {hairline: recipe.hairline, texture: recipe.texture, hat});
  const pieces: THREE.BufferGeometry[] = [];
  if (own) pieces.push(...capPiece(own.cap, f), ...(own.locks ? locksPiece(own.locks, own.cap, f) : []));
  else if (other!.hairline) pieces.push(...capPiece({thick: 0.012, top: 0.008, jag: 0.008}, f));
  // the second table fits its pieces to the cap alone: a fringe stands off the forehead and would push a fall's front out
  const cap = pieces.slice();
  if (recipe.fringe) pieces.push(...fringePiece(recipe.fringe, own ? own.cap.thick : 0.012, f));
  if (other) pieces.push(...extra!.pieces(style, f, cap));
  for (const g of pieces) if (g.attributes.hinfo.getX(0) === HAIR_SLOT) applyTexture(g, f.texture.id, f.seed);
  return pieces;
}
