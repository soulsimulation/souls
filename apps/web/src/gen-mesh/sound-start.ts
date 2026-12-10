// #6854: the soundscape (sound.ts with its plan, music, voice, flute and the piano score) is loaded on the page's first
// gesture, not in its first phase: nothing sounds before one (browsers refuse audio until then). The AudioContext is
// made here, inside that gesture, so a browser that allows audio only within the gesture itself (Safari) starts it;
// the sound layer takes it when it has loaded, and from then on its own listeners answer every later gesture.

const GESTURES = ['pointerdown', 'keydown', 'touchstart', 'touchend', 'click'] as const;
let early: AudioContext | null = null, loading: Promise<void> | null = null;

/** The context made in the first gesture, once; null if none was made (no Web Audio, or already taken). */
export function takeEarlyContext(): AudioContext | null { const c = early; early = null; return c; }

function first() {
  for (const ev of GESTURES) window.removeEventListener(ev, first, { capture: true });
  if (loading) return;
  try { if (!early && typeof AudioContext !== 'undefined') { early = new AudioContext(); void early.resume().catch(() => {}); } } catch { early = null; }
  // a load that fails (the network dropped) is tried again on the next gesture
  loading = import('./sound.ts').then((s) => s.soundGesture(), () => { loading = null; listen(); });
}
const listen = () => { for (const ev of GESTURES) window.addEventListener(ev, first, { capture: true, passive: true }); };

if (typeof window !== 'undefined') listen();
