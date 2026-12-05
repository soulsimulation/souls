// `find` (Engine v2 R7, #2701): one search over whatever the copy holds. The scoring is today's
// (`tools/world-launcher/soul/catalog.mjs`, pure, no network), ported onto the copy's rows: a row is a node the copy
// holds, `{ id, name, kind, path }`, its name as `brief/copy.mjs` gives it. E1's world-wide index and "where is this
// Soul" are read through this same search, so there is no second one.
//
// A word scores 5 in the name, 4 in the id or an alias, 2 in the kind or in the name of what it is in (K09a, its `up`),
// 1 in the verbs it offers or what the row says it is (its description, `what`, and its kind's words), and a row
// missing any word scores nothing. The full name or a full alias scores 100 more, a whole name or alias standing in the
// words 50 more, and so does a row whose own words hit the rest of the words once the whole name of a row it is in is
// taken out ("the piano in eden house 3"). Each row found says why (`why`).
// What a row is in is its tree's (`up`) joined with the places that hold it by their outlines (K16, `chainOf`): "the
// screen in the cinema" finds a screen in a named place, and a named place inside a building is in that building.
// K09b (#6093): a row's state words (`state.mjs`: "free", "taken", "lit", "silent", "held") score 2 as the words of
// what it is now, in the same index; `--state <word>` keeps the rows whose state reads that word exactly.

import { insideOf } from '../brief/inside.mjs';
import { stateDefsOf, stateOf, stateWordsOf } from './state.mjs';

const byName = new Intl.Collator('en', { numeric: true }).compare;
const STOP = new Set(['the', 'a', 'an', 'to', 'into', 'onto', 'of', 'in', 'at', 'on', 'for', 'and', 'some', 'somewhere', 'place', 'go', 'walk', 'find', 'near', 'nearest', 'closest', 'me',
  // K09a: the words of a question asked by what a thing does ("something to cook on", "where can I sit")
  'something', 'where', 'can', 'i', 'do', 'my']);
export const tokensOf = (s) => String(s ?? '').toLowerCase().split(/[^a-z0-9]+/).filter((w) => w && !STOP.has(w));
export const stem = (w) => (w.length > 4 && w.endsWith('ies') ? w.slice(0, -3) + 'y' : w.length > 3 && w.endsWith('s') && !w.endsWith('ss') ? w.slice(0, -1) : w);
export const hit = (q, words) => words.some((w) => w === q || stem(w) === stem(q) || (q.length >= 4 && w.startsWith(q)));

/** The fields a word may hit, in the order it is tried, with what each scores. */
const SCORES = [['name', 5], ['id', 4], ['alias', 4], ['kind', 2], ['up', 2], ['state', 2], ['verb', 1], ['what', 1]];
const SCORE = new Map(SCORES);
/** The first field word `w` hits, or null. */
const fieldOf = (w, fields) => SCORES.find(([f]) => hit(w, fields[f] ?? []))?.[0] ?? null;
const OWN = new Set(['name', 'id', 'alias', 'kind', 'state', 'verb', 'what']);

/** catalog.mjs `score`: every word must hit a field; the name exactly adds 6. */
export function score(q, fields) {
  let s = 0;
  for (const w of q) {
    const f = fieldOf(w, fields);
    if (!f) return 0;
    s += SCORE.get(f);
  }
  return s + (fields.name.join(' ') === q.join(' ') ? 6 : 0);
}

/** Where a name of two words or more stands whole in the words, or -1. */
function spanOf(q, name) {
  const n = name.length;
  if (n < 2 || n > q.length) return -1;
  for (let i = 0; i + n <= q.length; i++) if (name.every((w, j) => w === q[i + j])) return i;
  return -1;
}
/** K09a: "X in Y", where Y is the whole name or an alias of a row this one is in: 50, Y's length and X's score, when
 *  a word of X hits the row's own fields; else 0. */
export function inScore(q, fields) {
  let best = 0;
  for (const name of fields.upNames ?? []) {
    const at = spanOf(q, name);
    if (at < 0) continue;
    const rest = [...q.slice(0, at), ...q.slice(at + name.length)];
    if (!rest.some((w) => OWN.has(fieldOf(w, fields)))) continue;
    const s = score(rest, fields);
    if (s) best = Math.max(best, 50 + name.length + s);
  }
  return best;
}

/** catalog.mjs `nameIn`: the length of a name of two words or more standing whole in the words, or 0. */
export function nameIn(q, name) {
  const n = name.length;
  if (n < 2 || n > q.length) return 0;
  for (let i = 0; i + n <= q.length; i++) if (name.every((w, j) => w === q[i + j])) return n;
  return 0;
}

/** K09a: what a row is in, nearest first (`up`, `brief/copy.mjs` `rowsOf`); for a row that has none but a path, the
 *  names in its path, as `placeName` reads them. */
export function upOf(row) {
  if (row.up) return row.up;
  return (row.path ?? []).filter((n) => !NAMELESS.test(n)).reverse().map((name) => ({ name }));
}
const NAMELESS = /^[a-z_]+ \d+$/;
/** Where a row is, `in`: the nearest three names it is in (`up`, or `chainOf`'s), else by its path (`placeName`). */
export const inOf = (row, up = row.up) => (up?.length ? up.slice(0, 3).map((u) => u.name).join(', ') : row.path?.length ? placeName(row.path) : undefined);

/**
 * K16: what a row is in, nearest first: its tree's (`upOf`) joined with the named places that hold it by their outlines
 * (`ins`, `../brief/inside.mjs` `insideOf`). A place in a building sits just inside that building; a place with none
 * sits outside every building (after the last building, else before the first region, else last). A named place in a
 * building (K14) stands under the open ground, so it is in its building and what that is in. `null` when the row's own
 * `up` stands as it is.
 */
export function chainOf(rows, ins, row) {
  const b = rows && row.within?.in !== undefined ? rows.get(row.within.in) : null;
  const held = ins ? ins.of(row.id).filter((g) => !NAMELESS.test(g.row.name)) : [];
  if (!b && !held.length) return null;
  const entry = (r, scale, by) => ({ id: r.id, name: r.name, scale, by, ...(r.aliases?.length ? { aliases: r.aliases } : {}) });
  const up = (b ? [entry(b, b.scale ?? 'building', 'tree'), ...upOf(b)] : [...upOf(row)]).filter((u) => !held.some((g) => g.id === u.id));
  for (const g of held.filter((h) => h.in !== undefined)) {
    const at = up.findIndex((u) => u.id === g.in);
    up.splice(at < 0 ? up.length : at, 0, entry(g.row, 'place', 'outline'));
  }
  const last = up.findLastIndex((u) => u.scale === 'building'), region = up.findIndex((u) => u.scale === 'region');
  let at = last >= 0 ? last + 1 : region >= 0 ? region : up.length;
  for (const g of held.filter((h) => h.in === undefined)) up.splice(at++, 0, entry(g.row, 'region', 'outline'));
  return up;
}
/** A row's words with what `chainOf` says it is in, in place of its tree's. */
const withChain = (w, up) => {
  const upNames = up.flatMap((u) => [u.name, ...(u.aliases ?? [])].map(tokensOf)).filter((t) => t.length);
  return { ...w, up: upNames.flat(), upNames };
};

const WORDS = new WeakMap();
const wordsOf = (row) => {
  let w = WORDS.get(row);
  if (!w) {
    const upNames = upOf(row).flatMap((u) => [u.name, ...(u.aliases ?? [])].map(tokensOf)).filter((t) => t.length);
    WORDS.set(row, (w = { name: tokensOf(row.name), id: [...tokensOf(row.id), ...tokensOf(row.soul)], alias: (row.aliases ?? []).flatMap(tokensOf), kind: tokensOf(row.kind), what: tokensOf(row.what), up: upNames.flat(), upNames, verb: [], state: [], states: [], names: [tokensOf(row.name), ...(row.aliases ?? []).map(tokensOf)] }));
  }
  return w;
};

/** K09a: the act words a kind entry offers (`check/offers.mjs` `offersOf`; kept once per kind, never on a row):
 *  `walk`, `sit` and `lie` where it has a slot of that posture and no form of that name, and its forms' names. */
export function verbsOf(e) {
  const forms = Object.keys(e?.forms ?? {}), slots = Object.values(e?.slots ?? {});
  return ['walk', ...['sit', 'lie'].filter((p) => !forms.includes(p) && slots.some((s) => s?.posture === p)), ...forms];
}
/** A row's words with its kind's: its words for what it is (`kindWordsOf`) and its verbs, kept per kind in `cache`;
 *  and K09b, its state's (`state.mjs`), read from the row and its kind's fields, `rows` naming who holds it. */
function withKind(row, kinds, cache, rows = null) {
  const own = wordsOf(row);
  if (!kinds) return own;
  const k = row.entry ?? row.kind;
  let c = cache.get(k);
  if (!c) { const verbs = verbsOf(kinds[k]); cache.set(k, (c = { what: kindWordsOf(kinds[k]), verbs, verb: verbs.flatMap(tokensOf), defs: stateDefsOf(kinds[k]) })); }
  const states = stateWordsOf(stateOf(row, c.defs, rows));
  return { ...own, what: c.what.length ? [...own.what, ...c.what] : own.what, verb: c.verb, verbs: c.verbs, state: states.flatMap((s) => tokensOf(s.word)), states };
}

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
      for (const end = Math.min(list.length, i + INDEX_SLICE); i < end; i++) add(x, list[i], kinds, rows);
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
    add(x, row, kinds, rows);
  }
  for (const [id, old] of was) if (!rows.has(id)) drop(x, old);
  x.rows = rows;
  return x;
}
const FIELDS = ['name', 'id', 'alias', 'kind', 'up', 'state', 'verb', 'what'];
function add(x, row, kinds, rows) {
  const w = withKind(row, kinds, x.kindWords, rows);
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
export function find(rows, words, { limit = 8, within, metres, kinds, kindRows = false, in: place = null, verb = null, state = null } = {}) {
  // #6062: an id given whole (a row's, or a Soul's for its body, as `memory` names people) is that row, first.
  const q = tokensOf(words), out = [], kindWords = new Map(), whole = String(words ?? '').trim();
  let hidden = 0;
  // K09a: `--in <place>` keeps the rows inside that place (its id, or its name or an alias exactly), `--verb <v>` the
  // rows whose kind offers that act word exactly; either alone lists them.
  const inside = String(place ?? '').trim(), does = String(verb ?? '').trim().toLowerCase(), filters = [];
  if (inside) { const lp = inside.toLowerCase(); filters.push((row, w, up) => up.some((u) => u.id === inside || String(u.name).toLowerCase() === lp || (u.aliases ?? []).some((a) => a.toLowerCase() === lp))); }
  if (does) filters.push((row, w) => (w.verbs ?? []).includes(does));
  // K09b: `--state <word>` the rows whose state reads that word exactly ("free", "lit", "quiet_piano")
  const is = String(state ?? '').trim().toLowerCase().replace(/\s+/g, '_');
  if (is) filters.push((row, w) => (w.states ?? []).some((s) => s.word === is));
  if (!q.length && !filters.length) return { found: [], note: 'Say what to find.' };
  // A row any word scores holds a word each of them hits, and a whole name standing in the words holds one of them:
  // the rows no word hits score nothing, and are passed by without reading them.
  let x = null, hits = null, list = rows, ins = null;
  if (rows instanceof Map) {
    list = rows.values();
    x = indexOf(rows, kinds);
    // K16: the places holding rows by their outlines. A row the words score holds every word, in its own words or a
    // holding place's: so the rows held by the places one word names are enough, the word whose places hold fewest
    // (none, when a word names no place: every row it scores then holds that word itself, and the index has it).
    // `--in <place>` alone lists the rows the places of that id or name hold.
    ins = insideOf(rows);
    if (x && q.length) {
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
    const chain = chainOf(rows instanceof Map ? rows : null, ins, row), up = chain ?? upOf(row);
    const own = x?.of.get(row)?.w ?? withKind(row, kinds, kindWords, rows instanceof Map ? rows : null), w = chain ? withChain(own, chain) : own;
    if (filters.length && !filters.every((f) => f(row, w, up))) continue;
    let s = 1;
    if (q.length) {
      // An alias is another name (K17, #6068): one the words are in full, or hold whole, counts as the name does
      const said = q.join(' '), full = w.names.some((n) => n.join(' ') === said), named = Math.max(...w.names.map((n) => nameIn(q, n)));
      s = row.id === whole || row.soul === whole ? 1000 : Math.max(full ? 100 + score(q, w) : named ? 50 + named : score(q, w), inScore(q, w));
    }
    // #5926: a creator's kind record (`souls:kind`) is no place or thing; it shows only when asked for.
    if (s && !kindRows && isKindRow(row)) hidden++;
    else if (s) out.push({ s, row, w, up, m: metres?.(row) ?? Infinity });
  }
  out.sort((a, b) => b.s - a.s || a.m - b.m || byName(String(a.row.name), String(b.row.name)));
  const found = out.slice(0, limit).map(({ row, w, up, m }) => {
    const at = inOf(row, up), why = whyOf(q, w, up, inside, does, is);
    return { id: row.id, name: row.name, ...(row.page ? { page: row.page } : {}), kind: row.kind, ...(row.soul ? { soul: row.soul, parent: row.parent } : {}), ...(at ? { in: at } : {}), ...(Number.isFinite(m) ? { metres: Math.round(m) } : {}), ...(why.length ? { why } : {}) };
  });
  return { found, ...(out.length > limit ? { more: out.length - limit } : {}), ...(hidden ? { hidden: { kinds: hidden, show: '--kinds' } } : {}) };
}

/** A place's words for `find`: its name's and its aliases' (K16: a row it holds scores them as what it is in). */
const PLACE_WORDS = new WeakMap();
const placeWordsOf = (row) => {
  let w = PLACE_WORDS.get(row);
  if (!w) PLACE_WORDS.set(row, (w = [...tokensOf(row.name), ...(row.aliases ?? []).flatMap(tokensOf)]));
  return w;
};

/** K09a: why a row was found, a line per field its words hit (`name: piano`, `in: <the name it is in>`, `does: sit`,
 *  `kind`, `alias`, `id`, `is`: its kind's words for what it is; K09b `state`: the fact a word reads, `free: 2 of 2`,
 *  `held by Oriel`, `music: silent`), and the filters it passed. */
function whyOf(q, w, up, inside, does, is) {
  const by = new Map();
  for (const word of q) {
    const f = fieldOf(word, w);
    if (!f) continue;
    const said = f === 'up' ? up.find((u) => [u.name, ...(u.aliases ?? [])].some((n) => hit(word, tokensOf(n))))?.name ?? word
      : f === 'verb' ? (w.verbs ?? []).find((v) => hit(word, tokensOf(v))) ?? word
      : f === 'state' ? (w.states ?? []).find((s) => hit(word, tokensOf(s.word)))?.said ?? word : word;
    const key = WHY[f];
    if (!by.has(key)) by.set(key, []);
    if (!by.get(key).includes(said)) by.get(key).push(said);
  }
  const out = [...by].map(([k, v]) => `${k}: ${v.join(k === 'in' || k === 'state' ? '; ' : ' ')}`);
  if (inside) out.push(`in: ${up.find((u) => u.id === inside)?.name ?? inside} (--in)`);
  if (does) out.push(`does: ${does} (--verb)`);
  if (is) out.push(`state: ${(w.states ?? []).find((s) => s.word === is)?.said ?? is} (--state)`);
  return out;
}
const WHY = { name: 'name', id: 'id', alias: 'alias', kind: 'kind', up: 'in', state: 'state', verb: 'does', what: 'is' };

/** #5926: a row that is a kind's record (`souls:kind`, any revision), not a place or a thing. */
export const isKindRow = (r) => /(^|:)kind$/.test(String(r?.kind ?? '').replace(/@.*$/, ''));
