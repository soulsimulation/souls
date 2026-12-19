// #8850: the things in the Souls' hands, put right on the very frame the picture reaches a take or a set-down. The entity
// layer asks on each frame, before its log of diffs (WorldEntityLayer applyEdge), so a change is never late, never waits
// behind another diff and is never passed over (hand-step.ts).
import type { CarriedParts } from './take-parts.ts';
import type { CreatorKinds } from './creator-kinds.ts';
import type { EdgeLog, LayerLike, WorldDiff, WorldState } from './world-state.ts';
import { setHandStep } from './hand-step.ts';
import { TICK_US } from './tick.ts';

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

/** Puts the page's pieces together (use-v2-souls.ts, and hands-in-order.test.ts as the page does): a thing taken or set down
 *  changes on the picture's own frame, each change in its turn, and one that leaves the world stays until its last is drawn.
 *  Gives the 200 ms timer's step: the moving frames where the page draws now (`at`, µs) go to the creator's kinds and the
 *  world's own things both, and what each then changes into the one log of diffs. `setHandStep(null)` ends it. */
export function wireHands(parts: CarriedParts, world: WorldState, kinds: CreatorKinds, edges: EdgeLog, chunks: () => Parameters<typeof bodiesTick>[0]) {
  world.keeps = kinds.keeps = (id) => parts.keeps(id);
  setHandStep((layer, tick, again) => handsNow(parts, world, kinds, layer, bodiesTick(chunks(), tick), again));
  return (layer: LayerLike | undefined, at: number, now: number, said: readonly unknown[], plans: boolean): readonly unknown[] => {
    const moving = parts.frames(at);
    world.frames(moving);
    const diff = world.next(layer, now);
    // what the Souls said aloud (take-speech.ts; the speech layer and dialogue dock read it as public) and the world
    // diffs, in one log: a diff is never dropped when the speech changes
    const log = edges.step(said, diff);
    kinds.apply(moving, []);
    kinds.showPlans = plans; // #5508: a plan is drawn only while its creator's Build is open
    const made = kinds.next(layer, now, diff?.seq);
    return made ? edges.step(said, made) : log;
  };
}
