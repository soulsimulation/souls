// composeHumanoid: a core/humanoid@2 look → a people.ts Template. One shared rig per frame (skeleton + the
// 51 clips, loaded once), the look's kit parts (merged per slot: head = face + hair + hat + glasses, top = top +
// bag, bottom, shoes → four draws), one palette material. fit/fitArms/measureWalk/createRig run unchanged via
// people.ts templateFromParts. Identical looks share one template; parts and merged geometry are shared.
import * as THREE from 'three';
import {calfMissing,calfSkin} from './calves.ts';
import {dressTop, dressBottom, dressShoes, topGarments, bottomGarments, withHems, hasHem} from './garments.ts';
import type {GLTFLoader} from 'three/addons/loaders/GLTFLoader.js';
import {clone as cloneSkinned} from 'three/addons/utils/SkeletonUtils.js';
import {templateFromPartsAsync, type Template} from '../../../../mars/viewer/app/engine-view/people.ts';
import {resolveLook, lookKey, paletteOf, HEADGEAR_FACES, SHAPE_KEYS, type Look, type Slot} from './look.ts';
import {humanoidMaterial} from './material.ts';
import {BASE} from '../base-path.ts';
import {withRetry, type RetryOptions} from '../../../../mars/viewer/lib/retry.ts';
import {hairPieces, isRecipeHair, trimKitHair, type HairRig} from './hair.ts';
import {LONG_HAIR} from './hair-long.ts';
import {openArms} from './arms.ts';
import {toneHair} from './hair-tone.ts';
import {hatPieces, glassesPieces, bagPieces, skinned, facialHairLayers, facialHairPieces, HAT_HIDES, maskLayer, scarfWrap, scarfEndPieces, gloveLayer, earringPieces, necklacePieces, type HeadFit} from './props.ts';

type Landmarks = {min: number[]; max: number[]; cz?: number; rx?: number; rz?: number; top?: number; eye?: [number, number, number]; eyeX?: number; templeX?: number; back?: number; front?: number};
type PartEntry = {label: string; native: string; tris: number; verts: number; licence: string; files: Record<string, {file: string; bytes: number; sha256: string}>; landmarks: Record<string, Landmarks>};
export type KitManifest = {contract: 'humanoid-kit/1'; version: number; slots: string[]; licence: string;
  frames: Record<string, {rig: string; bytes: number; sha256: string; bones: number; clips: number; joints: Record<string, [number, number, number]>; index: {head: number; chest: number; hips: number; torso: number}}>;
  parts: Record<string, Record<string, PartEntry>>; presets: Record<string, {palette: Partial<Record<Slot, number[]>>}>};
/** A frame's rig: armature, bind inverses, clips, and per bone its rest joint and its first child joint (kit space). */
type Rig = {root: THREE.Object3D; ib: THREE.Matrix4[]; clips: THREE.AnimationClip[]; names: string[]; joints: THREE.Vector3[]; ends: (THREE.Vector3 | null)[]};
// under the app's prefix: at sim.eden.art/worlds the root /modular/* belongs to the other release, which has no kit
export const KIT_URL = `${BASE}/modular/humanoid/`;
const HIDE_UNDER_HAT = 1;
/** Faces whose helmet or visor covers the face: no facial hair or mask. */
const COVERED_FACES = new Set(['spacesuit', 'swat']);
const HAND_BONE = /^(Wrist|Thumb|Index|Middle|Ring|Pinky)\d?[LR]$/;
const earrings = (look: Look) => look.jewellery === 'earrings' || look.jewellery === 'both';
const necklace = (look: Look) => look.jewellery === 'necklace' || look.jewellery === 'both';
const ARM_TRACK = /^(LowerArm|Wrist)[LR]\.position$/;

/** Merge kit-format geometries (position f32, normal i8n, skinIndex u8, skinWeight u8n, hinfo u8) into one. */
export function mergeParts(geos: THREE.BufferGeometry[]): THREE.BufferGeometry {
  const n = geos.reduce((a, g) => a + g.attributes.position.count, 0), idx = geos.reduce((a, g) => a + (g.index ? g.index.count : 0), 0);
  const out = new THREE.BufferGeometry();
  const spec = {position: [Float32Array, 3, false], normal: [Int8Array, 3, true], skinIndex: [Uint8Array, 4, false], skinWeight: [Uint8Array, 4, true], hinfo: [Uint8Array, 4, false]} as const;
  const attrs = Object.fromEntries(Object.entries(spec).map(([k, [T, size, norm]]) => [k, new THREE.BufferAttribute(new T(n * size), size, norm)])) as Record<keyof typeof spec, THREE.BufferAttribute>;
  const index = new (n < 65536 ? Uint16Array : Uint32Array)(idx);
  let v = 0, t = 0;
  for (const g of geos) {
    const c = g.attributes.position.count;
    for (const [k, a] of Object.entries(attrs)) {
      const src = g.getAttribute(k); if (!src) throw Error('kit geometry lacks ' + k);
      for (let i = 0; i < c; i++) for (let j = 0; j < a.itemSize; j++) a.setComponent(v + i, j, src.getComponent(i, j));
    }
    if (g.index) for (let i = 0; i < g.index.count; i++) index[t++] = g.index.getX(i) + v;
    v += c;
  }
  for (const [k, a] of Object.entries(attrs)) out.setAttribute(k, a);
  out.setIndex(new THREE.BufferAttribute(index, 1));
  return out;
}
/** Copy without the triangles whose vertices are flagged (e.g. a mohawk's spike under a hat). */
function withoutFlag(g: THREE.BufferGeometry, flag: number): THREE.BufferGeometry {
  const info = g.getAttribute('hinfo'), keep: number[] = [], I = g.index!;
  for (let i = 0; i < I.count; i += 3) { const a = I.getX(i), b = I.getX(i + 1), c = I.getX(i + 2); if (!((info.getW(a) | info.getW(b) | info.getW(c)) & flag)) keep.push(a, b, c); }
  const out = g.clone(); out.setIndex(keep); return out;
}
/** Girth per bone for `build` (0 = untouched): the trunk widens about the body's vertical axis, limbs about their
 *  bone line; hands, feet and head keep their size. Blended by skin weight, so seams between parts stay closed. */
const GIRTH: Record<string, [number, 'trunk' | 'limb']> = {
  Hips: [1, 'trunk'], Abdomen: [1, 'trunk'], Torso: [1, 'trunk'], Chest: [1, 'trunk'], Neck: [0.45, 'trunk'], ShoulderL: [0.7, 'trunk'], ShoulderR: [0.7, 'trunk'],
  UpperArmL: [0.85, 'limb'], UpperArmR: [0.85, 'limb'], LowerArmL: [0.55, 'limb'], LowerArmR: [0.55, 'limb'],
  UpperLegL: [1, 'limb'], UpperLegR: [1, 'limb'], LowerLegL: [0.7, 'limb'], LowerLegR: [0.7, 'limb'],
};
/** A copy of `g` widened (build > 1) or slimmed (build < 1) by the GIRTH table in the rig's rest (bind) space. */
export function withGirth(g: THREE.BufferGeometry, build: number, rig: Pick<Rig, 'names' | 'joints' | 'ends'>): THREE.BufferGeometry {
  if (build === 1) return g;
  const out = g.clone(), P = out.attributes.position, J = out.attributes.skinIndex, W = out.attributes.skinWeight, k = build - 1;
  const spec = rig.names.map((n, i) => { const e = GIRTH[n]; if (!e) return null; const end = rig.ends[i]; const dir = e[1] === 'limb' && end ? end.clone().sub(rig.joints[i]).normalize() : null; return {g: e[0], at: rig.joints[i], dir}; });
  const p = new THREE.Vector3(), d = new THREE.Vector3(), off = new THREE.Vector3();
  for (let i = 0; i < P.count; i++) {
    p.fromBufferAttribute(P, i); d.set(0, 0, 0);
    for (let c = 0; c < 4; c++) {
      const w = W.getComponent(i, c), s = w > 0 ? spec[J.getComponent(i, c)] : null; if (!s) continue;
      off.subVectors(p, s.at);
      if (s.dir) off.addScaledVector(s.dir, -off.dot(s.dir)); else off.y = 0;
      d.addScaledVector(off, w * s.g);
    }
    P.setXYZ(i, p.x + k * d.x, p.y + k * d.y, p.z + k * d.z);
  }
  return out;
}
/** Looks v2 body shape, per bone in the rig's rest (bind) space like `build`, blended by skin weight so seams stay closed:
 *  chest and hips widen the trunk about the vertical axis (hips also widen and spread the thighs, tapering to the knee), weight fills
 *  trunk and limbs (below), and shoulders move each arm chain outward along x (≤ 3.6 cm: the arm still pivots at its own joint)
 *  with the shoulder blades widened to meet it. Hands, feet, head unchanged. */
const SHAPE: Record<'chest' | 'hips' | 'thin', Record<string, [number, 'trunk' | 'limb']>> = {
  chest: {Chest: [1.7, 'trunk'], Torso: [1.1, 'trunk'], ShoulderL: [0.6, 'trunk'], ShoulderR: [0.6, 'trunk'], Abdomen: [0.35, 'trunk']},
  hips: {Hips: [1.5, 'trunk'], Body: [1.3, 'trunk'], Abdomen: [1.2, 'trunk'], Torso: [0.4, 'trunk'], UpperLegL: [1.3, 'limb'], UpperLegR: [1.3, 'limb'], LowerLegL: [0.3, 'limb'], LowerLegR: [0.3, 'limb']},
  // weight below 1 slims the trunk (the limbs: LIMB_FILL)
  thin: {Abdomen: [1, 'trunk'], Body: [0.9, 'trunk'], Torso: [0.9, 'trunk'], Hips: [0.9, 'trunk'], Chest: [0.8, 'trunk'], Neck: [0.5, 'trunk']},
};
/** Weight (looks fix round): limbs fill about their bone line by [at weight 1, per unit above 1, per unit below 1]. The kit's
 *  limbs are a stick figure's, so an average adult (1) already carries `at 1`; below 1 it gives back FADE of that by 0.8 (slim, not a stick).
 *  INNER: the share of fill on the side facing the body (an arm's underside in the T bind pose, a thigh's inside), so heavy
 *  arms and thighs grow outward and forward instead of into the trunk and each other. */
const LIMB_FILL: Record<string, readonly [number, number, number]> = {UpperArm: [0.42, 1.3, 0.25], LowerArm: [0.26, 0.8, 0.2], UpperLeg: [0.2, 1.3, 0.2], LowerLeg: [0.15, 0.8, 0.2]};
const INNER = 0.5, FADE = 0.55, THIGH_IN = 0.8, THIGH_OUT = 0.6;
/** Weight above 1 bows the arm out from a wider trunk (m per unit of weight, at the elbow; nothing at the shoulder joint or the
 *  wrist, so the hand stays where the pose puts it): the T bind pose's +y is the arm's outer side when it hangs. */
const ARM_BOW = 0.12;
/** Weight above 1 fills the trunk as a field over height, so the belly is one rounded swell, not a step at a bone: per unit of
 *  weight, the trunk's half-width (x), front (z > axis) and back grow by these shares, at heights t (0 at the hip joint, 1 at the
 *  neck), smoothstepped between knots. The belly peaks low and forward; the neck thickens; the shoulder line hardly moves. */
const TRUNK_FIELD: readonly (readonly [number, number, number, number])[] = [
  [-0.6, 0.15, 0, 0.1], [-0.25, 0.6, 0.8, 0.35], [0, 1.15, 1.7, 0.45], [0.16, 1.45, 2.6, 0.5], [0.36, 1.3, 2.0, 0.47], [0.6, 0.9, 0.9, 0.42],
  [0.8, 0.45, 0.55, 0.32], [0.93, 0.15, 0.3, 0.25], [1.02, 0.5, 0.55, 0.5], [1.15, 0.35, 0.4, 0.3]];
const TRUNK_BONES: Record<string, number> = {Body: 1, Hips: 1, Abdomen: 1, Torso: 1, Chest: 1, Neck: 1, ShoulderL: 0.6, ShoulderR: 0.6};
/** The thighs take the field's forward part only, so cloth draped from the belly (a skirt, a long hem) and the front of the
 *  upper thigh come forward with the belly instead of leaving a shelf at the waistband. */
const TRUNK_FRONT_BONES: Record<string, number> = {UpperLegL: 0.8, UpperLegR: 0.8};
/** How far below the hip joint (m) a heavy thigh still comes forward with the belly. */
const THIGH_FRONT = 0.14;
function fieldAt(t: number): readonly [number, number, number] {
  const K = TRUNK_FIELD; if (t <= K[0][0]) return [K[0][1], K[0][2], K[0][3]]; if (t >= K[K.length - 1][0]) { const e = K[K.length - 1]; return [e[1], e[2], e[3]]; }
  let i = 0; while (t > K[i + 1][0]) i++; const a = K[i], b = K[i + 1], u = (t - a[0]) / (b[0] - a[0]), s = u * u * (3 - 2 * u);
  return [a[1] + (b[1] - a[1]) * s, a[2] + (b[2] - a[2]) * s, a[3] + (b[3] - a[3]) * s];
}
/** The limb fill of one bone at `weight` (0 = the kit's limb). */
export function limbFill(bone: string, weight: number): number {
  const e = LIMB_FILL[bone.replace(/[LR]$/, '')]; if (!e) return 0;
  return e[0] * (1 - FADE * Math.min(1, Math.max(0, (1 - weight) / 0.2))) + (weight > 1 ? e[1] * (weight - 1) : e[2] * (weight - 1));
}
const smooth01 = (v: number) => { const c = Math.min(1, Math.max(0, v)); return c * c * (3 - 2 * c); };
/** A shin's fill along it (0 ankle, 1 knee): 0.2 at the ankle, full at the calf, 0.55 at the knee (the thigh's there). */
const shinTaper = (u: number) => u < 0.65 ? 0.2 + 0.8 * smooth01(u / 0.65) : 1 - 0.45 * smooth01((u - 0.65) / 0.35);
/** Weight above 1 moves each knee out by this much per unit (full thighs hold them apart). */
const KNEE_APART = 0.025;
/** The trunk field moves a point at most this far out from the spine's line (x, front, back): cloth hanging past the body (a
 *  skirt's flare, a hem) moves with the body under it, not further. In front the move eases off toward the reach (tanh), so
 *  a hem hanging forward of the belly from the bust moves about as far as the belly under it, not into a shelf. */
const TRUNK_REACH = [0.18, 0.12, 0.14] as const;
const LIMB_REACH = 0.08; // a limb fills as one at most this thick: cloth draped past it (a hem over a shoe) moves no further
const ARM_CHAIN = /^(Shoulder|UpperArm|LowerArm|Wrist|Thumb\d|Index\d|Middle\d|Ring\d|Pinky\d)([LR])$/;
const SHOULDER_SHIFT = 0.3; // m per unit of `shoulders` (1.12 moves each arm out 3.6 cm)
export function withShape(g: THREE.BufferGeometry, look: Pick<Look, 'shoulders' | 'chest' | 'hips' | 'weight'>, rig: Pick<Rig, 'names' | 'joints' | 'ends'>): THREE.BufferGeometry {
  const out = g.clone(), P = out.attributes.position, J = out.attributes.skinIndex, W = out.attributes.skinWeight;
  const at = (n: string) => rig.joints[rig.names.indexOf(n)];
  // a shin's line runs from the knee to the foot joint (the rig's LowerLeg has no child bone)
  const endOf = (n: string, i: number) => rig.ends[i] ?? (/^LowerLeg[LR]$/.test(n) ? at('Foot' + n.slice(-1)) ?? null : null);
  const boneOf = (n: string, i: number, g: number, mode: 'trunk' | 'limb') => { const end = endOf(n, i); return {g, mode, at: rig.joints[i], dir: mode === 'limb' && end ? end.clone().sub(rig.joints[i]).normalize() : null,
    side: /^(Upper|Lower)Leg[LR]$/.test(n) ? (n.endsWith('L') ? 1 : -1) : 0, thigh: /^UpperLeg/.test(n) && end ? {knee: end.y, hip: rig.joints[i].y} : null, arm: /^(Upper|Lower)Arm[LR]$/.test(n), shin: /^LowerLeg/.test(n) && end ? {ankle: end.y, knee: rig.joints[i].y} : null}; };
  const specs = (['chest', 'hips'] as const).filter(k => look[k] !== 1).map(k => ({k: look[k] - 1, bones: rig.names.map((n, i) => { const e = SHAPE[k][n]; return e ? boneOf(n, i, e[0], e[1]) : null; })}));
  if (look.weight < 1) specs.push({k: look.weight - 1, bones: rig.names.map((n, i) => { const e = SHAPE.thin[n]; return e ? boneOf(n, i, e[0], e[1]) : null; })});
  specs.push({k: 1, bones: rig.names.map((n, i) => { const f = limbFill(n, look.weight); return f ? boneOf(n, i, f, 'limb') : null; })});
  // the trunk field above weight 1: membership per bone, heights from the hip joint to the neck, about the spine's line
  const heavy = Math.max(0, look.weight - 1), member = rig.names.map(n => TRUNK_BONES[n] ?? 0), front = rig.names.map(n => TRUNK_FRONT_BONES[n] ?? 0);
  const hipY = at('UpperLegL')?.y ?? 0.95, neckY = at('Neck')?.y ?? 1.51, spine = ['Hips', 'Abdomen', 'Torso', 'Chest', 'Neck'].map(at).filter(Boolean).map(v => [v.y, v.z] as const);
  const axisZ = (y: number) => { if (y <= spine[0][0]) return spine[0][1]; for (let k = 1; k < spine.length; k++) if (y <= spine[k][0]) { const u = (y - spine[k - 1][0]) / (spine[k][0] - spine[k - 1][0]); return spine[k - 1][1] + u * (spine[k][1] - spine[k - 1][1]); } return spine[spine.length - 1][1]; };
  // shoulders: arm chain bones carry the full shift, the shoulder (blade) bone half of it
  const arm = rig.names.map(n => { const m = n.match(ARM_CHAIN); return m ? {side: m[2] === 'L' ? 1 : -1, w: m[1] === 'Shoulder' ? 0.5 : 1} : null; }), dx = (look.shoulders - 1) * SHOULDER_SHIFT;
  // hips also spread the thighs: full at the hip joint, falling off as the square toward the knee (the outline curves at
  // the hip rather than bowing the thigh), nothing at the knee (feet stay where the gait puts them) and
  // nothing 10 cm above the hip joint (a top's hem still covers the trousers' waist)
  const legs = (['L', 'R'] as const).map(sd => ({side: sd === 'L' ? 1 : -1, up: rig.names.indexOf('UpperLeg' + sd), low: rig.names.indexOf('LowerLeg' + sd), hip: rig.joints[rig.names.indexOf('UpperLeg' + sd)]?.y ?? 0.9, knee: rig.joints[rig.names.indexOf('LowerLeg' + sd)]?.y ?? 0.5, ankle: at('Foot' + sd)?.y ?? 0.08})), hx = (look.hips - 1) * 0.22;
  // full thighs hold the knees apart: past weight 1 each knee moves out (KNEE_APART per unit), fading to nothing at the
  // ankle and at the hip joint, so the feet stay where the gait puts them and a heavy body does not stand knock-kneed
  const kx = Math.max(0, look.weight - 1) * KNEE_APART + Math.max(0, hx) * 0.15;
  const bow = rig.names.map((n, i) => /^(Upper|Lower)Arm[LR]$/.test(n) ? 1 : 0), sx0 = at('UpperArmL')?.x ?? 0.15, sx1 = at('WristL')?.x ?? 0.57;
  const p = new THREE.Vector3(), d = new THREE.Vector3(), off = new THREE.Vector3(); let moved = false;
  for (let i = 0; i < P.count; i++) {
    p.fromBufferAttribute(P, i); d.set(0, 0, 0);
    if (heavy) { let m = 0; for (let c = 0; c < 4; c++) m += W.getComponent(i, c) * bow[J.getComponent(i, c)];
      if (m > 0) { const u = (Math.abs(p.x) - sx0) / (sx1 - sx0);
        d.y += m * heavy * ARM_BOW * smooth01(u / 0.45) * smooth01((1 - u) / 0.35); } }
    if (hx) for (const l of legs) for (let c = 0; c < 4; c++) if (J.getComponent(i, c) === l.up) { const t = p.y > l.hip ? Math.max(0, 1 - (p.y - l.hip) / 0.1) : Math.min(1, Math.max(0, (p.y - l.knee) / (l.hip - l.knee))) ** 2; d.x += l.side * W.getComponent(i, c) * hx * t; }
    if (kx) for (const l of legs) for (let c = 0; c < 4; c++) { const j = J.getComponent(i, c); if (j !== l.up && j !== l.low) continue;
      const t = p.y >= l.knee ? smooth01((l.hip - p.y) / (l.hip - l.knee)) : smooth01((p.y - l.ankle) / (l.knee - l.ankle)); d.x += l.side * W.getComponent(i, c) * kx * t; }
    for (const s of specs) for (let c = 0; c < 4; c++) {
      const w = W.getComponent(i, c), b = w > 0 ? s.bones[J.getComponent(i, c)] : null; if (!b) continue;
      off.subVectors(p, b.at);
      if (b.dir) { off.addScaledVector(b.dir, -off.dot(b.dir)); if (off.length() > LIMB_REACH) off.setLength(LIMB_REACH); } else off.y = 0;
      // fill on the body's side is damped: an arm's underside (T pose), a thigh's inside
      // a thigh's fill: the inside damped (INNER), the outside by THIGH_OUT, so a full thigh grows forward, back and in
      // toward the other (they meet) more than out to the side, and the outline runs from the hip to the knee without bowing
      if (b.arm && off.y < 0) off.y *= INNER; if (b.side && off.x * b.side < 0) off.x *= b.thigh ? THIGH_IN : INNER; else if (b.thigh && off.x * b.side > 0) off.x *= THIGH_OUT;
      // a shin fills at the calf, hardly at the ankle (a trouser cuff stays near the shoe) and less at the knee; a thigh fills
      // less toward the knee, so knee and calf meet without a lump
      const taper = b.shin ? shinTaper((p.y - b.shin.ankle) / (b.shin.knee - b.shin.ankle))
        : b.thigh ? 0.55 + 0.45 * Math.min(1, Math.max(0, (p.y - b.thigh.knee) / (b.thigh.hip - b.thigh.knee))) : 1;
      d.addScaledVector(off, w * b.g * s.k * taper);
    }
    if (heavy) { let m = 0, mf = 0; for (let c = 0; c < 4; c++) { const w = W.getComponent(i, c), j = J.getComponent(i, c); m += w * member[j]; mf += w * front[j]; }
      // a thigh comes forward with the belly over its top only (THIGH_FRONT below the hip joint), so a heavy thigh is not
      // pushed into a bowling pin that narrows to the knee
      if (mf > 0) mf *= smooth01((p.y - (hipY - THIGH_FRONT)) / THIGH_FRONT);
      if (m + mf > 0) { const [sx, sf, sb] = fieldAt((p.y - hipY) / (neckY - hipY)), oz = p.z - axisZ(p.y);
        d.x += m * heavy * sx * Math.sign(p.x) * Math.min(Math.abs(p.x), TRUNK_REACH[0]); d.z += oz > 0 ? (m + mf) * heavy * sf * TRUNK_REACH[1] * Math.tanh(oz / TRUNK_REACH[1]) : m * heavy * sb * Math.max(oz, -TRUNK_REACH[2]); } }
    if (dx) for (let c = 0; c < 4; c++) { const w = W.getComponent(i, c), a = w > 0 ? arm[J.getComponent(i, c)] : null; if (a) d.x += a.side * a.w * w * dx; }
    if (d.x || d.y || d.z) { moved = true; P.setXYZ(i, p.x + d.x, p.y + d.y, p.z + d.z); }
  }
  return moved ? out : g;
}
/** Scale the head about its joint per axis (x width, y length, z depth), per vertex by its Head-bone weight (clips key the
 *  Head bone's scale), so hair, hats and glasses follow. */
function scaleHead(g: THREE.BufferGeometry, s: readonly [number, number, number], joint: [number, number, number], head: number) {
  if (s.every(v => v === 1)) return g;
  const P = g.attributes.position, J = g.attributes.skinIndex, W = g.attributes.skinWeight;
  for (let i = 0; i < P.count; i++) {
    let w = 0; for (let k = 0; k < 4; k++) if (J.getComponent(i, k) === head) w += W.getComponent(i, k);
    if (!w) continue;
    P.setXYZ(i, joint[0] + (P.getX(i) - joint[0]) * (1 + w * (s[0] - 1)), joint[1] + (P.getY(i) - joint[1]) * (1 + w * (s[1] - 1)), joint[2] + (P.getZ(i) - joint[2]) * (1 + w * (s[2] - 1)));
  }
  return g;
}
/** Weight above 1 widens the lower face a little (jaw units per unit of weight). JAW_GAIN: x scale at the chin per jaw unit. */
const HEAVY_JAW = 0.25, CHEEK_DROP = 0.03, JAW_DROP = 0.08, JAW_GAIN = 2.5;
/** The jaw of a face part: x below the eye line scales about the face's middle, from nothing at the cheekbones (CHEEK_DROP
 *  below the eyes) to full at the jaw's corner (JAW_DROP below them) and under it, by Head-bone weight (the neck keeps its width).
 *  A copy; the kit's `face` is shared. */
export function withJaw(face: THREE.BufferGeometry, jaw: number, eyeY: number, head: number): THREE.BufferGeometry {
  if (jaw === 1) return face;
  const out = face.clone(), P = out.attributes.position, J = out.attributes.skinIndex, W = out.attributes.skinWeight;
  for (let i = 0; i < P.count; i++) {
    const t = Math.min(1, Math.max(0, (eyeY - CHEEK_DROP - P.getY(i)) / (JAW_DROP - CHEEK_DROP))); if (!t) continue;
    let w = 0; for (let k = 0; k < 4; k++) if (J.getComponent(i, k) === head) w += W.getComponent(i, k);
    P.setX(i, P.getX(i) * (1 + w * t * JAW_GAIN * (jaw - 1)));
  }
  return out;
}
const jawOf = (look: Look) => +(look.jaw + HEAVY_JAW * Math.max(0, look.weight - 1)).toFixed(4);

const PART_NAMES = ['head', 'top', 'bottom', 'shoes'] as const;
const MERGE_OFF = typeof location !== 'undefined' && new URLSearchParams(location.search).get('merge') === '0';
/** The four part geometries as one (mergeParts: kit format), with each part's index range in `userData.parts`; null when a
 *  part is not kit format (then the four draw apart). */
export function mergeBodyParts(geos: THREE.BufferGeometry[]): THREE.BufferGeometry | null {
  if (geos.some(g => !g.index || Object.keys(g.morphAttributes).length)) return null;
  let merged: THREE.BufferGeometry; try { merged = mergeParts(geos); } catch { return null; }
  let at = 0; merged.userData.parts = geos.map((g, i) => { const part = { name: PART_NAMES[i], start: at, count: g.index!.count }; at += g.index!.count; return part; });
  merged.name = 'body'; return merged;
}
const headKey = (look: Look) => ['head', look.frame, look.face, look.hair, look.hairTexture, look.hairTone, ...(isRecipeHair(look.hair, LONG_HAIR) ? [look.top] : []), look.hat, look.glasses, look.headSize, look.facialHair, look.mask, look.scarf, earrings(look), look.faceWidth, look.faceLength, jawOf(look), look.facialHair === 'beard' ? look.beardLength : 0.35];
const topKey = (look: Look) => ['top', look.frame, look.top, look.bag, look.gloves, look.scarf, necklace(look), ...topGarments(look)];
export type KitReader = (url: string) => Promise<ArrayBuffer>;
let shared: HumanoidKit | null = null;
/** The page's kit (one cache for the world view, the picker and portraits). */
export function humanoidKit(loader: GLTFLoader): HumanoidKit { return shared ??= new HumanoidKit(loader); }
/** True for templates composed by a kit (their geometry belongs to the kit's cache, not to the template). */
export const isComposed = (t: Template) => !!t.gltf.scene.userData.humanoid;
/** One kit per base URL: caches rigs, parts, merged geometry and templates; counts fetched bytes. */
export class HumanoidKit {
  readonly base: string; readonly loader: GLTFLoader; private read: KitReader;
  private manifestP?: Promise<KitManifest>;
  private rigs = new Map<string, Promise<Rig>>(); private parts = new Map<string, Promise<THREE.BufferGeometry>>();
  private merged = new Map<string, Promise<THREE.BufferGeometry>>(); private templates = new Map<string, Promise<Template>>();
  bytes = 0; files = 0;
  /** Lane B1: each file is retried after 2, 5 and 10 s on a network error or HTTP 408/429/5xx (lib/retry.ts). */
  retry: RetryOptions = {};
  constructor(loader: GLTFLoader, base = KIT_URL, read?: KitReader) {
    this.loader = loader; this.base = base;
    this.read = read ?? (async url => { const r = await fetch(url); if (!r.ok) throw Object.assign(Error(`humanoid kit ${url}: HTTP ${r.status}`), {status: r.status}); return r.arrayBuffer(); });
  }
  private async fetch(path: string) { const b = await withRetry(() => this.read(this.base + path), this.retry); this.bytes += b.byteLength; this.files++; return b; }
  /** Cache a load; a failed one is forgotten, so a later ask fetches again (one failed part no longer spoils every look using it). */
  private cache<T>(map: Map<string, Promise<T>>, key: string, load: () => Promise<T>): Promise<T> {
    let p = map.get(key);
    if (!p) { p = load(); map.set(key, p); p.catch(() => { if (map.get(key) === p) map.delete(key); }); }
    return p;
  }
  manifest(): Promise<KitManifest> {
    if (!this.manifestP) { const p = this.manifestP = this.fetch('kit.json').then(b => { const m = JSON.parse(new TextDecoder().decode(b)) as KitManifest; if (m.contract !== 'humanoid-kit/1') throw Error('unsupported humanoid kit'); return m; }); p.catch(() => { if (this.manifestP === p) this.manifestP = undefined; }); }
    return this.manifestP;
  }
  rig(frame: string): Promise<Rig> {
    return this.cache(this.rigs, frame, async () => {
      const m = await this.manifest(), f = m.frames[frame]; if (!f) throw Error('unknown frame ' + frame);
      const gltf = await this.loader.parseAsync(await this.fetch(f.rig), '');
      const bin = await gltf.parser.getDependency('buffer', 0) as ArrayBuffer;
      let binder: THREE.SkinnedMesh | undefined; gltf.scene.traverse(o => { if ((o as THREE.SkinnedMesh).isSkinnedMesh) binder = o as THREE.SkinnedMesh; });
      if (!binder) throw Error('humanoid rig has no skin');
      const bones = binder.skeleton.bones.map(b => b.name), PROP = ['position', 'quaternion', 'scale'];
      const table = (gltf.userData as {humanoid?: {clips?: [string, number, number[][]][]}}).humanoid?.clips ?? [];
      const clips = table.map(([name, , channels]) => new THREE.AnimationClip(name, -1, channels.map(([bone, path, interp, tOff, n, vOff]) => {
        const times = new Float32Array(bin.slice(tOff, tOff + 4 * n)), track = bones[bone] + '.' + PROP[path], mode = interp ? THREE.InterpolateLinear : THREE.InterpolateDiscrete;
        if (path === 1) { const q = new Int16Array(bin, vOff, 4 * n); return new THREE.QuaternionKeyframeTrack(track, times, Float32Array.from(q, x => Math.max(x / 32767, -1)), mode); }
        return new THREE.VectorKeyframeTrack(track, times, new Float32Array(bin.slice(vOff, vOff + 12 * n)), mode);
      })));
      const root = gltf.scene.getObjectByName('CharacterArmature'); if (!root) throw Error('humanoid rig has no armature');
      gltf.scene.updateMatrixWorld(true);
      const sk = binder.skeleton.bones, joints = sk.map(b => b.getWorldPosition(new THREE.Vector3()));
      const ends = sk.map(b => { const c = b.children.find(o => (o as THREE.Bone).isBone && sk.includes(o as THREE.Bone)); return c ? c.getWorldPosition(new THREE.Vector3()) : null; });
      return {root, ib: binder.skeleton.boneInverses, clips, names: bones, joints, ends};
    });
  }
  part(slot: string, id: string, frame: string): Promise<THREE.BufferGeometry> {
    return this.cache(this.parts, `${slot}-${id}.${frame}`, async () => {
      const key = `${slot}-${id}.${frame}`;
      const m = await this.manifest(), e = m.parts[slot]?.[id]; if (!e) throw Error(`unknown ${slot} ${id}`);
      const gltf = await this.loader.parseAsync(await this.fetch(e.files[frame].file), '');
      let geo: THREE.BufferGeometry | undefined; gltf.scene.traverse(o => { if ((o as THREE.Mesh).isMesh) geo = (o as THREE.Mesh).geometry; });
      if (!geo) throw Error(`empty part ${key}`);
      const info = geo.getAttribute('_hinfo'); if (info) { geo.setAttribute('hinfo', info); geo.deleteAttribute('_hinfo'); }
      return slot === 'hair' ? trimKitHair(id, geo) : geo;
    });
  }
  private head(look: Look): Promise<THREE.BufferGeometry> {
    return this.cache(this.merged, headKey(look).join(':'), async () => {
      const m = await this.manifest(), fr = m.frames[look.frame], lf = m.parts.face[look.face].landmarks[look.frame];
      // looks T1: the jaw shapes the face part before facial hair and the mask are built from it, so beards follow the jaw
      const kitFace = await this.part('face', look.face, look.frame), face = lf.eye ? withJaw(kitFace, jawOf(look), lf.eye[1], fr.index.head) : kitFace;
      const recipe = isRecipeHair(look.hair, LONG_HAIR), hair = look.hair === 'bald' || recipe ? null : await this.part('hair', look.hair, look.frame);
      const lh = hair ? m.parts.hair[look.hair].landmarks[look.frame] : null;
      const fit: HeadFit = {cz: (lh ?? lf).cz!, rx: Math.max(lf.rx!, lh?.rx ?? 0), rz: Math.max(lf.rz!, lh?.rz ?? 0), top: Math.max(lf.top!, lh?.top ?? 0), eye: lf.eye!, eyeX: lf.eyeX!, templeX: lf.templeX ?? lf.rx!};
      // a face with its own headgear takes no extra hat or glasses (HEADGEAR_FACES); glasses need the face's eye line
      const gear = HEADGEAR_FACES.has(look.face);
      const pieces = gear ? [] : [...hatPieces(look.hat as Look['hat'], fit, fr.index.head), ...(lf.eye ? glassesPieces(look.glasses as Look['glasses'], fit, fr.index.head, face) : [])].map(skinned);
      // looks v2: facial hair, mask and the scarf's wrap are layers over the face part's own skin; earrings are props
      const layers: THREE.BufferGeometry[] = [], covered = COVERED_FACES.has(look.face) || !lf.eye;
      if (!covered) layers.push(...facialHairLayers(look.facialHair, face, fit, fr.index.head, look.beardLength));
      if (!covered && look.mask !== 'none') { const m = maskLayer(face, fit, fr.index.head); if (m) layers.push(m); }
      if (look.scarf !== 'none') { const rig = await this.rig(look.frame), w = scarfWrap(face, rig.names.indexOf('Neck'), fr.index.chest, fr.index.head, fr.joints.neck[1]); if (w) layers.push(w); }
      if (earrings(look) && !covered) pieces.push(...earringPieces(fit, fr.index.head).map(skinned));
      if (!covered) pieces.push(...facialHairPieces(look.facialHair, face, fit, fr.index.head).map(skinned));
      // looks T3: a recipe hairstyle's pieces (hair.ts), fitted to this face and frame; any hat hides its cap and fringe
      if (recipe && lf.eye) { // a face without an eye line is a helmet: no hair shows
        const rig = await this.rig(look.frame), j = fr.joints, lt = m.parts.top[look.top]?.landmarks[look.frame];
        const hr: HairRig = {bones: {head: fr.index.head, neck: rig.names.indexOf('Neck'), chest: fr.index.chest}, joints: {head: j.head, neck: j.neck, chest: j.chest, shoulderL: j.shoulderL, shoulderR: j.shoulderR}, back: lt?.back ?? j.chest[2] - 0.12};
        // long styles (hair-long.ts) mark what lies above a hat's brim (a top knot, a bun's top): dropped under a hat
        const hidden = HAT_HIDES[look.hat] !== 'none' || gear;
        layers.push(...hairPieces(look.hair, look, face, fit, hr, LONG_HAIR, hidden).map(g => hidden ? withoutFlag(g, HIDE_UNDER_HAT) : g));
      }
      const geo = mergeParts([face, ...(hair ? [HAT_HIDES[look.hat] !== 'none' || gear ? withoutFlag(hair, HIDE_UNDER_HAT) : hair] : []), ...pieces, ...layers]);
      // looks T7: two-tone hair repaints the hair (kit or recipe) into the hair2 slot by region
      return scaleHead(toneHair(geo, look.hairTone, lf.eye?.[1] ?? fr.joints.head[1] + 0.07), [look.headSize * look.faceWidth, look.headSize * look.faceLength, look.headSize], fr.joints.head, fr.index.head);
    });
  }
  private top(look: Look): Promise<THREE.BufferGeometry> {
    if (look.bag === 'none' && look.gloves === 'none' && look.scarf === 'none' && !necklace(look)) return this.part('top', look.top, look.frame);
    return this.cache(this.merged, topKey(look).join(':'), async () => {
      const m = await this.manifest(), fr = m.frames[look.frame], top = await this.part('top', look.top, look.frame), lt = m.parts.top[look.top].landmarks[look.frame];
      const fit = {back: lt.back!, front: lt.front!, chestY: fr.joints.chest[1], hipsY: fr.joints.hips[1]}, neckY = fr.joints.neck[1];
      const pieces = [...bagPieces(look.bag as Look['bag'], fit, fr.index, top), ...(look.scarf !== 'none' ? scarfEndPieces(fit, neckY, fr.index.chest, top) : []), ...(necklace(look) && look.scarf === 'none' ? necklacePieces(neckY, fr.index.chest, top) : [])].map(skinned);
      const layers: THREE.BufferGeometry[] = [];
      if (look.gloves !== 'none') { const rig = await this.rig(look.frame), hands = new Set(rig.names.flatMap((n, i) => HAND_BONE.test(n) ? [i] : [])), g = gloveLayer(top, hands); if (g) layers.push(g); }
      return mergeParts([top, ...pieces, ...layers]);
    });
  }
  /** The look's template (cached by look key). */
  template(params: unknown): Promise<Template> {
    const look = resolveLook(params), key = lookKey(look);
    return this.cache(this.templates, key, () => this.compose(look, key));
  }
  /** Tris of a look (budget checks), from the manifest plus prop geometry. */
  async tris(params: unknown) { const look = resolveLook(params), [head, top, b, s] = await this.geometries(look); return [head, top, b, s].reduce((a, g) => a + g.index!.count / 3, 0); }
  private calfBottom(look:Look):Promise<THREE.BufferGeometry>{
    return this.cache(this.merged,`calf:${look.frame}:${look.bottom}:${look.shoes}`,async()=>{
      const [bottom,shoes,rig]=await Promise.all([this.part('bottom',look.bottom,look.frame),this.part('shoes',look.shoes,look.frame),this.rig(look.frame)]);
      if(!calfMissing(bottom,shoes,rig))return bottom;const skin=calfSkin(bottom,shoes,await this.part('bottom','beach',look.frame),rig);const out=mergeParts([bottom,skin]);out.userData.calfRepair=skin.userData.calfRepair;return out;
    });
  }
  /** Looks T4 (garments.ts): the shoes with their feet option, the top and the bottom cut, layered and fitted. */
  private shoes(look: Look) { return look.feet === 'shoes' ? this.part('shoes', look.shoes, look.frame) : this.cache(this.merged, `feet:${look.frame}:${look.shoes}:${look.feet}`, async () => dressShoes(await this.part('shoes', look.shoes, look.frame), look.feet, await this.rig(look.frame))); }
  private dressed(look: Look, slot: 'top' | 'bottom', geo: Promise<THREE.BufferGeometry>) {
    if (slot === 'top' ? look.sleeves === 'auto' && look.hem !== 'crop' && look.overshirt === 'none' : look.legs === 'auto' && look.legFit === 'regular') return geo;
    const key = slot === 'top' ? topKey(look) : ['bottom', look.frame, look.bottom, look.shoes, ...bottomGarments(look)];
    return this.cache(this.merged, ['dressed', ...key].join(':'), async () => { const [g, rig, m] = await Promise.all([geo, this.rig(look.frame), this.manifest()]), j = m.frames[look.frame].joints;
      return slot === 'top' ? dressTop(g, look, rig, j.chest[1]) : dressBottom(g, look, rig); });
  }
  private async geometries(look: Look) {
    const base = await Promise.all([this.head(look), this.dressed(look, 'top', this.top(look)), this.dressed(look, 'bottom', this.calfBottom(look)), this.shoes(look)]);
    // every look is shaped: weight 1 already fills the kit's limbs (limbFill)
    const rig = await this.rig(look.frame), keys = [headKey(look), topKey(look), ['bottom', look.frame, look.bottom, look.shoes, ...bottomGarments(look)], ['shoes', look.frame, look.shoes, look.feet]];
    const shaped = base.map((g, i) => { const key = [...keys[i], 'build', look.build, ...SHAPE_KEYS.map(k => look[k])].join(':'); let p = this.merged.get(key); if (!p) this.merged.set(key, p = Promise.resolve(withShape(withGirth(g, look.build, rig), look, rig))); return p; });
    // a skirt or a tunic's hem hangs over the body as shaped, so it meets the waist and follows the hips for every body
    if (hasHem(look)) { const key = ['hems', ...keys[2], look.top, ...topGarments(look), 'build', look.build, ...SHAPE_KEYS.map(k => look[k])].join(':'); let p = this.merged.get(key);
      if (!p) this.merged.set(key, p = Promise.all([shaped[2], shaped[1], this.manifest()]).then(([b, t, m]) => withHems(b, t, look, rig, m.frames[look.frame].joints.hips[1])));
      shaped[2] = p; }
    return Promise.all(shaped);
  }
  private async compose(look: Look, key: string): Promise<Template> {
    const m = await this.manifest(), [rig, geos] = await Promise.all([this.rig(look.frame), this.geometries(look)]);
    const armature = cloneSkinned(rig.root);
    let binder: THREE.SkinnedMesh | undefined; armature.traverse(o => { if ((o as THREE.SkinnedMesh).isSkinnedMesh) binder = o as THREE.SkinnedMesh; });
    const bones = binder!.skeleton.bones; binder!.removeFromParent();
    const {palette, pattern} = paletteOf(look, look.preset !== 'none' ? m.presets[look.preset]?.palette : undefined);
    const material = humanoidMaterial(palette, pattern);
    // PERF-BATCH round 2: the four parts share one material and one skeleton, so they draw as one skinned mesh (a town
    // view of 17 people: 68 → 17 draws, and as many in the shadow pass); `?merge=0` keeps the four for A/B. userData.parts
    // keeps each part's index range in the merged geometry.
    const merged = MERGE_OFF ? null : mergeBodyParts(geos);
    const meshes = merged ? [(() => { const mesh = new THREE.SkinnedMesh(merged, material); mesh.name = 'body'; armature.add(mesh); return mesh; })()]
      : geos.map((g, i) => { const mesh = new THREE.SkinnedMesh(g, material); mesh.name = PART_NAMES[i]; armature.add(mesh); return mesh; });
    // Same child order as the shipped GLBs (meshes before the Root bone): people.ts fit() measures its box in
    // traversal order, so this keeps today's placement exactly (the box sees the bind pose, as it does today).
    armature.children.sort((a, b) => Number((a as THREE.Bone).isBone ?? false) - Number((b as THREE.Bone).isBone ?? false));
    armature.updateMatrixWorld(true);
    const skeleton = new THREE.Skeleton(bones, rig.ib.map(b => b.clone()));
    for (const mesh of meshes) mesh.bind(skeleton, mesh.matrixWorld);
    const scene = new THREE.Group(); scene.name = 'Scene'; scene.add(armature);
    scene.userData.humanoid = {key, look};
    // fitArms rescales the arm position tracks per template: those (only) are copied, the rest is shared.
    const clips = rig.clips.map(c => c.tracks.some(t => ARM_TRACK.test(t.name)) ? new THREE.AnimationClip(c.name, c.duration, c.tracks.map(t => ARM_TRACK.test(t.name) ? t.clone() : t)) : c);
    // #7949: the rest and moving clips' arms open by this body's own width, so its hands rest beside it (arms.ts)
    const template = await templateFromPartsAsync(key, scene, clips); openArms(template); return template;
  }
}
