// take.mjs — one camera variant's take for the reel runner (#5342 follow-up): the page opened in its own headless
// Chromium, recorded raw as the frames Chromium itself composites (CDP `Page.startScreencast`, JPEG), each with the
// moment it was captured. Nothing is encoded while the world runs: the proof recorder's video encoder (one VP9 thread,
// 25 frames a second whatever the page draws) fell minutes behind a 40 s take on a busy machine.
//
// The take also keeps the page's camera log (`?camera-log=1`, C03: one row per drawn frame with its world tick),
// drained every 20 s and at the end, and the tick the page shows (`data-viewer-tick`) as it changes. It drives
// nothing: it puts the camera on the scene's subject (as Follow does) and holds the take open until it is stopped.
//
// Written to <dir>: <name>.frames/<n>.jpg, <name>.take.json ({url, viewport, gl, startedAt, frames: [{f, at}]}, `at`
// epoch ms), <name>.camera-log.json (the drains joined, the last drain's tables, `origin_ms` the epoch ms of the log's
// t = 0), <name>.ticks.json ([{at, tick}]).
import { mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { REPO_ROOT } from '../lib/paths.mjs';
import { VIEWPORTS } from '../proof/clip-presets.mjs';
import { resolvePlaywright } from '../playtest/lib/platform.mjs';
import { worldArrived } from '../playtest/lib/arrival.mjs';

const GPU = ['--no-sandbox', '--disable-dev-shm-usage', '--ignore-gpu-blocklist', '--enable-gpu', '--enable-gpu-rasterization', ...(process.platform === 'darwin' ? ['--use-angle=metal'] : ['--use-gl=angle', '--use-angle=gl-egl'])];
const SOFTWARE = ['--no-sandbox', '--disable-dev-shm-usage', '--enable-unsafe-swiftshader'];

/** Opens one take. → {ready: Promise (the page plays steadily and frames are being captured), stop(): Promise<meta>,
 *  kill(), tick(): Promise<the world tick the page shows now>} */
export function openTake({ url, name, dir, viewport = 'desktop', follow = null, software = false, arrivalMs = 180_000 }) {
  const vp = VIEWPORTS[viewport], framesDir = join(dir, `${name}.frames`), f = (ext) => join(dir, `${name}${ext}`);
  rmSync(framesDir, { recursive: true, force: true });
  mkdirSync(framesDir, { recursive: true });
  const frames = [], drains = [], writes = [];
  let browser = null, page = null, cdp = null, origin = null, timer = null, gl = null, killed = false;
  const drain = async () => { drains.push(await page.evaluate(() => window.__soulsCameraLog?.drain() ?? null).catch(() => null)); };
  const ready = (async () => {
    const pw = resolvePlaywright({ serverRoot: REPO_ROOT });
    if (!pw) throw Error('Playwright not found: run `pnpm install --frozen-lockfile`');
    browser = await pw.chromium.launch({ headless: true, args: software ? SOFTWARE : GPU });
    if (killed) { await browser.close(); throw Error('the take was ended before its page opened'); }
    page = await (await browser.newContext({ ...vp })).newPage();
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
  /** The world tick the page shows now (its tick attribute), or null. */
  const tick = () => page?.evaluate(() => window.__reelTicks?.at(-1)?.tick ?? null).catch(() => null) ?? null;
  const kill = async () => { killed = true; clearInterval(timer); await browser?.close().catch(() => {}); };
  const stop = async () => {
    clearInterval(timer);
    await cdp?.send('Page.stopScreencast').catch(() => {});
    await drain();
    const ticks = await page.evaluate(() => window.__reelTicks).catch(() => []);
    await Promise.all(writes);
    await browser.close().catch(() => {});
    const got = drains.filter(Boolean);
    if (got.length) writeFileSync(f('.camera-log.json'), JSON.stringify({ ...got.at(-1), origin_ms: origin, dropped: got.reduce((n, d) => n + d.dropped, 0), rows: got.flatMap((d) => d.rows) }));
    writeFileSync(f('.ticks.json'), JSON.stringify(ticks));
    const meta = { url, viewport, size: `${vp.viewport.width * (vp.deviceScaleFactor ?? 1)}x${vp.viewport.height * (vp.deviceScaleFactor ?? 1)}`, gl: { renderer: gl, software: software || /swiftshader|llvmpipe|software/i.test(gl ?? '') }, startedAt: frames[0] ? new Date(frames[0].at).toISOString() : null, frames };
    writeFileSync(f('.take.json'), JSON.stringify(meta));
    return meta;
  };
  return { ready, stop, kill, tick };
}
