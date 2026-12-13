// Arms clear of a wide body (#7949): in the rest, idle and moving clips, each upper arm opens out from the shoulder by just
// enough that its hand rests beside the shaped body's own hips and thighs (and what hangs on them: a skirt, a tunic's hem),
// never inside them. One rule from the posed body itself, no table per build: the hand and the body under it are posed
// with each clip, the hand's overlap with the body's side at its own height is measured, and the arm turns out by the
// angle that clears it at the hand's distance from the shoulder. Other clips (sitting, carrying, waving, tools) keep their
// arms: their hands go where their contacts say.
import * as THREE from 'three';
import {createRig, type Template} from '../../../../mars/viewer/app/engine-view/people.ts';

/** The clips whose hands hang or swing at the body's sides. */
export const REST_CLIPS = ['Idle', 'Idle_Neutral', 'Idle_LookAround_Loop', 'Idle_Tired_Loop', 'Idle_Talking_Loop', 'Walk', 'Run', 'Jog_Fwd_Loop', 'Sprint_Loop'] as const;
/** How far beside the body's outline a hand rests (m, the kit's bind scale), and how many poses of a clip are measured. */
export const ARM_CLEAR = 0.012;
const SAMPLES = 10, BAND = 0.035, DEPTH = 0.07, TURNS = 3;
const HAND = /^(Wrist|Thumb\d|Index\d|Middle\d|Ring\d|Pinky\d)([LR])$/, SIDE_BODY = /^(Hips|Body|Abdomen|UpperLeg[LR]|LowerLeg[LR])$/;

/** Opens the rest clips' arms of a composed template in place (its own copies of those clips' UpperArm tracks). */
export function openArms(t: Template): {clip: string; L: number; R: number}[] {
  const r = createRig(t);
  let mesh: THREE.SkinnedMesh | undefined; r.model.traverse(o => { if ((o as THREE.SkinnedMesh).isSkinnedMesh) mesh = o as THREE.SkinnedMesh; });
  if (!mesh) return [];
  const m = mesh, bones = m.skeleton.bones, J = m.geometry.attributes.skinIndex, W = m.geometry.attributes.skinWeight;
  const dominant = (i: number) => { let b = 0, bw = -1; for (let k = 0; k < 4; k++) { const w = W.getComponent(i, k); if (w > bw) { bw = w; b = J.getComponent(i, k); } } return bones[b]?.name ?? ''; };
  const hands: Record<'L' | 'R', number[]> = {L: [], R: []}, body: number[] = [];
  // one vertex per place (the kit splits vertices by colour), and of the body only its sides from the knees to the waist
  const P = m.geometry.attributes.position, seen = new Set<string>(), joint = (n: string) => bones.find(b => b.name === n);
  const bind = (n: string) => { const b = joint(n); return b ? m.worldToLocal(b.getWorldPosition(new THREE.Vector3())).y : NaN; };
  r.model.updateMatrixWorld(true); const knee = bind('LowerLegL'), waist = bind('Hips') + 0.2;
  for (let i = 0; i < J.count; i++) {
    const key = `${P.getX(i).toFixed(3)},${P.getY(i).toFixed(3)},${P.getZ(i).toFixed(3)}`; if (seen.has(key)) continue; seen.add(key);
    const n = dominant(i), h = HAND.exec(n);
    if (h) hands[h[2] as 'L' | 'R'].push(i);
    else if (SIDE_BODY.test(n) && Math.abs(P.getX(i)) > 0.04 && !(P.getY(i) < knee - 0.05) && !(P.getY(i) > waist)) body.push(i);
  }
  const upper = {L: bones.find(b => b.name === 'UpperArmL'), R: bones.find(b => b.name === 'UpperArmR')};
  if (!upper.L || !upper.R || !hands.L.length || !hands.R.length) return [];
  r.mixer.stopAllAction();
  const out: {clip: string; L: number; R: number}[] = [];
  const pose = (clip: THREE.AnimationClip, time: number) => { r.mixer.stopAllAction(); const a = r.mixer.clipAction(clip); a.reset().setEffectiveWeight(1).play(); a.time = time; r.mixer.update(0); r.model.updateMatrixWorld(true); };
  /** Per side, how far (m, mesh space) the hand must move out to rest beside the body at its own height, over the clip. */
  const overlap = (clip: THREE.AnimationClip) => {
    const need = {L: 0, R: 0, dropL: 0, dropR: 0};
    for (let s = 0; s < SAMPLES; s++) {
      pose(clip, clip.duration * s / SAMPLES);
      const pts = body.map(i => m.getVertexPosition(i, new THREE.Vector3()));
      for (const side of ['L', 'R'] as const) {
        const sign = side === 'L' ? 1 : -1, shoulder = m.worldToLocal(upper[side]!.getWorldPosition(new THREE.Vector3()));
        const hv = hands[side].map(i => m.getVertexPosition(i, new THREE.Vector3())), lo = Math.min(...hv.map(h => h.y)) - BAND, hi = Math.max(...hv.map(h => h.y)) + BAND;
        const near = pts.filter(p => p.y > lo && p.y < hi && p.x * sign > 0);
        for (const v of hv) {
          let edge = -Infinity;
          for (const p of near) if (Math.abs(p.y - v.y) < BAND && Math.abs(p.z - v.z) < DEPTH) edge = Math.max(edge, p.x * sign);
          const d = edge + ARM_CLEAR - v.x * sign;
          if (edge > -Infinity && d > need[side]) { need[side] = d; need[side === 'L' ? 'dropL' : 'dropR'] = Math.max(0.2, shoulder.y - v.y); }
        }
      }
    }
    return need;
  };
  const meshQ = m.getWorldQuaternion(new THREE.Quaternion()), fwd = new THREE.Vector3(0, 0, 1);
  for (const name of REST_CLIPS) {
    const i = t.gltf.animations.findIndex(c => c.name === name); if (i < 0) continue;
    let clip = t.gltf.animations[i]; const turned = {L: 0, R: 0};
    for (let turn = 0; turn < TURNS; turn++) {
      const need = overlap(clip); if (need.L <= 1e-4 && need.R <= 1e-4) break;
      const angle = {L: need.L > 1e-4 ? Math.atan2(need.L, need.dropL) : 0, R: need.R > 1e-4 ? -Math.atan2(need.R, need.dropR) : 0};
      clip = turnArms(clip, angle, upper as Record<'L' | 'R', THREE.Bone>, pose, meshQ, fwd);
      turned.L += angle.L; turned.R += angle.R;
    }
    if (clip !== t.gltf.animations[i]) { t.gltf.animations[i] = clip; out.push({clip: name, L: +turned.L.toFixed(4), R: +turned.R.toFixed(4)}); }
  }
  r.mixer.stopAllAction(); r.mixer.uncacheRoot(r.model);
  return out;
}

/** A copy of `clip` whose UpperArm rotations each turn by `angle` (radians, about the body's forward axis in mesh space) at
 *  every key, applied in the parent bone's frame as posed at that key, so the arm opens out from the shoulder as a whole. */
function turnArms(clip: THREE.AnimationClip, angle: Record<'L' | 'R', number>, upper: Record<'L' | 'R', THREE.Bone>, pose: (c: THREE.AnimationClip, t: number) => void, meshQ: THREE.Quaternion, fwd: THREE.Vector3): THREE.AnimationClip {
  const tracks = clip.tracks.map(tr => /^UpperArm[LR]\.quaternion$/.test(tr.name) ? tr.clone() : tr), P = new THREE.Quaternion(), R = new THREE.Quaternion(), L = new THREE.Quaternion();
  for (const side of ['L', 'R'] as const) {
    if (!angle[side]) continue;
    const k = tracks.findIndex(tr => tr.name === `UpperArm${side}.quaternion`); if (k < 0) continue;
    const tr = tracks[k], vals = tr.values;
    // the turn in world space: about the body's forward axis as the mesh holds it
    const axis = fwd.clone().applyQuaternion(meshQ).normalize(); R.setFromAxisAngle(axis, angle[side]);
    for (let f = 0; f < tr.times.length; f++) {
      pose(clip, tr.times[f]); upper[side].parent!.getWorldQuaternion(P);
      L.fromArray(vals, f * 4);
      // L' = P⁻¹ · R · P · L: the bone's world rotation turned by R about its own joint
      const out = P.clone().invert().multiply(R).multiply(P).multiply(L).normalize();
      out.toArray(vals as unknown as number[], f * 4);
    }
  }
  return new THREE.AnimationClip(clip.name, clip.duration, tracks);
}
