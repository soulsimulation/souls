// #7598: a Soul on the new engine whose directory keeps no picture and no portrait gets its portrait drawn here, on the
// home page, from the look it was paired with (the launcher's `body`, tools/world-launcher/my-souls.mjs), once: the
// drawing is the world page's own (SoulAvatars.ts WorldSoulAvatars over the humanoid kit's rig, as HomeSoulBody.tsx
// composes it), shown at once and kept by the directory (`POST /v1/account/souls/portrait`, as the world page keeps
// one: portrait-keeper.ts). The next visit lists the kept portrait as the Soul's photo, so it is never drawn again.
// #7620: a Soul with no look of its own is drawn in its seeded look (L4's appearanceFromSeed by its page id), the one
// the world page dresses it in (v2-engine/take-bodies.ts seededLookOf), so both draw the same face; an imported Soul's
// look is the one it was brought over with, which the directory lists. Initials stay only when the drawing fails.
import type { HomeSoul } from './HomeSouls.tsx';
import { portraitBody } from '../v2-engine/portrait-body.ts';

/** A drawn portrait as a `data:` PNG URL, or null when it could not be drawn. */
export type DrawPortrait = (soul: HomeSoul) => Promise<string | null>;
/** Keeps a drawn portrait (base64url PNG) for a Soul's directory grant; resolves whether the directory kept it. */
export type KeepPortrait = (grant: string, portrait: string) => Promise<boolean>;

/** The directory's grant of a new-engine Soul from its home id (`s_<hex>-<n>` is `soul-<hex>-<n>`, my-souls.mjs
 *  `v2SoulId`), or null for an old-engine Soul (it has a birth time; its world keeps its portrait itself). */
export function grantOf(soul: HomeSoul): string | null {
  return soul.bornAt === null && /^s_[0-9a-z]+-[0-9]+$/i.test(soul.id) ? `soul-${soul.id.slice(2)}` : null;
}

/** The Souls whose portrait the home draws now: new-engine Souls with no photo, in their look or their seeded one. */
export function portraitsToDraw(souls: readonly HomeSoul[]): HomeSoul[] {
  return souls.filter((s) => !s.photoUrl && grantOf(s) !== null);
}

/** The look a Soul's portrait is drawn in: the one it was paired or brought over with, else its seeded look (`seeded`,
 *  by its page id, as the world page dresses a Soul with none). */
export function lookToDraw(soul: HomeSoul, seeded: (id: string) => Record<string, unknown>): Record<string, unknown> {
  return soul.body?.params ?? seeded(soul.id);
}

/** Draws each Soul `portraitsToDraw` names, one at a time, shows it (`show`) and keeps it (`keep`). */
export async function keepHomePortraits(souls: readonly HomeSoul[], draw: DrawPortrait, keep: KeepPortrait, show: (id: string, url: string) => void): Promise<void> {
  for (const soul of portraitsToDraw(souls)) {
    const url = await draw(soul).catch(() => null), body = url ? portraitBody(url) : null;
    if (!url || !body) continue;
    show(soul.id, url);
    await keep(grantOf(soul) as string, body).catch(() => false);
  }
}

/** The world page's portrait of a Soul's paired look, drawn by HomeSoulBody.tsx's chunk (the kit and rig it already
 *  carries for the modal), so the home's first load carries none of it. */
export const drawWithKit: DrawPortrait = async (soul) => {
  const kit = await import('./HomeSoulBody.tsx');
  return kit.homePortrait(soul.id, lookToDraw(soul, kit.seededLook));
};

/** Keeps a portrait through the site's front door as the signed-in person (`headers`, the home's own): a local
 *  `dev:<name>` sign-in as the directory's test person, as the world page's `accountPost` sends it. */
export function keepThroughDirectory(base: string, headers: Record<string, string>): KeepPortrait {
  const token = /^Bearer\s+(\S+)$/i.exec(headers.authorization ?? '')?.[1] ?? null, dev = token?.startsWith('dev:') ? token.slice(4) : null;
  return async (soul, portrait) => {
    if (!token) return false;
    const r = await fetch(`${base}/v1/account/souls/portrait`, { method: 'POST', cache: 'no-store', credentials: 'omit', referrerPolicy: 'no-referrer',
      headers: { 'content-type': 'application/json', ...(dev ? {} : { authorization: `Bearer ${token}` }) },
      body: JSON.stringify(dev ? { soul, portrait, test_person: dev } : { soul, portrait }) });
    return r.ok;
  };
}
