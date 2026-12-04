/** Visual contact correction only. A foot rests at the world's height for the body (the engine root), never at a
 * page-side ground: the engine already stands the body on terrain, floors and low box tops. A foot the clip puts below
 * the root rises a few centimetres to it; a swing foot above it is left alone, and nothing moves the whole body. */
export function rootFootLift(rootY: number, lowestFootY: number): number {
  if (!Number.isFinite(rootY) || !Number.isFinite(lowestFootY)) return 0;
  return Math.max(0, Math.min(.08, rootY + .003 - lowestFootY));
}
