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
// answered, and its answer, and every place read), page.json (what the page drew, frame by frame), film/*.webm, and the
// world and the Souls' own files. It exits 0 when it has filmed to its end, 4 when it stopped before its set-down was
// taken (its setup failed), 5 when after that a Soul may not have got away, or that could not be read.
//
// A refused step: the refusal's own `next` is done once, exactly as it is given and by the Soul it names, its answer
// waited for and the places read, and the step is asked once more. Refused again, or with no such `next`, the run stops.
// The two leaves sent while the flight comes down, and a set-down refused after they were sent, are never asked again.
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
/** How far from the point it was sent to a Soul may be and be there, and how far it must get away to have left, m. */
export const THERE_M = 0.1, AWAY_M = 0.9;
/** The crew's front is the Soul who offers it, its back the one who accepts. */
const ROLE = { front: 'ada', back: 'bo' };

/** What a refusal itself says to do next, as the Soul who does it and its command, or null: the point the world names
 *  for the crew's front or back (`next: stand at (x, z) mm`, which the client gives the front as `walk x,z --wait`);
 *  else the command the client gives (`try`); else the one in the refusal's words, in backticks or `carry to`. */
export function nextOf(who, a) {
  const said = String(a.detail ?? ''), stand = /^the (front|back) stands .*next: stand at \((-?\d+), (-?\d+)\) mm/.exec(said);
  if (stand) return { who: ROLE[stand[1]], words: ['walk', `${Number(stand[2]) / 1000},${Number(stand[3]) / 1000}`, '--wait'] };
  if (typeof a.try === 'string') return { who, words: a.try.split(' ') };
  const given = /`([^`]+)`/.exec(said.split('next:')[1] ?? '') ?? /`([^`]+)`/.exec(String(a.next ?? ''));
  if (given) return { who, words: given[1].split(' ') };
  const to = /next: carry to (?:\S+ \d+ \(([0-9a-f]{32}-\d+)\)|([0-9a-f]{32}-\d+)) (-?\d+(?:\.\d+)?,-?\d+(?:\.\d+)?)/.exec(said);
  return to ? { who, words: ['carry', 'to', to[1] ?? to[2], to[3]] } : null;
}
/** The point a walk's words name, metres, or null. */
const pointOf = (words) => (words[0] === 'walk' && /^-?[\d.]+,-?[\d.]+$/.test(words[1] ?? '') ? words[1].split(',').map(Number) : null);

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
  const out = { camera, eye: CAMERAS[camera], from: FROM, to: TO, leaveAfterMs: LEAVE_AFTER_MS, commands: [], followed: [], places: [], marks: [], arrivals: [] };
  const save = () => writeFileSync(join(dir, 'flight.json'), JSON.stringify(out, null, 1));
  const mark = (name) => { out.marks.push({ name, at: Date.now() }); log(name); save(); };
  const seats = {}, bodies = {}, spare = [];
  let god = null, browser = null, context = null, page = null, ground = null, lowering = false;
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
  /** Where both Souls and the flight are, as the creator's own copy has them, brought current for each read: the frame
   *  each is in and its place in it, metres. Read twice, a second apart; `still` when the two agree. It does not say
   *  what moved anything. */
  const places = async (why) => {
    const read = async () => {
      const nodes = (await god('describe')).nodes ?? [];
      return Object.fromEntries(Object.entries({ ...bodies, flight: out.flight }).map(([k, id]) => { const n = nodes.find((x) => x.id === id); return [k, n ? { parent: n.parent ?? null, at: n.at ?? null } : null]; }));
    };
    const first = await read();
    await sleep(1000);
    const second = await read(), still = JSON.stringify(first) === JSON.stringify(second);
    out.places.push({ why, at: Date.now(), still, first, second }); save();
    log(`places (${why}): ${still ? 'still' : 'NOT STILL'} ${JSON.stringify(second)}`);
    return { still, now: second };
  };
  /** How far a Soul (or the flight) is from a point of the ground, m; null when it is not on the ground or not read. */
  const off = (p, k, [x, z]) => (p.still && p.now[k]?.parent === ground && Array.isArray(p.now[k].at) ? Math.hypot(p.now[k].at[0] - x, p.now[k].at[2] - z) : null);
  const refused = (who, words, a) => new Error(`${who}: ${words.join(' ')} refused ${a.code ?? 'with no code'}: ${String(a.detail ?? '').slice(0, 200)}`);
  /** Does a refusal's own `next` once (above); throws when it has none, or it is refused, or its walk did not get there. */
  const follow = async (who, words, a) => {
    const next = nextOf(who, a);
    out.followed.push({ at: Date.now(), who, words, refused: { code: a.code ?? null, detail: a.detail ?? null, try: a.try ?? null }, next });
    if (!next) throw refused(who, words, a);
    const b = await say(next.who, ...next.words);
    const there = await places(`after ${next.who}: ${next.words.join(' ')}`);
    if (!b.ok) throw refused(next.who, next.words, b);
    const point = pointOf(next.words), d = point && off(there, next.who, point);
    if (point && (d === null || d > THERE_M)) throw new Error(`${next.who} is ${d === null ? 'not read at rest on the ground' : `${d.toFixed(3)} m from`} ${point.join(',')} after ${next.words.join(' ')}`);
  };
  /** One command; refused, its `next` is done once and it is asked once more. */
  const step = async (who, ...words) => {
    const a = await say(who, ...words);
    if (a.ok) return a;
    await follow(who, words, a);
    const again = await say(who, ...words);
    if (!again.ok) throw refused(who, words, again);
    return again;
  };
  copyFileSync(join(REPO_ROOT, TEMPLATE), join(dir, 'empty.json'));
  const { startOldPage } = await import('../arena/new-engine/old-page.mjs');
  const world = await startOldPage({ template: join(dir, 'empty.json'), dir: join(dir, 'world'), facts: join(REPO_ROOT, FACTS), history: false, log });
  try {
    god = await pairCreator({ world: world.world, worldDir: join(dir, 'world', 'world'), dir });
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
    // the place reader's known case, before its answers are used: the flight is where the creator placed it, at rest
    const known = off(await places('the known case: the flight as placed'), 'flight', FROM);
    if (known === null || known > 0.001) throw new Error(`the place reader does not have the flight where it was placed: ${known} m off`);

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

    // Bo to the far end first, so that he does not pass Ada at the near one
    await step('bo', 'carry', 'grip', out.flight, 'front');
    await places('bo at the far end');
    await step('ada', 'carry', 'grip', out.flight, 'back');
    await places('ada at the near end');
    const { crew } = await step('ada', 'carry', 'offer', bodies.bo);
    out.crew = crew;
    await step('bo', 'carry', 'accept', crew);
    await step('ada', 'part', 'take', crew, out.flight);
    mark('the flight is up');
    await sleep(1500);
    out.carried = await step('ada', 'carry', 'to', crew, xz(TO));
    await sleep(2500);

    // the set-down, then both leaves while the flight comes down; each answer comes when the world gives it. A set-down
    // refused before the leaves are sent is a refused step; from then on nothing is asked again.
    for (let k = 0; !lowering; k++) {
      mark('set-down');
      const down = say('ada', 'carry', 'set-down', crew), early = await Promise.race([down, sleep(LEAVE_AFTER_MS).then(() => null)]);
      if (early && !early.ok) {
        if (k) throw refused('ada', ['carry', 'set-down', crew], early);
        await follow('ada', ['carry', 'set-down', crew], early);
        continue;
      }
      lowering = true;
      await Promise.all([down, say('ada', 'carry', 'leave', crew), say('bo', 'carry', 'leave', crew)]);
    }
    mark('all three answered');
    await sleep(6000);

    // each on its own way out, one after the other, and how far it then is from where it stood, both read at rest
    const stood = await places('before each walks away');
    out.away = {};
    for (const who of Object.keys(AWAY)) {
      mark(`${who} walks away`);
      const a = await step(who, 'walk', xz(AWAY[who]), '--wait');
      const from = stood.now[who]?.at, d = stood.still && from ? off(await places(`after ${who} walked away`), who, [from[0], from[2]]) : null;
      out.away[who] = { answered: a.phase ?? null, awayM: a.away_m ?? null, movedM: d };
      save();
      if (a.phase !== 'done' || d === null || d < AWAY_M) throw new Error(`${who} may not have got away: answered ${a.phase}, ${d} m from where it stood`);
    }
    out.ok = true;
  } catch (e) {
    out.ok = false; out.failed = e.message; log(`stopped: ${e.message}`);
    process.exitCode = lowering ? 5 : 4;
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

if (isMain(import.meta.url)) main().catch((e) => { console.error(`flight: ${e.stack ?? e.message}`); process.exitCode ??= 4; });
