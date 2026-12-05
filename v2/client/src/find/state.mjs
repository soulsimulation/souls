// K09b (#6093): what a Soul can perceive of a row now, as facts, and the words `find` matches for them (the catalog
// design, `docs/design/soul-catalog.md` §2, "State"). Facts only, never a label the engine or the client invents:
//
// - each bool and enum field its kind's entry declares and shows everyone (`audience.rule: everyone`), as its record
//   holds it (`row.fields`, `brief/copy.mjs`), read as `check/state.mjs` reads them; a field its record has never
//   written is the entry's `default`, the value the world's rules give it;
// - `free`: the bodies its slots take and how many of those are free (`{free: 2, of: 3}`), from the bodies sitting or
//   lying in it now (`row.seated`, its children that are bodies);
// - `heldBy`: the body holding it (its parent is a Soul's body), by id and name;
// - `moving`: it is on a course.
//
// Its words are plain readings of those facts: a bool field's name when true ("lit", "open") and, for the three whose
// opposite is a plain word, that word when false ("closed", "off", "unlocked"); an enum's value ("silent", "waiting");
// `free` when a seat is free and `taken` when none is; `held`; `moving`. Nothing else.

/** A field the copy holds by number, or by number as a big integer. */
const fieldAt = (fields, n) => (fields instanceof Map ? fields.get(n) ?? fields.get(BigInt(n)) : undefined);

/** What a kind entry gives `stateOf`, kept once per kind: its bool and enum fields everyone sees, and how many bodies
 *  its slots take (each slot's `most`, else one). */
export function stateDefsOf(entry) {
  const fields = Object.entries(entry?.state ?? {})
    .filter(([, d]) => (d?.type === 'bool' || d?.type === 'enum') && Number.isInteger(d.n) && (d.audience?.rule ?? 'everyone') === 'everyone');
  const seats = Object.values(entry?.slots ?? {}).filter((s) => s?.admits === 'body').reduce((n, s) => n + (Number.isInteger(s.most) && s.most > 0 ? s.most : 1), 0);
  return { fields, seats };
}

/** A row's state as facts (`{showing: 'off', lit: true, free: {free, of}, heldBy: {id, name}, moving: true}`), from
 *  its entry's fields (`defs`, `stateDefsOf`) and, for `heldBy`, the copy's rows by id. `{}` for none. */
export function stateOf(row, defs, rows = null) {
  const s = {};
  for (const [name, d] of defs?.fields ?? []) {
    let v = fieldAt(row.fields, d.n);
    if (v === undefined || v === null) v = d.default;
    if (d.type === 'bool') { if (typeof v === 'boolean' || v === 0 || v === 1 || v === 0n || v === 1n) s[name] = v === true || v === 1 || v === 1n; }
    // An enum's value is held as a name (`souls:stand`); the entry lists its values by their local part (`stand`).
    else if (typeof v === 'string') s[name] = d.values?.includes(v.replace(/^[^:]*:/, '')) ? v.replace(/^[^:]*:/, '') : v;
  }
  if (defs?.seats) s.free = { free: Math.max(defs.seats - (row.seated ?? 0), 0), of: defs.seats };
  const holder = row.parent && rows instanceof Map ? rows.get(row.parent) : null;
  if (holder?.scale === 'soul') s.heldBy = { id: holder.id, name: holder.name };
  if (row.moving) s.moving = true;
  return s;
}

/** The bool fields whose false reads as a plain word of its own. */
const OPPOSITE = { open: 'closed', on: 'off', locked: 'unlocked' };

/** The words a state reads as, each with the fact it reads (`{word: 'free', said: 'free (2 of 3 places)'}`), in its order. */
export function stateWordsOf(s) {
  const out = [];
  for (const [name, v] of Object.entries(s)) {
    if (name === 'free') out.push(v.free > 0 ? { word: 'free', said: `free (${v.free} of ${v.of} places)` } : { word: 'taken', said: `taken (all ${v.of} places)` });
    else if (name === 'heldBy') out.push({ word: 'held', said: `held by ${v.name}` });
    else if (name === 'moving') out.push({ word: 'moving', said: 'moving' });
    else if (v === true) out.push({ word: name, said: name });
    else if (v === false) { if (OPPOSITE[name]) out.push({ word: OPPOSITE[name], said: `${OPPOSITE[name]} (${name}: no)` }); }
    else if (typeof v === 'string' && v) out.push({ word: v.toLowerCase(), said: `${v} (${name})` });
  }
  return out;
}
