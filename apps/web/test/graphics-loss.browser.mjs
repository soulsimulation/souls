// 0.156: a GPU runner lost its WebGL context; back from history to live the page stuck at "View paused" and Explore
// stayed hidden. This forces the loss (WEBGL_lose_context) on a local fake world while history plays, returns to live,
// and checks that Explore is shown and opens, that a plain "Graphics were reset · Reload" control is offered, and that
// it brings the view back to Live. Fresh fake Eden with DEV_AUTH on 127.0.0.1:4960–4969 (SIM_GAME_TEST_BASE), $0.
//   node apps/web/test/graphics-loss.browser.mjs
import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { mkdirSync, writeFileSync } from 'node:fs';
import { execFileSync } from 'node:child_process';
const root = new URL('../../../', import.meta.url).pathname, base = process.env.SIM_GAME_TEST_BASE ?? 'http://127.0.0.1:4960';
assert.match(new URL(base).hostname, /^(127\.0\.0\.1|localhost)$/);
assert.ok(Number(new URL(base).port) >= 4960 && Number(new URL(base).port) <= 4969);
assert.equal((await (await fetch(base + '/w/eden/v1/config')).json()).devAuth, true);
process.env.PLAYWRIGHT_BROWSERS_PATH ??= root + '.e2e/browsers';
const { chromium } = createRequire(new URL('../../../mars/viewer/package.json', import.meta.url))('@playwright/test');
const run = root + '.e2e/runs/graphics-loss-' + new Date().toISOString().replaceAll(':', '-'); mkdirSync(run, { recursive: true });
writeFileSync(run + '/source.txt', execFileSync('git', ['rev-parse', 'HEAD'], { cwd: root }) + '\n' + execFileSync('git', ['status', '--short'], { cwd: root }));
const checks = [], errors = []; const check = (name, value) => { checks.push({ name, pass: !!value }); assert.ok(value, name); };
const browser = await chromium.launch({ headless: true, args: ['--enable-unsafe-swiftshader'] }); let page, status = 'fail';
const pres = () => page.locator('.viewer-history').getAttribute('data-viewer-presentation');
const pill = () => page.locator('[data-viewer-status]').textContent();
const panelButton = async (name) => {
  if (!await page.locator('.time-panel').isVisible()) await page.locator('.time-pill').click();
  return page.locator('.time-panel').getByRole('button', { name, exact: true });
};
try {
  const context = await browser.newContext({ viewport: { width: 1280, height: 800 } });
  page = await context.newPage(); page.on('pageerror', (e) => errors.push(e.message));
  await page.goto(base + '/w/eden/');
  await page.locator('[data-viewer-status]').filter({ hasText: /^Live$/ }).waitFor({ timeout: 120000 });
  await page.locator('.explore-open').first().waitFor({ timeout: 30000 });
  check('Live, with Explore shown', true);
  await (await panelButton('Pause')).click();
  await page.waitForFunction(() => document.querySelector('.viewer-history')?.dataset.viewerPresentation === 'history', null, { timeout: 30000 });
  check('Pause plays history and hides Explore', await page.locator('.explore-open').count() === 0);
  const lost = await page.evaluate(() => {
    const c = document.querySelector('canvas[aria-label="Live 3D view of the world"]');
    const gl = c?.getContext('webgl2') ?? c?.getContext('webgl'); const ext = gl?.getExtension('WEBGL_lose_context');
    if (!ext) return false; ext.loseContext(); return true;
  });
  check('WEBGL_lose_context forced the viewer canvas to lose its context', lost);
  await page.waitForFunction(() => document.querySelector('canvas[aria-label="Live 3D view of the world"]')?.getContext('webgl2')?.isContextLost?.() ?? true);
  await (await panelButton('Return to live')).click();
  await page.waitForFunction(() => document.querySelector('.viewer-history')?.dataset.viewerPresentation === 'live', null, { timeout: 30000 });
  await page.keyboard.press('Escape');
  const reload = page.locator('[data-graphics-reload]');
  await reload.waitFor({ timeout: 15000 });
  await page.screenshot({ path: run + '/lost-back-to-live.png' });
  check(`Back to live with the context lost: the pill says "${await pill()}" and a plain reload control is offered`, /View paused/.test(await pill()) && (await reload.textContent()) === 'Graphics were reset · Reload');
  check('Explore is shown again after history, with the context lost', await page.locator('.explore-open').first().isVisible());
  await page.locator('.explore-open').first().click();
  await page.locator('input.explore-search').waitFor({ timeout: 5000 }); check('Explore opens', true);
  await page.keyboard.press('Escape');
  await reload.click();
  await page.locator('[data-viewer-status]').filter({ hasText: /^Live$/ }).waitFor({ timeout: 120000 });
  await page.locator('.explore-open').first().waitFor({ timeout: 30000 });
  await page.screenshot({ path: run + '/after-reload.png' });
  check(`The reload control brings the view back to Live (${await pres()}) with Explore`, await pres() === 'live' && await page.locator('[data-graphics-reload]').count() === 0);
  check('No page errors', errors.length === 0);
  status = 'pass';
} finally {
  writeFileSync(run + '/summary.json', JSON.stringify({ status, base, checks, errors }, null, 1) + '\n');
  await browser.close();
  console.log(`${status}: ${checks.filter((c) => c.pass).length}/${checks.length} checks; ${run}`);
  for (const c of checks) console.log(`${c.pass ? 'ok  ' : 'FAIL'} ${c.name}`);
}
