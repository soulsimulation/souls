// K18 (#6069): the places a creator names and the parts they label, as Explore's locations, read live from the world's
// stream (the same nodes and words every Soul's `find` reads; docs/design/soul-catalog.md sections 3, 4 and 6). A moved
// world's other locations come from the snapshot published when it moved (`/v1/world/context`), which never sees a
// creator's later names; these come from the stream the page already plays, so a new or changed name is listed with
// the part that sets it. An `eden:place` is framed by its outline (field 11, world mm) at its storey's height; an
// `eden:part` by its box (field 108, mm in its own frame) where its node stands. Nothing here draws or moves anything.
import type { WorldLocation } from './WorldLocations.ts';
import { placedOf } from './v2-engine/world-state.ts';

/** A node as the stream reader posts it (v2-engine/source/source.ts NodeRec), the fields read here. */
export type NamedNode = { id: string; kind: string; parent: string | null; slot?: number | null; slots?: number[][]; soul?: string | null;
  pos?: [number, number, number]; rot?: [number, number, number, number]; fields?: Record<number, unknown>;
  placeName?: string | null; creatorNamed?: true; aliases?: string | null; what?: string | null; outline?: number[][];
  placeIn?: { building: string; level: number | null }; partBox?: number[]; origin?: string };
/** A location with the words it is found by; `origin` an imported place's old id, which the published listing knows it
 *  by (`context:<origin>`): the listing's row of it is stale once a creator names it, and this one stands for it. */
export type NamedLocation = WorldLocation & { aliases: readonly string[]; origin?: string;
  /** #6572: a listed thing (`listedThing`): its listed row, when loaded, keeps its framing and picture and takes these words. */
  row?: true };

const plain = (k: string) => k.split('@')[0];
/** Lower-case, accents removed: what Explore's search compares (EdenTour.tsx `searchKey`). */
const key = (s: string) => s.normalize('NFD').replace(/[̀-ͯ]/g, '').toLocaleLowerCase();

/** Whether `loc` is found by `query`: its name, one of its aliases or its description holds the typed words. */
export function locationMatches(loc: { label: string; aliases?: readonly string[]; what?: string }, query: string): boolean {
  const q = key(query.trim());
  return !q || [loc.label, ...(loc.aliases ?? []), loc.what ?? ''].some((w) => key(w).includes(q));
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

/** One named node as a location, or null when it has no name or no frame the page can place. */
export function namedLocation(nodes: ReadonlyMap<string, NamedNode>, n: NamedNode): NamedLocation | null {
  const name = n.placeName?.trim();
  if (!name || !n.creatorNamed) return null;
  const id = `named:${n.id}`, kind = plain(n.kind), row = kind !== 'eden:place' && kind !== 'eden:part' && listedThing(nodes, n);
  const words = { aliases: (n.aliases ?? '').split('\n').map((a) => a.trim()).filter(Boolean), ...(n.what?.trim() ? { what: n.what.trim() } : {}),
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
 *  named only by the import is the published listing's, not listed here. */
export function namedLocations(nodes: ReadonlyMap<string, NamedNode> | null, query = ''): NamedLocation[] {
  if (!nodes) return [];
  const out: NamedLocation[] = [];
  for (const n of nodes.values()) {
    const k = plain(n.kind);
    if (k !== 'eden:place' && k !== 'eden:part' && !(n.creatorNamed && listedThing(nodes, n))) continue;
    const loc = namedLocation(nodes, n);
    if (loc && locationMatches(loc, query)) out.push(loc);
  }
  return out.sort((a, b) => a.label.localeCompare(b.label) || a.id.localeCompare(b.id));
}

/** What the named locations say now (ids, names, aliases, descriptions): a page compares it to know when to list again. */
export const namedSignature = (nodes: ReadonlyMap<string, NamedNode> | null) => JSON.stringify(namedLocations(nodes).map((l) => [l.id, l.label, l.aliases, l.what ?? null]));

/** The listed rows a named location stands for: its imported place's row (`context:<origin>`), when it has one. */
const staleRows = (named: readonly NamedLocation[]) => new Set(named.flatMap((l) => (l.origin ? [`context:${l.origin}`] : [])));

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
