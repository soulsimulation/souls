// #7967: the order Explore lists places in, and the numbered sets it folds into one card, from facts of the listing
// alone (never a place's name): first the places where something is on (Souls there now, then a gathering there: a thing
// many may join, named-locations.ts `placeLife`), then the places with a description (a landmark), then each numbered set
// ("Alpine Chalet 1" to "7": one card, "Alpine Chalets", that opens on a tap), then the rest (woods, copses, verges: a
// name and nothing more). A search keeps the places whose name holds the words first, in that order, then the others.

/** What a listed place says of itself that its order reads. */
export type OrderedPlace = { id: string; label: string; what?: string; doing?: readonly string[]; souls?: number };
/** One card: a place, or a numbered set of them (`id` `set:<its name>`, `members` in number order). */
export type ExploreEntry<L extends OrderedPlace> = { place: L } | { set: string; label: string; members: L[] };

const key = (s: string) => s.normalize('NFD').replace(/[̀-ͯ]/g, '').toLocaleLowerCase();
const byLabel = (a: { label: string }, b: { label: string }) => a.label.localeCompare(b.label, undefined, { numeric: true });
/** A numbered member's name without its number ("Alpine Chalet 7" → "Alpine Chalet"), or null. */
const stemOf = (label: string) => /^(.*\S)\s+\d{1,3}$/.exec(label.trim())?.[1] ?? null;
/** A set's name: its members' name in the plural ("Alpine Chalet" → "Alpine Chalets", "Beach Hut" → "Beach Huts"). */
export function plural(name: string): string {
  if (/(s|x|z|ch|sh)$/i.test(name)) return `${name}es`;
  if (/[^aeiou]y$/i.test(name)) return `${name.slice(0, -1)}ies`;
  return `${name}s`;
}
/** 0 Souls are there now, 1 a gathering is there, 2 it has a description, 4 nothing more (3 is a set's). */
const standing = (p: OrderedPlace) => ((p.souls ?? 0) > 0 ? 0 : p.doing?.length ? 1 : p.what?.trim() ? 2 : 4);
const SET = 3;

/** Explore's cards for `locations`, in order: see the top of this file. A member of a numbered set with Souls or a
 *  gathering in it stays a card of its own; a set needs two members left. */
export function exploreEntries<L extends OrderedPlace>(locations: readonly L[], query = ''): ExploreEntry<L>[] {
  const q = key(query.trim()), named = (label: string) => (q && key(label).includes(q) ? 0 : 1);
  const sets = new Map<string, { stem: string; members: L[] }>();
  for (const p of locations) {
    const stem = standing(p) > 1 ? stemOf(p.label) : null;
    if (!stem) continue;
    const s = sets.get(key(stem));
    if (s) s.members.push(p); else sets.set(key(stem), { stem, members: [p] });
  }
  const inSet = new Set<string>();
  const rows: { entry: ExploreEntry<L>; rank: number; label: string; souls: number; named: number }[] = [];
  for (const [k, s] of sets) {
    if (s.members.length < 2) continue;
    for (const m of s.members) inSet.add(m.id);
    const label = plural(s.stem);
    rows.push({ entry: { set: `set:${k}`, label, members: [...s.members].sort(byLabel) }, rank: SET, label, souls: 0, named: named(s.stem) });
  }
  for (const p of locations) if (!inSet.has(p.id)) rows.push({ entry: { place: p }, rank: standing(p), label: p.label, souls: p.souls ?? 0, named: named(p.label) });
  return rows.sort((a, b) => a.named - b.named || a.rank - b.rank || b.souls - a.souls || byLabel(a, b)).map((r) => r.entry);
}

/** The places of `entries` in card order, a set's members where its card is (Enter picks the first). */
export const entryPlaces = <L extends OrderedPlace>(entries: readonly ExploreEntry<L>[]): L[] => entries.flatMap((e) => ('place' in e ? [e.place] : e.members));
