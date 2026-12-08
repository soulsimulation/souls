// Which kinds are building plans, by their entry alone (#5508). A plan's slots are its places, and their `joins` say
// which places' parts join (docs/soul-actions/entry-format.md, "Plans: joins and braces"). Its own module with no
// imports, so the build (vite.config.ts) and the page read it alike.

const obj = (v: unknown) => (v && typeof v === 'object' && !Array.isArray(v) ? (v as Record<string, unknown>) : null);

/** A place's joins and the places they name: the `slots` that say an entry is a plan. */
export type PlanPlaces = Record<string, { joins?: { to: string }[] }>;

/** The first place of an entry whose `joins` name another place of the same entry, with the places they name; null when
 *  there is none, so the entry is no plan. A place counts only when each of its joins names a place that is there. */
export function planPlaces(entry: unknown): PlanPlaces | null {
  const slots = obj(obj(entry)?.slots);
  if (!slots) return null;
  const there = (to: unknown): to is string => typeof to === 'string' && Object.hasOwn(slots, to) && !!obj(slots[to]);
  for (const [name, slot] of Object.entries(slots)) {
    const joins = obj(slot)?.joins;
    if (!Array.isArray(joins)) continue;
    const to = joins.map((j) => obj(j)?.to);
    if (to.every(there) && to.some((t) => t !== name)) return { ...Object.fromEntries(to.map((t) => [t, {}])), [name]: { joins: to.map((t) => ({ to: t })) } };
  }
  return null;
}
