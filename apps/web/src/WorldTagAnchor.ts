import * as THREE from 'three';

/** #7054: a Soul's name plate and speech bubble hang on its drawn body, read after the body is posed, never on a second
 * reading of the world's positions (the two drew metres apart: a hovering body's ground point, a clip that moves the
 * body off its root). The page draws the body; the plate follows what it drew.
 *
 * `DrawnPlace` is where the drawn head is: a humanoid's Head bone, or a floater's drawn top. */
export type DrawnPlace = {
  /** The drawn head, world metres: a humanoid's Head bone, a floater's top. */
  x: number; y: number; z: number;
  /** A floater's drawn underside (its plate hangs from there, not from the ground it hovers over). */
  under?: number;
};

/** From a humanoid's Head bone to the bottom of a plate over its head: the head above its bone, hair, a hand's gap. */
export const OVER_HEAD = 0.42;
/** From a humanoid's Head bone to its speech bubble's tail (standing: 1.9 m above the ground, as before). */
export const BUBBLE_OVER_HEAD = 0.32;
/** From a floater's drawn top to its speech bubble's tail; from its underside to its plate's top. */
export const FLOATER_GAP = 0.15;
/** A body whose model has no Head bone yet (still loading) is looked at again after this long, ms. */
const LOOK_AGAIN_MS = 1000;

const _v = new THREE.Vector3();

/** Finds and keeps each drawn body's Head bone. */
export class DrawnHeads {
  private readonly heads = new WeakMap<THREE.Object3D, { bone: THREE.Object3D | null; at: number }>();

  /** The drawn head of `root` (a humanoid's holder, or a floater's when `floaterRadius` is given), or null when nothing
   *  is drawn there (no body, or one hidden). `now` is a clock in ms (performance.now). */
  place(root: THREE.Object3D | null | undefined, floaterRadius: number | null, now: number): DrawnPlace | null {
    if (!root || !drawn(root)) return null;
    if (floaterRadius !== null) {
      // a floater's holder is its drawn centre (floaters.ts: ground + hover + bob)
      const c = root.getWorldPosition(_v);
      return { x: c.x, y: c.y + floaterRadius, z: c.z, under: c.y - floaterRadius };
    }
    let seen = this.heads.get(root);
    if (!seen || (!seen.bone && now - seen.at > LOOK_AGAIN_MS) || (seen.bone && !isUnder(seen.bone, root))) {
      seen = { bone: root.getObjectByName('Head') ?? null, at: now };
      this.heads.set(root, seen);
    }
    if (!seen.bone) return null;
    const h = seen.bone.getWorldPosition(_v);
    return { x: h.x, y: h.y, z: h.z };
  }
}

/** Where a Soul's labels hang this frame. `ground` is the world's ground point for the Soul (the fallback when no body is
 *  drawn); `standing` the old fixed heights above it, used only then. */
export type TagPlace = {
  /** The ground point the plate hangs from (C2: under the body), x and z under the drawn head. */
  plateGround: [number, number, number];
  /** A floater's underside: the plate's top is held at or under it. */
  under: number | null;
  /** A seated body's plate bottom over its drawn head, or null. */
  over: number | null;
  /** The speech bubble's tail. */
  bubble: [number, number, number];
};

export function tagPlace(drawnHead: DrawnPlace | null, ground: readonly [number, number, number],
  fallback: { bubble: number; seated: number | null }, floater: boolean): TagPlace {
  if (!drawnHead) {
    const g: [number, number, number] = [ground[0], ground[1], ground[2]];
    return { plateGround: g, under: null, over: fallback.seated === null ? null : ground[1] + fallback.seated,
      bubble: [ground[0], ground[1] + (fallback.seated ?? fallback.bubble), ground[2]] };
  }
  const { x, z } = drawnHead;
  if (floater) return { plateGround: [x, ground[1], z], under: drawnHead.under ?? null, over: null, bubble: [x, drawnHead.y + FLOATER_GAP, z] };
  const over = fallback.seated === null ? null : drawnHead.y + OVER_HEAD;
  // a lying body's head is near the ground: its bubble keeps the old height over it, never lower
  return { plateGround: [x, ground[1], z], under: null, over,
    bubble: [x, over ?? Math.max(drawnHead.y + BUBBLE_OVER_HEAD, ground[1] + fallback.bubble), z] };
}

function drawn(o: THREE.Object3D) {
  for (let p: THREE.Object3D | null = o; p; p = p.parent) if (!p.visible) return false;
  return true;
}
function isUnder(o: THREE.Object3D, root: THREE.Object3D) {
  for (let p: THREE.Object3D | null = o; p; p = p.parent) if (p === root) return true;
  return false;
}
