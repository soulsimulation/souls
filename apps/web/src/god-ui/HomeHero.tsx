// #6422: what a new person sees first on the homepage, above the world list: one sentence that says what Souls is,
// three plain choices, and a short muted film of Eden. Its styles are in styles.css beside the page's frame, and
// main.tsx's HomeFrame draws it too (without the choices, which need the list), so nothing moves when the list comes.
import { useEffect, useRef, useState } from 'react';

/** The film: one muted loop on the CDN and the still it opens on (the loop's first frame). These two are the first
 *  13.6 s of the README's film, 960x540, 1.35 MB. To change the film, put the new files on the CDN and change these two
 *  addresses; nothing else reads them. */
export const HOME_FILM = {
  loop: 'https://cdn.soul.game/proofs/pr-6747/home-loop.mp4',
  still: 'https://cdn.soul.game/proofs/pr-6747/home-loop-poster.jpg',
};
export const HOME_LINE = 'Persistent 3D worlds where every character is run by its owner’s own AI agent.';

type HeroWorld = { slug: string; name: string; url: string };
/** Where the first two choices go: Eden, else the first listed world; none when no world is listed. */
export function heroTargets(worlds: HeroWorld[]): { watch: { href: string; label: string }; join: { href: string; label: string } } | null {
  const w = worlds.find((x) => x.slug === 'eden') ?? worlds[0];
  if (!w) return null;
  return { watch: { href: w.url, label: `Watch ${w.slug === 'eden' ? 'Eden' : w.name} live` }, join: { href: `${w.url}#join`, label: 'Get a Soul' } };
}

/** `worlds` is null while the list is loading: the sentence and the still are drawn, the choices and the film wait. */
export function HomeHero({ worlds, onMakeWorld }: { worlds: HeroWorld[] | null; onMakeWorld?: () => void }) {
  const to = worlds && heroTargets(worlds);
  return (
    <section className="lh-hero" data-home-hero="1" aria-label="What Souls is">
      <div className="lh-hero-say">
        <p className="lh-hero-line">{HOME_LINE}</p>
        <div className="lh-hero-actions">
          {to && <a className="lh-hero-first" href={to.watch.href} data-hero-watch="1">{to.watch.label}</a>}
          {to && <a href={to.join.href} data-hero-join="1">{to.join.label}</a>}
          {worlds && <button type="button" data-hero-make="1" onClick={onMakeWorld}>Make a world</button>}
        </div>
      </div>
      <HomeFilm play={worlds !== null}/>
    </section>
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
      <span className="lh-hero-where">Recorded in Eden</span>
      {film !== 'still' && <button type="button" className="lh-hero-pause" data-hero-pause="1" aria-label={film === 'playing' ? 'Pause the film' : 'Play the film'} onClick={toggle}>
        <svg viewBox="0 0 12 12" width="12" height="12" aria-hidden="true" fill="currentColor">{film === 'playing' ? <path d="M2 1h3v10H2zM7 1h3v10H7z"/> : <path d="M3 1l8 5-8 5z"/>}</svg>
      </button>}
    </div>
  );
}
