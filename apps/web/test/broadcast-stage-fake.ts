// #5366: a stand-in for Broadcast's planner (camera/broadcast-page.ts) in tests that run without a page, where the real
// one cannot load (it starts a worker). It films each choice's focus from a fixed offset, or answers `answer` instead.
import type { StageLoader } from '../src/WorldBroadcast.ts';

type Entities = Record<string, { p: readonly number[] } | undefined>;
export type FakeStage = { answer: 'shot' | 'reject' | null; calls: number };

export function fakeStage(stage: FakeStage = { answer: 'shot', calls: 0 }): StageLoader & { stage: FakeStage } {
  class BroadcastStage {
    private away = true;
    get filming() { return !this.away; }
    leave() { this.away = true; }
    stories() { return []; }
    shot(choice: { focus: string }, f: { entities: Entities }) {
      stage.calls++;
      if (stage.answer !== 'shot') { this.away = true; return stage.answer; }
      const p = f.entities[choice.focus]?.p ?? [0, 0, 0], cut = this.away; this.away = false;
      return { pose: { eye: [p[0] + 6, p[1] + 2, p[2] + 6], look: [p[0], p[1] + 1, p[2]], fov: 45, cut, shot: 'still', reason: 'fake', high: false },
        beat: { kind: 'soul', lead: choice.focus, wide: false, scene: null, why: 'fake' }, lead: choice.focus, souls: [choice.focus], move: null };
    }
  }
  return { stage, load: async () => ({ BroadcastStage }) as never, retryMs: 0 };
}
/** The loader settles on the next turn of the event loop. */
export const loaded = () => new Promise<void>(r => setTimeout(r, 0));
