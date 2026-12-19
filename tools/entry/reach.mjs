// #8405: the entry check's reach rules, the ones the world applies at run time, applied to the entry before it lands.
// - A place of a thing's slot where a hand puts a thing or takes one (v2/crates/sim/src/slots/hand_places.rs, #8375)
//   is reached when some point a body works from there (a stand point, a slot's stand, a seat) brings it within an
//   arm of the body's shoulder, for the standard 1.75 m build: across the floor, and in height outside the shoulder's
//   span from crouched to standing. A place above the standing reach is out of reach.
// - A seat or a bed (a slot that admits a body; SEATDEF, slots/mod.rs `check_place_reach`) is out of reach above the
//   body's standing reach; one with a line of holds (`holds_mm`, slots/holds.rs) is climbed to, so its lowest hold's
//   height counts in its place.
// - A thing whose kind names `grip` points is held by them (#8567): each kind a slot lists is judged on its own, its
//   place reached at the place or at one of that kind's grips, carried there (turned by the slot's `turn_mdeg`); a
//   kind no stand point reaches is named. A slot that lists no kinds is judged at its place.
// sim's slots are no part of what the kit or replica's WASM exposes, so the numbers are read from the Rust sources
// where the world defines them, never copied here: a checkout without them cannot run this check. Lengths are
// integers, in µm, as the Rust's are.
import { readFileSync, readdirSync } from 'node:fs';

const isObj = (v) => v !== null && typeof v === 'object' && !Array.isArray(v);

const SLOTS_SRC = new URL('../../v2/crates/sim/src/slots/', import.meta.url);
const source = (file) => readFileSync(new URL(file, SLOTS_SRC), 'utf8');
/** `pub const <name>: i64 = <n>;` in sim's slots/<file>, as a number. */
export function rustConst(file, name, text = source(file)) {
  const m = new RegExp(`pub const ${name}: i64 = ([0-9_]+);`).exec(text);
  if (!m) throw new Error(`reach: no \`pub const ${name}: i64\` in v2/crates/sim/src/slots/${file}`);
  return Number(m[1].replaceAll('_', ''));
}
/** The standard build's height and hover, mm, from slots/mod.rs `STANDARD_BUILD`: the build the check judges. */
export function standardBuild(text = source('mod.rs')) {
  const m = /pub const STANDARD_BUILD: Build = Build \{\s*size: Size::Standard,\s*height_mm: ([0-9_]+),\s*hover_mm: ([0-9_]+),/.exec(text);
  if (!m) throw new Error('reach: no STANDARD_BUILD in v2/crates/sim/src/slots/mod.rs');
  return { height_mm: Number(m[1].replaceAll('_', '')), hover_mm: Number(m[2].replaceAll('_', '')) };
}

/** hand_places.rs `ARM`: how far a hand reaches from the shoulder, for the standard body. */
export const ARM = rustConst('hand_places.rs', 'ARM');
/** hand_places.rs `SHOULDER_HIGH`: a standing standard body's shoulder above its feet. */
export const SHOULDER_HIGH = rustConst('hand_places.rs', 'SHOULDER_HIGH');
/** hand_places.rs `SHOULDER_LOW`: a crouching standard body's shoulder above its feet. */
export const SHOULDER_LOW = rustConst('hand_places.rs', 'SHOULDER_LOW');
/** slots/mod.rs `STANDARD_REACH`: the standard body's standing reach. */
export const STANDARD_REACH = rustConst('mod.rs', 'STANDARD_REACH');
/** slots/mod.rs `STANDARD_BUILD`: the numbers above are this build's, unscaled. */
export const STANDARD_BUILD = standardBuild();

const um = (v) => (Array.isArray(v) && v.length === 3 && v.every(Number.isInteger) ? v.map((n) => n * 1000) : null);
const isqrt = (n) => { if (n < 2n) return n; let x = BigInt(Math.floor(Math.sqrt(Number(n)))); while (x * x > n) x -= 1n; while ((x + 1n) * (x + 1n) <= n) x += 1n; return x; };
const hyp = (a, b) => Number(isqrt(BigInt(a) * BigInt(a) + BigInt(b) * BigInt(b)));

/** hand_places.rs `work_points`: its stand points, then each slot's stand, then its seats (slots that admit a body). */
export function workPoints(entry) {
  const points = isObj(entry.points) ? entry.points : {}, slots = isObj(entry.slots) ? entry.slots : {}, out = new Map();
  const add = (name, at) => { if (at && !out.has(name)) out.set(name, at); };
  for (const [n, p] of Object.entries(points)) if (p?.role === 'stand') add(n, um(p.at_mm));
  for (const s of Object.values(slots)) if (typeof s?.stand === 'string') add(s.stand, um(points[s.stand]?.at_mm));
  for (const [n, s] of Object.entries(slots)) if (s?.admits === 'body') add(n, um(s.at_mm));
  return [...out];
}

/** hand_places.rs `from_shoulder` for the standard build: how far `place` is from the shoulder of feet at `at`. */
export function fromShoulder(at, place) {
  const lo = at[1] + SHOULDER_LOW, hi = at[1] + SHOULDER_HIGH;
  const d = hyp(hyp(at[0] - place[0], at[2] - place[2]), Math.max(place[1] - hi, lo - place[1], 0));
  const over = place[1] - at[1] - STANDARD_REACH;
  return over > 0 ? Math.max(d, ARM + over) : d;
}

/** hand_places.rs `grips_of`: the `grip` points of an entry, µm in its own frame. */
export function gripsOf(entry) {
  return Object.values(isObj(entry?.points) ? entry.points : {}).filter((p) => p?.role === 'grip').map((p) => um(p.at_mm)).filter(Boolean);
}

let kindIndex = null;
/** The grips of a kind by its name (`namespace:name`), read from content/kinds; none for a kind not there. */
export function kindGrips(kind) {
  if (!kindIndex) {
    kindIndex = new Map();
    const walk = (dir) => {
      for (const d of readdirSync(dir, { withFileTypes: true })) {
        const path = new URL(d.name + (d.isDirectory() ? '/' : ''), dir);
        if (d.isDirectory()) walk(path);
        else if (d.name.endsWith('.json')) {
          try { const e = JSON.parse(readFileSync(path, 'utf8')); if (typeof e?.kind === 'string') kindIndex.set(e.kind, gripsOf(e)); } catch { /* not an entry */ }
        }
      }
    };
    walk(new URL('../../content/kinds/', import.meta.url));
  }
  return kindIndex.get(kind) ?? [];
}

/** Where kind `kind`'s grips are when a thing of it stands at `place` (µm) in slot `slot`, turned by its `turn_mdeg`. */
function heldAt(slot, place, kind, gripsFor) {
  const turn = Number.isInteger(slot?.turn_mdeg) ? (slot.turn_mdeg / 1000) * Math.PI / 180 : 0;
  const [c, s] = [Math.cos(turn), Math.sin(turn)];
  return (kind === null ? [] : gripsFor(kind))
    .map(([x, y, z]) => [place[0] + Math.round(x * c + z * s), place[1] + y, place[2] + Math.round(z * c - x * s)]);
}

/** A slot's places (`places_mm`, else its point), µm. */
const placesOf = (slot) => (Array.isArray(slot?.places_mm) ? slot.places_mm.map(um) : [um(slot?.at_mm)]).filter(Boolean);

/**
 * The slots of `entry` a form puts a thing into or takes one from, by a step (`put`, `take`) or a `reparent` effect,
 * each with the form that does it: a slot by its name; a slot or a thing an argument picks in this thing (`select.in`
 * `this`), any slot that holds things. A seat or a bed (a slot that admits a body) is not a hand place.
 */
export function handSlots(entry) {
  const slots = isObj(entry.slots) ? entry.slots : {}, things = Object.keys(slots).filter((n) => slots[n]?.admits !== 'body');
  const out = [];
  for (const [fn, f] of Object.entries(isObj(entry.forms) ? entry.forms : {})) {
    const picked = (v) => (isObj(v) && typeof v.arg === 'string' && f.takes?.[v.arg]?.select?.in === 'this' ? things : []);
    const into = (v) => (typeof v === 'string' ? (things.includes(v) ? [v] : []) : picked(v));
    const seen = new Set();
    const add = (ns) => { for (const n of ns) if (!seen.has(n)) { seen.add(n); out.push({ form: fn, slot: n }); } };
    for (const s of f.steps ?? []) {
      if (s?.step === 'put') add(into(s.slot));
      if (s?.step === 'take' && s.what !== 'this') add(picked(s.what));
    }
    for (const e of f.effects ?? []) {
      if (e?.change !== 'reparent' || e.what === 'actor' || e.what === 'this') continue;
      if (e.into === 'actor_hand') add(picked(e.what));
      else if (e.into !== 'here') add(into(e.into));
    }
  }
  return out;
}

/** The reach findings of an entry: {path, reason, fix}, none when every hand place is reached. */
export function reachFindings(entry, gripsFor = kindGrips) {
  const hands = handSlots(entry);
  if (!hands.length) return [];
  const work = workPoints(entry);
  if (!work.length) {
    const forms = [...new Set(hands.map((h) => h.form))];
    return [{ path: `forms.${forms[0]}`, reason: `${forms.join(', ')} put${forms.length === 1 ? 's' : ''} or take${forms.length === 1 ? 's' : ''} at slot ${[...new Set(hands.map((h) => h.slot))].join(', ')}, and the kind names no stand point or seat a body works from`,
      fix: 'add a point with role "stand" (or a slot\'s "stand") from which a body reaches each place' }];
  }
  const out = [];
  for (const slot of new Set(hands.map((h) => h.slot))) {
    const s = entry.slots[slot], kinds = Array.isArray(s?.kinds) && s.kinds.length ? s.kinds : [null];
    for (const [k, place] of placesOf(s).entries()) {
      for (const kind of kinds) {
        const holds = [place, ...heldAt(s, place, kind, gripsFor)];
        const [name, d] = work.map(([n, at]) => [n, Math.min(...holds.map((h) => fromShoulder(at, h)))]).reduce((a, b) => (b[1] < a[1] ? b : a));
        if (d <= ARM) continue;
        const mm = place.map((v) => v / 1000), of = kind === null ? '' : ` for ${kind}`;
        out.push({ path: `slots.${slot}`, reason: `slot ${slot}'s place ${k + 1} at [${mm.join(', ')}] mm${of} is ${(d / 1000).toFixed(0)} mm from the shoulder at its nearest stand point ${name}; a hand reaches ${ARM / 1000} mm`,
          fix: `add a stand point within reach of [${mm.join(', ')}] mm${of}, or move the place nearer one` });
      }
    }
  }
  return out;
}

/**
 * The seat reach findings of an entry (SEATDEF, slots/mod.rs `check_place_reach`): a slot that admits a body is
 * flagged when it is above the standard body's standing reach, its height from the thing's floor; one with a line of
 * holds (`holds_mm`, each hold's point in the thing's frame) by its lowest hold's height instead, which is what a
 * body reaches climbing from the floor. A seat a ride moves (`ride.seats`, a ride with two different stops: sim
 * courses/rides.rs `seat_runs`) is boarded only at a stop within that reach, so its declared point is not judged.
 */
export function seatFindings(entry) {
  const out = [];
  const stops = Array.isArray(entry.ride?.stops) ? entry.ride.stops : [];
  const moving = new Set(stops.some((x) => x !== stops[0]) && Array.isArray(entry.ride?.seats) ? entry.ride.seats : []);
  for (const [name, s] of Object.entries(isObj(entry.slots) ? entry.slots : {})) {
    if (s?.admits !== 'body' || moving.has(name)) continue;
    const at = um(s.at_mm);
    if (!at) continue;
    const holds = (Array.isArray(s.holds_mm) ? s.holds_mm : []).map(um).filter(Boolean);
    const height = holds.length ? Math.min(...holds.map((h) => h[1])) : at[1];
    if (height <= STANDARD_REACH) continue;
    const what = holds.length ? `its lowest hold is ${height / 1000} mm above the floor` : `it is ${height / 1000} mm above the floor`;
    out.push({ path: holds.length ? `slots.${name}.holds_mm` : `slots.${name}.at_mm`,
      reason: `slot ${name} admits a body, and ${what}: over the standing reach, ${STANDARD_REACH / 1000} mm, so the world refuses it place-out-of-reach`,
      fix: holds.length ? 'start its line of holds within the standing reach of the floor' : 'lower it within the standing reach, or give it a line of holds (holds_mm) up from the floor' });
  }
  return out;
}

/** The farthest in from an end of a load its end grip may be, µm: carry/mod.rs `GRIP_REACH` less `END_CLEAR` (a body's radius
 *  and its clearance, 0.34 m), as sim's own test holds every load of the library to (carry/tests.rs, e202). */
export const END_GRIP_IN = rustConst('../activity/carry/mod.rs', 'GRIP_REACH') - 340_000;

/** Why a crew cannot lift a thing of this entry (#8802), as carry/mod.rs `Load::of` reads a load: `state.carry_crew` says how
 *  many carry it, and it has a grip for each, the outermost two apart along its longest side and near its ends. Null when a crew can. */
export function crewGripFault(entry) {
  const crew = entry.state?.carry_crew?.default, sides = entry.geometry?.bounds_mm;
  if (!Number.isInteger(crew) || crew < 2) return { path: 'state.carry_crew', reason: 'two Souls move it, and it does not say how many carry it', fix: 'add state.carry_crew, a count whose default is 2 (or more)' };
  if (!Array.isArray(sides)) return { path: 'geometry.bounds_mm', reason: 'two Souls move it, and it does not say how large it is', fix: 'add geometry.bounds_mm' };
  const axis = sides.indexOf(Math.max(...sides)), half = sides[axis] * 500, middle = axis === 1 ? half : 0;
  const along = gripsOf(entry).map((g) => g[axis] - middle).sort((a, b) => a - b);
  const fix = `add a "grip" point at each end of its longest side (${'xyz'[axis]}), at most ${END_GRIP_IN / 1000} mm in from the end, where its shape can be held, or say "fixed" when it does not move`;
  if (along.length < crew) return { path: 'points', reason: `two Souls move it, and it has ${along.length} grip${along.length === 1 ? '' : 's'} for a crew of ${crew}`, fix };
  if (along.at(-1) <= along[0]) return { path: 'points', reason: `two Souls move it, and its outermost grips are not apart along its longest side (${'xyz'[axis]})`, fix };
  if (half + along[0] > END_GRIP_IN || half - along.at(-1) > END_GRIP_IN) return { path: 'points', reason: `two Souls move it, and its outermost grips are ${(half + along[0]) / 1000} and ${(half - along.at(-1)) / 1000} mm in from its ends`, fix };
  return null;
}
