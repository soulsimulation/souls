#!/usr/bin/env node
// A release's post-check on the real address, in Playwright's Chromium, the test person signed in by a one-time ticket
// (tools/release/test-person.mjs; it runs where the key is: .github/workflows/first-day.yml, `what: post-check`;
// docs/release.md, "Post-checks"). Each phase writes screenshots and <phase>.json to <out>; look at every screenshot.
//
//   node tools/release/post-check.mjs eden <out>             home page, Eden draws, no God Mode (the test person is not
//                                                            Eden's god, #8206)
//   node tools/release/post-check.mjs newworld <out> <name>  New world from the home page (Eden village), it draws, its
//                                                            maker has God Mode; then the world is archived (memory M1,
//                                                            #5481) and must be off the list before the phase passes
//   node tools/release/post-check.mjs archive <out> <name>   archive a world an earlier check left running
//     [--site https://soul.game] [--gpu metal|swiftshader|hardware]
// newworld with the standing world's name (release-look, #8017) makes the release look's world once and keeps it,
// unlisted (#8240: served at its address, off the home page's list).
// Exit 0 when the phase passed, 1 when it did not (its errors are in <phase>.json and on stdout).
import { join, resolve } from 'node:path';
import { mkdirSync, writeFileSync } from 'node:fs';
import { resolvePlaywright, browsersPath, launchArgs } from '../playtest/lib/platform.mjs';
import { archiveWorld, ownWorlds, unlistWorld } from './made-worlds.mjs';
import { launchOptions } from '../world-launcher/deploy/ship/browser.mjs';
import { setupMissing, signInByTicket } from './test-person.mjs';
import { publicShot, godCheck } from '../first-day/page.mjs';

const argv = process.argv.slice(2), opt = (k, d) => { const i = argv.indexOf(`--${k}`); return i >= 0 ? argv[i + 1] : d; };
const [phase, outArg, name] = argv.filter((a, i) => !a.startsWith('--') && !argv[i - 1]?.startsWith('--'));
if (!['eden', 'newworld', 'archive'].includes(phase) || !outArg || (phase !== 'eden' && !name)) {
  console.error('usage: post-check.mjs eden <out> | newworld <out> <name> | archive <out> <name> [--site <url>]'); process.exit(2);
}
const SITE = opt('site', 'https://soul.game').replace(/\/$/, ''), out = resolve(outArg);
mkdirSync(out, { recursive: true });
browsersPath();
if (setupMissing().length) { console.error(`post-check: the test person signs in by ticket and needs ${setupMissing().join(' and ')}: run it in GitHub (gh workflow run first-day.yml --ref main -f what=post-check)`); process.exit(2); }
const pw = resolvePlaywright();
const browser = await pw.chromium.launch({ headless: true, args: process.env.SHIP_GPU ? launchOptions([]).args : launchArgs({ gpu: opt('gpu', 'metal') }).args });
const ctx = await browser.newContext({ viewport: { width: 1440, height: 900 }, locale: 'en-US' });
const page = await ctx.newPage();
const log = { phase, errors: [], pageErrors: [], stream: { n: 0, statuses: {} }, steps: [] };
page.on('pageerror', (e) => log.pageErrors.push(String(e).slice(0, 200)));
page.on('response', (r) => {
  const u = new URL(r.url());
  if (/\/s\/|stream/.test(u.host + u.pathname) && !/\.(js|css)$/.test(u.pathname)) { log.stream.n++; log.stream.statuses[r.status()] = (log.stream.statuses[r.status()] ?? 0) + 1; }
});
const t0 = Date.now();
const shot = async (label) => {
  const p = join(out, label + '.png');
  await page.screenshot({ path: p });
  await publicShot(page, join(out, 'public', label + '.png'));   // the one a run may publish: no signed-in account (#8027)
  const text = (await page.locator('body').innerText().catch(() => '')).replace(/\s+/g, ' ').slice(0, 400);
  log.steps.push({ label, s: Math.round((Date.now() - t0) / 100) / 10, path: p, text });
  console.log(`${label} @${Math.round((Date.now() - t0) / 1000)}s: ${text.slice(0, 200)}`);
};
// #8204: a new world's page opens with God Mode open over its button; the button is clicked only when the panel is closed,
// and the step fails only when no God Mode panel is visible after that. #8206: `want` false (Eden, which the test person
// does not own): nothing is clicked, and the step fails only when the page offers God Mode.
const godMode = async (label, want) => {
  const god = await godCheck(page, { want, timeout: 15000 });
  Object.assign(log, { godButton: god.button, godAlreadyOpen: god.already, godClicked: god.clicked, godOpen: god.open });
  log.errors.push(...god.errors);
  if (want) await page.waitForTimeout(8000);
  await shot(label);
};
/** Archive `world`, then read the list again: the phase passes only when it is archived and off the list. */
const archive = async (world) => {
  await page.goto(`${SITE}/`, { waitUntil: 'domcontentloaded' });
  await page.waitForTimeout(5000);
  log.archive = { world, answer: await archiveWorld(page, world) };
  if (log.archive.answer === 'standing-world') {
    // #8240: kept, and off the home page's list (still served at its address)
    log.archive.unlisted = await unlistWorld(page, world);
    if (log.archive.unlisted !== 'unlisted') log.errors.push(`the standing world ${world} is still listed (unlisting answered ${log.archive.unlisted})`);
    console.log(`kept ${world}: the release look's standing world (#8017), ${log.archive.unlisted}`);
    return;
  }
  log.archive.listed = (await ownWorlds(page)).includes(world);
  console.log('archive', JSON.stringify(log.archive));
  // `world-missing`: the directory has no such world (creation never got that far), so none is running
  if (!['archived', 'world-missing'].includes(log.archive.answer) || log.archive.listed) log.errors.push(`world left running: ${world} (archive answered ${log.archive.answer}${log.archive.listed ? ', still listed' : ''})`);
  await page.reload({ waitUntil: 'domcontentloaded' });
  await page.waitForTimeout(5000);
  await shot('20-home-after-archive');
};

try {
  const why = await signInByTicket(page, `${SITE}/w/eden/`);   // a world's page, as the release look signs in (#2516)
  if (why) throw new Error(`the test person could not be signed in by ticket: ${why}`);
  if (phase === 'eden') {
    await page.goto(`${SITE}/`, { waitUntil: 'domcontentloaded' });
    await page.waitForTimeout(8000);
    await shot('01-home');
    // #6360: an unknown address is the site's "No page here" page for a browser, never a line of JSON
    const miss = await page.goto(`${SITE}/no-page-check`, { waitUntil: 'domcontentloaded' });
    const missType = miss?.headers()['content-type'] ?? '', missText = await page.locator('body').innerText().catch(() => '');
    if (miss?.status() !== 404 || !missType.startsWith('text/html') || !missText.includes('No page here')) log.errors.push(`unknown address: ${miss?.status()} ${missType}, not the "No page here" page`);
    await shot('missing');
    await page.goto(`${SITE}/w/eden/`, { waitUntil: 'domcontentloaded' });
    await page.waitForTimeout(45000);
    await shot('02-eden-a');
    await page.waitForTimeout(20000);
    await shot('03-eden-b');
    await godMode('04-no-god', false);
  } else if (phase === 'newworld') {
    try {
      await page.goto(`${SITE}/`, { waitUntil: 'domcontentloaded' });
      await page.waitForTimeout(8000);
      await page.locator('[data-new-world]').first().click({ timeout: 15000 });
      await page.waitForTimeout(2000);
      await page.locator('[data-world-name]').fill(name);
      await page.locator('[data-new-world-dialog] label.lh-template', { hasText: 'Eden village' }).first().click({ timeout: 10000 });
      await page.waitForTimeout(500);
      await shot('10-dialog');
      const t1 = Date.now();
      await page.locator('[data-create]').click();
      await page.waitForTimeout(5000);
      await shot('11-creating');
      await page.waitForURL(/\/w\//, { timeout: 5 * 60_000 }).catch((e) => log.errors.push('no navigation: ' + e.message.split('\n')[0]));
      log.navigatedS = Math.round((Date.now() - t1) / 100) / 10;
      log.url = page.url();
      await shot('12-opened');
      // until it draws: a canvas and no loading text, checked every 5 s, a screenshot every 15 s
      let drawn = null;
      for (let i = 1; i <= 36; i++) {
        await page.waitForTimeout(5000);
        const st = await page.evaluate(() => ({ canvas: !!document.querySelector('canvas'), text: document.body.innerText.slice(0, 300) }));
        if (i % 3 === 0) await shot(`13-wait-${i * 5}s`);
        if (st.canvas && !/Loading|Starting/i.test(st.text)) { drawn = Math.round((Date.now() - t1) / 100) / 10; break; }
      }
      log.drawnS = drawn;
      if (drawn === null) log.errors.push('the new world did not draw in 3 min');
      await page.waitForTimeout(3000);
      await shot('14-drawn');
      await godMode('15-god', true);
    } finally {
      // archived also when a step above failed: a world the check made never stays running (memory M1)
      // the world's name is its address's (/w/<name>/) when the page went there, else the name typed
      const made = /^\/w\/([^/]+)/.exec(log.url ? new URL(log.url).pathname : '')?.[1] ?? name;
      await archive(made).catch((e) => log.errors.push(`world left running: ${made} (${e.message.split('\n')[0]})`));
    }
  } else if (phase === 'archive') await archive(name);
} catch (e) {
  log.errors.push('fatal: ' + e.message.split('\n')[0]);
  await shot('99-fatal').catch(() => {});
}
log.pass = log.errors.length === 0;
writeFileSync(join(out, `${phase}.json`), JSON.stringify(log, null, 2));
console.log(JSON.stringify({ pass: log.pass, errors: log.errors, pageErrors: log.pageErrors.length, stream: log.stream, navigatedS: log.navigatedS, drawnS: log.drawnS, url: log.url, godButton: log.godButton, godOpen: log.godOpen, archive: log.archive }));
await ctx.close();
await browser.close();
process.exitCode = log.pass ? 0 : 1;
