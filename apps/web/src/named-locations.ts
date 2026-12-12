// K18 (#6069): the places a creator names and the parts they label, as Explore's locations, read live from the world's
// stream (the same nodes and words every Soul's `find` reads; docs/design/soul-catalog.md sections 3, 4 and 6). A moved
// world's other locations come from the snapshot published when it moved (`/v1/world/context`), which never sees a
// creator's later names; these come from the stream the page already plays, so a new or changed name is listed with
// the part that sets it. An `eden:place` is framed by its outline (field 11, world mm) at its storey's height; an
// `eden:part` by its box (field 108, mm in its own frame) where its node stands. Nothing here draws or moves anything.
import type { WorldLocation } from './WorldLocations.ts';
import { placedOf } from './v2-engine/world-state.ts';
import { KIND_JOINS } from './v2-engine/source/kind-bounds.ts';

/** A node as the stream reader posts it (v2-engine/source/source.ts NodeRec), the fields read here. */
export type NamedNode = { id: string; kind: string; parent: string | null; slot?: number | null; slots?: number[][]; soul?: string | null;
  pos?: [number, number, number]; rot?: [number, number, number, number]; fields?: Record<number, unknown>;
  placeName?: string | null; creatorNamed?: true; aliases?: string | null; what?: string | null; outline?: number[][];
  placeIn?: { building: string; level: number | null }; partBox?: number[]; origin?: string };
/** A location with the words it is found by; `origin` an imported place's old id, which the published listing knows it
 *  by (`context:<origin>`): the listing's row of it is stale once a creator names it, and this one stands for it. */
export type NamedLocation = WorldLocation & { aliases: readonly string[]; origin?: string;
  /** #6572: a listed thing (`listedThing`): its listed row, when loaded, keeps its framing and picture and takes these words. */
  row?: true;
  /** #7927: the imported places of the other rows this one place was named by (`distinctLabels`): their listed rows too. */
  alsoOrigins?: readonly string[];
  /** #7967: what is on here (`placeLife`): the words of each gathering in it (a thing that many may join: its name and
   *  its kind's, "Party table", "party"), which a search finds it by, and how many Souls are in it now. */
  doing?: readonly string[]; souls?: number };

const plain = (k: string) => k.split('@')[0];
/** Lower-case, accents removed: what Explore's search compares (EdenTour.tsx `searchKey`). */
const key = (s: string) => s.normalize('NFD').replace(/[̀-ͯ]/g, '').toLocaleLowerCase();

/** Whether `loc` is found by `query`: its name, one of its aliases, its description or what is on there (`doing`) holds
 *  the typed words. */
export function locationMatches(loc: { label: string; aliases?: readonly string[]; what?: string; doing?: readonly string[] }, query: string): boolean {
  const q = key(query.trim());
  return !q || [loc.label, ...(loc.aliases ?? []), loc.what ?? '', ...(loc.doing ?? [])].some((w) => key(w).includes(q));
}

/** The height (m) a named place stands at: its storey's floor when it names one, else its building's, else its own. */
function placeHeight(nodes: ReadonlyMap<string, NamedNode>, n: NamedNode): number | null {
  const at = n.placeIn;
  if (at) {
    const floors = [...nodes.values()].filter((f) => f.parent === at.building && /:floor$/.test(plain(f.kind)));
    const floor = floors.find((f) => Number(f.fields?.[5] ?? 0) === (at.level ?? 0)) ?? floors[0];
    const y = (floor && placedOf(nodes, floor.id)?.p[1]) ?? placedOf(nodes, at.building)?.p[1];
    if (y !== undefined && Number.isFinite(y)) return y;
  }
  const y = placedOf(nodes, n.id)?.p[1];
  return y !== undefined && Number.isFinite(y) ? y : null;
}

/** Whether `n` is an imported thing at the world's top level (its parent the ground, under the root), as the
 *  published listing lists them (cutover.mjs snapshotPlaces: things at the world root). #6572: a creator's words on such
 *  a thing (a zone, a woodland, a hall) stand for its listed row, which still says the import's words. */
function listedThing(nodes: ReadonlyMap<string, NamedNode>, n: NamedNode): boolean {
  if (!n.origin || n.parent === null) return false;
  const up = nodes.get(n.parent);
  return !!up && (up.parent === null || nodes.get(up.parent)?.parent === null);
}

/** #7927: whether `n` is a place at the scale Explore lists: an area (an outline) or a building (it holds a storey,
 *  `storeys`: the nodes that hold a floor). A thing on its own (a table, a light string, a postbox) is not, whatever its
 *  label; it is a place once the creator names one around it (an `eden:place`, `name-place`). The same rule the Soul
 *  client's catalogue gives its rows (a building has a floor under it; an area or a place is a region or a place). */
const placeScale = (storeys: ReadonlySet<string>, n: NamedNode) => (n.outline?.length ?? 0) >= 3 || storeys.has(n.id);

const wordsOf = (s: string) => key(s).split(/[^a-z0-9]+/).filter(Boolean);
/** #7927: whether a description only repeats an internal name (`names`: the node's import name, kept among its aliases,
 *  or its imported id): a slug itself ("noticeboard-1"), or a run of one name's words ("noticeboard 1" of
 *  "street-notice-board-noticeboard-1"). A card shows no such line. (cutover.mjs `internalWhat`, the listing's rule.) */
export function internalWhat(what: string, names: readonly string[]): boolean {
  const w = wordsOf(what);
  if (!w.length || /^[\p{L}\p{N}]+([-_][\p{L}\p{N}]+)+$/u.test(what.trim())) return true;
  return names.some((n) => { const v = wordsOf(n); return v.some((_, i) => w.every((x, k) => v[i + k] === x)); });
}

/** One named node as a location, or null when it has no name or no frame the page can place. */
export function namedLocation(nodes: ReadonlyMap<string, NamedNode>, n: NamedNode): NamedLocation | null {
  const name = n.placeName?.trim();
  if (!name || !n.creatorNamed) return null;
  const id = `named:${n.id}`, kind = plain(n.kind), row = kind !== 'eden:place' && kind !== 'eden:part' && listedThing(nodes, n);
  const aliases = (n.aliases ?? '').split('\n').map((a) => a.trim()).filter(Boolean), what = n.what?.trim();
  const words = { aliases, ...(what && !internalWhat(what, [...aliases.filter((a) => /[-_]/.test(a)), ...(n.origin ? [n.origin] : [])]) ? { what } : {}),
    ...(n.origin ? { origin: n.origin } : {}), ...(row ? { row: true as const } : {}) };
  if ((kind === 'eden:place' || listedThing(nodes, n)) && n.outline && n.outline.length >= 3) {
    const y = placeHeight(nodes, n);
    if (y === null) return null;
    const xs = n.outline.map((q) => q[0] / 1000), zs = n.outline.map((q) => q[1] / 1000);
    const [x0, x1, z0, z1] = [Math.min(...xs), Math.max(...xs), Math.min(...zs), Math.max(...zs)];
    const x = (x0 + x1) / 2, z = (z0 + z1) / 2, r = Math.max(2, Math.hypot(x1 - x0, z1 - z0) / 2);
    // a room in a building is seen from inside, at eye height from near one corner (from above, its roof is in the way)
    if (n.placeIn) return { id, regionId: id, label: name, target: [x, y + 1, z], p: [x0 + (x1 - x0) * 0.15, y + 1.7, z0 + (z1 - z0) * 0.15], radius: r, ...words };
    // on the open ground, as a depicted region is framed (WorldLocations.ts): from above one corner, looking at its middle
    return { id, regionId: id, label: name, target: [x, y + 0.8, z], p: [x + r * 0.9, y + 0.8 + r * 0.8, z + r * 0.9], radius: r, ...words };
  }
  if (kind === 'eden:part' && n.partBox?.length === 6) {
    const at = placedOf(nodes, n.id);
    if (!at) return null;
    const [cx, cy, cz, hx, hy, hz] = n.partBox.map((v) => v / 1000), c = Math.cos(at.yaw), s = Math.sin(at.yaw);
    // the box's centre turned by the node's heading (a turn about y, as three turns a point by its yaw)
    const x = at.p[0] + cx * c + cz * s, y = at.p[1] + cy, z = at.p[2] - cx * s + cz * c;
    const r = Math.max(1, Math.hypot(hx, hy, hz));
    return { id, regionId: id, label: name, target: [x, y, z], p: [x + r * 1.5, y + r * 1.1, z + r * 1.5], radius: r, ...words };
  }
  // #6572: a listed thing with no outline (a building): where it stands. Its listed row's framing is used instead when
  // that row is loaded (withNamed); this one serves a search by its new name, which the published listing cannot find.
  if (listedThing(nodes, n)) {
    const at = placedOf(nodes, n.id);
    if (!at) return null;
    const [x, y, z] = at.p, r = 6;
    return { id, regionId: id, label: name, target: [x, y + 2, z], p: [x + r * 1.5, y + r * 1.1, z + r * 1.5], radius: r, ...words };
  }
  return null;
}

/** Every place and part a creator has named that the stream holds, by name, that `query` finds. An imported place
 *  named only by the import is the published listing's, not listed here. #7927: a creator-named thing at the top level
 *  only when it is a place (`placeScale`); one place named twice (a quarter's zone and its area, given one label) is
 *  listed once; two places with one label each say the place they are in ("notice board, Commons"). */
export function namedLocations(nodes: ReadonlyMap<string, NamedNode> | null, query = ''): NamedLocation[] {
  if (!nodes) return [];
  const storeys = new Set<string>();
  for (const c of nodes.values()) if (c.parent !== null && /:floor$/.test(plain(c.kind))) storeys.add(c.parent);
  const found: { loc: NamedLocation; n: NamedNode }[] = [];
  for (const n of nodes.values()) {
    const k = plain(n.kind);
    if (k !== 'eden:place' && k !== 'eden:part' && !(n.creatorNamed && listedThing(nodes, n) && placeScale(storeys, n))) continue;
    const loc = namedLocation(nodes, n);
    if (loc) found.push({ loc, n });
  }
  return placeLife(nodes, distinctLabels(nodes, found)).filter((l) => locationMatches(l, query)).sort((a, b) => a.label.localeCompare(b.label) || a.id.localeCompare(b.id));
}

/** #7967: a gathering is a thing this many bodies or more may join at once (its entry's links from bodies, `KIND_JOINS`):
 *  a party (13), a shared meal, a card game, a dance floor; not a bench, a bed or a see-saw. */
export const GATHERING_BODIES = 6;
const plainKind = (n: NamedNode) => plain(typeof n.fields?.[27] === 'string' ? (n.fields[27] as string) : n.kind);   // an imported thing borrows an entry (field 27)
/** Where a node stands (m, the world's x and z): a thing where it is placed; a body (placedOf leaves bodies out) at its
 *  node's own point in its frame's. */
function standsAt(nodes: ReadonlyMap<string, NamedNode>, n: NamedNode): [number, number] | null {
  if (!n.soul) { const at = placedOf(nodes, n.id); return at ? [at.p[0], at.p[2]] : null; }
  if (!n.pos) return null;
  const up = n.parent ? (nodes.get(n.parent)?.parent === null ? { p: [0, 0, 0], yaw: 0 } : placedOf(nodes, n.parent)) : null;
  if (!up) return null;
  const [x, , z] = n.pos.map((v) => v / 1e6) as [number, number, number], c = Math.cos(up.yaw ?? 0), s = Math.sin(up.yaw ?? 0);
  return [up.p[0] + x * c + z * s, up.p[2] - x * s + z * c];
}
/** #7967: what is on in each place, from the stream: the gatherings in it (`GATHERING_BODIES`), as their words, and the
 *  Souls in it now. A thing or a body counts in the smallest place that holds it (its outline, else within its radius of
 *  where it is framed), so the Commons is not "on" for every party in it. */
export function placeLife<L extends NamedLocation>(nodes: ReadonlyMap<string, NamedNode>, locations: readonly L[], joins: Readonly<Record<string, number>> = KIND_JOINS): L[] {
  const shapes = locations.map((loc) => {
    const o = nodes.get(loc.id.replace(/^named:/, ''))?.outline;
    return o && o.length >= 3 ? { o, size: areaOf(o) / 1e6 } : { o: null, size: Math.PI * loc.radius * loc.radius };
  });
  const holder = (x: number, z: number) => {
    let best = -1;
    for (let i = 0; i < locations.length; i++) {
      const sh = shapes[i]!, loc = locations[i]!;
      if (!(sh.o ? inside(sh.o, x, z) : Math.hypot(loc.target[0] - x, loc.target[2] - z) <= loc.radius)) continue;
      if (best < 0 || sh.size < shapes[best]!.size) best = i;
    }
    return best;
  };
  const doing = new Map<number, string[]>(), souls = new Map<number, number>();
  for (const n of nodes.values()) {
    const kind = plainKind(n), gathering = !n.soul && (joins[kind] ?? 0) >= GATHERING_BODIES;
    if (!gathering && !n.soul) continue;
    const at = standsAt(nodes, n), i = at ? holder(at[0], at[1]) : -1;
    if (i < 0) continue;
    if (n.soul) { souls.set(i, (souls.get(i) ?? 0) + 1); continue; }
    const words = [n.creatorNamed ? n.placeName?.trim() : undefined, kind.split(':').pop()!.replace(/_/g, ' ')].filter((w): w is string => !!w);
    doing.set(i, [...new Set([...(doing.get(i) ?? []), ...words])]);
  }
  return locations.map((loc, i) => (doing.has(i) || souls.has(i) ? { ...loc, ...(doing.has(i) ? { doing: doing.get(i)! } : {}), ...(souls.has(i) ? { souls: souls.get(i)! } : {}) } : loc));
}

/** A point (m, x and z) inside an outline (mm, the world's x and z)? */
function inside(outline: readonly number[][], x: number, z: number): boolean {
  let hit = false;
  for (let i = 0, j = outline.length - 1; i < outline.length; j = i++) {
    const [xi, zi] = [outline[i]![0]! / 1000, outline[i]![1]! / 1000], [xj, zj] = [outline[j]![0]! / 1000, outline[j]![1]! / 1000];
    if ((zi > z) !== (zj > z) && x < ((xj - xi) * (z - zi)) / (zj - zi) + xi) hit = !hit;
  }
  return hit;
}
const areaOf = (o: readonly number[][]) => Math.abs(o.reduce((a, p, i) => { const q = o[(i + 1) % o.length]!; return a + p[0]! * q[1]! - q[0]! * p[1]!; }, 0)) / 2;

/** #7927: one row per place, one place per label. Rows with one label that stand where the other is framed (each
 *  target within the other's radius) are one place named twice: the row that stands for a listed row is kept (its
 *  picture and framing), with both rows' other names. Different places with one label each take the smallest named
 *  area around them, else their building's name, after a comma. */
function distinctLabels(nodes: ReadonlyMap<string, NamedNode>, found: readonly { loc: NamedLocation; n: NamedNode }[]): NamedLocation[] {
  const groups = new Map<string, { loc: NamedLocation; n: NamedNode }[]>();
  for (const f of found) { const g = groups.get(key(f.loc.label)); if (g) g.push(f); else groups.set(key(f.loc.label), [f]); }
  const areas = found.filter((f) => (f.n.outline?.length ?? 0) >= 3).map((f) => ({ label: f.loc.label, outline: f.n.outline!, size: areaOf(f.n.outline!) }))
    .sort((a, b) => a.size - b.size);
  const out: NamedLocation[] = [];
  for (const group of groups.values()) {
    const kept: { loc: NamedLocation; n: NamedNode }[] = [];
    for (const f of group) {
      const same = kept.findIndex((k) => Math.hypot(k.loc.target[0] - f.loc.target[0], k.loc.target[2] - f.loc.target[2]) <= Math.max(k.loc.radius, f.loc.radius));
      if (same < 0) { kept.push(f); continue; }
      const k = kept[same]!, [keep, drop] = !k.loc.row && f.loc.row ? [f, k] : [k, f];
      const origins = [...new Set([...(keep.loc.alsoOrigins ?? []), ...(drop.loc.origin ? [drop.loc.origin] : []), ...(drop.loc.alsoOrigins ?? [])])].filter((o) => o !== keep.loc.origin);
      kept[same] = { n: keep.n, loc: { ...keep.loc, aliases: [...new Set([...keep.loc.aliases, ...drop.loc.aliases])], ...(keep.loc.what ?? drop.loc.what ? { what: (keep.loc.what ?? drop.loc.what)! } : {}),
        ...(origins.length ? { alsoOrigins: origins } : {}) } };
    }
    if (kept.length === 1) { out.push(kept[0]!.loc); continue; }
    for (const { loc, n } of kept) {
      const [x, , z] = loc.target, own = key(loc.label);
      const around = areas.find((a) => key(a.label) !== own && inside(a.outline, x, z))?.label
        ?? (n.placeIn && nodes.get(n.placeIn.building)?.creatorNamed ? nodes.get(n.placeIn.building)?.placeName?.trim() || undefined : undefined);
      out.push(around ? { ...loc, label: `${loc.label}, ${around}`, aliases: [...loc.aliases, loc.label] } : loc);
    }
  }
  return out;
}

/** What the named locations say now (ids, names, aliases, descriptions): a page compares it to know when to list again. */
export const namedSignature = (nodes: ReadonlyMap<string, NamedNode> | null) => JSON.stringify(namedLocations(nodes).map((l) => [l.id, l.label, l.aliases, l.what ?? null]));

/** The listed rows a named location stands for: its imported place's row (`context:<origin>`), when it has one. */
const staleRows = (named: readonly NamedLocation[]) => new Set(named.flatMap((l) => [...(l.origin ? [l.origin] : []), ...(l.alsoOrigins ?? [])].map((o) => `context:${o}`)));

/** `named` before `listed`, less the listed rows a named one stands for (an imported place a creator has named since).
 *  #6572: a named thing whose listed row is loaded keeps that row (its framing and picture) with the creator's words. */
export function withNamed<L extends { id: string; label: string }>(named: readonly NamedLocation[], listed: readonly L[]): readonly (L | NamedLocation)[] {
  if (!named.length) return listed;
  const stale = staleRows(named), rows = new Map(listed.map((l) => [l.id, l]));
  const fresh = named.map((l): L | NamedLocation => {
    const row = l.row && l.origin ? rows.get(`context:${l.origin}`) : undefined;
    return row ? { ...row, label: l.label, aliases: l.aliases, ...(l.what ? { what: l.what } : {}) } : l;
  });
  return [...fresh, ...(stale.size ? listed.filter((l) => !stale.has(l.id)) : listed)];
}

/** #7415: how many locations `withNamed` adds to a listing of `total` whose loaded rows are `listed`: each named one,
 *  less the listed rows it replaces. A renamed imported place found by its new name alone stands for no listed row (the
 *  published listing searches its old words), so it counts: "1 of 0 locations" was its count before. */
export function namedCount(named: readonly NamedLocation[], listed: readonly { id: string }[]): number {
  const stale = staleRows(named);
  return named.length - (stale.size ? listed.filter((l) => stale.has(l.id)).length : 0);
}
