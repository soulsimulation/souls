#!/usr/bin/env node
// 27 Nov (first day): the home page's picture of a world its owner gave none. Before, such a card showed its template's
// default (the empty plain's is bare grass, whatever was built on it since) or, for a template with no default (a world
// made on the new engine from mars-camp), a blank grey card. Now the launcher draws each such world itself, in the
// background, as a visitor's page shows it: the world's own page in shot mode at noon (`?shot=1&hour=12:00`), from
// above and to the south-west of its places (or of the origin, where a new world starts, when the launcher knows none),
// 1280 × 720, a JPEG of about 50–150 KB.
//
// - kept: `<data>/covers/<slug>/cover.json` ({schema: 'world-cover/1', sha, at, eye, look}) beside `<sha>.jpg`; one
//   picture per world, the older one removed when a new one is kept.
// - served: `/__sim/thumbs/<slug>/<sha>.jpg`, public and immutable, like the owner's picture (thumbnail.mjs).
// - made: `node tools/world-launcher/world-covers.mjs --page <world page URL> --out <data>/covers/<slug> --eye x,y,z
//   --at x,y,z [--retakes <eye>/<at>|...]`, its own process and headless browser at the lowest CPU priority, by coverKeeper below: one run at a
//   time, never in a world's process or on its clock, a world's picture redrawn after `maxAgeMs` (a day) so it follows
//   what is built there. The owner's own picture always wins (launcher thumbView).
import { createHash } from 'node:crypto';
import { spawn } from 'node:child_process';
import { closeSync, existsSync, mkdirSync, openSync, readdirSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { setPriority } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { isMain } from '../lib/is-main.mjs';
import { drawingBrowser } from './drawing-browser.mjs';

const SHA = /^[0-9a-f]{64}$/;
const SLUG = /^[a-z][a-z0-9-]{0,31}$/;
const round = (v) => Math.round(v * 10) / 10;

/** Where the camera stands for a world's picture: above and south-west of the middle of its places (`targets`: their
 *  `point` and `radius`), far enough back to hold them all; with none known, the 55 m round the origin a new world
 *  starts in. */
export function coverFraming(targets = []) {
  const known = (targets ?? []).filter((t) => Array.isArray(t?.point) && t.point.length === 3 && t.point.every(Number.isFinite));
  if (!known.length) return { eye: [-60.5, 41.3, 60.5], at: [0, 0, 0] };
  const lo = [0, 2].map((i) => Math.min(...known.map((t) => t.point[i] - (Number(t.radius) || 0))));
  const hi = [0, 2].map((i) => Math.max(...known.map((t) => t.point[i] + (Number(t.radius) || 0))));
  const at = [(lo[0] + hi[0]) / 2, 0, (lo[1] + hi[1]) / 2], span = Math.min(400, Math.max(40, (hi[0] - lo[0]) / 2, (hi[1] - lo[1]) / 2));
  return { eye: [round(at[0] - 1.1 * span), round(0.75 * span), round(at[2] + 1.1 * span)], at: at.map(round) };
}

/** #7931: a template's default picture shows the template as it was made (the empty plain's: bare grass). A world with
 *  places of its own has been built on, so its card shows no picture rather than that one until the launcher has drawn
 *  it. `t`: thumbnail.mjs's {thumbnail, thumbnailSource}; `places`: how many the world publishes. */
export const pastTemplate = (t, places) => (t?.thumbnailSource === 'template' && places > 0 ? { thumbnail: null, thumbnailSource: null } : t);

/** `dir`: `<data>/covers`. → {current(slug), file(slug, sha), due(slug, maxAgeMs, now)}. The index is read again when it
 *  changes (looked at once a second), so a drawing run takes effect without a restart. */
export function worldCovers({ dir }) {
  const cache = new Map();
  const current = (slug, fresh = false) => {
    if (!SLUG.test(slug)) return null;
    const now = Date.now(), c = cache.get(slug);
    if (c && !fresh && now - c.at < 1000) return c.v;
    let v = null;
    try { const j = JSON.parse(readFileSync(join(dir, slug, 'cover.json'), 'utf8')); if (j?.schema === 'world-cover/1' && SHA.test(j.sha ?? '') && existsSync(join(dir, slug, `${j.sha}.jpg`))) v = j; } catch { /* none */ }
    cache.set(slug, { at: now, v });
    return v;
  };
  return {
    /** The kept picture ({sha, at, eye, look}), else null; `fresh`: read now, not within the second. */
    current,
    /** The file of `sha` when it is the world's kept picture, else null (an older one is never served). */
    file: (slug, sha) => (current(slug)?.sha === sha ? join(dir, slug, `${sha}.jpg`) : null),
    /** Whether the world wants drawing: no picture, one older than `maxAgeMs`, or one taken from elsewhere (`eye`/`look`). */
    due: (slug, { maxAgeMs, eye, look, now = Date.now() }) => { const c = current(slug); return !c || now - (c.at ?? 0) > maxAgeMs || String(c.eye) !== String(eye) || String(c.look) !== String(look); },
  };
}

/** The pictures of the worlds with none from their owner, drawn ahead of visitors: looked at `firstMs` after the launcher
 *  starts and every `everyMs` after; one world drawn per run (`run`: this file's CLI, its own process), one run at a time,
 *  none while `canStart()` says no (the host's memory) or `busy()` (another drawing on the host). A world whose run
 *  failed is not tried again for `retryMs`. `worlds()`: [{slug, targets}]; `page(slug)`: its page URL.
 *  → {check(), status(), close()}; `status()` is the gauge (healthz). */
export function coverKeeper({ covers, dir, worlds, page, run = drawCover, log = () => {}, canStart = () => true, busy = () => false, firstMs = 90_000, everyMs = 10 * 60_000, maxAgeMs = 24 * 3600_000, deadlineMs = 5 * 60_000, retryMs = 6 * 3600_000, now = Date.now }) {
  let running = null, closed = false, last = null;
  const failed = new Map();   // slug → when its last run failed
  const check = () => {
    if (closed || running) return running?.done ?? null;
    let list = [];
    try { list = worlds() ?? []; } catch (e) { log(`covers: the worlds could not be listed: ${e.message}`); }
    for (const { slug, targets } of list) {
      const { eye, at } = coverFraming(targets);
      if (!covers.due(slug, { maxAgeMs, eye, look: at, now: now() }) || now() - (failed.get(slug) ?? -Infinity) < retryMs) continue;
      if (!canStart() || busy()) return null;
      const started = now(), stop = new AbortController();
      running = { slug, started, stop: () => stop.abort() };
      running.done = Promise.resolve().then(() => run({ slug, page: page(slug), out: join(dir, slug), eye, at, retakes: coverRetakes(targets), deadlineMs, signal: stop.signal })).catch((e) => ({ code: null, error: e.message })).then((r) => {
        const kept = r?.code === 0 && covers.current(slug, true)?.at >= started;
        if (kept) failed.delete(slug); else failed.set(slug, now());
        last = { slug, at: new Date(started).toISOString(), ms: now() - started, kept, code: r?.code ?? null, ...(r?.error ? { error: r.error } : {}) };
        log(`covers: ${slug}: ${kept ? 'drawn' : `not drawn (exit ${r?.code ?? r?.error}; log ${join(dir, slug, 'draw.log')})`} in ${Math.round(last.ms / 1000)} s`);
        running = null;
        if (!closed) setImmediate(check);   // the next world, if any
      });
      return running.done;
    }
    return null;
  };
  const first = setTimeout(check, firstMs), timer = setInterval(check, everyMs);
  first.unref?.(); timer.unref?.();
  return {
    check,
    status: () => ({ running: running ? { slug: running.slug, forS: Math.round((now() - running.started) / 1000) } : null, last }),
    close() { closed = true; clearTimeout(first); clearInterval(timer); running?.stop?.(); },
  };
}

/** One drawing: this file's CLI in its own process at the lowest CPU priority, its output in `<out>/draw.log`; SIGTERM at
 *  the deadline or on `signal`, SIGKILL 10 s later. */
export function drawCover({ page, out, eye, at, retakes = [], deadlineMs, signal }) {
  mkdirSync(out, { recursive: true });
  const fd = openSync(join(out, 'draw.log'), 'w');
  const child = spawn(process.execPath, [fileURLToPath(import.meta.url), '--page', page, '--out', out, '--eye', eye.join(','), '--at', at.join(','), ...(retakes.length ? ['--retakes', retakes.map((v) => `${v.eye.join(',')}/${v.at.join(',')}`).join('|')] : []), '--nice', '19'], { stdio: ['ignore', fd, fd] });
  closeSync(fd);
  try { if (child.pid) setPriority(child.pid, 19); } catch { /* a host may not allow it: the CLI asks again */ }
  return new Promise((done) => {
    let kill = null;
    const end = () => { if (kill) return; child.kill('SIGTERM'); kill = setTimeout(() => child.kill('SIGKILL'), 10_000); kill.unref?.(); };
    const deadline = setTimeout(end, deadlineMs);
    deadline.unref?.();
    signal?.addEventListener('abort', end, { once: true });
    const settle = (r) => { clearTimeout(deadline); clearTimeout(kill); signal?.removeEventListener('abort', end); done(r); };
    child.once('error', (e) => settle({ code: null, error: e.message }));
    child.once('exit', (code, sig) => settle({ code, signal: sig }));
  });
}

/** #7931: the share of a picture that shows something: of its luminance steps between neighbouring pixels, on the picture
 *  drawn down to `w` × `h` (`px`: RGBA), the ones over 24 of 255. Bare ground, sky or fog is near 0 (the empty plain's
 *  template picture: 0.000); a town, a building or a crowd is well over 0.1 (soul.game's covers: 0.17 to 0.38). */
export function detailOf(px, w, h) {
  const lum = (x, y) => { const k = 4 * (y * w + x); return 0.299 * px[k] + 0.587 * px[k + 1] + 0.114 * px[k + 2]; };
  let busy = 0, all = 0;
  for (let y = 0; y < h - 1; y++) for (let x = 0; x < w - 1; x++) { all++; if (Math.abs(lum(x + 1, y) - lum(x, y)) + Math.abs(lum(x, y + 1) - lum(x, y)) > 24) busy++; }
  return all ? busy / all : 0;
}
/** Below this share a picture is mostly sky or empty ground: it is taken again from a named place, or not kept. */
export const EMPTY_DETAIL = 0.05;

/** The picture's detail (`detailOf`), measured in the tab that took it; null when the tab cannot say. */
async function pictureDetail(tab, bytes) {
  const W = 160, H = 90;
  const px = typeof tab.evaluate !== 'function' ? null : await tab.evaluate(async ([src, w, h]) => {
    const i = new Image(); i.src = src; await i.decode();
    const c = document.createElement('canvas'); c.width = w; c.height = h;
    const g = c.getContext('2d'); g.drawImage(i, 0, 0, w, h);
    return Array.from(g.getImageData(0, 0, w, h).data);
  }, [`data:image/jpeg;base64,${Buffer.from(bytes).toString('base64')}`, W, H]).catch(() => null);
  return Array.isArray(px) && px.length === W * H * 4 ? detailOf(px, W, H) : null;
}

/** Opens the world's page in shot mode at noon with the camera at `eye` looking at `at`, waits until it says it is drawn
 *  (`__shotReady`) and a moment more for late models, and keeps the 1280 × 720 view as `<out>/<sha>.jpg`. #7931: a view
 *  that shows mostly sky or empty ground (`EMPTY_DETAIL`) is taken again from each of `retakes` ([{eye, at}], a named
 *  place framed alone) in turn; when every view is empty nothing is kept and it throws. `cover.json` keeps the view
 *  asked for (`eye`, `look`: what `due` compares) and the one taken (`took`). */
export async function makeCover({ page, out, eye, at, retakes = [], chromium, args = [], settleMs = 3000, log = () => {} }) {
  const browser = await chromium.launch({ headless: true, args });
  let bytes = null, took = null;
  try {
    const tab = await browser.newPage({ viewport: { width: 1280, height: 720 }, deviceScaleFactor: 1 });
    for (const view of [{ eye, at }, ...retakes]) {
      const url = new URL(page);
      for (const [k, v] of Object.entries({ shot: '1', hour: '12:00', eye: view.eye.join(','), at: view.at.join(',') })) url.searchParams.set(k, v);
      await tab.goto(url.href, { waitUntil: 'load', timeout: 300_000 });
      await tab.waitForFunction(() => !!window.__shotReady, null, { timeout: 600_000, polling: 1000 });
      await tab.waitForTimeout(settleMs);
      // a CPU-drawn (swiftshader) frame of a large world can take longer than Playwright's 30 s default (Verdelis Eden did)
      const shot = await tab.screenshot({ type: 'jpeg', quality: 80, timeout: 180_000 });
      const detail = await pictureDetail(tab, shot);
      log(`${url.href}: ${shot.length} B, detail ${detail === null ? 'not measured' : detail.toFixed(3)}`);
      if (detail === null || detail >= EMPTY_DETAIL) { bytes = shot; took = view; break; }
    }
  } finally { await browser.close(); }
  if (!bytes) throw new Error(`every view of ${page} is mostly sky or empty ground (detail under ${EMPTY_DETAIL}): nothing kept`);
  const sha = createHash('sha256').update(bytes).digest('hex');
  mkdirSync(out, { recursive: true });
  writeFileSync(join(out, `${sha}.jpg`), bytes);
  writeFileSync(join(out, 'cover.json.tmp'), JSON.stringify({ schema: 'world-cover/1', sha, at: Date.now(), eye, look: at, ...(took.eye !== eye ? { took } : {}) }));
  renameSync(join(out, 'cover.json.tmp'), join(out, 'cover.json'));
  for (const f of readdirSync(out)) if (f.endsWith('.jpg') && f !== `${sha}.jpg`) rmSync(join(out, f), { force: true });
  return { sha, bytes: bytes.length, ...(took.eye !== eye ? { took } : {}) };
}

/** #7931: the views a cover is taken again from when the whole world's view is empty: each named place framed alone,
 *  the smallest first (the most particular place), at most `most`. */
export function coverRetakes(targets = [], most = 3) {
  return (targets ?? []).filter((t) => Array.isArray(t?.point) && t.point.length === 3 && t.point.every(Number.isFinite))
    .sort((a, b) => (Number(a.radius) || 0) - (Number(b.radius) || 0)).slice(0, most).map((t) => coverFraming([t]));
}

if (isMain(import.meta.url)) {
  const argv = process.argv.slice(2), opt = (k) => { const i = argv.indexOf(`--${k}`); return i >= 0 ? argv[i + 1] : undefined; };
  const vec = (s) => { const v = String(s ?? '').split(',').map(Number); return v.length === 3 && v.every(Number.isFinite) ? v : null; };
  const page = opt('page'), out = opt('out'), eye = vec(opt('eye')), at = vec(opt('at')), nice = Number(opt('nice'));
  if (!page || !out || !eye || !at) { console.error('usage: world-covers.mjs --page <world page URL> --out <data>/covers/<slug> --eye x,y,z --at x,y,z [--retakes <eye>/<at>|...] [--nice <0-19>]'); process.exit(2); }
  if (Number.isInteger(nice) && nice >= 0 && nice <= 19) try { setPriority(nice); } catch { /* not allowed here */ }
  // #7931: the launcher's own Playwright and the Chromium the release installs (drawing-browser.mjs)
  const { chromium, args } = await drawingBrowser();
  if (!chromium) { console.error('world-covers: Playwright not found (pnpm install --frozen-lockfile --filter @souls/launcher...)'); process.exit(1); }
  // --retakes <eye>/<at>|<eye>/<at>...: the views tried in turn when one is mostly sky or empty ground
  const retakes = String(opt('retakes') ?? '').split('|').filter(Boolean).map((v) => v.split('/')).map(([e, a]) => ({ eye: vec(e), at: vec(a) })).filter((v) => v.eye && v.at);
  const r = await makeCover({ page: page.endsWith('/') ? page : `${page}/`, out: resolve(out), eye, at, retakes, chromium, args, log: (s) => console.error(s) });
  console.log(JSON.stringify(r));
}
