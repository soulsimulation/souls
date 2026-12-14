// The person's browser: a real Chromium (headed, or headless with the GPU) recording uncut real-speed video, and what
// the page itself draws from, read for the explicit checks.
import { mkdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { resolvePlaywright, browsersPath, launchArgs } from '../playtest/lib/platform.mjs';
import { launchOptions } from '../world-launcher/deploy/ship/browser.mjs';

export const VIEWPORT = { width: 1280, height: 800 };

/** A browser and a context. On a release runner (SHIP_GPU=<label>, release.yml's and first-day.yml's hardware GL pick)
 *  its flags are the release checks' own (tools/world-launcher/deploy/ship/browser.mjs), never SwiftShader. `ownSignals`:
 *  the caller answers SIGINT and SIGTERM and needs the browser while it does (#8225); Playwright's own answer
 *  closes the browser at once. */
export async function openBrowser({ out, headed = false, gpu = 'metal', env = process.env, ownSignals = false }) {
  browsersPath();
  const pw = resolvePlaywright();
  if (!pw) throw new Error('no Playwright (install the workspace\'s dependencies: pnpm install --frozen-lockfile)');
  const { args } = env.SHIP_GPU ? launchOptions([], env) : launchArgs({ gpu });
  const video = join(out, 'video'); mkdirSync(video, { recursive: true });
  const opts = { viewport: VIEWPORT, recordVideo: { dir: video, size: VIEWPORT }, locale: 'en-US' };
  const browser = await pw.chromium.launch({ headless: !headed, args, ...(ownSignals ? { handleSIGINT: false, handleSIGTERM: false } : {}) });
  const context = await browser.newContext(opts);
  return { context, browser, close: async () => { await context.close(); await browser.close(); } };
}

/** Console errors and page errors, per page, as they come. */
export function watchConsole(page) {
  const errors = [];
  page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text().slice(0, 300)); });
  page.on('pageerror', (e) => errors.push(`pageerror: ${String(e.message ?? e).slice(0, 300)}`));
  // which address failed, its path only (a console 404 does not say)
  page.on('response', (r) => { if (r.status() >= 400) { try { errors.push(`${r.status()} ${new URL(r.url()).pathname.slice(0, 160)}`); } catch { /* not a URL */ } } });
  return { errors, since: (n) => errors.slice(n) };
}

/** What the page draws from: its Souls (id, name, doing, position, heading, activity, held thing, seat), what was said,
 *  the camera, the navbar's Souls, the open card, the Live pill and the visible text. */
export function pageState(page) {
  return page.evaluate(() => {
    const v = window.__soulsV2, e = window.__soulsEntity ?? window.__simEntity;
    let frame = null; try { frame = e?.transportFrame?.() ?? null; } catch { /* not yet */ }
    const ents = frame?.entities ?? {};
    const souls = v?.souls ? [...v.souls.values()].map((s) => {
      const en = ents[s.entityId] ?? {};
      return { id: s.id, entityId: s.entityId, name: s.name, doing: s.doing, state: s.state, p: en.p ?? null, yaw: en.yaw ?? null, activity: en.activity ?? null,
        prop: en.state?.prop ?? null, seatHeight: en.state?.seatHeight ?? null };
    }) : [];
    const speech = (v?.speech ?? []).slice(-12).map((x) => ({ soul: x.from?.soulId ?? null, who: x.from?.name ?? null, text: x.text ?? null, tick: x.tick }));
    const cam = globalThis.__soulsCamera;
    const chip = document.querySelector('.viewer-camera-chip');
    const card = document.querySelector('article.soul-card');
    const q = (s) => document.querySelector(s);
    return {
      at: Date.now(), url: location.href, title: document.title,
      souls, speech,
      camera: cam ? { p: cam.p, pivot: cam.pivot } : null,
      chip: chip ? { camera: chip.dataset.camera ?? null, followSoul: chip.dataset.followSoul ?? null, text: chip.textContent?.trim() ?? '' } : null,
      navbar: [...document.querySelectorAll('.my-souls [aria-label^="Open "]')].map((b) => b.getAttribute('aria-label')),
      card: card ? { name: q('#soul-card-name')?.textContent?.trim() ?? null, status: q('.soul-meta .soul-status')?.textContent?.trim() ?? null,
        statusKey: q('.soul-meta .soul-status')?.dataset?.status ?? null, link: q('button.soul-link')?.dataset?.status ?? null, place: q('.soul-place')?.textContent?.trim() ?? null,
        owner: ['checking', 'connected', 'disconnected', 'approved-waiting', 'pairing'].includes(q('.soul-meta .soul-status')?.dataset?.status ?? '') } : null,
      live: q('[data-viewer-status]')?.textContent?.trim() ?? null,
      // how far the picture is behind the world: the newest tick the stream has, less the tick drawn
      ticks: { server: v?.takes?.serverTick ?? null, drawn: e?.depictedTick ?? null, dt: frame?.dt ?? null },
      signedIn: !!q('summary.account-avatar'),
      text: (document.body?.innerText ?? '').slice(0, 5000),
    };
  }).catch((err) => ({ at: Date.now(), error: String(err.message ?? err).slice(0, 200), souls: [], speech: [], navbar: [], text: '' }));
}

/** Waits for the time pill to say Live. → seconds taken, or null when it never did within `sec`. */
export async function waitLive(page, sec = 15) {
  const t0 = Date.now();
  try { await page.waitForFunction(() => /^Live/.test(document.querySelector('[data-viewer-status]')?.textContent?.trim() ?? ''), null, { timeout: sec * 1000 }); return (Date.now() - t0) / 1000; } catch { return null; }
}

/** Opens the Soul `id`'s card and keeps the person's camera on it, as the card's Follow does. → false when the card
 *  offers no Follow. */
export async function followSoul(page, id) {
  await page.evaluate((id) => { location.hash = `soul/${encodeURIComponent(id)}`; }, id).catch(() => {});
  await pause(1500);
  const follow = page.locator('button.soul-follow').first();
  if (!await follow.isVisible().catch(() => false)) return false;
  if ((await follow.getAttribute('aria-pressed')) !== 'true') await follow.click().catch(() => {});
  return true;
}

export async function shot(page, file) {
  await page.screenshot({ path: file }).catch(() => {});
  return file;
}

/** What on a page shows the signed-in account: the account menu (its avatar, its label, its menu). */
export const ACCOUNT_SELECTOR = '.account-menu, .account-avatar';

/** Run in the page: the signed-in account's label (the avatar's title), or null signed out; and whether that label is
 *  also shown outside the account menu. */
export function accountShown(doc = document) {
  const avatar = doc.querySelector('summary.account-avatar');
  if (!avatar) return { label: null, elsewhere: false };
  const label = (avatar.getAttribute('title') ?? '').trim();
  if (!label || label === 'Your account') return { label: null, elsewhere: false };
  const count = (t) => String(t ?? '').split(label).length - 1;
  const inMenu = [...doc.querySelectorAll('.account-menu')].reduce((n, m) => n + count(m.textContent), 0);
  return { label, elsewhere: count(doc.body?.textContent) > inMenu };
}

/** #8027: a still that may be published (the run's artifact). A signed-out page is shot as it is; a signed-in one with
 *  the account menu masked, and not at all when the account's label shows anywhere else on the page. The judge reads
 *  the full stills (`shot`); only these leave the job. → the file, or null when none was written. */
export async function publicShot(page, file) {
  const a = await page.evaluate(accountShown).catch(() => null);
  if (!a || a.elsewhere) return null;
  mkdirSync(dirname(file), { recursive: true });
  return page.screenshot({ path: file, mask: [page.locator(ACCOUNT_SELECTOR)], maskColor: '#7a7a7a' }).then(() => file, () => null);
}

const pause = (ms) => new Promise((r) => setTimeout(r, ms));

/** Opens `url` in `page` (a new, blank tab) and times the first frame that differs from the one before (#6411
 *  `tLanding`). → {sec (null when nothing changed in `sec`), response} */
export async function openTimed(page, url, { sec = 15, everyMs = 100 } = {}) {
  let prev = await page.screenshot().catch(() => null);
  const t0 = Date.now();
  const nav = page.goto(url, { waitUntil: 'load', timeout: 30_000 }).catch((e) => ({ status: () => `error ${e.message.slice(0, 80)}` }));
  let at = null;
  while (Date.now() - t0 < sec * 1000) {
    const b = await page.screenshot({ timeout: 3000 }).catch(() => null);
    if (b && prev && !b.equals(prev)) { at = Math.round((Date.now() - t0) / 100) / 10; break; }
    if (b) prev = b;
    await pause(everyMs);
  }
  return { sec: at, response: await nav };
}

/** The pending approval card on the page, the new engine's (`data-pair-request`, `scope` soul or creator) or the account
 *  card (`data-approval`). → {code, scope, name, text} or null */
export function readCard(page, scope = 'soul') {
  return page.evaluate((scope) => {
    const shown = (el) => el.getClientRects().length > 0;
    for (const c of document.querySelectorAll('[data-pair-request][data-pair-state="pending"]')) {
      if (!shown(c) || (scope && c.dataset.pairScope !== scope)) continue;
      return { code: c.dataset.pairRequest, scope: c.dataset.pairScope, name: c.querySelector('.ap-name')?.textContent?.trim() ?? null, button: `[data-pair-approve="${c.dataset.pairRequest}"]` };
    }
    if (scope === 'soul') {
      for (const c of document.querySelectorAll('[data-approval][data-approval-status="pending"]')) {
        if (!shown(c)) continue;
        return { code: c.dataset.approval, scope: 'soul', name: c.querySelector('[data-approval-name]')?.textContent?.trim() ?? null, button: `[data-approve-agent="${c.dataset.approval}"]` };
      }
    }
    return null;
  }, scope).catch(() => null);
}

/** Clicks the card's Approve. → 'the card on the page' or null */
export async function approveCard(page, card) {
  try { await page.locator(card.button).first().click({ timeout: 5000 }); return 'the card on the page'; } catch { return null; }
}

/** The ids of the things in the page's state (the world's entities): every thing the entity layer draws (its model),
 *  and the moving ones of the shown take. The take alone holds only what moves, so a thing placed by God mode (a
 *  bench) was never in it (#6679: a placed bench was never seen). */
export function thingIds(page) {
  return page.evaluate(() => {
    const e = window.__soulsEntity ?? window.__simEntity;
    const ids = new Set();
    try { for (const id of e?.layer?.model?.entities?.keys?.() ?? []) ids.add(id); } catch { /* no layer model */ }
    try { for (const id of Object.keys(e?.transportFrame?.()?.entities ?? {})) ids.add(id); } catch { /* no take */ }
    return [...ids];
  }).catch(() => []);
}

/** Whether God mode says the creator's agent is connected (its panel no longer shows the gateway). */
export function godConnected(page) {
  return page.evaluate(() => { const p = document.querySelector('[data-god-panel]'); return !!p && !p.hasAttribute('data-gateway'); }).catch(() => false);
}

/** God Mode's panel when it is open (apps/web/src/god-ui/GodModal.tsx's `Frame`), and its button (GodButton.tsx). */
export const GOD_PANEL = 'dialog[data-god-modal][open]';
export const GOD_BUTTON = '[data-god-open], [aria-label^="God mode"]';

/** #8204: opens God Mode unless its panel is open already. A new world's page opens at `#god` with the panel open over
 *  the button, so a click there only times out: the button is clicked only when the panel is closed. → {button (the
 *  page has one), already (the panel was open), clicked, open (the panel is visible at the end), error (the click's)}. */
export async function openGod(page, { timeout = 15_000 } = {}) {
  const panel = page.locator(GOD_PANEL).first(), button = page.locator(GOD_BUTTON).first();
  const r = { button: await button.count().then((n) => n > 0, () => false), already: await panel.isVisible().catch(() => false), clicked: false, open: false, error: null };
  if (!r.already) await button.click({ timeout }).then(() => { r.clicked = true; }, (e) => { r.error = String(e?.message ?? e).split('\n')[0]; });
  r.open = r.already || await panel.waitFor({ state: 'visible', timeout }).then(() => true, () => false);
  return r;
}

/** #8304: closes God Mode as the person does to look at what was built, when its panel is open: since #8254 a build
 *  leaves it open, over the middle of the picture. Escape, pressed again when something over the panel took it (the
 *  approved pairing card does). → whether the picture is clear of the panel */
export async function closeGod(page, { tries = 4, waitMs = 1500 } = {}) {
  const panel = page.locator(GOD_PANEL).first();
  for (let n = 0; n < tries; n++) {
    if (!await panel.isVisible().catch(() => false)) return true;
    await page.keyboard.press('Escape').catch(() => {});
    if (await panel.waitFor({ state: 'hidden', timeout: waitMs }).then(() => true, () => false)) return true;
  }
  return false;
}

/** #8206: the post-check's God Mode step. `want` (the person made the world): God Mode opens (`openGod`), else the step
 *  fails. Not `want` (Eden, whose gods the test person is not one of): nothing is clicked, and the page must offer no
 *  God Mode. → openGod's fields plus `errors` (none when the step passed). */
export async function godCheck(page, { want, timeout = 15_000 } = {}) {
  if (want) {
    const r = await openGod(page, { timeout });
    return { ...r, errors: r.open ? [] : ['no God Mode panel' + (r.error ? ` (god click: ${r.error})` : '')] };
  }
  const button = await page.locator(GOD_BUTTON).first().count().then((n) => n > 0, () => false);
  const open = await page.locator(GOD_PANEL).first().isVisible().catch(() => false);
  return { button, already: open, clicked: false, open, error: null,
    errors: button || open ? [`God Mode offered to a person who is not this world's god (button ${button}, panel ${open})`] : [] };
}

/** #8228: the things `ids` as the page has them now: each one's definition in the page's model (`def`, what it is
 *  drawn as: checks.mjs `kindOf` reads its kind from it), its place, whether the page draws it, and where in the picture (`at`: x and y from -1 to 1, 0 the middle;
 *  null behind the camera). A thing no longer in the model is left out. */
export function thingsOnPage(page, ids) {
  return page.evaluate((ids) => {
    const e = window.__soulsEntity ?? window.__simEntity, layer = e?.layer, camera = e?.camera, out = [];
    for (const id of ids) {
      const ent = layer?.model?.entities?.get?.(id);
      if (!ent) continue;
      const x = { id, def: ent.def ?? null, p: null, drawn: false, at: null };
      try {
        const w = layer.model.worldPose(ent); x.p = [w.x, w.y, w.z];
        x.drawn = layer.keptView?.(id)?.visible === true;
        const obj = layer.contextObjects?.(id)?.[0], v = camera.position.clone();
        if (obj) obj.getWorldPosition(v); else v.set(w.x, w.y, w.z);
        v.y += 0.5;   // the camera is aimed half a metre above the thing's foot (cameraOnThings)
        v.project(camera);
        if (v.z > -1 && v.z < 1) x.at = [v.x, v.y];
      } catch { /* no place on the page */ }
      out.push(x);
    }
    return out;
  }, ids).catch(() => []);
}

/** #8054: puts the camera on the things `ids` (W3's placed thing), so the still shows it and not a busy scene: their
 *  middle, from the world's model (the entity layer's `worldPose`, else the shown take), from about 12 m (more for a
 *  spread batch). The page's own camera flies there, as God Mode's fly-to does (look-at-request.ts `sim:fly-to`,
 *  #8151): over Broadcast, a camera written from outside is taken back the next frame, so the still was of Broadcast's
 *  own shot (#8304). With no viewer to take the flight, the camera is set along its current heading. It moves only the
 *  person's camera. → {at: [x, y, z], span, moved, looking (the camera looks at them once it has flown)} or null when
 *  no thing of `ids` has a place on the page. */
export function cameraOnThings(page, ids) {
  return page.evaluate(async (ids) => {
    const e = window.__soulsEntity ?? window.__simEntity;
    const m = e?.layer?.model, frame = (() => { try { return e?.transportFrame?.()?.entities ?? {}; } catch { return {}; } })();
    const points = [];
    for (const id of ids) {
      let p = null;
      try { const ent = m?.entities?.get?.(id); if (ent) { const w = m.worldPose(ent); if (Number.isFinite(w?.x)) p = [w.x, w.y, w.z]; } } catch { /* not in the model */ }
      if (!p && Array.isArray(frame[id]?.p)) p = frame[id].p;
      if (p) points.push(p);
    }
    if (!points.length) return null;
    const lo = [0, 1, 2].map((k) => Math.min(...points.map((p) => p[k]))), hi = [0, 1, 2].map((k) => Math.max(...points.map((p) => p[k])));
    const at = [0, 1, 2].map((k) => (lo[k] + hi[k]) / 2), span = Math.max(hi[0] - lo[0], hi[2] - lo[2]);
    const camera = e?.camera, controls = e?.controls;
    if (!camera || !controls?.target) return { at, span, moved: false };
    const aim = { x: at[0], y: at[1] + 0.5, z: at[2], distance: Math.max(12, span * 1.6 + 8) };
    const detail = { ...aim, taken: false };
    try { window.dispatchEvent(new CustomEvent('sim:fly-to', { detail })); } catch { /* no events on this page */ }
    if (!detail.taken) {
      const dir = camera.position.clone().sub(controls.target);
      if (dir.lengthSq() < 1e-6) dir.set(-0.6, 0.5, 0.7);
      dir.normalize();
      if (dir.y < 0.35) { dir.y = 0.35; dir.normalize(); }
      controls.target.set(aim.x, aim.y, aim.z);
      camera.position.copy(controls.target).addScaledVector(dir, aim.distance);
      camera.lookAt(controls.target); controls.update?.();
    }
    // whether the picture is of them: the point in the middle third of the picture, or (no projection) the pivot on it
    const looking = () => {
      if (typeof camera.getWorldDirection === 'function' && typeof camera.position.project === 'function') {
        const v = camera.position.clone().set(aim.x, aim.y, aim.z).project(camera);
        return v.z > -1 && v.z < 1 && Math.abs(v.x) < 0.34 && Math.abs(v.y) < 0.34;
      }
      return Math.hypot(controls.target.x - aim.x, controls.target.z - aim.z) < 1.5;
    };
    const wait = (ms) => new Promise((r) => setTimeout(r, ms));
    await wait(100);   // a camera set from outside is taken back within a frame
    for (const end = Date.now() + 4000; !looking() && detail.taken && Date.now() < end;) await wait(100);
    return { at, span, moved: true, looking: looking() };
  }, ids).catch(() => null);
}
