// A thing's own offers, read from its kind entry on this machine (0.131 parity C16, #3686): today's `inspect <id>`
// and `object <id> [action]`. Nothing here asks the world: the thing's row comes from the daemon's copy and its kind's
// entry from `<home>/kinds/` (`state.mjs`'s `kindsIn`).
//
// An offer is one act word the thin command's `act` takes (`daemon.mjs` `actsOf`), named by what it does:
//   walk     every thing: walk to it (`<id>` alone, or `walk:<id>`)
//   sit, lie a thing whose kind has a slot of that posture and no form of that name (the world picks the free slot)
//   <form>   each of the kind's forms, with `who` may start it and the parameters it `takes` (their schema as the
//            entry writes it: `field`/`value` with `of`, `thing`, `slot`, `part`, `count`, `duration`, `text`, ...).
//            A parameter with a `select` is chosen by the world when it is left out.
//   steer, stop, land   a thing that moves on a course (a punt, #3603) with seats for bodies: the engine's own verbs
//            `carrier:steer`, `carrier:stop` and `carrier:land` for a rider seated in it. steer takes the point to row
//            toward, `x=<m> z=<m>` in the world's metres; land rows home, and a point given must be by its home.
// Each carries `act`, its word for `act`, and `usage`, the whole command with each parameter as `<name>=<...>`; a form
// with preconditions also carries `needs`, each in plain words from the entry (K12: "empty hands", "its on is false").

import { find } from '../find/find.mjs';

/** Verbs that are the world's own moves when sent with no form arguments (`daemon.mjs` `MOVES`). */
const MOVE_NAMES = new Set(['walk', 'sit', 'lie', 'rise']);

/** The entry's body slots, those of posture `form` first when it names one. */
function slotNames(entry, form) {
  const all = Object.entries(entry?.slots ?? {}).filter(([, s]) => s?.admits === 'body' || s?.posture);
  const of = all.filter(([, s]) => s?.posture === form);
  return (of.length ? of : all).map(([n]) => n);
}

/** A parameter's placeholder in `usage`: its choices when the entry lists them, else its type. */
const placeholder = (t) => (Array.isArray(t?.of) ? t.of.join('|') : t?.type === 'thing' ? 'id' : String(t?.type ?? 'value'));

/** The most a repeated move goes on, s (`skills::form_runner::FOR_MOST_S`): a step defaulting to it is held. */
const FOR_MOST_S = 3600;

/** How long an offer whose move repeats lasts, in words, from its step's `for_s` default and the argument `n` it takes. */
function lastsOf(n, def, moves = 1) {
  if (def === undefined) return `once; ${n}=<seconds> keeps it up, unbroken, that long`;
  if (def >= FOR_MOST_S) return `unbroken until your next act or \`stop\` (an hour at most); ${n}=<seconds> for a set time`;
  return moves > 1 ? `${def} s for each of its ${moves} moves, back to back, unless ${n}=<seconds>` : `${def} s, unbroken, unless ${n}=<seconds>`;
}

/** The engine's verbs for a rider of a thing on a course (#3603), as `act`'s words: `carrier:<verb>:<id>`. */
export const CARRIER_VERBS = Object.freeze(['steer', 'stop', 'land']);
const METRES = { type: 'metres' };

/** A rider's offers on thing `id` that moves on a course: steer, stop and land. */
function carrierOffers(id) {
  const of = (name, params, usage) => ({ name, act: `carrier:${name}:${id}`, who: 'rider', ...(params ? { params } : {}), usage: ['act', `carrier:${name}:${id}`, ...usage].join(' ') });
  return [
    of('steer', { x: METRES, z: METRES }, ['x=<m>', 'z=<m>']),
    of('stop', null, []),
    of('land', { x: { ...METRES, optional: true }, z: { ...METRES, optional: true } }, ['[x=<m> z=<m>]']),
  ];
}

const kindWords = (k) => String(k ?? '').split('@')[0].replace(/^[^:]*:/, '').replace(/_/g, ' ');
const valueWord = (v) => (v?.arg ? `the ${v.arg} given` : typeof v === 'string' ? v : JSON.stringify(v));
/** Whose field or point a need reads: the thing an argument names, the place it is linked to, or the thing's own. */
const whose = (n) => (n.of?.arg ? `the ${n.of.arg}'s` : n.link && n.need === 'state' ? `its ${n.link}'s` : 'its');

/** K12: one need of a form (replica `rules::NEEDS`, the closed list) in plain words, from the entry's data alone. */
function needWords(entry, n) {
  switch (n?.need) {
    case 'state': {
      const f = `${whose(n)} ${n.field?.arg ? `${n.field.arg} given` : n.field}`;
      if ('is' in n) return `${f} is ${valueWord(n.is)}`;
      if ('not' in n) return `${f} is not ${valueWord(n.not)}`;
      const lo = n.at_least, hi = n.at_most;
      return lo !== undefined && hi !== undefined ? `${f} is ${lo} to ${hi}` : lo !== undefined ? `${f} is at least ${lo}` : `${f} is at most ${hi}`;
    }
    case 'slot_free': return n.slot?.arg ? `the ${n.slot.arg} given is free` : n.slot?.slot ? `${n.slot.slot} of ${valueWord(n.slot.node)} is free` : `its ${n.slot} is free`;
    case 'within_reach': return `within reach of ${whose(n)} ${n.point}`;
    case 'hand': return n.empty ? 'empty hands' : n.holds ? `a hand holding a ${kindWords(n.holds)}` : 'a free hand';
    case 'held_by_actor': return n.thing?.arg ? `the ${n.thing.arg} in your hand` : 'it in your hand';
    case 'not_in_hand': return 'it in no one\'s hand';
    case 'moves': return `the ${n.thing?.arg ?? 'thing'} moved by ${n.by}`;
    case 'linked': return n.end === 'actor' ? `you are its ${n.link}` : `it has a ${n.link}`;
    case 'unlinked': return n.end === 'actor' ? `you are not its ${n.link}` : `it has no ${n.link}`;
    case 'most_per': return `your ${n.link} links on things like it here are fewer than ${entry?.links?.[n.link]?.most_per ?? 'its most'}`;
    case 'room': return 'room for what it moves';
    case 'enough': return 'enough for what it gives';
    case 'sum': {
      const f = (n.fields ?? []).join(' + '), lo = n.at_least, hi = n.at_most, after = n.after_moves ? ' after it' : '';
      return lo !== undefined && hi !== undefined ? `${f} is ${lo} to ${hi}${after}` : lo !== undefined ? `${f} is at least ${lo}${after}` : `${f} is at most ${hi}${after}`;
    }
    case 'any': {
      const fs = n.fields ?? [];
      return `one of ${fs.length > 4 ? `${fs.length} fields (${fs[0]} to ${fs.at(-1)})` : fs.join(', ')} is not ${valueWord(n.not)}`;
    }
    default: return JSON.stringify(n);
  }
}

/** K12: what form `f` needs before it can be taken, in plain words (`needs` on its offer), or null for none. */
export function needsOf(entry, f) {
  const out = (Array.isArray(f?.needs) ? f.needs : []).map((n) => needWords(entry, n));
  return out.length ? out : null;
}

/**
 * The offers of thing `id` from kind entry `entry` (absent when none is held). `moving`: the copy holds a course on
 * it, so a body seated in it may steer it (#3603). `part`: it is a labelled part (`eden:part`, K15), whose entry may
 * be one it borrows: it has no model, so no seat or bed, and never `sit` or `lie` (the catalog design, section 4).
 */
export function offersOf(id, entry, { moving = false, part = false } = {}) {
  const out = [{ name: 'walk', act: `walk:${id}`, usage: `act ${id}` }];
  const forms = entry?.forms ?? {};
  for (const posture of part ? [] : ['sit', 'lie']) {
    const slots = Object.entries(entry?.slots ?? {}).filter(([, s]) => s?.posture === posture).map(([n]) => n);
    if (slots.length && !forms[posture]) out.push({ name: posture, act: `${posture}:${id}`, slots, usage: `act ${posture}:${id}` });
  }
  for (const [name, f] of Object.entries(forms)) {
    const takes = f?.takes ?? {};
    // A form named as a move (`sit` on a picnic table) is that form only when it is given its arguments; bare, the
    // word is the move, which does not walk there first. So its slot is not left to the world: the first is named.
    const moveNamed = MOVE_NAMES.has(name);
    let lasts = null;
    const params = Object.fromEntries(Object.entries(takes).map(([n, t]) => {
      const slots = t?.type === 'slot' && !Array.isArray(t.of) ? slotNames(entry, name) : null;
      const p = { ...t, ...(slots?.length ? { of: slots } : {}) };
      // 0.135: a repeated move's length (`for_s: {"arg": n, "default": s}`, a dance's `for`), whole seconds. Left out,
      // the step's default: an hour is held until the next act or `stop`; none is the move done once.
      const repeats = (f?.steps ?? []).filter((st) => st?.for_s?.arg === n), repeat = repeats[0]?.for_s;
      if (repeat) { p.type = 'seconds'; lasts ??= lastsOf(n, repeat.default, repeats.length); }
      if (moveNamed && slots?.length) p.default = slots[0];
      else if (repeat) p.optional = true;
      else if (t?.select) p.optional = true;
      return [n, p];
    }));
    const words = Object.entries(params).map(([n, t]) => (t.optional || t.default !== undefined ? `[${n}=<${placeholder(t)}>]` : `${n}=<${placeholder(t)}>`));
    const needs = needsOf(entry, f);
    out.push({ name, act: `${name}:${id}`, form: name, who: f?.who ?? 'anyone', ...(Object.keys(params).length ? { params } : {}), usage: ['act', `${name}:${id}`, ...words].join(' '), ...(lasts ? { lasts } : {}), ...(needs ? { needs } : {}) });
  }
  if (moving && slotNames(entry, 'sit').length) out.push(...carrierOffers(id));
  return out;
}

/** Whether form `f` is a gesture `say --gesture` may play (C26): moves alone, taking at most `toward` and how long it
 *  keeps up (`for`, a move's `for_s`: a clap held for a while), never an activity held until the next act (a dance). */
export function isGesture(f) {
  return Boolean(f?.steps?.length) && f.steps.every((x) => x.step === 'move')
    && Object.keys(f.takes ?? {}).every((k) => k === 'toward' || f.steps.some((x) => x.for_s?.arg === k && !(x.for_s.default >= FOR_MOST_S)));
}

/**
 * Continuous activities: how long form `f` keeps its moves up, s: each repeated move step's (`for_s`) count from the
 * act's `args` (`for=60`) or the step's default (3600: held until the next act or `stop`), summed; a step with neither
 * is one move (0). Undefined for a form that repeats no move.
 */
export function repeatsOf(f, args = {}) {
  const reps = (f?.steps ?? []).filter((st) => st?.for_s !== undefined);
  if (!reps.length) return undefined;
  return reps.reduce((sum, { for_s: r }) => {
    const n = Number(typeof r === 'number' ? r : args?.[r?.arg] ?? r?.default ?? 0);
    return sum + (Number.isFinite(n) ? n : 0);
  }, 0);
}

/** The offer's words for `act`: given arguments, then each parameter's `default` the arguments leave out. */
export function actWords(offer, args = []) {
  const named = new Set(args.map((a) => String(a).split('=')[0]));
  const filled = Object.entries(offer.params ?? {}).filter(([n, p]) => p.default !== undefined && !named.has(n)).map(([n, p]) => `${n}=${p.default}`);
  return [offer.act, ...args.map(String), ...filled];
}

/** Edit distance, for naming the offers or ids nearest a word that names none. */
function distance(a, b) {
  const d = Array.from({ length: b.length + 1 }, (_, j) => j);
  for (let i = 1; i <= a.length; i++) {
    let prev = d[0];
    d[0] = i;
    for (let j = 1; j <= b.length; j++) {
      const was = d[j];
      d[j] = Math.min(d[j] + 1, d[j - 1] + 1, prev + (a[i - 1] === b[j - 1] ? 0 : 1));
      prev = was;
    }
  }
  return d[b.length];
}

/** The offer `action` names: its name, its act word (`brush:<id>`), or a namespaced verb (`eden:brush`); or null. */
export function offerNamed(offers, action) {
  const a = String(action ?? '');
  const byAct = offers.find((o) => o.act === a);
  if (byAct) return byAct;
  const name = a.includes(':') ? (offers.some((o) => o.act === a) ? a.slice(0, a.lastIndexOf(':')) : a.slice(a.indexOf(':') + 1)) : a;
  return offers.find((o) => o.name === name) ?? null;
}

/** Up to three offer names nearest `action`, nearest first; every name when the thing has few. */
export function nearestOffers(offers, action) {
  const a = String(action ?? '').replace(/^[^:]*:/, '').toLowerCase();
  const ranked = offers.map((o) => ({ name: o.name, d: o.name.startsWith(a) || a.startsWith(o.name) ? 0 : distance(a, o.name) }));
  ranked.sort((x, y) => x.d - y.d || x.name.localeCompare(y.name));
  const near = ranked.filter((r) => r.d <= Math.max(2, Math.floor(a.length / 3)));
  return (near.length ? near : ranked).slice(0, 3).map((r) => r.name);
}

/** #6062: the row an id names: the node's own, else the body of the Soul it names (a joined body is its own node, and
 *  `memory` names people by their Soul's id). */
export function rowOfId(rows, id) {
  const s = String(id ?? '');
  return rows.get(s) ?? (s ? [...rows.values()].find((r) => r.soul === s) : undefined);
}

/** Up to three ids of rows nearest `id`: the search's best for it as words, else the ids nearest it by spelling. */
export function nearestIds(rows, id) {
  const all = [...rows];
  const found = find(all, String(id ?? ''), { limit: 3 }).found ?? [];
  if (found.length) return found.map((f) => ({ id: f.id, name: f.name }));
  const s = String(id ?? '');
  return all.map((r) => ({ r, d: distance(s, r.id) }))
    .sort((x, y) => x.d - y.d)
    .slice(0, 3)
    .map(({ r }) => ({ id: r.id, name: r.name }));
}
