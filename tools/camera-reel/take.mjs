// take.mjs — one camera variant's take for the reel runner (#5342 follow-up): the page opened in its own headless
// Chromium, recorded raw as the frames Chromium itself composites (CDP `Page.startScreencast`, JPEG), each with the
// moment it was captured. Nothing is encoded while the world runs: the proof recorder's video encoder (one VP9 thread,
// 25 frames a second whatever the page draws) fell minutes behind a 40 s take on a busy machine.
//
// The take also keeps the page's camera log (`?camera-log=1`, C03: one row per drawn frame with its world tick),
// drained every 20 s and at the end, and the tick the page shows (`data-viewer-tick`) as it changes. It drives
// nothing but the camera: it puts it on the scene's subject (as Follow does), with `seek` goes back to a past tick on the
// time panel's bar as a viewer does (run.mjs --past, #5365), and holds the take open until it is stopped.
//
// Written to <dir>: <name>.frames/<n>.jpg, <name>.take.json ({url, viewport, gl, startedAt, faults, frames: [{f, at,
// y}]}, `at` epoch ms, `y` the frame's mean luma), <name>.camera-log.json (the drains joined, the last drain's tables, `origin_ms` the epoch ms of the log's
// t = 0), <name>.ticks.json ([{at, tick}]), and for a Broadcast take <name>.rundown.json ({rundown, cost}: the page's
// `__soulsRundown` and `__soulsBroadcastCost`, #6505).
//
// Faults (#5836): the take also keeps the page's errors (`pageerror`) and each lost and restored graphics context
// (`webglcontextlost`/`restored` on every canvas that gets a WebGL context), and measures each captured frame's mean
// luma; take.json's `faults` has them on the scene's clock (`t` s from the scene's start, negative before it):
// {errors: [{t, message}], contexts: [{t, event, canvas, connected}], white: {count, first: [t]}, unlit: {count, first: [t]}}.
import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { REPO_ROOT } from '../lib/paths.mjs';
import { VIEWPORTS } from '../proof/clip-presets.mjs';
import { resolvePlaywright } from '../playtest/lib/platform.mjs';
import { worldArrived } from '../playtest/lib/arrival.mjs';

const GPU = ['--no-sandbox', '--disable-dev-shm-usage', '--ignore-gpu-blocklist', '--enable-gpu', '--enable-gpu-rasterization', ...(process.platform === 'darwin' ? ['--use-angle=metal'] : ['--use-gl=angle', '--use-angle=gl-egl'])];
const SOFTWARE = ['--no-sandbox', '--disable-dev-shm-usage', '--enable-unsafe-swiftshader'];
/** A frame this bright (mean luma, 0–255) or brighter is white; this dark or darker is unlit. */
export const WHITE_LUMA = 235, UNLIT_LUMA = 16;
/** How many scene times a white or unlit count keeps. */
const FIRST = 5;

/** Chromium's GPU args with a chosen GPU (`run.mjs --gpu`): on macOS the ANGLE backend (`metal`, `gl`,
 *  `swiftshader`); on Linux an EGL device's render node (`/dev/dri/renderD129`) or an ANGLE backend (`gl-egl`,
 *  `vulkan`). Without one, the defaults. */
export function gpuArgs(gpu, platform = process.platform) {
  if (!gpu) return GPU;
  const base = GPU.filter((a) => !/^--use-(angle|gl)=/.test(a));
  if (platform === 'darwin') return [...base, `--use-angle=${gpu}`];
  if (gpu.startsWith('/dev/dri/')) return [...base, '--use-gl=angle', '--use-angle=gl-egl', `--render-node-override=${gpu}`];
  return [...base, '--use-gl=angle', `--use-angle=${gpu}`];
}

/** Keeps a page's errors and its graphics contexts' losses and restores in `into` ({errors: [], contexts: []}, `at`
 *  epoch ms), from before its first script. Call before the page is opened. */
export async function watchFaults(page, into) {
  page.on('pageerror', (e) => into.errors.push({ at: Date.now(), message: String(e?.message ?? e).slice(0, 300) }));
  await page.exposeFunction('__reelGlEvent', (r) => { into.contexts.push(r); });
  await page.addInitScript(() => {
    const get = HTMLCanvasElement.prototype.getContext, seen = new WeakSet();
    let n = 0;
    HTMLCanvasElement.prototype.getContext = function (type, ...rest) {
      const ctx = get.call(this, type, ...rest);
      if (ctx && /webgl/.test(type) && !seen.has(this)) {
        seen.add(this);
        const canvas = n++;
        for (const event of ['lost', 'restored']) this.addEventListener(`webglcontext${event}`, () => window.__reelGlEvent?.({ at: performance.timeOrigin + performance.now(), event, canvas, connected: this.isConnected }));
      }
      return ctx;
    };
  });
}

/** Each frame's mean luma (0–255), in file order: ffmpeg's signalstats on the frames made small. */
export function frameLuma(framesDir, count) {
  if (!count) return [];
  const out = join(framesDir, 'luma.txt');
  execFileSync('ffmpeg', ['-v', 'error', '-y', '-f', 'image2', '-start_number', '0', '-i', join(framesDir, '%05d.jpg'), '-frames:v', String(count), '-vf', `scale=160:-2:flags=area,signalstats,metadata=mode=print:key=lavfi.signalstats.YAVG:file=${out}`, '-f', 'null', '-'], { stdio: ['ignore', 'ignore', 'pipe'] });
  return [...readFileSync(out, 'utf8').matchAll(/YAVG=([\d.]+)/g)].map((m) => +Number(m[1]).toFixed(1));
}

/** A take's faults on the scene's clock (`t`, s from `startMs`). */
export function faultsOf({ errors, contexts, frames }, startMs) {
  const t = (at) => +((at - startMs) / 1000).toFixed(2);
  const count = (hit) => { const got = frames.filter((x) => x.y != null && hit(x.y)); return { count: got.length, first: got.slice(0, FIRST).map((x) => t(x.at)) }; };
  return { errors: errors.map((e) => ({ t: t(e.at), message: e.message })), contexts: contexts.map((c) => ({ t: t(c.at), event: c.event, canvas: c.canvas, connected: c.connected })), white: count((y) => y >= WHITE_LUMA), unlit: count((y) => y <= UNLIT_LUMA) };
}

/** Opens one take. → {ready: Promise (the page plays steadily and frames are being captured), stop(): Promise<meta>,
 *  kill(), tick(): Promise<the world tick the page shows now>} */
export function openTake({ url, name, dir, viewport = 'desktop', follow = null, software = false, gpu = null, arrivalMs = 180_000, seek = null }) {
  const vp = VIEWPORTS[viewport], framesDir = join(dir, `${name}.frames`), f = (ext) => join(dir, `${name}${ext}`);
  rmSync(framesDir, { recursive: true, force: true });
  mkdirSync(framesDir, { recursive: true });
  const frames = [], drains = [], writes = [], seen = { errors: [], contexts: [] };
  let browser = null, page = null, cdp = null, origin = null, timer = null, gl = null, killed = false;
  const drain = async () => { drains.push(await page.evaluate(() => window.__soulsCameraLog?.drain() ?? null).catch(() => null)); };
  const ready = (async () => {
    const pw = resolvePlaywright({ serverRoot: REPO_ROOT });
    if (!pw) throw Error('Playwright not found: run `pnpm install --frozen-lockfile`');
    browser = await pw.chromium.launch({ headless: true, args: software ? SOFTWARE : gpuArgs(gpu) });
    if (killed) { await browser.close(); throw Error('the take was ended before its page opened'); }
    page = await (await browser.newContext({ ...vp })).newPage();
    await watchFaults(page, seen);
    await page.goto(url, { waitUntil: 'domcontentloaded', timeout: arrivalMs });
    await page.waitForFunction(worldArrived, null, { timeout: arrivalMs });
    gl = await page.evaluate(() => { const c = document.createElement('canvas').getContext('webgl2'), x = c?.getExtension('WEBGL_debug_renderer_info'); return x ? c.getParameter(x.UNMASKED_RENDERER_WEBGL) : null; }).catch(() => null);
    await page.evaluate(() => {
      const log = (window.__reelTicks = []);
      const read = () => {
        const v = document.querySelector('.viewer-history'), t = Number(v?.getAttribute('data-viewer-tick'));
        if (v?.getAttribute('data-viewer-tick') && Number.isFinite(t) && log.at(-1)?.tick !== t) log.push({ at: performance.timeOrigin + performance.now(), tick: t });
      };
      read();
      new MutationObserver(read).observe(document.body, { subtree: true, attributes: true, attributeFilter: ['data-viewer-tick'] });
    });
    // ready once the page plays steadily, its lag behind the world changing by under 0.5 s over 2 s (a busy machine
    // can arrive while the page still catches up); the frames before are not used
    await page.waitForFunction(() => {
      const log = window.__reelTicks, last = log.at(-1), now = performance.timeOrigin + performance.now();
      const back = log.findLast((r) => r.at <= now - 2000);
      return !!last && !!back && last.at - back.at >= 1500 && Math.abs((last.at - last.tick * 50) - (back.at - back.tick * 50)) < 500;
    }, null, { timeout: arrivalMs, polling: 250 });
    if (follow) await page.evaluate((id) => window.dispatchEvent(new CustomEvent('sim:follow-soul', { detail: { soulId: id } })), follow);
    origin = await page.waitForFunction(() => window.__soulsCameraLog && performance.timeOrigin + window.__soulsCameraLog.start, null, { timeout: 60_000, polling: 250 }).then((h) => h.jsonValue());
    if (seek !== null) {
      // #5365 (run.mjs --past): back to tick `seek` as a viewer goes, on the time panel's bar, Follow kept; the live
      // frames before are dropped from the log, so the take starts in the past
      // Follow on first, every flight to the Soul ended (the chip says Following during a flight too; a seek during one
      // ends it in the past and leaves the camera free; the page's link and the take each ask for one): the camera log
      // in Follow mode (1) for the last 5 s, counted from a second after the take's own ask (its flight starts a frame later)
      await page.waitForTimeout(1000);
      await page.waitForFunction(() => {
        const d = window.__soulsCameraLog?.peek(), m = d?.frame.indexOf('mode'), t = d?.frame.indexOf('t'), rows = d?.rows ?? [], last = rows.at(-1);
        if (!last || last[t] - rows[0][t] < 5000) return false;
        for (let i = rows.length - 1; i >= 0 && last[t] - rows[i][t] <= 5000; i--) if (rows[i][m] !== 1) return false;
        return true;
      }, null, { timeout: 90_000, polling: 500 });
      await page.locator('button.time-pill').click();
      const bar = page.locator('input[aria-label="Every moment since the world began"]');
      await bar.waitFor({ timeout: 60_000 });
      await bar.fill(String(seek));
      await page.waitForFunction((t) => { const k = window.__reelTicks?.at(-1)?.tick; return k != null && k >= t && k < t + 200; }, seek, { timeout: arrivalMs, polling: 250 });
      await page.keyboard.press('Escape');
      await page.evaluate(() => window.__soulsCameraLog?.drain());
    }
    cdp = await page.context().newCDPSession(page);
    cdp.on('Page.screencastFrame', ({ data, metadata, sessionId }) => {
      const file = `${String(frames.length).padStart(5, '0')}.jpg`;
      frames.push({ f: file, at: +(metadata.timestamp * 1000).toFixed(1) });
      writes.push(writeFile(join(framesDir, file), Buffer.from(data, 'base64')));
      cdp.send('Page.screencastFrameAck', { sessionId }).catch(() => {});
    });
    const dpr = vp.deviceScaleFactor ?? 1;
    await cdp.send('Page.startScreencast', { format: 'jpeg', quality: 85, maxWidth: vp.viewport.width * dpr, maxHeight: vp.viewport.height * dpr, everyNthFrame: 1 });
    await drain();
    timer = setInterval(() => { drain(); }, 20_000);
  })();
  /** #5389: the viewer's hand on the page (run.mjs `--hand`): a left-button drag from the middle of the frame by
   *  `by` = [dx, dy] pixels over half a second, or the wheel turned by `by` pixels in steps of 100. */
  const hand = async ({ kind, by }) => {
    if (!page) return;
    const { width, height } = vp.viewport, x = width / 2, y = height / 2;
    await page.mouse.move(x, y);
    if (kind === 'drag') {
      await page.mouse.down();
      for (let i = 1; i <= 15; i++) { await page.mouse.move(x + (by[0] * i) / 15, y + (by[1] * i) / 15); await page.waitForTimeout(33); }
      await page.mouse.up();
    } else for (let left = by; Math.abs(left) > 0.5; left -= Math.sign(left) * Math.min(100, Math.abs(left))) { await page.mouse.wheel(0, Math.sign(left) * Math.min(100, Math.abs(left))); await page.waitForTimeout(50); }
  };
  /** The world tick the page shows now (its tick attribute), or null. */
  const tick = () => page?.evaluate(() => window.__reelTicks?.at(-1)?.tick ?? null).catch(() => null) ?? null;
  const kill = async () => { killed = true; clearInterval(timer); await browser?.close().catch(() => {}); };
  /** Ends the take; `startMs` (epoch ms) is the scene's start, for the faults' times. */
  const stop = async ({ startMs = frames[0]?.at ?? 0 } = {}) => {
    clearInterval(timer);
    await cdp?.send('Page.stopScreencast').catch(() => {});
    await drain();
    const ticks = await page.evaluate(() => window.__reelTicks).catch(() => []);
    // #6505: a Broadcast take's rundown (one record per framing) and the camera's cost per frame (ms), for score.mjs
    const rundown = await page.evaluate(() => window.__soulsRundown ? { rundown: window.__soulsRundown, cost: window.__soulsBroadcastCost ?? [] } : null).catch(() => null);
    if (rundown) writeFileSync(f('.rundown.json'), JSON.stringify(rundown));
    await Promise.all(writes);
    await browser.close().catch(() => {});
    const got = drains.filter(Boolean);
    if (got.length) writeFileSync(f('.camera-log.json'), JSON.stringify({ ...got.at(-1), origin_ms: origin, dropped: got.reduce((n, d) => n + d.dropped, 0), rows: got.flatMap((d) => d.rows) }));
    writeFileSync(f('.ticks.json'), JSON.stringify(ticks));
    const luma = frameLuma(framesDir, frames.length);
    frames.forEach((x, i) => { x.y = luma[i] ?? null; });
    const meta = { url, viewport, size: `${vp.viewport.width * (vp.deviceScaleFactor ?? 1)}x${vp.viewport.height * (vp.deviceScaleFactor ?? 1)}`, gl: { renderer: gl, software: software || /swiftshader|llvmpipe|software/i.test(gl ?? ''), gpu }, startedAt: frames[0] ? new Date(frames[0].at).toISOString() : null, faults: faultsOf({ ...seen, frames }, startMs), frames };
    writeFileSync(f('.take.json'), JSON.stringify(meta));
    return meta;
  };
  return { ready, stop, kill, tick, hand };
}
