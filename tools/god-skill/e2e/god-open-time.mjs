#!/usr/bin/env node
// #7516: how long a click on God takes to a usable God Mode, read in the page as #6303 read it: from the click's own
// `pointerdown` (performance.now) to the first God Mode frame drawn (`shown`) and to the line or the command box laid
// out (`usable`), and every request the page made in between, with its start and end against the click.
//
//   node tools/god-skill/e2e/god-open-time.mjs <world page url> [--storage <playwright storage state>] [--dev-name <name>]
//        [--repeats n] [--out <file.json>] [--most-ms 2000] [--shown-ms 100] [--slow <ms>] [--settle <ms>]
//
// Signed in as the world's owner: locally, the page's dev sign-in and the directory's test person (`--dev-name ada`
// and `?as=Ada` on old-page.mjs's world); on soul.game,
// a storage state saved from a signed-in owner (`--storage`). `--slow <ms>` (local only) holds each sign-in and world
// request (`/v1/…`, the gateway's `creator-token`) that long, as a far network would. `--settle <ms>` waits that long
// after God is drawn before the click (default 0: the click comes as soon as God is there). It only reads: it opens the page, clicks God, waits,
// and closes. A cold take is a fresh context (no HTTP cache); each warm take reloads that page. Exit 0 when every warm
// take is usable within --most-ms and every take shows something within --shown-ms; 1 otherwise.
import { writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { isMain } from '../../lib/is-main.mjs';
import { browsersPath, launchArgs } from '../../playtest/lib/platform.mjs';

const root = resolve(dirname(fileURLToPath(import.meta.url)), '../../..');

/** In the page, before it loads: the click's pointerdown on God, then each frame until God Mode is usable. */
export function watchGodOpen() {
  const w = /** @type {any} */ (window);
  w.__godOpen = null;
  // the page's own long tasks (main thread busy 50 ms or more): what can hold a frame back whatever God asks
  w.__longTasks = [];
  try { new PerformanceObserver((l) => { for (const e of l.getEntries()) w.__longTasks.push([e.startTime, e.duration]); }).observe({ type: 'longtask', buffered: true }); } catch { /* not measured here */ }
  const laid = (sel) => { const e = document.querySelector(sel); if (!e) return false; const r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0; };
  addEventListener('pointerdown', (e) => {
    if (!(e.target instanceof Element) || !e.target.closest('[data-god-open]')) return;
    const t = { down: e.timeStamp, shown: null, usable: null, what: null };
    w.__godOpen = t;
    const frame = () => {
      const now = performance.now();
      if (t.shown === null && laid('dialog[data-god-modal][open]')) t.shown = now - t.down;
      const line = laid('dialog[data-god-modal][open] [data-connect-line]'), box = laid('dialog[data-god-modal][open] [data-god-console] textarea');
      if (line || box) { t.usable = now - t.down; t.what = box ? 'command box' : 'line'; return; }
      if (now - t.down < 30_000) requestAnimationFrame(frame);
    };
    requestAnimationFrame(frame);
  }, { capture: true });
}

/** Takes on `url` in a browser context `ctx` already signed in as the world's owner (the release look's first day, #7741,
 *  or the command below): a new page, cold first, then each warm take a reload. → [{kind, shownMs, usableMs, usable,
 *  buttonMs, requests, sockets, longTasks}]. A God button not drawn in `waitMs` throws `god-open.no-button`; a throw carries the takes made before it (`.takes`). */
export async function godOpenTakes(ctx, url, { repeats = 2, settle = 0, waitMs = 120_000 } = {}) {
  const takes = [];
  await ctx.addInitScript(watchGodOpen);
  const tab = await ctx.newPage();
  const sockets = [];
  tab.on('websocket', (ws) => sockets.push({ url: ws.url(), at: Date.now() }));
  try {
    for (let k = 0; k < repeats; k++) {
      const kind = k === 0 ? 'cold' : 'warm';
      if (k === 0) await tab.goto(url, { waitUntil: 'domcontentloaded', timeout: waitMs }); else await tab.reload({ waitUntil: 'domcontentloaded', timeout: waitMs });
      const god = tab.locator('[data-god-open="owner"]');
      if (!await god.waitFor({ state: 'visible', timeout: waitMs }).then(() => true, () => false)) throw new Error(`god-open.no-button: no God button in ${Math.round(waitMs / 1000)} s`);
      const button = await tab.evaluate(() => performance.now());
      // God Mode may open by itself (a new owner's first visit): close it, so the click is the one opening it
      if (await tab.locator('dialog[data-god-modal][open]').count()) { await tab.keyboard.press('Escape'); await tab.waitForTimeout(300); }
      if (settle > 0) await tab.waitForTimeout(settle);
      const before = sockets.length, wall = Date.now();
      await god.click();
      await tab.waitForFunction(() => /** @type {any} */ (window).__godOpen?.usable != null, null, { timeout: 30_000 }).catch(() => {});
      const t = await tab.evaluate(() => /** @type {any} */ (window).__godOpen);
      // what the page fetched from the click to the usable panel (and anything still open then), against the click
      const asked = await tab.evaluate((t) => performance.getEntriesByType('resource')
        .filter((r) => r.responseEnd >= t.down && r.startTime <= t.down + (t.usable ?? 30_000))
        .map((r) => ({ path: new URL(r.name).pathname, kind: r.initiatorType, startMs: Math.round(r.startTime - t.down), endMs: Math.round(r.responseEnd - t.down) })), t);
      const busy = await tab.evaluate((t) => /** @type {any} */ (window).__longTasks.filter(([s, d]) => s + d >= t.down && s <= t.down + (t.usable ?? 30_000)).map(([s, d]) => ({ startMs: Math.round(s - t.down), ms: Math.round(d) })), t);
      takes.push({ kind, longTasks: busy, buttonMs: Math.round(button), shownMs: t?.shown == null ? null : Math.round(t.shown), usableMs: t?.usable == null ? null : Math.round(t.usable), usable: t?.what ?? null,
        requests: asked, sockets: sockets.slice(before).map((s) => ({ path: new URL(s.url).pathname, openedMs: s.at - wall })) });
      await tab.keyboard.press('Escape');
      await tab.waitForTimeout(500);
    }
  } catch (e) { e.takes = takes; throw e; } finally { await tab.close().catch(() => {}); }
  return takes;
}

/** #7516's bar: every take shows something within `shownMost` ms of the click, and every warm take is usable within `most`. */
export const godOpenOk = (takes, { most = 2000, shownMost = 100 } = {}) => takes.length > 0
  && takes.every((t) => t.shownMs !== null && t.shownMs <= shownMost) && takes.filter((t) => t.kind === 'warm').every((t) => t.usableMs !== null && t.usableMs <= most);

if (isMain(import.meta.url)) {
  const argv = process.argv.slice(2), url = argv.find((a, i) => !a.startsWith('--') && !argv[i - 1]?.startsWith('--'));
  const opt = (k, d) => { const i = argv.indexOf(`--${k}`); return i >= 0 ? argv[i + 1] : d; };
  if (!url) { console.error('usage: god-open-time.mjs <world page url> [--storage <state.json>] [--repeats n] [--out <file>]'); process.exit(2); }
  const repeats = Number(opt('repeats', 2)), most = Number(opt('most-ms', 2000)), shownMost = Number(opt('shown-ms', 100));
  const { chromium } = createRequire(resolve(root, 'apps/web/package.json'))('@playwright/test');
  browsersPath();
  const browser = await chromium.launch({ args: launchArgs().args });
  let takes;
  try {
    const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 }, serviceWorkers: 'block', ...(opt('storage') ? { storageState: opt('storage') } : {}) });
    const slow = Number(opt('slow', 0));
    if (slow > 0) await ctx.route((u) => /\/v1\/|\/creator-token$/.test(u.pathname), async (r) => { await new Promise((ok) => setTimeout(ok, slow)); await r.continue(); });
    if (opt('dev-name')) await ctx.addInitScript((n) => { try { localStorage.setItem('sim.dev', n); } catch { /* storage off */ } }, opt('dev-name'));
    takes = await godOpenTakes(ctx, url, { repeats, settle: Number(opt('settle', 0)) });
    await ctx.close();
  } finally { await browser.close(); }
  const ok = godOpenOk(takes, { most, shownMost });
  const report = { page: new URL(url).pathname, mostMs: most, shownMostMs: shownMost, ok, takes };
  if (opt('out')) writeFileSync(opt('out'), JSON.stringify(report, null, 1));
  for (const t of takes) {
    console.log(`${t.kind}: God drawn ${t.buttonMs} ms after navigation; click to shown ${t.shownMs} ms, to usable (${t.usable}) ${t.usableMs} ms`);
    for (const r of t.requests) console.log(`  ${String(r.startMs).padStart(6)} → ${String(r.endMs).padStart(6)} ms  ${r.kind.padEnd(6)} ${r.path}`);
    for (const s of t.sockets) console.log(`  socket opened ${s.openedMs} ms  ${s.path}`);
    for (const b of t.longTasks) console.log(`  main thread busy from ${b.startMs} ms for ${b.ms} ms`);
  }
  console.log(ok ? 'ok' : 'over');
  process.exit(ok ? 0 : 1);
}
