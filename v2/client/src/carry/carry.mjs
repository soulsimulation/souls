// Carrying together and building with parts (0.135 C and A lanes) by a Soul's own commands. The world already takes
// each step as an intent through the gateway (`worldd/src/engine.rs`: `activity:offer|accept|leave`, `carry:lift`,
// `carry:set-down`, `part:take|put|unseat`); here each command is the intents it sends, built from the copy and the
// kind entries held in `<home>/kinds/`, with no daemon and no world, so it is read and tested on its own. No new world
// path: a walk is the Soul's own `<ns>:walk` to a point, as any walk.
//
//   carry offer <body id> [<body id> ...] [--on <thing id>]   a crew (the carry entry's activity, this Soul in front),
//                                     offered to those bodies on the open ground, or on a part to hold it where it stands
//   carry accept|decline <offer id>   joins the crew, or declines; carry leave <crew id> lets go (always taken)
//   carry grip <thing id> front|back|left|right|side <n> [--from <m>] [--out <m>]   walks to that end of a load (its
//                                     grip's place, from its entry; a part that stands and is seated by crews (a
//                                     frame, a bent): 0.35 m beyond the edge it is held by, along its wider
//                                     side, where `part take` and `carry lift` both admit it), beside it along its
//                                     own x (1.2 m), or to the n-th side carrier's place, beside a grip between its
//                                     ends; front or back --out <m>: that far off its line, away from the middle of what
//                                     it is seated in (an unseated part comes down at its carriers' middle: outside)
//   carry grip <load> left|right <n>  beside its n-th grip between its ends, from its back: a side carrier's (spot.mjs)
//   carry lift <crew id> <load id>    lifts a load with the crew (`carry:lift`)
//   carry to <crew id> <x,z | thing id> [<slot>] [--go <time>]   walks this Soul so the crew's load reaches there (its
//                                     middle, or a bay's slot), keeping this Soul's place at the load. Its walk names
//                                     the crew (parameter 4) and walks the whole crew, whoever of you sends it (the
//                                     world keeps each carrier's place), and, into a slot or a loading spot's bay,
//                                     turns it square (the walk names the load's heading there, parameter 3); sent
//                                     while the crew walks, another's is already done
//                                     #5501: when a thing stands in a carrier's first metre along the walk, the crew
//                                     first steps square to the load clear of it (one crew walk), then walks on;
//                                     --via <x,z>: this Soul walks the crew to that point first
//   carry to <crew id> the loading spot   into the spot's first free bay that takes the load (spot.mjs)
//   carry set-down <crew id>          sets the lifted load down where it is
//   carry list                        the crews in the copy, each with what it holds
//   part take|unseat <crew id> <part id>   the crew takes a loose part, or one out of a bay or stand
//   part put <crew id> <bay id> <slot name | number>   seats the crew's part in that slot
//   part put <crew id> here | x,z     lays it on the open ground, under the crew or at that point
//   part raise <crew id> <part id>    tilts a lying part up about its foot until it stands, held by the crew; the
//                                     Soul who asks is the lifter (carry grip <part> top), the other the footer
//                                     (carry grip <part> foot)
//   part lower <crew id> [<part id> | x,z]   lays a standing part down again, toward its front or toward that point
//
// Points are metres in the world's frame (x east, z south). The asked Soul's `wait` shows the offer and how long it
// has left: `{"kind":"carry","what":"offered","offer":..,"from":..,"open_s":60,"note":..}`; a crew offered to several
// adds `each_accept_s` and `open_most_s`: each accept keeps it open that much more for the rest, never past the most.

import { createHash } from 'node:crypto';
import { isSpot, sideSpot, toSpot } from './spot.mjs';

export const CARRY_ENTRY = 'mars:carry';
const ID = /^[0-9a-f]{32}-\d+$/;
const M = 1_000_000;
/** sim::activity::carry::REACH: a carrier stands this far beyond its grip, µm. */
export const REACH = 350_000;
/** sim::activity::carry::END_CLEAR: an end carrier of a low load stands at least this far beyond its end, µm: a body's
 * radius (0.28 m) and the clearance kept beyond it (0.06 m), so its whole footprint is off the load (E202). */
export const END_CLEAR = 340_000;
/** sim::activity::carry::SIDE_REACH: a side carrier stands this far off its load's side, µm (#5067: room to stand on
 * when the part is seated beside it). */
export const SIDE_REACH = 450_000;
/** How far beyond the edge it holds each of the two carriers of a part that stands upright (no long axis on the plan)
 * stands, along its wider side on the plan, µm (#5067). `part:take` holds a standing part at its edges on the line its
 * carriers stand on (a rack frame's posts, a timber bent's), lifted 0.15 m, its hands 1.05 m and 1.35 m above the ground, and refuses a
 * carrier more than 0.7 m from its hold (`part.grip-out-of-reach`). 0.35 m is where a standing body holds both
 * without squatting: 0.96 m from the middle of a 1.22 m rack frame, 10 mm clear of the ground the frame's own columns
 * take in a bay (0.95 m). A frame stand's walk box (1.05 m) is further out: there the walk ends as near as it can.
 * It was 2.2 m off its faces. */
export const STANDING_OFF = 350_000;
/** Where a crew stands from a thing of no entry, as from a part standing, µm. */
export const STANDING_FROM = 2_200_000;
/** Where a holder stands beside a part, along its own x, µm: 0.135 A3's change of crew. */
export const BESIDE = 1_200_000;
const ONE = 2 ** 30;
const no = (code, detail) => ({ code, detail });

export const USAGE = {
  carry: 'carry offer <name or body id> [...] [--on <thing id>] | carry accept|decline <offer id> | carry leave <crew id> | carry grip <thing id> front|back|left|right [<n>]|side <n>|top|foot [--from <m>] [--out <m>] | carry lift <crew id> <load id> | carry to <crew id> <x,z | thing id> [<slot> | <degrees>] [--go <hh:mm:ss>] [--via <x,z>] | carry turn <crew id> <degrees> | carry to <crew id> the loading spot | carry set-down <crew id> | carry list',
  part: 'part take|unseat <crew id> <part id> | part put <crew id> <bay id> <slot> | part put <crew id> here | x,z | part raise <crew id> <part id> | part lower <crew id> [<part id> | x,z]',
};

/**
 * An activity kind's pinned name as the world pins it from its entry (`worldd::serve::activity_kinds`): `<kind>_activity@1220`
 * and the SHA-256 of `souls/activity/<kind>/<its roles as JSON>` and, when a role stands in the entry's slots, their
 * stands. Null for an entry with fewer than two roles.
 */
export function activityPin(kind, entry) {
  const roles = Object.entries(entry?.roles ?? {}).filter(([n, v]) => n !== 'now' && v && typeof v === 'object' && !Array.isArray(v));
  if (roles.length < 2) return null;
  const stands = roles.map(([, v]) => (Array.isArray(v.places?.slots) ? v.places.slots : []).filter((s) => typeof s === 'string').map((slot) => {
    const s = entry.slots?.[slot];
    if (!s) return null;
    const at = (typeof s.stand === 'string' && entry.points?.[s.stand]) || s, a = at.at_mm;
    if (!Array.isArray(a) || a.length < 3 || !a.slice(0, 3).every(Number.isInteger)) return null;
    return `${a[0] * 1000},${a[1] * 1000},${a[2] * 1000},${Number.isInteger(at.yaw_mdeg) ? at.yaw_mdeg : 0}`;
  }).filter(Boolean));
  const tail = stands.some((s) => s.length) ? `/stands/${stands.map((s) => s.join(';')).join('|')}` : '';
  const hash = createHash('sha256').update(`souls/activity/${kind}/${JSON.stringify(Object.fromEntries(roles))}${tail}`).digest('hex');
  return `${kind}_activity@1220${hash}`;
}

/** The carry's entry among the held kinds: `mars:carry`, else one whose roles are a front and a back and whose slot
 *  takes a thing (the load). → [kind, entry] or null */
export function carryEntryOf(kinds) {
  if (kinds?.[CARRY_ENTRY]?.roles) return [CARRY_ENTRY, kinds[CARRY_ENTRY]];
  return Object.entries(kinds ?? {}).find(([, e]) => e?.roles?.front && e.roles.back && Object.values(e.slots ?? {}).some((s) => s?.admits === 'thing')) ?? null;
}

/** The name the world serves the crew's activity by (its `souls-activities/1` record); worked out from its entry only
 *  for a world serving none. `carry`: `carryEntryOf`'s [kind, entry]. */
export function crewPin(carry, served) {
  return served?.activities?.find((a) => a?.kind === carry[0] && typeof a.name === 'string')?.name ?? activityPin(...carry);
}

/** Whether a row's kind is a carry's activity (its plain name `<carry entry>_activity`). */
export const isCrew = (kind) => /(^|:)carry_activity$/.test(String(kind ?? '').split('@')[0]);

/**
 * A load as `sim::activity::carry::Load::of` reads its entry: its long axis (the longest side), its middle above its
 * origin, and where its back and front carriers stand along that axis from its middle (µm, `reach` beyond its
 * outermost grips, each end by itself). Null when the entry states no bounds or fewer than two grips apart.
 */
export function loadOf(entry) {
  const b = entry?.geometry?.bounds_mm;
  if (!Array.isArray(b) || b.length !== 3 || !b.every(Number.isInteger)) return null;
  const axis = [0, 1, 2].reduce((best, i) => (b[i] > b[best] ? i : best), 0);
  const middle = axis === 1 ? b[1] / 2 : 0;
  const grips = Object.values(entry.points ?? {}).filter((p) => p?.role === 'grip' && [0, 1, 2].every((k) => Number.isInteger(p.at_mm?.[k])))
    .map((p) => ({ a: (p.at_mm[axis] - middle) * 1000, at: p.at_mm })).sort((x, y) => x.a - y.a);
  const along = grips.map((g) => g.a);
  if (along.length < 2 || along.at(-1) <= along[0]) return null;
  const long = [0, 0, 0]; long[axis] = b[axis] * 500;
  // its grips between its ends, from the back toward the front (a side carrier's each, at most four), and half its
  // width on the plan as it is carried: the larger of its other two sides
  const inner = along.slice(1, -1).slice(0, 4), halfWidth = Math.max(...[0, 1, 2].filter((i) => i !== axis).map((i) => b[i])) * 500;
  // standing (its length is its height): its wider side on the plan, its own x or z, where its carriers hold its edges
  const wide = b[0] >= b[2] ? 0 : 2;
  // where its front and its back hold it when it is taken standing: its edge on its wider side (sim's
  // grips::assign: a frame's post, a bent's); and whether it is a part crews seat (it has joints)
  const hold = b[wide] * 500;
  const joins = Object.values(entry.points ?? {}).some((p) => p?.role === 'joint');
  // how far beyond its end grip each end carrier stands, the back's then the front's (sim's Load::reach, E202: each end
  // by itself): REACH for a load that blocks a walker where it is set down; for one too low to (220 mm or less as it
  // lies), as near as 0.25 m, never nearer than END_CLEAR beyond that end of the load, so no part of the body is on it
  const up = (axis === 1 ? b[2] : b[1]) * 1000, half = b[axis] * 500;
  const low = up > 0 && up <= 220_000, end = (over) => (low ? Math.max(over + END_CLEAR, 250_000) : REACH);
  const reach = [end(half + along[0]), end(half - along.at(-1))];
  return { axis, long, halfLength: half, halfWidth, wide, hold, joins, inner, low, ends: [along[0], along.at(-1)], middle: [0, b[1] * 500, 0], reach, places: [along[0] - reach[0], along.at(-1) + reach[1]], carried: carriedOf(b, axis, grips[0].at, grips.at(-1).at) };
}

/** sim::activity::carry::Load::carried_at for a load lifted as its entry lies (E210, E103 D4): its carry's node above
 *  its carriers' feet, µm, so its two end grips (`back`, `front`, mm in its own frame) are HEIGHT up; its lowest side
 *  never under LOW_CLEAR; a load whose top would then be above TOP_CLEAR at HEIGHT. Laid as `Load::of` lays it, its own
 *  y is up, or its own z for one whose length is its height. */
function carriedOf(b, axis, back, front) {
  const k = axis === 1 ? 2 : 1, g = ((back[k] + front[k]) * 500) - (axis === 1 ? 0 : b[1] * 500), e = b[k] * 500;
  const node = Math.max(HEIGHT - g, LOW_CLEAR + e);
  return node + e > TOP_CLEAR ? HEIGHT : node;
}

/** `v` turned by the quaternion `q` ([w, x, y, z], any scale), as the copy's poses hold it. */
export function turn(q, v) {
  const n = Math.hypot(...q) || 1, [w, x, y, z] = q.map((c) => c / n);
  const t = [2 * (y * v[2] - z * v[1]), 2 * (z * v[0] - x * v[2]), 2 * (x * v[1] - y * v[0])];
  return [v[0] + w * t[0] + y * t[2] - z * t[1], v[1] + w * t[1] + z * t[0] - x * t[2], v[2] + w * t[2] + x * t[1] - y * t[0]];
}

/**
 * Where a carrier stands at a thing for its `end`, on the plan, µm. Front or back: on a load that lies, its place along
 * its long axis (front at the + end); on one that stands: a part crews seat (it has joints: a rack frame, a timber
 * bent), or anything in a stand or a bay, along its wider side on the plan (a frame's own x), front at +, STANDING_OFF
 * beyond where it is held standing (#5067: `part:take` and `carry:lift` both admit it there; 2.2 m off its faces was
 * refused by both); `from`, when given, is from its middle along that line. A load only lifted that stands on the
 * floor (`floor`: the 6.1 m frame), along its own z, its places as `carry:lift` checks them (REACH beyond its outermost
 * grips, 3.1 m). A thing of no entry: 2.2 m along its z. Left or right is beside it
 * along its own x, `from` (default 1.2 m), right at +. `side<n>` is the n-th side carrier's place
 * (`sim::activity::carry::Load::side_places`): beside its n-th grip between its ends, counted from the back, along the
 * line its front and back stand on, half its width and SIDE_REACH off that line, the first on its + side, then alternating;
 * null when it has no such grip. `from` in µm; `at`: the thing's place in the world ({pos, rot}). `away`, for front or
 * back: `{ by, from }`, the spot moved `by` µm across the line, on the side away from the point `from` (µm on the plan:
 * the middle of what the thing is seated in), so a part unseated to its carriers' middle comes down outside its bay.
 */
export function gripSpot(at, load, end, from = null, away = null, floor = false) {
  const rot = at.rot ?? [ONE, 0, 0, 0], sign = end === 'front' || end === 'right' ? 1 : -1;
  const mid = turn(rot, load?.middle ?? [0, 0, 0]).map((c, k) => c + at.pos[k]);
  const unit = (v) => { const f = Math.hypot(v[0], v[2]) || 1; return [v[0] / f, v[2] / f]; };
  const v = load ? turn(rot, load.long) : [0, 0, 0], flat = Math.hypot(v[0], v[2]);
  const lies = load && 2 * flat >= load.halfLength;
  // The line its front and back stand on: its long axis lying; standing, a part crews seat (it has joints: a rack
  // frame, a timber bent), wherever it stands, or anything standing in a stand or a bay: its wider side, to be taken as
  // it stands (a lift from there is admitted too: it lays the part along that line); else (a load only lifted,
  // standing on the floor) its own z.
  const edges = load && !lies && (load.joins || !floor);
  const line = lies ? unit(v) : unit(turn(rot, edges && load.wide === 0 ? [M, 0, 0] : [0, 0, M]));
  const side = /^side([1-4])$/.exec(end);
  if (side) {
    const k = Number(side[1]) - 1, along = load?.inner?.[k];
    if (along === undefined) return null;
    const across = (load.halfWidth + SIDE_REACH) * (k % 2 === 0 ? 1 : -1);
    return [mid[0] + line[0] * along - line[1] * across, mid[2] + line[1] * along + line[0] * across];
  }
  if (end === 'left' || end === 'right') {
    // Beside it, along its own x (a frame's face, a beam's side): a holder's place.
    const x = unit(turn(rot, [M, 0, 0])), d = (from ?? BESIDE) * sign;
    return [mid[0] + x[0] * d, mid[2] + x[1] * d];
  }
  const d = from != null ? from * sign : edges ? (load.hold + STANDING_OFF) * sign
    : load && (lies || floor) ? load.places[end === 'front' ? 1 : 0] : STANDING_FROM * sign;
  const p = [mid[0] + line[0] * d, mid[2] + line[1] * d];
  if (!away) return p;
  // Across the line, the side its middle lies from `away.from` (both ends the same side).
  const n = [-line[1], line[0]], s = Math.sign((mid[0] - away.from[0]) * n[0] + (mid[2] - away.from[1]) * n[1]) || 1;
  return [p[0] + n[0] * away.by * s, p[1] + n[1] * away.by * s];
}

/** sim::activity::carry::raise::SIDE: how far beyond a post's outer face a part's footer and lifter stand, µm. */
export const RAISE_SIDE = 420_000;

/**
 * Where a part's raise crew stands (#5067, sim's `carry::raise`), on the plan, µm: `top`, the lifter's place, beside the
 * top end of its length on its own +x side; `foot`, the footer's, beside its base on its −x side; each RAISE_SIDE beyond
 * the post. For a part that lies these are either end of it; for one that stands, either side of its base. Null for a
 * kind that names no `foot` point at its origin, or whose height is not its longest side.
 */
export function raiseSpot(at, entry, end) {
  const b = entry?.geometry?.bounds_mm, foot = entry?.points?.foot?.at_mm;
  if (!Array.isArray(b) || b.length !== 3 || !Array.isArray(foot) || foot.some((c) => c !== 0) || b[1] < b[0] || b[1] < b[2]) return null;
  const beside = b[0] * 500 + RAISE_SIDE, rot = at.rot ?? [ONE, 0, 0, 0];
  const p = turn(rot, end === 'top' ? [beside, b[1] * 1000, 0] : [-beside, 0, 0]);
  return [at.pos[0] + p[0], at.pos[2] + p[2]];
}

/** Whether a part is one a crew raises, not carries (#5658): its entry names a foot to turn about (`raiseSpot`) and
 *  it lies (its own up is nearer level than upright). `at`: its place ({pos, rot}). */
export function raisedUp(at, entry) {
  if (!at?.pos || !raiseSpot(at, entry, 'top')) return false;
  return Math.abs(turn(at.rot ?? [ONE, 0, 0, 0], [0, M, 0])[1]) < M / 2;
}

/** A turn about +y by `mdeg` millidegrees, as a quaternion [w, x, y, z]. */
const yawQuat = (mdeg) => { const h = (mdeg / 1000) * (Math.PI / 360); return [Math.cos(h) * ONE, 0, Math.sin(h) * ONE, 0]; };
const times = (a, b) => [a[0] * b[0] - a[1] * b[1] - a[2] * b[2] - a[3] * b[3], a[0] * b[1] + a[1] * b[0] + a[2] * b[3] - a[3] * b[2],
  a[0] * b[2] - a[1] * b[3] + a[2] * b[0] + a[3] * b[1], a[0] * b[3] + a[1] * b[2] - a[2] * b[1] + a[3] * b[0]];

/**
 * Where each node is in the world, µm ({pos, rot}), its pose composed with its parents', as the world composes it
 * (`sim::ground::scene::xform_to`): a thing in a slot stands from that slot's point, here its parent's entry's
 * (`slots`, numbered from 1). `rows`: the copy's rows; `slotOf(id)`: a node's slot number or null; `entryOf(row)`: a
 * row's kind entry. → a function of an id, null for a node the copy lacks.
 */
export function placer(rows, slotOf, entryOf) {
  const memo = new Map();
  const place = (id) => {
    if (memo.has(id)) return memo.get(id);
    const r = rows.get(id);
    if (!r) return null;
    const up = r.parent ? place(r.parent) : null, n = r.parent ? slotOf(id) : null;
    const s = n != null ? Object.values(entryOf(rows.get(r.parent))?.slots ?? {})[n - 1] : null;
    const pos = (r.pos ?? [0, 0, 0]).map((c, k) => c + (Array.isArray(s?.at_mm) ? s.at_mm[k] * 1000 : 0)), rot = r.rot ?? [ONE, 0, 0, 0];
    const out = up ? { pos: turn(up.rot, pos).map((c, k) => c + up.pos[k]), rot: times(up.rot, rot) } : { pos, rot };
    memo.set(id, out);
    return out;
  };
  return place;
}

/** A slot of a thing in the world, µm on the plan: its entry's slot (by name, or its number counting from 1). */
export function slotPoint(at, entry, slot) {
  const names = Object.keys(entry?.slots ?? {});
  const k = /^\d+$/.test(String(slot)) ? Number(slot) - 1 : names.indexOf(String(slot));
  const s = entry?.slots?.[names[k]];
  if (!s || !Array.isArray(s.at_mm)) return null;
  const p = turn(at.rot ?? [ONE, 0, 0, 0], s.at_mm.map((c) => c * 1000)).map((c, i) => c + at.pos[i]);
  return { n: k + 1, name: names[k], point: [p[0], p[2]], yaw: Number.isInteger(s.yaw_mdeg) ? s.yaw_mdeg : 0 };
}

/** How near a free slot's place a lying part's foot (its origin) must be for `part raise` to raise it into the slot,
 *  µm: worldd's own bound for a raise into a slot (`raise.not-at-slot`). */
export const RAISE_INTO = 150_000;
/** And how near its turn: the cosine between its base line and the bay's, at least (15 degrees). */
export const RAISE_INTO_COS = 0.966;

/** The free slot of a bay in the copy that takes `part`'s kind, its place nearest the part's foot within RAISE_INTO:
 *  {bay, n, name}, or null. `ctx.loose()` lists what stands on the open ground, `ctx.seated(bay)` what fills its slots. */
export function raiseSlot(ctx, part) {
  const { kinds, kindOf, placeOf } = ctx, at = placeOf(part), kind = String(kindOf(part) ?? '').split('@')[0];
  if (!at) return null;
  let best = null;
  for (const bay of ctx.loose?.() ?? []) {
    const entry = kinds[kindOf(bay)], b = placeOf(bay);
    if (!entry?.slots || !b || bay === part) continue;
    const taken = new Set((ctx.seated?.(bay) ?? []).map((p) => p.slot));
    for (const [name, slot] of Object.entries(entry.slots)) {
      if (!(slot.kinds ?? []).some((k) => String(k).split('@')[0] === kind)) continue;
      const s = slotPoint(b, entry, name);
      if (!s || taken.has(s.n)) continue;
      const d = Math.hypot(s.point[0] - at.pos[0], s.point[1] - at.pos[2]);
      // turned as the slot within 15 degrees (worldd's bound too): its own x, its base line, along the bay's
      const px = turn(at.rot ?? [ONE, 0, 0, 0], [M, 0, 0]), bx = turn(b.rot ?? [ONE, 0, 0, 0], [M, 0, 0]);
      const cos = (px[0] * bx[0] + px[2] * bx[2]) / ((Math.hypot(px[0], px[2]) * Math.hypot(bx[0], bx[2])) || 1);
      // a kind the same turned a half turn (`state.symmetry` front_back) is raised into the slot turned either way
      const either = kinds[kindOf(part)]?.state?.symmetry?.default === 'front_back';
      if (d <= RAISE_INTO && (either ? Math.abs(cos) : cos) >= RAISE_INTO_COS && (!best || d < best.d)) best = { bay, n: s.n, name, d };
    }
  }
  return best && { bay: best.bay, n: best.n, name: best.name };
}

/** The part a crew lowers when none is named: the standing part its node is under, else the one in its slot. */
function lowered(ctx, crew) {
  const under = ctx.parentOf?.(crew);
  return (under && under !== ctx.ground ? under : null) ?? ctx.heldBy?.(crew) ?? null;
}

/** `v` on the plan ([x, z]) turned `deg` degrees about +y: positive from east (+x) toward north (−z). */
export function turnBy(v, deg) {
  const t = deg * Math.PI / 180, c = Math.cos(t), s = Math.sin(t);
  return [v[0] * c + v[1] * s, -v[0] * s + v[1] * c];
}

/** A point word, `x,z` in metres, as µm; null when it is not one. */
export function pointOf(word) {
  const m = /^(-?\d+(?:\.\d+)?),(-?\d+(?:\.\d+)?)$/.exec(String(word ?? ''));
  return m ? [Math.round(Number(m[1]) * M), Math.round(Number(m[2]) * M)] : null;
}

/**
 * The request with each thing it names by its name rather than its id (a creator's title for it: `part take <crew>
 * "rack frame 1"`) as that thing's id, from the copy's rows (`rowsOf`). Crews and bodies stay ids. A name is matched
 * whole, in any case, against each row's name and aliases; a refusal by name when no thing or several go by it.
 */
export function byName(req, rows) {
  const out = { ...req }, all = [...rows.values()];
  for (const k of ['part', 'into', 'thing', 'load', 'where', 'on']) {
    const v = out[k];
    if (v === undefined || ID.test(String(v)) || v === 'here' || pointOf(v)) continue;
    const want = String(v).trim().toLowerCase();
    let named = all.filter((r) => [r.name, ...(r.aliases ?? [])].some((n) => String(n ?? '').trim().toLowerCase() === want));
    // None by the whole name: as said ("the loading spot" for `loading-spot`), dashes and underscores as spaces.
    const said = (n) => String(n ?? '').trim().toLowerCase().replace(/^the\s+/, '').replace(/[\s_-]+/g, ' ');
    if (!named.length) named = all.filter((r) => [r.name, ...(r.aliases ?? [])].some((n) => said(n) === said(v)));
    // A map's place can share a thing's name (Mars College's `rack-bay` place and its rack bay): a place is never
    // gripped, taken or seated into, so with a thing of that name the thing is meant.
    const things = named.filter((r) => !/:place$/.test(String(r.kind ?? '')));
    const hits = things.length ? things : named;
    if (hits.length === 1) { out[k] = hits[0].id; continue; }
    return hits.length
      ? no('carry-name-ambiguous', `${hits.length} things go by "${v}": ${hits.map((r) => r.id).join(', ')}; name one by its id`)
      : no('carry-name-unknown', `nothing in the copy goes by "${v}": look or find, then name it as shown or by its id`);
  }
  return out;
}

/** The walk parameter that names the crew a carrier walks with (#5373, worldd `engine::CREW_WALK`). */
export const CREW_WALK = 4;
const walk = (ns, ground, [x, z]) => ({ verb: `${ns}:walk`, target: ground, params: { 1: [Math.round(x), 0, Math.round(z)] } });
/** A walk with the crew's load's heading at its end (parameter 3, from its back toward its front, µm on the plan): the
 *  world turns the whole crew with it as it walks, whoever of the crew sends it. */
const heading = (w, h) => {
  if (h) w.params[3] = [Math.round(h[0] * M) || 0, Math.round(h[1] * M) || 0];
  return w;
};

/**
 * The intents a `carry` or `part` request sends, in order, or a refusal by name. `ctx`: `ns` (the world's form
 * namespace), `ground` (the open ground's id), `kinds` (the held entries), `me` (this Soul's body id), `placeOf(id)`
 * (a node's place in the world, {pos, rot} µm, or null), `kindOf(id)` (a node's entry kind), `parentOf(id)` (the node
 * it is in, for `grip --out`), and `crewMiddle(crew)`
 * (where a crew's load is now, µm on the plan, or null).
 */
export function carryIntents(req, ctx) {
  let out = intentsOf(req, ctx);
  // #5501: a crew's carry starts clear. With `--via x,z`, or when a thing stands in a carrier's first metre along the
  // walk (`clearStart`), the crew first walks there (one crew walk, square to the load), and the asked walk is the
  // command's second step (`then`, sent by the command once the first has ended: `goOn`).
  if (req.kind !== 'part' && req.do === 'to' && Array.isArray(out) && req.clear !== false) {
    const via = req.via === undefined ? null : pointOf(req.via);
    if (req.via !== undefined && !via) return no('carry-usage', 'carry to <crew id> <x,z | thing id> [<slot>] --via <x,z>: the point this Soul walks the crew to first');
    const goal = out.find((w) => /:walk$/.test(w.verb))?.params[1];
    const clear = via ? null : goal && clearStart(ctx, req.crew, [goal[0], goal[2]]);
    const first = via ?? clear?.point;
    if (first) {
      const then = { ...req, clear: false };
      delete then.via; delete then.go;
      out = Object.assign([walk(ctx.ns, ctx.ground, first)], { via: [first[0] / M, first[1] / M], then, ...(clear ? { clear: { carrier: clear.carrier, thing: clear.thing } } : {}) });
    }
  }
  // #5373: `carry to`'s walk names its crew (parameter 4, worldd `engine::CREW_WALK`): while a load is carried only such
  // a walk moves a carrier, and it walks the whole crew, whoever of it sends it.
  if (req.kind !== 'part' && req.do === 'to' && Array.isArray(out)) {
    for (const w of out) if (/:walk$/.test(w.verb)) w.params[CREW_WALK] = req.crew;
  }
  return out;
}

/** sim::ground: how near a box a standing body's middle comes (a standard body's radius, 280 mm, and the ground's
 *  60 mm margin), µm (#5501). */
export const WALKER = 340_000;
/** How much more than that a carrier stepping clear keeps, µm. */
export const CLEAR_SPARE = 100_000;
/** The stretch of a carrier's straight way that is checked before a crew sets off, µm: its first metre. */
export const FIRST = 1_000_000;
/** replica `kinds::place::FLAT`, sim::ground::STEP: a thing lower than this is walked over, µm. */
export const STEP = 220_000;
/** sim::ground::BODY_HIGH: a box wholly higher than this above a carrier's feet is walked under, µm. */
export const BODY_HIGH = 1_800_000;
/** The most a crew steps aside to start clear, µm, and the step it is looked for in. */
export const ASIDE_MOST = 2_000_000;
const ASIDE_EVERY = 50_000;

/**
 * The boxes walkers go round of a thing at `at` ({pos, rot}), as the world reads its entry (replica
 * `kinds::defined::solids_of`): its `geometry.solids_mm` rows (`[cx, cz, hx, hz, yaw mdeg, y0, y1]`, mm, its own
 * frame), else its bounds as one box when it is at least STEP tall. Each `{c, half, inv, y}`: its middle on the plan and
 * half sides (µm), the turn into its frame, and the heights it spans in the world (µm).
 */
export function boxesOf(at, entry) {
  const g = entry?.geometry, b = g?.bounds_mm;
  const rows = Array.isArray(g?.solids_mm) ? g.solids_mm
    : Array.isArray(b) && b.length === 3 && b[1] >= STEP / 1000 ? [[0, 0, b[0] / 2, b[2] / 2, 0, 0, b[1]]] : [];
  const rot = at.rot ?? [ONE, 0, 0, 0];
  // Turned about y only, a box stays a box on the plan; tilted (a frame lying down), its corners' extent on the plan and
  // in height (a frame lying flat is a low box, walked over).
  const tilted = Math.hypot(rot[1], rot[3]) > 1e-3 * Math.hypot(...rot);
  return rows.filter((r) => Array.isArray(r) && r.length === 7 && r.every(Number.isFinite)).map(([cx, cz, hx, hz, yaw, y0, y1]) => {
    if (tilted) {
      const corners = [-1, 1].flatMap((a) => [y0, y1].flatMap((y) => [-1, 1].map((b) => {
        const v = turn(yawQuat(yaw), [a * hx * 1000, y * 1000, b * hz * 1000]), p = turn(rot, [cx * 1000 + v[0], v[1], cz * 1000 + v[2]]);
        return p.map((c, k) => c + at.pos[k]);
      })));
      const lo = [0, 1, 2].map((k) => Math.min(...corners.map((p) => p[k]))), hi = [0, 1, 2].map((k) => Math.max(...corners.map((p) => p[k])));
      return { c: [(lo[0] + hi[0]) / 2, (lo[2] + hi[2]) / 2], half: [(hi[0] - lo[0]) / 2, (hi[2] - lo[2]) / 2], inv: [ONE, 0, 0, 0], y: [lo[1], hi[1]] };
    }
    const c = turn(rot, [cx * 1000, 0, cz * 1000]), q = times(rot, yawQuat(yaw)), inv = [q[0], -q[1], -q[2], -q[3]];
    return { c: [at.pos[0] + c[0], at.pos[2] + c[2]], half: [hx * 1000, hz * 1000], inv, y: [at.pos[1] + y0 * 1000, at.pos[1] + y1 * 1000] };
  });
}

/** How far a point on the plan (µm) is from a box of `boxesOf`, µm: 0 inside it. */
function fromBox(box, p) {
  const l = turn(box.inv, [p[0] - box.c[0], 0, p[1] - box.c[1]]);
  return Math.hypot(Math.max(Math.abs(l[0]) - box.half[0], 0), Math.max(Math.abs(l[2]) - box.half[1], 0));
}

/** Whether a carrier going straight from `p` to `q` comes nearer a box than `within`, nearer than it starts: a box it
 *  walks into (one beside or behind it, that it moves along or away from, is not). */
function into(box, p, q, within) {
  const start = fromBox(box, p);
  for (let k = 1; k <= 20; k++) {
    const d = fromBox(box, [p[0] + (q[0] - p[0]) * k / 20, p[1] + (q[1] - p[1]) * k / 20]);
    if (d < within && d < start - 1_000) return true;
  }
  return false;
}

/** The boxes on the open ground a crew's carriers may meet: each thing there and what is seated in it, but the crew's
 *  own load, each with its id. `ctx.loose()` lists what stands on the open ground, `ctx.seated(id)` what fills a node's
 *  slots; without them, none. */
function boxesNear(ctx, crew) {
  const held = ctx.heldBy?.(crew), out = [], seen = new Set();
  const add = (id, depth) => {
    if (seen.has(id) || id === held || depth > 3) return;
    seen.add(id);
    const at = ctx.placeOf(id);
    if (at) for (const box of boxesOf(at, ctx.kinds?.[ctx.kindOf(id)])) out.push({ id, ...box });
    for (const s of ctx.seated?.(id) ?? []) add(s.id, depth + 1);
  };
  for (const id of ctx.loose?.() ?? []) add(id, 0);
  return out;
}

/**
 * #5501, the decision on #5441: whether a crew's walk would start into something. For each carrier, whether a thing's
 * box in the copy crosses the first metre of its straight way toward `goal` (this Soul's walk's end, µm on the plan; the
 * crew keeps its places, so each goes the same way), within a body's reach of it; if so, the nearest point square to
 * the load (across the line its front and back stand on), on a side where no carrier walks into anything as it steps,
 * from which every carrier's first metre is clear by a body's radius and CLEAR_SPARE: `{point, carrier, thing}`, the
 * point this Soul walks to (µm). `point` is null when both sides are taken; the whole answer null when nothing is in the
 * way. Any load, any thing: only boxes and places. `ctx.crewBodies(crew)` lists the crew's bodies (else its front and
 * back, `ctx.crewEnds`).
 */
export function clearStart(ctx, crew, goal) {
  const mine = ctx.placeOf(ctx.me);
  if (!mine || !goal) return null;
  const ids = ctx.crewBodies?.(crew) ?? ctx.crewEnds?.(crew)?.ids ?? [ctx.me];
  const bodies = ids.map((b) => ({ id: b, at: ctx.placeOf(b) })).filter((b) => b.at);
  const boxes = boxesNear(ctx, crew);
  if (!bodies.length || !boxes.length) return null;
  const from = [mine.pos[0], mine.pos[2]];
  // The boxes at a carrier's height: wholly under its step or over its head it walks past.
  const met = (b) => boxes.filter((x) => x.y[1] > b.at.pos[1] + STEP && x.y[0] < b.at.pos[1] + BODY_HIGH);
  // Each carrier's first metre, its place moved by `by`, toward the goal from this Soul's place moved the same: the
  // first carrier and box it walks into within `within`, or null.
  const ahead = (by, within) => {
    const d = [goal[0] - from[0] - by[0], goal[1] - from[1] - by[1]], n = Math.hypot(...d);
    if (n < 1_000) return null;
    const len = Math.min(FIRST, n);
    for (const b of bodies) {
      const p = [b.at.pos[0] + by[0], b.at.pos[2] + by[1]], q = [p[0] + d[0] / n * len, p[1] + d[1] / n * len];
      const box = met(b).find((x) => into(x, p, q, within));
      if (box) return { carrier: b.id, thing: box.id };
    }
    return null;
  };
  const now = ahead([0, 0], WALKER);
  if (!now) return null;
  // Square to the load: across its front and back's line; with none, across the walk.
  const e = ctx.crewEnds?.(crew), line = e ? [e.at[0][0] - e.at[1][0], e.at[0][1] - e.at[1][1]] : [goal[0] - from[0], goal[1] - from[1]];
  const f = Math.hypot(...line) || 1, across = [-line[1] / f, line[0] / f];
  const taken = new Set();
  for (let t = ASIDE_EVERY; t <= ASIDE_MOST; t += ASIDE_EVERY) {
    for (const s of [1, -1]) {
      if (taken.has(s)) continue;
      const by = [across[0] * s * t, across[1] * s * t];
      // a side is taken once a carrier would walk into a box stepping there
      if (bodies.some((b) => met(b).some((x) => into(x, [b.at.pos[0], b.at.pos[2]], [b.at.pos[0] + by[0], b.at.pos[2] + by[1]], WALKER)))) { taken.add(s); continue; }
      if (!ahead(by, WALKER + CLEAR_SPARE)) return { ...now, point: [Math.round(from[0] + by[0]), Math.round(from[1] + by[1])] };
    }
    if (taken.size === 2) break;
  }
  return { ...now, point: null };
}

/**
 * `carry to`'s second step (#5501): when its first walk stepped the crew clear (`then`), the asked walk is sent once it
 * has ended, and its answer is the command's, with where the crew stepped first (`cleared`). A first walk refused is
 * the answer as it is. `ask(req)` sends a request and waits for its end.
 */
export async function goOn(answer, ask) {
  if (!answer || typeof answer !== 'object' || !answer.then) return answer;
  const { then, via, clear, ...first } = answer;
  // refused, still going after the command's wait (the asked walk would replace the step), or a keyed command's kept
  // answer (its second step was sent with the first): the first answer as it is
  if (first.ok !== true || first.stillRunning || first.repeat) return first;
  const on = await ask(then);
  return on && typeof on === 'object' ? { ...on, cleared: { via, ...(clear ?? {}) } } : on;
}

/** The two points square to the load a `souls:crew-held-up` refusal names (worldd's `next: carry to <crew> x,z or
 *  x,z`), one either side: [[x, z], [x, z]] metres, or null. */
export function heldUpAside(detail) {
  // the crew as the client shows it: its name and id (`carry_activity 2 (<id>)`), or its id alone
  const n = '(-?\\d+(?:\\.\\d+)?)';
  const m = new RegExp(`next: carry to .*? ${n},${n} or ${n},${n}`).exec(String(detail ?? ''));
  return m ? [[Number(m[1]), Number(m[2])], [Number(m[3]), Number(m[4])]] : null;
}

/** #5377: what a `souls:carry-blocked` refusal says to do (worldd's `next: part take <crew> <part>, then carry to <crew>
 *  x,z or x,z, then on`, #5533): the crew and the part by id and the clear points in the world's order, [[x, z], ...]
 *  metres (none when it found no clear point), or null. */
export function blockedNext(detail) {
  const after = String(detail ?? '').split('next: part take ')[1];
  if (!after) return null;
  const [take, then = ''] = after.split(', then carry to ');
  const ids = take.match(/[0-9a-f]{32}-\d+/g) ?? [];
  if (ids.length < 2 || ids[0] === ids.at(-1)) return null;
  const via = [...then.replace(/^.*?\)\s*/, '').matchAll(/(-?\d+(?:\.\d+)?),(-?\d+(?:\.\d+)?)/g)].map((m) => [Number(m[1]), Number(m[2])]);
  return { crew: ids[0], part: ids.at(-1), via };
}

/**
 * The `next` of a `carry to` the world ended with a carrier off its place (#5501): held up (`souls:crew-held-up`, the
 * crew still holds its load), the same walk again from a step square to the load, clear of what held it
 * (`--via x,z`: where the copy shows a side clear, `clearStart`, else the world's own first point); broken off
 * (`souls:carriers-apart`, the load set down), the world's next, taking it again. `plan(req)` asks the daemon where
 * `clearStart` steps from the copy: `{via, where, slot}`. Null for any other answer.
 */
export async function clearNext(req, answer, plan) {
  if (req?.op !== 'carry' || req.do !== 'to' || req.kind === 'part' || answer?.ok !== false) return null;
  if (answer.code === 'souls:carriers-apart') {
    // the crew and the part as the client shows them (`<name> (<id>)`, or the id alone): the part is the last id named
    const ids = String(answer.detail ?? '').split('next: part take ')[1]?.match(/[0-9a-f]{32}-\d+/g) ?? [];
    const crew = ID.test(String(req.crew ?? '')) ? req.crew : ids.length === 2 ? ids[0] : null, part = ids.at(-1);
    return crew && part && part !== crew ? `the carry broke off and the load was set down; each carrier back at its grip, take it again: \`part take ${crew} ${part}\`` : null;
  }
  // #5377: stopped by what the load met and set down; the world's next: take it again, then on by a clear point (the
  // daemon keeps that point for the take's next, from the same answer)
  if (answer.code === 'souls:carry-blocked') {
    const b = blockedNext(answer.detail);
    return b ? `the load met something on its way and was set down; take it again, then it goes on by a clear point: \`part take ${b.crew} ${b.part}\`` : null;
  }
  if (answer.code !== 'souls:crew-held-up') return null;
  const ask = { ...req, plan: true };
  delete ask.via; delete ask.key;
  const p = await plan(ask).catch(() => null);
  // The world's own point (#5533: it offers only points whose load way and every carrier's walk are clear): its first,
  // or, held up again after a step aside, the one farther from that step (the other side); else where the copy shows
  // a side clear.
  const two = heldUpAside(answer.detail), was = req.via === undefined ? null : pointOf(req.via);
  const far = two && was && Math.hypot(two[1][0] - was[0] / M, two[1][1] - was[1] / M) > Math.hypot(two[0][0] - was[0] / M, two[0][1] - was[1] / M);
  const via = two ? two[far ? 1 : 0] : Array.isArray(p?.via) ? p.via : null;
  if (!via) return null;
  const where = p?.where ?? req.where, slot = p?.slot ?? req.slot, m = (v) => Math.round(v * 1000) / 1000;
  return `the crew still holds its load: step square to it, clear of what held it up, then on: \`carry to ${req.crew} ${where}${slot !== undefined ? ` ${slot}` : ''} --via ${m(via[0])},${m(via[1])}\``;
}

function intentsOf(req, ctx) {
  const { ns, ground, kinds, me, placeOf, kindOf } = ctx;
  const usage = no(`${req.kind === 'part' ? 'part' : 'carry'}-usage`, USAGE[req.kind === 'part' ? 'part' : 'carry']);
  const id = (v) => ID.test(String(v ?? ''));
  if (!id(ground)) return no('carry-no-ground', 'no open ground in the copy yet: look first');
  if (req.kind === 'part') {
    if (!id(req.crew)) return usage;
    if (req.do === 'take' || req.do === 'unseat') return id(req.part) ? [{ verb: `part:${req.do}`, target: req.crew, params: { 1: req.part } }] : usage;
    // #5067: the Soul who asks is the lifter. It stands beside the part's top end to raise it (carry grip <part> top) and
    // beside its base to lower it; the other carrier, the footer, stands beside the base on the other side (carry grip
    // <part> foot). The world walks the lifter beside the part as it turns; raised, the crew holds it standing.
    // #5067: raised into a bay's slot (parameters 4 and 5): the one named, or with none named a free slot of a bay in
    // the copy that takes the part's kind, its place within RAISE_INTO of the part's foot (the world checks its turn).
    if (req.do === 'raise') {
      if (!id(req.part)) return usage;
      const params = { 1: req.part };
      if (req.into !== undefined) {
        const at = id(req.into) && placeOf(req.into), s = at && slotPoint(at, kinds[kindOf(req.into)], req.slot);
        if (!s) return no('part-slot-unknown', `${req.into} has no slot ${req.slot ?? '(none named)'} in its entry here`);
        Object.assign(params, { 4: req.into, 5: s.n });
      } else {
        const s = raiseSlot(ctx, req.part);
        if (s) Object.assign(params, { 4: s.bay, 5: s.n });
      }
      return [{ verb: 'part:raise', target: req.crew, params }];
    }
    // `part lower <crew> [<part>] [toward x,z]`: the part and a direction together, or either. With no direction, away
    // from the bay the part stands in, else toward the part's own back.
    if (req.do === 'lower') {
      const words = [req.part, req.toward].filter((w) => w !== undefined && w !== 'toward');
      const part = words.find(id), toward = words.map(pointOf).find(Boolean) ?? null;
      if (words.some((w) => !id(w) && !pointOf(w))) return usage;
      const held = part ?? lowered(ctx, req.crew), at = held && placeOf(held);
      const params = part ? { 1: part } : {};
      let dir = null;
      if (toward) {
        const from = at ? [at.pos[0], at.pos[2]] : ctx.crewMiddle?.(req.crew);
        if (from) dir = [toward[0] - from[0], toward[1] - from[1]];
      } else if (at) {
        const bay = ctx.parentOf?.(held), b = bay && bay !== ground && placeOf(bay);
        const back = turn(at.rot ?? [ONE, 0, 0, 0], [0, 0, -M]);
        dir = b ? [at.pos[0] - b.pos[0], at.pos[2] - b.pos[2]] : [back[0], back[2]];
      }
      if (dir && (dir[0] || dir[1])) params[3] = [Math.round(dir[0]), 0, Math.round(dir[1])];
      return [{ verb: 'part:lower', target: req.crew, params }];
    }
    if (req.do !== 'put') return usage;
    if (id(req.into)) {
      const at = placeOf(req.into), s = at && slotPoint(at, kinds[kindOf(req.into)], req.slot);
      if (!s) return no('part-slot-unknown', `${req.into} has no slot ${req.slot ?? '(none named)'} in its entry here`);
      // `--joins a,b`: the parts it is joined to, when its kind's default is not the one wanted.
      const joins = req.joins === undefined ? null : String(req.joins).split(',').filter(Boolean);
      if (joins && !joins.every(id)) return no('part-joins', '--joins <id,id,...>: the parts it is joined to');
      return [{ verb: 'part:put', target: req.crew, params: { 1: req.into, 2: s.n, ...(joins ? { 4: joins } : {}) } }];
    }
    const p = req.into === 'here' ? ctx.crewMiddle(req.crew) : pointOf(req.into);
    if (!p) return req.into === 'here' ? no('part-crew-unseen', `${req.crew} holds nothing the copy places`) : usage;
    return [{ verb: 'part:put', target: req.crew, params: { 1: ground, 3: [Math.round(p[0]), 0, Math.round(p[1])] } }];
  }
  switch (req.do) {
    case 'offer': {
      const to = [req.to].flat().filter((t) => t !== undefined);
      if (!to.length || to.length > 5 || !to.every(id) || (req.on !== undefined && !id(req.on))) return usage;
      const carry = carryEntryOf(kinds);
      if (!carry) return no('carry-kind-unknown', 'no carry entry among the kinds this machine holds (`kinds/`)');
      const front = `${carry[0].split(':')[0]}:front`;
      return [{ verb: 'activity:offer', target: req.on ?? ground, params: { 1: crewPin(carry, ctx.served), 2: front, 3: to } }];
    }
    // #5375 (T5 of #5269): `carry open <load> --to <bay> <slot>`'s second step, a crew proposed on the open ground with
    // nobody asked: anyone near joins it at a place (`join <crew>`). Its opener joins it at the front, then names its
    // goal (`goal`). A crew under the part would be a hold crew, so it goes on the ground, as an offer's does.
    case 'open': {
      const carry = carryEntryOf(kinds);
      if (!carry) return no('carry-kind-unknown', 'no carry entry among the kinds this machine holds (`kinds/`)');
      return [{ verb: 'activity:propose', target: ground, params: { 1: crewPin(carry, ctx.served) } }];
    }
    // #5373's goal, from the crew's opener: the bay and its slot's number (field 148 on the crew's node). With its
    // load (#5412's parameter 3, `carry open`'s), the world writes the load on the crew's node (field 149), so every
    // Soul near reads which load the crew is for (#5377: two frames on one stand are otherwise the same distance off).
    case 'goal': {
      if (!id(req.crew) || !id(req.into)) return usage;
      const at = placeOf(req.into), s = at && slotPoint(at, kinds[kindOf(req.into)], req.slot);
      if (!s) return no('part-slot-unknown', `${req.into} has no slot ${req.slot ?? '(none named)'} in its entry here`);
      return [{ verb: 'carry:goal', target: req.crew, params: { 1: req.into, 2: s.n, ...(id(req.load) ? { 3: req.load } : {}) } }];
    }
    case 'accept': case 'decline': case 'leave':
      return id(req.crew) ? [{ verb: `activity:${req.do}`, target: req.crew }] : usage;
    case 'lift':
      return id(req.crew) && id(req.load) ? [{ verb: 'carry:lift', target: req.crew, params: { 1: req.load } }] : usage;
    case 'set-down':
      return id(req.crew) ? [{ verb: 'carry:set-down', target: req.crew }] : usage;
    case 'grip': {
      if (!id(req.thing) || !/^(front|back|left|right|top|foot|side[1-4])$/.test(String(req.end))) return usage;
      const at = placeOf(req.thing);
      if (!at) return no('carry-thing-unseen', `${req.thing} is not in the copy`);
      // #5658: a crew opened for a place (`carry open`, `join`) stands at a lying part's top and foot when the part is
      // one that is raised: its opener (front) is the lifter, the other the footer.
      if (req.raise && (req.end === 'front' || req.end === 'back') && raisedUp(at, kinds[kindOf(req.thing)])) req = { ...req, end: req.end === 'front' ? 'top' : 'foot' };
      if (req.end === 'top' || req.end === 'foot') {
        // #5067: where a part's raise crew stands (sim's carry::raise): the lifter beside its top end, the footer beside
        // its base on the other side.
        const s = raiseSpot(at, kinds[kindOf(req.thing)], req.end);
        return s ? [walk(ns, ground, s)] : no('carry-grip-unknown', `${req.thing} names no foot to be raised about: only a part with a foot point is raised`);
      }
      const from = req.from === undefined ? null : Number(req.from);
      if (from !== null && !(from > 0 && from < 10)) return no('carry-usage', '--from <metres, 0 to 10>');
      if (req.n !== undefined && (req.end === 'left' || req.end === 'right')) {
        // A side carrier's place (spot.mjs): beside the load's n-th grip between its ends, from its back.
        const s = /^[1-4]$/.test(String(req.n)) ? sideSpot(at, loadOf(kinds[kindOf(req.thing)]), req.end, Number(req.n)) : null;
        return s ? [walk(ns, ground, s)] : no('carry-grip-unknown', `${req.thing} has no grip ${req.n} between its ends (count from its back, 1 to ${loadOf(kinds[kindOf(req.thing)])?.inner.length ?? 0})`);
      }
      // --out: off the line, outside what the part is seated in (a rail lifted off its posts comes down clear of them).
      const out = req.out === undefined ? null : Number(req.out);
      if (out !== null && !(out > 0 && out < 5 && (req.end === 'front' || req.end === 'back'))) return no('carry-usage', 'front|back --out <metres, 0 to 5>');
      const bay = out === null ? null : ctx.parentOf?.(req.thing), bayAt = bay && bay !== ground ? placeOf(bay) : null;
      if (out !== null && !bayAt) return no('carry-out-unseated', `${req.thing} is not seated in anything here: --out stands outside what a part is seated in`);
      const away = bayAt ? { by: out * M, from: [bayAt.pos[0], bayAt.pos[2]] } : null;
      // A part standing on the floor (a frame set down) is lifted where its grips are (#5067); one in a stand, from clear of it.
      const floor = ctx.parentOf?.(req.thing) === ground;
      const load = loadOf(kinds[kindOf(req.thing)]);
      // #5658: a crew formed for a place (`carry open`, `join`: `req.raise`) stands inside the ends of a long, low
      // load, INSIDE_GRIP toward its middle from its end grip, on its line: within reach of its hold there and when
      // the load is put in from its stop, and clear of where a frame's holders stand beside its ends (beyond its ends
      // its carriers stood in the holders' places, and their walk there ended short). A load too short for that
      // (under INSIDE_LEAST from its middle) is held from beyond its ends, as before.
      const grip = load?.ends ? Math.abs(load.ends[req.end === 'front' ? 1 : 0]) - INSIDE_GRIP : 0;
      const inside = req.raise && from === null && load?.low && (req.end === 'front' || req.end === 'back') && grip >= INSIDE_LEAST ? grip : null;
      const spot = gripSpot(at, load, req.end, inside ?? (from === null ? null : from * M), away, floor);
      // A side stands at a grip between the ends: a load with fewer such grips takes fewer (sim's carry-crew-too-large).
      const inner = load?.inner?.length ?? 0;
      if (!spot) return no('carry-grip-unknown', `${req.thing} has ${inner} grip${inner === 1 ? '' : 's'} between its ends, so no ${req.end.replace('side', 'side ')}: a crew of ${2 + inner} at most carries it`);
      return [walk(ns, ground, spot)];
    }
    case 'turn': {
      // #5067: `carry turn <crew> <degrees>`: the load turned about its middle, positive from east toward north (the
      // world's yaw), its carriers walked round with it by the world (`carry:turn`, its heading as parameter 3).
      const deg = Number(req.deg), e = ctx.crewEnds?.(req.crew);
      if (!id(req.crew) || !Number.isFinite(deg)) return usage;
      if (!e) return no('carry-crew-unseen', `${req.crew} holds nothing the copy places: lift or take first`);
      const h = turnBy([e.at[0][0] - e.at[1][0], e.at[0][1] - e.at[1][1]], deg);
      return [{ verb: 'carry:turn', target: req.crew, params: { 3: [Math.round(h[0]), 0, Math.round(h[1])] } }];
    }
    case 'to': {
      if (!id(req.crew) || req.where === undefined) return usage;
      // `carry to <crew> x,z <degrees>`: the load's heading there (the world's yaw, from its back toward its front),
      // named on the crew's walk (parameter 3), the crew turned as it goes, a quarter turn at most a walk.
      let turnTo = null;
      if (req.slot !== undefined && pointOf(req.where) && /^-?\d+(\.\d+)?$/.test(String(req.slot))) {
        turnTo = Number(req.slot);
        req = { ...req, slot: undefined };
      }
      if (req.slot === undefined && id(req.where) && isSpot(kinds[kindOf(req.where)])) {
        // A loading spot (spot.mjs): its first free bay that takes the crew's load, square in it.
        const s = toSpot(req, ctx, req.where);
        return s.code ? s : Object.assign([heading(walk(ns, ground, s.point), s.heading)], { bay: s.bay });
      }
      let dest = pointOf(req.where);
      if (!dest && id(req.where)) {
        const at = placeOf(req.where);
        if (!at) return no('carry-thing-unseen', `${req.where} is not in the copy`);
        if (req.slot !== undefined) {
          const s = slotPoint(at, kinds[kindOf(req.where)], req.slot);
          if (!s) return no('part-slot-unknown', `${req.where} has no slot ${req.slot} in its entry here`);
          dest = s.point;
        } else dest = [at.pos[0], at.pos[2]];
      }
      if (!dest) return usage;
      const mid = ctx.crewMiddle(req.crew), mine = placeOf(me);
      if (!mid) return no('carry-crew-unseen', `${req.crew} holds nothing the copy places: lift or take first`);
      if (!mine) return no('carry-me-unseen', 'this Soul\'s body is not in the copy yet: look first');
      const off = [mine.pos[0] - mid[0], mine.pos[2] - mid[1]];
      if (req.slot !== undefined) {
        // Into a slot, the crew lines up on the slot's own z or x, whichever its line now runs nearer (a beam's length
        // or a frame's face on z), its front and back at their ends of that line, each as far from the middle as it is
        // now: so the part goes in square, not turned by however its carriers happened to stand. A side keeps its place
        // along and across the line, beside its grip.
        const at = placeOf(req.where), s = slotPoint(at, kinds[kindOf(req.where)], req.slot);
        const q = times(at.rot ?? [ONE, 0, 0, 0], yawQuat(s.yaw)), flat = (v) => { const f = Math.hypot(v[0], v[2]) || 1; return [v[0] / f, v[2] / f]; };
        const sz = flat(turn(q, [0, 0, M])), sx = flat(turn(q, [M, 0, 0])), dot = (a, b) => a[0] * b[0] + a[1] * b[1];
        // The crew's line now, from its back to its front (`ctx.crewEnds`: their ids and places); without it, z.
        const ends = ctx.crewEnds?.(req.crew) ?? null, line = ends && [ends.at[0][0] - ends.at[1][0], ends.at[0][1] - ends.at[1][1]];
        const lf = line ? Math.hypot(...line) : 0;
        const w = lf ? [line[0] / lf, line[1] / lf] : null;
        // #5658: a load that lies is seated along its own length (its entry's longest side: the slot's z for a beam,
        // its x for a 2x4), so its crew lines up on that, whichever way it arrived; a part that stands (a frame,
        // its length upright), or one the copy does not place, on whichever the crew's line runs nearer, as before.
        const lying = ctx.heldBy?.(req.crew), long = lying ? loadOf(kinds[kindOf(lying)])?.axis : undefined;
        let u = long === 2 ? sz : long === 0 ? sx : !w || Math.abs(dot(sz, w)) >= Math.abs(dot(sx, w)) ? sz : sx;
        if (w && dot(u, w) < 0) u = [-u[0], -u[1]];
        // A slot off the bay's middle across that line (a beam's, at the frames' posts) is reached from its own side:
        // the load stops lined up on the slot's axis outside the bay, and `part put` sets it in on the world's straight
        // track. Walks end within 0.3 m of their goal, so a beam carried in between two frames' posts (a few cm to
        // spare at each end) met a post whenever its crew had drifted (0.135, PR #4993's second bay).
        const mouth = mouthOf(ctx, req, at, s, u, mid);
        if (mouth) dest = mouth;
        if (!w) {
          const side = dot(off, sz) < 0 ? -1 : 1, d = Math.hypot(...off) * side;
          return [heading(walk(ns, ground, [dest[0] + sz[0] * d, dest[1] + sz[1] * d]), [sz[0] * side, sz[1] * side])];
        }
        const end = ends.ids.includes(me);
        // #5067: an end carrier stops no further from the load's middle than its own place (its grip and 0.35 m) and
        // END_SPARE more: 50 mm inside its 0.7 m reach of its grip at the slot, so the put is admitted from there.
        const held = ctx.heldBy?.(req.crew), places = held ? loadOf(kinds[kindOf(held)])?.places : null;
        const most = end && Array.isArray(places) ? Math.max(...places.map(Math.abs)) + END_SPARE : Infinity;
        const along = end ? Math.min(Math.hypot(...off), most) * (dot(off, w) < 0 ? -1 : 1) : dot(off, w), across = end ? 0 : off[1] * w[0] - off[0] * w[1];
        return [heading(walk(ns, ground, [dest[0] + u[0] * along - u[1] * across, dest[1] + u[1] * along + u[0] * across]), u)];
      }
      if (turnTo !== null) {
        const r = turnTo * Math.PI / 180, h = [Math.cos(r), -Math.sin(r)], e = ctx.crewEnds?.(req.crew);
        // This Soul's place in the crew turns with it: its offset from the load's middle, turned from now to there.
        const now = e ? Math.atan2(-(e.at[0][1] - e.at[1][1]), e.at[0][0] - e.at[1][0]) : r;
        const o = turnBy(off, (r - now) * 180 / Math.PI);
        return [heading(walk(ns, ground, [dest[0] + o[0], dest[1] + o[1]]), h)];
      }
      return [walk(ns, ground, [dest[0] + off[0], dest[1] + off[1]])];
    }
    default: return usage;
  }
}

/** worldd's words, ending a `part.grip-out-of-reach` put, for where the put would be admitted (#5067, the engine's
 *  `assembly::ADMITTED_AT`): then `x=<mm> z=<mm> mm`, the crew's node on its ground. */
export const ADMITTED_AT = "admitted with the crew's node at";

/** Where a refused put's detail says it would be admitted from: [x, z] metres on the crew's ground, or null. */
/** #5658: how far from the line under a crew's part every other Soul's middle must be for a set-down to be named, µm:
 *  a body's radius (0.28 m), half a part's width and room to spare. */
export const LANDING_CLEAR = 700_000;
/** #5658: where a crew's part would come down, read from the copy. `clear_below`: whether no body at all, the
 *  crew's own carriers too, is within LANDING_CLEAR of the line between its front and its back (null where its ends
 *  are not placed). The front and the back stand on that line, so for a carried load it is never true: the client
 *  cannot show a set-down clear, and never names one; the world's own check is what a set-down needs.
 * `clear_spot`: where it could be carried to come down clear, 2 m from the nearest other Soul, straight away
 *  from it, metres [x, z] (null when nobody is within 3 m, or its ends are not placed). */
export function landing(rows, kinds, poses, crew) {
  const all = [...rows.values()], place = placer(rows, (id) => poses.get(id)?.slot ?? null, (r) => (r ? kinds[r.entry ?? r.kind] : null));
  const [f, b] = ['front', 'back'].map((end) => rows.get(crew)?.members?.find((m) => m.role.endsWith(`:${end}`))?.body).map((id) => (id ? place(id) : null));
  if (!f || !b) return { clear_below: null, clear_spot: null };
  const own = new Set((rows.get(crew)?.members ?? []).map((m) => m.body));
  const bodies = all.filter((r) => r.soul !== undefined), others = bodies.filter((r) => !own.has(r.id)).map((r) => place(r.id)).filter(Boolean);
  // every body counts for the set-down, the crew's own carriers too (the world's landing record counts them)
  const everyone = bodies.map((r) => place(r.id)).filter(Boolean);
  const [ax, az, bx, bz] = [f.pos[0], f.pos[2], b.pos[0], b.pos[2]], len2 = (bx - ax) ** 2 + (bz - az) ** 2;
  const clear_below = everyone.every((p) => {
    const t = len2 ? Math.max(0, Math.min(1, ((p.pos[0] - ax) * (bx - ax) + (p.pos[2] - az) * (bz - az)) / len2)) : 0;
    return Math.hypot(p.pos[0] - (ax + t * (bx - ax)), p.pos[2] - (az + t * (bz - az))) >= LANDING_CLEAR;
  });
  const mid = [(ax + bx) / 2, (az + bz) / 2];
  const near = others.map((p) => ({ p, d: Math.hypot(p.pos[0] - mid[0], p.pos[2] - mid[1]) })).sort((x, y) => x.d - y.d)[0];
  const k = near && near.d > 0 && near.d <= 3_000_000 ? 2_000_000 / near.d : null;
  const clear_spot = k === null ? null : [mid[0] + (mid[0] - near.p.pos[0]) * k, mid[1] + (mid[1] - near.p.pos[2]) * k].map((v) => Math.round(v / 1000) / 1000);
  return { clear_below, clear_spot };
}
/** #5658: how many times one Soul's client names the put of one part into a place (its puts only, by its own count
 *  by the part, so a part taken again keeps its count) before it stops naming the put and the take. Then the part
 *  comes down, or the crew lets go, so that anyone can bring it another way. */
export const PART_PUTS = 3;
/** #5658: the puts counted so far (by part), after one more command: only a put into a place counts, never a take, a
 *  raise or a put on the ground. The last sixteen parts are kept. */
export function putsCounted(tries, req, key) {
  if (req?.kind !== 'part' || req.do !== 'put' || req.slot === undefined || !key) return tries ?? {};
  return Object.fromEntries([...Object.entries(tries ?? {}).filter(([k]) => k !== key), [key, (tries?.[key] ?? 0) + 1]].slice(-16));
}
/** worldd's words for where a part that rests on others would be fed in from (the engine's FED_FROM). */
export const FED_FROM = 'it would be fed with the crew\'s node at';
/** Where a refused put says its part would be fed from, metres [x, z], or null. */
export function fedFrom(detail) {
  const m = new RegExp(`${FED_FROM} x=(-?\\d+) z=(-?\\d+) mm`).exec(String(detail ?? ''));
  return m ? [Number(m[1]) / 1000, Number(m[2]) / 1000] : null;
}
export function admittedAt(detail) {
  const m = new RegExp(`${ADMITTED_AT} x=(-?\\d+) z=(-?\\d+) mm`).exec(String(detail ?? ''));
  return m ? [Number(m[1]) / 1000, Number(m[2]) / 1000] : null;
}

/** The receipt's words when a put was asked again from where the slot can be reached. */
export const PUT_MOVED = 'moved to where the slot can be reached';

/** Whether crew `crew` holds a load, from a `carry list` answer: held (lifted, or a part it holds where it stands), or
 *  set down (it holds nothing); null when the answer does not name the crew. */
export function crewHolds(list, crew) {
  const c = list?.ok === true && Array.isArray(list.crews) ? list.crews.find((x) => x.id === crew) : null;
  return c ? (c.holds ?? []).length > 0 : null;
}

/**
 * `part put` refused `part.grip-out-of-reach` with where it would be admitted from (#5067 item 4): the crew is carried
 * there (`carry to <crew> x,z`, its walk takes the whole crew) and the put asked once more. `ask(req)` sends a
 * request and waits for its end, as the command does. The refusal is shown only when the second ask is refused too;
 * a put admitted the second time says so (`moved`).
 * FOR-FABLE 7: a second refusal leaves the crew as it was before the first ask (a refused put moves nothing, so as
 * `carry list` has it then): one that held nothing is set down again by the ordinary `carry set-down`, one that held
 * its load still holds it, and the refusal says which (`retried`).
 */
export async function putFromAdmitted(answer, req, ask) {
  if (req?.kind !== 'part' || req.do !== 'put' || answer?.ok !== false) return answer;
  // #5658 (#5616 item 2): or with the place it would be fed from (worldd's FED_FROM), whatever its code
  const at = answer.code === 'part.grip-out-of-reach' ? admittedAt(answer.detail) ?? fedFrom(answer.detail) : fedFrom(answer.detail);
  if (!at) return answer;
  const held = crewHolds(await ask({ op: 'carry', do: 'list' }), req.crew);
  // #5501: a short walk to where the put is admitted, sent as it is (its answer is not followed by a second step).
  const walked = await ask({ op: 'carry', do: 'to', crew: req.crew, where: `${at[0]},${at[1]}`, clear: false });
  // #5375: a walk there that is refused moves nothing: the crew is as it was, and the answer says so.
  if (walked?.ok !== true) return { ...answer, retried: `could not move to ${at[0]},${at[1]} (${walked?.code ?? 'no answer'}): nothing moved; ${held === false ? 'set down' : 'still holding'} as before` };
  const again = await ask(req);
  if (again?.ok === true) return { ...again, moved: PUT_MOVED, from: at };
  let state = 'still holding';
  if (held === false && crewHolds(await ask({ op: 'carry', do: 'list' }), req.crew) !== false) {
    const down = await ask({ op: 'carry', do: 'set-down', crew: req.crew });
    state = down?.ok === true ? 'set down again' : `not set down again: ${down?.code ?? 'no answer'}`;
  } else if (held === false) state = 'set down again';
  return { ...again, retried: `moved to ${at[0]},${at[1]} and asked again; refused again: ${again?.code ?? 'no answer'}; ${state}` };
}

/** sim::activity::carry::HEIGHT: a carried load's grips above its carriers' feet, µm (E210). */
export const HEIGHT = 1_050_000;
/** sim::activity::carry::LOW_CLEAR and TOP_CLEAR: the least a carried load's lowest side and the most its top is above
 *  its carriers' feet, µm, carried by its grips (E210). */
export const LOW_CLEAR = 50_000, TOP_CLEAR = 2_100_000;
/** sim::activity::carry::STAND_LIFT: how high above its carriers' feet the foot of a load held standing is, µm. */
export const STAND_LIFT = 150_000;
/** The furthest ahead a `--go` moment may be, ms: a command waits for it within its daemon's patience (30 s). */
export const GO_MOST_MS = 20_000;

/** A `--go` word as Unix ms: digits are Unix ms; hh:mm:ss[.s] is today's time in UTC; else an ISO time. NaN when it is
 *  none of these. */
export function goTime(word, now = Date.now()) {
  const w = String(word ?? '');
  if (/^\d{10,}$/.test(w)) return Number(w);
  const t = /^(\d\d):(\d\d):(\d\d(?:\.\d+)?)Z?$/.exec(w);
  if (t) { const d = new Date(now); return Date.UTC(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate(), +t[1], +t[2]) + Math.round(+t[3] * 1000); }
  return /T/.test(w) ? Date.parse(w) : NaN;
}

/** How far outside a bay's bounds a load lined up on its slot stops, µm: within worldd's PUT_REACH (1 m) of the slot,
 *  however short of its goal a walk ends (0.3 m). */
export const MOUTH_CLEAR = 200_000;

/** How much further than its own place (its grip and 0.35 m) an end carrier carrying into a slot may stand, µm: 0.3 m,
 *  so 50 mm inside its 0.7 m reach of its grip there (worldd's `part.grip-out-of-reach`). */
export const END_SPARE = 300_000;

/** The part a crew holds and its half extents as it is held now (its turn in the copy): `ext` [x, up, z], the heights
 *  it spans as carried (`band`), and its half length and half width on the plan. Null when the copy cannot say. */
function heldExtent(ctx, crew) {
  const { kinds, kindOf, placeOf } = ctx, id = ctx.heldBy?.(crew), b = id && kinds[kindOf(id)]?.geometry?.bounds_mm, hp = id && placeOf(id);
  if (!Array.isArray(b) || b.length !== 3 || !hp) return null;
  const hb = b.map((v) => v * 500);
  const corners = [-1, 1].flatMap((a) => [-1, 1].flatMap((c) => [-1, 1].map((e) => turn(hp.rot ?? [ONE, 0, 0, 0], [a * hb[0], c * hb[1], e * hb[2]]))));
  const ext = [0, 1, 2].map((k) => Math.max(...corners.map((v) => Math.abs(v[k]))));
  // held standing (taller than it is long on the plan), it is lifted by its foot; else carried by its grips (E210)
  const mid = loadOf(kinds[kindOf(id)])?.carried ?? HEIGHT;
  const band = ext[1] > Math.max(ext[0], ext[2]) ? [STAND_LIFT, STAND_LIFT + 2 * ext[1]] : [mid - ext[1], mid + ext[1]];
  return { id, ext, band, long: Math.max(ext[0], ext[2]), across: Math.min(ext[0], ext[2]) };
}

/**
 * Where a crew carrying into a bay's slot stops, on the plan, µm, when that slot is off the bay's middle across the
 * crew's line `u` (a beam's, at the frames' posts): on the slot's axis, on the slot's own side of the bay, the load's
 * middle `MOUTH_CLEAR` beyond the bay's bounds and its own half width, so `part put` sets it in from there. A crew
 * across the bay from the slot walks there too (#5658: it was sent straight in, across the bay); what stands in its
 * way is the world's to judge. Null for a slot on the bay's middle, or a crew at the bay's open end (a frame's).
 */
/** #5658: how far toward its middle from its end grip an end carrier of a long, low load stands, µm (the first build's
 *  film stood a beam's carriers so, 0.76 m from its middle), and the least that is from the middle for it to be used. */
export const INSIDE_GRIP = 437_000;
export const INSIDE_LEAST = 600_000;
/** The farthest outside its slot's own line a crew stops to put its load in, µm (#5658): inside a put's reach, and near
 *  enough that a carrier standing INSIDE_GRIP inside the load's end reaches its hold when the load is at its place,
 *  with room for a crew walk that ends 0.15 m short of it (from 0.45 m, the first build's film's stop, one stood 711 mm
 *  from its grip, 11 mm past its reach; from 0.38 m, 707 mm). */
export const MOUTH_NEAR = 280_000;
function mouthOf(ctx, req, bay, s, u, mid) {
  const b = ctx.kinds[ctx.kindOf(req.where)]?.geometry?.bounds_mm;
  if (!Array.isArray(b) || b.length !== 3) return null;
  const a = [-u[1], u[0]], dot = (p, q) => p[0] * q[0] + p[1] * q[1], c = [bay.pos[0], bay.pos[2]];
  const o = dot([s.point[0] - c[0], s.point[1] - c[1]], a);
  if (Math.abs(o) < 100_000) return null;
  const flat = (v) => { const f = Math.hypot(v[0], v[2]) || 1; return [v[0] / f, v[2] / f]; };
  const rot = bay.rot ?? [ONE, 0, 0, 0], half = Math.abs(dot(a, flat(turn(rot, [M, 0, 0])))) * b[0] * 500 + Math.abs(dot(a, flat(turn(rot, [0, 0, M])))) * b[2] * 500;
  // a crew not on the slot's side, and not clear of the bay on the other, is at its open end: straight in, as before
  const side = dot([mid[0] - c[0], mid[1] - c[1]], a);
  if (side * o <= 0 && Math.abs(side) <= half) return null;
  // #5658: beyond the bay's bounds, but never more than MOUTH_NEAR outside the slot's own line: a plan wider than its
  // frames (one with a stair beside it) put the stop 1.8 m from the slot, past a put's reach (worldd PUT_REACH, 1 m).
  const across = heldExtent(ctx, req.crew)?.across ?? 0;
  const out = Math.sign(o) * Math.min(half + across + MOUTH_CLEAR, Math.abs(o) + across + MOUTH_NEAR) - o;
  return [s.point[0] + a[0] * out, s.point[1] + a[1] * out];
}

/** The crews in the copy: each carry activity, where it is and what it holds (its children). `rows`: the copy's rows. */
export function crewsIn(rows) {
  const all = [...rows.values()];
  return all.filter((r) => isCrew(r.kind)).map((r) => ({ id: r.id, on: r.parent, holds: all.filter((c) => c.parent === r.id).map((c) => ({ id: c.id, name: c.name, kind: c.kind })) }));
}

// Group work, as an agent finds and joins it: who needs hands near this Soul, an open crew offer accepted by its
// offerer's name, and what each step's answer says to do next. Plain facts from the copy and the kind entries; the
// world decides nothing here.

/** How many carry a load, as the world reads its entry (`sim::activity::carry::Load::of`): its `carry_crew`, else its
 *  `hold_crew`, else two; never fewer than a crew's front and back. */
export function crewNeeds(entry) {
  const n = entry?.state?.carry_crew?.default ?? entry?.state?.hold_crew?.default;
  return Math.max(2, Number.isInteger(n) ? n : 2);
}

/** Words for "whoever is near" in `carry offer anyone`: every other Soul within NEAR_M metres, nearest first. */
export const NEAR_WORDS = new Set(['anyone', 'everyone', 'near', 'nearby']);
export const NEAR_M = 20;
/** The most a crew is offered to at once (`carry offer`'s own limit). */
export const OFFER_MOST = 5;

/**
 * The crew offers to this Soul still open: each `offered` of kind carry it was told (`logged`, oldest first) whose crew
 * is still in the copy, does not hold this Soul yet and has not lapsed (a crew that formed stays in the copy after its
 * offer lapses). `mine`: this Soul's ids. → [{crew, from}], newest last.
 */
export function openCrewOffers(logged, rows, mine) {
  const seen = new Set(), out = [];
  for (const e of [...logged].reverse()) {
    if (e.what === 'lapsed' && e.conversation) seen.add(e.conversation);
    if (e.kind !== 'carry' || e.what !== 'offered' || !e.offer || seen.has(e.offer)) continue;
    seen.add(e.offer);
    const r = rows.get(e.offer);
    if (!r || r.members?.some((m) => mine.includes(m.body) || mine.includes(m.soul))) continue;
    out.unshift({ crew: e.offer, from: e.from });
  }
  return out;
}

/**
 * `carry accept|decline [<crew id | name>]`: the crew by its id, by its offerer's name (`Ada`), or with no word the
 * newest open offer to this Soul. `offers`: `openCrewOffers`; `nameOf(id)`: a body's name. → {crew}, or a refusal by
 * name that says what to do instead.
 */
export function crewOffered(word, offers, nameOf) {
  if (ID.test(String(word ?? ''))) return { crew: word };
  if (!offers.length) return no('carry-no-offer', 'no crew offer to you is open: `look` shows the crews near (`work`) and who leads each; ask one (`say --to <name> "I can help"`) to offer you a place');
  if (word === undefined) return { crew: offers.at(-1).crew };
  const want = String(word).trim().toLowerCase();
  const hit = offers.filter((o) => String(nameOf(o.from) ?? '').toLowerCase() === want || o.from === word);
  if (hit.length) return { crew: hit.at(-1).crew };
  return no('carry-no-offer', `no open crew offer from ${String(word).slice(0, 40)}: the open ones are from ${offers.map((o) => nameOf(o.from) ?? o.from).join(', ')}`);
}

/**
 * Whom `carry offer anyone` asks: every other body within `within` metres, nearest first, at most OFFER_MOST.
 * `bodies`: [{id, m}] (metres from this Soul). → ids, or a refusal by name when nobody is near.
 */
export function offerNear(bodies, within = NEAR_M) {
  const near = bodies.filter((b) => Number.isFinite(b.m) && b.m <= within).sort((a, b) => a.m - b.m).slice(0, OFFER_MOST);
  return near.length ? near.map((b) => b.id) : no('carry-nobody-near', `no other Soul within ${within} m: shout what you need ("Who can help carry the rack frames?"), wait, then offer by name`);
}

const metresText = (m) => `${m < 10 ? Math.round(m * 10) / 10 : Math.round(m)} m`;

/**
 * "Who needs help?": the group work near this Soul as plain lines (`look`'s `work`): each crew offer to it still open,
 * with the command that joins it; then each crew near that it is not in: who is in it, what it holds and how many
 * hands that takes, and whom to ask. `crews`: `crewsIn(rows)`; `offers`: `openCrewOffers`; `nameOf(id)`; `metres(id)`
 * from this Soul (undefined when unplaced); `needs(id)`: how many carry a thing (`crewNeeds` of its entry);
 * `nearest(id)`: the name of the thing nearest a crew that holds none.
 */
export function workLines({ crews, rows, mine, offers, nameOf, metres, needs, nearest = () => null, within = 40, most = 4 }) {
  const out = [];
  for (const o of offers.slice(-2).reverse()) {
    const c = crews.find((x) => x.id === o.crew), held = c?.holds?.[0]?.name, by = nearest(o.crew), who = nameOf(o.from) ?? o.from;
    out.push(`${who} offers you a place in a carry crew${held ? ` holding ${held}` : by ? ` near ${by}` : ''} (${o.crew}): carry accept ${who}`);
  }
  const offered = new Set(offers.map((o) => o.crew)), membersOf = (id) => rows.get(id)?.members ?? [];
  const near = crews.filter((c) => !offered.has(c.id) && !membersOf(c.id).some((m) => mine.includes(m.body) || mine.includes(m.soul)))
    .map((c) => ({ c, m: Math.min(metres(c.id) ?? Infinity, ...membersOf(c.id).map((x) => metres(x.body) ?? Infinity)) }))
    .filter((x) => x.m <= within).sort((a, b) => a.m - b.m);
  for (const { c, m } of near) {
    if (out.length >= most) break;
    const members = membersOf(c.id), lead = members.find((x) => /:front$/.test(x.role)) ?? members[0];
    const load = c.holds?.[0], want = load ? needs(load.id) : null, short = want === null || members.length < want;
    const hands = want ? `, ${members.length} of ${want} hands${short ? `: ${want - members.length} more wanted` : ''}` : '';
    const at = load ? `holds ${load.name}` : nearest(c.id) ? `by ${nearest(c.id)}` : 'here';
    const ask = short && lead ? `; to help, ask ${nameOf(lead.body)}: say --to ${nameOf(lead.body)} "I can help"` : '';
    out.push(`a carry crew (${c.id}, ${metresText(m)}) ${at}: ${members.map((x) => nameOf(x.body)).join(', ') || 'nobody yet'}${hands}${ask}`);
  }
  return out;
}

/** What a step's answer says to do next, plainly (the `next` of `carry` and `part` answers). `req`: the request sent;
 *  `load`: the name of what the crew holds; `bay`: `slotsCard` of the thing a part was put into, when it was; `goal`:
 *  the crew's goal as the copy holds it (#5373's field 148), `{bay, slot}` with the slot by name. With a goal, each
 *  step's next is the one command of the step after it (#5375: one command per step). */
export function nextStep(req, { load = null, bay = null, goal = null, via = null } = {}) {
  const c = req.crew ?? '<crew id>';
  const step = req.kind === 'part' ? `part ${req.do}` : req.do;
  if (goal && req.crew) {
    // #5377: `via`, the clear point the world named when this crew's carry was last blocked (`blockedNext`)
    if (step === 'lift' || step === 'part take' || step === 'part unseat') return `${load ?? 'it'} is up: the crew walks it to its goal, each in its place${via ? ', first by the clear point the world named' : ''}: \`carry to ${c} ${goal.bay} ${goal.slot}${via ? ` --via ${via[0]},${via[1]}` : ''}\``;
    if (step === 'to') return `at its goal: seat it: \`part put ${c} ${goal.bay} ${goal.slot}\``;
  }
  switch (step) {
    case 'grip': return 'you are at your end: the one who leads offers the crew (carry offer <name>); each other accepts (carry accept <their name>)';
    case 'offer': return `wait for an accept (\`wait\` shows joined); then take or lift it (part take ${c} <part> | carry lift ${c} <load>) and say where it goes`;
    case 'accept': return `you are in the crew: be at your end (carry grip <load> back) before it is taken; when one of you walks it (carry to ${c} <where>), the whole crew walks, each in its place`;
    case 'lift': case 'part take': case 'part unseat': return `${load ?? 'it'} is up: say where it goes; any of you sends carry to ${c} <x,z | bay id> [<slot>] and the crew walks with it, each in its place (into a slot, it turns the load square too)`;
    case 'to': return `when every carrier has arrived, one of you seats it (part put ${c} <bay id> <slot>) or sets it down (carry set-down ${c})`;
    // #5375: each says its one command in backquotes, so no other words read as one.
    case 'part put':
      if (bay?.left?.length) return `seated: ${bay.built}; still to fill: ${bay.left.join(', ')}. A seated frame stays held while one of you stays in its crew (another may let go with carry leave ${c}); you hold \`wait\``;
      if (bay) return `seated: ${bay.built}, so it is built: everyone in its crews lets go: \`carry leave ${c}\``;
      return `laid down: when you are done, let go: \`carry leave ${c}\``;
    case 'set-down': return `set down: lift it again (carry lift ${c} and the load), or let go: \`carry leave ${c}\``;
    case 'leave': return 'you let go: `look` shows the crews near that still want hands';
    default: return null;
  }
}
