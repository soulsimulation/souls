#!/usr/bin/env node
// The plan generator (End goal E301, #5431; design E101, #5415): a plan entry for a row of deck bays, from numbers.
//
//   node tools/entry/plan.mjs                 (re)write the library's plans: mars:deck_row_2, mars:deck_row_3, and the
//                                             ground marks of every plan in content/kinds/construction
//   node tools/entry/plan.mjs --check         say whether those files are as this writes them; exit 1 if not
//   node tools/entry/plan.mjs --bays <n> [--deck-mm <mm>] [--stair <bay>:<l|r> | --stair none] [--kind <ns:name>]
//                                             print one row's entry
//   Add --joined --kind <creator:name> to admit a build activity under a kind in your own namespace.
//
// A row of n bays has n + 1 frames: each bay's beams meet the frame before it at its front seats and the frame after it
// at its back seats, so a frame between two bays is one place that both bays' beams join. Each bay has a low and a high
// beam on each side, five 2x4 joists across its high beams and two sheets on the joists; the stair is one flight hooked
// on one high beam. The two-bay row raises its middle frame first, braces bay 1, then raises the last frame; each
// lists its `joins` as E101.1 gives them: toward a standing kind (one whose join points name a `brace`) a join names its
// own join point and the other's; a part that rests (a joist on beams, a sheet on joists, a flight on a beam) meets
// along a length, so its joins name the place only. The bay's layout is `mars:deck_bay`'s. The parts' sizes and join
// points are read from their own entries. This is a racks tool (E101.5 item 9): content tooling, not engine.
import {readFileSync, writeFileSync} from 'node:fs';
import {join} from 'node:path';
import {fileURLToPath} from 'node:url';
import {isMain} from '../lib/is-main.mjs';
import {joinErrors, loadDir, validateEntry} from './format.mjs';

const ROOT = fileURLToPath(new URL('../../', import.meta.url));
const DIR = 'content/kinds/construction';

export const PARTS = Object.freeze({frame: 'mars:rack_upright_12ft', beam: 'mars:deck_beam', joist: 'mars:two_by_four', sheet: 'mars:plywood_sheet', flight: 'mars:stair_flight'});
/** One bay's layout, mm, as `mars:deck_bay` lays it out: frames 2.896 m apart, beams at ±572 (the frame's posts), the
 *  joists' and sheets' places along the bay from its middle, the stair's place along it. */
export const BAY = Object.freeze({length: 2896, side: 572, joists: [-1172, -572, -2, 578, 1178], sheets: [-612, 607], stair: -717});
/** The library's rows, written by `node tools/entry/plan.mjs`. */
export const ROWS = Object.freeze([{bays: 2, file: `${DIR}/deck_row_2.json`}, {bays: 3, file: `${DIR}/deck_row_3.json`}]);
/** The plans whose ground marks this writes besides the rows (their places are their own). */
export const MARKED = Object.freeze([`${DIR}/rack_bay.json`, `${DIR}/deck_bay.json`]);

/** Every entry under content/kinds, by kind. */
export function libraryKinds(root = ROOT) {
  return new Map(loadDir(join(root, 'content/kinds')).map(f => JSON.parse(readFileSync(f, 'utf8'))).map(e => [e.kind, e]));
}

const joints = e => Object.entries(e?.points ?? {}).filter(([, p]) => p.role === 'joint');
const need = (kinds, k) => kinds.get(k) ?? fail(`no entry for ${k}`);
function fail(why) { throw new Error(`plan: ${why}`); }

/** Whether a kind is a standing kind: one of its join points names a brace (E101.1). */
export const stands = e => joints(e).some(([, p]) => typeof p.brace === 'string');

/** The frame's seat on `face` (front: +z, back: -z) of `side` (l: -x, r: +x) at height `y`, by its geometry. */
function seat(frame, face, side, y) {
  const hit = joints(frame.entry).filter(([, p]) => Math.sign(p.at_mm[2]) === (face === 'front' ? 1 : -1) && Math.sign(p.at_mm[0]) === (side === 'l' ? -1 : 1) && p.at_mm[1] === y);
  if (hit.length !== 1) fail(`${frame.kind} has ${hit.length} ${face} seats on its ${side} post at ${y} mm, not one`);
  return hit[0][0];
}

/** The assembly activity is published from its source entry as `<kind>_activity`. */
function buildChild(kinds) {
  const source = need(kinds, 'mars:carry');
  const kind = `${source.kind}_activity`;
  if (kind !== 'mars:carry_activity') fail('mars:carry must publish mars:carry_activity');
  const [error] = validateEntry(source);
  if (error) fail(`${source.kind} ${error.path}: ${error.reason}`);
  const roles = Object.keys(source.roles ?? {}).filter(name => name !== 'now' && name !== 'lasts_s');
  if (roles.length < 2) fail(`${source.kind} needs at least two activity roles`);
  if (source.state?.member_steps?.default !== 'assembly') fail(`${source.kind} needs member_steps.default assembly`);
  return {kind, most: 1};
}

/** One row of deck bays as a plan entry. `stair` is `{bay, side}` or null. Joined rows use a creator's own namespace. */
export function deckRow({bays, deckMm = 1800, stair = {bay: 1, side: 'l'}, joined = false,
  kind = joined ? undefined : `mars:deck_row_${bays}`, kinds = libraryKinds()}) {
  if (!(Number.isSafeInteger(bays) && bays >= 1)) fail('bays is a whole number from 1');
  if (joined) {
    if (typeof kind !== 'string') fail('joined rows require an explicit kind in your own namespace');
    const ns = kind.split(':')[0];
    if (ns === 'souls' || ns === 'eden' || [...kinds.keys()].some(name => name.startsWith(`${ns}:`))) {
      fail(`${ns}: is reserved or in the library; use your own namespace for joined rows`);
    }
  }
  const [frame, beam, joist, sheet, flight] = ['frame', 'beam', 'joist', 'sheet', 'flight'].map(p => ({kind: PARTS[p], entry: need(kinds, PARTS[p])}));
  if (stair && !(Number.isSafeInteger(stair.bay) && stair.bay >= 1 && stair.bay <= bays && ['l', 'r'].includes(stair.side))) fail(`the stair goes on a bay from 1 to ${bays}, side l or r`);
  const levels = [...new Set(joints(frame.entry).map(([, p]) => p.at_mm[1]))].sort((a, b) => a - b);
  if (!levels.includes(deckMm) || deckMm === levels[0]) fail(`${frame.kind} seats beams at ${levels.join(', ')} mm; the deck goes on one above the lowest`);
  const low = levels[0];
  // the beam's end toward the frame before it (-z) and toward the frame after it (+z)
  const ends = Object.fromEntries(joints(beam.entry).map(([n, p]) => [Math.sign(p.at_mm[2]), n]));
  const joistY = deckMm + beam.entry.geometry.bounds_mm[1], sheetY = joistY + joist.entry.geometry.bounds_mm[1];
  const z0 = -bays * BAY.length / 2, frameZ = i => z0 + (i - 1) * BAY.length, mid = b => frameZ(b) + BAY.length / 2;
  const slots = {};
  const place = (name, part, at_mm, extra = {}) => { slots[name] = {admits: 'thing', kinds: [part.kind], most: 1, at_mm, ...extra}; };
  // The middle frame lies toward -z before its near neighbour stands. Each loose frame is
  // brought to its foot when called for, not laid among all the other frames at the start.
  // Brace bay 1 before the last frame arrives, freeing its holders for the next bay.
  if (bays === 2) {
    for (const i of [2, 1]) place(`frame_${i}`, frame, [0, 0, frameZ(i)]);
  } else {
    for (let i = 1; i <= bays + 1; i++) place(`frame_${i}`, frame, [0, 0, frameZ(i)]);
  }
  for (let b = 1; b <= bays; b++) {
    if (bays === 2 && b === 2) place('frame_3', frame, [0, 0, frameZ(3)]);
    for (const [level, y] of [['low', low], ['high', deckMm]]) for (const side of ['l', 'r']) {
      place(`beam_${b}_${level}_${side}`, beam, [side === 'l' ? -BAY.side : BAY.side, y, mid(b)], {joins: [
        {to: `frame_${b}`, own: ends[-1], its: seat(frame, 'front', side, y)},
        {to: `frame_${b + 1}`, own: ends[1], its: seat(frame, 'back', side, y)},
      ]});
    }
  }
  for (let b = 1; b <= bays; b++) BAY.joists.forEach((z, k) => place(`joist_${b}_${k + 1}`, joist, [0, joistY, mid(b) + z], {joins: [{to: `beam_${b}_high_l`}, {to: `beam_${b}_high_r`}]}));
  // a sheet rests on the joists under it: those whose width overlaps its depth
  const reach = (sheet.entry.geometry.bounds_mm[2] + joist.entry.geometry.bounds_mm[2]) / 2;
  for (let b = 1; b <= bays; b++) BAY.sheets.forEach((z, k) => place(`sheet_${b}_${k + 1}`, sheet, [0, sheetY, mid(b) + z], {
    joins: BAY.joists.map((jz, j) => [jz, j]).filter(([jz]) => Math.abs(jz - z) < reach).map(([, j]) => ({to: `joist_${b}_${j + 1}`}))}));
  // the flight's middle, beside the deck's edge: the joists' half length and its own, whole mm
  const x = Math.trunc((joist.entry.geometry.bounds_mm[0] + flight.entry.geometry.bounds_mm[0]) / 2);
  if (stair) {
    // the flight rises along its own +x to its hook: beside the deck's l edge unturned, its r edge a half turn round,
    // so it faces the deck either way
    place('stair', flight, [stair.side === 'l' ? -x : x, 0, mid(stair.bay) + BAY.stair], {turn_mdeg: stair.side === 'l' ? 0 : 180000, joins: [{to: `beam_${stair.bay}_high_${stair.side}`}]});
  }
  const word = ['', 'one', 'two', 'three', 'four', 'five', 'six'][bays] ?? String(bays);
  const card = bays === 1 ? `A deck bay: two 12 ft frames, four beams, five joists, two sheets, ${stair ? 'a stair' : 'no stair'}.`
    : `${word[0].toUpperCase()}${word.slice(1)} deck bays in a row, a frame shared between each two, ${stair ? 'one stair' : 'no stair'}.`;
  const entry = {
    format: 'souls-entry/1', kind, owner: 'thing', slots,
    geometry: {bounds_mm: [2 * x, frame.entry.geometry.bounds_mm[1], bays * BAY.length + frame.entry.geometry.bounds_mm[2]]},
    motion: {how: 'fixed'}, loose: {ever: true}, text: {card}, card: {text: 'card'},
  };
  entry.looks = {shape: groundMarks(entry, kinds)};
  if (joined) {
    entry.children = {build: buildChild(kinds)};
    const [error] = [...validateEntry(entry), ...joinErrors(entry, kinds)];
    if (error) fail(`${error.path}: ${error.reason}`);
  }
  return entry;
}

/** A place's footprint on the ground, [x0, z0, x1, z1] mm in the plan's frame: its kind's bounds at the place, turned. */
function footprint(s, kinds) {
  const b = kinds.get(s.kinds?.[0])?.geometry?.bounds_mm;
  if (!b) return null;
  const quarter = Math.round((s.turn_mdeg ?? 0) / 90000) % 2 !== 0;
  const [hx, hz] = quarter ? [b[2] / 2, b[0] / 2] : [b[0] / 2, b[2] / 2];
  return [s.at_mm[0] - hx, s.at_mm[2] - hz, s.at_mm[0] + hx, s.at_mm[2] + hz];
}

/** A plan's `looks.shape`: flat marks on the ground, one where each standing part's foot goes, and an outline round
 *  every place's footprint. Drawn as the shade site's are: boxes 10 mm high, lines 20 mm wide. */
export function groundMarks(entry, kinds = libraryKinds()) {
  const shapes = [], H = 10, W = 20;
  const box = (x0, z0, x1, z1, tint) => shapes.push({kind: 'box', at: [Math.round((x0 + x1) / 2), H / 2, Math.round((z0 + z1) / 2)], size: [Math.round(x1 - x0), H, Math.round(z1 - z0)], tint});
  const all = [];
  for (const s of Object.values(entry.slots ?? {})) {
    const f = footprint(s, kinds);
    if (!f) continue;
    all.push(f);
    if (stands(kinds.get(s.kinds[0]))) box(f[0], Math.min(f[1], s.at_mm[2] - 50), f[2], Math.max(f[3], s.at_mm[2] + 50), 'foot');
  }
  if (!all.length) fail(`${entry.kind} has no place whose kind is loaded`);
  const [x0, z0, x1, z1] = [Math.min(...all.map(f => f[0])), Math.min(...all.map(f => f[1])), Math.max(...all.map(f => f[2])), Math.max(...all.map(f => f[3]))];
  box(x0, z0, x1, z0 + W, 'line'); box(x0, z1 - W, x1, z1, 'line');
  box(x0, z0, x0 + W, z1, 'line'); box(x1 - W, z0, x1, z1, 'line');
  return {round: 2, palette: {foot: '#e8632b', line: '#e9e4d8'}, tags: ['plan', 'marked', 'ground'], shapes};
}

/** An entry as the construction entries are written: one-space indent, a list of numbers on one line. */
export const write = e => JSON.stringify(e, null, 1).replace(/\[\s*(-?\d+(?:,\s*-?\d+)*)\s*\]/g, (m, body) => `[${body.split(/,\s*/).join(', ')}]`) + '\n';

/** What the library's plan files should hold: path -> text. A marked plan keeps its own places, in its own layout
 *  (expanded, or a list of numbers on one line), and gains or renews its `looks`, before its `motion`. */
export function library(root = ROOT) {
  const kinds = libraryKinds(root), out = new Map();
  for (const {bays, file} of ROWS) out.set(file, write(deckRow({bays, kinds})));
  for (const file of MARKED) {
    const text = readFileSync(join(root, file), 'utf8'), e = JSON.parse(text);
    const plain = text === JSON.stringify(e, null, 1) + '\n', looks = {shape: groundMarks(e, kinds)};
    const {looks: _, ...rest} = e, now = {};
    for (const [k, v] of Object.entries(rest)) { if (k === 'motion') now.looks = looks; now[k] = v; }
    now.looks ??= looks;
    out.set(file, plain ? JSON.stringify(now, null, 1) + '\n' : write(now));
  }
  return out;
}

function arg(argv, name) { const i = argv.indexOf(name); return i >= 0 ? argv[i + 1] : undefined; }

export function main(argv = process.argv.slice(2), root = ROOT) {
  const joined = argv.includes('--joined');
  if (joined && !argv.includes('--bays')) fail('--joined requires --bays');
  if (argv.includes('--bays')) {
    const s = arg(argv, '--stair'), [bay, side] = s && s !== 'none' ? s.split(':') : [];
    const stair = s === 'none' ? null : s ? {bay: Number(bay), side} : undefined;
    const bays = Number(arg(argv, '--bays'));
    process.stdout.write(write(deckRow({bays, deckMm: arg(argv, '--deck-mm') ? Number(arg(argv, '--deck-mm')) : undefined, stair, joined, kind: arg(argv, '--kind'), kinds: libraryKinds(root)})));
    return 0;
  }
  const check = argv.includes('--check');
  let stale = 0;
  for (const [file, text] of library(root)) {
    let now = null;
    try { now = readFileSync(join(root, file), 'utf8'); } catch { /* a row not yet written */ }
    if (now === text) continue;
    if (check) { stale++; console.log(JSON.stringify({file, ok: false, reason: 'not as tools/entry/plan.mjs writes it; run it'})); }
    else { writeFileSync(join(root, file), text); console.log(JSON.stringify({file, written: true})); }
  }
  if (check) console.log(JSON.stringify({checked: ROWS.length + MARKED.length, stale, ok: stale === 0}));
  return stale ? 1 : 0;
}

if (isMain(import.meta.url)) process.exitCode = main();
