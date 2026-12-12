// #5366: a stand-in for Broadcast's planner (camera/broadcast-page.ts) in tests that run without a page, where the real
// one cannot load (it starts a worker). It films each choice's focus from a fixed offset, or answers `answer` instead.
import type { StageLoader } from '../src/WorldBroadcast.ts';

type Entities = Record<string, { p: readonly number[] } | undefined>;
/** `screens` (#7980): how many times Broadcast said the shot was covered near the lens; `moves`: whether the stand-in then
 *  films from the other side of its subject. */
export type FakeStage = { answer: 'shot' | 'reject' | null; calls: number; screens?: number; moves?: boolean;
  /** #7991: the places Broadcast gave up for a subject, and whether the stand-in films from the other side when its
   *  place for the subject was given up (`places`), else from the same (as a stage that does not keep them). */
  given?: { subject: string; eye: number[]; until: number }[]; places?: boolean };

export function fakeStage(stage: FakeStage = { answer: 'shot', calls: 0 }): StageLoader & { stage: FakeStage } {
  class BroadcastStage {
    private away = true;
    get filming() { return !this.away; }
    leave() { this.away = true; }
    stories() { return []; }
    private side = 1;
    screened() { stage.screens = (stage.screens ?? 0) + 1; if (stage.moves) this.side = -1; }
    screen(subject: string, eye: number[], until: number) { (stage.given ??= []).push({ subject, eye: [...eye], until }); }
    shot(choice: { focus: string }, f: { entities: Entities }, _eye?: unknown, _look?: unknown, now = 0) {
      stage.calls++;
      if (stage.answer !== 'shot') { this.away = true; return stage.answer; }
      const p = f.entities[choice.focus]?.p ?? [0, 0, 0], cut = this.away; this.away = false;
      if (stage.places && cut) this.side = (stage.given ?? []).some((g) => g.subject === choice.focus && g.until > now && Math.abs(g.eye[0] - (p[0] + 6)) < 1.5) ? -1 : 1;
      return { pose: { eye: [p[0] + 6 * this.side, p[1] + 2, p[2] + 6], look: [p[0], p[1] + 1, p[2]], fov: 45, cut, shot: 'still', reason: 'fake', high: false },
        beat: { kind: 'soul', lead: choice.focus, wide: false, scene: null, why: 'fake' }, lead: choice.focus, souls: [choice.focus], move: null };
    }
  }
  return { stage, load: async () => ({ BroadcastStage }) as never, retryMs: 0 };
}
/** The loader settles on the next turn of the event loop. */
export const loaded = () => new Promise<void>(r => setTimeout(r, 0));
