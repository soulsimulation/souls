// The copy as rows (Engine v2 R7, #2701): the daemon's copy of its scope (R5's `Copy`, in WASM memory) read record by
// record from its roots down, each record decoded once by its hash. A row is a node: its id, its name, its kind, its
// parent and the path of names above it, its text quoted, and `own`, its record without its children's hashes, so
// that two versions of a node compare equal when only something below it changed. A row carries its pose as the
// record holds it (#3851: body motion reaches the copy, #3799): `pos`, µm in its parent's frame, and `rot`, a quaternion
// [w, x, y, z]; a moving node's is where its last sample put it.
//
// The records are CBOR in T0's profile (`v2/docs/encoding.md`): unsigned and negative integers, bytes, text, arrays,
// maps and the simple values; this reader takes those and nothing else.

import { createHash } from 'node:crypto';
import { F_HOURS, hoursText } from '../schedule/hours.mjs';

const SIMPLE = { 20: false, 21: true, 22: null };
/** Names in the order a person reads them (`brief.mjs` `byName`, which imports this module). */
const byName = new Intl.Collator('en', { numeric: true }).compare;

/** One CBOR item in T0's profile, as plain values: integers as numbers (BigInt past 2^53), bytes as Uint8Array. */
export function decode(bytes) {
  let at = 0;
  const arg = (info) => {
    if (info < 24) return info;
    const n = 1 << (info - 24);
    if (info > 27) throw new Error('cbor: not in the profile');
    let v = 0n;
    for (let k = 0; k < n; k++) v = (v << 8n) | BigInt(bytes[at++]);
    return v <= BigInt(Number.MAX_SAFE_INTEGER) ? Number(v) : v;
  };
  const item = () => {
    const b = bytes[at++], major = b >> 5, info = b & 31;
    if (major === 7) { if (!(info in SIMPLE)) throw new Error('cbor: not in the profile'); return SIMPLE[info]; }
    const n = arg(info);
    switch (major) {
      case 0: return n;
      case 1: return typeof n === 'bigint' ? -1n - n : -1 - n;
      case 2: { const out = bytes.slice(at, at + n); at += n; return out; }
      case 3: { const out = Buffer.from(bytes.subarray(at, at + n)).toString('utf8'); at += n; return out; }
      case 4: return Array.from({ length: n }, item);
      case 5: { const m = new Map(); for (let k = 0; k < n; k++) { const key = item(); m.set(key, item()); } return m; }
      default: throw new Error('cbor: not in the profile');
    }
  };
  const v = item();
  if (at !== bytes.length) throw new Error('cbor: bytes after the item');
  return v;
}

const hex = (b) => Buffer.from(b).toString('hex');
const NAMES = new WeakMap();
const namesOf = (copy) => { if (!NAMES.has(copy)) NAMES.set(copy, new Map()); return NAMES.get(copy); };
/** The public names the copy was told, `sha256 hex` -> words (#3728: a world's export carries them). */
export const publicNames = (copy) => new Map(namesOf(copy));
const publicRef = (record) => {
  const audience = record.get(5), fields = record.get(6);
  const ref = fields instanceof Map && fields.get(4);
  return audience instanceof Map && audience.get(1) === 1 && ref instanceof Uint8Array && ref.length === 32 ? hex(ref) : null;
};

// A row's name and words come from what the copy was told beside its records as well as from the record itself, so a
// name or words learned bump the copy's generation, and `rowsOf` reads its rows again.
const LEARNED = new WeakMap();
const learned = (copy) => LEARNED.set(copy, (LEARNED.get(copy) ?? 0) + 1);
/** A records answer's records decoded once, for its names, its words and the next rows (`takeRecords`). */
const recordsIn = (frame) => (Array.isArray(frame.get(22)) ? frame.get(22).map((raw) => (raw instanceof Uint8Array && raw.length ? { raw, m: decode(raw) } : null)) : null);

/** After canonical validation, validate the complete optional same-record sidecar before installing any name. */
export function rememberPublicNames(copy, bytes, allowed = null) {
  const frame = decode(bytes);
  namesFrom(copy, frame, frame.has(26) ? recordsIn(frame) : null, allowed);
}
function namesFrom(copy, frame, read, allowed) {
  if (!frame.has(26)) return;
  const records = frame.get(22), pairs = frame.get(26);
  if (frame.has(23) || frame.has(24) || !Array.isArray(records) || !Array.isArray(pairs)) throw new Error('public-name-frame');
  const refs = new Set(read.map((r) => {
    if (!r) throw new Error('public-name-record'); // not bytes, or a withheld record's none
    return publicRef(r.m);
  }).filter(Boolean));
  const pending = new Map();
  for (const pair of pairs) {
    if (!Array.isArray(pair) || pair.length !== 2 || !(pair[0] instanceof Uint8Array) || pair[0].length !== 32 || !(pair[1] instanceof Uint8Array)) throw new Error('public-name-pair');
    const key = hex(pair[0]);
    if (!refs.has(key) || (allowed && !allowed.has(key)) || pending.has(key)) throw new Error('public-name-reference');
    if (createHash('sha256').update(pair[1]).digest('hex') !== key) throw new Error('public-name-hash');
    pending.set(key, new TextDecoder('utf-8', { fatal: true }).decode(pair[1]));
  }
  const names = namesOf(copy);
  let fresh = false;
  for (const [key, text] of pending) if (names.get(key) !== text) { names.set(key, text); fresh = true; }
  if (fresh) learned(copy);
}

const WORDS = new WeakMap();
/** #3703: the public words the world sent beside a records answer (key 27), by reference (`<scope hex>-<counter>`). */
export const publicWordsOf = (copy) => { if (!WORDS.has(copy)) WORDS.set(copy, new Map()); return WORDS.get(copy); };
/**
 * Keeps the `[[reference, words], ...]` sidecar (key 27) of a records answer: only a reference some public record of
 * the same answer holds in its fields, so words reach the copy only beside the record that names them. Anything else
 * in it is ignored, never trusted.
 */
export function rememberPublicWords(copy, bytes) {
  const frame = decode(bytes);
  wordsFrom(copy, frame, Array.isArray(frame.get(27)) ? recordsIn(frame) : null);
}
function wordsFrom(copy, frame, read) {
  const pairs = frame.get(27);
  if (!Array.isArray(pairs) || !read) return;
  const held = new Set();
  for (const r of read) {
    if (!r) continue;
    const audience = r.m.get(5), fields = r.m.get(6);
    if (!(audience instanceof Map && audience.get(1) === 1 && fields instanceof Map)) continue;
    for (const v of fields.values()) { const ref = wordsRef(v); if (ref) held.add(ref); }
  }
  const kept = publicWordsOf(copy);
  let fresh = false;
  for (const pair of pairs) {
    if (!Array.isArray(pair) || pair.length !== 2 || !Array.isArray(pair[0]) || !(pair[1] instanceof Uint8Array)) continue;
    const ref = idText(pair[0]);
    if (!held.has(ref)) continue;
    try {
      const words = new TextDecoder('utf-8', { fatal: true }).decode(pair[1]);
      if (kept.get(ref) !== words) { kept.set(ref, words); fresh = true; }
    } catch { /* not text */ }
  }
  if (fresh) learned(copy);
}

// Records a sync took, decoded as they came, by hash, for the rows read once it ends (`rowsOf`).
const TAKEN = new WeakMap();
/**
 * A sync's records answer, after the copy took it (`copy.onRecords`): its public names and words kept, as
 * `rememberPublicNames` and `rememberPublicWords` keep them, and each record decoded now, a round at a time, so the
 * rows read when the sync ends are not decoded all at once (Eden: 9,588 records held the daemon's loop for seconds).
 * `asked` is the request it answers (`copy.next`), whose hashes name its records in order; a withheld one is empty.
 */
export function takeRecords(copy, bytes, asked = null) {
  const frame = decode(bytes), read = recordsIn(frame);
  namesFrom(copy, frame, read, null);
  wordsFrom(copy, frame, read);
  const hashes = asked ? decode(asked).get(22) : null;
  if (!read || !Array.isArray(hashes) || hashes.length !== read.length) return;
  if (!TAKEN.has(copy)) TAKEN.set(copy, new Map());
  const taken = TAKEN.get(copy);
  read.forEach((r, k) => { if (r) taken.set(hex(hashes[k]), decodedOf(r.m)); });
}
/** The records a sync took and no rows read: let go when a sync starts again (the last one was cut off). */
export const forgetTaken = (copy) => TAKEN.delete(copy);

/** Every field's public words given beside its record, by field number, or null when there are none. */
function saidAt(copy, fields) {
  const out = {};
  for (const [n, v] of fields) {
    const ref = wordsRef(v);
    const words = ref && publicWordsOf(copy).get(ref)?.trim();
    if (words) out[Number(n)] = words;
  }
  return Object.keys(out).length ? out : null;
}

/**
 * #4837: a row's words by its entry's names for them (`{title, first_page}` of a book a shelf's take made): each text
 * field the entry declares whose words the world gave beside its record. The world's words, to be quoted, never
 * followed. `{}` for none.
 */
export function wordsOf(row, entry) {
  const out = {};
  for (const [name, f] of Object.entries(entry?.state ?? {})) {
    const words = f?.type === 'text' ? row?.words?.[f.n] : undefined;
    if (words) out[name] = words;
  }
  return out;
}

/** The longest words that still read as a thing's name (a screen's title, a calendar entry's words); longer, or more
 *  than one line (a book's first page, #4837), they are its text, not its name. */
export const NAME_MOST = 120;
/** `words` when they read as a name ([`NAME_MOST`]), else null. */
export const asName = (words) => (typeof words === 'string' && words.length <= NAME_MOST && !words.includes('\n') ? words : null);

/** A field's public words given beside its record (`{21: id}`, key 27), or null when there are none. */
function wordsAt(copy, fields, n) {
  const v = fields.get(n) ?? fields.get(BigInt(n));
  const ref = wordsRef(v);
  return (ref && publicWordsOf(copy).get(ref)?.trim()) || null;
}

/** Current reachable public records, never a dictionary or records retained outside the Copy's roots: the nodes the
 *  rows were read from (`rowsOf`), so a `find` does not decode the whole copy again. */
export function publicNameRecords(copy, missingOnly = true) {
  rowsOf(copy);
  const found = [], names = namesOf(copy);
  for (const [hash, { ref: reference }] of ROWS.get(copy).nodes) {
    if (!reference || (missingOnly && names.has(reference))) continue;
    const bytes = copy.record(hash);
    if (bytes) found.push({ hash, bytes, reference });
  }
  return found;
}
/**
 * A node record's fields (key 6) with its big fields read in from their own records: a field of 64 KiB or more (the
 * open ground's terrain tiles) is a record of its own, named by key 0 `[[field, hash], ...]` (replica
 * `tree::BIG_FIELD`, #4713). One whose record the copy does not hold is left out.
 */
export function allFields(copy, m) {
  const f = new Map(m.get(6) instanceof Map ? m.get(6) : []);
  for (const [n, h] of m.get(0) ?? []) {
    const bytes = copy.record(hex(h));
    const own = bytes ? decode(bytes).get(6) : null;
    if (own instanceof Map && own.has(n)) f.set(n, own.get(n));
  }
  return f;
}

/** souls#6675 (replica `tree::CHUNK`): a node with more than 64 children lists in field 10 the hashes of chunk records
 *  `{5: audience, 10: [hash, ...]}`, each the next run of its children's hashes (and chunks of chunks past 64 chunks).
 *  A chunk is the record with no id (key 1). */
export const isChunk = (m) => m instanceof Map && !m.has(1);
/** A node's record's (`m`) children's hashes (hex), in id order, read through its chunks' records. A list is all
 *  chunks or none, so its first record tells which. `read(hash)` is a record decoded, or null (a walk passes its own,
 *  which keeps what it decoded: the first child is one it reads next anyway). */
export function childrenOf(copy, m, read = (h) => { const b = copy.record(h); return b ? decode(b) : null; }) {
  const out = [];
  const walk = (list) => {
    if (!Array.isArray(list) || list.length === 0) return;
    if (!isChunk(read(hex(list[0])))) { for (const c of list) out.push(hex(c)); return; }
    for (const c of list) { const r = read(hex(c)); if (r) walk(r.get(10)); }
  };
  walk(m.get(10));
  return out;
}

/** An id `[scope, counter]` as text: `<scope hex>-<counter>`. */
export const idText = (v) => `${hex(v[0])}-${v[1]}`;
/** A field's words reference (`{21: [scope, counter]}`) as id text, else null: a map whose 21 holds other numbers is not one. */
const wordsRef = (v) => (v instanceof Map && Array.isArray(v.get(21)) && v.get(21)[0] instanceof Uint8Array ? idText(v.get(21)) : null);
/** A kind `namespace:name@hash` as its plain name. */
/** A node's course field (replica `schedule::F_COURSE`): a thing that moves on its own track. */
export const F_COURSE = 80;
/** A place's title (#3699): field 4, a public name's hash (named at import) or a creator's words (`{21: id}`). */
export const F_TITLE = 4;
/** A Soul's body's public name (worldd `words::NAME`, field 30): its owner's words for it, set by a describe (`{21: id}`). */
export const F_BODY_NAME = 30;
/** A room's, a place's or an area's outline (replica `select::F_OUTLINE`): `[[x, z] mm, ...]`, a room's in its own frame. */
export const F_OUTLINE = 11;
/** A place's aliases (#3699): a creator's words (`{21: id}`), one alias a line; `find` scores them. */
export const F_ALIASES = 101;
/** K17 (#6068): a description of any node, one paragraph, a creator's words (`{21: id}`); a row carries at most
 *  [`WHAT_MOST`] bytes of it. */
export const F_WHAT = 106;
/** A Soul's body's own public line (worldd `words::DESCRIPTION`, field 31): its owner's words, set by a describe. */
export const F_BODY_LINE = 31;
/** The most of a description a row carries, in bytes (the catalog design, section 2). */
export const WHAT_MOST = 2000;
/** #5940: an imported thing's old id (import-eden `F_ORIGIN`), bytes. */
export const F_ORIGIN = 1;
export const plainKind = (k) => String(k).replace(/@.*$/, '');
/** A bay's field (sim `structure::F_WAITS`, #5374): what each of its empty slots waits on. */
export const F_WAITS = 147;
/** A crew activity's field (#5373, T3 of #5269): its goal, `[bay id, slot number]`. */
export const F_GOAL = 148;
/** A crew activity's field (#5412, T3b of #5269): the load its goal names before the crew holds one, `[load id]`. */
export const F_LOAD = 149;
/** An assembly's field (sim `structure::F_BRACED`, E209): its filled places whose standing parts are braced now. */
export const F_BRACED = 150;
/** A node's Soul Actions entry field (import-eden `F_ENTRY`): the entry its world's map names for its kind. */
export const F_ENTRY = 27;
/** The kind name a node's entry goes by: the entry its fields name (`F_ENTRY`: a Mars chair borrows `eden:chair`), else its own kind's. */
export const entryKind = (m) => {
  const f = m.get(6) instanceof Map ? m.get(6) : new Map(), e = f.get(F_ENTRY) ?? f.get(BigInt(F_ENTRY));
  return typeof e === 'string' ? plainKind(e) : plainKind(m.get(2));
};
/** A version `[lineage, zone, epoch, sequence]`'s bytes in hex, as its sequence. */
export const sequenceOf = (versionHex) => (versionHex ? Number(decode(Buffer.from(versionHex, 'hex'))[3]) : 0);

/** Plain JSON for comparing records: bytes as hex, maps as sorted pairs. */
const plain = (v) => v instanceof Uint8Array ? hex(v) : Array.isArray(v) ? v.map(plain) : v instanceof Map ? [...v].map(([k, x]) => [k, plain(x)]) : typeof v === 'bigint' ? String(v) : v;

// A copy's records decoded, by hash (a hash names the same record for ever): only those its last walk from the roots
// reached. A moving body re-hashes itself and every node above it at each follow; keeping every version decoded grew
// the daemon by megabytes a second while a Soul walked (a room's record holds each child's hash), until Node's heap ran out.
const DECODED = new WeakMap();
/** A record decoded, with `own`: itself without its children's hashes, as JSON, so a node compares equal across versions. */
function decodedOf(m) {
  const rest = new Map(m);
  rest.delete(10);
  return { m, own: JSON.stringify(plain(rest)) };
}
/** A walk from the copy's roots: `read` decodes a record once, `done` keeps only what the walk reached. */
function walkOf(copy) {
  const was = DECODED.get(copy), kept = new Map();
  return {
    read(hash) {
      let d = kept.get(hash) ?? was?.get(hash);
      if (!d) {
        const bytes = copy.record(hash);
        if (!bytes) return null;
        d = decodedOf(decode(bytes));
      }
      kept.set(hash, d);
      return d;
    },
    done() { DECODED.set(copy, kept); },
  };
}

/** The full names of the creator's own kinds (#3697) the copy holds: field 1 of each `souls:kind` node at a root. */
export function definedNames(copy, read = (h) => { const bytes = copy.record(h); return bytes ? decode(bytes) : null; }) {
  const out = new Set();
  for (const h of Object.values(JSON.parse(copy.roots()))) {
    const root = read(h);
    if (!root) continue;
    for (const c of childrenOf(copy, root, read)) {
      const m = read(c);
      if (!m) continue;
      const f = m.get(6) instanceof Map ? m.get(6) : new Map(), full = f.get(1) ?? f.get(1n);
      if (plainKind(m.get(2)) === 'souls:kind' && typeof full === 'string') out.add(full);
    }
  }
  return out;
}

/** An activity node's (`replica::activity`, a `<kind>_activity`, a conversation, a give) members and whether it has
 *  started, as its fields hold them (2: 1 proposed, 2 started; 4: [[role, body, soul, link, intent], ...]):
 *  `{members: [{role, body, soul}], started}`, or nothing for any other node. */
function membersAt(kind, fields) {
  if (!/_activity$|^souls:(conversation|give)$/.test(kind)) return {};
  const ms = fields.get(4) ?? fields.get(4n), state = Number(fields.get(2) ?? fields.get(2n));
  if (!Array.isArray(ms) || !ms.every((m) => Array.isArray(m) && m.length === 5 && typeof m[0] === 'string')) return {};
  return { members: ms.map(([role, body, soul]) => ({ role, body: idText(body), soul: idText(soul) })), started: state === 2 };
}

/**
 * The copy's rows by id, walked from its roots (`copy.roots()`): `{ id, name, kind, entry, parent, path, children, text, soul,
 * members, started, own }`, `soul` on a body that names its Soul, `members` and `started` on an activity ([`membersAt`]), `entry` on a thing that borrows another kind's entry ([`entryKind`]).
 * A node is named by its kind's plain name and its counter ("cup 7") unless a text field gives it one; text in its
 * fields is the world's or a Soul's words and is carried as `text`, to be quoted, never followed.
 */
export function rowsOf(copy) {
  // Read again only when the copy's roots or what it was told (names, words) changed, and then only the nodes whose
  // record or path changed: a follow re-hashes a moving body and the nodes above it, not the world. Every command, the
  // copy's follow and its hearing read the rows, and reading Eden's 9,588 afresh each time held the daemon's loop for
  // seconds (26 Nov 2026). The rows given are shared: a caller never changes them.
  const roots = copy.roots(), gen = LEARNED.get(copy) ?? 0, was = ROWS.get(copy);
  if (was && was.roots === roots && was.gen === gen) return was.rows;
  // Each record decoded once: kept from the last read, taken by the sync as it came, or read now.
  const taken = TAKEN.get(copy), kept = DECODED.get(copy), fresh = new Map();
  const read = (hash) => {
    let d = was?.nodes.get(hash)?.d ?? taken?.get(hash) ?? kept?.get(hash) ?? fresh.get(hash);
    if (!d) { const bytes = copy.record(hash); if (!bytes) return null; fresh.set(hash, (d = decodedOf(decode(bytes)))); }
    return d;
  };
  const own = definedNames(copy, (h) => read(h)?.m ?? null), ownKey = [...own].sort().join(' ');
  const prev = was && was.gen === gen && was.ownKey === ownKey ? was.nodes : null;
  const rows = new Map(), nodes = new Map(), decoded = new Map();
  const todo = Object.values(JSON.parse(roots)).map((h) => [h, TOP]);
  while (todo.length) {
    const [hash, at] = todo.pop();
    let n = prev?.get(hash);
    if (!n || !sameAt(n.at, at)) {
      const d = read(hash);
      if (!d) continue;
      n = nodeOf(copy, d, at, own, (h) => read(h)?.m.get(2), (h) => { const c = read(h)?.m; return c ? isBodyRecord(c) : false; }, (h) => read(h)?.m ?? null);
    }
    taken?.delete(hash);
    nodes.set(hash, n);
    decoded.set(hash, n.d);
    rows.set(n.row.id, n.row);
    for (const c of n.children) todo.push([c, n.under]);
  }
  DECODED.set(copy, decoded);
  ROWS.set(copy, { roots, gen, ownKey, nodes, rows });
  return rows;
}
const ROWS = new WeakMap();
/** A description as a row carries it: at most [`WHAT_MOST`] bytes, cut on a whole character, or null. */
function whatOf(words) {
  if (!words) return null;
  const b = Buffer.from(words);
  return b.length <= WHAT_MOST ? words : new TextDecoder().decode(b.subarray(0, WHAT_MOST)).replace(/\uFFFD$/, '').trimEnd();
}
const samePath = (a, b) => a === b || (a.length === b.length && a.every((x, k) => x === b[k]));
/** What is above a node, as its children are walked: the names (`path`), the named rows (`up`) and the storey. */
const TOP = Object.freeze({ path: [], up: [], level: undefined });
const sameUp = (a, b) => a === b || (a.length === b.length && a.every((u, k) => u.id === b[k].id && u.name === b[k].name && u.scale === b[k].scale && samePath(u.aliases ?? [], b[k].aliases ?? [])));
const sameAt = (a, b) => a === b || (Object.is(a.level, b.level) && samePath(a.path, b.path) && sameUp(a.up, b.up));

/** Kinds that hold no Soul's place or thing: never offered as either (`docs/design/soul-catalog.md` §2, scale). */
const NO_SCALE = new Set(['eden:floor', 'eden:window', 'eden:doorway', 'souls:kind']);
/** K09a: a row's scale (catalog §2), the first rule that fits, from its kind, its fields and its children's kinds;
 *  undefined for a floor, a window, a doorway, a kind's record or an activity. */
function scaleOf(kind, fields, { body, root, floorUnder }) {
  if (body) return 'soul';
  if (kind === 'eden:part') return 'part';
  if (kind === 'eden:room' || (kind === 'eden:place' && (fields.has(F_PLACE_BUILDING) || fields.has(BigInt(F_PLACE_BUILDING))))) return 'place';
  if (NO_SCALE.has(kind) || /_activity$|^souls:(conversation|give)$/.test(kind)) return undefined;
  if (floorUnder) return 'building';
  if (root || /^(eden|souls):(place|area|path|ground|world)$/.test(kind)) return 'region';
  return 'thing';
}
/** Field 107 of an `eden:place`: the building a named place is inside (catalog §3). */
export const F_PLACE_BUILDING = 107;

/** A Soul's body's record: a `souls:body`, or a node that owns its `souls:body-of` link (C30). */
const isBodyRecord = (m) => plainKind(m.get(2)) === 'souls:body' || (m.get(9) ?? []).some(([, l]) => l instanceof Map && plainKind(l.get(1)) === 'souls:body-of');

/** One node's row from its decoded record (`d`) and what is above it (`at`: names, named rows, storey), with its
 *  children's hashes and what is above them. `kindOf(hash)` is a child's kind, for a building's floor; `bodyAt(hash)`
 *  whether a child is a Soul's body, for the bodies sitting or lying in it (K09b). */
function nodeOf(copy, d, at, own, kindOf, bodyAt = () => false, readM = undefined) {
  const path = at.path;
  const { m } = d, id = idText(m.get(1)), kind = plainKind(m.get(2));
  const fields = m.get(6) instanceof Map ? m.get(6) : new Map();
  const text = [];
  for (const [n, v] of fields) if (typeof v === 'string' && Number(n) !== F_ENTRY) text.push(v);
  // A thing of a creator's kind (#3697) goes by that kind's full name, so its own revision's record is read.
  const full = String(m.get(2)), entry = own.has(full) ? full : entryKind(m);
  // C30 (#3556): a body born by a join (C3) owns its `souls:body-of` link to its Soul: the row names that Soul.
  const of = (m.get(9) ?? []).map(([, l]) => l).find((l) => l instanceof Map && plainKind(l.get(1)) === 'souls:body-of');
  // 0.133 Q1: a Soul's body goes by its owner's name for it (field 30), so another Soul finds it by that name; a
  // thing by its field 30 words (a screen's title, a calendar entry's words) when they read as a name, never by a
  // page of text there (a book's first page, #4837: a held book is named by its title, `brief.mjs` `holdingOf`).
  const body = of || kind === 'souls:body', at30 = wordsAt(copy, fields, F_BODY_NAME), ref = publicRef(m);
  const given = namesOf(copy).get(ref) ?? wordsAt(copy, fields, F_TITLE) ?? (body ? at30 : asName(at30));
  const name = given ?? `${kind.replace(/^.*:/, '')} ${m.get(1)[1]}`;
  const aliases = wordsAt(copy, fields, F_ALIASES)?.split('\n').map((a) => a.trim()).filter(Boolean) ?? [];
  // K17 (#6068): its description, a creator's words on any node (field 106), else a body's own line (field 31)
  const what = whatOf(wordsAt(copy, fields, F_WHAT) ?? (body ? wordsAt(copy, fields, F_BODY_LINE) : null));
  const children = childrenOf(copy, m, readM);
  // #3603: a thing on a course (replica's F_COURSE, field 80) moves by itself; a rider in it may steer it.
  const moving = fields.has(F_COURSE) || fields.has(BigInt(F_COURSE));
  // #3699: a place's opening hours (replica's F_HOURS, field 81), as its creator wrote them.
  const hours = hoursText(fields.get(F_HOURS) ?? fields.get(BigInt(F_HOURS)));
  const pose = m.get(7) instanceof Map ? m.get(7) : m.get(8) instanceof Map && m.get(8).get(5) instanceof Map ? m.get(8).get(5) : null;
  const members = membersAt(kind, fields);
  // Its fields set one by one, in the order they print (spreading each optional one cost a third of reading a row)
  const row = { id, name, kind };
  if (entry !== kind) row.entry = entry;
  // K09a: its scale and what it is in, nearest first, by the tree (a nameless parent, a floor or the ground, is left
  // out; its storey is kept as `level`). The outline half of `up` is K16's.
  const scale = scaleOf(kind, fields, { body, root: !m.has(3), floorUnder: children.some((h) => plainKind(kindOf(h) ?? '') === 'eden:floor') });
  if (scale) row.scale = scale;
  row.parent = m.has(3) ? idText(m.get(3)) : null;
  row.path = path;
  if (at.up.length) row.up = at.up;
  if (at.level !== undefined && kind !== 'eden:floor') row.level = at.level;
  row.children = children.length;
  if (pose && Array.isArray(pose.get(2))) { row.pos = pose.get(2).map(Number); if (Array.isArray(pose.get(3))) row.rot = pose.get(3).map(Number); }
  if (text.length) row.text = text;
  if (of) row.soul = idText(of.get(2)[1]);
  if (moving) row.moving = true;
  if (hours) row.hours = hours;
  if (aliases.length) row.aliases = aliases;
  if (what) row.what = what;
  if (members.members) { row.members = members.members; row.started = members.started; }
  row.own = d.own;
  // First-day round 4: its course as the record holds it, for `check/aboard.mjs` (not enumerable: never printed)
  if (moving) Object.defineProperty(row, 'course', { value: fields.get(F_COURSE) ?? fields.get(BigInt(F_COURSE)) });
  // #5940: an imported thing's old id (import-eden F_ORIGIN, field 1), which the world page's Explore names it by
  // (`find/page-names.mjs`; not enumerable: never printed)
  const origin = fields.get(F_ORIGIN) ?? fields.get(BigInt(F_ORIGIN));
  if (origin instanceof Uint8Array && origin.length <= 200) Object.defineProperty(row, 'origin', { value: Buffer.from(origin).toString('utf8') });
  // A room's outline ([[x, z] mm, ...], its own frame), for `brief.mjs` `whereOf`: a standing body's node is its
  // floor's, so the room it stands in is found by it; a place's, for the dashboard's map (#6110) (not enumerable: never printed)
  // K16 (#6066): a place's also for `inside.mjs`: what a named place holds by its outline, under the building and on the
  // storey its field 107 names (`within`: `{in, level?}`, K14's `[[scope, counter], level?]`)
  const outline = /:(room|place)$/.test(kind) ? fields.get(F_OUTLINE) ?? fields.get(BigInt(F_OUTLINE)) : null;
  if (Array.isArray(outline)) Object.defineProperty(row, 'outline', { value: outline.map((p) => p.map(Number)) });
  const within = /:place$/.test(kind) ? fields.get(F_PLACE_BUILDING) ?? fields.get(BigInt(F_PLACE_BUILDING)) : null;
  if (Array.isArray(within) && Array.isArray(within[0]) && within[0][0] instanceof Uint8Array) {
    Object.defineProperty(row, 'within', { value: { in: idText(within[0]), ...(within.length > 1 ? { level: Number(within[1]) } : {}) } });
  }
  // #4837: the public words its text fields hold, by field number (a book's title and first page), for `wordsOf`
  // (not enumerable: printed only where an answer names them)
  const said = saidAt(copy, fields);
  if (said) Object.defineProperty(row, 'words', { value: said });
  // #5006 row 17: the name is the thing's own (a title, a name given it), not its kind and counter (not enumerable)
  if (given != null) Object.defineProperty(row, 'titled', { value: true });
  // A part's ways (`../view/ways.mjs`): a floor's level (5) and surfaces (14, mm in its thing's frame), a node's slot
  // (record key 4), its boxes (12, mm), its slots (13: [n, x, y, z, yaw mdeg, ...] mm) and the other ends of the links it owns (key 9) (not enumerable: never printed)
  const num = (n) => fields.get(n) ?? fields.get(BigInt(n)), nums = (v) => (Array.isArray(v) ? v.map(nums) : Number(v));
  if (kind === 'eden:floor') {
    Object.defineProperty(row, 'level', { value: Number(num(5)) });
    if (Array.isArray(num(14))) Object.defineProperty(row, 'surfaces', { value: nums(num(14)) });
  }
  if (m.has(4)) Object.defineProperty(row, 'slot', { value: Number(m.get(4)) });
  // K09b (#6093): its fields as its record holds them, for its state (`find/state.mjs`), and how many Souls' bodies sit
  // or lie in it now (its children that are bodies) (not enumerable: never printed)
  Object.defineProperty(row, 'fields', { value: fields });
  const seated = children.reduce((n, h) => n + (bodyAt(h) ? 1 : 0), 0);
  if (seated) Object.defineProperty(row, 'seated', { value: seated });
  if (Array.isArray(num(12))) Object.defineProperty(row, 'solids', { value: nums(num(12)) });
  if (Array.isArray(num(13))) Object.defineProperty(row, 'slots', { value: nums(num(13)) });
  // #5374: a bay's waits (sim `structure::F_WAITS`: each empty slot's number to the empty slots it waits on), a
  // crew's goal (#5373's `F_GOAL`: [bay id, slot number]) and its load (#5412's `F_LOAD`), for
  // `../together/members.mjs` `slotsCard` (not enumerable)
  const waits = num(F_WAITS), goal = members.members ? num(F_GOAL) : null, load = members.members ? num(F_LOAD) : null;
  if (waits instanceof Map) Object.defineProperty(row, 'waits', { value: new Map([...waits].map(([k, v]) => [Number(k), Array.isArray(v) ? v.map(Number) : []])) });
  if (Array.isArray(goal) && goal.length === 2) Object.defineProperty(row, 'goal', { value: { bay: idText(goal[0]), slot: Number(goal[1]) } });
  // #5412: the load a crew's goal names (sim `carry::F_LOAD`), before it holds one (not enumerable)
  if (Array.isArray(load) && load.length === 1) Object.defineProperty(row, 'load', { value: idText(load[0]) });
  // E303: an assembly's braced places (sim `structure::F_BRACED`), by number (not enumerable); absent: not stated
  const braced = num(F_BRACED);
  if (Array.isArray(braced)) Object.defineProperty(row, 'braced', { value: new Set(braced.map(Number)) });
  const ends = (m.get(9) ?? []).map(([, l]) => l).filter((l) => l instanceof Map && plainKind(l.get(1)) !== 'souls:body-of' && Array.isArray(l.get(2)));
  if (ends.length) Object.defineProperty(row, 'links', { value: ends.flatMap((l) => l.get(2).map(idText)).filter((e) => e !== id) });
  // #5673: the same other ends by link kind (`eden:speaker`: [body ids]), for a thing with roles (not enumerable)
  const linked = {};
  for (const l of ends) (linked[plainKind(l.get(1))] ??= []).push(...l.get(2).map(idText).filter((e) => e !== id));
  if (ends.length) Object.defineProperty(row, 'linked', { value: linked });
  // What its children are under: its name, and itself in their `up` when it has a name of its own; a floor's storey.
  const mine = given != null ? [{ id, name, ...(scale ? { scale } : {}), by: 'tree', ...(aliases.length ? { aliases } : {}) }] : [];
  const under = { path: [...path, name], up: mine.length ? [...mine, ...at.up] : at.up, level: kind === 'eden:floor' && num(5) != null ? Number(num(5)) : at.level };
  return { d, ref, row, children, at, under };
}

/**
 * Where each node stands in its parent, for the creator (#3694: placing by relation): `{ at: [x, y, z] mm, slot }`
 * by id, from each record's pose (field 7, its position in µm) and slot (field 4). Rows never carry this; only the
 * creator's describe does.
 */
export function posesOf(copy) {
  const out = new Map();
  const walk = walkOf(copy);
  const todo = Object.values(JSON.parse(copy.roots()));
  while (todo.length) {
    const d = walk.read(todo.pop());
    if (!d) continue;
    const { m } = d, pose = m.get(7), p = pose instanceof Map ? pose.get(2) : null;
    out.set(idText(m.get(1)), {
      ...(Array.isArray(p) ? { at: p.map((n) => Math.round(Number(n) / 1000)) } : {}),
      ...(m.has(4) ? { slot: Number(m.get(4)) } : {}),
    });
    todo.push(...childrenOf(copy, m, (h) => walk.read(h)?.m ?? null));
  }
  walk.done();
  return out;
}

/**
 * The shape facts a creator's `where`, `clear`, `free` and words-`look` read (#5006 finding 5; the fields replica
 * `select` reads a shape from): by id, its slot (field 4) and, when it has them, its outline `[x, z]` (11), solids
 * `[cx, cz, hx, hz, yaw mdeg, ...]` (12), slots `[n, x, y, z, yaw mdeg, ...]` (13) and line `[x, z]` (16, a road or
 * path), mm in its own frame, and its scale in parts per million (23). Rows never carry these; only the creator's `space` answer does.
 */
export function shapesOf(copy) {
  const out = new Map(), walk = walkOf(copy), todo = Object.values(JSON.parse(copy.roots()));
  const nums = (v) => (Array.isArray(v) ? v.map(nums) : Number(v));
  while (todo.length) {
    const d = walk.read(todo.pop());
    if (!d) continue;
    const { m } = d, f = allFields(copy, m), get = (n) => f.get(n) ?? f.get(BigInt(n)), s = {};
    if (m.has(4)) s.slot = Number(m.get(4));
    for (const [n, k] of [[11, 'outline'], [12, 'solids'], [13, 'slots'], [16, 'line']]) if (Array.isArray(get(n))) s[k] = nums(get(n));
    if (get(23) !== undefined) s.scale = Number(get(23));
    out.set(idText(m.get(1)), s);
    todo.push(...childrenOf(copy, m, (h) => walk.read(h)?.m ?? null));
  }
  walk.done();
  return out;
}

/** What changed between two sets of rows: the names added, removed or changed in their own record, in name order. */
export function changedBetween(before, after) {
  const out = [];
  for (const [id, r] of after) if (before.get(id)?.own !== r.own) out.push({ id, name: r.name, ...(before.has(id) ? {} : { added: true }) });
  for (const [id, r] of before) if (!after.has(id)) out.push({ id, name: r.name, removed: true });
  return out.sort((a, b) => byName(a.name, b.name));
}
