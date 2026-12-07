// #6517: one line that tells a signed-out stranger what they are looking at, for 10 s once the arrival card has
// lifted: the world's name, that it is live, how many Souls are awake and that each is run by its owner's own AI
// agent, with a way in. Drawn in the Follow hint's place and box (world-chrome.css); a Follow hint takes its place
// and it never comes back. It adds no request and reads or writes no storage: once per page load.
import { useEffect, useState } from 'react';
import { whenMarked } from './arrival-marks.ts';
import type { Body } from './soul-state.ts';

export const STRANGER_LINE_MS = 10_000;

export type StrangerText = { name: string; text: string; link: { href: string; label: string } };

/** The sentence after the world's name and the link beside it. Plain text: the name is never markup. */
export function strangerText(worldName: string, awake: number): StrangerText {
  if (awake <= 0) return { name: worldName, text: 'nobody is awake here right now', link: { href: '/', label: 'See other worlds' } };
  const text = awake === 1 ? 'live · 1 Soul awake, run by its owner\'s own AI agent' : `live · ${awake} Souls awake, each run by its owner's own AI agent`;
  return { name: worldName, text, link: { href: '#join', label: 'Get a Soul' } };
}

/** Souls not asleep and not zombie; a Soul with no known body state counts as awake. */
export function awakeCount(soulIds: Iterable<string>, bodies: ReadonlyMap<string, Body>): number {
  let n = 0;
  for (const id of soulIds) { const s = bodies.get(id)?.state; if (s !== 'asleep' && s !== 'zombie') n++; }
  return n;
}

/** A page that is a picture (`?shot`), a clean feed (`?feed`) or inside another page never shows the line. */
function plainPage(): boolean {
  try {
    const q = new URLSearchParams(location.search);
    if (q.has('shot') || q.has('feed')) return false;
    return window.self === window.top;
  } catch { return false; }
}

type Props = { worldName: string; awake: number; signedOut: boolean; following: boolean; drawn: boolean };

/** What the line draws while its window is open: nothing unless signed out (and known to be), drawn and not following. */
export function StrangerLineView({ worldName, awake, signedOut, following, drawn }: Props) {
  if (!signedOut || following || !drawn) return null;
  const t = strangerText(worldName, awake);
  return <div className="viewer-follow-hint stranger-line" role="status" aria-live="polite"><b>{t.name}</b> · {t.text} · <a href={t.link.href}>{t.link.label}</a></div>;
}

/** Opens its window when the arrival card is done, closes it after 10 s or at the first Follow, whichever comes first. */
export function StrangerLine(props: Props) {
  const [phase, setPhase] = useState<'waiting' | 'open' | 'over'>('waiting');
  useEffect(() => {
    if (!plainPage()) { setPhase('over'); return; }
    let timer: ReturnType<typeof setTimeout> | undefined, gone = false;
    void whenMarked('card-done').then(() => {
      if (gone) return;
      setPhase(p => p === 'waiting' ? 'open' : p);
      timer = setTimeout(() => setPhase('over'), STRANGER_LINE_MS);
    });
    return () => { gone = true; if (timer) clearTimeout(timer); };
  }, []);
  useEffect(() => { if (props.following) setPhase('over'); }, [props.following]);
  return phase === 'open' ? <StrangerLineView {...props} /> : null;
}
