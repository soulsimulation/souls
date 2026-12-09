// Two-tone hair (looks T7): the head's hair (the kit's hairstyles and the recipe pieces alike) repainted, whole triangles at
// a time, from the hair slots into the palette slot `hair2` by where each triangle lies on the hair. Facial hair has its
// own slot (`beard`) and is never toned. No triangle is added (garments.ts repaint splits shared vertices only).
//   tips     the lower ends: the bottom 30 % of the hair's height (a long fall's ends, a short cut's nape and sideburns)
//   roots    the band nearest the scalp: the top 25 % of the hair's height
//   top      the upper cap: everything above the temples (4 cm over the eye line)
//   streaks  a few bands by angle around the head (one framing the face), top to ends
import * as THREE from 'three';
import {SLOTS, type Look} from './look.ts';
import {repaint} from './garments.ts';

const HAIR = [SLOTS.indexOf('hair'), SLOTS.indexOf('hairShade')] as const, HAIR2 = SLOTS.indexOf('hair2');
/** Streak bands: centre azimuths (0 = straight ahead, +π/2 the body's left) and half-width, radians. */
const STREAKS = [0.42, -1.3, 2.2, -2.75, 1.45], STREAK_HALF = 0.16;

/** `geo` (a head part in kit format, bind space) with its hair in the look's tone; `geo` itself for a solid tone or no hair. */
export function toneHair(geo: THREE.BufferGeometry, tone: Look['hairTone'], eyeY: number): THREE.BufferGeometry {
  if (tone === 'solid') return geo;
  const P = geo.attributes.position, H = geo.attributes.hinfo, box = new THREE.Box3(), v = new THREE.Vector3();
  for (let i = 0; i < P.count; i++) if ((HAIR as readonly number[]).includes(H.getX(i))) box.expandByPoint(v.fromBufferAttribute(P, i));
  if (box.isEmpty()) return geo;
  const lo = box.min.y, span = Math.max(0.01, box.max.y - lo), cx = (box.min.x + box.max.x) / 2, cz = (box.min.z + box.max.z) / 2;
  const at = (c: THREE.Vector3) => (c.y - lo) / span;
  const pick: (c: THREE.Vector3) => boolean = tone === 'tips' ? c => at(c) < 0.3
    : tone === 'roots' ? c => at(c) > 0.75
    : tone === 'top' ? c => c.y > eyeY + 0.04
    : c => { const phi = Math.atan2(c.x - cx, c.z - cz); return STREAKS.some(s => Math.abs(Math.atan2(Math.sin(phi - s), Math.cos(phi - s))) < STREAK_HALF); };
  return repaint(geo, c => pick(c), () => {}, {from: 'slots', slots: HAIR, to: HAIR2});
}
