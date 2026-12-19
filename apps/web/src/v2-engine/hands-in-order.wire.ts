// What use-v2-souls.ts does with the pieces hands-in-order.test.ts puts together (a React hook built by Vite, so not run).
import type { CarriedParts } from './take-parts.ts';
import type { CreatorKinds } from './creator-kinds.ts';
import type { EdgeLog, LayerLike, WorldState } from './world-state.ts';
import { setHandStep } from './hand-step.ts';
import { bodiesTick, handsNow } from './picture-hands.ts';

export function wire({ parts, world, kinds, layer, edges, chunks }: { parts: CarriedParts; world: WorldState; kinds: CreatorKinds; layer: LayerLike; edges: EdgeLog; chunks: () => readonly { fromTick: number; toTick: number }[] }) {
  world.keeps = kinds.keeps = (id) => parts.keeps(id);
  setHandStep((l, tick, again) => handsNow(parts, world, kinds, l, bodiesTick(chunks(), tick), again));
  return {
    /** The 200 ms timer, with the moving frames drawn at `at` (µs): the log of diffs, when it has changed. */
    timer(at: number): readonly unknown[] | undefined {
      const moving = parts.frames(at);
      world.frames(moving as never);
      const diff = world.next(layer, 0);
      let log = diff ? edges.step([], diff) : undefined;
      kinds.apply(moving as never, []);
      const made = kinds.next(layer, 0, diff?.seq);
      if (made) log = edges.step([], made);
      return log;
    },
    done: () => setHandStep(null),
  };
}
