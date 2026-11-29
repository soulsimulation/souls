#!/usr/bin/env node
// E305 (#5435): the first build on an empty world, in one command. A new world from the empty template
// (worlds/templates/empty, E105) on the old page served by the new engine; its creator pairs and, through the creator
// client (`souls-god.mjs batch`), places the deck bay's plan (`mars:deck_bay`) and its parts lying on the ground; six
// Souls, each with its own client, build the bay with the Soul client's ordinary commands (`walk`, `carry …`,
// `part …`, `act`), one script driving them all, in E302's order (#5432): both frames raised into their places and
// held, the four beams put in from the bay's mouths, the holders let go, five 2x4s fed over the near beam, the two
// sheets (placed by the creator under their places once the 2x4s are in), the stair; then a Soul walks up onto the
// deck. With --film, two viewers of the old page draw it on this machine's graphics card (headless Chromium, ANGLE):
// a fixed wide camera recorded uncut at real speed, and a closer one for named stills.
//
//   node tools/playtest/rack-bay/first-build.mjs [--dir <folder>] [--film]
//
// Everything the driver knows that the Souls' own `look` and each answer's `next` do not tell it is listed in
// `OUTSIDE` (E305.2) and printed into the run's record, `<dir>/first-build.json`.
import { copyFileSync, mkdirSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { isMain } from '../../lib/is-main.mjs';
import { REPO_ROOT } from '../../lib/paths.mjs';
import { pairSeat } from '../arena/new-engine/seat.mjs';
import { pairCreator } from './rack-bay.mjs';

export const TEMPLATE = 'worlds/templates/empty/genesis.json';
export const FACTS = 'worlds/templates/empty/facts.json';
/** The bay's middle on the plain, metres (the entry point is 0,0). */
export const BAY = [0, 10];
/** deck_bay's places, from its entry (content/kinds/construction/deck_bay.json), metres from the bay's middle: x, z. */
export const PLACE = {
  upright_a: [0, -1.448], upright_b: [0, 1.448],
  beam_low_l: [-0.572, 0], beam_low_r: [0.572, 0], beam_high_l: [-0.572, 0], beam_high_r: [0.572, 0],
  j1: [0, -1.172], j2: [0, -0.572], j3: [0, -0.002], j4: [0, 0.578], j5: [0, 1.178],
  s1: [0, -0.612], s2: [0, 0.607], stair: [-2.164, -0.717],
};
/** Where the creator lays each loose part (E302's piles, #5432), metres from the bay's middle. A frame lies with its foot
 *  0.06 m off its place along the way it lies, its top away from the bay (yaw, millidegrees: the creator lays a loose
 *  frame top along +x; 90000 turns that toward −z). */
export const PILE = {
  frames: [['frame a', 'upright_a', [0, -1.508], 90000], ['frame b', 'upright_b', [0, 1.508], -90000]],
  beams: [['beam low l', 'beam_low_l', [-2.4, 0]], ['beam low r', 'beam_low_r', [2.4, 0]], ['beam high l', 'beam_high_l', [-3, 0]], ['beam high r', 'beam_high_r', [3, 0]]],
  joists: ['j1', 'j2', 'j3', 'j4', 'j5'].map((j) => [`2x4 ${j}`, j, [4.7, PLACE[j][1]]]),
  sheets: [['sheet s1', 's1', [0, PLACE.s1[1]]], ['sheet s2', 's2', [0, PLACE.s2[1]]]],
  stair: ['stair flight', 'stair', [PLACE.stair[0] - 0.8, PLACE.stair[1] - 2.4]],
};
/** A beam's crew stands this far outside its place's line to put it in (E302's mouth), m. */
const MOUTH = 0.45;
/** A beam's carriers from its middle along it, m (E302's BEAM_END: inside its end grips, clear of the frames' holders). */
const BEAM_FROM = '0.76';
const SIX = ['ada', 'bo', 'cy', 'di', 'ed', 'fy'];
/** The wide camera (both frames, the piles and the crews) and the closer one for stills; the old page's eye and at. */
export const CAMERAS = { wide: ['8.5,6.5,22', '0.6,1.1,9.6'], close: ['5.2,3.4,15.2', '-0.2,1.3,9.8'] };
/** E305.2: what the driver had to know from outside `look`, `next` and `try` (each answer's own words). */
export const OUTSIDE = [
  'where the creator lays each part (piles 2.4 and 3 m beside the bay for the beams, 4.7 m east for the 2x4s, the flight 2.4 m south of its place): the plan names places, not piles',
  'that a loose frame must lie with its foot at its place and its top away from the bay to be raised into it (the creator\'s yaw for each)',
  'which Souls form which crew, and who offers (the offerer is the crew\'s front)',
  'the order of the build (frames raised and held, then beams low before high, then the holders let go, then 2x4s, sheets, stair) and when a crew may let go',
  'a beam\'s carriers stand 0.76 m from its middle (`carry grip … --from 0.76`), and its crew is walked to 0.45 m outside the place\'s line (`carry to <crew> x,z`) before the put',
  'a 2x4\'s first put is refused with where it would be fed from: the driver reads x and z out of the refusal\'s words and walks the crew there',
  'the sheets are placed by the creator under their places only once the 2x4s are in (lying there earlier they stand in the beam crews\' way)',
  'the flight is carried 0.8 m west of its place before its put',
  'where the Souls who are not building stand off, clear of the crews (west of the bay, or south-east)',
  'a step the world refuses for a moment (walk.stopped-short, part.out-of-reach, edit.body-stale, part.held, part.not-held) is asked again; a grip whose walk ended short (`away_m`) is asked again',
];
/** Refusals the driver asks again, as a Soul's own agent does, a few seconds later. */
const AGAIN = /^(walk\.stopped-short|part\.out-of-reach|part\.grip-out-of-reach|edit\.body-stale|part\.held|part\.not-held|edit\.stale)$/;

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const xz = ([x, z]) => `${(BAY[0] + x).toFixed(3)},${(BAY[1] + z).toFixed(3)}`;

/** The creator's batch: the plan, then each loose part lying, titled as the Souls find it. */
export function partsBatch(ground) {
  const at = ([x, z]) => [BAY[0] + x, 0, BAY[1] + z];
  let n = 1;
  const ops = [{ op: 'place', name: n, kind: 'mars:deck_bay', in: ground, at: at([0, 0]), title: 'deck bay' }];
  for (const [title, , p, yaw] of PILE.frames) ops.push({ op: 'place', name: ++n, kind: 'mars:rack_upright_12ft', in: ground, at: at(p), yaw, title });
  for (const [title, , p] of PILE.beams) ops.push({ op: 'place', name: ++n, kind: 'mars:deck_beam', in: ground, at: at(p), title });
  for (const [title, , p] of PILE.joists) ops.push({ op: 'place', name: ++n, kind: 'mars:two_by_four', in: ground, at: at(p), title });
  ops.push({ op: 'place', name: ++n, kind: 'mars:stair_flight', in: ground, at: at(PILE.stair[2]), title: PILE.stair[0] });
  return ops;
}
export const sheetsBatch = (ground) => PILE.sheets.map(([title, , [x, z]], k) => ({ op: 'place', name: k + 1, kind: 'mars:plywood_sheet', in: ground, at: [BAY[0] + x, 0, BAY[1] + z], title }));

/** One driver over six seats: `step(who, ...words)` asks again on a passing refusal, throws on any other. */
function driver(seats, out, log) {
  const t0 = Date.now();
  const step = async (who, ...words) => {
    for (let k = 0; ; k++) {
      const at = (Date.now() - t0) / 1000, a = await seats[who].cli(...words);
      out.steps.push({ at, who, words, ok: !!a.ok, code: a.code ?? null, detail: String(a.detail ?? a.reason ?? '').slice(0, 300), ...(a.next ? { next: String(JSON.stringify(a.next)).slice(0, 200) } : {}) });
      log(`${at.toFixed(1)}s ${who}: ${words.join(' ')} -> ${a.ok ? 'ok' : `REFUSED ${a.code} ${String(a.detail ?? '').slice(0, 160)}`}`);
      if (a.ok && !(words[1] === 'grip' && a.away_m > 0.05)) return a;
      if (k >= 8 || (!a.ok && !AGAIN.test(a.code ?? ''))) throw Object.assign(new Error(`${who}: ${words.join(' ')} refused ${a.code}`), { answer: a });
      out.again.push({ at, who, words, code: a.code ?? `away_m ${a.away_m}` });
      await sleep(2000);
    }
  };
  const all = (...steps) => Promise.all(steps.map((s) => step(...s)));
  return { step, all, t0 };
}

/** The build, E302's order on one bay. `ids` by title; `mark(name)` names a moment (a still on the film). */
export async function build({ step, all }, bodies, ids, { creator, ground, mark = async () => {}, seats }) {
  const crew = async (a, b) => { const { crew: c } = await step(a, 'carry', 'offer', bodies[b]); await step(b, 'carry', 'accept', c); return c; };
  const bay = ids['deck bay'];
  // Each Soul to its own spot south-west of the bay.
  await all(...SIX.map((s, k) => [s, 'walk', xz([-5, -6 + 1.2 * k]), '--wait']));
  await mark('souls-at-the-site');
  // Both frames raised into their places and held: Ada lifts frame a, Bo foots it; Cy and Di frame b.
  const holds = [];
  for (const [[title, place], [lift, foot]] of PILE.frames.map((f, k) => [f, [['ada', 'bo'], ['cy', 'di']][k]])) {
    const frame = ids[title];
    await all([lift, 'carry', 'grip', frame, 'top'], [foot, 'carry', 'grip', frame, 'foot']);
    const c = await crew(lift, foot);
    await step(lift, 'part', 'raise', c, frame, bay, place);
    for (let i = 0; i < 80; i++) { const o = await seats[lift].cli('object', frame); if (String(o.in ?? '').startsWith(bay)) break; await sleep(500); }
    holds.push([c, lift, foot]);
    await mark(`${title.replace(' ', '-')}-raised-and-held`);
  }
  // The four beams by Ed and Fy, one crew, each from its pile to its mouth and put in: low before high.
  const bc = await crew('ed', 'fy');
  for (const [title, place] of PILE.beams) {
    const beam = ids[title], [px, pz] = PLACE[place], side = Math.sign(px);
    await all(['ed', 'carry', 'grip', beam, 'front', '--from', BEAM_FROM], ['fy', 'carry', 'grip', beam, 'back', '--from', BEAM_FROM]);
    await step('ed', 'part', 'take', bc, beam);
    await step('ed', 'carry', 'to', bc, xz([px + side * MOUTH, pz]));
    await step('ed', 'part', 'put', bc, bay, place);
    await mark(`${title.replaceAll(' ', '-')}-in`);
  }
  await all(['ed', 'carry', 'leave', bc], ['fy', 'carry', 'leave', bc]);
  // The bay stands braced: its holders let go.
  for (const [c, a, b] of holds) await all([a, 'carry', 'leave', c], [b, 'carry', 'leave', c]);
  await sleep(3000); await mark('frame-and-beams-stand-unheld');
  // The others stand off west; Cy and Di feed each 2x4 over the near beam from the east.
  await all(['ada', 'walk', xz([-5, -6]), '--wait'], ['bo', 'walk', xz([-5, -4.8]), '--wait'], ['ed', 'walk', xz([-6.2, -6]), '--wait'], ['fy', 'walk', xz([-6.2, -4.8]), '--wait']);
  for (const [title, place] of PILE.joists) {
    const j = ids[title];
    await all(['cy', 'carry', 'grip', j, 'front'], ['di', 'carry', 'grip', j, 'back']);
    const c = await crew('cy', 'di');
    await step('cy', 'part', 'take', c, j);
    const ask = await seats.cy.cli('part', 'put', c, bay, place);
    const m = /fed with the crew's node at x=(-?\d+) z=(-?\d+) mm/.exec(String(ask.detail ?? ''));
    if (!ask.ok) {
      if (!m) throw Object.assign(new Error(`${place}: the put named no place to feed from`), { answer: ask });
      await step('cy', 'carry', 'to', c, `${(Number(m[1]) / 1000).toFixed(3)},${(Number(m[2]) / 1000).toFixed(3)}`);
      await step('cy', 'part', 'put', c, bay, place);
    }
    await mark(`${place}-fed`);
    await all(['cy', 'carry', 'leave', c], ['di', 'carry', 'leave', c]);
  }
  await all(['cy', 'walk', xz([3.5, 4.5]), '--wait'], ['di', 'walk', xz([3.5, 5.7]), '--wait']);
  // The creator places the two sheets lying under their places; Ada and Bo put each in.
  const placed = await creator('batch', JSON.stringify(sheetsBatch(ground)));
  if (!placed.ok) throw Object.assign(new Error('the sheets were not placed'), { answer: placed });
  for (const [title, place] of PILE.sheets) {
    const s = await idOf(seats.ada, title);
    ids[title] = s;
    await all(['ada', 'carry', 'grip', s, 'back'], ['bo', 'carry', 'grip', s, 'front']);
    const c = await crew('ada', 'bo');
    await step('ada', 'part', 'take', c, s);
    await step('ada', 'part', 'put', c, bay, place);
    await mark(`${title.replace(' ', '-')}-placed`);
    await all(['ada', 'carry', 'leave', c], ['bo', 'carry', 'leave', c]);
  }
  // The flight, carried 0.8 m west of its place and put in.
  const f = ids[PILE.stair[0]];
  await all(['ada', 'carry', 'grip', f, 'back'], ['bo', 'carry', 'grip', f, 'front']);
  const sc = await crew('ada', 'bo');
  await step('ada', 'part', 'take', sc, f);
  await step('ada', 'carry', 'to', sc, xz([PLACE.stair[0] - 0.8, PLACE.stair[1]]));
  await step('ada', 'part', 'put', sc, bay, 'stair');
  await all(['ada', 'carry', 'leave', sc], ['bo', 'carry', 'leave', sc]);
  await mark('stair-in');
  // Ada walks up the stair onto the deck and across it.
  await step('ada', 'act', ids['sheet s1'], '--wait');
  await mark('a-soul-on-the-deck');
  await step('ada', 'act', ids['sheet s2'], '--wait');
  await sleep(2000); await mark('finished-building-a-soul-on-the-deck');
}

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

async function main() {
  const argv = process.argv.slice(2), opt = (k, d) => { const i = argv.indexOf(`--${k}`); return i >= 0 ? argv[i + 1] : d; };
  const stamp = new Date().toISOString().replace(/[-:]/g, '').replace(/\..*/, '');
  const dir = resolve(opt('dir', join(REPO_ROOT, '.local/first-build', stamp)));
  mkdirSync(dir, { recursive: true });
  const log = (s) => console.error(`first-build: ${s}`);
  const out = { outside: OUTSIDE, steps: [], again: [], marks: [] };
  const save = () => writeFileSync(join(dir, 'first-build.json'), JSON.stringify(out, null, 1));
  // the template's genesis under its own name, so the world and its page are called the empty plain's
  copyFileSync(join(REPO_ROOT, TEMPLATE), join(dir, 'empty.json'));
  const { startOldPage } = await import('../arena/new-engine/old-page.mjs');
  const world = await startOldPage({ template: join(dir, 'empty.json'), dir: join(dir, 'world'), facts: join(REPO_ROOT, FACTS), history: false, log });
  const seats = {}, bodies = {}, views = {};
  let god = null, browser = null, stop = false, stills = null;
  try {
    god = await pairCreator({ world: world.world, worldDir: join(dir, 'world', 'world'), dir });
    let ground = null;
    for (let i = 0; i < 40 && !ground; i++) { ground = ((await god('describe')).nodes ?? []).find((n) => /ground/.test(n.kind ?? ''))?.id; if (!ground) await sleep(500); }
    const placed = await god('batch', JSON.stringify(partsBatch(ground)));
    out.placed = { ok: !!placed.ok, code: placed.code ?? null, detail: placed.detail ?? null }; save();
    log(`creator: the plan and its parts -> ${placed.ok ? 'ok' : `REFUSED ${placed.code} ${placed.detail}`}`);
    if (!placed.ok) throw new Error('the creator\'s batch was refused');
    for (const l of SIX) {
      seats[l] = await pairSeat({ world: world.world, dir: join(dir, 'seats'), label: l, name: l[0].toUpperCase() + l.slice(1) });
      bodies[l] = (await seats[l].join()).body;
    }
    const ids = {};
    for (const t of ['deck bay', ...PILE.frames.map((f) => f[0]), ...PILE.beams.map((b) => b[0]), ...PILE.joists.map((j) => j[0]), PILE.stair[0]]) ids[t] = await idOf(seats.ada, t);
    out.ids = ids; out.bodies = bodies; save();
    let mark = async (name) => { out.marks.push({ name, at: Date.now() }); save(); };
    if (argv.includes('--film')) {
      const { resolvePlaywright, browsersPath, launchArgs } = await import('../lib/platform.mjs');
      browsersPath();
      const { chromium } = resolvePlaywright();
      browser = await chromium.launch({ headless: true, args: launchArgs().args });
      for (const [k, [eye, at]] of Object.entries(CAMERAS)) {
        mkdirSync(join(dir, k), { recursive: true });
        const context = await browser.newContext({ viewport: { width: 1280, height: 720 }, ...(k === 'wide' ? { recordVideo: { dir: join(dir, k), size: { width: 1280, height: 720 } } } : {}) });
        const page = await context.newPage(), url = new URL(world.page);
        url.searchParams.set('hour', '12:00'); url.searchParams.set('eye', eye); url.searchParams.set('at', at);
        out[`filmStart_${k}`] = Date.now();
        await page.goto(url.href);
        views[k] = { context, page };
      }
      for (const v of Object.values(views)) await v.page.waitForFunction(() => !!window.__soulsEntity?.camera, null, { timeout: 180_000 });
      await sleep(8000);
      out.renderer = await views.wide.page.evaluate(() => { const g = window.__soulsEntity.renderer.getContext(); const d = g.getExtension('WEBGL_debug_renderer_info'); return d ? g.getParameter(d.UNMASKED_RENDERER_WEBGL) : null; });
      log(`renderer: ${out.renderer}`);
      const shoot = async (name) => { for (const [k, v] of Object.entries(views)) await v.page.screenshot({ path: join(dir, k, `${name}-${((Date.now() - out[`filmStart_${k}`]) / 1000).toFixed(1)}s.png`) }).catch(() => {}); };
      mark = async (name) => { out.marks.push({ name, at: Date.now(), filmS: (Date.now() - out.filmStart_wide) / 1000 }); save(); await shoot(name); };
      // a still of the wide view every 5 s, for the judge to pick frames between the named moments
      stills = (async () => { let i = 0; while (!stop) { await views.wide.page.screenshot({ path: join(dir, 'wide', `t${String(i++).padStart(3, '0')}-${((Date.now() - out.filmStart_wide) / 1000).toFixed(1)}s.png`) }).catch(() => {}); await sleep(5000); } })();
      await mark('before');
    }
    const d = driver(seats, out, log);
    try { await build(d, bodies, ids, { creator: god, ground, mark, seats }); out.ok = true; } catch (e) { out.ok = false; out.failed = e.message; out.failedAnswer = e.answer ?? null; log(`stopped: ${e.message}`); }
    out.ms = Date.now() - d.t0; save();
    await sleep(4000);
    log(out.ok ? `built: ${out.steps.length} commands, ${out.again.length} asked again, ${(out.ms / 1000).toFixed(0)} s` : `stopped after ${(out.ms / 1000).toFixed(0)} s`);
  } finally {
    stop = true; await stills;
    for (const v of Object.values(views)) await v.context.close().catch(() => {});
    await browser?.close();
    for (const s of Object.values(seats)) await s.stop();
    await god?.quit();
    save(); await world.stop();
  }
}

if (isMain(import.meta.url)) main().catch((e) => { console.error(`first-build: ${e.stack ?? e.message}`); process.exit(1); });
