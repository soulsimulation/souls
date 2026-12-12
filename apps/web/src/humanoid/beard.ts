// Facial hair as a grid shrink-wrapped onto the face part (looks fix: the full beard read as a mask over the nose). The face
// parts are low-poly (a handful of big triangles below the nose), so a layer cut from their triangles cannot leave the nose
// bare, keep a moustache apart from the hair below the lip or round the chin. Instead each style is a grid of rays cast from a
// point behind the mouth (azimuth `phi` around the head, elevation `e`), hitting the face's skin and standing off it by the
// hair's thickness. Its rows follow the face's own landmarks, found on the face part by rays: the nose's tip, the mouth line
// (a third of the way from the nose to the chin) and the chin. A column's hair runs from the style's top edge (the moustache
// under the nose; on a full beard the cheek line rising from the mouth corner to the sideburn) down to its bottom, never lower
// than the jaw line (hair down the front of the neck read as a neckbeard); the lower lip's row is left open, so the mouth
// reads. A short beard wraps under the jaw. A longer one stops at the jaw's edge and hangs from it in one piece: its outline
// carries on from the jaw's corners to a rounded bottom, standing forward of the neck, and closes back to the throat (seen
// from the side a wedge, not a sleeve round the neck). One piece, kit format, rigid to the head bone, palette slot `beard`.
import * as THREE from 'three';
import {SLOTS} from './look.ts';
import {farthestHit, hairGeometry} from './hair.ts';
import type {HeadFit} from './props.ts';

const BEARD_SLOT = SLOTS.indexOf('beard'), HAIR_ROLE = 6, ROUGH = 0.8, NECK_E = -1.15, JAW_PHI = 0.9, FLOOR_UNDER = 0.012;
const lerp = (a: number, b: number, t: number) => a + (b - a) * t;
const smooth = (t: number) => { const c = Math.max(0, Math.min(1, t)); return c * c * (3 - 2 * c); };

/** Where the face part's features are, for the facial hair: all in bind space, metres. */
export type FaceMarks = {eyeY: number; noseY: number; noseZ: number; mouthY: number; chinY: number; chinZ: number; jaw: THREE.Vector3; centre: THREE.Vector3; tris: Float32Array;
  /** The front-most skin z at (x, y), or -Infinity. */
  front(x: number, y: number): number;
  /** The point on the skin along the ray at azimuth `phi` (0 front, + the body's left) and elevation `e` from the centre. */
  hit(phi: number, e: number): {p: THREE.Vector3; d: THREE.Vector3};
  /** The elevation whose ray meets the skin at height `y` in column `phi`. */
  elevationAt(phi: number, y: number): number;
  /** The azimuth of a column `x` metres off the middle at the mouth. */
  phiAt(x: number): number};

const marksCache = new WeakMap<THREE.BufferGeometry, Map<string, FaceMarks>>();
/** The face part's skin triangles (any bone: the upper neck too), for the rays. */
function skinTris(face: THREE.BufferGeometry): Float32Array {
  const P = face.attributes.position, H = face.attributes.hinfo, I = face.index!, out: number[] = [];
  for (let t = 0; t < I.count; t += 3) {
    const v = [I.getX(t), I.getX(t + 1), I.getX(t + 2)];
    if (!v.every(i => H.getX(i) === 0 || H.getX(i) === 1)) continue;
    for (const i of v) out.push(P.getX(i), P.getY(i), P.getZ(i));
  }
  return Float32Array.from(out);
}
export function faceMarks(face: THREE.BufferGeometry, fit: HeadFit): FaceMarks {
  let cache = marksCache.get(face); if (!cache) marksCache.set(face, cache = new Map());
  const key = `${fit.cz},${fit.eye.join(',')}`, hitC = cache.get(key); if (hitC) return hitC;
  const tris = skinTris(face), ey = fit.eye[1], back = new THREE.Vector3(0, 0, 1);
  const front = (x: number, y: number) => { const t = farthestHit(tris, new THREE.Vector3(x, y, fit.cz - 0.4), back); return t < 0 ? -Infinity : fit.cz - 0.4 + t; };
  let noseY = ey - 0.05, noseZ = -Infinity;
  for (let y = ey - 0.02; y > ey - 0.09; y -= 0.002) { const z = front(0, y); if (z > noseZ) { noseZ = z; noseY = y; } }
  let chinY = ey - 0.13;
  for (let y = noseY - 0.03; y > ey - 0.2; y -= 0.001) { if (front(0, y) < fit.eye[2] - 0.02) { chinY = y + 0.001; break; } }
  const base = noseY - 0.008, mouthY = base - 0.34 * (base - chinY);
  const centre = new THREE.Vector3(0, mouthY, fit.cz - 0.025), zMouth = front(0, mouthY);
  const hit = (phi: number, e: number) => {
    // a ray that misses (past an open edge of the part) takes the distance of the nearest one, towards level, that hits
    const dir = (e: number) => new THREE.Vector3(Math.sin(phi) * Math.cos(e), Math.sin(e), Math.cos(phi) * Math.cos(e)), d = dir(e);
    let t = farthestHit(tris, centre, d);
    for (let k = 1; t <= 0 && k <= 12; k++) t = farthestHit(tris, centre, dir(e * (1 - k / 12)));
    return {p: centre.clone().addScaledVector(d, t > 0 ? t : 0.075), d};
  };
  const elevationAt = (phi: number, y: number) => {
    let lo = -1.45, hi = 1.3;
    for (let i = 0; i < 18; i++) { const m = (lo + hi) / 2; if (hit(phi, m).p.y > y) hi = m; else lo = m; }
    return (lo + hi) / 2;
  };
  const jaw = hit(JAW_PHI, elevationAt(JAW_PHI, chinY + 0.03)).p, chinZ = front(0, chinY + 0.002);
  const marks: FaceMarks = {eyeY: ey, noseY, noseZ, mouthY, chinY, chinZ: Number.isFinite(chinZ) ? chinZ : fit.eye[2], jaw, centre, tris, front, hit, elevationAt,
    phiAt: x => Math.atan2(x, Math.max(0.03, (Number.isFinite(zMouth) ? zMouth : fit.eye[2]) - centre.z))};
  cache.set(key, marks); return marks;
}

/** One facial-hair style as a grid: its columns' reach (`phiMax`), each column's top and bottom (a height, or 'neck': the
 *  upper neck under the chin), whether the lower lip's row is left open (and how wide), its thickness and how far it hangs. */
export type GridStyle = {
  phiMax: number; phiMin?: number; cols: number;
  top: (a: number) => number; bottom: (a: number) => number | 'neck';
  hole?: number; thick: number; taper?: number; drop?: number; under?: number;
};
/** The rows: knots top, mouth top, mouth bottom, chin, neck, with this many rows between each pair. */
const SEGMENTS = [3, 1, 3, 3], HANG_FRONT = 3, HANG_BACK = 1, HANG_MIN = 0.015;

/** The lowest a column's hair goes on the skin (looks fix: hair down the front of the neck read as a neckbeard): just under
 *  the chin in the middle, rising along the jaw line to its corners and on towards the ear. A long beard still hangs below it. */
function jawFloor(m: FaceMarks, a: number, phiMax: number): number {
  const mid = m.chinY - FLOOR_UNDER, corner = m.jaw.y - FLOOR_UNDER;
  return a <= JAW_PHI ? lerp(mid, corner, smooth(a / JAW_PHI)) : lerp(corner, corner + 0.02, smooth((a - JAW_PHI) / Math.max(0.05, phiMax - JAW_PHI)));
}

/** A hanging beard's row `j` under the chin, in one column: the front runs from the column's point on the jaw line (`from`)
 *  down to the bottom edge, fuller at the top and drawn in below, standing forward of the neck; the back runs from that edge
 *  up to the throat (`throat`), so seen from the side the beard is a wedge off the neck, not a sleeve round it, and seen from
 *  the front its outline carries on from the jaw's corners to a rounded bottom instead of stepping in under the chin. */
/** The height of the jaw's edge in a column: the chin's bottom in the middle, rising to the jaw's corners, then the floor. */
function jawEdgeY(m: FaceMarks, a: number, phiMax: number): number {
  const c = Math.min(1, a / JAW_PHI), u = Math.sin(c * Math.PI / 2);
  return lerp(lerp(m.chinY, m.jaw.y, u * u) + 0.004, jawFloor(m, a, phiMax), smooth((a - JAW_PHI) / Math.max(0.05, phiMax - JAW_PHI)));
}

function hangPoint(m: FaceMarks, s: GridStyle, a: number, from: THREE.Vector3, throat: THREE.Vector3, j: number, len: number): THREE.Vector3 {
  if (j === 0) return from;
  const c = Math.min(1, a / JAW_PHI), past = smooth((a - JAW_PHI) / Math.max(0.05, s.phiMax - JAW_PHI));
  // how far this column hangs: all of it at the chin, a little over half at the jaw's corners, none by the ears
  const g = (a <= JAW_PHI ? 1 - 0.42 * smooth(c) : 0.58) * (1 - past);
  const pinch = lerp(1, 0.78, Math.min(1, len / 0.06));
  // the bottom edge: below, drawn in a little, and forward of where it hangs from (the middle most), so it stands off the neck
  const bottom = new THREE.Vector3(from.x * lerp(1, pinch, g), from.y - len * g, from.z + 0.3 * len * g * (1 - 0.4 * c));
  if (j <= HANG_FRONT) {
    const t = j / HANG_FRONT, p = new THREE.Vector3(lerp(from.x, bottom.x, t * t), lerp(from.y, bottom.y, t), lerp(from.z, bottom.z, t));
    p.z += 0.12 * len * g * Math.sin(Math.PI * t); // a slight belly down the front
    return p;
  }
  const t = (j - HANG_FRONT) / HANG_BACK;
  return new THREE.Vector3(lerp(bottom.x, throat.x, t), lerp(bottom.y, throat.y, t * (2 - t)), lerp(bottom.z, throat.z, t));
}

export function gridHair(m: FaceMarks, s: GridStyle, headBone: number): THREE.BufferGeometry | null {
  const hole = s.hole ?? 0, start = s.phiMin ?? 0, side: number[] = start === 0 && hole > 0 ? [0, hole / 2, hole] : [start];
  const from = side[side.length - 1]; for (let i = 1; i <= s.cols; i++) side.push(from + (s.phiMax - from) * i / s.cols);
  const cols = [...side.slice(side[0] === 0 ? 1 : 0).map(p => -p).reverse(), ...side];
  const mouthTop = m.mouthY + 0.0015, mouthBot = m.mouthY - 0.009;
  // a beard that hangs gets more rows under the chin: three down its front to the bottom edge, one back up to the throat
  // under HANG_MIN of hang a beard is boxed: it wraps under the jaw instead (a hang that short reads as a ragged hem)
  const len = (s.drop ?? 0) >= HANG_MIN ? s.drop! : 0, segs = len > 0 ? [...SEGMENTS.slice(0, 3), HANG_FRONT + HANG_BACK] : SEGMENTS;
  const rows = segs.reduce((n, k) => n + k, 0) + 1;
  const pos: number[] = [], seg: number[] = [];
  for (const phi of cols) {
    const a = Math.abs(phi), eTop = m.elevationAt(phi, s.top(a)), b = s.bottom(a), eChin = m.elevationAt(phi, m.chinY);
    const eNeck = Math.max(lerp(eChin, NECK_E, s.under ?? 1), m.elevationAt(phi, jawFloor(m, a, s.phiMax)));
    const eBot = b === 'neck' ? eNeck : m.elevationAt(phi, b);
    // a hanging beard's face rows stop at the jaw's edge (the hang carries on from there); otherwise they wrap under the chin
    const eEdge = len > 0 ? Math.max(eNeck, m.elevationAt(phi, jawEdgeY(m, a, s.phiMax))) : eChin;
    const knots = [eTop, m.elevationAt(phi, mouthTop), m.elevationAt(phi, mouthBot), eEdge, eNeck].map(e => Math.min(eTop, Math.max(eBot, e)));
    for (let k = 1; k < knots.length; k++) knots[k] = Math.min(knots[k], knots[k - 1]);
    const standOff = (e: number) => { const {p, d} = m.hit(phi, e); return p.addScaledVector(d, s.thick * (e >= eTop - 1e-6 ? s.taper ?? 0.45 : e <= eBot + 1e-6 ? 0.6 : 1)); };
    for (let k = 0; k < segs.length; k++) for (let j = k ? 1 : 0; j <= segs[k]; j++) {
      let p: THREE.Vector3;
      if (k === 3 && len > 0) p = hangPoint(m, s, a, standOff(knots[3]), standOff(knots[4]), j, len);
      else p = standOff(lerp(knots[k], knots[k + 1], j / segs[k]));
      pos.push(p.x, p.y, p.z); seg.push(k);
    }
  }
  const idx: number[] = [], P = (i: number) => new THREE.Vector3(pos[i * 3], pos[i * 3 + 1], pos[i * 3 + 2]);
  for (let ci = 0; ci < cols.length - 1; ci++) {
    if (start > 0 && cols[ci] < 0 && cols[ci + 1] > 0) continue; // two sides apart (mutton chops)
    for (let ri = 0; ri < rows - 1; ri++) {
      const a = ci * rows + ri, b = a + rows, c = b + 1, d = a + 1;
      if (seg[d] === 1 && Math.abs(cols[ci] + cols[ci + 1]) / 2 < hole - 1e-6) continue; // the lower lip stays open
      const flatL = P(a).distanceTo(P(d)) < 1e-4, flatR = P(b).distanceTo(P(c)) < 1e-4;
      if (!flatL) idx.push(a, d, c); if (!flatR) idx.push(a, c, b);
    }
  }
  if (!idx.length) return null;
  return hairGeometry(pos, idx, () => [[headBone, 1]], BEARD_SLOT, HAIR_ROLE, ROUGH);
}

/** A facial-hair style's grid on this face, or null for a style with none (none, soul patch). `length` is a full beard's
 *  (0 short boxed, 0.35 medium, 1 chest length). */
export function facialHairGrid(kind: string, face: THREE.BufferGeometry, fit: HeadFit, headBone: number, length = 0.35): THREE.BufferGeometry | null {
  const m = faceMarks(face, fit), ey = m.eyeY, mT = m.noseY - 0.005, mouth = m.mouthY, side = ey - 0.012, X = m.phiAt;
  const cheek = (a: number, a0: number, a1: number) => a <= a0 ? mT : lerp(mT, side, Math.pow(Math.min(1, (a - a0) / (a1 - a0)), 0.9));
  const droop = (a: number, a0: number, a1: number, y0: number, y1: number) => lerp(y0, y1, smooth((a - a0) / (a1 - a0)));
  const BEARD = 1.28;
  let s: GridStyle | null = null;
  switch (kind) {
    case 'beard': case 'stubble': { const corner = X(0.026), l = Math.max(0, Math.min(1, length));
      const thick = kind === 'stubble' ? 0.0026 : l <= 0.35 ? lerp(0.0055, 0.008, l / 0.35) : 0.008 + (l - 0.35) / 0.65 * 0.006;
      s = {phiMax: BEARD, cols: 7, hole: X(0.02), top: a => cheek(a, corner, BEARD), bottom: () => 'neck', thick, taper: kind === 'stubble' ? 1 : 0.45,
        drop: kind === 'stubble' ? 0 : 0.006 + 0.15 * Math.pow(l, 1.5), under: kind === 'stubble' ? 0.6 : 1}; break; }
    case 'mustache': { const c = X(0.022), e = X(0.034);
      s = {phiMax: e, cols: 3, hole: X(0.02), top: a => droop(a, c, e, mT, mouth + 0.006), bottom: a => droop(a, c, e, mouth + 0.0015, mouth - 0.012), thick: 0.006, taper: 0.7}; break; }
    case 'handlebar': { const e = X(0.03);
      s = {phiMax: e, cols: 3, hole: X(0.02), top: a => droop(a, 0, e, mT, mouth + 0.008), bottom: a => droop(a, 0, e, mouth + 0.002, mouth + 0.004), thick: 0.0055, taper: 0.7}; break; }
    case 'walrus': { const e = X(0.046);
      s = {phiMax: e, cols: 4, top: a => droop(a, X(0.02), e, mT + 0.003, mouth + 0.004), bottom: a => droop(a, 0, e, mouth - 0.008, mouth - 0.018), thick: 0.011, taper: 0.75}; break; }
    case 'goatee': { const c = X(0.028), e = X(0.04);
      s = {phiMax: e, cols: 3, hole: X(0.019), top: a => a <= c ? mT : mouth + 0.003, bottom: () => 'neck', under: 0.3, thick: 0.006, taper: 0.6}; break; }
    case 'vandyke': { const c = X(0.022), e = X(0.034);
      s = {phiMax: e, cols: 3, hole: X(0.024), top: () => mT, bottom: a => a <= c + 1e-6 ? 'neck' : droop(a, c, e, mouth - 0.004, mouth - 0.01), under: 0.3, thick: 0.006, taper: 0.7}; break; }
    case 'chinstrap':
      s = {phiMax: BEARD, cols: 8, top: a => a < 0.8 ? lerp(m.chinY + 0.014, m.chinY + 0.032, smooth(a / 0.8)) : lerp(m.chinY + 0.032, side, smooth((a - 0.8) / (BEARD - 0.8))), bottom: () => 'neck', under: 0.7, thick: 0.006, taper: 0.85}; break;
    case 'muttonchops': { // from the sideburns forward over the cheeks to just past the mouth's corners (seen from the front), the chin bare
      const a0 = X(0.034), u = (a: number, w: number) => smooth((a - a0) / w);
      s = {phiMin: a0, phiMax: BEARD, cols: 6, top: a => lerp(mT - 0.004, side, u(a, 0.55)), bottom: a => lerp(mouth - 0.014, m.chinY + 0.012, u(a, 0.6)), thick: 0.007, taper: 0.6}; break; }
  }
  return s ? gridHair(m, s, headBone) : null;
}
