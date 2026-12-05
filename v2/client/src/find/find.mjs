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
//
// K10 (#6060): the word a name ends on scores 3 more when it is the word wanted (the last before "in", "at", "of"), so
// "kitchen" is the room before the kitchen knife and "the fridge in the kitchen" the fridge; among equal scores the
// larger comes first. When no row holds every word, `forgiving` reads them another way, in order: without words that
// say a state or what to do there ("free", "get"), with a word said another way (`SAME`) or misspelt (one edit, two
// from eight letters, the same first letter, read as a word of a name), and without a clause about its state ("that has
// been announced"); the answer names what it left out (`unmatched`) and how it read a word (`read`). A word no row holds is
// never left out of `found`: nothing is found, the note says so, and `near` holds the nearest names. Rows that fit
// equally say what tells them apart (`apart`, `tied`). No model and no network.

import { insideOf } from '../brief/inside.mjs';
import { stateDefsOf, stateOf, stateWordsOf } from './state.mjs';

const byName = new Intl.Collator('en', { numeric: true }).compare;
const STOP = new Set(['the', 'a', 'an', 'to', 'into', 'onto', 'of', 'in', 'at', 'on', 'for', 'and', 'some', 'somewhere', 'place', 'go', 'walk', 'find', 'near', 'nearest', 'closest', 'me',
  // K09a: the words of a question asked by what a thing does ("something to cook on", "where can I sit")
  'something', 'where', 'can', 'i', 'do', 'my']);
export const tokensOf = (s) => String(s ?? '').toLowerCase().split(/[^a-z0-9]+/).filter((w) => w && !STOP.has(w));
export const stem = (w) => (w.length < 4 || w[w.length - 1] !== 's' ? w : w.length > 4 && w.endsWith('ies') ? w.slice(0, -3) + 'y'
  : w.length > 5 && w.endsWith('es') && /(ch|sh|ss|x)es$/.test(w) ? w.slice(0, -2) : !w.endsWith('ss') ? w.slice(0, -1) : w);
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
/** K10: a kind's words without its namespace or revision: every Eden kind is `eden:`, which says nothing of what a
 *  thing is (K17's false hit: "eden house 3" matched a thing by its kind's "eden"). */
const kindTokens = (kind) => tokensOf(String(kind ?? '').replace(/@.*$/, '').replace(/^[a-z0-9_-]+:/, ''));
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
    WORDS.set(row, (w = { name: tokensOf(row.name), id: [...tokensOf(row.id), ...tokensOf(row.soul)], alias: (row.aliases ?? []).flatMap(tokensOf), kind: kindTokens(row.kind), what: tokensOf(row.what), up: upNames.flat(), upNames, verb: [], state: [], states: [], names: [tokensOf(row.name), ...(row.aliases ?? []).map(tokensOf)], heads: headsOf([row.name, ...(row.aliases ?? [])]) }));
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
    INDEXES.set(slot, (x = { rows: null, byStem: new Map(), words: new Map(), names: new Map(), of: new Map(), kindWords: new Map() }));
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
/** K10: the fields holding names: the words a misspelt word is read as (never a kind's or a description's words). */
const NAMES = ['name', 'alias', 'up'];
function add(x, row, kinds, rows) {
  const w = withKind(row, kinds, x.kindWords, rows);
  x.of.set(row, { w });
  for (const f of FIELDS) for (const word of w[f]) { put(x.byStem, stem(word), row); put(x.words, word, row); }
  for (const f of NAMES) for (const word of w[f]) put(x.names, word, row);
}
function drop(x, row) {
  const at = x.of.get(row);
  if (!at) return;
  x.of.delete(row);
  for (const f of FIELDS) for (const word of at.w[f]) { take(x.byStem, stem(word), row); take(x.words, word, row); }
  for (const f of NAMES) for (const word of at.w[f]) take(x.names, word, row);
}
// A word most rows hold once is kept as that row alone, and as a set once a second row holds it.
const put = (m, k, row) => { const s = m.get(k); if (s === undefined) m.set(k, row); else if (s instanceof Set) s.add(row); else if (s !== row) m.set(k, new Set([s, row])); };
const take = (m, k, row) => { const s = m.get(k); if (s === row) m.delete(k); else if (s instanceof Set && s.delete(row) && !s.size) m.delete(k); };
const each = (s) => (s === undefined ? [] : s instanceof Set ? s : [s]);
/** The rows a word can hit (`hit`): those holding a word of its stem, or, for a word of four letters or more, a word it begins. */
function rowsHit(x, q, into) {
  for (const row of each(x.byStem.get(stem(q)))) into.add(row);
  if (q.length >= 4) for (const [word, rs] of x.words) if (word.startsWith(q)) for (const row of each(rs)) into.add(row);
  return into;
}

/** The rows the words find, best first (then nearest, then by name), at most `limit`, and how many more there were.
 *  `rows` is the rows' list, or the copy's Map of rows by id (`rowsOf`), which is searched by its words (`indexOf`).
 *  `metres(row)`, when given, is how far the row is from the asker: each found row carries it (world-wide, no radius).
 *  `kinds`, the kind entries by kind, adds each kind's words (`kindWordsOf`). `self`, the asking Soul's id (#6190): its
 *  own body is never found, nor named as nearest ("somewhere to sit" is never the body that asks). */
export function find(rows, words, { limit = 8, within, metres, kinds, kindRows = false, in: place = null, verb = null, state = null, self = null } = {}) {
  const mine = (row) => self != null && (row.id === self || row.soul === self);
  // #6062: an id given whole (a row's, or a Soul's for its body, as `memory` names people) is that row, first.
  const q = tokensOf(words), kindWords = new Map(), whole = String(words ?? '').trim();
  // K09a: `--in <place>` keeps the rows inside that place (its id, or its name or an alias exactly), `--verb <v>` the
  // rows whose kind offers that act word exactly; either alone lists them.
  const inside = String(place ?? '').trim(), does = String(verb ?? '').trim().toLowerCase(), filters = [];
  if (inside) { const lp = inside.toLowerCase(); filters.push((row, w, up) => up.some((u) => u.id === inside || String(u.name).toLowerCase() === lp || (u.aliases ?? []).some((a) => a.toLowerCase() === lp))); }
  if (does) filters.push((row, w) => (w.verbs ?? []).includes(does));
  // K09b: `--state <word>` the rows whose state reads that word exactly ("free", "lit", "quiet_piano")
  const is = String(state ?? '').trim().toLowerCase().replace(/\s+/g, '_');
  if (is) filters.push((row, w) => (w.states ?? []).some((s) => s.word === is));
  if (!q.length && !filters.length) return { found: [], note: 'Say what to find.' };
  const map = rows instanceof Map ? rows : null, x = map ? indexOf(map, kinds) : null;
  // K16: the places holding rows by their outlines
  const ins = map ? insideOf(map) : null;
  const list = map || Array.isArray(rows) ? rows : [...rows];
  const each = () => (list instanceof Map ? list.values() : list);
  /** A row's words and what it is in (K16: its tree's joined with the places holding it), kept for this find. */
  const info = new Map(), infoOf = (row) => {
    let r = info.get(row);
    if (!r) {
      const chain = chainOf(map, ins, row), own = x?.of.get(row)?.w ?? withKind(row, kinds, kindWords, map);
      info.set(row, (r = { up: chain ?? upOf(row), w: chain ? withChain(own, chain) : own }));
    }
    return r;
  };
  const wordsOfRow = (row) => infoOf(row).w;
  /** K16: the rows held by the places a word names. */
  const namedBy = (w) => (ins ? [...ins.places.values()].filter((g) => hit(w, placeWordsOf(g.row))) : []);
  let hidden = 0;
  // K10: the word that says what is wanted: the last before "in", "at", "on", "of" ("the fridge in the kitchen")
  const head = tokensOf(String(words ?? '').toLowerCase().split(/\b(?:in|inside|at|on|of|near|by|with)\b/)[0]).at(-1) ?? q.at(-1);
  /** The rows a word hits, by the index, kept for this find. */
  const hitBy = new Map(), hitsOf = (w) => {
    let s = hitBy.get(w);
    if (!s) {
      hitBy.set(w, (s = rowsHit(x, w, new Set())));
      for (const g of namedBy(w)) for (const id of ins.holds(g.id)) s.add(map.get(id));
    }
    return s;
  };
  /** The rows the words `q` find, scored; `h` is the word that says what is wanted. `every` (K10's other readings):
   *  only the rows holding a word each word hits, so a reading costs no more than its rarest word's rows. */
  const rank = (q, h = head, every = false) => {
    const out = [];
    hidden = 0;
    // A row any word scores holds a word each of them hits, and a whole name standing in the words holds one of them:
    // the rows no word hits score nothing, and are passed by without reading them.
    let hits = null;
    if (x && q.length && every) {
      const sets = q.map(hitsOf).sort((a, b) => a.size - b.size);
      hits = [...sets[0]].filter((row) => sets.every((s) => s.has(row)));
    } else if (x && q.length) {
      hits = new Set();
      for (const w of q) rowsHit(x, w, hits);
      // K16: a row the words score holds every word, in its own words or a holding place's: so the rows held by the
      // places one word names are enough, the word whose places hold fewest (none, when a word names no place)
      let fewest = null;
      for (const w of q) {
        const named = namedBy(w), n = named.reduce((s, g) => s + ins.holds(g.id).length, 0);
        if (!fewest || n < fewest.n) fewest = { named, n };
        if (!n) break;
      }
      for (const g of fewest.named) for (const id of ins.holds(g.id)) hits.add(map.get(id));
    }
    for (const row of hits ?? each()) {
      if (!row || (within && !within.has(row.id)) || mine(row)) continue;
      const { w, up } = infoOf(row);
      if (filters.length && !filters.every((f) => f(row, w, up))) continue;
      let s = 1;
      if (q.length) {
        // An alias is another name (K17, #6068): one the words are in full, or hold whole, counts as the name does
        const said = q.join(' '), full = w.names.some((n) => n.join(' ') === said), named = Math.max(...w.names.map((n) => nameIn(q, n)));
        const own = score(q, w);
        s = row.id === whole || row.soul === whole ? 1000 : Math.max(full ? 100 + own : named ? 50 + named : own, inScore(q, w));
        // K10: every word in its name ("fridge in eden house 1" and eden-house-1-fridge) counts as a name standing whole
        if (s && s < 100 && q.length > 1 && own >= 5 * q.length) s = Math.max(s, 50 + q.length);
        // K10: the word a name ends on says what it is: "the library" is the library before the library's dome
        if (s && s < 1000 && h && w.heads.some((n) => n === h || stem(n) === stem(h))) s += HEAD;
        // K10: a name that says otherwise: "swimming pool" is not the pond called "swimming pond" whose kind says "pool"
        else if (s && s < 100 && otherwise(q, h, w)) s = 0;
      }
      // #5926: a creator's kind record (`souls:kind`) is no place or thing; it shows only when asked for.
      if (s && !kindRows && isKindRow(row)) hidden++;
      else if (s) out.push({ s, row, w, up, m: metres?.(row) ?? Infinity });
    }
    // Best first; among equals the larger (K10: "kitchen" is the room before the kitchen's knife), then nearest, then by name.
    return out.sort((a, b) => b.s - a.s || bigness(b.row) - bigness(a.row) || a.m - b.m || byName(String(a.row.name), String(b.row.name)));
  };
  let out = rank(q), used = q, unmatched = [], read = [], near = null, known = null, names = null;
  /** Every word the rows hold (K10), and every word of their names, each read once a find. */
  const vocab = () => (known ??= x ? [...x.words.keys()] : [...vocabOf(each(), wordsOfRow, FIELDS)]);
  const nameWords = () => (names ??= x ? [...x.names.keys()] : [...vocabOf(each(), wordsOfRow, NAMES)]);
  /** Whether a row holds a word `w` hits (`hit`). */
  const held = (w) => (x ? x.byStem.has(stem(w)) || (w.length >= 4 && vocab().some((k) => k.startsWith(w))) : vocab().some((k) => hit(w, [k])));
  // K10: no row holds every word: forgive (a word misspelt or said another way, a state, a stray word), and say how.
  // Not while a Map's index is first built: each other reading would read every row (a cold Eden find took 0.4 s).
  if (!out.length && q.length && (x || !(rows instanceof Map))) {
    for (const t of forgiving(q, held, nameWords, head)) {
      let best = null;
      for (const alt of t.alts) {
        const o = rank(alt.q, alt.head, true);
        if (o.length) for (const r of o) r.s -= alt.cost;
        if (o.length && (!best || o[0].s > best.out[0].s)) best = { out: o, alt };
      }
      if (!best) continue;
      if (t.near) { near = { out: best.out, unmatched: t.unmatched }; break; }
      out = best.out.sort((a, b) => b.s - a.s || bigness(b.row) - bigness(a.row) || a.m - b.m || byName(String(a.row.name), String(b.row.name)));
      ({ q: used } = best.alt);
      unmatched = t.unmatched;
      read = best.alt.read;
      break;
    }
  }
  const shown = (r) => {
    const { row, w, up, m } = r, at = inOf(row, up), why = whyOf(used, w, up, inside, does, is);
    return { id: row.id, name: row.name, ...(row.page ? { page: row.page } : {}), kind: row.kind, ...(row.soul ? { soul: row.soul, parent: row.parent } : {}), ...(at ? { in: at } : {}), ...(Number.isFinite(m) ? { metres: Math.round(m) } : {}), ...(why.length ? { why } : {}) };
  };
  const found = out.slice(0, limit).map(shown);
  const said = {
    ...(unmatched.length ? { unmatched } : {}),
    ...(read.length ? { read } : {}),
  };
  if (!found.length && q.length) {
    // K10: nothing holds the words: say so, and the nearest names: the rows that hold the most of them, else the
    // names nearest in spelling
    const missing = near?.unmatched ?? q.filter((w) => !held(w));
    if (!near) {
      // the rows holding the most of the words, the rarest words first (each word's rows read once, by the index)
      const kept = q.filter((w) => !missing.includes(w)), n = new Map();
      for (const w of kept) for (const row of x ? hitsOf(w) : each()) if (x || hit(w, FIELDS.flatMap((f) => wordsOfRow(row)[f]))) n.set(row, (n.get(row) ?? 0) + 1);
      let most = 0;
      for (const k of n.values()) most = Math.max(most, k);
      const o = [...n].filter(([row, k]) => k === most && (kindRows || !isKindRow(row)) && (!within || within.has(row.id)) && !mine(row))
        .map(([row]) => ({ row, ...infoOf(row), m: metres?.(row) ?? Infinity }))
        .sort((a, b) => bigness(b.row) - bigness(a.row) || a.m - b.m || byName(String(a.row.name), String(b.row.name)));
      if (!o.length) for (const w of missing) for (const t of spelt(w, nameWords(), true, 2)) o.push(...rank([t]).slice(0, 1));
      near = { out: o };
    }
    const nearest = near.out.slice(0, 3).map(shown);
    return { found, note: `Nothing here is called "${q.join(' ')}"${missing.length ? `; no name holds ${missing.map((w) => `"${w}"`).join(', ')}` : ''}.${nearest.length ? ` Nearest: ${nearest.map((r) => r.name).join(', ')}.` : ''}`,
      ...(missing.length ? { unmatched: missing } : {}), ...(nearest.length ? { near: nearest } : {}), ...(hidden ? { hidden: { kinds: hidden, show: '--kinds' } } : {}) };
  }
  // K10: several rows fit equally: each says what tells it apart (where it is, how far), so the asker can choose
  const tied = out.length > 1 && out[1].s === out[0].s ? out.filter((r) => r.s === out[0].s).length : 0;
  if (tied) {
    const top = found.slice(0, Math.min(tied, found.length)), by = APART.find((k) => new Set(top.map((f) => f[k])).size === top.length) ?? APART.find((k) => new Set(top.map((f) => f[k])).size > 1);
    if (by) for (const f of top) if (f[by] !== undefined) f.apart = by === 'metres' ? `${f.metres} m away` : `${by}: ${f[by]}`;
    said.tied = tied;
  }
  return { found, ...said, ...(out.length > limit ? { more: out.length - limit } : {}), ...(hidden ? { hidden: { kinds: hidden, show: '--kinds' } } : {}) };
}

/** K10: what tells tied rows apart, in the order asked: where each is, then how far. */
const APART = ['in', 'metres'];
/** K10: the head word of a name (the word it ends on) scores this much more. */
const HEAD = 3;
/** K10: the larger of two rows that score the same comes first (catalog §2's scales). */
const BIG = { region: 5, building: 4, place: 3, soul: 2, thing: 1, part: 0 };
const bigness = (row) => BIG[row.scale] ?? 1;
/** The head words of a row's names: each name's last word that is not a number, before any words in brackets. */
const headsOf = (names) => names.map((n) => tokensOf(String(n ?? '').replace(/\(.*$/, '')).filter((t) => !/^\d+$/.test(t)).at(-1)).filter(Boolean);

/** K10: whether a row's name says the wanted word otherwise: the word before it in the words stands in the name before
 *  another word ("swimming pool" and a "swimming pond"), and only the row's description or kind's words hold it. */
function otherwise(q, h, w) {
  const at = q.indexOf(h);
  if (at < 1 || fieldOf(h, w) !== 'what') return false;
  const before = q[at - 1];
  return w.names.some((n) => n.some((t, i) => i + 1 < n.length && hit(before, [t]) && !hit(h, [n[i + 1]])));
}

/** Every word the rows hold in `fields`, once. */
function vocabOf(rows, wordsOfRow, fields) {
  const v = new Set();
  for (const row of rows) { const w = wordsOfRow(row); for (const f of fields) for (const word of w[f]) v.add(word); }
  return v;
}

// ---- K10: forgiving ------------------------------------------------------------------------------------------------

/** Another way of saying a word (by its stem), each alternative as words; general English, no world's names. */
const SAME = new Map(Object.entries({
  lake: ['pond'], pond: ['lake'], fridge: ['refrigerator'], refrigerator: ['fridge'], sofa: ['couch'], couch: ['sofa'],
  armchair: ['recliner', 'chair'], teapot: ['kettle'], kettle: ['teapot'], tv: ['television', 'monitor', 'screen'],
  television: ['tv', 'monitor'], screen: ['monitor'], monitor: ['screen'], bush: ['shrub', 'scrub'], shrub: ['bush', 'scrub'],
  doctor: ['clinic', 'surgery'], clinic: ['doctor'], gas: ['petrol'], petrol: ['gas'], square: ['plaza'], plaza: ['square'],
  dock: ['harbour', 'pier'], stand: ['stall', 'kiosk'], stall: ['stand', 'kiosk'], kiosk: ['stall', 'stand'],
  mug: ['cup'], cup: ['mug'], shop: ['store'], store: ['shop'], toilet: ['wc', 'bathroom'], bathroom: ['toilet', 'wc'],
  bin: ['trash'], trash: ['bin'], train: ['railway', 'station'], railway: ['train'],
  // what a thing is for: the things that do it
  cook: ['kitchen', 'stove', 'oven'], pray: ['church', 'chapel'], wash: ['sink', 'basin', 'shower'],
  swim: ['pool', 'beach'], sleep: ['bed'], eat: ['dining', 'kitchen', 'cafe'], read: ['library', 'book'],
}).map(([k, v]) => [k, v.map((s) => s.split(' '))]));
/** Phrases said another way, as above. */
const SAME2 = new Map(Object.entries({ 'gas station': ['petrol station'], 'filling station': ['petrol station'] })
  .map(([k, v]) => [k, v.map((s) => s.split(' '))]));
/** Words that say a state or what to do there, not what a thing is called: left out when no row holds them all. */
const SOFT = new Set(['free', 'empty', 'vacant', 'available', 'unused', 'busy', 'occupied', 'silent', 'quiet', 'loud', 'open', 'closed', 'old', 'new', 'nice', 'good',
  'get', 'take', 'make', 'have', 'use', 'put', 'buy', 'through', 'with', 'from', 'up', 'down', 'there', 'here', 'nearby', 'any', 'you', 'is', 'are', 'it']);
/** Words that begin a clause about its state ("the lecture that has been announced"): the words before it name the thing. */
const CLAUSE = new Set(['that', 'which', 'who', 'being', 'been', 'where', 'when']);
/** Alternatives tried for one query, at most. */
const MOST = 24;

/** The optimal string alignment distance of `a` and `b`, or more than `most` (stops early). */
export function distance(a, b, most = 2) {
  if (Math.abs(a.length - b.length) > most) return most + 1;
  let p2 = null, p1 = Array.from({ length: b.length + 1 }, (_, j) => j);
  for (let i = 1; i <= a.length; i++) {
    const c = [i];
    let low = i;
    for (let j = 1; j <= b.length; j++) {
      let d = Math.min(p1[j] + 1, c[j - 1] + 1, p1[j - 1] + (a[i - 1] === b[j - 1] ? 0 : 1));
      if (p2 && i > 1 && j > 1 && a[i - 1] === b[j - 2] && a[i - 2] === b[j - 1]) d = Math.min(d, p2[j - 2] + 1);
      c.push(d);
      low = Math.min(low, d);
    }
    if (low > most) return most + 1;
    p2 = p1; p1 = c;
  }
  return p1[b.length];
}

/** The words a misspelt word was likely meant to be: words the rows hold, of the same first letter, one edit away
 *  (two for a word of eight letters or more), the nearest only. A word of four letters only when `short`; `loose`
 *  (for the nearest names of a word nothing holds): up to that many edits and any first letter. */
export function spelt(word, vocab, short = false, loose = 0) {
  if (word.length < (short ? 4 : 5) || /\d/.test(word)) return [];
  const most = loose || (word.length >= 8 ? 2 : 1);
  let best = most + 1, out = [];
  for (const v of vocab) {
    if ((!loose && v[0] !== word[0]) || v.length < 4 || Math.abs(v.length - word.length) > most) continue;
    const d = distance(word, v, most);
    if (d < best) { best = d; out = [v]; } else if (d === best && out.length < 4) out.push(v);
  }
  return best <= most ? out : [];
}

/**
 * K10: the ways to read `q` when no row holds all of its words, in the order tried. Each is `{alts, unmatched, near?}`:
 * `alts` the queries to rank (`{q, head, cost, read}`: a word read another way costs half a point, and says so in
 * `read`; `head` is the word that says what is wanted, as read), `unmatched` the words left out. The last, `near`,
 * leaves out the words no row holds: its rows are only the nearest. `vocab()` is the words of the rows' names.
 */
export function* forgiving(q, held, vocab, head = q.at(-1)) {
  const altsOf = (words, exact = false) => {
    // each word's ways: itself, then a phrase or word said another way, then what it was likely meant to be
    const slots = [];
    for (let i = 0; i < words.length; i++) {
      const pair = `${words[i]} ${words[i + 1]}`, two = exact ? null : SAME2.get(pair);
      if (two) { slots.push([[[words[i], words[i + 1]], null], ...two.map((t) => [t, `${pair} as ${t.join(' ')}`])]); i++; continue; }
      const w = words[i], ways = [[[w], null]];
      if (!exact) for (const t of SAME.get(stem(w)) ?? []) ways.push([t, `${w} as ${t.join(' ')}`]);
      if (!exact && !held(w)) for (const t of spelt(w, vocab(), words.length > 1)) ways.push([[t], `${w} as ${t}`]);
      slots.push(ways);
    }
    let alts = [{ q: [], head: words.includes(head) ? head : words.at(-1), cost: 0, read: [] }];
    for (const ways of slots) {
      alts = alts.flatMap((a) => ways.map(([t, said], k) => ({ q: [...a.q, ...t], head: said && ways[0][0].includes(a.head) ? t.at(-1) : a.head,
        cost: a.cost + 0.5 * k, read: said ? [...a.read, said] : a.read }))).slice(0, MOST);
    }
    return alts;
  };
  // a stray letter ("the doctor's"), and words that say a state or what to do there ("a free bench", "where can I
  // get a drink"), as they are
  const isStray = (w) => /^[a-z]$/.test(w), stray = q.filter(isStray), soft = q.filter((w) => SOFT.has(w));
  let words = q.filter((w) => !isStray(w) && !SOFT.has(w)), unmatched = [...stray, ...soft];
  if (!words.length) { words = q.filter((w) => !isStray(w)); unmatched = stray; }
  if (unmatched.length) yield { alts: altsOf(words, true), unmatched };
  // then each word said another way or misspelt
  yield { alts: altsOf(words), unmatched };
  // a clause about its state: the words before it ("a chess table waiting for players")
  const cut = words.findIndex((w, i) => i > 0 && CLAUSE.has(w));
  if (cut > 0) { unmatched = [...unmatched, ...words.slice(cut)]; words = words.slice(0, cut); yield { alts: altsOf(words), unmatched }; }
  // the rows holding the words some row holds are only the nearest: a word no row holds is not left out of `found`
  const lost = words.filter((w) => !held(w) && !spelt(w, vocab(), words.length > 1).length && !SAME.has(stem(w)));
  if (lost.length && lost.length < words.length) yield { alts: altsOf(words.filter((w) => !lost.includes(w))), unmatched: [...unmatched, ...lost], near: true };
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
