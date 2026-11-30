#!/usr/bin/env node
// #5584: one stair flight carried by two Souls and put down, both Souls letting go while it comes down, filmed on the old
// page from one fixed camera. Not for merging. Copied down from first-build.mjs at ebd03bbec (E305, #5435): a new world
// from the empty template on the old page served by the new engine, its creator places the flight, two fake-mind Souls
// arrive as strangers do, and each acts only by its own client's ordinary commands. Nothing is forced and no time is
// skipped: the world, the page and the film run at real speed.
//
//   node tools/playtest/rack-bay/flight-set-down.mjs --dir <folder> --camera front|side
//
// The page filmed is the one built in apps/web/dist. Written to <dir>: flight.json (every command, when it was sent and
// answered, and its answer), page.json (what the page drew, frame by frame), film/*.webm, and the world and the Souls'
// own files. It exits 0 when it has filmed to its end, 4 when it stopped before the flight was up, else 1.
import { copyFileSync, mkdirSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { isMain } from '../../lib/is-main.mjs';
import { REPO_ROOT } from '../../lib/paths.mjs';
import { entityId } from '../../../apps/web/src/v2-engine/entity-id.ts';
import { pairSeat } from '../arena/new-engine/seat.mjs';
import { pairCreator } from './rack-bay.mjs';

const TEMPLATE = 'worlds/templates/empty/genesis.json', FACTS = 'worlds/templates/empty/facts.json';
/** The flight's middle where it is placed and where it is carried to, metres [x, z] (it lies along x, its top east); the
 *  entry, where a first Soul may stand for good, is 0,0. Its crew as the served test teardown_1 has it: the one who
 *  offers at its back (west) end, the other at its front, and the flight carried along itself to the west. */
export const FROM = [6, 8.5], TO = [3, 8.5];
/** The two camera places, the page's `eye` and `at`, metres: along the way it is carried (30 degrees off it, so that the
 *  far Soul is not behind the near one), and square to it. */
export const CAMERAS = { front: ['-4.1,3,12.6', '3.4,1.3,8.5'], side: ['4.3,2.2,17.5', '4.3,1.4,8.5'] };
/** Where each Soul waits before the carry, and walks to on its own after it, metres. */
export const WAIT = { ada: [-3.5, 2.5], bo: [-3.5, 4] }, AWAY = { ada: [-2, 8.5], bo: [8.5, 8.5] };
/** How long after its set-down is sent the two leaves are sent, ms. The flight takes about 1 s to come down. Each command
 *  is a program of its own started the same way, so they come to the world about this far apart. */
export const LEAVE_AFTER_MS = 350;
/** Refusals asked again a moment later, as a Soul's own agent does (first-build.mjs). */
const AGAIN = /^(souls:crew-held-up|walk\.stopped-short|spot-none-free|part\.out-of-reach|part\.grip-out-of-reach|edit\.body-stale|part\.held|part\.not-held|edit\.stale)$/;

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const xz = (p) => p.map((v) => v.toFixed(3)).join(',');

/** A thing's id in this seat's copy by its title (asked again while the copy has not yet seen it). */
async function idOf(seat, title) {
  for (let i = 0; i < 60; i++) {
    const found = ((await seat.cli('query', JSON.stringify([{ find: title }]))).answers ?? []).flatMap((a) => a.found ?? []);
    const f = found.find((x) => x.name === title && /^mars:/.test(x.kind ?? ''));
    if (f) return f.id;
    await seat.cli('look'); await sleep(500);
  }
  throw new Error(`no "${title}" in the copy`);
}

/** In the page, each time it draws: the wall time, the world time drawn, the flight as the layer draws it and as the
 *  page's recording has it, and each carrier's hands on it. It only reads. */
function watchPage(id) {
  const rows = (window.__flight = []), n = (v) => Math.round(v * 1e4) / 1e4;
  const look = () => {
    const d = window.__soulsEntity?.layer?.drawn?.get(id), c = window.__soulsCarry, l = c?.loads?.[id];
    rows.push({ t: Date.now(), at: c?.at ?? null,
      drawn: d ? { removing: !!d.removing, shown: d.obj.visible !== false && d.shown !== false, scale: n(d.obj.scale.x), p: d.obj.position.toArray().map(n), q: d.obj.quaternion.toArray().map(n) } : null,
      recorded: l ? { p: l.p.map(n), q: l.q.map(n) } : null,
      hands: Object.fromEntries(Object.entries(c?.bodies ?? {}).map(([b, h]) => [b, { phase: h.phase, weight: n(h.weight), load: h.load, left: h.hands.left.map(n), right: h.hands.right.map(n) }])),
      errors: c?.errors ?? [] });
    requestAnimationFrame(look);
  };
  requestAnimationFrame(look);
}

async function main() {
  const argv = process.argv.slice(2), opt = (k) => { const i = argv.indexOf(`--${k}`); return i >= 0 ? argv[i + 1] : undefined; };
  const camera = opt('camera'), dir = resolve(opt('dir') ?? '');
  if (!opt('dir') || !CAMERAS[camera]) throw new Error('usage: flight-set-down.mjs --dir <folder> --camera front|side');
  mkdirSync(dir, { recursive: true });
  const t0 = Date.now(), log = (s) => console.error(`flight: ${((Date.now() - t0) / 1000).toFixed(1)}s ${s}`);
  const out = { camera, eye: CAMERAS[camera], from: FROM, to: TO, leaveAfterMs: LEAVE_AFTER_MS, commands: [], marks: [], arrivals: [] };
  const save = () => writeFileSync(join(dir, 'flight.json'), JSON.stringify(out, null, 1));
  const mark = (name) => { out.marks.push({ name, at: Date.now() }); log(name); save(); };
  const seats = {}, bodies = {}, spare = [];
  let god = null, browser = null, context = null, page = null, up = false;
  /** One command of one Soul, kept with when it was sent and answered. */
  const say = async (who, ...words) => {
    const row = { who, words, sent: Date.now() };
    out.commands.push(row);
    const answer = await seats[who].cli(...words);
    Object.assign(row, { answered: Date.now(), answer });
    log(`${who}: ${words.join(' ')} -> ${answer.ok ? 'ok' : `REFUSED ${answer.code} ${String(answer.detail ?? '').slice(0, 200)}`}`);
    save();
    return answer;
  };
  /** The same, asked again after a passing refusal (or a grip's walk that ended short), at most 8 times. */
  const step = async (who, ...words) => {
    for (let k = 0; ; k++) {
      const a = await say(who, ...words);
      if (a.ok && !(words[1] === 'grip' && a.away_m > 0.05)) return a;
      if (k >= 8 || (!a.ok && !AGAIN.test(a.code ?? ''))) throw new Error(`${who}: ${words.join(' ')} refused ${a.code ?? `away_m ${a.away_m}`}`);
      await sleep(2000);
    }
  };
  copyFileSync(join(REPO_ROOT, TEMPLATE), join(dir, 'empty.json'));
  const { startOldPage } = await import('../arena/new-engine/old-page.mjs');
  const world = await startOldPage({ template: join(dir, 'empty.json'), dir: join(dir, 'world'), facts: join(REPO_ROOT, FACTS), history: false, log });
  try {
    god = await pairCreator({ world: world.world, worldDir: join(dir, 'world', 'world'), dir });
    let ground = null;
    for (let i = 0; i < 40 && !ground; i++) { ground = ((await god('describe')).nodes ?? []).find((n) => /ground/.test(n.kind ?? ''))?.id; if (!ground) await sleep(500); }
    out.placed = await god('batch', JSON.stringify([{ op: 'place', name: 1, kind: 'mars:stair_flight', in: ground, at: [FROM[0], 0, FROM[1]], title: 'flight' }]));
    save();
    if (!out.placed.ok) throw new Error(`the creator's batch was refused ${out.placed.code}`);
    // each owned by its own test person; a Soul refused its first walk is left where it stands and another arrives
    for (const who of ['ada', 'bo']) {
      for (const label of [who, `${who}-two`]) {
        const seat = await pairSeat({ world: world.world, dir: join(dir, 'seats'), label, owner: `owner-${label}`, name: label[0].toUpperCase() + label.slice(1).replace('-two', ' Two') });
        const body = (await seat.join()).body, w = await seat.cli('walk', xz(WAIT[who]), '--wait');
        out.arrivals.push({ who: label, body, ok: !!w.ok, code: w.code ?? null, answer: w }); save();
        log(`${label}: body ${body} walked to its spot -> ${w.ok ? 'ok' : `REFUSED ${w.code}`}`);
        if (w.ok) { seats[who] = seat; bodies[who] = body; break; }
        spare.push(seat);
      }
      if (!seats[who]) throw new Error(`no Soul for ${who} could walk`);
    }
    out.bodies = bodies;
    out.flight = await idOf(seats.ada, 'flight');
    out.entity = entityId(out.flight.replace(/-(\d+)$/, '.$1'));
    save();

    const { resolvePlaywright, browsersPath, launchArgs } = await import('../lib/platform.mjs');
    browsersPath();
    const { chromium } = resolvePlaywright();
    browser = await chromium.launch({ headless: true, args: launchArgs().args });
    mkdirSync(join(dir, 'film'), { recursive: true });
    context = await browser.newContext({ viewport: { width: 1280, height: 720 }, recordVideo: { dir: join(dir, 'film'), size: { width: 1280, height: 720 } } });
    out.filmStart = Date.now(); // the film begins as its page is made
    page = await context.newPage();
    const url = new URL(world.page);
    url.searchParams.set('hour', '12:00'); url.searchParams.set('eye', CAMERAS[camera][0]); url.searchParams.set('at', CAMERAS[camera][1]);
    await page.goto(url.href);
    await page.waitForFunction(() => !!window.__soulsEntity?.camera, null, { timeout: 180_000 });
    await page.evaluate(watchPage, out.entity);
    await sleep(8000);
    out.renderer = await page.evaluate(() => { const g = window.__soulsEntity.renderer.getContext(), d = g.getExtension('WEBGL_debug_renderer_info'); return d ? g.getParameter(d.UNMASKED_RENDERER_WEBGL) : null; });
    out.cameraDrawn = await page.evaluate(() => ({ p: window.__soulsEntity.camera.position.toArray(), fov: window.__soulsEntity.camera.fov }));
    mark('filming');

    await Promise.all([step('ada', 'carry', 'grip', out.flight, 'back'), step('bo', 'carry', 'grip', out.flight, 'front')]);
    const { crew } = await step('ada', 'carry', 'offer', bodies.bo);
    out.crew = crew;
    await step('bo', 'carry', 'accept', crew);
    await step('ada', 'part', 'take', crew, out.flight);
    up = true; mark('the flight is up');
    await sleep(1500);
    // a carry that stops on its way is put down where it is: its answer is kept, and nothing is asked again
    out.carried = await say('ada', 'carry', 'to', crew, xz(TO));
    await sleep(2500);

    // the set-down, then both leaves while the flight comes down; each answer comes when the world gives it
    mark('set-down');
    const down = say('ada', 'carry', 'set-down', crew);
    await sleep(LEAVE_AFTER_MS);
    await Promise.all([down, say('ada', 'carry', 'leave', crew), say('bo', 'carry', 'leave', crew)]);
    mark('all three answered');
    await sleep(6000);

    // each on its own way out, and where it then is, read twice at rest
    mark('each walks away');
    out.walked = Object.fromEntries(await Promise.all(Object.keys(AWAY).map(async (who) => [who, await say(who, 'walk', xz(AWAY[who]), '--wait')])));
    for (const round of [1, 2]) {
      await sleep(1500);
      for (const who of ['ada', 'bo']) { await say(who, 'look'); await say(who, 'object', bodies[who]); }
      await say('ada', 'object', out.flight);
      mark(`places read ${round}`);
    }
    out.ok = true;
  } catch (e) {
    out.ok = false; out.failed = e.message; log(`stopped: ${e.message}`);
    process.exitCode = up ? 1 : 4;
    if (page) await sleep(4000);
  } finally {
    if (page) writeFileSync(join(dir, 'page.json'), JSON.stringify(await page.evaluate(() => window.__flight ?? []).catch((e) => ({ failed: String(e) }))));
    await context?.close().catch((e) => log(`the film did not close: ${e.message}`));
    await browser?.close();
    out.filmEnd = Date.now(); save();
    for (const s of [...Object.values(seats), ...spare]) await s.stop();
    await god?.quit();
    save(); await world.stop();
  }
}

if (isMain(import.meta.url)) main().catch((e) => { console.error(`flight: ${e.stack ?? e.message}`); process.exitCode = 4; });
