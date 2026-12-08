// A true 60 fps take of a kept scene's history (#6951): the page's clock is Playwright's, advanced 1/60 s a frame, and
// each frame is the canvas as drawn at that moment, never a copy of the one before. Stage the scene first
// (`tools/launch-video/scene.mjs tools/proof/clips/boat-step-off/scene.json --keep`), then:
//   node tools/proof/clips/boat-step-off/render.mjs <checkout> <page url> <run.json> <from s> <to s> <camera json> <out dir> [size]
// and join the frames (ffmpeg -framerate 60 -i <out>/f%05d.jpg).
import { createRequire } from 'node:module';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
const [src, url, runFile, from, to, cameraJson, out, size = '1280x720'] = process.argv.slice(2);
const { takeUrl } = await import(`${src}/tools/launch-video/capture.mjs`);
const { rangeShot } = await import(`${src}/tools/launch-video/scene.mjs`);
const { worldArrived } = await import(`${src}/tools/playtest/lib/arrival.mjs`);
const chromium = createRequire(`${src}/mars/viewer/package.json`)('@playwright/test').chromium;
const run = JSON.parse(readFileSync(runFile, 'utf8'));
const t0 = run.take.startedAtMs * 1000, fromUs = t0 + Math.round(Number(from) * 1e6), toUs = t0 + Math.round(Number(to) * 1e6);
const [w, h] = size.split('x').map(Number);
const shot = rangeShot(JSON.parse(cameraJson), { fromUs, toUs, aspect: w / h });
mkdirSync(out, { recursive: true });
writeFileSync(`${out}/shot.json`, JSON.stringify(shot));
const args = ['--ignore-gpu-blocklist', ...(process.env.LV_CHROME_ARGS?.split(' ').filter(Boolean) ?? [])];
const browser = await chromium.launch({ headless: true, args });
try {
  const page = await (await browser.newContext({ viewport: { width: w, height: h }, deviceScaleFactor: 1, serviceWorkers: 'block' })).newPage();
  page.on('pageerror', (e) => console.error('page error', String(e).slice(0, 200)));
  await page.clock.install();
  await page.addInitScript(() => { const o = HTMLCanvasElement.prototype.getContext; HTMLCanvasElement.prototype.getContext = function (t, a) { if (/webgl/.test(String(t))) a = { ...(a || {}), preserveDrawingBuffer: true }; return o.call(this, t, a); }; });
  // the page's workers (its stream's history playhead runs on the worker's Date.now) take the page's clock as each
  // frame is stepped, by a channel of their own, so the history plays on the same stepped clock as the drawing
  await page.route((u) => /worker[^/]*\.js$/.test(u.pathname), async (r) => {
    const res = await r.fetch();
    const shim = 'const __lvNow = Date.now; let __lvT = null; new BroadcastChannel("__lv-clock").onmessage = (e) => { __lvT = e.data; }; Date.now = () => (__lvT ?? __lvNow());\n';
    await r.fulfill({ response: res, body: shim + (await res.text()) });
  });
  await page.route((u) => u.pathname === '/__lv/shot.json', (r) => r.fulfill({ contentType: 'application/json', body: JSON.stringify(shot) }));
  await page.goto(takeUrl(url, { hour: '12:00', shot: true }), { waitUntil: 'domcontentloaded' });
  await page.waitForFunction(worldArrived, null, { timeout: 180_000 });
  const sel = 'canvas[aria-label="Live 3D view of the world"]';
  const drawn = await page.evaluate((s) => { const c = document.querySelector(s); return c ? [c.clientWidth, c.clientHeight] : null; }, sel);
  if (drawn && (drawn[0] !== w || drawn[1] !== h)) await page.setViewportSize({ width: w + (w - drawn[0]), height: h + (h - drawn[1]) });
  await page.waitForTimeout(6000);
  await page.waitForFunction(() => !!window.__soulsShot, null, { timeout: 30_000 });
  if (!(await page.evaluate(() => window.__soulsShot.cue()))) throw Error('range not in history');
  await page.waitForTimeout(4000); // the range's first tick loaded, its people drawn
  await page.clock.pauseAt(Date.now() + 200);
  await page.evaluate(() => { (window.__lvClock ??= new BroadcastChannel('__lv-clock')).postMessage(Date.now()); });
  await page.waitForTimeout(1500);
  const n = Math.round((toUs - fromUs) / 1e6 * 60), steps = [17, 16, 17];
  for (let i = 0; i < n; i++) {
    await page.clock.runFor(steps[i % 3]);
    await page.evaluate(() => { (window.__lvClock ??= new BroadcastChannel('__lv-clock')).postMessage(Date.now()); });
    await page.waitForTimeout(25); // the worker's frames for that moment reach the page before it draws the next
    const data = await page.evaluate((s) => document.querySelector(s).toDataURL('image/jpeg', 0.93), sel);
    writeFileSync(`${out}/f${String(i).padStart(5, '0')}.jpg`, Buffer.from(data.split(',')[1], 'base64'));
  }
  console.log(JSON.stringify({ frames: n, out }));
} finally { await browser.close(); }
