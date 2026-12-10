// Hair pieces built in code for the recipe hairstyles (#7425 part B): the fall (a sheet hanging from the head's rim),
// knots (buns, top knot, ponytail, braids) and locs. Pure builders: each takes the head fit (props.ts HeadFit), the
// head's rim and the frame's body fit, and returns kit-format geometry (position f32, flat int8 normals, skin indices
// and weights, hinfo slot `hair`, role hair) that merges into the head part, so a look still draws once.
//
// Skinning follows the body, not the head alone: a vertex above the jaw is bound to Head, below it blends to Neck and
// then Chest, so long hair and braids lie on the back and chest and move with the torso. Below the shoulders every
// piece is kept behind the back (or, for braids worn in front, in front of the chest) by the body fit.
// Kit space: y up, the body faces +z, the character's left is +x.
import * as THREE from 'three';
import {SLOTS} from './look.ts';
import type {HeadFit} from './props.ts';
import type {HairFit, HairTable} from './hair.ts';

export type Hairline = 'full' | 'high' | 'receding' | 'side-shave' | 'buzz';
export type Fringe = 'full' | 'side' | 'curtain';
/** Where hair ends: at the ear, the chin, the shoulder, mid-chest or mid-back (resolved per frame by `lengthY`). */
export type HairLength = 'ear' | 'chin' | 'shoulder' | 'chest' | 'mid-back';
/** The fall: a sheet from the rim (left temple, around the back, to the right temple) down to `length`. */
export type FallSpec = {
  length: HairLength;
  /** Length at the back when it differs from the sides (a mullet: ear at the sides, shoulder at the back). */
  back?: HairLength;
  /** A parting: the sheet starts on the part line over the skull instead of at the rim (covering the cap). */
  part?: 'none' | 'centre' | 'side';
  /** The face opening: the sheet starts this many degrees from straight ahead on each side (default 55). */
  open?: number;
  /** Outward spread per metre of drop above the shoulders (default 0.5); `volume` scales the whole sheet out (default 1). */
  flare?: number; volume?: number;
  /** Wave amplitude in metres (a sine down the strands, phase shifting around the head); 0 = straight. */
  wave?: number;
  /** Uneven ends: how far, in metres, alternate strands stop short (layers, shag). */
  layers?: number;
};
export type KnotSpec = {
  kind: 'bun' | 'top-knot' | 'two-buns' | 'ponytail' | 'braid' | 'two-braids';
  /** Where a bun or ponytail sits on the head (default crown). */
  at?: 'top' | 'crown' | 'back' | 'nape';
  /** Bun radius or ponytail thickness in metres. */
  size?: number;
  /** Ponytail and braid length. */
  length?: HairLength;
  /** Loose, uneven bun with two strands framing the face. */
  messy?: boolean;
};
/** Locs in place of a fall: `count` (8–12) thin four-sided tubes from the crown over the skull and down to `length`. */
export type LocsSpec = {count: number; length: HairLength; thick?: number};
export type LongStyle = {hairline?: Hairline; fringe?: Fringe; fall?: FallSpec; knots?: KnotSpec[]; locs?: LocsSpec; description: string};

/** The recipe styles this file draws. Cap (hairline), fringe and texture are part A's (hair.ts). */
export const LONG_STYLES: Record<string, LongStyle> = {
  shag: {hairline: 'full', fringe: 'side', fall: {length: 'chin', open: 48, flare: 0.9, volume: 1.08, layers: 0.03}, description: 'Ear-to-chin shag, choppy layers, side-swept bangs.'},
  mullet: {hairline: 'full', fall: {length: 'ear', back: 'shoulder', open: 72, flare: 0.6, layers: 0.02}, description: 'Mullet: short at the sides, long at the back.'},
  'chin-bob': {hairline: 'full', fall: {length: 'chin', part: 'side', open: 50, flare: 0.35}, description: 'Chin-length bob with a side part (the kit already has a `bob`).'},
  'bob-bangs': {hairline: 'full', fringe: 'full', fall: {length: 'chin', open: 46, flare: 0.3}, description: 'Bowl bob with full bangs.'},
  'wavy-bob': {hairline: 'full', fall: {length: 'shoulder', part: 'centre', open: 50, flare: 0.7, wave: 0.012}, description: 'Wavy bob to the shoulders, centre part.'},
  'curly-shoulder': {hairline: 'full', fall: {length: 'shoulder', part: 'side', open: 46, flare: 1.3, volume: 1.2, wave: 0.016, layers: 0.02}, description: 'Curly, full hair to the shoulders.'},
  'mid-wavy': {hairline: 'full', fall: {length: 'shoulder', part: 'side', open: 52, flare: 0.6, wave: 0.011}, description: 'Mid-length wavy hair, side part.'},
  'long-straight': {hairline: 'full', fall: {length: 'chest', part: 'centre', open: 52, flare: 0.3}, description: 'Long straight hair with a centre part.'},
  'long-wavy': {hairline: 'full', fall: {length: 'chest', part: 'side', open: 50, flare: 0.6, wave: 0.014}, description: 'Long wavy hair, side part.'},
  'very-long': {hairline: 'full', fall: {length: 'mid-back', part: 'centre', open: 52, flare: 0.3}, description: 'Very long straight hair to mid-back.'},
  curtain: {hairline: 'full', fringe: 'curtain', fall: {length: 'chest', open: 50, flare: 0.4}, description: 'Long hair with curtain bangs.'},
  'half-up': {hairline: 'full', fall: {length: 'chest', open: 62, flare: 0.35}, knots: [{kind: 'bun', at: 'crown', size: 0.038}], description: 'Long hair, the top half tied up in a small bun.'},
  'man-bun': {hairline: 'full', knots: [{kind: 'bun', at: 'back', size: 0.045}], description: 'Hair pulled back into a bun at the back of the head.'},
  'top-knot': {hairline: 'full', knots: [{kind: 'top-knot'}], description: 'Hair pulled up into a small knot on top.'},
  'high-bun': {hairline: 'full', knots: [{kind: 'bun', at: 'top', size: 0.06}], description: 'A big round bun high on the head.'},
  'messy-bun': {hairline: 'full', knots: [{kind: 'bun', at: 'crown', size: 0.058, messy: true}], description: 'A loose messy bun with strands falling by the face.'},
  'two-buns': {hairline: 'full', knots: [{kind: 'two-buns'}], description: 'Two buns on top of the head.'},
  'ponytail-low': {hairline: 'full', knots: [{kind: 'ponytail', at: 'nape', length: 'chest'}], description: 'A low ponytail at the nape.'},
  'slick-pony': {hairline: 'full', knots: [{kind: 'ponytail', at: 'back', length: 'shoulder', size: 0.03}], description: 'Slicked back into a ponytail.'},
  'braids-two': {hairline: 'full', knots: [{kind: 'two-braids', length: 'chest'}], description: 'Two braids over the shoulders.'},
  braid: {hairline: 'full', knots: [{kind: 'braid', length: 'mid-back'}], description: 'One braid down the back.'},
  locs: {hairline: 'full', locs: {count: 12, length: 'chest'}, description: 'Long locs.'},
  'short-locs': {hairline: 'full', locs: {count: 12, length: 'chin', thick: 0.014}, description: 'Short locs.'},
};

/** The frame's body, for skinning and clearance: bone indices, neck and chest joint heights, and how far back the back
 *  of the clothes reaches (the most-back `back` landmark among the frame's tops; the head part does not know the top). */
export type BodyFit = {bones: {head: number; neck: number; chest: number}; neckY: number; chestY: number; back: number};
/** A ring around the head at height `y`: `radius(phi)` is the distance from the head's axis (0, cz) at angle phi
 *  (0 = straight ahead, π/2 = the left side, π = the back). Points on it are `rimPoint(rim, phi)`. */
export type Rim = {y: number; cz: number; radius: (phi: number) => number;
  /** Above the rim: the distance from the rim's centre (0, y, cz) to the head's outer surface along unit `dir`, when the
   *  rim was measured from geometry (`rimFromHead`); otherwise the skull is an ellipsoid through the rim and the fit's top. */
  surface?: (dir: THREE.Vector3) => number | null;
  /** Below the rim, down to the chin: the head's own radius at angle phi and height y, plus a gap (measured rims only), so
   *  a fall can lie along the cheek and jaw instead of hanging straight from the widest point (the ears) like pigtails. */
  hug?: (phi: number, y: number) => number | null};

const HAIR = SLOTS.indexOf('hair'), ROLE_HAIR = 6, ROUGH = 0.8;
/** hinfo w flag: dropped under a hat (compose.ts HIDE_UNDER_HAT). */
const UNDER_HAT = 1;
const smooth = (a: number, b: number, x: number) => { const t = Math.min(1, Math.max(0, (x - a) / (b - a))); return t * t * (3 - 2 * t); };
const lerp = (a: number, b: number, t: number) => a + (b - a) * t;
/** A fixed hash in [0, 1) (no Math.random: the same look builds the same mesh everywhere). */
const hash = (n: number) => { const s = Math.sin(n * 127.1 + 311.7) * 43758.5453; return s - Math.floor(s); };

/** The rim from the head landmarks alone: the fit's ellipse, narrowing above the eye line like the skull. */
export function rimOf(fit: HeadFit, y: number): Rim {
  const c = fit.eye[1] + 0.02, ry = Math.max(0.05, fit.top - c), k = y > c ? Math.sqrt(Math.max(0.05, 1 - ((y - c) / ry) ** 2)) : 1;
  const rx = (fit.rx + 0.008) * k, rz = (fit.rz + 0.008) * k;
  return {y, cz: fit.cz, radius: phi => 1 / Math.hypot(Math.sin(phi) / rx, Math.cos(phi) / rz)};
}
/** The rim shrink-wrapped to the head's geometry (face part and cap): per 10° sector, the outermost vertex from the
 *  rim down to the jaw, plus `gap`; empty sectors keep the landmark ellipse. Hair hanging straight down from it clears
 *  the ears, cheeks and jaw. */
export function rimFromHead(fit: HeadFit, y: number, head: THREE.BufferGeometry[], gap = 0.008): Rim {
  const base = rimOf(fit, y), n = 36, r = new Float64Array(n);
  for (let s = 0; s < n; s++) r[s] = base.radius((s + 0.5) / n * Math.PI * 2) * 0.85;
  for (const g of head) {
    const P = g.attributes.position, H = g.getAttribute('hinfo');
    for (let i = 0; i < P.count; i++) {
      // the face part down to the jaw; hair (a cap) only near the rim, so a cap's low tufts do not push the whole fall out
      const py = P.getY(i); if (py > y + 0.012 || py < y - (H && H.getX(i) === HAIR ? 0.05 : 0.14)) continue;
      const x = P.getX(i), z = P.getZ(i) - fit.cz, phi = (Math.atan2(x, z) + Math.PI * 2) % (Math.PI * 2), s = Math.floor(phi / (Math.PI * 2) * n) % n;
      r[s] = Math.max(r[s], Math.hypot(x, z) + gap);
    }
  }
  // a sector's radius is at least most of its neighbours' (low-poly faces leave thin sectors empty)
  const sm = Array.from(r, (v, s) => Math.max(v, 0.92 * Math.max(r[(s + 1) % n], r[(s + n - 1) % n])));
  // the skull above the rim: shrink-wrapped by casting from the rim's centre (the outermost vertex within 10° of a ray,
  // projected onto it, so the crown does not lift the front)
  const dirs: number[] = [], dist: number[] = [], d = new THREE.Vector3(), cos = Math.cos(10 * Math.PI / 180);
  // only hair (the cap) counts above the rim: the brow, nose and ears are not the skull
  for (const g of head) { const P = g.attributes.position, H = g.getAttribute('hinfo'); for (let i = 0; i < P.count; i++) { if (P.getY(i) < y - 0.02 || (H && H.getX(i) !== HAIR)) continue; d.set(P.getX(i), P.getY(i) - y, P.getZ(i) - fit.cz); const l = d.length(); if (l < 1e-6) continue; d.divideScalar(l); dirs.push(d.x, d.y, d.z); dist.push(l); } }
  const surface = (dir: THREE.Vector3) => { let best = -1; for (let i = 0; i < dist.length; i++) { const c = dirs[i * 3] * dir.x + dirs[i * 3 + 1] * dir.y + dirs[i * 3 + 2] * dir.z; if (c > cos) best = Math.max(best, dist[i] * c); } return best > 0 ? best + gap : null; };
  // the head's radius below the rim, per 10° sector and 2 cm band down to the chin (the face part only: skin, ears, jaw)
  const BAND = 0.02, nb = Math.max(1, Math.ceil((y - (fit.eye[1] - 0.125)) / BAND)), hr = new Float64Array(n * nb);
  if (head[0]) { const P = head[0].attributes.position, H = head[0].getAttribute('hinfo');
    for (let i = 0; i < P.count; i++) { const py = P.getY(i), b = Math.floor((y - py) / BAND); if (b < 0 || b >= nb || (H && H.getX(i) === HAIR)) continue;
      const x = P.getX(i), z = P.getZ(i) - fit.cz, s = Math.floor(((Math.atan2(x, z) + Math.PI * 2) % (Math.PI * 2)) / (Math.PI * 2) * n) % n;
      hr[s * nb + b] = Math.max(hr[s * nb + b], Math.hypot(x, z)); } }
  const hug = (phi: number, py: number) => { const s0 = Math.floor(((phi % (Math.PI * 2)) + Math.PI * 2) % (Math.PI * 2) / (Math.PI * 2) * n) % n, b0 = Math.min(nb - 1, Math.max(0, Math.floor((y - py) / BAND)));
    let best = 0; for (let ds = -1; ds <= 1; ds++) for (let db = -1; db <= 1; db++) { const b = b0 + db; if (b >= 0 && b < nb) best = Math.max(best, hr[((s0 + ds + n) % n) * nb + b]); }
    return best > 0 ? best + gap + 0.004 : null; };
  return {y, cz: fit.cz, surface, hug, radius: phi => { const f = ((phi / (Math.PI * 2)) * n - 0.5 + n) % n, a = Math.floor(f), t = f - a; return lerp(sm[a % n], sm[(a + 1) % n], t); }};
}
export const rimPoint = (rim: Rim, phi: number, scale = 1) => { const r = rim.radius(phi) * scale; return new THREE.Vector3(Math.sin(phi) * r, rim.y, rim.cz + Math.cos(phi) * r); };
/** The height at which hair of a given length ends, on this head and frame. */
export function lengthY(len: HairLength, fit: HeadFit, body: BodyFit) {
  const ey = fit.eye[1];
  return {ear: ey - 0.045, chin: ey - 0.115, shoulder: body.neckY - 0.035, chest: body.chestY - 0.06, 'mid-back': body.chestY - 0.24}[len];
}
/** Where a fall starts: just above the ears. */
export const rimY = (fit: HeadFit) => fit.eye[1] + 0.03;

// ---------- skinning and clearance ----------
type W = [number, number][];
/** Head above the jaw; Head→Neck down to the neck joint; Neck→Chest down to the shoulders; Chest below. */
export function weightsAt(y: number, body: BodyFit): W {
  const {head, neck, chest} = body.bones, yH = body.neckY + 0.07, yC = body.neckY - 0.07;
  if (y >= yH) return [[head, 1]];
  if (y >= body.neckY) { const t = smooth(body.neckY, yH, y); return [[head, t], [neck, 1 - t]]; }
  if (y >= yC) { const t = smooth(yC, body.neckY, y); return [[neck, t], [chest, 1 - t]]; }
  return [[chest, 1]];
}
const GAP = 0.014, COLLAR = 0.035;
/** How far back (z) hair must stay at height y: behind the clothes' back (deeper across the shoulder blades and a
 *  hood), rising steeply above the shoulders so strands from the temples sweep back over them. Given the strand's x,
 *  the rise starts above the collar behind the neck (a collar stands about 3.5 cm above the shoulders' top), so a fall
 *  hangs behind the collar there instead of through it. */
export function backLimit(y: number, body: BodyFit, x?: number) {
  const blades = smooth(body.chestY - 0.03, body.chestY + 0.05, y) * (1 - smooth(body.neckY - 0.01, body.neckY + 0.03, y));
  const collar = x === undefined ? 0 : COLLAR * (1 - smooth(0.06, 0.1, Math.abs(x)));
  const shoulderTop = body.neckY + 0.015 + collar;
  return body.back - 0.03 * blades - GAP + 2.5 * Math.max(0, y - shoulderTop);
}
/** One strand of a fall or a loc: from a rim point at angle phi straight down (flaring) to height y, kept behind the
 *  shoulders and back, and drawn in toward the back below the shoulder blades. */
function hang(rim: Rim, phi: number, y: number, body: BodyFit, flare: number, volume: number, wave: number): THREE.Vector3 {
  const shoulderTop = body.neckY + 0.015, drop = rim.y - Math.max(y, shoulderTop - 0.04);
  let r = rim.radius(phi) * volume * (1 + flare * Math.max(0, drop));
  // along the face: no further out than the head at this height (down to the chin), widening gently below it
  const chinY = rim.y - 0.155, h = rim.hug?.(phi, Math.max(y, chinY));
  if (h) r = Math.min(r, h * volume * (1 + flare * 0.7 * Math.max(0, chinY - y)) + (r - rim.radius(phi) * volume) * 0.25);
  if (wave) r += wave * Math.sin((rim.y - y) / 0.055 * Math.PI + phi * 2.3) * smooth(rim.y, rim.y - 0.06, y);
  const p = new THREE.Vector3(Math.sin(phi) * r, y, rim.cz + Math.cos(phi) * r);
  const below = smooth(shoulderTop, shoulderTop - 0.08, y);
  if (below > 0) { const xm = 0.15, sx = Math.sign(p.x), ax = Math.abs(p.x); p.x = lerp(p.x, sx * xm * Math.tanh(ax / xm), below); }
  const zMax = backLimit(y, body, p.x);
  if (p.z > zMax) p.z = zMax;
  // below the blades, lie on the back rather than hang off it like a cape
  const lie = smooth(body.chestY + 0.02, body.chestY - 0.12, y) * 0.6;
  if (lie > 0 && p.z < zMax) p.z = lerp(p.z, zMax, lie);
  return p;
}

// ---------- kit-format emission ----------
type V = {p: THREE.Vector3; w: W; flag?: number};
const vert = (p: THREE.Vector3, body: BodyFit, brim: number): V => ({p, w: weightsAt(p.y, body), flag: p.y > brim ? UNDER_HAT : 0});
/** Triangles (three vertices each, any winding: parts are double-sided) as a flat-shaded kit-format geometry. */
export function kitGeometry(tris: V[][], slot = HAIR, role = ROLE_HAIR, rough = ROUGH): THREE.BufferGeometry {
  const n = tris.length * 3, pos = new Float32Array(n * 3), nor = new Int8Array(n * 3), si = new Uint8Array(n * 4), sw = new Uint8Array(n * 4), info = new Uint8Array(n * 4);
  const e1 = new THREE.Vector3(), e2 = new THREE.Vector3(), nv = new THREE.Vector3();
  tris.forEach((t, k) => {
    e1.subVectors(t[1].p, t[0].p); e2.subVectors(t[2].p, t[0].p); nv.crossVectors(e1, e2); if (nv.lengthSq() > 0) nv.normalize(); else nv.set(0, 1, 0);
    // a whole triangle is dropped under a hat when any of its vertices is (compose.ts withoutFlag)
    const flag = t.some(v => v.flag) ? UNDER_HAT : 0;
    t.forEach((v, j) => {
      const i = k * 3 + j;
      pos.set([v.p.x, v.p.y, v.p.z], i * 3); nor.set([Math.round(nv.x * 127), Math.round(nv.y * 127), Math.round(nv.z * 127)], i * 3);
      const ws = v.w.slice(0, 4), q = ws.map(([, w]) => Math.round(w * 255)), big = q.indexOf(Math.max(...q));
      q[big] += 255 - q.reduce((a, b) => a + b, 0);
      ws.forEach(([b], c) => { si[i * 4 + c] = b; sw[i * 4 + c] = q[c]; });
      info.set([slot, role, Math.round(rough * 255), flag], i * 4);
    });
  });
  const g = new THREE.BufferGeometry();
  g.setAttribute('position', new THREE.BufferAttribute(pos, 3)); g.setAttribute('normal', new THREE.BufferAttribute(nor, 3, true));
  g.setAttribute('skinIndex', new THREE.BufferAttribute(si, 4)); g.setAttribute('skinWeight', new THREE.BufferAttribute(sw, 4, true));
  g.setAttribute('hinfo', new THREE.BufferAttribute(info, 4)); g.setIndex(Array.from({length: n}, (_, i) => i));
  return g;
}
/** Quads between consecutive rows of a grid (rows may differ in length only if `ragged`: then the shorter row ends). */
function gridTris(rows: V[][], out: V[][]) {
  for (let i = 0; i + 1 < rows.length; i++) for (let j = 0; j + 1 < Math.min(rows[i].length, rows[i + 1].length); j++) {
    const a = rows[i][j], b = rows[i][j + 1], c = rows[i + 1][j], d = rows[i + 1][j + 1];
    out.push([a, c, b], [b, c, d]);
  }
}
/** A tube along a path of points with radii: `sides`-gon rings (parallel-transported frames), the tip closed to a point. */
function tube(path: {p: THREE.Vector3; r: number}[], sides: number, vertOf: (p: THREE.Vector3) => V, out: V[][], twist = Math.PI / sides) {
  let u = new THREE.Vector3();
  const t0 = path[1].p.clone().sub(path[0].p).normalize(), ref = Math.abs(t0.z) < 0.9 ? new THREE.Vector3(0, 0, 1) : new THREE.Vector3(1, 0, 0);
  u.crossVectors(t0, ref).normalize();
  const rings: V[][] = [];
  path.forEach((s, i) => {
    const t = (i + 1 < path.length ? path[i + 1].p.clone().sub(s.p) : s.p.clone().sub(path[i - 1].p)).normalize();
    u = u.clone().sub(t.clone().multiplyScalar(u.dot(t))).normalize(); const v = new THREE.Vector3().crossVectors(t, u);
    const ring: V[] = [];
    for (let k = 0; k <= sides; k++) { const a = twist + k / sides * Math.PI * 2; ring.push(vertOf(s.p.clone().addScaledVector(u, Math.cos(a) * s.r).addScaledVector(v, Math.sin(a) * s.r))); }
    rings.push(ring);
  });
  gridTris(rings, out);
  const last = rings[rings.length - 1], end = path[path.length - 1], prev = path[path.length - 2], tip = vertOf(end.p.clone().addScaledVector(end.p.clone().sub(prev.p).normalize(), end.r * 0.8));
  for (let k = 0; k < sides; k++) out.push([last[k], tip, last[k + 1]]);
}

// ---------- the head's surface above the rim ----------
/** A point on the skull's outer surface (cap included) above the rim: horizontal angle phi, elevation e (0 = rim,
 *  π/2 = the top); the horizontal radius follows the rim, the height reaches the fit's top plus `out`. */
function skullPoint(rim: Rim, fit: HeadFit, phi: number, e: number, out = 0.006) {
  const ry = Math.max(0.06, fit.top + out - rim.y), r = rim.radius(phi) + out * 0.5;
  const p = new THREE.Vector3(Math.sin(phi) * r * Math.cos(e), ry * Math.sin(e), Math.cos(phi) * r * Math.cos(e));
  const hit = rim.surface?.(p.clone().normalize());
  if (hit) p.setLength(hit + out);
  return p.add(new THREE.Vector3(0, rim.y, rim.cz));
}
/** The point on the skull above rim direction phi at height y (for elevations between rim and top). */
const skullAtHeight = (rim: Rim, fit: HeadFit, phi: number, y: number, out = 0.006) => skullPoint(rim, fit, phi, Math.asin(Math.min(1, Math.max(-1, (y - rim.y) / Math.max(0.06, fit.top + out - rim.y)))), out);

// ---------- the fall ----------
/** Hat brim height (props.ts hatPieces): above it, hair is under the hat. */
const brimOf = (fit: HeadFit) => fit.eye[1] + 0.062;
/** How far the fall's ends rise between locks (alternate columns end higher), so its edge is ragged, not cut straight. */
const JAG = 0.024;
/** How deep (m) a fall is over the back below the shoulders. */
const DEPTH = 0.022;
export function fallPiece(spec: FallSpec, fit: HeadFit, rim: Rim, body: BodyFit): THREE.BufferGeometry {
  const open = (spec.open ?? 55) * Math.PI / 180, flare = spec.flare ?? 0.5, volume = spec.volume ?? 1, wave = spec.wave ?? 0, layers = spec.layers ?? 0;
  const yEnd = lengthY(spec.length, fit, body), yBack = lengthY(spec.back ?? spec.length, fit, body), brim = brimOf(fit);
  const cols = 32, phis = Array.from({length: cols + 1}, (_, j) => lerp(open, Math.PI * 2 - open, j / cols));
  const endOf = (phi: number, j: number) => { const back = smooth(0.35, 0.9, 1 - Math.abs(phi - Math.PI) / (Math.PI - open)); return lerp(yEnd, yBack, back) + (j % 2 ? layers + JAG * (0.6 + 0.8 * hash(j)) : (layers * 0.3 + JAG * 0.25) * hash(j)); };
  const top = Math.max(...phis.map((p, j) => rim.y - endOf(p, j)));
  const nRows = Math.max(4, Math.min(22, Math.round(top / 0.028)));
  // rows from the rim down: each column ends at its own length (rows squeezed toward its end)
  const rows: V[][] = [];
  // below the shoulders the hair is DEPTH deep over the back (thinning to a third at the ends): the outer layer stands
  // that far off the back's limit, an inner layer lies on it (below)
  const shoulderTop = body.neckY + 0.015, deepAt = (y: number, u: number) => smooth(shoulderTop, shoulderTop - 0.06, y) * DEPTH * (1 - 0.67 * u * u);
  for (let i = 0; i <= nRows; i++) rows.push(phis.map((phi, j) => { const y = lerp(rim.y, endOf(phi, j), i / nRows), p = hang(rim, phi, y, body, flare, volume, wave);
    const dz = deepAt(y, i / nRows); if (dz > 0) p.z = Math.min(p.z, backLimit(y, body, p.x) - dz); return vert(p, body, brim); }));
  // a parting: rows over the skull from the part line down to the rim (they cover the cap and frame the face); without
  // one, a few rows climb from the rim onto the cap, so the fall joins the cap instead of standing off it at the rim
  const above: V[][] = [];
  const part = spec.part ?? 'none', centre = new THREE.Vector3(0, rim.y, rim.cz), ry = Math.max(0.06, fit.top + 0.008 - rim.y);
  const skull = rimOf(fit, rim.y); // the landmark ellipse: the rim itself reaches the nose and ears
  const onSkull = (d: THREE.Vector3) => { // onto the skull surface (the cap's, or an ellipsoid through the skull's rim and the top), a little out
    const h = Math.hypot(d.x, d.z), dphi = Math.atan2(d.x, d.z), rh = skull.radius((dphi + Math.PI * 2) % (Math.PI * 2)) * volume;
    const hit = rim.surface?.(d.clone().normalize()), s = hit ? hit / d.length() : 1 / Math.hypot(h / rh, d.y / ry);
    return vert(centre.clone().add(d.multiplyScalar(s * (1 + 0.04 * (volume - 1)) + (hit ? 0.004 / d.length() : 0.02))), body, brim);
  };
  // the rows nearest the rim lean out toward the fall's top row (it covers the ears, wider than the skull above them),
  // so the hair slopes from the skull over the ears instead of leaving a ledge at the rim that reads as a tuft
  const ease = (v: V, j: number, t: number) => vert(v.p.clone().lerp(rows[0][j].p, (1 - t) ** 2), body, brim);
  if (part === 'none') {
    const n = 3, rise = Math.min(0.065, ry * 0.6);
    for (let i = n; i >= 1; i--) { const t = i / n; above.push(phis.map(phi => { const a = rimPoint(rim, phi, 1).sub(centre), b = new THREE.Vector3(Math.sin(phi) * a.length() * 0.85, rise, Math.cos(phi) * a.length() * 0.85); return onSkull(a.multiplyScalar(1 - t).add(b.multiplyScalar(t))); }).map((v, j) => ease(v, j, t))); }
  } else {
    const px = part === 'side' ? 0.045 : 0, n = 6, hairlineY = fit.eye[1] + 0.085;
    const partPoint = (phi: number) => {
      // the part line runs from the front hairline over the top to the crown; columns map onto it by angle
      const u = phi <= Math.PI ? (phi - open) / (Math.PI - open) : (Math.PI * 2 - open - phi) / (Math.PI - open);
      const front = Math.asin(Math.min(1, (hairlineY - rim.y) / Math.max(0.06, fit.top - rim.y))), e = lerp(front, Math.PI * 0.68, u);
      const ry = Math.max(0.06, fit.top + 0.008 - rim.y), rf = rim.radius(0) + 0.004, rb = rim.radius(Math.PI) + 0.004;
      const zr = Math.cos(e) >= 0 ? rf : rb, side = phi <= Math.PI ? 1 : -1;
      return new THREE.Vector3(px + side * 0.004, rim.y + ry * Math.sin(e), rim.cz + Math.cos(e) * zr);
    };
    for (let i = n; i >= 1; i--) {
      const t = i / n;
      above.push(phis.map(phi => { const a = rimPoint(rim, phi, 1).sub(centre), b = partPoint(phi).sub(centre); return onSkull(a.multiplyScalar(1 - t).add(b.multiplyScalar(t))); }).map((v, j) => ease(v, j, t)));
    }
    // the part line itself is a seam between the two halves: split the columns at the back (phi = π)
  }
  const tris: V[][] = [];
  gridTris([...above, ...rows], tris);
  // below the shoulders the fall is a mass, not a sheet: an inner layer on the back's limit, joined to the outer one along
  // the ends and the two side edges, so side-on it reads as hair with depth (a single sheet seen edge-on is a thin pale line)
  const inner = rows.map(row => row.map(v => { const k = smooth(shoulderTop, shoulderTop - 0.06, v.p.y); if (k <= 0) return v;
    const p = v.p.clone(); p.z = lerp(p.z, Math.max(p.z, backLimit(p.y, body, p.x)), k); return vert(p, body, brim); }));
  const deep = (a: V, b: V) => a.p.distanceToSquared(b.p) > 1e-8;
  // only rows below the shoulders (above, the two layers are one); every other column, the inner layer lies on the back
  const first = Math.max(0, inner.findIndex(row => row.some((v, j) => v !== rows[inner.indexOf(row)][j])) - 1);
  if (first >= 0) gridTris(inner.slice(first).map(row => row.filter((_, j) => j % 2 === 0 || j === cols)), tris);
  const last = rows.length - 1;
  for (let j = 0; j < cols; j++) { const a = rows[last][j], b = rows[last][j + 1], c = inner[last][j], d = inner[last][j + 1]; if (deep(a, c) || deep(b, d)) tris.push([a, c, b], [b, c, d]); }
  for (const j of [0, cols]) for (let i = 0; i < last; i++) { const a = rows[i][j], b = rows[i + 1][j], c = inner[i][j], d = inner[i + 1][j]; if (deep(a, c) || deep(b, d)) tris.push([a, c, b], [b, c, d]); }
  return kitGeometry(tris);
}

// ---------- knots ----------
const ELEV = {top: Math.PI * 0.46, crown: Math.PI * 0.3, back: Math.PI * 0.1, nape: -Math.PI * 0.08};
/** A rounded lump (low-poly sphere) of radius r at `at`, squashed along `axis` (its outward direction). */
function lump(at: THREE.Vector3, r: number, axis: THREE.Vector3, squash: number, vertOf: (p: THREE.Vector3) => V, out: V[][], messy = 0, seed = 0) {
  const g = new THREE.IcosahedronGeometry(1, 1), P = g.attributes.position, q = new THREE.Quaternion().setFromUnitVectors(new THREE.Vector3(0, 1, 0), axis.clone().normalize());
  const vs: V[] = [];
  for (let i = 0; i < P.count; i++) {
    const p = new THREE.Vector3().fromBufferAttribute(P, i);
    // a fixed lumpiness for messy knots, the same on every vertex copy (icosahedron triangles are unindexed)
    const k = messy ? 1 + messy * (hash(Math.round(p.x * 50) * 7 + Math.round(p.y * 50) * 13 + Math.round(p.z * 50) * 17 + seed) - 0.5) : 1;
    p.multiplyScalar(r * k); p.y *= squash; p.applyQuaternion(q).add(at); vs.push(vertOf(p));
  }
  for (let i = 0; i < vs.length; i += 3) out.push([vs[i], vs[i + 1], vs[i + 2]]);
}
/** The outward normal of the skull surface near a skull point. */
const outward = (rim: Rim, p: THREE.Vector3) => new THREE.Vector3(p.x, (p.y - rim.y) * 1.4, p.z - rim.cz).normalize();

export function knotPieces(specs: KnotSpec[], fit: HeadFit, rim: Rim, body: BodyFit): THREE.BufferGeometry[] {
  const brim = brimOf(fit), out: THREE.BufferGeometry[] = [];
  for (const spec of specs) {
    const tris: V[][] = [];
    // a knot on top of the head is under a hat as a whole (never half of a bun)
    const vertsAt = (anchorY: number) => (p: THREE.Vector3): V => ({p, w: weightsAt(p.y, body), flag: anchorY > brim ? UNDER_HAT : 0});
    if (spec.kind === 'bun' || spec.kind === 'top-knot' || spec.kind === 'two-buns') {
      const r = spec.size ?? (spec.kind === 'top-knot' ? 0.04 : spec.kind === 'two-buns' ? 0.04 : 0.05);
      const spots = spec.kind === 'two-buns' ? [[Math.PI * 0.62, Math.PI * 0.3], [Math.PI * 1.38, Math.PI * 0.3]] : [[Math.PI, spec.kind === 'top-knot' ? Math.PI * 0.47 : ELEV[spec.at ?? 'crown']]];
      spots.forEach(([phi, e], s) => {
        // a knot sits into the hair under it (SEAT of its radius out from the skull: less for a pair of buns low on the
        // head's curve, which otherwise touch it at a point and float off it seen from behind)
        const seat = spec.kind === 'two-buns' ? 0.36 : 0.62;
        const base = skullPoint(rim, fit, phi, e, 0), n = outward(rim, base), c = base.clone().addScaledVector(n, r * seat);
        const v = vertsAt(base.y);
        lump(c, r, n, spec.kind === 'top-knot' ? 1.15 : spec.kind === 'two-buns' ? 0.72 : 0.82, v, tris, spec.messy ? 0.5 : 0, s * 31);
        // a band where the knot meets the head
        tube([{p: base.clone().addScaledVector(n, -0.004), r: r * (spec.kind === 'two-buns' ? 0.8 : 0.55)}, {p: base.clone().addScaledVector(n, r * 0.18), r: r * (spec.kind === 'two-buns' ? 0.75 : 0.5)}], 8, v, tris);
        if (spec.messy) lump(c.clone().addScaledVector(n, r * 0.25).add(new THREE.Vector3(r * 0.3, r * 0.2, 0)), r * 0.62, n, 0.9, v, tris, 0.6, 5);
      });
      if (spec.messy) for (const sx of [-1, 1]) {
        // two loose strands by the temples, down to the jaw
        const phi = sx > 0 ? 1.0 : Math.PI * 2 - 1.0, path: {p: THREE.Vector3; r: number}[] = [];
        for (let i = 0; i <= 5; i++) { const y = lerp(rim.y + 0.04, fit.eye[1] - 0.09, i / 5); const p = i === 0 ? skullAtHeight(rim, fit, phi, y, 0.004) : rimPoint(rim, phi, 0.93 + 0.03 * i / 5); p.y = y; path.push({p, r: lerp(0.007, 0.004, i / 5)}); }
        tube(path, 3, p => ({p, w: weightsAt(p.y, body), flag: 0}), tris);
      }
    } else if (spec.kind === 'ponytail') {
      const at = spec.at ?? 'crown', base = skullPoint(rim, fit, Math.PI, ELEV[at], 0), n = outward(rim, base), r0 = spec.size ?? 0.034, yEnd = lengthY(spec.length ?? 'shoulder', fit, body);
      const tie = base.clone().addScaledVector(n, 0.012), path: {p: THREE.Vector3; r: number}[] = [{p: base.clone().addScaledVector(n, -0.004), r: r0 * 0.5}, {p: tie, r: r0 * 0.5}];
      // out from the tie, then down the back of the head and the back, kept clear of both
      const start = tie.clone().addScaledVector(n, 0.03).add(new THREE.Vector3(0, -0.01, 0)), steps = Math.max(5, Math.round((start.y - yEnd) / 0.035));
      const headBack = rim.cz - rim.radius(Math.PI);
      for (let i = 0; i <= steps; i++) {
        const t = i / steps, y = lerp(start.y, yEnd, t), r = r0 * (t < 0.3 ? lerp(0.85, 1.05, t / 0.3) : lerp(1.05, 0.3, (t - 0.3) / 0.7));
        let z = Math.min(lerp(start.z, headBack - 0.02, smooth(0, 0.35, t)), backLimit(y, body) - r);
        if (y < body.chestY + 0.03) z = lerp(z, backLimit(y, body) - r, 0.6);
        path.push({p: new THREE.Vector3(0, y, z), r});
      }
      tube(path, 6, vertsAt(-Infinity), tris);
    } else {
      // braids: chains of squashed octahedra. Two braids from behind the ears over the shoulders onto the chest;
      // one braid from the nape down the back.
      const yEnd = lengthY(spec.length ?? 'chest', fit, body), r = spec.size ?? (spec.kind === 'braid' ? 0.021 : 0.018), chains: THREE.Vector3[][] = [];
      if (spec.kind === 'two-braids') for (const sx of [-1, 1]) {
        const phi = sx > 0 ? Math.PI * 0.62 : Math.PI * 1.38, ear = rimPoint(rim, phi, 1.0); ear.y = fit.eye[1] - 0.02;
        const shoulder = new THREE.Vector3(sx * 0.105, body.neckY + 0.02, body.back + 0.13), chest = new THREE.Vector3(sx * 0.1, body.chestY + 0.03, 0.19), end = new THREE.Vector3(sx * 0.095, yEnd, 0.2);
        chains.push(catmull([ear, new THREE.Vector3(sx * (Math.abs(ear.x) + 0.012), (ear.y + shoulder.y) / 2 + 0.01, ear.z - 0.01), shoulder.add(new THREE.Vector3(0, 0.035, 0)), chest, end], 0.025));
      } else {
        const nape = skullPoint(rim, fit, Math.PI, ELEV.nape, 0.004);
        const pts = [nape, new THREE.Vector3(0, body.neckY + 0.01, backLimit(body.neckY + 0.01, body) - r), new THREE.Vector3(0, body.chestY + 0.04, backLimit(body.chestY + 0.04, body) - r), new THREE.Vector3(0, yEnd, backLimit(yEnd, body) - r * 0.6)];
        chains.push(catmull(pts, 0.025));
      }
      for (const pts of chains) braid(pts, r, p => ({p, w: weightsAt(p.y, body), flag: 0}), tris, spec.kind === 'two-braids' ? clearChest(body) : undefined);
    }
    out.push(kitGeometry(tris));
  }
  return out;
}
/** A braid worn in front stays in front of the chest: z at least the frame's chest front plus the link radius. */
const clearChest = (body: BodyFit) => (p: THREE.Vector3, r: number) => { if (p.y < body.neckY - 0.02) p.z = Math.max(p.z, (p.y < body.chestY + 0.06 ? 0.2 : 0.17) + r * 0.3); };
/** Points every `step` metres along a Catmull-Rom curve through `pts`. */
function catmull(pts: THREE.Vector3[], step: number) {
  const curve = new THREE.CatmullRomCurve3(pts, false, 'centripetal'), n = Math.max(3, Math.round(curve.getLength() / step));
  return curve.getSpacedPoints(n);
}
/** Rounded links along the points, alternately leaning left and right (a three-strand braid's lobes), overlapping, tapered:
 *  each a six-sided lens (two rings between pointed ends), flatter front to back. */
function braid(pts: THREE.Vector3[], r: number, vertOf: (p: THREE.Vector3) => V, out: V[][], adjust?: (p: THREE.Vector3, r: number) => void) {
  const SIDES = 6, PROFILE = [[-0.85, 0], [-0.35, 0.95], [0.4, 0.9], [1, 0]] as const; // (along the lobe in `len`, radius in `rr`)
  for (let i = 0; i < pts.length; i++) {
    const p = pts[i].clone(), t = (i + 1 < pts.length ? pts[i + 1].clone().sub(pts[i]) : pts[i].clone().sub(pts[i - 1])).normalize();
    const taper = i > pts.length - 3 ? 0.65 : 1, rr = r * taper; adjust?.(p, rr);
    const side = new THREE.Vector3().crossVectors(t, Math.abs(t.z) < 0.9 ? new THREE.Vector3(0, 0, 1) : new THREE.Vector3(1, 0, 0)).normalize(), up = new THREE.Vector3().crossVectors(side, t);
    // each lobe leans across the braid, alternately left and right, and sits a little toward its lean
    const lean = i % 2 ? 1 : -1, len = 0.019, tl = t.clone().applyAxisAngle(up, lean * 0.3), s2 = new THREE.Vector3().crossVectors(up, tl).normalize();
    const c = p.clone().addScaledVector(side, lean * rr * 0.12);
    const rings = PROFILE.map(([a, k]) => { const at = c.clone().addScaledVector(tl, a * len);
      return k ? Array.from({length: SIDES}, (_, j) => { const ang = (j + 0.5) / SIDES * Math.PI * 2; return vertOf(at.clone().addScaledVector(s2, Math.cos(ang) * rr * k).addScaledVector(up, Math.sin(ang) * rr * k * 0.75)); }) : [vertOf(at)]; });
    const [tail, a, b, head] = rings;
    for (let k = 0; k < SIDES; k++) { const k1 = (k + 1) % SIDES; out.push([tail[0], a[k1], a[k]], [a[k], a[k1], b[k1]], [a[k], b[k1], b[k]], [b[k], b[k1], head[0]]); }
  }
}

// ---------- locs ----------
export function locsPiece(spec: LocsSpec, fit: HeadFit, rim: Rim, body: BodyFit): THREE.BufferGeometry {
  const count = Math.max(8, Math.min(12, spec.count)), r = spec.thick ?? 0.012, yEnd = lengthY(spec.length, fit, body), brim = brimOf(fit), tris: V[][] = [];
  const open = 50 * Math.PI / 180;
  for (let k = 0; k < count; k++) {
    const phi = lerp(open, Math.PI * 2 - open, (k + 0.5) / count), path: {p: THREE.Vector3; r: number}[] = [];
    // from near the crown over the skull to the rim, then hanging like a fall strand
    const e0 = lerp(Math.PI * 0.42, Math.PI * 0.3, Math.abs(k - (count - 1) / 2) / count);
    for (let i = 0; i <= 3; i++) path.push({p: skullPoint(rim, fit, phi, lerp(e0, 0.05, i / 3), r * 0.6), r});
    const end = yEnd - 0.02 * hash(k), steps = Math.max(2, Math.round((rim.y - end) / 0.04));
    for (let i = 1; i <= steps; i++) { const y = lerp(rim.y, end, i / steps); path.push({p: hang(rim, phi, y, body, 0.35, 1, 0).add(new THREE.Vector3(0, 0, 0)).multiply(new THREE.Vector3(1, 1, 1)), r: r * (i === steps ? 0.8 : 1)}); }
    // the strand's centre is a radius out from the fall line, so the tube clears the head and back
    for (const s of path.slice(4)) { const o = new THREE.Vector3(s.p.x, 0, s.p.z - rim.cz).normalize(); s.p.addScaledVector(o, r * 0.8); s.p.z = Math.min(s.p.z, backLimit(s.p.y, body) - r * 0.6); }
    tube(path, 4, p => vert(p, body, brim), tris, Math.PI / 4 + phi);
  }
  return kitGeometry(tris);
}

/** Every piece of a recipe style this file draws (fall, knots, locs), fitted to the head (`head`: the face part and
 *  the cap, for the rim) and the frame. Empty for a style id not in LONG_STYLES. */
export function longStylePieces(id: string, fit: HeadFit, body: BodyFit, head: THREE.BufferGeometry[]): THREE.BufferGeometry[] {
  const style = LONG_STYLES[id]; if (!style) return [];
  const rim = rimFromHead(fit, rimY(fit), head);
  return [...(style.fall ? [fallPiece(style.fall, fit, rim, body)] : []), ...(style.knots ? knotPieces(style.knots, fit, rim, body) : []), ...(style.locs ? [locsPiece(style.locs, fit, rim, body)] : [])];
}


/** One line per style (tools/humanoid/look-catalogue.mjs merges this with hair.ts's). */
export const HAIR_DESCRIPTIONS: Readonly<Record<string, string>> = Object.fromEntries(Object.entries(LONG_STYLES).map(([id, s]) => [id, s.description.replace(/\.$/, '').replace(/^./, c => c.toLowerCase())]));
/** This file's styles as part A's second recipe table (hair.ts hairPieces `extra`): A draws the cap (the style's hairline)
 *  and fringe, then these pieces, fitted to the head with that cap (the rim) and to the frame and top (the body fit). */
export const LONG_HAIR: HairTable = {
  styles: LONG_STYLES,
  pieces: (id, f, cap) => longStylePieces(id, headFitOf(f), bodyFitOf(f), [f.face, ...cap]),
};
/** The head fit on part A's skull ellipsoid: the face part's landmarks put the head's centre at the face on a face without
 *  the back of its skull (the women's pack, `soft`), which would push the fall and parting forward off the forehead. */
export const headFitOf = (f: HairFit): HeadFit => ({...f.head, cz: f.centre.z, rx: Math.max(f.head.rx, f.radii.x), rz: f.radii.z, top: Math.max(f.head.top, f.centre.y + f.radii.y)});
/** The body fit from part A's HairFit: its bones, the neck and chest joint heights and the look's top's back. */
export const bodyFitOf = (f: HairFit): BodyFit => ({bones: f.bones, neckY: f.joints.neck[1], chestY: f.joints.chest[1], back: f.back});
