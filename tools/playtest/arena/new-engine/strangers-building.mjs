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

/** The creator's edits, in order: the plan with the beams, the 2x4s and the stair; each frame; the sheets.
 *  → [{what, ops}], each `ops` one `souls-god.mjs batch` (all or none) */
export function layout(ground) {
  const batches = [{ what: 'the plan, the beams, the 2x4s and the stair', ops: partsBatch(ground) },
    ...Object.entries(FRAME_DIR).map(([name, dir]) => ({ what: name, ops: frameBatch(ground, name, dir) })),
    { what: 'the sheets', ops: sheetsBatch(ground) }];
  for (const op of batches.flatMap((b) => b.ops)) {
    if (op.kind === 'mars:deck_row_2') op.title = TITLE;
    const to = MOVED[op.title.replaceAll(' ', '_')];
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

const plain = (kind) => String(kind ?? '').split('@')[0];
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
export async function stage({ world, dir, log, note }) {
  const god = await pairCreator({ world, worldDir: world.dir, dir });
  try {
    let ground = null;
    for (let i = 0; i < 40 && !ground; i++) {
      ground = ((await god('describe')).nodes ?? []).find((n) => /ground/.test(n.kind ?? ''))?.id;
      if (!ground) await new Promise((r) => setTimeout(r, 500));
    }
    if (!ground) throw new Error('the creator\'s copy has no ground');
    for (const { what, ops } of layout(ground)) {
      const a = await god('batch', JSON.stringify(ops));
      note({ what, ops, ok: !!a.ok, code: a.code ?? null, detail: a.detail ?? a.fix ?? a.error ?? null });
      log(`creator: ${what} -> ${a.ok ? 'ok' : `REFUSED ${a.code ?? ''} ${a.detail ?? a.fix ?? a.error ?? ''}`}`);
      if (!a.ok) throw new Error(`the creator's edit (${what}) was refused`);
    }
  } finally { await god.quit(); }
}
