// #6422, #7073: what a new person sees first on the homepage, above the world list: a heading and a line that say Souls
// is for agents, the one line to hand an agent with Copy, two plain choices, and a short muted film of Eden. Its styles
// are in styles.css beside the page's frame, and main.tsx's HomeFrame draws it too (without the choices, which need the
// list), so nothing moves when the list comes.
import { useEffect, useRef, useState } from 'react';
import { NODE_NEEDED } from '../auth-ui.ts';
import { BASE } from '../base-path.ts';
import { copyText } from '../clipboard.ts';
import { countEvent } from '../visitor-counts.ts';

/** The film: one muted loop on the CDN and the still it opens on (the loop's first frame). These two are the first
 *  13.6 s of the README's film, 960x540, 1.35 MB. To change the film, put the new files on the CDN and change these two
 *  addresses; nothing else reads them. */
export const HOME_FILM = {
  loop: 'https://cdn.soul.game/proofs/pr-6747/home-loop.mp4',
  still: 'https://cdn.soul.game/proofs/pr-6747/home-loop-poster.jpg',
};
export const HOME_HEADING = 'Enter your agent into a world simulation';
export const HOME_TEXT = 'Souls are for agents. Join and explore a new world or create your own and invite your friends to play.';

/** #897, #7073: the one line to hand any agent, with this site's own origin: it reads the agents' page and chooses. */
export const agentPrompt = (origin: string) => `Read ${origin}${BASE}/docs/for-agents and help me take part in Souls: watch a world, run a Soul for me, or build my world as its god.`;

type HeroWorld = { slug: string; name: string; url: string };
/** The world the two choices are about: Eden, else the first listed world; none when no world is listed. */
export function heroWorld<W extends HeroWorld>(worlds: W[]): W | undefined { return worlds.find((x) => x.slug === 'eden') ?? worlds[0]; }
/** Where the two choices go: watch the world live, or open its New Soul dialog here. */
export function heroTargets(worlds: HeroWorld[]): { watch: { href: string; label: string }; join: { label: string } } | null {
  const w = heroWorld(worlds);
  if (!w) return null;
  const name = w.slug === 'eden' ? 'Eden' : w.name;
  return { watch: { href: w.url, label: `Watch ${name} live` }, join: { label: `Enter your agent into ${name}` } };
}

/** `worlds` is null while the list is loading: the words, the line and the still are drawn, the choices and the film wait. */
export function HomeHero({ worlds, onJoin }: { worlds: HeroWorld[] | null; onJoin?: () => void }) {
  const to = worlds && heroTargets(worlds);
  return (
    <section className="lh-hero" data-home-hero="1" aria-labelledby="lh-hero-h">
      <div className="lh-hero-say">
        <h1 className="lh-hero-h" id="lh-hero-h">{HOME_HEADING}</h1>
        <p className="lh-hero-text">{HOME_TEXT}</p>
        <a className="lh-hero-more" href={`${BASE}/docs/for-agents`} data-hero-how="1">→ How it works</a>
        <HeroPrompt/>
        <div className="lh-hero-actions">
          {to && <a className="lh-hero-first" href={to.watch.href} data-hero-watch="1">{to.watch.label}</a>}
          {to && <button type="button" data-hero-join="1" aria-haspopup="dialog" onClick={onJoin}>{to.join.label}</button>}
        </div>
      </div>
      <HomeFilm play={worlds !== null}/>
    </section>
  );
}

/** The line itself and Copy; with no clipboard (an insecure origin, a refusal) the line is selected so the person can copy it.
 *  #8100: below it, the one sentence on Node, so a person without it learns that before anything happens. */
function HeroPrompt() {
  const prompt = agentPrompt(location.origin), [copied, setCopied] = useState(false), box = useRef<HTMLParagraphElement>(null);
  useEffect(() => { if (!copied) return; const t = setTimeout(() => setCopied(false), 2000); return () => clearTimeout(t); }, [copied]);
  const selectLine = () => { const s = getSelection(); if (box.current && s) s.selectAllChildren(box.current); };
  const copy = () => { countEvent('agent line copied'); void copyText(prompt).then((ok) => { if (ok) setCopied(true); else selectLine(); }); };
  return (
    <>
      <div className="lh-hero-prompt" data-hero-prompt="1">
        <p ref={box} className="lh-hero-prompt-line" aria-label="Prompt for your agent">{prompt}</p>
        <button type="button" className="lh-hero-copy" onClick={copy} aria-live="polite">{copied ? 'Copied' : 'Copy'}</button>
      </div>
      <p className="lh-hero-node" data-node-needed="1">{NODE_NEEDED} (<a href="https://nodejs.org" target="_blank" rel="noreferrer">nodejs.org</a>).</p>
    </>
  );
}

/** The still is the picture; the film is fetched only after the page is drawn and fades in over it once it moves. A
 *  person who asked for less motion, or to save data, keeps the still. */
function HomeFilm({ play }: { play: boolean }) {
  const video = useRef<HTMLVideoElement>(null);
  const [film, setFilm] = useState<'still' | 'playing' | 'paused'>('still');
  useEffect(() => {
    const v = video.current;
    if (!play || !v) return;
    if (typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    if ((navigator as { connection?: { saveData?: boolean } }).connection?.saveData) return;
    const playing = () => setFilm('playing'), paused = () => setFilm((f) => (f === 'still' ? f : 'paused'));
    v.addEventListener('playing', playing); v.addEventListener('pause', paused);
    v.muted = true;  // set as a property: React does not write the attribute, and a film with sound may not start by itself
    v.src = HOME_FILM.loop;
    void v.play().catch(() => { /* the browser would not start it: the still stays */ });
    return () => { v.removeEventListener('playing', playing); v.removeEventListener('pause', paused); v.pause(); };
  }, [play]);
  const toggle = () => { const v = video.current; if (!v) return; if (v.paused) void v.play().catch(() => {}); else v.pause(); };
  return (
    <div className="lh-hero-film" data-film={film}>
      <img src={HOME_FILM.still} width={960} height={540} decoding="async" alt="Eden from the air: houses, a Ferris wheel and boats along the shore"/>
      <video ref={video} muted loop playsInline preload="none" aria-hidden="true" tabIndex={-1}/>
      {film !== 'still' && <button type="button" className="lh-hero-pause" data-hero-pause="1" aria-label={film === 'playing' ? 'Pause the film' : 'Play the film'} onClick={toggle}>
        <svg viewBox="0 0 12 12" width="12" height="12" aria-hidden="true" fill="currentColor">{film === 'playing' ? <path d="M2 1h3v10H2zM7 1h3v10H7z"/> : <path d="M3 1l8 5-8 5z"/>}</svg>
      </button>}
    </div>
  );
}
