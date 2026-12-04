// #5946: whether a walk to a place left this Soul in it, and, when the place is raised (a deck, an upper floor), its
// way up or why there is none, read from the copy brought current. A walk ends `done` where the world's walk ends it:
// on the open ground under a deck, the nearest ground point is "there" (`away_m` 0), so the receipt says what the
// copy says. In is by the node tree: the place holds the body, directly or through the floor or room it stands on.
//
// A way up is a thing beside the place's part (within WAY_M, as `look` measures) that is a stair, a ladder or a ramp
// by its kind or name, or whose kind's entry has a `go_up` form (a flight's: `walk_to` its top). With `go_up` it is
// named as acts to send (`try`); any other is named in `why` (the walk just sent did not climb it), so the agent stops
// trying on foot. Routing a walk up such a stair is the engine's walk, not this.
import { bodyOf } from '../brief/brief.mjs';
import { metresFrom, placeOf } from '../daemon/reads.mjs';

/** How far from the place's part a way up may stand, metres. */
export const WAY_M = 8;
/** A floor this high over its part's origin or more is raised, mm: above a step (`sim::ground::STEP`, 220 mm). */
const RAISED_MM = 300;
const PLACE = /:(floor|room|ground|place|deck|building)$/;
const WAYLIKE = /stair|ladder|ramp|steps/i;

/** A floor row's height over its part's origin, mm: its highest surface, else 0 with level 0 and 1 m a level. */
function heightOf(f) {
  const ys = (f.surfaces ?? []).map((s) => Number(s?.[0])).filter(Number.isFinite);
  return ys.length ? Math.max(...ys) : (Number(f.level) || 0) * 1000;
}

const metresText = (mm) => `${(Math.round(mm / 100) / 10).toFixed(1)} m`;

/**
 * For a walk of body `me` to `id`: `{in_place, try?, why?}`, or null when `id` is no place (a chair, a tree: the
 * walk's `away_m` says all) or the copy holds no body. `kinds` are the held kind entries, by kind.
 */
export function placeCheck(rows, kinds, me, id) {
  const target = rows.get(String(id ?? '')), body = bodyOf(rows, me);
  if (!target || !body) return null;
  const kids = [...rows.values()].filter((r) => r.parent === target.id);
  const floors = /:floor$/.test(target.kind) ? [target] : kids.filter((r) => /:floor$/.test(r.kind));
  if (!PLACE.test(target.kind) && !floors.length) return null;
  // In: the place is the body's node or one above it.
  for (let at = body.parent, n = 0; at && n < 64; at = rows.get(at)?.parent, n++) if (at === target.id) return { in_place: true };
  const out = { in_place: false };
  // Raised: every floor of it is above a step (a deck at 2 m; not a building whose ground floor is walked into).
  const high = floors.length && floors.every((f) => heightOf(f) >= RAISED_MM) ? Math.min(...floors.map(heightOf)) : null;
  if (high === null) return out;
  const part = /:floor$/.test(target.kind) ? rows.get(target.parent) ?? target : target, name = part.name ?? part.id;
  // Beside it: near the part where the copy places it, or near the body (a walk to it ends beside it); a deck placed
  // by its outline alone sits at its parent's origin, which says nothing of where it is (`reads.mjs` `placeOf`).
  const froms = [placeOf(rows, part.id)?.posed ? metresFrom(rows, part.id) : null, metresFrom(rows, body.id)].filter(Boolean);
  const near = (r) => (r.id === part.id ? 0 : Math.min(Infinity, ...froms.map((f) => f(r) ?? Infinity)));
  const ups = [...rows.values()]
    .filter((r) => !/:(floor|place|body|soul)$/.test(r.kind) && near(r) <= WAY_M)
    .map((r) => ({ r, goUp: Boolean(kinds?.[r.entry ?? r.kind]?.forms?.go_up), m: near(r) }))
    .filter((u) => u.goUp || WAYLIKE.test(`${u.r.kind} ${u.r.name}`))
    .sort((a, b) => b.goUp - a.goUp || a.m - b.m);
  const up = ups[0];
  if (up?.goUp) {
    out.try = `act go_up:${up.r.id}, then act ${target.id}`;
    return out;
  }
  out.why = up
    ? `${name} is raised (${metresText(high)} up). ${up.r.id === part.id ? `${up.r.name} (${up.r.id}) is a stair` : `${up.r.name} (${up.r.id}) stands beside it`}, but the walk did not climb it: no way up on foot is known here`
    : `${name} is raised (${metresText(high)} up) and nothing beside it leads up: there is no way up on foot`;
  return out;
}
