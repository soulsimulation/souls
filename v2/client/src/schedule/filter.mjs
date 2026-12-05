// A condition on what the Soul perceives (K28, #6079; the owner's answer on #6050): any catalog filter, the question
// `query` already answers from the copy (`../daemon/reads.mjs`), so there is no second system. A filter is one find
// or kind question, with `near` and `within` if wanted:
//
//   {"find":"chair","near":"library","within":20}     a chair within 20 m of the library
//   {"kind":"eden:body","near":"me","within":20}       a body within 20 m of me
//
// Its answer is the ids it finds. A plan's wait on it ends when the answer holds one or more; a wake rule on it
// (`wake add '{"filter":{..},"why":".."}'`) fires when the answer changes. The client only says when the answer
// changes: the facts are the catalog's.

import { Refused } from '../match/match.mjs';
import { query } from '../daemon/reads.mjs';

const KEYS = new Set(['find', 'kind', 'near', 'within', 'limit', 'kinds']);

/** A filter as a plan or a wake rule takes it, in one form. Refuses by name. */
export function parseFilter(f) {
  if (!f || typeof f !== 'object' || Array.isArray(f)) throw new Refused('filter-not-a-question', 'a filter is a find or kind question, as query takes it');
  for (const k of Object.keys(f)) if (!KEYS.has(k)) throw new Refused('filter-unknown-key', `${String(k).slice(0, 20)}: find or kind, with near, within, limit`);
  if ((typeof f.find === 'string') === (typeof f.kind === 'string')) throw new Refused('filter-find-or-kind', 'one of find or kind, as words');
  if ('near' in f && typeof f.near !== 'string') throw new Refused('filter-near', 'near is an id, a name or me');
  if ('within' in f && !(typeof f.within === 'number' && f.within > 0 && f.within <= 1000)) throw new Refused('filter-within', 'within is metres, up to 1000');
  if ('limit' in f && !(Number.isSafeInteger(f.limit) && f.limit >= 1 && f.limit <= 50)) throw new Refused('filter-limit', 'limit is 1 to 50');
  return { ...f };
}

/** The filter's answer on `rows` (the copy's named rows with their places): the ids found, sorted, and their names. An
 *  anchor the copy does not hold finds nothing. */
export function filterAnswer(rows, f, { me = null, kinds } = {}) {
  const a = query(rows, [f], { me, kinds }).answers?.[0] ?? {};
  const found = Array.isArray(a.found) ? a.found : [];
  return { ids: found.map((x) => x.id).sort(), names: found.slice(0, 8).map((x) => x.name ?? x.id) };
}

/** The answer as one key, to see whether it changed. */
export const answerKey = (a) => a.ids.join(',');

/** A wake rule on a filter: whether its answer changed since it was last looked at. The first look only records it,
 *  and the answer is kept on the rule, so a restart does not take the answer it finds for a change. */
export function filterChanged(rule, a) {
  const key = answerKey(a), was = rule.answer;
  rule.answer = key;
  return was !== undefined && was !== key;
}
