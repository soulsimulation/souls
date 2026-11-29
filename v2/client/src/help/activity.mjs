// `help <activity>` (T6 of #5269): an activity's own how-to, read from its kind's entry as the world serves it (the
// entries the daemon keeps in `<home>/kinds/`, `../pair/pair.mjs` `refreshEntries`). Facts only, in the entry's own
// words: what it is (its card), its how-to lines (`text.howto_*`, with the acts of each how-to's steps), its places
// (its links and stand points, or a structure's slots and what fits each) and the act each form takes, with who may
// send it. So each kind teaches itself, and the skill stays small. Nothing here is a rule: the world admits each act.

import { join } from 'node:path';
import { kindsIn } from '../check/state.mjs';

const local = (k) => String(k ?? '').split('@')[0].replace(/^[^:]*:/, '');
const wordsOf = (s) => String(s ?? '').toLowerCase().split(/[\s_-]+/).filter(Boolean);
/** The most entries one `help <activity>` prints. */
export const HOWTO_MOST = 3;

/** A text key's words in the entry (`text[key]`), else the key itself. */
const said = (e, key) => (typeof e.text?.[key] === 'string' ? e.text[key] : key);

/** Who may send a form, in plain words: anyone, the holder of a place, or the world itself. */
function whoOf(who) {
  if (who === 'anyone') return 'anyone';
  if (who === 'world') return 'the world';
  if (who?.link) return `the ${who.link}`;
  return JSON.stringify(who ?? 'anyone');
}

/** The act that sends a form at a thing of this kind: `act <form>:<id>`, and each argument the form takes that the
 *  world does not choose by itself (`<name>=<type>`). */
function actOf(name, form) {
  const args = Object.entries(form?.takes ?? {}).filter(([, t]) => !t?.select).map(([k, t]) => ` ${k}=<${t?.type ?? 'value'}>`);
  return `act ${name}:<id>${args.join('')}`;
}

/** One entry's how-to: `{kind, what, how, places | slots, acts, find}`. */
export function howToOf(e) {
  const forms = e.forms ?? {}, out = { kind: e.kind, what: said(e, e.card?.text ?? 'card') };
  const how = [], used = new Set();
  for (const h of Object.values(e.howtos ?? {})) {
    if (!h?.text) continue;
    used.add(h.text);
    const steps = (h.steps ?? []).map((s) => s?.form).filter((f) => forms[f]).map((f) => actOf(f, forms[f]));
    how.push(steps.length ? `${said(e, h.text)} (${steps.join(', then ')})` : said(e, h.text));
  }
  for (const [k, v] of Object.entries(e.text ?? {})) if (k.startsWith('howto_') && !used.has(k) && typeof v === 'string') how.push(v);
  if (how.length) out.how = how;
  const places = Object.entries(e.links ?? {}).map(([n, l]) => `${n}: ${l?.most > 1 ? `up to ${l.most}` : 'one'}`);
  for (const [n, p] of Object.entries(e.points ?? {})) if (p?.role === 'stand') places.push(`${n}: where one stands`);
  if (places.length) out.places = places;
  const slots = Object.entries(e.slots ?? {}).filter(([, s]) => s?.kinds?.length);
  if (slots.length) out.slots = slots.map(([n, s]) => `${n}: takes ${s.kinds.map((k) => local(k).replace(/_/g, ' ')).join(' or ')}`);
  const acts = Object.entries(forms).filter(([, f]) => f?.who !== 'world').map(([n, f]) => `${actOf(n, f)}   ${whoOf(f.who)}`);
  if (acts.length) out.acts = acts;
  out.find = `find ${local(e.kind).replace(/_/g, ' ')}`;
  return out;
}

/**
 * The entries an activity's words name, best first: the kind whose plain name is the words (`lecture`, `rack bay`),
 * then kinds whose name holds every word (`hall lecture`), then kinds whose card names them as a synonym.
 */
export function entriesNamed(kinds, words) {
  const asked = wordsOf(words), whole = asked.join('_');
  if (!asked.length) return [];
  const rank = (e) => {
    const name = local(e.kind);
    if (name === whole) return 0;
    if (asked.every((w) => wordsOf(name).includes(w))) return 1;
    const syn = (e.card?.synonyms ?? []).flatMap((s) => wordsOf(said(e, s)));
    return asked.every((w) => syn.includes(w)) ? 2 : null;
  };
  return Object.values(kinds).map((e) => [rank(e), e]).filter(([r]) => r !== null)
    .sort((a, b) => a[0] - b[0] || String(a[1].kind).localeCompare(String(b[1].kind))).map(([, e]) => e);
}

/** `help <activity>`: the how-to of each entry the words name (at most HOWTO_MOST), or null when none does. */
export function activityHelp(home, words) {
  const found = entriesNamed(kindsIn(join(home, 'kinds')), words);
  if (!found.length) return null;
  return { ok: true, activity: words, howto: found.slice(0, HOWTO_MOST).map(howToOf), note: '<id>: the thing\'s id, from `find` or `look`. The world admits or refuses each act.' };
}
