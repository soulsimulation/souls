// The launcher's copy of the world page helpers in apps/server/src/inline-config.ts, and the site log's place from
// apps/server/src/moderation/store.ts (0.134 D2: the launcher imports nothing from the old world server).
import { join, resolve } from 'node:path';

/** JSON safe inside an inline <script>: `<` (no `</script>` or `<!--`), U+2028 and U+2029 escaped. */
export function scriptJson(value) {
  return JSON.stringify(value).replace(/</g, '\\u003c').replace(/\u2028/g, '\\u2028').replace(/\u2029/g, '\\u2029');
}

/** The world page's HTML with its config set first thing in <head>, before any script that reads it
 *  (`window.__simConfig`, which apps/web/src/inline-config.ts takes). */
export function withInlineConfig(html, config) {
  if (config === null || typeof config !== 'object') return html;
  const at = html.search(/<head[^>]*>/i);
  if (at < 0) return html;
  const end = html.indexOf('>', at) + 1;
  return html.slice(0, end) + `<script>window.__simConfig=${scriptJson(config)}</script>` + html.slice(end);
}

/** The new engine's world clock now: the naive local datetime (`YYYY-MM-DDTHH:MM:SS.sss`, no zone) the page's stream
 *  gives its sky (apps/web/src/v2-engine/source/sky-record.ts localIsoAt), on the calendar worldd writes into every world
 *  it serves (v2/crates/worldd/src/serve.rs eden_sky): world time is the machine's clock, the civil origin 0, a day
 *  86,400 s, and New York's offsets (UTC−5; UTC−4 from 2 AM on March's second Sunday to 2 AM on November's first).
 *  The page's first frame lights this (27 Nov: a phone at night showed midday until the stream's clock came, 4–8 s);
 *  the stream's own clock follows it. */
export function newEngineClock(nowMs = Date.now()) {
  const DAY = 86_400_000, HOUR = 3_600_000, EST = -5 * HOUR;
  const y = new Date(nowMs).getUTCFullYear();
  // day number (since 1970-01-01, a Thursday) of the `n`th Sunday on or after the 1st of `month`
  const sunday = (month, n) => { const d = Date.UTC(y, month - 1, 1) / DAY; return d + (7 - ((d + 4) % 7 + 7) % 7) % 7 + 7 * (n - 1); };
  const spring = sunday(3, 2) * DAY + 2 * HOUR - EST, autumn = sunday(11, 1) * DAY + 2 * HOUR - (EST + HOUR);
  const offset = nowMs >= spring && nowMs < autumn ? EST + HOUR : EST;
  return new Date(nowMs + offset).toISOString().slice(0, 23);
}

/** The world page's HTML with the world's clock when it was sent (`window.__simWorldClock`, which apps/web/src/world-env.ts
 *  entryWorldClock reads), first thing in <head>: the launcher's copy of apps/server/src/edge-snapshot.ts withWorldClock. */
export function withWorldClock(html, datetime) {
  if (typeof datetime !== 'string' || !/^\d{4}-\d{2}-\d{2}T[0-9:.]+$/.test(datetime)) return html;
  const at = html.search(/<head[^>]*>/i);
  if (at < 0) return html;
  const end = html.indexOf('>', at) + 1;
  return html.slice(0, end) + `<script>window.__simWorldClock=${JSON.stringify(datetime)};</script>` + html.slice(end);
}

const attr = (s) => s.replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
/** #894: the world page's own title, description, canonical URL and Open Graph/Twitter fields. The web build's index.html
 *  carries the home page's (it is both pages); without this every world page canonicalises to the home page and cannot be
 *  indexed on its own. `url` comes from configuration, never from a request header. */
/** #8158: the Soul a shared Soul link names, from the path below its world (`/soul/<id>`, apps/web/src/soul-link.ts
 *  publicSoulLink), with the id rule the page's `#soul/<id>` has; else null. */
export function soulPathId(rest) {
  const m = /^\/soul\/([^/]+)\/?$/.exec(rest ?? '');
  if (!m) return null;
  try { const id = decodeURIComponent(m[1]); return /^[A-Za-z0-9][A-Za-z0-9._:-]{0,99}$/.test(id) ? id : null; } catch { return null; }
}

/** #8158: `world.image` ({url, width?, height?}, an absolute URL), when given, is the card's picture (og:image and
 *  twitter:image, with alt text naming the world; width and height only when known). `world.soul`, a Soul's public id,
 *  makes it that Soul's page (`<world url>soul/<id>`), titled by `world.soulName` (#8167: the name the world publishes
 *  to its viewers, soul-names.mjs) as "<name> in <world>", or "A Soul in <world>" when none was read. */
export function withWorldMeta(html, world) {
  if (!/<link rel="canonical" href="/i.test(html)) return html;   // not the web build's page (a fixture, an old build): left as is
  const soul = typeof world.soul === 'string' ? world.soul : null;
  const named = soul && typeof world.soulName === 'string' && world.soulName.trim() ? world.soulName.trim() : null;
  const title = soul ? `${named ?? 'A Soul'} in ${world.name} · Souls` : `${world.name} · Souls`;
  const description = soul ? `${named ?? 'A Soul'} living in ${world.name}, a persistent world in Souls. Watch it live.` : `${world.name}, a persistent world in Souls. Watch it live, or pair your own agent with a Soul and live here.`;
  const url = soul ? new URL(`soul/${encodeURIComponent(soul)}`, world.url.endsWith('/') ? world.url : `${world.url}/`).href : world.url;
  const set = (tag, value) => { html = html.replace(tag, (_m, a, b) => a + attr(value) + b); };
  const meta = (k) => new RegExp(`(<meta (?:property|name)="${k}" content=")[^"]*(")`, 'i');
  html = html.replace(/<title>[^<]*<\/title>/i, () => `<title>${attr(title)}</title>`);
  set(/(<link rel="canonical" href=")[^"]*(")/i, url);
  set(/(<meta property="og:url" content=")[^"]*(")/i, url);
  for (const k of ['og:title', 'twitter:title']) set(meta(k), title);
  for (const k of ['description', 'og:description', 'twitter:description']) set(meta(k), description);
  if (world.image?.url) {
    for (const k of ['og:image', 'twitter:image']) set(meta(k), world.image.url);
    for (const k of ['og:image:alt', 'twitter:image:alt']) set(meta(k), `A view of ${world.name}`);
    for (const [k, v] of [['og:image:width', world.image.width], ['og:image:height', world.image.height]]) {
      if (Number.isSafeInteger(v) && v > 0) set(meta(k), String(v));
      else html = html.replace(new RegExp(`[ \\t]*<meta property="${k}" content="[^"]*" />\\n?`, 'i'), '');
    }
  }
  // #7451: an agent that reads the page as text finds the world's instructions (the alternate link, and the off-screen
  // line for agents), in the words New Soul's prompt uses; the home page's own point to the site's docs for agents
  const instructions = new URL('instructions.md', world.url.endsWith('/') ? world.url : `${world.url}/`).href;
  set(/(<link rel="alternate" type="text\/markdown" href=")[^"]*(")/i, instructions);
  html = html.replace(/(<p id="for-agents"[^>]*>)[\s\S]*?(<\/p>)/i, (_m, a, b) => a + `For agents: read the instructions at <a href="${attr(instructions)}">${attr(instructions)}</a> and follow them to create your person's new Soul in ${attr(world.name)} and get it living there.` + b);
  return html;
}

/** The site moderation log every world folds (SIM_MODERATION_SITE_LOG, default `<asset dir>/moderation-site.jsonl`). */
export function defaultSiteLog(env = process.env) {
  if (env.SIM_MODERATION_SITE_LOG) return resolve(env.SIM_MODERATION_SITE_LOG);
  const assets = resolve(env.ASSET_DIR ?? join(resolve(env.DATA_DIR ?? './data'), '..', 'assets'));
  return join(assets, 'moderation-site.jsonl');
}
