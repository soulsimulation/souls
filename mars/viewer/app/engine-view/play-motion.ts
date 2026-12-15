import * as THREE from 'three';
// todo (leisure): playground seats that move with the people on them. The engine keeps a rider seated at the spot (pose.p,
// seatHeight); the viewer swings the rider about the swing's top bar, and the scenery seat (decorative-motion.ts kind
// 'swing-seat') turns by the same angle in the same frame. An empty seat hangs at rest. Seats are Eden's playground
// (eden-regions/south.ts); a rider elsewhere only leans. The see-saw is the world's thing: its plank follows the kind's
// `low_end` and its riders ride the plank (gen-mesh/vocab-look.ts, WorldEntityLayer.drawnMoveAt; #8444).

/** [left swing, right swing, unused, bicycles out] this frame; read by the scenery shader. */
export const PLAY_MOTION = { value: new THREE.Vector4(0, 0, 0, 0) };
export type PlaySeat = { kind: 'swing'; slot: 0 | 1;
  /** where a rider sits (x, z) and the pivot (x, height above the ground, z); swings turn about world x */
  at: readonly [number, number]; pivot: readonly [number, number, number] };
/** Swing frame top bar 2.3 m over seats 0.5 m high. */
export const SWING_TOP = 2.3, SWING_SEAT = 0.5;
export const EDEN_PLAY_SEATS: readonly PlaySeat[] = [
  { kind: 'swing', slot: 0, at: [13.3, 100], pivot: [13.3, SWING_TOP, 100] },
  { kind: 'swing', slot: 1, at: [14.7, 100], pivot: [14.7, SWING_TOP, 100] },
];
/** A rider's seat: the nearest of this kind within 0.6 m of the body point. */
export function playSeatAt(kind: 'swing', x: number, z: number, seats: readonly PlaySeat[] = EDEN_PLAY_SEATS): PlaySeat | null {
  let best: PlaySeat | null = null, bd = 0.6;
  for (const s of seats) { const d = Math.hypot(s.at[0] - x, s.at[1] - z); if (s.kind === kind && d < bd) { best = s; bd = d; } }
  return best;
}
/** Swing: about 2.7 s a beat (a 1.8 m pendulum), ±0.45 rad, each rider at their own phase. */
export const swingAngle = (t: number) => 0.45 * Math.sin((t * 2 * Math.PI) / 2.7);

const _q = new THREE.Quaternion(), _p = new THREE.Vector3(), _axis = new THREE.Vector3();
/** Move a seated rider (holder at its ground point, already posed) with its swing: the whole body turns about the top bar
 *  (about world x). */
export function rideSeat(holder: THREE.Object3D, seat: PlaySeat, angle: number) {
  const ground = holder.position.y, pivot = _p.set(seat.pivot[0], ground + seat.pivot[1], seat.pivot[2]);
  _q.setFromAxisAngle(_axis.set(1, 0, 0), angle);
  holder.position.sub(pivot).applyQuaternion(_q).add(pivot); holder.quaternion.premultiply(_q);
  PLAY_MOTION.value.setComponent(seat.slot, angle);
}
