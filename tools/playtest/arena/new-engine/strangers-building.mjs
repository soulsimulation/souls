// The strangers' rack building (E401, #5442): E305's empty world, its two-bay plan (`mars:deck_row_2`) and all 26 of its
// parts, lying, placed by the creator before any seat starts. The creator then ends: nothing is placed, moved or said
// after that, and no Soul is given a step. Also the goal the judge reads from the public stream.
//
// The operations are E305's driver's own (rack-bay/first-build.mjs: `partsBatch`, `frameBatch`, `sheetsBatch`), with two
// changes. The plan's title is the thing the owners' message names ("rack building"; titles are the creator's to give).
// And E305 lays a frame just before its raise and a bay's sheets once its 2x4s are in: laid all at once, seven parts
// would lie on another part or on a place of the plan. Those seven (`MOVED`) lie on open ground on the same side
// instead, at least a metre from everything else; the other 19 lie where E305 lays them (strangers-building.test.mjs).
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { REPO_ROOT } from '../../../lib/paths.mjs';
import { FACTS, PLAN, ROW, frameBatch, partsBatch, places, sheetsBatch } from '../../rack-bay/first-build.mjs';
import { pairCreator } from '../../rack-bay/rack-bay.mjs';
import { isCrew } from '../../../../v2/client/src/carry/carry.mjs';
import { F_KEPT, holdersOf } from './holders.mjs';

export { FACTS };
/** The plan's title, as Souls see it. */
export const TITLE = 'rack building';
/** The way each frame lies (its top toward −z or +z), as E305 lays it. */
export const FRAME_DIR = { frame_1: -1, frame_2: -1, frame_3: 1 };
/** The parts that don't lie where E305 lays them, and the middle of each, metres from the row's middle [x, z]. */
export const MOVED = {
  frame_2: [2.3, -5.7], beam_1_low_l: [-4.5, -1.4], beam_1_high_l: [-5.6, -1.4],
  sheet_1_1: [4.9, -4.3], sheet_1_2: [-6.2, -4.4], sheet_2_1: [2.6, 4.5], sheet_2_2: [-2.6, 4.6],
};

/** The two-bay case's own moved parts (#5442, 7288509783), as MOVED: the same seven, which at E305's points would lie
 *  on a place of the plan, each at the nearest point (0.1 m steps) to E305's where it lies on no part, no place and no
 *  start, every carrier's place (the client's own `gripSpot`, and `raiseSpot` for frames 1 and 3) is on clear ground,
 *  and no carrier of any part has its body on it, nor any of its carriers on another part (sim's `END_CLEAR`, 0.34 m:
 *  what keeps a carrier's body off its own load). The other 19 lie where E305 lays them. `frame_2` can't start at its
 *  foot's place: it would lie on `frame_1` (3.658 m frames, 2.896 m apart), so it needs #5651's way up. */
export const MOVED_TWO_BAYS = {
  frame_2: [2, -5.389], beam_1_low_l: [-3.5, -1.448], beam_1_high_l: [-3.6, -1.448],
  sheet_1_1: [4.3, -3.66], sheet_1_2: [-4.9, 0.359], sheet_2_1: [-2.3, 4.136], sheet_2_2: [2.3, 4.155],
};

/** The creator's edits, in order: the plan with the beams, the 2x4s and the stair; each frame; the sheets.
 *  → [{what, ops}], each `ops` one `souls-god.mjs batch` (all or none) */
export function layout(ground, moved = MOVED) {
  const batches = [{ what: 'the plan, the beams, the 2x4s and the stair', ops: partsBatch(ground) },
    ...Object.entries(FRAME_DIR).map(([name, dir]) => ({ what: name, ops: frameBatch(ground, name, dir) })),
    { what: 'the sheets', ops: sheetsBatch(ground) }];
  for (const op of batches.flatMap((b) => b.ops)) {
    if (op.kind === 'mars:deck_row_2') op.title = TITLE;
    const to = moved[op.title.replaceAll(' ', '_')];
    if (to) op.at = [ROW[0] + to[0], 0, ROW[1] + to[1]];
  }
  return batches;
}

/** The plan's places by number, from 1, in the entry's own order (`replica::kinds::entry`): [{name, kind}]. */
export const PLACES = Object.entries(JSON.parse(readFileSync(join(REPO_ROOT, PLAN), 'utf8')).slots).map(([name, s]) => ({ name, kind: s.kinds[0] }));
/** Bay 1: its two frames, four beams, five 2x4s, two sheets and the stair, as the one-bay plan (`mars:deck_bay`) has. */
export const BAY_1 = PLACES.map((p) => p.name).filter((n) => /^(frame_[12]|(beam|joist|sheet)_1_.*|stair)$/.test(n));
/** The goal: bay 1's places. Bay 2's are reported only. */
export const GOAL = { kind: /(^|:)deck_row_2(@|$)/, slots: BAY_1.length, places: PLACES, first: new Set(BAY_1) };

/** The two-bay case's goal: all 26 places, as E401.2 says. Bay 1 is `wholeBuilding`'s own line and never the pass. */
export const GOAL_26 = { kind: GOAL.kind, slots: PLACES.length, places: PLACES, first: new Set(PLACES.map((p) => p.name)) };

const plain = (kind) => String(kind ?? '').split('@')[0];
const isBody = (n) => /^souls:body/.test(String(n?.kind ?? ''));
/** A place of the plan, mm, for `holdersOf`; any other kind's isn't known here (its node may say its own). */
const ENTRY_MM = Object.values(JSON.parse(readFileSync(join(REPO_ROOT, PLAN), 'utf8')).slots).map((s) => s.at_mm);
export const slotMm = (kind, n) => (kind === 'mars:deck_row_2' ? ENTRY_MM[n - 1] ?? null : null);

/**
 * E401.2 from the public stream: every place filled, every Soul free and nothing left held. `j`: strangers.mjs's
 * `judgeNodes` for GOAL_26; `souls`: the run's Souls (`soul-<id>`, as the stream says whose each body is); `laid`: the ids of the parts the creator laid, as the
 * stream showed them before any seat started. A place counts only when one of those fills it: anything else in the
 * plan is `fake`. A Soul the stream doesn't show can't be called free. A crew's members, its kept shares, a load in
 * its slot and a thing in a body's hands each mean something is still held. `bay1` is its own line. `holders`: each
 * counted holder's distance from its hands (./holders.mjs), or "not read": the count alone is never holding.
 */
export function wholeBuilding(j, nodes, { souls, laid }) {
  const all = [...nodes.values()], up = (n) => nodes.get(n.parent), ours = new Set(laid);
  const site = all.find((n) => GOAL_26.kind.test(String(n.kind ?? '')));
  const inside = site ? all.filter((n) => n.parent === site.id && n.slot != null) : [];
  const { places: filled } = filledPlaces(inside.filter((n) => ours.has(n.id)), GOAL_26);
  const fake = inside.filter((n) => !ours.has(n.id)).map((n) => n.id);
  const bay1 = filled.filter((n) => BAY_1.includes(n));
  const kept = all.filter((n) => isCrew(n.kind) && Number(n.fields?.[F_KEPT] ?? 0) > 0).map((n) => n.id);
  const carried = all.filter((n) => isCrew(up(n)?.kind)).map((n) => n.id), inHands = all.filter((n) => isBody(up(n))).map((n) => n.id);
  const seen = souls.filter((s) => all.some((n) => isBody(n) && n.soul === s)).length;
  const built = filled.length === PLACES.length && !fake.length && !j.odd?.length;
  const free = j.free && !kept.length && !carried.length && !inHands.length && souls.length > 0 && seen === souls.length;
  return { ...j, places: filled, filled: filled.length, of: PLACES.length, rest: [], restOf: 0, fake, built, free, pass: built && free,
    bay1: { filled: bay1.length, of: BAY_1.length }, bay2: { filled: filled.length - bay1.length, of: PLACES.length - BAY_1.length },
    souls: { seen, of: souls.length }, kept, carried, inHands, holders: holdersOf(nodes, slotMm) };
}

/** Places of the goal that hold a part of the place's own kind, from the stream's nodes in it (`inside`): `places` the
 *  first bay's, by name, `rest` the others', and `odd` any part whose number or kind is not the plan's (never counted). */
export function filledPlaces(inside, goal) {
  const on = new Set(), odd = [];
  for (const n of inside) {
    const p = goal.places[Number(n.slot) - 1];
    if (p && plain(n.kind) === p.kind) on.add(p.name); else odd.push({ id: n.id, kind: n.kind, slot: n.slot });
  }
  const names = goal.places.map((p) => p.name).filter((n) => on.has(n));
  return { places: names.filter((n) => goal.first.has(n)), rest: names.filter((n) => !goal.first.has(n)), restOf: goal.places.length - goal.first.size, odd };
}

/** What the stream shows before any seat starts: one plan, no place filled, and every part loose on the plan's own
 *  ground, the count of each kind the plan's. → {ok, why, parts: [{id, kind, pos, rot}]} (pos µm in the ground's frame) */
export function laidOut(nodes) {
  const all = [...nodes.values()], sites = all.filter((n) => GOAL.kind.test(String(n.kind ?? '')));
  if (sites.length !== 1) return { ok: false, why: `${sites.length} plans`, parts: [] };
  const kinds = new Set(PLACES.map((p) => p.kind)), count = (xs) => JSON.stringify(Object.entries(xs.reduce((m, k) => ((m[k] = (m[k] ?? 0) + 1), m), {})).sort());
  const parts = all.filter((n) => kinds.has(plain(n.kind))), want = count(PLACES.map((p) => p.kind)), got = count(parts.map((n) => plain(n.kind)));
  const off = parts.filter((n) => n.parent !== sites[0].parent);
  const why = got !== want ? `parts ${got}, not ${want}` : off.length ? `${off.length} parts are not on the plan's ground` : null;
  return { ok: !why, why, parts: parts.map(({ id, kind, pos, rot }) => ({ id, kind, pos, rot })) };
}

/** Pairs the world's creator, places everything and ends the creator's daemon, before any seat is paired. Each edit
 *  is sent once; a refused one ends the run. `note(step)` keeps each answer. */
export async function stage({ world, dir, log, note, moved = MOVED }) {
  const god = await pairCreator({ world, worldDir: world.dir, dir });
  try {
    let ground = null;
    for (let i = 0; i < 40 && !ground; i++) {
      ground = ((await god('describe')).nodes ?? []).find((n) => /ground/.test(n.kind ?? ''))?.id;
      if (!ground) await new Promise((r) => setTimeout(r, 500));
    }
    if (!ground) throw new Error('the creator\'s copy has no ground');
    for (const { what, ops } of layout(ground, moved)) {
      const a = await god('batch', JSON.stringify(ops));
      note({ what, ops, ok: !!a.ok, code: a.code ?? null, detail: a.detail ?? a.fix ?? a.error ?? null });
      log(`creator: ${what} -> ${a.ok ? 'ok' : `REFUSED ${a.code ?? ''} ${a.detail ?? a.fix ?? a.error ?? ''}`}`);
      if (!a.ok) throw new Error(`the creator's edit (${what}) was refused`);
    }
  } finally { await god.quit(); }
}

/** The two-bay case's layout, placed as `stage` places the first one's. */
export const stageTwoBays = (o) => stage({ ...o, moved: MOVED_TWO_BAYS });
