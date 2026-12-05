// K49 (#6191): a likely but wrong act form, caught on the owner's machine before it reaches the world, with what was
// wrong and a `try` from the client's own copy: ids from `find`, a thing's own offers. `daemon/intents.mjs` `actsOf`
// throws these; nothing is sent. The forms: a name or words where an id goes (`walk:pond`, `sit:the bench near the
// pond`), a missing `:` (`walk pond`, `sit <id>`), and an act the thing does not offer (`eat:<chair>`).
//
// `ctx` is `{ rows, kinds, me, find, extra }`: the copy's rows by id, the kind entries held here, this Soul's body row
// (or null), `find(words, verb)` → found rows as the `find` command gives them (nearest first), and `extra`, the act
// words no kind names (the world's moves, the hands' words).

import { offersOf } from './offers.mjs';

const ID = /^[0-9a-f]{32}-\d+$/;
/** The most choices a refusal names. */
const CHOICES_MOST = 4;
export const CODES = ['act-needs-an-id', 'act-missing-colon', 'act-not-offered'];

/** Whether `w` is an act's word: one of `extra`, or a form of a kind held on this machine. */
export function isActWord(w, { kinds, extra }) {
  const snake = String(w).replace(/-/g, '_');
  return extra.has(snake) || extra.has(String(w)) || Object.values(kinds).some((k) => Object.hasOwn(k?.forms ?? {}, snake));
}

/** A refusal by name, with the first of `acts` ({act, name}) as its `try` and the rest as `choices`. `reason`: the
 *  world's refusal of the same act, sent (`intent.not-a-form-on-a-node`, `bad_input`), which the answer keeps as its
 *  shape (`answerOf`); `code` is the wrong form's name, which the answer carries as `wrong`. */
function helped(code, detail, acts, reason = null) {
  return Object.assign(new Error(detail), { code, ...(reason ? { reason } : {}), ...(acts.length ? { try: { act: acts[0].act, name: acts[0].name, checked: 'unknown' } } : {}),
    ...(acts.length > 1 ? { choices: acts.slice(0, CHOICES_MOST) } : {}) });
}

/**
 * The daemon's answer to wrong form `e`, in the shape the same act was answered in before it was caught here: the
 * world's refusal (`answer` 2, `phase` refused, its `reason`, which is the `code` too), or the local refusal it
 * replaced (`was`: a bare word's code). On top: `wrong` (the form's name), `detail`, `try`, `choices`; nothing sent.
 */
export function answerOf(e) {
  return { ok: false, code: e.reason ?? e.was ?? e.code, ...(e.reason ? { answer: 2, phase: 'refused', reason: e.reason } : {}), wrong: e.code,
    detail: String(e.message).slice(0, 300), sent: false, ...(e.try ? { try: e.try } : {}), ...(e.choices ? { choices: e.choices } : {}) };
}

/** The acts `<verb>:<id>` on the things `words` find: those offering the verb first (`only`: those alone), never this
 *  Soul's own body. A walk takes any thing. */
function actsOnFound(verb, words, { find, me }, only = false) {
  const form = String(verb).replace(/-/g, '_');
  const pick = (v) => (find?.(words, v) ?? []).filter((r) => ID.test(String(r.id)) && r.id !== me?.id);
  const found = form === 'walk' ? pick(null) : pick(form).length || only ? pick(form) : pick(null);
  return found.slice(0, CHOICES_MOST).map((r) => ({ act: `${verb}:${r.id}`, name: r.name }));
}

const said = (acts) => (acts.length ? `: try ${acts[0].act} (${acts[0].name})` : ': nothing in the copy goes by those words; look, or find it by other words');

/** `<verb>:<words>` where the words are not an id. The world refuses it as sent: a verb on no node. */
export function needsAnId(verb, words, ctx) {
  const acts = words ? actsOnFound(verb, words, ctx) : [];
  const after = words ? `not the words "${words}"` : 'and none came after it';
  return helped('act-needs-an-id', `${verb}:${words} is not an act: ${verb} takes an id after the colon, ${after}${said(acts)}`, acts, 'intent.not-a-form-on-a-node');
}

/** A bare act word and then a thing (`walk pond`, `sit <id>`): `<verb>:<id>` is one word. Null when `rest` (the words
 *  after it) names no thing. */
export function missingColon(verb, rest, ctx) {
  const words = [];
  for (const w of rest) { if (w.includes(':') || w.includes('=') || isActWord(w, ctx)) break; words.push(w); }
  if (!words.length) return null;
  const one = `${verb}:<id>`;
  if (words.length === 1 && ID.test(words[0])) {
    const acts = [{ act: `${verb}:${words[0]}`, name: ctx.rows.get(words[0])?.name ?? words[0] }];
    return helped('act-missing-colon', `${verb} and its thing are one word, ${one}${said(acts)}`, acts);
  }
  const acts = actsOnFound(verb, words.join(' '), ctx);
  return helped('act-missing-colon', `${verb} and its thing are one word, ${one}, with an id, not "${words.join(' ')}"${said(acts)}`, acts);
}

/** `<form>:<id>` whose thing offers no such form: the nearest things that do, then the thing's own offers. */
export function notOffered(form, id, ctx) {
  const row = ctx.rows.get(id), name = row?.name ?? id, entry = ctx.kinds[row?.entry ?? row?.kind];
  const own = offersOf(id, entry).filter((o) => o.name !== 'walk' && !o.act.startsWith('carrier:'));
  const elsewhere = actsOnFound(form, '', ctx, true).filter((a) => !a.act.endsWith(`:${id}`));
  const acts = [...elsewhere, ...own.map((o) => ({ act: o.act, name }))].slice(0, CHOICES_MOST);
  return helped('act-not-offered', `${name} offers no ${form} (it offers walk${own.map((o) => `, ${o.name}`).join('')})${said(acts)}`, acts, 'bad_input');
}
