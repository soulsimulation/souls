// The world page's names for its places (#5940). Explore lists a world's places from `<world>/v1/world/context`
// (apps/web/src/WorldContextViews.ts; for a moved world, tools/world-launcher cutover.mjs `snapshotPlaces`): each
// one's authored title, else its id made readable ("East canopy"). The copy knows the same things by the names the
// import gave them (`courtyard-gallery-upper`, "west block"), and each imported node keeps its old id (copy.mjs
// `origin`), which is the listing's `ref`. Read here in the background, never waited on, the page's names become
// aliases `find`, `query` and `context` match, and a row found that way says the page's name (`page`).
//
// The listing is public (what any visitor's Explore reads), fetched anonymously beside the world's gateway. With none
// (a 404, no network, a world with no listing), nothing changes.

const PAGES_MOST = 10; // 100 places a page
const AGAIN_MS = 10 * 60_000;
const WITHIN_MS = 5_000;

/** The listing's address beside the gateway: `wss://host/w/<world>/v2/ws` -> `https://host/w/<world>/v1/world/context`. */
export function contextOf(gateway) {
  const u = new URL(gateway);
  u.protocol = u.protocol === 'wss:' ? 'https:' : u.protocol === 'ws:' ? 'http:' : u.protocol;
  u.pathname = u.pathname.replace(/\/v2\/ws$/, '') + '/v1/world/context';
  u.search = ''; u.hash = '';
  return u.href;
}

/** The page's names, `ref -> title`, from every page of the listing (at most ten). Throws on a refused or odd answer. */
export async function readPageNames(gateway, get = fetch) {
  const names = new Map(), at = contextOf(gateway);
  let cursor = null;
  for (let page = 0; page < PAGES_MOST; page++) {
    const u = new URL(at);
    if (cursor) u.searchParams.set('cursor', cursor);
    const r = await get(u.href, { redirect: 'error', credentials: 'omit', cache: 'no-store', signal: AbortSignal.timeout(WITHIN_MS) });
    if (!r.ok) throw new Error(`world context ${r.status}`);
    const b = await r.json();
    if (!Array.isArray(b?.targets)) throw new Error('world context: no targets');
    for (const t of b.targets) if (typeof t?.ref === 'string' && typeof t.title === 'string' && t.title.trim()) names.set(t.ref, t.title.trim().slice(0, 120));
    cursor = typeof b.nextCursor === 'string' ? b.nextCursor : null;
    if (!cursor) break;
  }
  return names;
}

/** A holder of one world's page names: `now()` what is known, `load()` (re)reads it at most every ten minutes. */
export function pageNamesOf(gateway, { get = fetch, log = () => {}, now = () => Date.now() } = {}) {
  let names = new Map(), at = -Infinity, running = null, said = false;
  return {
    now: () => names,
    load() {
      if (running || now() - at < AGAIN_MS) return running ?? Promise.resolve(names);
      at = now();
      running = readPageNames(gateway, get).then((n) => { names = n; return n; }, (e) => {
        if (!said) log(`page names: ${String(e.message ?? e).slice(0, 120)}`);
        said = true;
        return names;
      }).finally(() => { running = null; });
      return running;
    },
  };
}

const plain = (s) => String(s).toLowerCase().replace(/[^a-z0-9]+/g, ' ').trim();
const MADE = new WeakMap();
/**
 * The rows with each imported node the page names differently given that name as an alias and as `page`; the same
 * Map when the page names nothing here. Kept per rows and names, so `find`'s index is not built again for nothing.
 */
export function withPageNames(rows, names) {
  if (!names?.size) return rows;
  const kept = MADE.get(rows);
  if (kept?.names === names) return kept.out;
  let out = rows;
  for (const r of rows.values()) {
    const title = r.origin !== undefined ? names.get(r.origin) : undefined;
    if (!title || plain(title) === plain(r.name)) continue;
    if (out === rows) out = new Map(rows);
    // Its own fields kept as they are, the hidden ones too (its old id, a room's outline), with the page's name added.
    const row = Object.defineProperties({}, Object.getOwnPropertyDescriptors(r));
    row.page = title;
    row.aliases = [...(r.aliases ?? []), title];
    out.set(r.id, row);
  }
  MADE.set(rows, { names, out });
  return out;
}
