// `find` (Engine v2 R7, #2701): one search over whatever the copy holds. The scoring is today's
// (`tools/world-launcher/soul/catalog.mjs`, pure, no network), ported onto the copy's rows: a row is a node the copy
// holds, `{ id, name, kind, path }`, its name as `brief/copy.mjs` gives it. E1's world-wide index and "where is this
// Soul" are read through this same search, so there is no second one.
//
// A word scores 5 in the name, 4 in the id or an alias, 3 in the name or an alias of a place that holds the row by its
// outline (K16, `../brief/inside.mjs`: "screen in the cinema"), 2 in the kind, 1 in what the row says it is, and a row
// missing any word scores nothing. The full name scores 100 more, a whole name standing in the words 50 more.

import { insideOf } from '../brief/inside.mjs';

const byName = new Intl.Collator('en', { numeric: true }).compare;
const STOP = new Set(['the', 'a', 'an', 'to', 'into', 'onto', 'of', 'in', 'at', 'on', 'for', 'and', 'some', 'somewhere', 'place', 'go', 'walk', 'find', 'near', 'nearest', 'closest', 'me']);
export const tokensOf = (s) => String(s ?? '').toLowerCase().split(/[^a-z0-9]+/).filter((w) => w && !STOP.has(w));
export const stem = (w) => (w.length > 4 && w.endsWith('ies') ? w.slice(0, -3) + 'y' : w.length > 3 && w.endsWith('s') && !w.endsWith('ss') ? w.slice(0, -1) : w);
export const hit = (q, words) => words.some((w) => w === q || stem(w) === stem(q) || (q.length >= 4 && w.startsWith(q)));

/** catalog.mjs `score`: every word must hit a field; the name exactly adds 6. */
export function score(q, fields) {
  let s = 0;
  for (const w of q) {
    if (hit(w, fields.name)) s += 5;
    else if (hit(w, fields.id) || hit(w, fields.alias ?? [])) s += 4;
    else if (hit(w, fields.up ?? [])) s += 3;
    else if (hit(w, fields.kind ?? [])) s += 2;
    else if (hit(w, fields.what ?? [])) s += 1;
    else return 0;
  }
  return s + (fields.name.join(' ') === q.join(' ') ? 6 : 0);
}

/** catalog.mjs `nameIn`: the length of a name of two words or more standing whole in the words, or 0. */
export function nameIn(q, name) {
  const n = name.length;
  if (n < 2 || n > q.length) return 0;
  for (let i = 0; i + n <= q.length; i++) if (name.every((w, j) => w === q[i + j])) return n;
  return 0;
}

const WORDS = new WeakMap();
const wordsOf = (row) => {
  let w = WORDS.get(row);
  if (!w) WORDS.set(row, (w = { name: tokensOf(row.name), id: [...tokensOf(row.id), ...tokensOf(row.soul)], alias: (row.aliases ?? []).flatMap(tokensOf), kind: tokensOf(row.kind), what: tokensOf(row.what) }));
  return w;
};

/** A kind entry's own words for what its things are and do (souls-entry/1): its card's category and synonyms, and its
 *  forms' names, so `find instrument` finds a piano, `find food` an apple and `find drink` a cup. They score as what
 *  the row says it is (1): below every name, id and kind. */
export function kindWordsOf(e) {
  if (!e || typeof e !== 'object') return [];
  const said = (key) => (typeof e.text?.[key] === 'string' ? e.text[key] : key);
  return [e.card?.category, ...(e.card?.synonyms ?? []).map(said), ...Object.keys(e.forms ?? {})].flatMap(tokensOf);
}

/** Where a row is, by the names above it: the nearest three that are names, not a kind and number the copy gave a
 *  nameless node (`floor 844`, `ground 1`), so a bookcase is `Living, eden-house-1`; nothing but those, the nearest two. */
export function placeName(path) {
  const named = path.filter((n) => !/^[a-z_]+ \d+$/.test(n));
  return (named.length ? named.slice(-3) : path.slice(-2)).reverse().join(', ');
}
const NAMELESS = /^[a-z_]+ \d+$/;

/** A place's words for `find`: its name's and its aliases' (K16: a row it holds scores them as `up`). */
const PLACE_WORDS = new WeakMap();
const placeWordsOf = (row) => {
  let w = PLACE_WORDS.get(row);
  if (!w) PLACE_WORDS.set(row, (w = [...tokensOf(row.name), ...(row.aliases ?? []).flatMap(tokensOf)]));
  return w;
};

/**
 * K16: where a row is, nearest first, at most three names: the named places holding it by their outlines that are in
 * a building, then the names above it in the tree, then the places with no building (they sit outside every
 * building). A named place in a building (K14) stands under the open ground, so it is where its building is.
 */
export function placeNameIn(rows, ins, row) {
  const held = ins ? ins.of(row.id).filter((g) => !NAMELESS.test(g.row.name)) : [];
  const building = row.within?.in !== undefined ? rows.get(row.within.in) : null;
  const path = building ? [...building.path, building.name] : row.path ?? [];
  if (!held.length && !building) return path.length ? placeName(path) : null;
  const tree = path.filter((n) => !NAMELESS.test(n)).reverse();
  const names = [...held.filter((g) => g.in !== undefined), null, ...held.filter((g) => g.in === undefined)].flatMap((g) => (g ? [g.row.name] : tree));
  return [...new Set(names)].slice(0, 3).join(', ') || null;
}

/**
 * The copy's rows by their words, for `find` on a Map of rows (`rowsOf`): each word's stem names the rows holding it
 * in any field, so a find scores only the rows its words can hit, not every row (Eden's 9,588 scored at each find held
 * the daemon's loop 0.1 to 0.4 s, 26 Nov 2026). A row's words count its kind's (`kindWordsOf`) as what it is. Kept per
 * kind entries; a changed copy's Map is followed by its rows that changed (`rowsOf` gives the same row for a node
 * that did not), so an index is built once, a slice a turn, and then changed by what a sync changed. A Map given is
 * never changed after (`rowsOf` gives a new one).
 */
const INDEXES = new WeakMap(), NO_KINDS = {};
/** Rows indexed in one turn of the loop while an index is first built: Eden's whole copy at once held it for 0.3 s on
 *  a quiet machine and 1 s on a loaded one, right as its first sync ended. */
export const INDEX_SLICE = 1000;
/** The index of `rows`, or null while it is first built, a slice a turn (`find` then reads the rows one by one). */
function indexOf(rows, kinds) {
  const slot = kinds ?? NO_KINDS;
  let x = INDEXES.get(slot);
  if (x?.rows === rows) return x;
  if (!x) {
    INDEXES.set(slot, (x = { rows: null, byStem: new Map(), words: new Map(), of: new Map(), kindWords: new Map() }));
    const list = [...rows.values()];
    let i = 0;
    const slice = () => {
      for (const end = Math.min(list.length, i + INDEX_SLICE); i < end; i++) add(x, list[i], kinds);
      if (i < list.length) setImmediate(slice);
      else x.rows = rows;
    };
    if (list.length <= INDEX_SLICE) { slice(); return x; }
    setImmediate(slice);
    return null;
  }
  if (x.rows === null) return null; // still being built
  const was = x.rows;
  for (const [id, row] of rows) {
    const old = was.get(id);
    if (old === row) continue;
    if (old) drop(x, old);
    add(x, row, kinds);
  }
  for (const [id, old] of was) if (!rows.has(id)) drop(x, old);
  x.rows = rows;
  return x;
}
const FIELDS = ['name', 'id', 'alias', 'kind', 'what'];
function add(x, row, kinds) {
  const k = row.entry ?? row.kind;
  if (kinds && !x.kindWords.has(k)) x.kindWords.set(k, kindWordsOf(kinds[k]));
  const own = wordsOf(row), kw = x.kindWords.get(k), w = kw?.length ? { ...own, what: [...own.what, ...kw] } : own;
  x.of.set(row, { w });
  for (const f of FIELDS) for (const word of w[f]) { put(x.byStem, stem(word), row); put(x.words, word, row); }
}
function drop(x, row) {
  const at = x.of.get(row);
  if (!at) return;
  x.of.delete(row);
  for (const f of FIELDS) for (const word of at.w[f]) { take(x.byStem, stem(word), row); take(x.words, word, row); }
}
// A word most rows hold once is kept as that row alone, and as a set once a second row holds it.
const put = (m, k, row) => { const s = m.get(k); if (s === undefined) m.set(k, row); else if (s instanceof Set) s.add(row); else if (s !== row) m.set(k, new Set([s, row])); };
const take = (m, k, row) => { const s = m.get(k); if (s === row) m.delete(k); else if (s instanceof Set && s.delete(row) && !s.size) m.delete(k); };
const each = (s) => (s === undefined ? [] : s instanceof Set ? s : [s]);
/** The rows a word can hit (`hit`): those holding a word of its stem, or, for a word of four letters or more, a word it begins. */
function rowsHit(x, q, into) {
  for (const row of each(x.byStem.get(stem(q)))) into.add(row);
  if (q.length >= 4) for (const [word, rs] of x.words) if (word.startsWith(q)) for (const row of each(rs)) into.add(row);
}

/** The rows the words find, best first (then nearest, then by name), at most `limit`, and how many more there were.
 *  `rows` is the rows' list, or the copy's Map of rows by id (`rowsOf`), which is searched by its words (`indexOf`).
 *  `metres(row)`, when given, is how far the row is from the asker: each found row carries it (world-wide, no radius).
 *  `kinds`, the kind entries by kind, adds each kind's words (`kindWordsOf`). */
export function find(rows, words, { limit = 8, within, metres, kinds, kindRows = false } = {}) {
  // #6062: an id given whole (a row's, or a Soul's for its body, as `memory` names people) is that row, first.
  const q = tokensOf(words), out = [], kindWords = new Map(), whole = String(words ?? '').trim();
  let hidden = 0;
  if (!q.length) return { found: [], note: 'Say what to find.' };
  // A row any word scores holds a word each of them hits, and a whole name standing in the words holds one of them:
  // the rows no word hits score nothing, and are passed by without reading them.
  let x = null, hits = null, list = rows, ins = null;
  if (rows instanceof Map) {
    list = rows.values();
    x = indexOf(rows, kinds);
    // K16: the places holding rows by their outlines. A row the words score holds every word, in its own words or a
    // holding place's: so the rows held by the places one word names are enough, the word whose places hold fewest
    // (none, when a word names no place: every row it scores then holds that word itself, and the index has it).
    ins = insideOf(rows);
    if (x) {
      hits = new Set();
      for (const w of q) rowsHit(x, w, hits);
      let fewest = null;
      for (const w of q) {
        const named = [...ins.places.values()].filter((g) => hit(w, placeWordsOf(g.row))), n = named.reduce((s, g) => s + ins.holds(g.id).length, 0);
        if (!fewest || n < fewest.n) fewest = { named, n };
        if (!n) break;
      }
      for (const g of fewest.named) for (const id of ins.holds(g.id)) hits.add(rows.get(id));
    }
  }
  for (const row of list) {
    if (hits && !hits.has(row)) continue;
    if (within && !within.has(row.id)) continue;
    let w = x?.of.get(row)?.w;
    if (!w) {
      const k = row.entry ?? row.kind;
      if (kinds && !kindWords.has(k)) kindWords.set(k, kindWordsOf(kinds[k]));
      const own = wordsOf(row), kw = kindWords.get(k);
      w = kw?.length ? { ...own, what: [...own.what, ...kw] } : own;
    }
    const held = ins?.of(row.id);
    if (held?.length) w = { ...w, up: held.flatMap((g) => placeWordsOf(g.row)) };
    const full = w.name.join(' ') === q.join(' '), inside = nameIn(q, w.name);
    const s = row.id === whole || row.soul === whole ? 1000 : full ? 100 + score(q, w) : inside ? 50 + inside : score(q, w);
    // #5926: a creator's kind record (`souls:kind`) is no place or thing; it shows only when asked for.
    if (s && !kindRows && isKindRow(row)) hidden++;
    else if (s) out.push({ s, row, m: metres?.(row) ?? Infinity });
  }
  out.sort((a, b) => b.s - a.s || a.m - b.m || byName(String(a.row.name), String(b.row.name)));
  const where = (row) => { const at = ins ? placeNameIn(rows, ins, row) : row.path?.length ? placeName(row.path) : null; return at ? { in: at } : {}; };
  const found = out.slice(0, limit).map(({ row, m }) => ({ id: row.id, name: row.name, ...(row.page ? { page: row.page } : {}), kind: row.kind, ...(row.soul ? { soul: row.soul, parent: row.parent } : {}), ...where(row), ...(Number.isFinite(m) ? { metres: Math.round(m) } : {}) }));
  return { found, ...(out.length > limit ? { more: out.length - limit } : {}), ...(hidden ? { hidden: { kinds: hidden, show: '--kinds' } } : {}) };
}

/** #5926: a row that is a kind's record (`souls:kind`, any revision), not a place or a thing. */
export const isKindRow = (r) => /(^|:)kind$/.test(String(r?.kind ?? '').replace(/@.*$/, ''));
