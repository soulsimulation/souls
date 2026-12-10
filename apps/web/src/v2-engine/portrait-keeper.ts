// #7074: the portrait this page draws of each of the signed-in person's own Souls (SoulAvatars.ts, from its body) is
// kept by the directory (`POST /v1/account/souls/portrait`, v2/crates/directoryd/src/pairing/route.rs), so the home's
// My Souls shows the same face without a world (tools/world-launcher/my-souls.mjs `directorySouls`). A portrait is sent
// when it differs from the one the directory listed, once per drawing; a stand-in's (the body not loaded yet) never.
// #7598: every listed Soul this page draws, whichever world the directory names for it (a Soul brought over from today's
// engine is listed under its old world's name) and whether or not an avatar of it shows: the page asks for each one's
// portrait itself, so the owner's visit to any world a Soul is in is enough.
import { soulAvatars, wantPortrait } from '../SoulAvatars.ts';

/** One of the person's Souls on this world as the directory listed it: the page's id, its grant, its kept portrait. */
export type KeptPortrait = { id: string; grant: string; portrait: string | null };
/** Sends one portrait (base64url PNG) for a grant; resolves whether the directory kept it. */
export type SendPortrait = (grant: string, portrait: string) => Promise<boolean>;

const PNG = /^data:image\/png;base64,([A-Za-z0-9+/]+=*)$/;

/** The Soul rows of `/v1/account/souls`, with their kept portraits. Only a Soul this page draws is ever sent, so the
 *  world each row names is not asked: an imported Soul's names its old world. */
export function keptPortraits(body: unknown, soulIdOf: (grant: string) => string): KeptPortrait[] {
  const rows = (body as { souls?: unknown } | null)?.souls;
  if (!Array.isArray(rows)) return [];
  return rows.flatMap((r) => r && typeof r === 'object' && typeof r.soul === 'string' && r.soul.startsWith('soul-')
    ? [{ id: soulIdOf(r.soul), grant: r.soul as string, portrait: typeof r.portrait === 'string' ? r.portrait : null }] : []);
}

/** A drawn portrait's `data:` URL as the directory takes it (base64url, no padding), or null for anything but a PNG. */
export function portraitBody(url: string): string | null {
  const b = PNG.exec(url)?.[1];
  return b ? b.replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '') : null;
}

/** The portraits to send now: each listed Soul's drawn one (`drawn`, never a stand-in's) that is not the one kept and
 *  was not sent already (`sent`, by Soul). */
export function portraitsToSend(rows: readonly KeptPortrait[], drawn: (id: string) => { url: string; standIn: boolean } | undefined,
  sent: ReadonlyMap<string, string>): { id: string; grant: string; url: string }[] {
  return rows.flatMap((r) => {
    const d = drawn(r.id);
    return d && !d.standIn && d.url !== r.portrait && d.url !== sent.get(r.id) && portraitBody(d.url) ? [{ id: r.id, grant: r.grant, url: d.url }] : [];
  });
}

let rows: readonly KeptPortrait[] = [];
let send: SendPortrait | null = null;
/** The portraits this keeper asked the world to draw (`wantPortrait`), each with its release. */
const wanted = new Map<string, () => void>();
let timer: ReturnType<typeof setTimeout> | null = null;
const sent = new Map<string, string>();
/** A body's portrait is drawn again as its parts load: the last one of a few seconds is the one sent. */
const SETTLE_MS = 3000;
const drawnNow = (id: string) => {
  const url = soulAvatars.images.get(id);
  return url ? { url, standIn: (soulAvatars.sources.get(id)?.model ?? 'stand-in') === 'stand-in' } : undefined;
};
function flush() {
  timer = null;
  const to = send;
  if (!to) return;
  for (const p of portraitsToSend(rows, drawnNow, sent)) {
    sent.set(p.id, p.url);
    void to(p.grant, portraitBody(p.url) as string).then((ok) => { if (!ok && sent.get(p.id) === p.url) sent.delete(p.id); }, () => { if (sent.get(p.id) === p.url) sent.delete(p.id); });
  }
}
const later = () => { if (!timer) timer = setTimeout(flush, SETTLE_MS); };

/** Keeps the portraits of `listed` (the directory's latest list) through `post`, now and whenever the page draws one. */
export function keepPortraits(listed: readonly KeptPortrait[], post: SendPortrait): void {
  if (!send) soulAvatars.events.addEventListener('change', later);
  rows = listed; send = post;
  // the world draws a portrait only while one is wanted (LiveWorld.tsx): want each listed Soul's, whatever is shown
  const ids = new Set(listed.map((r) => r.id));
  for (const [id, release] of wanted) if (!ids.has(id)) { release(); wanted.delete(id); }
  for (const id of ids) if (!wanted.has(id)) wanted.set(id, wantPortrait(id));
  later();
}
