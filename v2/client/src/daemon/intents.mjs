// What an act becomes (part of the resident daemon, daemon.mjs, moved here by #6098): an act's words as forms and
// targets, the ranked list sent as one intent, and `--key` (#3706): a command sent again with the same key is one write.

import { rowsOf } from '../brief/copy.mjs';
import { moveForm } from './moves.mjs';
import { otherSlot } from '../check/other-slot.mjs';
import { risesFromSeat } from '../check/stand.mjs';
import { BARE, bareAct } from '../check/bare.mjs';
import { sitByKind } from '../check/by-kind.mjs';
import { isGesture, repeatsOf } from '../check/offers.mjs';
import { pointOf } from '../carry/carry.mjs';
import { CODES as WRONG, isActWord, missingColon, needsAnId, notOffered } from '../check/wrong-form.mjs';

// The daemon's own names this file uses (daemon.mjs gives them once, before its first command): its constants and
// functions as they are, and through `daemon` the values it changes (signedIn).
let ageNow, answer, awayControl, copy, findRows, groundIn, heldKinds, joinsOf, ME, movesOf, NS, queued, receiptSent,
  requestAuthority, save, scope, seat, send, state, unhex, wire, daemon;
export function bind(d) {
  ({ ageNow, answer, awayControl, copy, findRows, groundIn, heldKinds, joinsOf, ME, movesOf, NS, queued, receiptSent,
    requestAuthority, save, scope, seat, send, state, unhex, wire, daemon } = d);
}

const WORDS_MOST = 1000; // characters a say or a whisper carries
export const ID = /^[0-9a-f]{32}-\d+$/;

/** The intent a say, a whisper or a lie makes: its verb, target and words, or a refusal by name. */
export function formOf(req) {
  if (req.op === 'lie') {
    return ID.test(String(req.this ?? '')) ? { verb: `${NS}:lie`, target: req.this } : { code: 'lie-names-a-thing', detail: 'lie <id of a bed or a thing to lie on>' };
  }
  const words = String(req.words ?? '');
  if (!words.trim() || [...words].length > WORDS_MOST) return { code: 'words-empty-or-long', detail: `1 to ${WORDS_MOST} characters` };
  if (req.op === 'say') return { verb: `${NS}:${req.loud ? 'shout' : 'say'}`, words };
  const to = soulNamed(req.to, 'whisper-names-a-body', 'whisper <name or body id> "<words>"');
  return to.code ? to : { verb: `${NS}:whisper`, target: to.id, words };
}

/**
 * Trial 0.137: a Soul named in a command (whisper, converse, give, together, carry, say --to), by its body's id, its
 * Soul's id or its name in the copy, any case, never this Soul's own: `{id, name}`, or a refusal by name: `code` when no
 * Soul goes by it (`usage` its detail), `<code>`'s ambiguity naming the ids when several do. A body id the copy does not
 * hold yet goes as it is (the world answers it).
 */
export function soulNamed(w, code, usage, ambiguous = code) {
  const rows = [...rowsOf(copy).values()], me = rows.find((r) => r.id === ME || r.soul === ME);
  const want = String(w ?? '').trim(), lower = want.toLowerCase();
  const souls = rows.filter((r) => r !== me && (r.soul !== undefined || r.kind === me?.kind));
  const exact = souls.filter((r) => r.id === want || r.soul === want);
  const found = exact.length ? exact : souls.filter((r) => r.name.toLowerCase() === lower);
  if (found.length === 1) return { id: found[0].id, name: found[0].name };
  if (found.length > 1) return { code: ambiguous, detail: `${found.length} Souls are called ${want}: use the id (${found.map((r) => r.id).join(', ')})` };
  if (ID.test(want) && want !== me?.id) return { id: want, name: want };
  return { code, detail: want ? `no Soul called ${want} in the copy: find "${want}" or look; ${usage}` : usage };
}

/**
 * C26 (#3689): what `say --to <name|id> [--gesture <g>]` does toward that Soul after the words: the Soul named in the
 * copy (its body's id, its Soul's id, or its name, any case, but not the speaker), then the speaker's own body's form
 * from its kind: the gesture's (`<g>_at`, `<g>_to` or `<g>` taking `toward`, else `<g>` alone), or with no gesture the
 * gaze's `look_at`. A refusal by name when the name or the gesture is not known: then nothing is sent.
 */
export function towardOf(req) {
  if (req.to === undefined) return { code: 'gesture-needs-to', detail: 'say --to <name> --gesture <g> "<words>"' };
  const rows = [...rowsOf(copy).values()], me = rows.find((r) => r.id === ME || r.soul === ME);
  const named = soulNamed(req.to, 'say-to-unknown', 'say --to <name or body id> "<words>"', 'say-to-ambiguous');
  if (named.code) return named;
  const them = rows.find((r) => r.id === named.id) ?? named, forms = heldKinds()[me?.kind]?.forms ?? {};
  const takes = (f) => Object.keys(forms[f]?.takes ?? {});
  const gestures = Object.entries(forms).filter(([, f]) => isGesture(f));
  // Today's verbs are hyphenated (`shake-head`); a kind's form names are snake_case (`shake_head_at`).
  const g = req.gesture === undefined ? null : String(req.gesture).replace(/-/g, '_');
  let form = g === null ? (forms.look_at && takes('look_at').includes('target') ? 'look_at' : null) : null, arg = 'target';
  if (g !== null) {
    form = [`${g}_at`, `${g}_to`, g].find((f) => gestures.some(([n]) => n === f) && takes(f).includes('toward')) ?? (gestures.some(([n]) => n === g) ? g : null);
    arg = 'toward';
    if (!form) return { code: 'gesture-unknown', detail: `one of ${[...new Set(gestures.map(([n]) => n.replace(/_(at|to)$/, '')))].sort().join(', ') || 'none: the body\'s kind is not in the copy'}` };
  }
  const to = { id: them.id, name: them.name };
  if (!form || !me) return { to };
  return { to, verb: `${NS}:${form}`, target: me.id, ...(takes(form).includes(arg) ? { args: `${arg}=${them.id}` } : {}) };
}

/** The engine's verbs for a rider of a thing on a course (#3603): `carrier:steer|stop|land:<id>`. */
const CARRIER = /^carrier:(steer|stop|land)$/;
const MOVES = new Set(['walk', 'sit', 'lie', 'rise']); // worldd's bodies take these (I4b); they are not checked as forms
/** Q1: everyday words for the body's hand acts, read only where the thing itself offers no act by that word. */
const HANDS = { take: 'pick_up', pick: 'pick_up', grab: 'pick_up', pickup: 'pick_up', 'pick-up': 'pick_up' };

/** K49 (#6191, `check/wrong-form.mjs`): the act words no kind names, and what a wrong form's help reads. */
const EXTRA = new Set([...MOVES, ...Object.keys(HANDS)]);
const wrongCtx = () => { const rows = rowsOf(copy); return { rows, kinds: heldKinds(), me: [...rows.values()].find((r) => r.soul === ME) ?? rows.get(ME) ?? null, find: findRows, extra: EXTRA }; };

/**
 * C10 (#3414): the thin command's act words as candidates, best first. A word is an offered act, `<verb>:<id>` (a
 * verb with no namespace is the world's form: `sit:<id>` is `<ns>:sit` on that thing), a bare id (walk to it), or a
 * verb with no target; a bare word the body does not offer is the one act the copy offers by it (`check/bare.mjs`:
 * `rise` is `<ns>:rise`; several or none are refused, named); a bare id or `<name>=<id>` after an act is that act's
 * thing argument. A bare id is named by its place among the thing arguments the form `takes` in the target's kind
 * entry, held in `<home>/kinds/`.
 */
export function actsOf(words) {
  const out = [];
  let kinds = null, rows = null, body = null;
  // Q1: the Soul's own body and its kind's forms, once per call: a gesture, a pose or a hand's act goes by its name
  const own = () => {
    if (body) return body;
    kinds ??= heldKinds(); rows ??= rowsOf(copy);
    const me = [...rows.values()].find((r) => r.soul === ME) ?? rows.get(ME);
    return (body = me ? { id: me.id, row: me, forms: kinds[me.entry ?? me.kind]?.forms ?? {} } : { id: null, row: null, forms: {} });
  };
  // a thing's forms, or null when its kind is not in the copy (then nothing is read as the body's in its place)
  const formsOf = (id) => { kinds ??= heldKinds(); rows ??= rowsOf(copy); const k = kinds[rows.get(id)?.entry ?? rows.get(id)?.kind]; return k ? k.forms ?? {} : null; };
  const list = words.map(String), kindSits = new Map();
  const by = (w) => (kindSits.has(w) ? kindSits : kindSits.set(w, sitByKind(w, { rows: rows ??= rowsOf(copy), me: ME, ns: NS }))).get(w);
  for (let i = 0; i < list.length; i++) {
    const w = list[i];
    const k = w.lastIndexOf(':'), tail = w.slice(k + 1), arg = /^([A-Za-z0-9_]+)=(.*)$/.exec(w);
    // Q1: a bare id after a plain walk is the next fallback (a walk takes no thing), as the skill's ranked list has it
    if (out.length && ID.test(w) && out.at(-1).verb === `${NS}:walk` && !out.at(-1).form) { out.push({ verb: `${NS}:walk`, this: w }); continue; }
    if (out.length && (ID.test(w) || arg)) {
      const c = out.at(-1), args = (c.args ??= {});
      // #3603: a carrier verb's point is in metres, a decimal allowed.
      if (arg && c.carrier) { c.args[arg[1]] = /^-?\d{1,7}(\.\d{1,6})?$/.test(arg[2]) ? Number(arg[2]) : arg[2]; continue; }
      // #3686: a value that is not an id is a name (`pattern=along`) or a whole number (`grams=50`, or a world time in
      // µs, 16 digits: #3703); #3712: a form's
      // `text` argument is words, sent as T8's `{23: words}` for the world's text store, never logged as they are.
      if (arg) {
        kinds ??= heldKinds();
        rows ??= rowsOf(copy);
        // E14b: `<name>=<thing id>/<slot>` is a slot of another thing (a seat on a bench of the hall).
        const other = otherSlot(arg[2], kinds, rows);
        if (other) { args[arg[1]] = other; continue; }
        const take = kinds[rows.get(c.this)?.entry ?? rows.get(c.this)?.kind]?.forms?.[c.form]?.takes?.[arg[1]];
        args[arg[1]] = take?.type === 'text' ? { 23: arg[2] } : /^-?\d{1,16}$/.test(arg[2]) && Number.isSafeInteger(Number(arg[2])) ? Number(arg[2]) : arg[2];
        continue;
      }
      kinds ??= heldKinds();
      rows ??= rowsOf(copy);
      const takes = Object.entries(kinds[rows.get(c.this)?.entry ?? rows.get(c.this)?.kind]?.forms?.[c.form]?.takes ?? {});
      const name = takes.map(([n, t]) => t?.type === 'thing' && n).find((n) => n && !(n in args));
      if (!name) throw Object.assign(new Error(`name it: ${c.form ?? c.verb} <name>=${w}`), { code: 'act-arg-unnamed' });
      args[name] = w;
    } else if (ID.test(w)) out.push({ verb: `${NS}:walk`, this: w });
    // FOR-FABLE 14: `walk:<x>,<z>` (metres, x east and z south) walks to that point: the world stands the Soul on the
    // ground there, or the floor there nearest its own level (down a ladder, `walk.no-ground-there` off any)
    else if (/^walk:/.test(w) && pointOf(w.slice(5))) {
      rows ??= rowsOf(copy);
      // The open ground, else (a copy that holds no row of it) the node the Soul's body stands in.
      const ground = groundIn(rows) ?? own().row?.parent ?? null;
      if (!ground) throw Object.assign(new Error('no open ground in the copy yet: look first'), { code: 'walk-no-ground' });
      out.push({ verb: `${NS}:walk`, this: ground, point: pointOf(w.slice(5)) });
    }
    // #3178: `sit:<kind>` (sit:bench, sit:chair) is any free one of that kind where the Soul is, nearest it
    else if (/^sit:/.test(w) && by(w)) out.push(by(w));
    // K49: an act's word and then words that are not an id (`walk:pond`, `sit:the bench near the pond`)
    else if (w.indexOf(':') > 0 && !ID.test(w.slice(w.indexOf(':') + 1).trim()) && isActWord(w.slice(0, w.indexOf(':')), wrongCtx())) {
      throw needsAnId(w.slice(0, w.indexOf(':')), w.slice(w.indexOf(':') + 1).trim(), wrongCtx());
    } else if (k > 0 && ID.test(tail) && CARRIER.test(w.slice(0, k))) out.push({ verb: w.slice(0, k), this: tail, carrier: true });
    else if (k > 0 && ID.test(tail)) {
      const verb = w.slice(0, k), form = verb.replace(/^.*:/, '');
      // Q1: `<verb>:<thing>` where the thing offers no such act and the Soul's own body does, with a thing to take
      // (`pick_up:<apple>`, `point:<pond>`): that act of the body, on the thing
      const theirs = !verb.includes(':') && !MOVES.has(form) ? formsOf(tail) : null;
      const snake = form.replace(/-/g, '_'), f = HANDS[form] ?? snake, mine = theirs && !theirs[snake] && tail !== own().id ? own().forms[f] : null;
      const take = mine ? Object.entries(mine.takes ?? {}).find(([, t]) => t?.type === 'thing' && !t.select)?.[0] : null;
      if (take && own().id) { out.push({ verb: `${NS}:${f}`, this: own().id, form: f, args: { [take]: tail } }); continue; }
      // K49: the thing's kind is here and offers no act by that word: the world would refuse it with no detail. A
      // creator's kind (a row with an `entry`, #3697) is the world's to refuse, as a built-in kind's unknown form is
      // (`refused bad_input`): its receipt then carries this help (`formHelp`), so only that path checks it here.
      const checked = helping || !(rows ??= rowsOf(copy)).get(tail)?.entry;
      if (checked && theirs && !theirs[snake] && !theirs[form] && !(HANDS[form] && theirs[HANDS[form]])) throw notOffered(form, tail, wrongCtx());
      out.push({ verb: verb.includes(':') ? verb : `${NS}:${verb}`, this: tail, ...(MOVES.has(form) ? {} : { form }) });
    } else {
      // Q1: a bare word that names an act of the Soul's own body (`wave`, `clap`, `lie_down`, `pick_up`): that act on
      // the body, its thing arguments after it as for any act
      const f = HANDS[w] ?? w.replace(/-/g, '_');
      if (/^[a-z][a-z_]*$/.test(f) && own().id && own().forms[f]) out.push({ verb: `${NS}:${f}`, this: own().id, form: f });
      else if (BARE.test(w)) {
        // A bare word the body does not offer (`rise`, a thing's `exercise`): the one act here by that word, read in
        // its place with its defaults (`check/bare.mjs`); several or none are refused with the choices named
        let b;
        // K49: refused as a word alone and followed by a thing (`walk pond`, `sit <id>`): a missing `:`
        try { b = bareAct(w, { rows: rows ??= rowsOf(copy), kinds: kinds ??= heldKinds(), me: own().row, ns: NS }); } catch (e) {
          const m = isActWord(w, wrongCtx()) ? missingColon(w, list.slice(i + 1), wrongCtx()) : null;
          throw m ? Object.assign(m, { was: e.code ?? 'refused' }) : e;
        }
        if (b.words) { list.splice(i, 1, ...b.words); i--; } else out.push({ verb: b.verb, ...(b.this ? { this: b.this } : {}) });
      } else out.push({ verb: w });
    }
  }
  return out;
}

/**
 * K49: for receipt `r` the world refused with a code and no detail, the help `actsOf` gives the same act as words
 * (`<verb>:<target>`): `{detail, try}`, or null when the client finds nothing wrong with it.
 */
export function formHelp(r) {
  const verb = String(r.verbs?.[0] ?? ''), target = String(r.target ?? '').split(' ')[0];
  const word = target ? `${verb.replace(/^[^:]*:(?=[^:]+$)/, '')}:${target}` : verb;
  helping = true;
  try { actsOf([word]); } catch (e) {
    if (WRONG.includes(e.code)) return { detail: e.message, ...(e.try ? { try: e.try } : {}) };
  } finally { helping = false; }
  return null;
}
/** Whether `actsOf` runs for `formHelp`: then a creator's kind's missing form is named too. */
let helping = false;

/** Continuous activities: how long candidate `c`'s form keeps its moves up, s (`repeatsOf`), from its target's kind. */
export function repeatsFor(c) {
  const r = c?.form ? rowsOf(copy).get(c.this) : null;
  return r ? repeatsOf(heldKinds()[r.entry ?? r.kind]?.forms?.[c.form], c.args) : undefined;
}

/** D8 (`check/stand.mjs`): a stand on this Soul's own seated or lying body goes as its seat's rise. */
export const standsFromSeat = (candidates) => risesFromSeat(candidates, { rows: rowsOf(copy), kinds: heldKinds(), me: ME, ns: NS });

/**
 * Builds the next intent, `ranked` verbs on `target` with `words`, and sends it once (now, or at the next sign-in).
 * `reflex` marks an R9 reflex's intent (#3764); an agent's never is.
 */
export function sendIntent(ranked, { target, words, args, params, basis, expiry, reflex = false, replaces, automatic = false }) {
  const authority = automatic ? null : requestAuthority.getStore();
  awayControl.authorize(authority, automatic);
  // Encoded first: an intent that does not encode throws by name and takes no sequence. Held, it may go under a later
  // sequence than its agent is told (`numberAfter`).
  const build = (sequence) => wire.wireIntent(scope, seat.grant.counter, ranked.join(' '), BigInt(sequence),
    basis ? unhex(basis) : new Uint8Array(), BigInt(expiry ?? Number.MAX_SAFE_INTEGER), String(target ?? ''), words, args,
    params ? JSON.stringify(params) : undefined, reflex, replaces === undefined ? undefined : BigInt(replaces));
  const bytes = build(state.sequence + 1);
  state.sequence++;
  receiptSent(state.sequence, ranked, { target, replaces, words });
  if (!daemon.signedIn) save(); // signed in, send() writes it down once, before it goes
  const sequence = state.sequence, sent = daemon.signedIn;
  if (ranked[0] === 'life:join') joinsOf.add(sequence);
  if (moveForm(ranked[0])) movesOf.set(sequence, moveForm(ranked[0]));
  if (daemon.signedIn) { send(bytes, sequence, ranked.length); awayControl.sent(authority, sequence, ranked); }
  else queued.push({ bytes, sequence, ranked: ranked.length, verbs: ranked, build, authority, automatic });
  return { sequence, sent };
}

// --- #3706 (today's `--key`): a command sent again with the same key is one write --------------------------------
// A write's key is kept with its first answer and the world's answer to its intent, on disk with the sequence, so a
// retry (a harness that timed out, the same command run twice, a daemon restarted between) sends nothing and gets the
// first answer back, `repeat: true`, with the receipt as it stands. Two at once with one key wait for the same write.
export const KEYED = new Set(['act', 'object', 'say', 'whisper', 'lie', 'set-down', 'converse', 'wear', 'give', 'carry']);
const KEYS_KEPT = 500, keying = new Map();
/** Today's limits for a key (eden.mjs `keyArg`): 1 to 100 printable characters, no spaces. */
export const keyOk = (k) => typeof k === 'string' && /^[\x21-\x7e]{1,100}$/.test(k);
export async function keyed(req) {
  const k = `${req.op} ${req.key}`;
  state.keys ??= {};
  const kept = state.keys[k];
  if (kept) return { ...kept.first, sent: false, repeat: true, ...(kept.answer ? { receipt: kept.answer } : {}), ...ageNow() };
  if (keying.has(k)) { const first = await keying.get(k); return { ...first, sent: false, repeat: true }; }
  const { key: _key, ...rest } = req;
  const going = answer(rest);
  keying.set(k, going);
  try {
    const first = await going;
    // Kept only once it wrote: a refusal before anything was sent can be fixed and sent again with the same key.
    if (first.ok && first.sequence !== undefined) {
      const { at: _a, changed: _c, age: _g, gap: _p, stale: _s, unchangedMs: _z, ...answerOnly } = first;
      state.keys[k] = { sequence: first.sequence, first: answerOnly, answer: null };
      const names = Object.keys(state.keys);
      if (names.length > KEYS_KEPT) delete state.keys[names[0]];
      save();
    }
    return first;
  } finally { keying.delete(k); }
}
/** The world's answer to a keyed write's intent, kept with its key (a later answer, the resolution, replaces it). */
export function keyAnswered(a) {
  if (a.sequence === null || !state.keys) return;
  for (const kept of Object.values(state.keys)) {
    if (kept.sequence === a.sequence) { kept.answer = { answer: a.answer, ...(a.reason ? { reason: a.reason } : {}), ...(a.version ? { version: a.version } : {}) }; save(); }
  }
}
