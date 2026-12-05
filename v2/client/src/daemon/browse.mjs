// K11 (#6061): the copy as a tree an agent walks without knowing a name (`browse`), and what a row is related to
// (`inspect`'s `related`), as the catalog design's section 2 says (`docs/design/soul-catalog.md`). Plain functions of
// the copy's rows (`../brief/copy.mjs` `rowsOf`), so they ask the world nothing.
//
// The tree is the rows' `up` (K09a): a row is under the nearest named row it is in, so a floor or the ground, which have
// no name of their own, are walked through, and a building lists its rooms and named places, then its floors' things.
// A named place found by its outline (K16) is in its rows' `up` too, so `browse` of one lists the rows it holds. A row
// with no scale (a floor, a window, a doorway, a kind's record, an activity) is never listed. The world's roots are the
// top: `browse` with no id lists what is in no named row but them.

import { byName } from '../brief/brief.mjs';
import { inOf, isKindRow } from '../find/find.mjs';
import { BUDGET, metresFrom, placeOf } from './reads.mjs';

/** Rows (and kinds) a page lists at most; fewer when they would pass the byte budget. */
export const BROWSE_PAGE = 40, KINDS_PAGE = 80;
/** `related`: near is within this many metres and at most this many; same kind, the nearest this many; parts shown. */
export const NEAR_RELATED = 10, NEAR_RELATED_MOST = 8, SAME_KIND = 3, PARTS_SHOWN = 12;
/** Bigger things first, so a building's rooms come before its things. */
const RANK = { region: 0, building: 1, place: 2, thing: 3, part: 4, soul: 5 };
/** A name the copy gave a node with none of its own: its kind and counter (`place 0`, `ground 1`). */
const NAMELESS = /^[a-z_]+ \d+$/;

const TREES = new WeakMap();
/** The tree of `rows`: the roots' ids, the listed rows under each row's id (`''` for the top) in browse order, and
 *  each listed row's parent in it. */
export function treeOf(rows) {
  let t = TREES.get(rows);
  if (t) return t;
  const roots = new Set(), under = new Map(), parentOf = new Map();
  for (const r of rows.values()) if (!r.parent) roots.add(r.id);
  // The ground, like a floor, has no name of its own: what stands on it is listed, not it.
  const unlisted = (r) => !r || !r.scale || roots.has(r.id) || isKindRow(r) || /:ground$/.test(r.kind);
  for (const r of rows.values()) {
    if (unlisted(r)) continue;
    const at = (r.up ?? []).find((u) => !unlisted(rows.get(u.id)))?.id ?? '';
    parentOf.set(r.id, at);
    if (!under.has(at)) under.set(at, []);
    under.get(at).push(r);
  }
  for (const list of under.values()) list.sort((a, b) => (RANK[a.scale] ?? 9) - (RANK[b.scale] ?? 9) || byName(String(a.name), String(b.name)));
  TREES.set(rows, (t = { roots, under, parentOf }));
  return t;
}

const listed = (r, under) => {
  const n = under.get(r.id)?.length ?? 0;
  return { id: r.id, name: r.name, kind: r.kind, scale: r.scale, ...(r.level !== undefined ? { level: r.level } : {}), ...(n ? { holds: n } : {}) };
};
const chainOf = (r) => (r.up ?? []).map((u) => ({ id: u.id, name: u.name }));

/** `browse [<id>] [--kind <kind>] [--all] [--cursor n]`: a row's children, a page at a time within `budget` bytes, each
 *  with its name, kind, scale, storey and how many it holds; with no id, the top of the world. Where they are more than
 *  a page and share kinds (Eden's top holds 2,226 rows of about 300 kinds until its areas hold them, K16), it lists
 *  their kinds with how many of each instead, bigger first: `--kind` then lists one kind's rows, `--all` every row. */
export function browse(rows, id = null, { cursor = 0, kind = null, all: every = false, budget = BUDGET } = {}) {
  const { roots, under } = treeOf(rows), top = !id || roots.has(id);
  const r = top ? null : rows.get(id);
  if (!top && !r) return { ok: false, code: 'browse.unknown-id', detail: `no ${id} in this Soul's copy: browse with no id starts at the top of the world` };
  const held = under.get(top ? '' : id) ?? [], from = Math.max(Number(cursor) || 0, 0), me = `browse${top ? '' : ` ${id}`}`;
  const all = kind ? held.filter((x) => x.kind === kind) : held;
  const world = [...roots].map((k) => rows.get(k)?.name).filter((n) => n && !NAMELESS.test(n)).join(', ');
  const head = top
    ? { at: 'the world', ...(world ? { world } : {}) }
    : { at: { id: r.id, name: r.name, kind: r.kind, ...(r.scale ? { scale: r.scale } : {}), ...(r.level !== undefined ? { level: r.level } : {}) }, ...(inOf(r) ? { in: inOf(r) } : {}), up: chainOf(r) };
  const kinds = groupsOf(held);
  if (!kind && !every && held.length > BROWSE_PAGE && kinds.length <= held.length / 2) return fit((n) => ({
    ok: true, ...head, total: held.length, ...(from ? { from } : {}), kinds: kinds.slice(from, from + n),
    ...(from + n < kinds.length ? { next: `${me} --cursor ${from + n}` } : {}),
    then: `${me} --kind <kind> lists the rows of one kind; ${me} --all every row, a page at a time`,
  }), kinds.length - from, budget, KINDS_PAGE);
  const tail = `${kind ? ` --kind ${kind}` : ''}${every ? ' --all' : ''}`;
  return fit((n) => ({
    ok: true, ...head, ...(kind ? { kind } : {}), total: all.length, ...(from ? { from } : {}), rows: all.slice(from, from + n).map((x) => listed(x, under)),
    ...(from + n < all.length ? { next: `${me}${tail} --cursor ${from + n}` } : {}),
    ...(all.length ? { then: 'browse <id> lists what a row holds; inspect <id> what it is and what it is related to' } : { note: kind ? `it holds no ${kind}` : 'it holds nothing listed: inspect it, or browse what it is in' }),
  }), all.length - from, budget);
}
/** The kinds among `list`, bigger scale first, then most first: `{kind, scale, count}`. */
function groupsOf(list) {
  const by = new Map();
  for (const x of list) { const g = by.get(x.kind) ?? by.set(x.kind, { kind: x.kind, scale: x.scale, count: 0 }).get(x.kind); g.count++; }
  return [...by.values()].sort((a, b) => (RANK[a.scale] ?? 9) - (RANK[b.scale] ?? 9) || b.count - a.count || a.kind.localeCompare(b.kind));
}
/** `page(n)` with `n` at most `most` and `left`, cut until it fits the budget; it then says where the next starts. */
function fit(page, left, budget, most = BROWSE_PAGE) {
  let n = Math.max(Math.min(most, left), 0), out = page(n);
  while (n > 1 && Buffer.byteLength(JSON.stringify(out)) > budget) out = page(--n);
  return out;
}

/** `inspect`'s related rows (catalog §2): what it is part of (`up`), its parts (what `browse` lists under it), what is
 *  near (sharing its nearest named row, within 10 m, at most eight) and the three nearest of its kind, with metres. */
export function related(rows, id) {
  const r = rows.get(id);
  if (!r) return {};
  const { under, parentOf } = treeOf(rows), kids = under.get(id) ?? [];
  const out = {};
  if (r.up?.length) out.partOf = r.up.map((u) => ({ id: u.id, name: u.name, ...(u.scale ? { scale: u.scale } : {}) }));
  if (kids.length) out.parts = { rows: kids.slice(0, PARTS_SHOWN).map((x) => ({ id: x.id, name: x.name, scale: x.scale })), total: kids.length, ...(kids.length > PARTS_SHOWN ? { all: `browse ${id}` } : {}) };
  // Distances only from a row something places: a place drawn as an area alone sits at the ground's origin.
  const memo = new Map(), from = placeOf(rows, id, memo)?.posed ? metresFrom(rows, id, { placed: true }, memo) : null;
  if (!from) return out;
  const nearest = (list, most, within = Infinity) => list.filter((x) => x.id !== id).map((x) => ({ x, m: from(x) })).filter(({ m }) => m !== undefined && m <= within)
    .sort((a, b) => a.m - b.m).slice(0, most).map(({ x, m }) => ({ id: x.id, name: x.name, ...(x.scale ? { scale: x.scale } : {}), metres: Math.round(m * 10) / 10 }));
  const near = nearest(under.get(parentOf.get(id) ?? '') ?? [], NEAR_RELATED_MOST, NEAR_RELATED);
  if (near.length) out.near = near;
  const kind = r.entry ?? r.kind, same = nearest([...rows.values()].filter((x) => (x.entry ?? x.kind) === kind), SAME_KIND).map((s) => ({ ...s, ...(inOf(rows.get(s.id)) ? { in: inOf(rows.get(s.id)) } : {}) }));
  if (same.length) out.sameKind = same;
  return out;
}
