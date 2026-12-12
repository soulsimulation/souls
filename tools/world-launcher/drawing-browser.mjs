// The browser the launcher draws its pictures with (the home page's world covers, world-covers.mjs; Explore's place
// shots, place-shots.mjs). Its own Playwright, which tools/world-launcher/package.json names so the release installs it
// on the host, and that version's Chromium, which the release installs into /opt/pw-browsers (deploy/release.sh, #7931:
// without them every picture failed at once with "Playwright not found", and the home page showed a template's bare
// grass). A checkout without the launcher's install falls back to the playtest harness's search (apps/web's).
//   node tools/world-launcher/drawing-browser.mjs   the release's check: exit 0 when a picture can be drawn here, else 1
//                                                   with why, one JSON line either way
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { isMain } from '../lib/is-main.mjs';

/** → {chromium (null when none is found), args}: the launcher's own Playwright first, else the harness's search. */
export async function drawingBrowser() {
  const { resolvePlaywright, launchArgs, browsersPath } = await import(pathToFileURL(resolve(import.meta.dirname, '../playtest/lib/platform.mjs')).href);
  browsersPath();
  const own = await import('playwright').catch(() => null);
  const chromium = own?.chromium ?? resolvePlaywright({ serverRoot: resolve(import.meta.dirname, '../..') })?.chromium ?? null;
  return { chromium, args: launchArgs().args };
}

/** Whether a picture can be drawn here: Playwright is found, its Chromium starts headless, and a page has WebGL.
 *  → {ok: true, version} or {ok: false, why}. */
export async function drawingCheck({ browser = drawingBrowser } = {}) {
  const { chromium, args } = await browser();
  if (!chromium) return { ok: false, why: 'Playwright not found: tools/world-launcher/package.json names it (pnpm install --frozen-lockfile --filter @souls/launcher...)' };
  let b = null;
  try {
    b = await chromium.launch({ headless: true, args });
    const page = await b.newPage();
    const gl = await page.evaluate(() => { const c = document.createElement('canvas'); return !!(c.getContext('webgl2') || c.getContext('webgl')); });
    return gl ? { ok: true, version: b.version() } : { ok: false, why: 'Chromium starts but its pages have no WebGL' };
  } catch (e) {
    return { ok: false, why: `Chromium does not start: ${String(e?.message ?? e).split('\n')[0]} (playwright install --with-deps chromium)` };
  } finally { await b?.close().catch(() => {}); }
}

if (isMain(import.meta.url)) {
  const r = await drawingCheck();
  console.log(JSON.stringify(r));
  process.exit(r.ok ? 0 : 1);
}
