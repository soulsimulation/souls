#!/usr/bin/env node
// One command for a local Eden with the showcase plans applied (#6219, the Eden showcase #6217), so every area lane
// walks its plan the same way:
//
//   node tools/playtest/eden-showcase/showcase.mjs [--only <area>] [--bodies <n>] [--presets <a,b,…> | --plain] [--act <file>] [--shots] [--exit]
//
// 1. Eden's facts are exported from its template with Eden's map (`v2/tools/import-eden/export/export.ts`), and a world
//    is started from them with the product page (apps/web) in front of it, as `arena/new-engine/old-page.mjs` brings
//    one up: fake minds, loopback, everything in a new folder `.local/eden-showcase/<time>/`.
// 2. The world's creator (test person Ada) is paired (`rack-bay.mjs` `pairCreator`), and applies each plan,
//    `worlds/patches/eden-2026-showcase-<area>-<yyyymmdd>/batch.json` (only that area's with --only), with
//    `souls-god.mjs apply-batch`, in folder order. Each op's outcome is in the run's record.
// 3. --bodies <n>: n test bodies, no minds, each paired and joined through the normal client (`seat.mjs`) and each
//    wearing a different body preset from the catalogue `v2/tools/import-body/presets.ts` builds into the run folder;
//    --presets names them, one per body, in order (#5848: three medium bodies). --plain: each keeps the default body,
//    the person the page draws with the humanoid rig and its clips (#8130), and the world gets no body catalogue;
//    --presets is then ignored.
// 4. --act <file>: acts for those bodies, through the normal client, one after another, each to its end, e.g.
//      [{"body": 1, "do": ["act", "?dance floor", "--wait"]}, {"body": 2, "do": ["sit:?bench", "--wait"]},
//       {"body": "*", "do": ["say", "hello"]}, {"do": ["sleep", 3]}]
//    "body" is a body's number (1 to n) or "*" for each; "?<words>" is the first thing that body's own copy finds for
//    those words, "@<n>" body n's id (`launch-video/scene.mjs` `bind`).
//    {"do": ["shot"]} (with --shots) saves a picture at that moment, while the acts' activity runs (#8130): the page is
//    opened before the acts, its camera fixed on the first view, and each `shot` step is `shots/<area>-<view>-act<n>.png`.
// 5. --shots: the product page is opened in a browser and one picture is saved per view in each applied plan's
//    `views`, at 1280x720, in the light of noon, into the run folder (`shots/<area>-<view>.png`). A view:
//      "views": [{"name": "dance-floor", "from": [x, y, z], "at": [x, y, z], "fov"?: 50}]
//    metres in the world's frame (y up): where the camera stands and the point it looks at. One page shows every view
//    in turn (one fixed pose each, held for HOLD_S seconds), so Eden loads once.
//
// It prints `ready <page>` once all that is done and stays up until Ctrl-C or SIGTERM (--exit: it ends at once), then
// stops everything it started: the world, the page, the creator's and the bodies' daemons. The run's record is
// `<run folder>/showcase.json`. Needs what old-page.mjs needs (a built apps/web, `pnpm build:viewer`, caddy, the
// engine's shared build) and the repository's media (`pnpm assets:pull`). Never a production world or its data.
import { execFileSync } from 'node:child_process';
import { closeSync, existsSync, mkdirSync, openSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { join, resolve } from 'node:path';
import { presetMedia } from '../lib/preset-media.mjs';
import { isMain } from '../../lib/is-main.mjs';
import { REPO_ROOT } from '../../lib/paths.mjs';
import { sleep } from '../lib/clock.mjs';
import { worldArrived } from '../lib/arrival.mjs';
import { exportFacts } from '../arena/new-engine/world.mjs';
import { pairSeat } from '../arena/new-engine/seat.mjs';
import { wear } from '../arena/new-engine/strangers-hall-seat.mjs';
import { pairCreator } from '../rack-bay/rack-bay.mjs';
import { bind, cameraShot } from '../../launch-video/scene.mjs';
import { takeUrl } from '../../launch-video/capture.mjs';

export const TEMPLATE = 'worlds/templates/eden-2026.json';
export const MAP = 'content/worlds/eden/map.json';
export const PATCHES = join(REPO_ROOT, 'worlds/patches');
const PLAN = /^eden-2026-showcase-([a-z0-9-]+)-(\d{8})$/;
/** How long the page holds each view, and when in that time its picture is taken (s): the page streams in what is near
 *  a new pose. */
export const HOLD_S = 12, SHOT_AT_S = 9;
export const SIZE = [1280, 720];
/** Where the seeded bodies put on their presets (x, z metres): Eden's open ground by the world's entry, a row of eight
 *  2 m apart from here, then the next row. */
export const DRESS_AT = [0, 3];

/** The showcase plans in `dir`, in folder order, each `{area, folder, file, batch}`; with `only`, that area's alone. */
export function plansIn(dir = PATCHES, only = null) {
  const plans = (existsSync(dir) ? readdirSync(dir) : []).sort().map((folder) => ({ folder, m: PLAN.exec(folder) }))
    .filter(({ folder, m }) => m && (!only || m[1] === only) && existsSync(join(dir, folder, 'batch.json')))
    .map(({ folder, m }) => ({ area: m[1], folder, file: join(dir, folder, 'batch.json'), batch: JSON.parse(readFileSync(join(dir, folder, 'batch.json'), 'utf8')) }));
  if (only && !plans.length) throw Error(`no plan worlds/patches/eden-2026-showcase-${only}-<yyyymmdd>/batch.json`);
  return plans;
}

/** How many times a plan is applied at most. A world under load (a loaded build machine, the page and seven seats
 *  beside it) can answer an edit after its 8 s: the op ends `refused` (`act.timed-out`, `edit.checker-busy`), and so
 *  does every op placed in it. A plan is applied again then: what landed is `already` and sends nothing (#7058). */
export const APPLY_TRIES = 3;

/** One plan applied by the creator (`god`, rack-bay.mjs `pairCreator`), again while some op is left and fewer than
 *  APPLY_TRIES tries are made. → the last answer, with `tries` and each try's counts. */
export async function applyPlan(god, file, tries = APPLY_TRIES) {
  const counts = [];
  for (let k = 1; ; k++) {
    const answer = await god('apply-batch', file);
    counts.push(answer.counts ?? answer.code ?? null);
    if (answer.ok || k >= tries || !answer.counts) return { ...answer, tries: k, counts: answer.counts ?? null, each: counts };
  }
}

const vec3 = (v) => Array.isArray(v) && v.length === 3 && v.every(Number.isFinite);
/** Every plan's views, checked: `{area, name, from, at, fov, file}`. A bad view stops the run before the world starts. */
export function viewsOf(plans) {
  const views = [], bad = [];
  for (const p of plans) for (const [i, v] of (p.batch.views ?? []).entries()) {
    const ok = v && /^[a-z0-9][a-z0-9-]{0,47}$/.test(v.name ?? '') && vec3(v.from) && vec3(v.at) && (v.fov === undefined || (v.fov > 5 && v.fov < 120));
    if (!ok) bad.push(`${p.folder} views[${i}]`);
    else views.push({ area: p.area, name: v.name, from: v.from, at: v.at, fov: v.fov ?? 50, file: `${p.area}-${v.name}.png` });
  }
  if (bad.length) throw Error(`a view is {"name": "<a-z0-9->", "from": [x,y,z], "at": [x,y,z], "fov"?: 5..120}: ${bad.join(', ')}`);
  return views;
}

/** The views as one live camera track: view i from i*hold to (i+1)*hold, a cut between. → {shot, at: [seconds per view]} */
export function viewsTrack(views, hold = HOLD_S, shotAt = SHOT_AT_S) {
  const path = views.flatMap((v, i) => [0, hold - 0.05].map((dt) => ({ at: i * hold + dt, position: v.from, target: v.at, fov: v.fov })));
  return { shot: cameraShot({ path }, views.length * hold, SIZE[0] / SIZE[1]), at: views.map((_, i) => i * hold + shotAt) };
}

/** An --act file's steps, checked against n bodies: `[{body: 1..n | "*" | undefined, do: [words]}]`. */
export function actsOf(list, n) {
  if (!Array.isArray(list) || !list.length) throw Error('--act: a JSON list of {"body": 1 | "*", "do": [words]}');
  list.forEach((s, i) => {
    const sleeping = s?.do?.[0] === 'sleep' || s?.do?.[0] === 'shot';
    if (!Array.isArray(s?.do) || !s.do.length || !s.do.every((w) => typeof w === 'string' || typeof w === 'number')) throw Error(`--act step ${i + 1}: "do" is a list of words`);
    if (!sleeping && !(s.body === '*' || (Number.isInteger(s.body) && s.body >= 1 && s.body <= n))) throw Error(`--act step ${i + 1}: "body" is 1 to ${n} (--bodies ${n}) or "*"`);
  });
  return list;
}

/** n different presets from a built catalogue's `bodies.json` (`named`, when given), else spread evenly over it: its families (the Little
 *  Martians, the authored bodies, the creatures) come in runs, so a few bodies are not all of one. */
export function presetsFor(n, catalogue, named = null) {
  const all = [...new Set((catalogue.bodies ?? []).map((b) => b.preset).filter(Boolean))];
  if (named) {
    const missing = named.filter((p) => !all.includes(p));
    if (named.length !== n || missing.length) throw Error(`--presets: ${n} presets from the catalogue (${missing.join(', ') || `${named.length} named`})`);
    return named;
  }
  if (n > all.length) throw Error(`--bodies ${n}: the catalogue has ${all.length} presets`);
  return Array.from({ length: n }, (_, k) => all[Math.floor((k * all.length) / n)]);
}

/** The product page held on one view, opened before the acts so an act's `shot` step is a picture of that moment (#8130).
 *  → {snap(file) → bytes, close()} */
async function heldPage({ page: url, view, log }) {
  const chromium = createRequire(resolve(REPO_ROOT, 'apps/web/package.json'))('@playwright/test').chromium;
  const { chromeLease } = await import('../../god-skill/lib/chrome-lease.mjs');
  const release = await chromeLease('eden-showcase');
  const args = ['--ignore-gpu-blocklist'];
  const browser = await chromium.launch({ channel: 'chromium', args }).catch(() => chromium.launch({ args }));
  let closed = null;
  const close = () => (closed ??= (async () => { await browser.close().catch(() => {}); release(); })());
  try {
    const page = await (await browser.newContext({ viewport: { width: SIZE[0], height: SIZE[1] }, deviceScaleFactor: 1, serviceWorkers: 'block' })).newPage();
    const shot = cameraShot({ fixed: { position: view.from, target: view.at, fov: view.fov ?? 55 } }, 3600, SIZE[0] / SIZE[1]);
    await page.route((u) => u.pathname === '/__lv/shot.json', (r) => r.fulfill({ contentType: 'application/json', body: JSON.stringify(shot) }));
    await page.goto(takeUrl(url, { hour: '12:00', shot: true }), { waitUntil: 'domcontentloaded' });
    await page.waitForFunction(worldArrived, null, { timeout: 240_000 });
    const canvas = page.locator('canvas[aria-label="Live 3D view of the world"]');
    const drawn = await canvas.evaluate((c) => [c.clientWidth, c.clientHeight]);
    if (drawn[0] !== SIZE[0] || drawn[1] !== SIZE[1]) await page.setViewportSize({ width: 2 * SIZE[0] - drawn[0], height: 2 * SIZE[1] - drawn[1] });
    await page.waitForFunction(() => !!window.__soulsShot, null, { timeout: 30_000 });
    await page.evaluate(() => window.__soulsShot.play());
    await sleep(SHOT_AT_S * 1000);   // what is near the view streams in
    log(`page held on ${view.area}/${view.name}`);
    return { snap: async (file) => (await canvas.screenshot({ path: file })).length, close };
  } catch (e) { await close(); throw e; }
}

/** One picture per view from the product page: Eden loaded once, each view held in turn. → [{view, file, bytes}] */
async function takeShots({ page: url, views, out, log }) {
  const { shot, at } = viewsTrack(views);
  const chromium = createRequire(resolve(REPO_ROOT, 'apps/web/package.json'))('@playwright/test').chromium;
  const { chromeLease } = await import('../../god-skill/lib/chrome-lease.mjs');
  const release = await chromeLease('eden-showcase');
  const taken = [];
  try {
    const args = ['--ignore-gpu-blocklist'];
    const browser = await chromium.launch({ channel: 'chromium', args }).catch(() => chromium.launch({ args }));
    try {
      const page = await (await browser.newContext({ viewport: { width: SIZE[0], height: SIZE[1] }, deviceScaleFactor: 1, serviceWorkers: 'block' })).newPage();
      await page.route((u) => u.pathname === '/__lv/shot.json', (r) => r.fulfill({ contentType: 'application/json', body: JSON.stringify(shot) }));
      await page.goto(takeUrl(url, { hour: '12:00', shot: true }), { waitUntil: 'domcontentloaded' });
      await page.waitForFunction(worldArrived, null, { timeout: 240_000 });
      const canvas = page.locator('canvas[aria-label="Live 3D view of the world"]');
      // the top bar takes some of the page: grow the window until the canvas itself is the picture's size
      const drawn = await canvas.evaluate((c) => [c.clientWidth, c.clientHeight]);
      if (drawn[0] !== SIZE[0] || drawn[1] !== SIZE[1]) await page.setViewportSize({ width: 2 * SIZE[0] - drawn[0], height: 2 * SIZE[1] - drawn[1] });
      await sleep(6000);
      await page.waitForFunction(() => !!window.__soulsShot, null, { timeout: 30_000 });
      const t0 = Date.now();
      await page.evaluate(() => window.__soulsShot.play());
      mkdirSync(join(out, 'shots'), { recursive: true });
      for (const [i, v] of views.entries()) {
        await sleep(Math.max(0, t0 + at[i] * 1000 - Date.now()));
        const file = join(out, 'shots', v.file);
        const bytes = (await canvas.screenshot({ path: file })).length;
        taken.push({ view: `${v.area}/${v.name}`, file: join('shots', v.file), bytes });
        log(`shot ${v.area}/${v.name}: ${file}`);
      }
    } finally { await browser.close(); }
  } finally { release(); }
  return taken;
}

async function main() {
  const argv = process.argv.slice(2), opt = (k) => { const i = argv.indexOf(`--${k}`); return i >= 0 ? argv[i + 1] : undefined; };
  const known = new Set(['--only', '--bodies', '--presets', '--plain', '--act', '--shots', '--exit']);
  const unknown = argv.filter((w, i) => w.startsWith('--') && !known.has(w) && !['--only', '--bodies', '--presets', '--act'].includes(argv[i - 1]));
  if (unknown.length) { console.error('usage: showcase.mjs [--only <area>] [--bodies <n>] [--presets <a,b,…> | --plain] [--act <file>] [--shots] [--exit]'); process.exit(2); }
  const log = (s) => console.error(`showcase: ${s}`);
  const n = Number(opt('bodies') ?? 0);
  if (!Number.isInteger(n) || n < 0) throw Error('--bodies: a whole number');
  // everything is checked before anything starts
  const plans = plansIn(PATCHES, opt('only') ?? null), views = argv.includes('--shots') ? viewsOf(plans) : [];
  const acts = opt('act') ? actsOf(JSON.parse(readFileSync(resolve(opt('act')), 'utf8')), n) : [];
  const stamp = new Date().toISOString().replace(/[-:]/g, '').replace(/\..*/, '');
  const dir = join(REPO_ROOT, '.local/eden-showcase', stamp);
  mkdirSync(dir, { recursive: true });
  const run = { startedAt: new Date().toISOString(), plans: [], bodies: [], acts: [], shots: [] };
  const save = () => writeFileSync(join(dir, 'showcase.json'), JSON.stringify(run, null, 1));
  log(`run folder ${dir}`);

  const plain = argv.includes('--plain');
  let catalogue = null;
  if (n && !plain) {
    log(`body catalogue: ${join(dir, 'bodies')}`);
    await presetMedia(log);
    const said = openSync(join(dir, 'bodies.log'), 'w');
    try { execFileSync(process.execPath, [join(REPO_ROOT, 'v2/tools/import-body/presets.ts'), '--out', join(dir, 'bodies')], { cwd: REPO_ROOT, stdio: ['ignore', said, said] }); }
    catch (e) { throw Error(`the body catalogue was not built (${join(dir, 'bodies.log')}): ${e.message.split('\n')[0]}`); } finally { closeSync(said); }
    catalogue = join(dir, 'bodies');
  }
  const presets = plain ? Array(n).fill(null) : n ? presetsFor(n, JSON.parse(readFileSync(join(catalogue, 'bodies.json'), 'utf8')), opt('presets')?.split(',')) : [];
  const facts = exportFacts(TEMPLATE, join(dir, 'eden.facts.json'), MAP);
  const { startOldPage, releaseBin } = await import('../arena/new-engine/old-page.mjs');
  // the engine's shared build (its programs and replica's package) into this checkout first: a new worktree has neither
  const bin = releaseBin();
  const world = await startOldPage({ template: TEMPLATE, facts, dir: join(dir, 'world'), history: false, bodies: catalogue, bin, log });
  run.page = world.page; save();
  const seats = [];
  let god = null, stopping = null;
  const stop = () => (stopping ??= (async () => {
    for (const s of seats) await s.stop();
    await god?.quit();
    save(); await world.stop();
  })());
  process.on('SIGINT', () => stop().then(() => process.exit(0)));
  process.on('SIGTERM', () => stop().then(() => process.exit(0)));
  try {
    god = await pairCreator({ world: world.world, worldDir: join(dir, 'world', 'world'), dir });
    // a creator's daemon just started has no copy of the world yet: its describe is empty until it has one
    for (let i = 0; i < 240 && !((await god('describe')).nodes ?? []).length; i++) await sleep(500);
    for (const p of plans) {
      const answer = await applyPlan(god, p.file);
      run.plans.push({ area: p.area, folder: p.folder, ok: !!answer.ok, counts: answer.counts, tries: answer.tries, answer });
      log(`plan ${p.folder}: ${answer.ok ? 'applied' : `NOT ALL APPLIED ${answer.code ?? ''}`} ${JSON.stringify(answer.each ?? answer.detail ?? '')}`);
      save();
    }
    const ids = {};
    for (const [k, preset] of presets.entries()) {
      const label = `b${k + 1}`, seat = await pairSeat({ world: world.world, dir: join(dir, 'seats'), label });
      seats.push(seat);
      const body = (await seat.join()).body;
      ids[String(k + 1)] = body;   // "@2" in an act is body 2's id
      // each puts on its body on open ground, 2 m from the others (a body is refused where Souls crowd)
      const away = [DRESS_AT[0] + 2 * (k % 8), DRESS_AT[1] + 2 * Math.floor(k / 8)];
      const record = [];
      if (!preset) { const a = await seat.cli('walk', away.join(','), '--wait'); run.bodies.push({ label, soul: seat.soul, body, preset: null, walk: a.ok !== false }); log(`${label}: the default body`); save(); continue; }
      const end = await wear({ cli: (...w) => seat.cli(...w), body: preset, away, record: (row, answer) => record.push({ ...row, answer }) });
      run.bodies.push({ label, soul: seat.soul, body, preset, wear: end, commands: record });
      log(`${label}: ${preset} ${end}`);
      save();
    }
    // a `shot` step: the page is held on the first view from before the first act (#8130)
    const held = views.length && acts.some((s) => s.do[0] === 'shot') ? await heldPage({ page: world.page, view: views[0], log }) : null;
    let shots = 0;
    try { for (const step of acts) {
      if (step.do[0] === 'sleep') { await sleep(Number(step.do[1]) * 1000); continue; }
      if (step.do[0] === 'shot') {
        if (!held) { log('shot: no view (give --shots and a plan with a view)'); continue; }
        mkdirSync(join(dir, 'shots'), { recursive: true });
        const name = `${views[0].file.replace(/\.png$/, '')}-act${++shots}.png`, bytes = await held.snap(join(dir, 'shots', name));
        run.shots.push({ view: `${views[0].area}/${views[0].name}`, file: join('shots', name), bytes });
        log(`shot ${name}`); save();
        continue;
      }
      for (const k of step.body === '*' ? seats.map((_, k) => k) : [step.body - 1]) {
        try {
          const words = await bind(seats[k], step.do.map(String), ids);
          const answer = await seats[k].cli(...words);
          run.acts.push({ body: k + 1, words, answer });
          log(`b${k + 1} ${words.join(' ')}: ${answer.ok === false ? `REFUSED ${answer.code ?? ''}` : 'ok'}`);
        } catch (e) { run.acts.push({ body: k + 1, words: step.do, error: e.message }); log(`b${k + 1} ${step.do.join(' ')}: ${e.message}`); }
        save();
      }
    } } finally { await held?.close(); }   // a failed shot never leaves the browser open
    if (!held && views.length) { run.shots = await takeShots({ page: world.page, views, out: dir, log }); save(); }
    console.log(`ready ${world.page}`);
    console.log(`run ${dir}`);
    if (argv.includes('--exit')) return;
    await new Promise(() => setInterval(() => {}, 1 << 30));
  } finally { await stop(); }
}

if (isMain(import.meta.url)) main().then(() => process.exit(0), (e) => { console.error(`showcase: ${e.stack ?? e.message}`); process.exit(1); });
