#!/usr/bin/env node
// E305 (#5435): the first build on an empty world, in one command. A new world from the empty template
// (worlds/templates/empty, E105) on the old page served by the new engine; its creator pairs and, through the creator
// client (`souls-god.mjs batch`), places the two-bay row's plan (`mars:deck_row_2`, E301) and its parts lying on the
// ground, as God Mode does; six Souls, each with its own client, build it with the Soul client's ordinary commands
// (`walk`, `carry …`, `part …`, `act`), one script driving them all, in E302's order (#5432): the middle frame raised
// into its place and held, then the first; bay 1's four beams put in from its mouths; those holders let go; the third
// frame raised and held while bay 2's beams go in; ten 2x4s fed over the near beam; the four sheets (placed by the
// creator under their places once the 2x4s are in); the stair; then a Soul walks up onto the deck. Each frame is laid
// by the creator just before its raise (lying, the middle one covers the first one's place), as E302 conjures it.
// With --film, two viewers of the old page draw it on this machine's graphics card (headless Chromium, ANGLE): a fixed
// wide camera on both bays recorded uncut at real speed, and a closer one for named stills.
//
//   node tools/playtest/rack-bay/first-build.mjs [--dir <folder>] [--film]
//
// Everything the driver knows that the Souls' own `look` and each answer's `next` do not tell it is listed in
// `OUTSIDE` (E305.2) and written into the run's record, `<dir>/first-build.json`.
import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { isMain } from '../../lib/is-main.mjs';
import { REPO_ROOT } from '../../lib/paths.mjs';
import { pairSeat } from '../arena/new-engine/seat.mjs';
import { pairCreator } from './rack-bay.mjs';

export const TEMPLATE = 'worlds/templates/empty/genesis.json';
export const FACTS = 'worlds/templates/empty/facts.json';
export const PLAN = 'content/kinds/construction/deck_row_2.json';
/** The row's middle on the plain, metres (the entry point is 0,0). Runs 10 to 12 placed it: at z 10, frame 3's top raise
 *  station (z 16.6) was refused walk.no-ground-there, its nearest point 0.7 m short and out of the lifter's reach; nearer
 *  the entry, frame 1 lies by it, where the first-born Soul (which cannot walk) stands and blocks the way round its top. */
export const ROW = [4, 8.5];
/** Each place of the plan: its kind and its point, metres from the row's middle [x, z], read from the plan's entry. */
export function places(entry = JSON.parse(readFileSync(join(REPO_ROOT, PLAN), 'utf8'))) {
  return Object.fromEntries(Object.entries(entry.slots).map(([name, s]) => [name, { kind: s.kinds[0], at: [s.at_mm[0] / 1000, s.at_mm[2] / 1000] }]));
}
const P = places();
const named = (kind) => Object.keys(P).filter((n) => P[n].kind === kind);
/** Where the creator lays each loose part (E302's piles), metres from the row's middle: a low beam 2.4 m outside the row
 *  on its own side, a high one 3 m, level with its place; a 2x4 4.7 m east, level with its place; a sheet under its
 *  place; the flight 0.8 m west and 2.4 m south of its place. */
export function pileOf(name) {
  const [x, z] = P[name].at;
  if (/^beam_/.test(name)) return [Math.sign(x) * (/low/.test(name) ? 2.4 : 3), z];
  if (/^joist_/.test(name)) return [4.7, z];
  if (/^sheet_/.test(name)) return [0, z];
  if (name === 'stair') return [x - 0.8, z - 2.4];
  throw new Error(`no pile for ${name}`);
}
/** A frame lies with its foot this far off its place along the way it lies (E302's FOOT_OFF), m. */
const FOOT_OFF = 0.06;
/** A frame lying with its top toward −z (dir −1) or +z (dir 1): the creator lays a loose frame top along +x, and a turn
 *  about +y of 90000 millidegrees takes +x to −z. */
const lieYaw = (dir) => (dir < 0 ? 90000 : -90000);
/** How far beside a lying 12 ft frame's posts its raise crew stands (half its 1.219 m width and sim's carry::raise
 *  SIDE, 0.42 m), and its height, m: E302 walks the crew there from 0.8 m further out first. */
const BESIDE = 0.6095 + 0.42, HEIGHT = 3.658, WIDE = 0.8;
/** A beam's crew stands this far outside its place's line to put it in (E302's mouth), m. */
const MOUTH = 0.45;
/** A beam's carriers from its middle along it, m (E302's BEAM_END: inside its end grips, clear of the frames' holders). */
const BEAM_FROM = '0.76';
const SIX = ['ada', 'bo', 'cy', 'di', 'ed', 'fy'];
/** The wide camera (both bays, the piles and the crews, from the south-east) and the closer one on bay 1 from the
 *  north-east, the stair beyond it, for stills; the old page's eye and at, metres. */
export const CAMERAS = { wide: ['12.7,4.8,15.1', '4,1.1,8.5'], feed: ['8.6,2.3,10.2', '6,1.5,5.9'] };
/** E305.2: what the driver had to know from outside `look`, `next` and `try` (each answer's own words). */
export const OUTSIDE = [
  'where the creator lays each part (beams 2.4 and 3 m outside the row level with their places, 2x4s 4.7 m east, the flight 0.8 m west and 2.4 m south of its place): the plan names places, not piles',
  'that a loose frame must lie with its foot 0.06 m off its place and its top away from it to be raised into it (the creator\'s yaw for each), and that each frame is laid only just before its raise: lying, the middle frame covers the first frame\'s place',
  'where a frame\'s raise crew first stands (0.8 m further out beside the lying frame than its raise stations, so its walk to them is not stopped short), then `carry grip <frame> top|foot`',
  'which Souls form which crew, who offers (the offerer is the crew\'s front), and who stands off where while others build',
  'the order of the build (middle frame, first frame, bay 1\'s beams low before high, holders let go, third frame, bay 2\'s beams, holders let go, 2x4s, sheets, stair) and when a crew may let go (after the frame is braced)',
  'a beam\'s carriers stand 0.76 m from its middle (`carry grip … --from 0.76`), and its crew is walked to 0.45 m outside the place\'s line (`carry to <crew> x,z`) before the put',
  'a 2x4\'s first put is refused with where it would be fed from: the driver reads x and z out of the refusal\'s words and walks the crew there',
  'the sheets are placed by the creator under their places only once the 2x4s are in (lying there earlier they stand in the beam crews\' way)',
  'the flight is carried 0.8 m west of its place before its put',
  'a walk or a grip refused walk.no-ground-there goes to the nearest point the refusal names (the words, not a field): frame 3\'s top station (`carry grip <frame> top`, lying toward +z) has no ground under it; a step the world refuses for a moment (walk.stopped-short, spot-none-free, part.out-of-reach, edit.body-stale, part.held, part.not-held) is asked again; a grip whose walk ended short (`away_m`) is asked again',
];
/** Refusals the driver asks again, as a Soul's own agent does, a few seconds later. */
const AGAIN = /^(souls:crew-held-up|walk\.stopped-short|walk\.no-ground-there|spot-none-free|part\.out-of-reach|part\.grip-out-of-reach|edit\.body-stale|part\.held|part\.not-held|edit\.stale)$/;

/** The crew in a held-up refusal as the client writes it (daemon/refusal.mjs `readableDetail`): its name and id
 *  (`carry_activity 8 (<id>)`), or its id alone (the world's short form, `ab:8`, or the whole id). */
const CREW = String.raw`(?:\S+ \d+ \([0-9a-f]{32}-\d+\)|[0-9a-f]{32}-\d+|[0-9a-f]{2}:\d+)`;
const POINT = String.raw`-?\d+(?:\.\d+)?,-?\d+(?:\.\d+)?`;
const HELD_UP = new RegExp(`still held; next: carry to ${CREW} (${POINT})(?= or |, then on)`);
/** The first point, `x,z`, that a `souls:crew-held-up` refusal's `next` says to carry to, or null. */
export const heldUpNext = (detail) => HELD_UP.exec(String(detail ?? ''))?.[1] ?? null;

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const xz = ([x, z]) => `${(ROW[0] + x).toFixed(3)},${(ROW[1] + z).toFixed(3)}`;
const at3 = ([x, z]) => [ROW[0] + x, 0, ROW[1] + z];
const title = (name) => name.replaceAll('_', ' ');

/** The creator's first batch: the plan, the beams, the 2x4s and the flight, lying, titled as the Souls find them. */
export function partsBatch(ground) {
  const ops = [{ op: 'place', name: 1, kind: 'mars:deck_row_2', in: ground, at: at3([0, 0]), title: 'deck row' }];
  for (const n of [...named('mars:deck_beam'), ...named('mars:two_by_four'), 'stair']) ops.push({ op: 'place', name: ops.length + 1, kind: P[n].kind, in: ground, at: at3(pileOf(n)), title: title(n) });
  return ops;
}
/** A frame laid lying with its foot at its place, its top toward `dir`: the creator lays a loose frame by its middle,
 *  half its height from its foot (a first run laid its middle there: the raise was refused, its foot 1769 mm off). */
export const frameBatch = (ground, name, dir) => [{ op: 'place', name: 1, kind: P[name].kind, in: ground, at: at3([P[name].at[0], P[name].at[1] + dir * (FOOT_OFF + HEIGHT / 2)]), yaw: lieYaw(dir), title: title(name) }];
export const sheetsBatch = (ground) => named('mars:plywood_sheet').map((n, k) => ({ op: 'place', name: k + 1, kind: P[n].kind, in: ground, at: at3(pileOf(n)), title: title(n) }));

/** One driver over six seats: `step(who, ...words)` asks again on a passing refusal, throws on any other. */
function driver(seats, out, log) {
  const t0 = Date.now();
  const step = async (who, ...words) => {
    for (let k = 0; ; k++) {
      const at = (Date.now() - t0) / 1000, a = await seats[who].cli(...words);
      out.steps.push({ at, who, words, ok: !!a.ok, code: a.code ?? null, detail: String(a.detail ?? a.reason ?? '').slice(0, 300), ...(a.next ? { next: String(JSON.stringify(a.next)).slice(0, 200) } : {}) });
      log(`${at.toFixed(1)}s ${who}: ${words.join(' ')} -> ${a.ok ? 'ok' : `REFUSED ${a.code} ${String(a.detail ?? '').slice(0, 200)}`}`);
      if (a.ok && !(words[1] === 'grip' && a.away_m > 0.05)) return a;
      if (k >= 8 || (!a.ok && !AGAIN.test(a.code ?? ''))) throw Object.assign(new Error(`${who}: ${words.join(' ')} refused ${a.code}`), { answer: a });
      // a walk to a point with no ground (beside a lying frame's end) goes to the nearest point its refusal names
      const near = a.code === 'walk.no-ground-there' && /nearest point to stand on: x=(-?\d+) z=(-?\d+) mm/.exec(String(a.detail ?? ''));
      // (a grip's walk to a lying frame's top refused so: the Soul walks to that nearest point instead, beside the top)
      if (near) words = ['walk', `${(Number(near[1]) / 1000).toFixed(3)},${(Number(near[2]) / 1000).toFixed(3)}`, '--wait'];
      else if (a.code === 'walk.no-ground-there') throw Object.assign(new Error(`${who}: ${words.join(' ')} refused ${a.code}`), { answer: a });
      // a crew held up (one carrier off its place) does the `next` its refusal names, then is asked again
      const then = a.code === 'souls:crew-held-up' && heldUpNext(a.detail);
      if (then) await seats[who].cli('carry', 'to', words[2], then);
      out.again.push({ at, who, words, code: a.code ?? `away_m ${a.away_m}` });
      await sleep(near ? 0 : 2000);
    }
  };
  const all = (...steps) => Promise.all(steps.map((s) => step(...s)));
  return { step, all, t0 };
}

/** The build, E302's order on the two-bay row. `mark(name)` names a moment (a still on the film). */
export async function build({ step, all }, bodies, ids, { creator, ground, mark = async () => {}, seats, out, log = () => {} }) {

  const crew = async (a, b) => { const { crew: c } = await step(a, 'carry', 'offer', bodies[b]); await step(b, 'carry', 'accept', c); return c; };
  const row = ids['deck row'];
  const god = async (what, ops) => {
    let a;
    // a Soul passing where the part goes: the creator waits until it has moved (edit.would-bury's own fix)
    for (let i = 0; i < 10; i++) { a = await creator('batch', JSON.stringify(ops)); if (a.ok || a.code !== 'edit.would-bury') break; await sleep(2000); }
    log(`creator: ${what} -> ${a.ok ? 'ok' : `REFUSED ${a.code} ${a.detail ?? a.fix ?? ''}`}`);
    if (!a.ok) throw Object.assign(new Error(`creator: ${what} refused`), { answer: a });
  };
  const walks = (...to) => all(...to.map(([who, p]) => [who, 'walk', xz(p), '--wait']));
  // A frame laid lying at its place by the creator and raised into it by `lift` (beside its top) and `foot` (beside its
  // base), who hold it: from 0.8 m further out first, then to their stations by `carry grip`.
  const raise = async (name, dir, lift, foot) => {
    await god(`${name} laid lying`, frameBatch(ground, name, dir));
    const frame = ids[title(name)] = await idOf(seats[lift], title(name));
    const [fx, fz] = [P[name].at[0], P[name].at[1] + dir * FOOT_OFF], side = -dir;
    await walks([lift, [fx + side * (BESIDE + WIDE), fz + dir * HEIGHT]], [foot, [fx - side * (BESIDE + WIDE), fz]]);
    await all([lift, 'carry', 'grip', frame, 'top'], [foot, 'carry', 'grip', frame, 'foot']);
    const c = await crew(lift, foot);
    await step(lift, 'part', 'raise', c, frame, row, name);
    for (let i = 0; i < 120; i++) { const o = await seats[lift].cli('object', frame); if (/deck row|deck_row/.test(JSON.stringify(o.in ?? ''))) break; await sleep(500); }
    await sleep(1500); await mark(`${name}-raised-and-held`);
    return () => all([lift, 'carry', 'leave', c], [foot, 'carry', 'leave', c]);
  };
  // A bay's four beams by Ed and Fy, one crew: each from its pile to its mouth and put in, low before high.
  const beams = async (bay) => {
    const bc = await crew('ed', 'fy');
    for (const name of ['low_l', 'low_r', 'high_l', 'high_r'].map((s) => `beam_${bay}_${s}`)) {
      const beam = ids[title(name)], [px, pz] = P[name].at;
      await all(['ed', 'carry', 'grip', beam, 'front', '--from', BEAM_FROM], ['fy', 'carry', 'grip', beam, 'back', '--from', BEAM_FROM]);
      await step('ed', 'part', 'take', bc, beam);
      await step('ed', 'carry', 'to', bc, xz([px + Math.sign(px) * MOUTH, pz]));
      await step('ed', 'part', 'put', bc, row, name);
      await mark(`${name}-in`);
    }
    await all(['ed', 'carry', 'leave', bc], ['fy', 'carry', 'leave', bc]);
  };
  await mark('souls-at-the-site');
  // The middle frame, lying into bay 1, by Ada and Bo; then frame 1 by Cy and Di; bay 1's beams; both crews let go.
  const letMiddle = await raise('frame_2', -1, 'ada', 'bo');
  const letFirst = await raise('frame_1', -1, 'cy', 'di');
  await beams(1);
  await sleep(3000);
  await letMiddle(); await letFirst();
  await mark('bay-1-stands-unheld');
  // Bay 1's 2x4s, fed over the near beam from the east by Cy and Di, the others standing off west.
  const joists = async (bay) => {
    for (const name of named('mars:two_by_four').filter((n) => n.startsWith(`joist_${bay}_`))) {
      const j = ids[title(name)];
      await all(['cy', 'carry', 'grip', j, 'front'], ['di', 'carry', 'grip', j, 'back']);
      const c = await crew('cy', 'di');
      await step('cy', 'part', 'take', c, j);
      const ask = await seats.cy.cli('part', 'put', c, row, name);
      out.feeds.push({ name, ok: !!ask.ok, code: ask.code ?? null, detail: String(ask.detail ?? '').slice(0, 300), next: ask.next ?? null });
      if (!ask.ok) {
        const m = /fed with the crew's node at x=(-?\d+) z=(-?\d+) mm/.exec(String(ask.detail ?? ''));
        if (!m) throw Object.assign(new Error(`${name}: the put named no place to feed from`), { answer: ask });
        await step('cy', 'carry', 'to', c, `${(Number(m[1]) / 1000).toFixed(3)},${(Number(m[2]) / 1000).toFixed(3)}`);
        await step('cy', 'part', 'put', c, row, name);
      }
      await mark(`${name}-fed`);
      await all(['cy', 'carry', 'leave', c], ['di', 'carry', 'leave', c]);
    }
  };
  // A bay's sheets, laid by the creator under their places once its 2x4s are in, each put in by `a` and `b`.
  const sheets = async (bay, a, b) => {
    await god(`bay ${bay}'s sheets laid under their places`, sheetsBatch(ground).filter((o) => o.title.startsWith(`sheet ${bay} `)));
    for (const name of named('mars:plywood_sheet').filter((n) => n.startsWith(`sheet_${bay}_`))) {
      const s = ids[title(name)] = await idOf(seats[a], title(name));
      await all([a, 'carry', 'grip', s, 'back'], [b, 'carry', 'grip', s, 'front']);
      const c = await crew(a, b);
      await step(a, 'part', 'take', c, s);
      await step(a, 'part', 'put', c, row, name);
      await mark(`${name}-placed`);
      await all([a, 'carry', 'leave', c], [b, 'carry', 'leave', c]);
    }
  };
  await walks(['ada', [-5, -6]], ['bo', [-5, -4.8]], ['ed', [-6.2, -6]], ['fy', [-6.2, -4.8]]);
  await joists(1);
  await walks(['cy', [3.5, -4.5]], ['di', [3.5, -5.7]]);
  await sheets(1, 'ada', 'bo');
  // The flight, carried 0.8 m west of its place and put in. Runs 14 and 15: its front carrier never moved along z and
  // the carry broke off (souls:crew-held-up, then souls:carriers-apart), so a refused flight is let go where it is.
  const f = ids.stair;
  let sc = null;
  try {
    await all(['ada', 'carry', 'grip', f, 'back'], ['bo', 'carry', 'grip', f, 'front']);
    sc = await crew('ada', 'bo');
    await step('ada', 'part', 'take', sc, f);
    await step('ada', 'carry', 'to', sc, xz([P.stair.at[0] - 0.8, P.stair.at[1]]));
    await step('ada', 'part', 'put', sc, row, 'stair');
    await mark('stair-in');
    out.stair = 'in';
  } catch (e) { out.stair = { failed: e.message }; log(`the flight stopped: ${e.message}`); }
  if (sc) for (const who of ['ada', 'bo']) await seats[who].cli('carry', 'leave', sc);
  // Ada onto bay 1's deck: up the stair if it is in, else up the middle frame's ladder (its own `climb to` offer).
  if (out.stair === 'in') { await step('ada', 'act', ids['sheet 1 1'], '--wait'); await step('ada', 'act', ids['sheet 1 2'], '--wait'); }
  else {
    const o = await seats.ada.cli('object', ids['frame 2']);
    const offer = (o.offers ?? []).find((x) => /^climb to /.test(x.name ?? ''));
    out.climb = offer?.name ?? 'no climb offer';
    if (offer) await step('ada', 'object', ids['frame 2'], ...offer.name.split(' '));
    for (let i = 0; i < 90; i++) { const l = await seats.ada.cli('look'); if (l.room?.kind === 'eden:floor') { out.onDeck = l.room.name; break; } await sleep(500); }
  }
  await sleep(2500); await mark('bay-1-built-a-soul-on-its-deck');
  // Bay 2 on the standing middle frame: frame 3 raised and held by Cy and Di while Ed and Fy put its beams in; its
  // 2x4s fed; its sheets by Bo and Ed. A refusal here ends the run with bay 1 built (the refusal is in the record).
  try {
    await walks(['bo', [-5, -4.8]], ['ed', [3.6, -1]], ['fy', [3.6, -2.2]]);
    const letLast = await raise('frame_3', 1, 'cy', 'di');
    await beams(2);
    await sleep(3000);
    await letLast();
    await mark('bay-2-stands-unheld');
    await walks(['ed', [-6.2, -6]], ['fy', [-6.2, -4.8]]);
    await joists(2);
    await walks(['cy', [3.5, 4.5]], ['di', [3.5, 5.7]]);
    await sheets(2, 'bo', 'ed');
    await sleep(2000); await mark('two-bays-built');
    out.bays = 2;
  } catch (e) { out.bay2 = { failed: e.message, answer: e.answer ?? null }; out.bays = 1; log(`bay 2 stopped: ${e.message}`); }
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
  const out = { outside: OUTSIDE, steps: [], again: [], marks: [], feeds: [] };
  const save = () => writeFileSync(join(dir, 'first-build.json'), JSON.stringify(out, null, 1));
  // the template's genesis under its own name, so the world and its page are called the empty plain's
  copyFileSync(join(REPO_ROOT, TEMPLATE), join(dir, 'empty.json'));
  const { startOldPage } = await import('../arena/new-engine/old-page.mjs');
  const world = await startOldPage({ template: join(dir, 'empty.json'), dir: join(dir, 'world'), facts: join(REPO_ROOT, FACTS), history: false, log });
  const seats = {}, bodies = {}, views = {}, spare = [];
  let god = null, browser = null, stop = false, stills = null;
  try {
    god = await pairCreator({ world: world.world, worldDir: join(dir, 'world', 'world'), dir });
    let ground = null;
    for (let i = 0; i < 40 && !ground; i++) { ground = ((await god('describe')).nodes ?? []).find((n) => /ground/.test(n.kind ?? ''))?.id; if (!ground) await sleep(500); }
    const placed = await god('batch', JSON.stringify(partsBatch(ground)));
    out.placed = { ok: !!placed.ok, code: placed.code ?? null, detail: placed.detail ?? null }; save();
    log(`creator: the plan and its parts -> ${placed.ok ? 'ok' : `REFUSED ${placed.code} ${placed.detail}`}`);
    if (!placed.ok) throw new Error('the creator\'s batch was refused');
    // The six arrive one at a time, as strangers do, each walking off to its own spot south-west of the row before the
    // next arrives (born together, the first and third were refused every walk, spot-none-free).
    out.born = {};
    // Each owned by its own test person (not the creator's). A Soul refused its first walk is left where it stands and
    // another arrives in its place (E305.4: the first Soul born in an empty world was refused every walk).
    for (const [k, l] of SIX.entries()) {
      for (const label of [l, `${l}-two`]) {
        const seat = await pairSeat({ world: world.world, dir: join(dir, 'seats'), label, owner: `owner-${label}`, name: label[0].toUpperCase() + label.slice(1).replace('-two', ' Two') });
        const body = (await seat.join()).body;
        const w = await seat.cli('walk', xz([-7.5, -6 + 1.5 * k]), '--wait');
        out.arrivals = [...(out.arrivals ?? []), { who: label, body, ok: !!w.ok, code: w.code ?? null }];
        log(`${label}: body ${body} walked to its spot -> ${w.ok ? 'ok' : `REFUSED ${w.code}`}`); save();
        if (w.ok) { seats[l] = seat; bodies[l] = body; break; }
        spare.push(seat);
      }
      if (!seats[l]) throw new Error(`no Soul for ${l} could walk`);
    }
    const ids = {};
    for (const t of ['deck row', ...[...named('mars:deck_beam'), ...named('mars:two_by_four'), 'stair'].map(title)]) ids[t] = await idOf(seats.ada, t);
    out.ids = ids; out.bodies = bodies;
    save();
    let mark = async (name) => { out.marks.push({ name, at: Date.now() }); save(); };
    if (argv.includes('--film')) {
      const { resolvePlaywright, browsersPath, launchArgs } = await import('../lib/platform.mjs');
      browsersPath();
      const { chromium } = resolvePlaywright();
      browser = await chromium.launch({ headless: true, args: launchArgs().args });
      // #5659: one world, drawn by two pages at once. Both builds' scripts are in the served folder (their names are their
      // contents), so only the first document differs.
      const before = process.env.FILM_BEFORE ? readFileSync(join(process.env.FILM_BEFORE, 'index.html'), 'utf8') : null;
      for (const [k, [eye, at], old] of Object.entries(CAMERAS).flatMap(([n, c]) => (before ? [[n, c, false], [`${n}-before`, c, true]] : [[n, c, false]]))) {
        mkdirSync(join(dir, k), { recursive: true });
        const context = await browser.newContext({ viewport: { width: 1280, height: 720 }, recordVideo: { dir: join(dir, k), size: { width: 1280, height: 720 } } });
        if (old) await context.route('**/*', (r) => (r.request().resourceType() === 'document' ? r.fulfill({ status: 200, contentType: 'text/html; charset=utf-8', body: before }) : r.continue()));
        const page = await context.newPage(), url = new URL(world.page);
        url.searchParams.set('hour', '12:00'); url.searchParams.set('eye', eye); url.searchParams.set('at', at);
        out[`filmStart_${k}`] = Date.now();
        await page.goto(url.href);
        views[k] = { context, page };
        out.scripts = { ...out.scripts, [k]: await page.evaluate(() => [...document.scripts].map((s) => s.src.split('/').at(-1)).filter(Boolean)) };
      }
      for (const v of Object.values(views)) await v.page.waitForFunction(() => !!window.__soulsEntity?.camera, null, { timeout: 180_000 });
      await sleep(8000);
      out.renderer = await views.wide.page.evaluate(() => { const g = window.__soulsEntity.renderer.getContext(); const d = g.getExtension('WEBGL_debug_renderer_info'); return d ? g.getParameter(d.UNMASKED_RENDERER_WEBGL) : null; });
      log(`renderer: ${out.renderer}`);
      const quiet = before || process.env.FILM_NO_STILLS === '1';
      const shoot = async (name) => { if (quiet) return; for (const [k, v] of Object.entries(views)) await v.page.screenshot({ path: join(dir, k, `${name}-${((Date.now() - out[`filmStart_${k}`]) / 1000).toFixed(1)}s.png`) }).catch(() => {}); };
      mark = async (name) => { out.marks.push({ name, at: Date.now(), filmS: (Date.now() - out.filmStart_wide) / 1000 }); save(); await shoot(name); };
      // a still of the wide view every 5 s, for the judge to pick frames between the named moments
      if (!quiet) stills = (async () => { let i = 0; while (!stop) { await views.wide.page.screenshot({ path: join(dir, 'wide', `t${String(i++).padStart(3, '0')}-${((Date.now() - out.filmStart_wide) / 1000).toFixed(1)}s.png`) }).catch(() => {}); await sleep(5000); } })();
      await mark('before');
    }
    const d = driver(seats, out, log);
    try { await build(d, bodies, ids, { creator: god, ground, mark, seats, out, log }); out.ok = true; } catch (e) { out.ok = false; out.failed = e.message; out.failedAnswer = e.answer ?? null; log(`stopped: ${e.message}`); }
    out.ms = Date.now() - d.t0; save();
    await sleep(4000);
    log(out.ok ? `built: ${out.steps.length} commands, ${out.again.length} asked again, ${(out.ms / 1000).toFixed(0)} s` : `stopped after ${(out.ms / 1000).toFixed(0)} s`);
  } finally {
    stop = true; await stills;
    for (const v of Object.values(views)) await v.context.close().catch(() => {});
    await browser?.close();
    for (const s of [...Object.values(seats), ...spare]) await s.stop();
    await god?.quit();
    save(); await world.stop();
  }
}

if (isMain(import.meta.url)) main().catch((e) => { console.error(`first-build: ${e.stack ?? e.message}`); process.exit(1); });
