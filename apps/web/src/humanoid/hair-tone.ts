// Two-tone hair (looks T7): the head's hair (the kit's hairstyles and the recipe pieces alike) repainted, whole triangles at
// a time, from the hair slots into the palette slot `hair2` by where each triangle lies on the hair. Facial hair has its
// own slot (`beard`) and is never toned. No triangle is added (garments.ts repaint splits shared vertices only).
//   tips     the lower ends: the bottom 30 % of the hair's height (a long fall's ends, a short cut's nape and sideburns)
//   roots    the band nearest the scalp: the top 25 % of the hair's height, at most 5 cm (long hair's fall stays hair1)
//   top      the upper cap: everything above the temples (6 cm over the eye line), so the sides keep hair1
//   streaks  thin vertical bands by angle around the head (one framing the face), top to ends
// A triangle is placed by the middle of its longest edge, which both halves of a quad share, so a band's edge steps
// along whole quads instead of zigzagging triangle by triangle.
import * as THREE from 'three';
import {SLOTS, type Look} from './look.ts';
import {repaint} from './garments.ts';

const HAIR = [SLOTS.indexOf('hair'), SLOTS.indexOf('hairShade')] as const, HAIR2 = SLOTS.indexOf('hair2');
/** Streak bands: centre azimuths (0 = straight ahead, +π/2 the body's left) and half-width, radians. */
const STREAKS = [0.36, -0.5, 1.15, -1.3, 1.95, -2.1, 2.7, -2.85, 3.14], STREAK_HALF = 0.075;

/** `geo` (a head part in kit format, bind space) with its hair in the look's tone; `geo` itself for a solid tone or no hair. */
export function toneHair(geo: THREE.BufferGeometry, tone: Look['hairTone'], eyeY: number): THREE.BufferGeometry {
  if (tone === 'solid') return geo;
  const P = geo.attributes.position, H = geo.attributes.hinfo, box = new THREE.Box3(), v = new THREE.Vector3();
  for (let i = 0; i < P.count; i++) if ((HAIR as readonly number[]).includes(H.getX(i))) box.expandByPoint(v.fromBufferAttribute(P, i));
  if (box.isEmpty()) return geo;
  const lo = box.min.y, span = Math.max(0.01, box.max.y - lo), cx = (box.min.x + box.max.x) / 2, cz = (box.min.z + box.max.z) / 2;
  const roots = box.max.y - Math.min(0.25 * span, 0.05);
  const pick: (c: THREE.Vector3) => boolean = tone === 'tips' ? c => (c.y - lo) / span < 0.3
    : tone === 'roots' ? c => c.y > roots
    : tone === 'top' ? c => c.y > eyeY + 0.06
    : c => { const phi = Math.atan2(c.x - cx, c.z - cz); return STREAKS.some(s => Math.abs(Math.atan2(Math.sin(phi - s), Math.cos(phi - s))) < STREAK_HALF); };
  // each triangle's centroid (computed as repaint computes it) → the middle of its longest edge
  const I = geo.index!, mid = new Map<string, THREE.Vector3>(), key = (c: THREE.Vector3) => `${c.x},${c.y},${c.z}`, a = new THREE.Vector3(), b = new THREE.Vector3(), d = new THREE.Vector3();
  for (let t = 0; t < I.count; t += 3) {
    const ids = [I.getX(t), I.getX(t + 1), I.getX(t + 2)];
    const c = new THREE.Vector3().add(v.fromBufferAttribute(P, ids[0])).add(v.fromBufferAttribute(P, ids[1])).add(v.fromBufferAttribute(P, ids[2])).divideScalar(3);
    let best = -1;
    for (let k = 0; k < 3; k++) { a.fromBufferAttribute(P, ids[k]); b.fromBufferAttribute(P, ids[(k + 1) % 3]); const l = a.distanceToSquared(b); if (l > best) { best = l; d.copy(a).add(b).multiplyScalar(0.5); } }
    mid.set(key(c), d.clone());
  }
  return repaint(geo, c => pick(mid.get(key(c)) ?? c), () => {}, {from: 'slots', slots: HAIR, to: HAIR2});
}
