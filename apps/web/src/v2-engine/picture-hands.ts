// #8850: the things in the Souls' hands, put right on the very frame the picture reaches a take or a set-down. The entity
// layer asks on each frame, before its log of diffs (WorldEntityLayer applyEdge), so a change is never late, never waits
// behind another diff and is never passed over (hand-step.ts).
import type { CarriedParts } from './take-parts.ts';
import type { CreatorKinds } from './creator-kinds.ts';
import type { LayerLike, WorldDiff, WorldState } from './world-state.ts';
import { TICK_US } from './takes.ts';

/** The tick the bodies are drawn at when the picture is at `tick`: the same, but a picture that stands at the end of the
 *  newest chunk (the next is late) draws them as they are just before it, so a change dated on that end is still to come. */
export function bodiesTick(chunks: readonly { fromTick: number; toTick: number }[], tick: number): number {
  let end = -Infinity;
  for (const c of chunks) { if (c.fromTick <= tick && tick < c.toTick) return tick; if (c.toTick <= tick) end = Math.max(end, c.toTick); }
  return end === -Infinity ? tick : end - 1e-3;
}

/** What brings the layer's hand things to where they are at the picture's `tick`: nearly always nothing. `again`: look at
 *  each thing that has changed hands lately, also where nothing is due (a diff from the log may have moved one). */
export function handsNow(parts: CarriedParts, world: WorldState, kinds: CreatorKinds, layer: LayerLike, tick: number, again = false): WorldDiff[] {
  if (!(tick > 0)) return []; // no picture yet
  const due = parts.handsAt(tick * TICK_US, again);
  if (!due) return [];
  return [world.hand(layer, due.nodes as never, due.removed), kinds.hand(layer, due.nodes as never, due.removed)].filter((d) => d !== null);
}
