// #6359: a hidden tab's stream reader read the pointer four times a second and a part twice a second, for as long as the
// tab stayed open. The reader pauses once the page has been hidden for HIDDEN_PAUSE_MS, so a person who switches apps
// for a moment comes back to a live picture, and reads again at once when the page is shown (bridge.ts `hidden`).
// Recording sources (the clean feed, a shot, a tracked camera) may run in a window that is not in front: never paused.

/** How long the page is hidden before its reader pauses. */
export const HIDDEN_PAUSE_MS = 30_000;

/** Whether a page at this address pauses its reader when hidden: not a clean feed (`?feed=1`, #2492), a shot
 *  (`?shot=1`) or a tracked camera (`?track=`). */
export function pausesWhenHidden(search: string): boolean {
  const q = new URLSearchParams(search);
  return q.get('feed') !== '1' && q.get('shot') !== '1' && !q.has('track');
}

type Doc = Pick<Document, 'visibilityState' | 'addEventListener' | 'removeEventListener'>;
type Timers = { setTimeout: (f: () => void, ms: number) => unknown; clearTimeout: (t: unknown) => void };

/** Calls `pause` once the page has been hidden for HIDDEN_PAUSE_MS, and `resume` when it is shown again after a pause;
 *  a page shown before then changes nothing. Returns the clean-up. */
export function watchHidden(doc: Doc, pause: () => void, resume: () => void, timers: Timers = globalThis as unknown as Timers): () => void {
  let timer: unknown = null, paused = false;
  const changed = () => {
    if (doc.visibilityState === 'hidden') {
      if (timer === null && !paused) timer = timers.setTimeout(() => { timer = null; paused = true; pause(); }, HIDDEN_PAUSE_MS);
      return;
    }
    if (timer !== null) { timers.clearTimeout(timer); timer = null; }
    if (paused) { paused = false; resume(); }
  };
  doc.addEventListener('visibilitychange', changed);
  changed();
  return () => { doc.removeEventListener('visibilitychange', changed); if (timer !== null) timers.clearTimeout(timer); };
}
