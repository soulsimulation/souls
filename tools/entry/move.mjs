#!/usr/bin/env node
// The validator for moves (Soul Actions SA-D4, #2856): a hand's action as data, in content/moves/<name>.json.
//
//   node tools/entry/move.mjs [content/moves]     validate every move; prints each one's provisional reference
//
// A move states what it claims on the body (by resource class, never anatomy: contract T9), what it blocks and what
// cancels it, its effector and reach in whole millimetres, and its phases in whole microseconds. Contact is the one
// instant at the end of start-up; a pour has a contact window (`pour_us`) after it. The effector `held_point` is a named
// point of the thing in the hand (a spout): reach is measured from it, not from the hand. Nothing is counted in ticks and no number is floating-point. Where the hand is at a
// time is `pose.mjs`. This file reads `format.mjs` and changes nothing in it.
import { isMain } from '../lib/is-main.mjs';
import {createHash} from 'node:crypto';
import {readdirSync, readFileSync} from 'node:fs';
import {join} from 'node:path';
import {parseEntry, canonical} from './format.mjs';

export const MOVE_FORMAT = 'souls-move/1';
export const RESOURCE_CLASSES = Object.freeze(['locomotion', 'manipulator', 'gaze', 'voice']);
export const CANCELS_ON = Object.freeze(['claim_taken', 'out_of_reach']);
export const EFFECTORS = Object.freeze(['hand', 'held_point', 'aim']);
export const PHASES = Object.freeze(['start_up_us', 'slide_us', 'pour_us', 'consume_us', 'strike_us', 'pump_us', 'recovery_us', 'hold_us']);
export const REACH_MAX_MM = 700;
/** A round's length bounds (#7374), as replica's `ROUND_LEAST` and `ROUND_MOST`. */
export const ROUND_LEAST_US = 1000000;
export const ROUND_MOST_US = 8000000;
/** An aimed move (`effector: aim`: a point, a wave, a look) touches nothing; its reach is sight, up to 20 m (0.134 B1). */
export const AIM_MAX_MM = 20000;
// `seated` (#4143): made from a seat; a body a slot holds makes it with its legs left to the slot (a stretch, a slump).
// `ground` (#5729): done on the ground (push-ups, yoga); a body a slot holds standing is refused it `move-needs-ground`.
// `uses_held` (#7243): made with what the hand holds (a toast raises the cup); given a hand that holds a thing when one does.
// `round` (#7374): `{side: left|right, turn_us}`, once round its contact, the hand keeping hold while the legs take the
// body round it; it claims the legs, reaches with a hand and holds its last phase (`hold_us`) until the round ends.
const KEYS = ['format', 'move', 'claims', 'blocks', 'cancels_on', 'effector', 'reach_mm', 'contact', 'phases', 'seated', 'ground', 'uses_held', 'round'];
const IDENT = /^[a-z][a-z0-9_]*$/;
const TICK = /(?:^|[_\W])[Tt]icks?(?:$|[_\W])|[a-z]Ticks?\b/;
const isObj = v => v !== null && typeof v === 'object' && !Array.isArray(v);

/** Validate one move record. Returns `{path, reason}` items; an empty list means it is accepted. */
export function validateMove(m) {
  const errors = [];
  const err = (path, reason) => errors.push({path, reason});
  if (!isObj(m)) return [{path: '', reason: 'a move is a table'}];
  const scan = (v, path) => {
    if (typeof v === 'number' && !Number.isSafeInteger(v)) err(path, `a floating-point number (${v}); write a whole number in stated units`);
    else if (Array.isArray(v)) v.forEach((x, i) => scan(x, `${path}.${i}`));
    else if (isObj(v)) for (const [k, x] of Object.entries(v)) {
      if (TICK.test(k)) err(`${path}.${k}`.replace(/^\./, ''), 'nothing is counted in ticks; durations are microseconds');
      scan(x, `${path}.${k}`.replace(/^\./, ''));
    }
  };
  scan(m, '');
  for (const k of Object.keys(m)) if (!KEYS.includes(k)) err(k, `unknown key; expected ${KEYS.join(', ')}`);
  if (m.format !== MOVE_FORMAT) err('format', `must be ${MOVE_FORMAT}`);
  if (typeof m.move !== 'string' || !IDENT.test(m.move)) err('move', 'a lower_snake_case name');
  for (const key of ['claims', 'blocks']) {
    const list = m[key];
    if (!Array.isArray(list) || list.length === 0) { err(key, 'a list of resource classes'); continue; }
    list.forEach((c, i) => { if (!RESOURCE_CLASSES.includes(c)) err(`${key}.${i}`, `one of ${RESOURCE_CLASSES.join(', ')} (a class, never anatomy)`); });
  }
  if (!Array.isArray(m.cancels_on)) err('cancels_on', 'a list');
  else m.cancels_on.forEach((c, i) => { if (!CANCELS_ON.includes(c)) err(`cancels_on.${i}`, `one of ${CANCELS_ON.join(', ')}`); });
  if (!EFFECTORS.includes(m.effector)) err('effector', `one of ${EFFECTORS.join(', ')}`);
  if (m.seated !== undefined && m.seated !== true) err('seated', 'true, or left out');
  if (m.ground !== undefined && m.ground !== true) err('ground', 'true, or left out');
  if (m.uses_held !== undefined && m.uses_held !== true) err('uses_held', 'true, or left out');
  if (m.round !== undefined) {
    const r = m.round;
    if (!isObj(r) || Object.keys(r).some(k => !['side', 'turn_us'].includes(k))) err('round', '{side, turn_us}');
    else {
      if (!['left', 'right'].includes(r.side)) err('round.side', 'left or right');
      const before = Object.entries(m.phases ?? {}).filter(([k, v]) => k !== 'hold_us' && Number.isSafeInteger(v)).reduce((a, [, v]) => a + v, 0);
      if (!(Number.isSafeInteger(r.turn_us) && r.turn_us >= ROUND_LEAST_US && before + r.turn_us <= ROUND_MOST_US)) err('round.turn_us', `whole microseconds, at least ${ROUND_LEAST_US}, and at most ${ROUND_MOST_US} with the phases before it (within a form step's 10 s)`);
    }
    if (!(Array.isArray(m.claims) && m.claims.includes('locomotion'))) err('claims', 'a round claims the legs (locomotion)');
    if (!['hand', 'held_point'].includes(m.effector)) err('effector', 'a round reaches with a hand');
    if (!(isObj(m.phases) && Object.keys(m.phases).at(-1) === 'hold_us')) err('phases', 'a round holds its last phase (hold_us) until it ends');
  }
  if (m.contact !== undefined && (typeof m.contact !== 'string' || !IDENT.test(m.contact))) err('contact', 'a lower_snake_case point name');
  const most = m.effector === 'aim' ? AIM_MAX_MM : REACH_MAX_MM;
  if (!(Number.isSafeInteger(m.reach_mm) && m.reach_mm > 0 && m.reach_mm <= most)) err('reach_mm', m.effector === 'aim' ? `whole millimetres, 1 to ${AIM_MAX_MM} (sight)` : `whole millimetres, 1 to ${REACH_MAX_MM} (under a full arm)`);
  if (!isObj(m.phases)) err('phases', 'a table of phase lengths in microseconds');
  else {
    for (const k of Object.keys(m.phases)) if (!PHASES.includes(k)) err(`phases.${k}`, `unknown phase; durations are named ${PHASES.join(', ')} (microseconds, never ticks)`);
    // A last `hold_us` holds until the move is released (holding hands); it takes the place of `recovery_us`.
    const keys = Object.keys(m.phases), holds = m.phases.hold_us !== undefined;
    if (holds && keys[keys.length - 1] !== 'hold_us') err('phases.hold_us', 'the last phase');
    for (const k of holds ? ['start_up_us'] : ['start_up_us', 'recovery_us']) if (m.phases[k] === undefined) err(`phases.${k}`, 'required');
    for (const [k, v] of Object.entries(m.phases)) if (!(Number.isSafeInteger(v) && v > 0)) err(`phases.${k}`, 'whole microseconds above zero');
  }
  if (isObj(m.phases) && ['slide_us', 'pour_us', 'consume_us', 'strike_us', 'pump_us'].filter(k => m.phases[k] !== undefined).length > 1) err('phases', 'a move slides, pours, consumes, strikes or pumps, not more than one');
  if (isObj(m.phases) && m.phases.consume_us !== undefined && !(Array.isArray(m.claims) && m.claims.includes('voice'))) err('claims', 'a move that consumes claims the mouth (voice)');
  if (isObj(m.phases) && (m.phases.pour_us !== undefined || m.phases.consume_us !== undefined || m.phases.strike_us !== undefined || m.phases.pump_us !== undefined) && m.effector !== 'held_point') err('effector', "a pour's, consume's, strike's or pump's effector is a point of the held thing (held_point)");
  return errors;
}

/** Whether a move takes a second point (a slide ends somewhere else). */
export const slides = m => m.phases.slide_us !== undefined;

/** The provisional reference of a move: `<name>@prov-1220<sha-256>`. Changes once with Engine v2's encoding (T0). */
export function refOf(m) {
  return `${m.move}@prov-1220${createHash('sha256').update('souls/move/provisional/1\n' + canonical(m)).digest('hex')}`;
}

/** Load and validate every move in a folder. */
export function loadMoves(dir) {
  const out = [];
  for (const f of readdirSync(dir).filter(f => f.endsWith('.json')).sort()) {
    const {entry, errors} = parseEntry(readFileSync(join(dir, f), 'utf8'));
    const all = [...errors, ...(entry === undefined ? [] : validateMove(entry))];
    if (entry && entry.move !== f.slice(0, -5)) all.push({path: 'move', reason: 'the name matches the file name'});
    out.push({file: f, move: entry, ref: entry && all.length === 0 ? refOf(entry) : undefined, errors: all});
  }
  return out;
}

// A move's drawing (#6486), in content/draws/<move>.json beside the catalog: page data the engine never reads, so it
// changes without a new move hash. It names a pose the page has (`pose`), or is made of keys (`keys`, a new pose as
// data), or draws the move as a hand hold with the member it reaches (`hold`), or as the held thing's pieces tossed from
// hand to hand (`toss`: the page's fixed pattern, both hands on it, for as long as the world's move lasts), or names a
// library clip the rig carries (`clip`, #8128: a whole-body animation as data; `mode` loop or once, `fit_us` a once
// stretched to end that long after the move starts, `body` stand or seat: the clip is drawn standing, or on a seat).
// `tools/entry/draws.mjs` writes the page's module from these files.
const DRAW_FLAGS = ['whole_body', 'loop', 'seated_ok', 'pair'];
const CLIP_KEYS = ['mode', 'fit_us', 'body'];
const DRAW_KEYS = ['pose', 'keys', 'hold', 'toss', 'clip', ...CLIP_KEYS, ...DRAW_FLAGS];
const KEY_KEYS = ['at_permille', 'hands', 'lean_mrad', 'look_mrad', 'hop_mm'];

/** Validate one drawing of `move` (its move record, or undefined when content/moves has none); `poses` are the page's
 *  pose ids, `clips` the clips the rig carries (the kit's manifest). Returns `{path, reason}` items; an empty list
 *  means it is accepted. */
export function validateDraw(d, name, move, poses, reaching = new Set(), clips = new Set()) {
  const errors = [];
  const err = (path, reason) => errors.push({path, reason});
  if (!isObj(d)) return [{path: '', reason: 'a drawing is a table'}];
  if (!move) err('', `no move "${name}" in content/moves`);
  for (const k of Object.keys(d)) if (!DRAW_KEYS.includes(k)) err(k, `unknown key; expected ${DRAW_KEYS.join(', ')}`);
  for (const k of DRAW_FLAGS) if (d[k] !== undefined && typeof d[k] !== 'boolean') err(k, 'true or false');
  const ways = ['pose', 'keys', 'hold', 'toss', 'clip'].filter(k => d[k] !== undefined);
  if (ways.length !== 1) err('', 'a drawing names a pose, or is made of keys, or is a hold, or a toss, or names a clip: exactly one');
  if (d.clip === undefined) { for (const k of CLIP_KEYS) if (d[k] !== undefined) err(k, 'only a drawing that names a clip'); }
  else {
    // A clip yields to the world's contacts on the page (a published hand point is drawn there); so does any drawing.
    if (typeof d.clip !== 'string' || !clips.has(d.clip)) err('clip', `"${d.clip}" is not a clip the rig carries (kit.json frames' clipNames)`);
    if (d.mode !== 'loop' && d.mode !== 'once') err('mode', 'loop or once');
    if (d.body !== 'stand' && d.body !== 'seat') err('body', 'stand or seat');
    if (d.fit_us !== undefined && !(Number.isSafeInteger(d.fit_us) && d.fit_us > 0)) err('fit_us', 'a whole number of microseconds over 0');
    if (d.fit_us !== undefined && d.mode !== 'once') err('fit_us', 'only a clip played once is fitted');
    if (DRAW_FLAGS.some(k => d[k] !== undefined)) err('clip', 'a clip is whole-body; it loops by its mode and sits by its body: no pose flags');
  }
  if (d.toss !== undefined && d.toss !== true) err('toss', 'true, or left out');
  if (d.toss !== undefined && DRAW_FLAGS.some(k => d[k] !== undefined)) err('toss', 'a toss is drawn from the held thing and the clock: no pose flags');
  if (d.hold !== undefined && d.hold !== true) err('hold', 'true, or left out');
  if (d.hold !== undefined && DRAW_FLAGS.some(k => d[k] !== undefined)) err('hold', 'a hold is drawn with the member it reaches: no pose flags');
  if (d.pose !== undefined && !poses.has(d.pose)) err('pose', `"${d.pose}" is not a pose the page has (activity-poses.ts)`);
  if (d.keys !== undefined) {
    // A drawing never overrides a published contact: a move the world puts a hand on a point with (its `contact`, a
    // held point, or a form that makes it `at` a point of a thing) is drawn by the pose that goes there.
    if (move?.contact !== undefined || move?.effector === 'held_point' || reaching.has(name)) err('keys', `"${name}" touches a point the world publishes; it is drawn by a pose that goes there, never by keys`);
    if (!Array.isArray(d.keys) || d.keys.length === 0) { err('keys', 'a list of keys'); return errors; }
    let last = -1, shape;
    d.keys.forEach((key, i) => {
      const at = `keys.${i}`;
      if (!isObj(key)) { err(at, 'a key is a table'); return; }
      for (const k of Object.keys(key)) if (!KEY_KEYS.includes(k)) err(`${at}.${k}`, `unknown key; expected ${KEY_KEYS.join(', ')}`);
      if (!(Number.isSafeInteger(key.at_permille) && key.at_permille >= 0 && key.at_permille <= 1000)) err(`${at}.at_permille`, 'a whole thousandth of the move, 0 to 1000');
      else if (key.at_permille <= last) err(`${at}.at_permille`, 'keys in order, each later than the one before');
      else last = key.at_permille;
      for (const k of ['lean_mrad', 'look_mrad', 'hop_mm']) if (key[k] !== undefined && !Number.isSafeInteger(key[k])) err(`${at}.${k}`, 'a whole number');
      const hands = key.hands;
      const ok = hands === null || (Array.isArray(hands) && hands.length === 2 && hands.every(h => h === null || (Array.isArray(h) && h.length === 3 && h.every(Number.isSafeInteger))));
      if (!ok) { err(`${at}.hands`, 'null, or [left, right], each null or [forward, outward, up] in whole millimetres from its shoulder'); return; }
      const s = hands === null ? 'none' : hands.map(h => (h ? 'goal' : 'rest')).join();
      if (shape !== undefined && s !== shape) err(`${at}.hands`, 'each hand has a goal in every key or in none');
      shape ??= s;
    });
  }
  return errors;
}

/** A move's own length, µs: its phases but a held last one (a drawing of keys runs over it). */
export const ownLength = m => Object.entries(m.phases).filter(([k]) => k !== 'hold_us').reduce((n, [, v]) => n + v, 0);

/** Load and validate every drawing in a folder, against the moves loaded from content/moves, the page's pose ids and
 *  the rig's clips. */
export function loadDraws(dir, moves, poses, reaching = new Set(), clips = new Set()) {
  const byName = new Map(moves.filter(r => r.move).map(r => [r.move.move, r.move]));
  const out = [];
  for (const f of readdirSync(dir).filter(f => f.endsWith('.json')).sort()) {
    const name = f.slice(0, -5), {entry, errors} = parseEntry(readFileSync(join(dir, f), 'utf8'));
    out.push({file: f, name, draw: entry, move: byName.get(name), errors: [...errors, ...(entry === undefined ? [] : validateDraw(entry, name, byName.get(name), poses, reaching, clips))]});
  }
  return out;
}

if (isMain(import.meta.url)) {
  const dir = process.argv[2] ?? 'content/moves';
  let bad = 0;
  for (const r of loadMoves(dir)) { console.log(JSON.stringify({file: r.file, ref: r.ref, errors: r.errors})); bad += r.errors.length; }
  process.exit(bad ? 1 : 0);
}
