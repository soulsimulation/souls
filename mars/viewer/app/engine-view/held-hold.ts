/** A thing held resting on an open, upturned palm (E309): the hand's frame, the open hand, where the thing sits in
 * the hand and the mouth a held thing is sipped at. Pure geometry from the rig's own bones and skin; it moves nothing
 * it is not asked to and never moves the body. */
import * as THREE from 'three';
import { setWorldQuat, turn, type Arm } from './rig.ts';

export type HandFrame = { F: THREE.Vector3; A: THREE.Vector3; N: THREE.Vector3 };
const wp = (o: THREE.Object3D, out = new THREE.Vector3()) => o.getWorldPosition(out);

/** World hand frame from bone positions: F wrist → middle knuckle, A index → little-finger knuckle (made
 * perpendicular to F), N the palm side. Never from `arm.curlAxis`. */
export function handFrame(arm: Arm): HandFrame {
  const F = wp(arm.fingers[5]).sub(wp(arm.hand)).normalize();
  const A = wp(arm.fingers[13]).sub(wp(arm.fingers[1]));
  A.addScaledVector(F, -A.dot(F)).normalize();
  const N = new THREE.Vector3().crossVectors(F, A).multiplyScalar(arm.side > 0 ? -1 : 1).normalize();
  return { F, A, N };
}

/** The open hand, in place: each finger's joints 2 and 3 turned about A until their segment has no palm-side part,
 * joint 4 by 0.6 of joint 3's turn; thumb joints 1 and 2 laid into the palm's plane. Joint 1 is left alone. */
export function openHand(arm: Arm): void {
  if (arm.fingers.length < 16) return;
  arm.hand.updateMatrixWorld(true);
  for (let f = 0; f < 4; f++) {
    let last = 0;
    for (let j = 1; j < 4; j++) {
      const J = arm.fingers[f * 4 + j], { F, A, N } = handFrame(arm);
      if (j < 3) {
        const palmar = () => { const d = wp(arm.fingers[f * 4 + j + 1]).sub(wp(J)); return Math.atan2(d.dot(N), d.dot(F)); };
        const ang = palmar(), q0 = J.quaternion.clone();
        turn(J, A, -ang);
        if (Math.abs(palmar()) > Math.abs(ang)) { J.quaternion.copy(q0); J.updateMatrixWorld(true); turn(J, A, ang); last = ang; }
        else last = -ang;
      } else turn(J, A, 0.6 * last);
    }
  }
  for (let j = 0; j < 2 && j + 1 < arm.thumb.length; j++) {
    const J = arm.thumb[j], { N } = handFrame(arm), d = wp(arm.thumb[j + 1]).sub(wp(J));
    const lat = d.clone().addScaledVector(N, -d.dot(N)), axis = new THREE.Vector3().crossVectors(d, lat);
    if (axis.lengthSq() < 1e-14) continue;
    turn(J, axis.normalize(), d.angleTo(lat));
  }
  arm.hand.updateMatrixWorld(true);
}

/** Local quaternions of the open hand: fingers (16) then thumb (3); `arm`: the upper arm, forearm and hand as bound. */
export type OpenHand = readonly THREE.Quaternion[] & { readonly arm?: readonly THREE.Quaternion[] };
const handBones = (arm: Arm) => [...arm.fingers, ...arm.thumb];

/** The skinned body meshes that draw `bone`. */
function skinsOf(holder: THREE.Object3D, bone: THREE.Object3D): THREE.SkinnedMesh[] {
  const out: THREE.SkinnedMesh[] = [];
  holder.traverse(o => { const m = o as THREE.SkinnedMesh; if (m.isSkinnedMesh && m.visible && m.skeleton.bones.includes(bone as THREE.Bone)) out.push(m); });
  // a merged body draw replaces the rig's own meshes where it exists
  const drawn = out.filter(m => m.userData.bodyDraw);
  return drawn.length ? drawn : out;
}

/** The open hand, from the rig's bind pose (so it is the same at every time and on every seek). The bones are put
 * back as they were. */
export function openHandOf(arm: Arm, holder: THREE.Object3D): OpenHand | null {
  const skin = skinsOf(holder, arm.hand)[0]; if (!skin || arm.fingers.length < 16) return null;
  const bones = handBones(arm), saved = bones.map(b => b.quaternion.clone()), sk = skin.skeleton;
  const chain = [arm.upper, arm.lower, arm.hand], bound: THREE.Quaternion[] = [];
  const bindWorld = (b: THREE.Object3D) => { const i = sk.bones.indexOf(b as THREE.Bone); return i < 0 ? null : sk.boneInverses[i].clone().invert(); };
  for (const b of bones) {
    const own = bindWorld(b), parent = b.parent && bindWorld(b.parent); if (!own || !parent) continue;
    new THREE.Matrix4().copy(parent).invert().multiply(own).decompose(new THREE.Vector3(), b.quaternion, new THREE.Vector3());
  }
  for (const b of chain) {
    const own = bindWorld(b), parent = b.parent && bindWorld(b.parent), q = b.quaternion.clone();
    if (own && parent) new THREE.Matrix4().copy(parent).invert().multiply(own).decompose(new THREE.Vector3(), q, new THREE.Vector3());
    bound.push(q);
  }
  arm.hand.updateMatrixWorld(true);
  openHand(arm);
  const open = Object.assign(bones.map(b => b.quaternion.clone()), { arm: bound });
  bones.forEach((b, i) => b.quaternion.copy(saved[i])); arm.hand.updateMatrixWorld(true);
  return open;
}

/** The wrist's turn from its forearm in the rig's bind pose (the hand bone's own rotation there). */
export function wristRestOf(arm: Arm, holder: THREE.Object3D): THREE.Quaternion | null {
  const sk = skinsOf(holder, arm.hand)[0]?.skeleton; if (!sk) return null;
  const inverse = (b: THREE.Object3D) => sk.boneInverses[sk.bones.indexOf(b as THREE.Bone)];
  const forearm = inverse(arm.lower), hand = inverse(arm.hand); if (!forearm || !hand) return null;
  const q = new THREE.Quaternion();
  forearm.clone().multiply(hand.clone().invert()).decompose(new THREE.Vector3(), q, new THREE.Vector3());
  return q;
}

/** A4's forearm rule: turn the forearm about its own axis (elbow to wrist) by `share` of the hand's turn about it from
 * bind, and the hand back by as much, so the wrist stays where it is and its skin is not wrung. In the bones' own frames,
 * so a share near zero changes nothing. */
export function shareForearmTwist(arm: Arm, rest: THREE.Quaternion, share: number): void {
  const axis = arm.hand.position.clone().normalize(), d = arm.hand.quaternion.clone().multiply(rest.clone().invert());
  let twist = 2 * Math.atan2(d.x * axis.x + d.y * axis.y + d.z * axis.z, d.w);
  if (twist > Math.PI) twist -= 2 * Math.PI; else if (twist < -Math.PI) twist += 2 * Math.PI;
  const q = new THREE.Quaternion().setFromAxisAngle(axis, share * twist);
  arm.lower.quaternion.multiply(q);
  arm.hand.quaternion.premultiply(q.invert());
  arm.lower.updateMatrixWorld(true);
}

/** Copy the open hand onto the bones by `weight` (slerp from what they are now). */
export function applyOpenHand(arm: Arm, open: OpenHand, weight = 1): void {
  handBones(arm).forEach((b, i) => { if (open[i]) weight >= 1 ? b.quaternion.copy(open[i]) : b.quaternion.slerp(open[i], weight); });
  arm.hand.updateMatrixWorld(true);
}

/** Put the arm as bound, so a solve from it depends on nothing that posed the arm before. */
export function bindArm(arm: Arm, open: OpenHand): void {
  [arm.upper, arm.lower, arm.hand].forEach((b, i) => { if (open.arm?.[i]) b.quaternion.copy(open.arm[i]); });
  arm.upper.updateMatrixWorld(true);
}

/** Where a hanging hand's palm is: the pose goals' rest, from the shoulder (forward, outward, up; metres). */
export const HANGING = [0.05, 0.02, -0.6] as const;
/** How much of an arm a pose uses, from how far it takes the palm from where it hangs (m) and the pose's age (s). */
export const armUse = (away: number, age: number) => smooth((away - 0.1) / 0.25) * smooth(age / 0.3);

/** A goal for the hand: its fingers' direction and its palm side, world space. As a rotation x → F, y → N. */
export const handGoal = (F: THREE.Vector3, N: THREE.Vector3, out = new THREE.Quaternion()) =>
  out.setFromRotationMatrix(new THREE.Matrix4().makeBasis(F, N, new THREE.Vector3().crossVectors(F, N)));

/** Set the wrist's world rotation so the hand's frame meets `goal` (handGoal). */
export function setHand(arm: Arm, goal: THREE.Quaternion): void {
  arm.hand.updateMatrixWorld(true);
  const { F, N } = handFrame(arm), now = handGoal(F, N);
  setWorldQuat(arm.hand, goal.clone().multiply(now.invert()).multiply(arm.hand.getWorldQuaternion(new THREE.Quaternion())));
}

/** D3: a kind whose grip is on its underside (within 1 mm of its drawn mesh's lowest point) rests on the palm. */
export const restsOnPalm = (grip: readonly [number, number, number], lowest: number) => Math.abs(grip[1] - lowest) <= 0.001;

export type Solid = readonly Float32Array[];
/** World-free triangles (9 numbers each) of a picture's drawn meshes in its own frame, one array per mesh, without
 * shadow duplicates or flame/steam/smoke branches (the same filter as heldMeshBounds). */
export function solidOf(object: THREE.Object3D): Float32Array[] {
  object.updateMatrixWorld(true);
  const inverse = object.matrixWorld.clone().invert(), out: Float32Array[] = [];
  object.traverse(child => {
    const mesh = child as THREE.Mesh; if (!mesh.isMesh || mesh.userData.shadowProxy || !mesh.geometry) return;
    for (let p: THREE.Object3D | null = mesh; p; p = p.parent) {
      if (!p.visible || ['flame', 'steam', 'smoke'].includes(String(p.userData.role))) return;
      if (p === object) break;
    }
    const materials = Array.isArray(mesh.material) ? mesh.material : [mesh.material];
    if (!materials.some(m => m.visible)) return;
    const g = mesh.geometry, index = g.index, pos = g.getAttribute('position'), n = index?.count ?? pos.count;
    const m = inverse.clone().multiply(mesh.matrixWorld), tri = new Float32Array(Math.floor(n / 3) * 9), v = new THREE.Vector3();
    for (let k = 0; k + 2 < n; k += 3) for (let j = 0; j < 3; j++) {
      v.fromBufferAttribute(pos as THREE.BufferAttribute, index ? index.getX(k + j) : k + j).applyMatrix4(m);
      tri.set([v.x, v.y, v.z], (k + j) * 3);
    }
    out.push(tri);
  });
  return out;
}

const RAY = new THREE.Vector3(1, 0.371, 0.293).normalize();
const _ray = new THREE.Ray(), _a = new THREE.Vector3(), _b = new THREE.Vector3(), _c = new THREE.Vector3(), _hit = new THREE.Vector3();
/** Whether a point (in the solid's frame) is inside any of its closed meshes: an odd count of distinct crossings. */
export function inside(solid: Solid, p: THREE.Vector3): boolean {
  _ray.set(p, RAY);
  for (const tri of solid) {
    const hits: number[] = [];
    for (let k = 0; k < tri.length; k += 9) {
      _a.fromArray(tri, k); _b.fromArray(tri, k + 3); _c.fromArray(tri, k + 6);
      if (!_ray.intersectTriangle(_a, _b, _c, false, _hit)) continue;
      const d = _hit.distanceTo(p); if (d > 1e-8 && !hits.some(h => Math.abs(h - d) < 1e-8)) hits.push(d);
    }
    if (hits.length % 2 === 1) return true;
  }
  return false;
}

/** Skin points of the holding hand that move rigidly with the wrist (all their weight on its wrist, finger and thumb
 * bones), in the wrist bone's frame. */
function rigidHandSkin(arm: Arm, holder: THREE.Object3D): THREE.Vector3[] {
  const own = new Set<THREE.Object3D>([arm.hand, ...handBones(arm)]), out: THREE.Vector3[] = [];
  holder.updateMatrixWorld(true);
  const toWrist = arm.hand.matrixWorld.clone().invert(), chain = new Map<THREE.Object3D, THREE.Matrix4>();
  for (const m of skinsOf(holder, arm.hand)) {
    if (!m.visible) continue;
    const g = m.geometry, si = g.getAttribute('skinIndex'), sw = g.getAttribute('skinWeight'), n = g.getAttribute('position').count;
    for (let i = 0; i < n; i++) {
      let mine = true, any = false;
      for (let j = 0; j < 4; j++) { const w = sw.getComponent(i, j); if (w <= 0) continue; any = true; if (!own.has(m.skeleton.bones[si.getComponent(i, j)])) { mine = false; break; } }
      if (!mine || !any) continue;
      // skinned in double precision (the skeleton's bone texture is single precision), so it is exactly rigid
      const v = new THREE.Vector3().fromBufferAttribute(g.getAttribute('position') as THREE.BufferAttribute, i).applyMatrix4(m.bindMatrix), p = new THREE.Vector3();
      for (let j = 0; j < 4; j++) {
        const w = sw.getComponent(i, j); if (w <= 0) continue;
        const b = si.getComponent(i, j), key = m.skeleton.bones[b];
        let to = chain.get(key); if (!to) chain.set(key, to = toWrist.clone().multiply(key.matrixWorld).multiply(m.skeleton.boneInverses[b]));
        p.addScaledVector(v.clone().applyMatrix4(to), w);
      }
      out.push(p);
    }
  }
  return out;
}

/** Where a thing resting on the palm sits, as its pose in the wrist bone's frame: its x along the body's forward and
 * its y up when the hand is in the carry pose (palm up, fingers turned 0.5 rad inward), its grip 45 mm toward the
 * fingers and 20 mm toward the little finger of the palm point, lifted along the palm side to the lowest height at
 * which no rigid hand skin point is inside it, plus 0.3 mm. Needs the open hand on the bones; the same at any pose. */
export function restOnPalm(arm: Arm, holder: THREE.Object3D, grip: readonly [number, number, number], solid: Solid): THREE.Matrix4 {
  holder.updateMatrixWorld(true);
  // everything in the wrist bone's own frame, from positions (never world directions, which a sheared parent bends)
  const toWrist = arm.hand.matrixWorld.clone().invert(), local = (o: THREE.Object3D) => wp(o).applyMatrix4(toWrist);
  const F = local(arm.fingers[5]).normalize(), A = local(arm.fingers[13]).sub(local(arm.fingers[1]));
  A.addScaledVector(F, -A.dot(F)).normalize();
  const N = new THREE.Vector3().crossVectors(F, A).multiplyScalar(arm.side > 0 ? -1 : 1).normalize();
  const out = arm.side > 0 ? -1 : 1, FxN = new THREE.Vector3().crossVectors(F, N);
  const x = F.clone().multiplyScalar(Math.cos(0.5)).addScaledVector(FxN, out * Math.sin(0.5)).normalize(), z = new THREE.Vector3().crossVectors(x, N);
  // a metre in the wrist's frame, from the bind pose and the holder (so the same at every pose): the thing keeps its size
  const unit = 1 / wristScale(arm, holder);
  const basis = new THREE.Matrix4().makeBasis(x, N, z).scale(new THREE.Vector3(unit, unit, unit));
  const centre = arm.palmLocal.clone().addScaledVector(F, 0.045 * unit).addScaledVector(A, 0.020 * unit);
  const toThing = basis.clone().invert(), g = new THREE.Vector3(...grip);
  const base = rigidHandSkin(arm, holder).map(p => p.sub(centre).applyMatrix4(toThing).add(g));
  const box = new THREE.Box3(); for (const tri of solid) for (let k = 0; k < tri.length; k += 3) box.expandByPoint(_a.fromArray(tri, k));
  const q = new THREE.Vector3();
  const bad = (h: number) => base.some(p => { q.copy(p).y -= h; return box.containsPoint(q) && inside(solid, q); });
  let lo = -0.05, hi = 0.2;
  for (let i = 0; i < 16; i++) { const mid = (lo + hi) / 2; if (bad(mid)) lo = mid; else hi = mid; }
  const height = hi + 0.0003;
  const at = centre.clone().addScaledVector(N, height * unit).sub(g.clone().applyMatrix4(basis));
  return basis.setPosition(at);
}

/** World metres per unit of the wrist bone's frame, from the bind pose and the holder's scale. */
function wristScale(arm: Arm, holder: THREE.Object3D): number {
  const skin = skinsOf(holder, arm.hand)[0]; if (!skin) return new THREE.Vector3().setFromMatrixScale(arm.hand.matrixWorld).x;
  const sk = skin.skeleton, bind = sk.boneInverses[sk.bones.indexOf(arm.hand as THREE.Bone)].clone().invert();
  const m = skin.matrixWorld.clone().multiply(skin.bindMatrix.clone().invert()).multiply(bind), s = new THREE.Vector3().setFromMatrixScale(m);
  return (s.x + s.y + s.z) / 3;
}

/** The mouth: in the rig's bind pose, a ray from 20 mm above and 0.6 m in front of the head bone back toward the face
 * onto the triangles weighted to the head; the first hit, in the head bone's frame. Null without a head skin. */
export function mouthOf(holder: THREE.Object3D, head: THREE.Object3D): THREE.Vector3 | null {
  holder.updateMatrixWorld(true);
  let best: THREE.Vector3 | null = null, bestD = Infinity, bestInverse: THREE.Matrix4 | null = null;
  for (const skin of skinsOf(holder, head)) {
    const sk = skin.skeleton, hi = sk.bones.indexOf(head as THREE.Bone), headInverse = sk.boneInverses[hi];
    // the bind world (bindMatrix × geometry) and the holder's frame in it (the holder → skin transform is fixed)
    const toBind = skin.bindMatrix.clone().multiply(skin.matrixWorld.clone().invert()).multiply(holder.matrixWorld);
    const headAt = new THREE.Vector3().setFromMatrixPosition(headInverse.clone().invert()).applyMatrix4(toBind.clone().invert());
    const origin = headAt.clone().add(new THREE.Vector3(0.6, 0.02, 0)).applyMatrix4(toBind);
    const far = headAt.clone().add(new THREE.Vector3(-0.6, 0.02, 0)).applyMatrix4(toBind);
    const ray = new THREE.Ray(origin, far.sub(origin).normalize());
    const g = skin.geometry, index = g.index, pos = g.getAttribute('position'), si = g.getAttribute('skinIndex'), sw = g.getAttribute('skinWeight');
    const headOnly = (i: number) => { let k = 0; for (let j = 1; j < 4; j++) if (sw.getComponent(i, j) > sw.getComponent(i, k)) k = j; return si.getComponent(i, k) === hi; };
    const n = index?.count ?? pos.count, v = [0, 1, 2].map(() => new THREE.Vector3());
    for (let k = 0; k + 2 < n; k += 3) {
      const ids = [0, 1, 2].map(j => index ? index.getX(k + j) : k + j);
      if (!ids.every(headOnly)) continue;
      ids.forEach((id, j) => v[j].fromBufferAttribute(pos as THREE.BufferAttribute, id).applyMatrix4(skin.bindMatrix));
      const hit = ray.intersectTriangle(v[0], v[1], v[2], false, new THREE.Vector3());
      if (hit) { const d = hit.distanceTo(origin); if (d < bestD) { bestD = d; best = hit; bestInverse = headInverse; } }
    }
  }
  return best && bestInverse ? best.applyMatrix4(bestInverse) : null;
}

/** The head's forward and up (the holder's in the bind pose), in the head bone's frame. */
export function headAxesOf(holder: THREE.Object3D, head: THREE.Object3D): { forward: THREE.Vector3; up: THREE.Vector3 } | null {
  const skin = skinsOf(holder, head)[0]; if (!skin) return null;
  holder.updateMatrixWorld(true);
  const hi = skin.skeleton.bones.indexOf(head as THREE.Bone);
  const m = skin.skeleton.boneInverses[hi].clone().multiply(skin.bindMatrix).multiply(skin.matrixWorld.clone().invert()).multiply(holder.matrixWorld);
  const r = new THREE.Matrix3().setFromMatrix4(m);
  return { forward: new THREE.Vector3(1, 0, 0).applyMatrix3(r).normalize(), up: new THREE.Vector3(0, 1, 0).applyMatrix3(r).normalize() };
}

const smooth = (x: number) => { const k = Math.max(0, Math.min(1, x)); return k * k * (3 - 2 * k); };
/** A5's sip weight at world time `now` (µs): 0 at start, smooth to 1 at ends[0], 1 until ends[1], smooth to 0 at
 * ends[2]; a move ended early lowers from the weight it reached over 0.3 s. */
export function sipWeight(move: { start: number; ends: readonly number[]; ended?: { at: number } }, now: number): number {
  const [reach, hold, back] = move.ends; if (back === undefined) return 0;
  const at = (t: number) => t <= move.start ? 0 : t < reach ? smooth((t - move.start) / (reach - move.start))
    : t < hold ? 1 : t < back ? 1 - smooth((t - hold) / (back - hold)) : 0;
  const cut = move.ended?.at;
  if (cut !== undefined && cut < back && now >= cut) return at(cut) * (1 - smooth((now - cut) / 300_000));
  return at(now);
}

/** How much of the idle look-around a recorded sip holds back at world time `now` (µs): the sip's own weight until it
 * starts down or is cut, then, from the weight it has there, back over `back` µs (longer than the sip's own return, so a
 * hand the look-around raises does not snap up). */
export function lookHeldBack(move: { start: number; ends: readonly number[]; ended?: { at: number } }, now: number, back: number): number {
  if (move.ends[2] === undefined) return 0;
  const leave = Math.min(move.ends[1], move.ended?.at ?? Infinity);
  return now <= leave ? sipWeight(move, now) : sipWeight(move, leave) * (1 - smooth((now - leave) / back));
}
