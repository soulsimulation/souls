// Time to Live (#7958): how long a world's page takes to say Live, as the release's look waits for it (tools/release/
// look.mjs: the pill says Live and the stream gives a tick), split into hops by the page's own marks (sim:<name>,
// apps/web/src/arrival-marks.ts). A visitor's read-only loads: no sign-in, no dev flags, nothing written.
//   node tools/speed/time-to-live.mjs <world-url> [--gl software|gpu] [--warm] [--loads 3] [--out loads.json]
//   node tools/speed/time-to-live.mjs --table a.json b.json ...   (one column per file: each hop's median, s)
// --gl software is the look's own drawing (SwiftShader, as on the CI runner); gpu is the machine's graphics card.
// --warm: each timed load follows one untimed load in the same browser context (the returning visitor's cache).
import { readFileSync, writeFileSync } from 'node:fs';
import { parseArgs } from 'node:util';
import { isMain } from '../lib/is-main.mjs';
import { chromium, launchOptions } from '../world-launcher/deploy/ship/browser.mjs';

/** The hops, in arrival order: [name, its end in ms since navigation, from a load]. A hop is its end less the latest
 *  end before it, so the hops of one load add up to its time to Live. */
export const HOPS = [
  ['page: HTML and entry script', (r) => r.nav?.dcl],
  ['stream connected, first state', (r) => r.marks['stream-claimed']],
  ['first live chunk', (r) => r.marks['stream-first-take']],
  ['scene built, assets fetched', (r) => Math.max(r.marks['entity-built'] ?? 0, r.marks['initial-preparing'] ?? 0) || undefined],
  ['programs prepared (async link)', (r) => r.marks['initial-first-frame']],
  ['first frame drawn (waits on links)', (r) => r.marks['first-live-frame']],
  ['arrival card gone', (r) => r.marks['card-done']],
  ['Catching up, then Live', (r) => r.live],
];
/** One load's hops, ms (null where a mark is missing). */
export function hops(r) {
  let prev = 0;
  return HOPS.map(([, at]) => { const t = at(r); if (t == null) return null; const d = Math.max(0, t - prev); prev = Math.max(prev, t); return d; });
}
const median = (a) => { const s = a.filter((x) => x != null).sort((x, y) => x - y); return s.length ? s[(s.length - 1) >> 1] : null; };
const sec = (ms) => (ms == null ? '—' : (ms / 1000).toFixed(1));
/** A markdown table: one column per arm (`[name, loads]`), each hop's median, then time to Live (median; each load). */
export function table(arms, limitMs = 120_000) {
  const rows = [`| hop | ${arms.map(([n]) => n).join(' | ')} |`, `|---|${arms.map(() => '---:').join('|')}|`];
  HOPS.forEach(([name], i) => rows.push(`| ${name} | ${arms.map(([, loads]) => sec(median(loads.map((r) => hops(r)[i])))).join(' | ')} |`));
  rows.push(`| **time to Live** (median; each load) | ${arms.map(([, loads]) => `**${sec(median(loads.map((r) => r.live ?? limitMs)))}** (${loads.map((r) => (r.live ? sec(r.live) : `>${limitMs / 1000}`)).join(', ')})`).join(' | ')} |`);
  return rows.join('\n');
}

// In the page: the look's own rule for Live (the pill says Live and the stream gave a tick), read every 50 ms.
const WATCH = `(() => { const T = window.__timeToLive = {};
  const poll = setInterval(() => { const pill = document.querySelector('[data-viewer-status]')?.textContent?.trim() ?? '';
    const tick = Math.max(window.__soulsV2?.takes?.serverTick ?? 0, (window.__soulsEntity ?? window.__simEntity)?.depictedTick ?? 0);
    if (/^Live/.test(pill) && tick) { T.live = Math.round(performance.now()); clearInterval(poll); } }, 50); })();`;

async function load(browser, url, warm, limitMs) {
  const ctx = await browser.newContext({ viewport: { width: 1280, height: 800 }, locale: 'en-US' });
  try {
    await ctx.addInitScript(WATCH);
    const page = await ctx.newPage();
    const live = () => page.waitForFunction(() => window.__timeToLive?.live, null, { timeout: limitMs, polling: 250 }).then(() => true, () => false);
    if (warm) { await page.goto(url, { waitUntil: 'domcontentloaded' }); await live(); await page.goto('about:blank'); }
    await page.goto(url, { waitUntil: 'domcontentloaded', timeout: 60_000 });
    await live();
    return await page.evaluate(() => {
      const nav = performance.getEntriesByType('navigation')[0];
      const marks = Object.fromEntries(performance.getEntriesByType('mark').filter((m) => m.name.startsWith('sim:')).map((m) => [m.name.slice(4), Math.round(m.startTime)]));
      return { nav: nav && { ttfb: Math.round(nav.responseStart), dcl: Math.round(nav.domContentLoadedEventEnd) }, marks, live: window.__timeToLive?.live ?? null };
    });
  } finally { await ctx.close(); }
}

export async function main(argv = process.argv.slice(2)) {
  const { values, positionals } = parseArgs({ args: argv, allowPositionals: true, options: { gl: { type: 'string', default: 'software' },
    warm: { type: 'boolean', default: false }, loads: { type: 'string', default: '3' }, out: { type: 'string' }, table: { type: 'boolean', default: false } } });
  if (values.table) { console.log(table(positionals.map((f) => [f.replace(/.*\/|\.json$/g, ''), JSON.parse(readFileSync(f, 'utf8'))]))); return; }
  const url = positionals[0];
  if (!url) throw Error('usage: time-to-live.mjs <world-url> [--gl software|gpu] [--warm] [--loads n] [--out file]');
  const args = values.gl === 'gpu' ? ['--ignore-gpu-blocklist', '--enable-gpu', ...(process.platform === 'darwin' ? ['--use-angle=metal'] : [])]
    : ['--use-angle=swiftshader', '--enable-unsafe-swiftshader', '--ignore-gpu-blocklist'];  // the look's own (look.mjs main)
  const browser = await chromium().launch(values.gl === 'gpu' ? { channel: 'chromium', headless: true, args } : launchOptions(args));
  const loads = [];
  try {
    for (let i = 0; i < Number(values.loads); i++) {
      const r = await load(browser, url, values.warm, 120_000);
      loads.push(r);
      console.log(`${values.gl} ${values.warm ? 'warm' : 'cold'} #${i + 1}: Live ${r.live ? sec(r.live) + ' s' : 'not in 120 s'}; hops ${hops(r).map(sec).join(' ')}`);
    }
  } finally { await browser.close(); }
  if (values.out) writeFileSync(values.out, JSON.stringify(loads, null, 1));
  console.log(table([[`${values.gl} ${values.warm ? 'warm' : 'cold'}`, loads]]));
}

if (isMain(import.meta.url)) main().catch((e) => { console.error(e.message); process.exit(1); });
