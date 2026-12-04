// What a stopped world's own log says it refused, and whose clients came and went (#5442): a few fixed fields, and
// nothing else. The log is the engine's (sim's `log`, `recorder`; worldd's `answers.rs`), never a seat's. It holds:
//   - each order it gave an id to, as an input record: its id, its body and its verb (`Input::Intent`). One refused
//     before that has no id and no verb here: its act is "not in the log".
//   - each answer, on its tick's part (`ANSWERED`): the Soul it answered (the answer's own actor), and for a refusal
//     its code and its words. The row's key (who the agent is) and its intent are never taken.
//   - whose clients are connected (`Input::Presence`).
// Not in it: the client's `next` or `try`, or what any Soul was shown. A client's own refusals never reach the world.
//
// Kept of a refusal: the tick and seconds, the Soul's short id, the act and the code (each only when it is a name in
// the engine's or the client's source, else "other"), and of its words only the engine's fixed words with their
// numbers (WORDS). A name, an id, a kind, a message or any other text in the words is never kept. The engine cuts its
// words at 240 bytes, so a refusal may end before some of them.
//
// The bytes are checked as the engine checks them (CRC-32C, each record chained to the one before). A log that doesn't
// read from its start, as one the world has cut to give its space back, is "not read": never read in part as if whole.
import { decode } from '../../../apps/web/src/v2-engine/source/profile.ts';

/** The engine's ticks a second (worldd's clock). */
export const TICKS = 20;
const HEADER = 32, HEAD = 12, MOST = 64 << 20, MAGIC = 'souls-lg';
const ANSWERED = 3, TICK = 5, REFUSED = 2, INTENT = 4, PRESENCE = 6;

const TABLE = Uint32Array.from({ length: 256 }, (_, i) => { let c = i; for (let k = 0; k < 8; k++) c = c & 1 ? (c >>> 1) ^ 0x82f63b78 : c >>> 1; return c >>> 0; });
/** CRC-32C of each piece in turn, as sim's `crc32c` continued. */
export function crc32c(...pieces) {
  let c = 0xffffffff;
  for (const bytes of pieces) for (let i = 0; i < bytes.length; i++) c = TABLE[(c ^ bytes[i]) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}
const u32 = (n) => { const b = new Uint8Array(4); new DataView(b.buffer).setUint32(0, n, true); return b; };

/** A log's records' bytes, in order, each checked; `end(left)` is told how many bytes at its end don't check (a torn
 *  last record). Throws a fixed reason for a log that doesn't read from its start. */
export function* records(bytes, end = () => {}) {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  if (bytes.length < HEADER || Buffer.from(bytes.subarray(0, 8)).toString('latin1') !== MAGIC || view.getUint32(8, true) !== 1) throw new Error('its header is not a log\'s');
  const salt = crc32c(bytes.subarray(0, 28));
  if (view.getUint32(28, true) !== salt) throw new Error('its header doesn\'t check');
  let at = HEADER, prev = salt;
  while (at < bytes.length) {
    const len = at + HEAD <= bytes.length ? view.getUint32(at, true) : 0, to = at + HEAD + len;
    const ok = len > 0 && len <= MOST && to <= bytes.length && view.getUint32(at + 4, true) === prev
      && crc32c(u32(salt), u32(len), u32(prev), bytes.subarray(at + HEAD, to)) === view.getUint32(at + 8, true);
    if (!ok) break;
    prev = view.getUint32(at + 8, true);
    yield bytes.subarray(at + HEAD, to);
    at = to;
  }
  if (at === HEADER && bytes.length > HEADER) throw new Error('it doesn\'t read from its start (the world may have cut it)');
  end(bytes.length - at);
}

/** The engine's fixed refusal words: each matches only those words and their numbers, and what it matches is kept. */
export const WORDS = [
  /would stand held by \d+ of the \d+ it needs/, /would stand held by nobody/, /it is joined at \d+ on left and \d+ on right/,
  /would stand \d+ mm from its grip, -?\d+ mm below it; at most \d+ mm and \d+ mm/, /foot is \d+ mm from slot \d+ of/,
  /admitted with the crew's node at x=-?\d+ z=-?\d+ mm/, /it would be fed with the crew's node at x=-?\d+ z=-?\d+ mm/,
  /is \d+ mm off its place/, /would walk into/, /; still held; next: carry to/, /next: stand at \(-?\d+, -?\d+\) mm/,
  /take it down together first \(part:unseat\), or leave once another Soul holds it/, /lay it down first \(part:unseat\), then leave/,
  /next: lay it with its foot at the slot/, /at most \d+ mm/,
  /\d+ mm from where it would go/, /no place beside it is clear to feed it from/, /not fed from here:/, /part\.feed-unborne/, /part\.feed-unheld/, /part\.feed-turned/, /part\.way-blocked/,
];
/** Verbs a world names by its own namespace: kept only as these. */
const FORMS = /^(?:eden|mars):(?:walk|sit|rise|climb|look_at|point|wave)$/;

const whole = (v) => (typeof v === 'bigint' ? Number(v) : v);
const idOf = (v) => (Array.isArray(v) && v.length === 2 && v[0] instanceof Uint8Array && v[0].length === 16 && /^\d+$/.test(String(v[1])) ? `${Buffer.from(v[0]).toString('hex')}-${v[1]}` : null);
/** A Soul's id, shortened. Every Soul has a scope of its own and its first number, so the engine's own short form (two
 *  digits) could be the same for two of eight Souls; eight digits are kept. */
export const short = (id) => (id ? `${id.slice(0, 8)}:${id.split('-')[1]}` : null);

/** #5658: the world's records of a move let through a part or a Soul, counted by these fixed names and nothing else:
 *  a crew's walk let through and its end, and a job's move (a put, a raise, a take) let through, by which. */
export const PASSES = ['souls:pass', 'souls:passed', 'souls:through', 'souls:landed-on'];
const HOWS = ['put', 'raise', 'take'];
/** How a landed load came down (worldd's `Rested`): its record's field 5, kept only as one of these. */
const DOWNS = ['carry:set-down', 'souls:carry-blocked', 'souls:carriers-apart', 'souls:partner-left', 'souls:world-restarted', 'activity:leave', 'part:unseat', 'part:lower', 'souls:set-down'];
/** Counts each of PASSES among a part's entries (`value`: whatever the part's entries decode to), into `into`; a
 *  `souls:through` is also counted by how (its event's field 2, when it is one of HOWS). A `souls:landed-on` is also
 *  listed in `into.landings` by its four fixed fields: the crew, the load and the body (ids, shortened) and how far
 *  the body's middle was from the load's outline, mm. No other text is read. */
export function countPasses(value, into, depth = 0) {
  if (depth > 12 || value === null || typeof value !== 'object' || value instanceof Uint8Array) return into;
  const each = value instanceof Map ? [...value.values()] : Array.isArray(value) ? value : [];
  for (const v of each) {
    if (typeof v === 'string' && PASSES.includes(v)) {
      into[v] = (into[v] ?? 0) + 1;
      if (v === 'souls:through') {
        const fields = each.find((x) => x instanceof Map && x.get(2) instanceof Uint8Array), how = fields ? Buffer.from(fields.get(2)).toString('latin1') : null;
        const k = `souls:through ${HOWS.includes(how) ? how : 'other'}`;
        into[k] = (into[k] ?? 0) + 1;
      }
      if (v === 'souls:landed-on') {
        const f = each.find((x) => x instanceof Map && idOf(x.get(1)) && idOf(x.get(3)));
        if (f) (into.landings ??= []).push({ crew: short(idOf(f.get(1))), load: short(idOf(f.get(2))), body: short(idOf(f.get(3))), mm: Math.round(Number(whole(f.get(4)) ?? NaN) / 1000) });
      }
    } else countPasses(v, into, depth + 1);
  }
  return into;
}

/** #5658: the world's records listed one by one (EVENTS), by these fixed names and nothing else. */
export const EVENTS = ['souls:landed-on', 'souls:carry-track', 'souls:carry-set-down', 'souls:activity-joined', 'souls:activity-left', 'souls:activity-started', 'souls:activity-ended', 'souls:pass', 'souls:passed', 'souls:pass-not', 'souls:through', 'souls:hold-kept', 'souls:hold-ended'];
/** Why a held-up crew was not let through (worldd's `pass_not_entry`, field 2): kept only as one of these. */
const PASS_NOTS = ['the-refused-walk-itself', 'leader-not-on-this-walk', 'not-stopped-by-the-kept-part', 'another-part-in-the-way', 'no-agent-sent-it', 'none', 'walk-has-no-goal', 'ground-not-read', 'crew-gone', 'crew-under-two', 'led-by-neither-end', 'load-not-placed', 'ends-at-goal-not-known', 'side-not-placed', 'an-end-place-is-at-the-part', 'part-gone', 'part-has-a-floor-or-way-of-its-own', 'kinds-not-read', 'ground-gone', 'part-not-placed', 'part-not-walked-over-for-its-height', 'load-would-meet-something-fixed'];
/** One field of a listed record: an id (shortened), a whole number, a name that is in the source (else "other"), or
 *  bytes that are one of HOWS (else "other"). No other text is ever kept. */
const fieldOf = (v, name) => {
  const i = idOf(v);
  if (i) return short(i);
  const n = whole(v);
  if (typeof n === 'number') return Number.isFinite(n) ? n : 'other';
  if (typeof v === 'string') return name(v);
  if (v instanceof Uint8Array) { const t = Buffer.from(v).toString('latin1'); return HOWS.includes(t) || DOWNS.includes(t) || PASS_NOTS.includes(t) ? t : 'other'; }
  return 'other';
};
/** The listed records among a part's entries (`value`), into `out`. An effect is a map with its node (6) and its
 *  events (8); of one whose event is named in EVENTS: the event's name, the effect's node, who acted (a Soul's short
 *  id, "world" or "creator"), the verb of the order that caused it (`verbOf`: a name in the source or "other"; "no
 *  order recorded" when the world caused it), and the event's fields by number (fieldOf). For a join, the body: the
 *  first end of the link whose other end is the effect's node. */
export function listEvents(value, out, { at, name, verbOf }, depth = 0) {
  if (depth > 12 || value === null || typeof value !== 'object' || value instanceof Uint8Array) return out;
  if (value instanceof Map && Array.isArray(value.get(8)) && idOf(value.get(6))) {
    const node = idOf(value.get(6)), actor = value.get(4), cause = value.get(3);
    for (const ev of value.get(8)) {
      const nm = ev instanceof Map ? ev.get(1) : null;
      if (typeof nm !== 'string' || !EVENTS.includes(nm)) continue;
      const who = whole(actor?.get?.(1)), why = whole(cause?.get?.(1));
      const rec = { ...at, name: nm, node: short(node), by: who === 1 ? short(idOf(actor.get(2))) : who === 3 ? 'world' : who === 2 ? 'creator' : 'other',
        order: why === 1 ? verbOf(idOf(cause.get(2))) : 'no order recorded', f: {} };
      if (ev.get(2) instanceof Map) for (const [k, v] of ev.get(2)) if (Number.isInteger(whole(k))) rec.f[whole(k)] = fieldOf(v, name);
      if (nm === 'souls:activity-joined') {
        const ends = (value.get(7) ?? []).flatMap((c) => (c instanceof Map ? [...c.values()] : [])).find((x) => Array.isArray(x) && x.length === 2 && idOf(x[0]) && idOf(x[1]) === node && !(x[0] instanceof Uint8Array));
        rec.body = ends ? short(idOf(ends[0])) : null;
      }
      out.push(rec);
    }
    return out;
  }
  for (const v of value instanceof Map ? value.values() : Array.isArray(value) ? value : []) listEvents(v, out, { at, name, verbOf }, depth + 1);
  return out;
}

/** The engine's own short id (replica `show`): two hex digits of its scope, a colon, its number. Never a name. */
const SHOWN = '[0-9a-f]{2}:\\d+';
const IN_THE_WAY = new RegExp(`(?:^|; )(${SHOWN}) would walk into (${SHOWN}), seated in (${SHOWN}); still held`);
const NEXT_TO = new RegExp(`; still held; next: carry to (${SHOWN}) (-?\\d+\\.\\d{3},-?\\d+\\.\\d{3})`);
/** #5658: what a held-up crew's refusal names, by the engine's fixed sentence and only where each id is in the engine's
 *  exact short form in its exact place: who would walk into which part, what that is seated in, and (when the words
 *  were not cut before it) the crew and the first point its next names. Null when the sentence is not there. */
export const inTheWay = (detail) => {
  const text = detail instanceof Uint8Array ? Buffer.from(detail).toString('utf8') : '';
  const m = IN_THE_WAY.exec(text), n = NEXT_TO.exec(text);
  return m ? { who: m[1], part: m[2], seated_in: m[3], crew: n?.[1] ?? null, aside: n?.[2] ?? null } : null;
};

/** One refusal's kept words. */
export const keptWords = (detail) => {
  const text = detail instanceof Uint8Array ? Buffer.from(detail).toString('utf8') : '';
  return WORDS.map((w) => w.exec(text)?.[0]).filter(Boolean).filter((w, k, all) => !all.some((o, j) => j !== k && o !== w && o.includes(w)));
};

/**
 * A log's refusals and presence. `codes`: the names in the source (raise-check.mjs `namesInSource`).
 * → {read: true, seconds, leftBytes, refusals: [{tick, s, soul, act, code, words}], byCode, answered: refusals with no
 *   Soul of their own, presence: [{tick, s, soul, here}], note}, or {read: false, why}
 */
export function readWorldLog(bytes, { codes }) {
  const note = 'the client\'s next and try are not in the world\'s log, nor what any Soul was shown, nor a refusal a client made itself';
  const name = (v) => (typeof v === 'string' && codes.has(v) ? v : 'other');
  const verbs = new Map(), refusals = [], presence = [], here = new Map(), passes = {}, events = [];
  const shown = (verb) => (verb === undefined ? 'not in the log' : FORMS.test(verb) || codes.has(verb) ? verb : 'other');
  let first = null, last = null, tick = null, leftBytes = 0, notSouls = 0;
  const at = (t) => ({ tick: t, s: Math.round(((t - (first ?? t)) / TICKS) * 100) / 100 });
  try {
    for (const bytesOf of records(bytes, (n) => { leftBytes = n; })) {
      const r = decode(bytesOf);
      if (!(r instanceof Map)) throw new Error('a record is not a map');
      if (r.get(0) === 'souls:input') {
        const t = whole(r.get(1));
        first ??= t; last = t;
        for (const i of r.get(2) ?? []) {
          const kind = whole(i.get(1));
          if (kind === INTENT) verbs.set(idOf(i.get(2)), i.get(4));
          if (kind !== PRESENCE) continue;
          const say = (soul, is) => { if (soul && here.get(soul) !== is) { here.set(soul, is); presence.push({ ...at(t), soul: short(soul), here: is }); } };
          const [come, go] = [i.get(2), i.get(3)].map((list) => (list ?? []).map(idOf));
          if (whole(i.get(4)) === 1) for (const [soul, is] of here) if (is && !come.includes(soul)) say(soul, false);
          for (const soul of go) say(soul, false);
          for (const soul of come) say(soul, true);
        }
        continue;
      }
      if (r.has(TICK)) { tick = whole(r.get(TICK)); first ??= tick; last = tick; }
      countPasses(r.get(2), passes);
      listEvents(r.get(2), events, { at: at(tick), name, verbOf: (id) => shown(id ? verbs.get(id) : undefined) });
      for (const row of r.get(ANSWERED) ?? []) {
        const frame = row.get(4);
        if (!(frame instanceof Uint8Array)) throw new Error('an answer is not bytes');
        const answer = decode(frame)?.get?.(2);
        if (!(answer instanceof Map)) throw new Error('an answer is not a map');
        if (whole(answer.get(3)) !== REFUSED) continue;
        const actor = answer.get(1), soul = whole(actor?.get?.(1)) === 1 ? idOf(actor.get(2)) : null;
        if (!soul) { notSouls++; continue; }
        const id = row.has(3) ? idOf(row.get(3)) : null, verb = id ? verbs.get(id) : undefined;
        refusals.push({ ...at(tick), soul: short(soul), act: shown(verb), code: name(answer.get(4)), words: keptWords(answer.get(8)), ...(answer.get(4) === 'souls:crew-held-up' ? { way: inTheWay(answer.get(8)) } : {}) });
      }
    }
  } catch (e) {
    const known = /^(its header|it doesn't read|a record|an answer)/.test(e.message);
    return { read: false, why: `not read: ${known ? e.message : 'a record could not be decoded'}`, note };
  }
  const byCode = {};
  for (const x of refusals) byCode[x.code] = (byCode[x.code] ?? 0) + 1;
  return { read: true, seconds: last === null ? 0 : at(last).s, leftBytes, refusals, byCode, passes, events, notSouls, presence, note };
}
