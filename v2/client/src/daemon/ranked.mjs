// A ranked list's own arguments, as the world receives them (#5919). An act goes as one intent: its verbs and targets
// in order, and one set of parameters, the first kept act's. A walk's gait (parameter 2) is the pace of the whole list.

const WALK = /:walk$/;

/**
 * The gait of a ranked list, from whichever walk names it (`act <a> <b> <c> gait=run` runs to each), taken out of
 * that walk's arguments. Refused by name, before anything is sent: two walks naming different gaits
 * (`act-gait-twice`), and any other argument on a kept fallback, which only the first kept act's parameters could
 * carry and the world would never see (`act-args-not-first`). `candidates` is the parsed list; `keep` the acts left
 * to send after the local check, the same objects in order.
 */
export function rankedArgs(candidates, keep) {
  const walks = candidates.filter((c) => WALK.test(c.verb ?? '') && c.args?.gait !== undefined);
  const gaits = [...new Set(walks.map((c) => String(c.args.gait)))];
  if (gaits.length > 1) {
    return { code: 'act-gait-twice', detail: `one gait for the whole walk list, given once (act <a> <b> gait=${gaits[0]}), not ${gaits.join(' and ')}` };
  }
  for (const c of walks) { const { gait: _, ...rest } = c.args; c.args = rest; }
  const late = keep.slice(1).find((c) => c.args && Object.keys(c.args).length);
  if (late) {
    const given = Object.entries(late.args).map(([k, v]) => `${k}=${shown(v)}`).join(' ');
    return { code: 'act-args-not-first', detail: `only the first act's arguments reach the world: ${given} on ${late.form ?? late.verb}${late.this ? `:${late.this}` : ''}, a fallback, would be dropped. Give them on the first act, or send that act in its own call` };
  }
  return { gait: gaits[0] };
}

/** What an act's answer says the world received (`params`): its targets in order, the gait, the first act's arguments. */
export function receivedParams(targets, gait, args) {
  const named = Object.entries(args ?? {});
  return {
    targets: String(targets ?? '').split(' ').filter(Boolean),
    ...(gait !== undefined ? { gait: String(gait) } : {}),
    ...(named.length ? { args: Object.fromEntries(named.map(([k, v]) => [k, shown(v)])) } : {}),
  };
}

// A form's words go as `{23: words}` (#3712); said back as the words.
const shown = (v) => (v && typeof v === 'object' && !Array.isArray(v) && 23 in v ? v[23] : v);
