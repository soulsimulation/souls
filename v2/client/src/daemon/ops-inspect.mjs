// `inspect`, the other offer after a refused act (R1b) and `history` (part of the resident daemon, daemon.mjs,
// moved here by #6098).

import { shownState, STATE_WORDS_NOTE } from './shown.mjs';
import { posesOf, rowsOf, sequenceOf } from '../brief/copy.mjs';
import { climbOffers, rowsWithPlaces, waysOf } from '../view/ways.mjs';
import { related } from './browse.mjs';
import { nearestIds, offersOf, rowOfId } from '../check/offers.mjs';
import { history } from '../history/history.mjs';
import { readLog, soulDirOf } from '../memory/memory.mjs';
import { activityCard, slotsCard } from '../together/members.mjs';
import { activityTry } from './refusal.mjs';
import { actsOf, ID } from './intents.mjs';

// The daemon's own names this file uses (daemon.mjs gives them once, before its first command): its constants and
// functions as they are, and through `daemon` the values it changes (copyVersion).
let ageAfter, closing, copy, heldKinds, heldState, home, logged, ME, mineIn, namedRows, NS, seat, soul, verdicts, daemon;
export function bind(d) {
  ({ ageAfter, closing, copy, heldKinds, heldState, home, logged, ME, mineIn, namedRows, NS, seat, soul, verdicts, daemon } = d);
}

/**
 * R1b: for an act the world refused, one other offer of the thing or place it named first (`thingOf`'s offers, from
 * this machine's kind entries) that would work: the first the form rules pass on the copy (`yes`), else the first they
 * cannot judge here (`unknown`, a move such as a sit); never one they refuse, one needing arguments it has no default
 * or choice for, nor the verb that was refused. Walking there comes last. Null when there is none. A refusal no other
 * offer can answer gives the refused act again, with what to do first: `not_held` (pick it up), `resource-held` (rise),
 * `thing-reserved` (wait until it is free) and `place-taken` (send it with no place named).
 */
export function suggestionFor(r) {
  const target = String(r.target ?? '').split(' ')[0];
  // Held by an activity, or an activity's own verb: the activity's next step (`refusal.mjs`), not another offer.
  const held = activityTry(r, { rows: rowsOf(copy), logged });
  if (held !== undefined) return held;
  if (!ID.test(target)) return null;
  const t = thingOf(target);
  if (!t.ok) return null;
  // A form that needs the thing in hand (a book's `read`): pick it up first (the body walks to it), then send it again.
  const verb = String(r.verbs[0] ?? '').replace(/^.*:/, ''), again = verb === 'walk' ? target : `${verb}:${target}`;
  if (r.answers.at(-1)?.reason === 'not_held') return { act: `pick_up ${target}`, name: 'pick_up', checked: 'unknown', then: again };
  // first-day E5: seated, lying or aboard (the body is in a thing that admits bodies), a walk or a form elsewhere is
  // refused `resource-held` naming its target: stand up first, then send it again.
  if (r.answers.at(-1)?.reason === 'resource-held') {
    const rows = rowsOf(copy), body = [...rows.values()].find((x) => x.soul === ME), on = body?.parent ? rows.get(body.parent) : null;
    const slots = on && on.id !== target ? Object.values(heldKinds()[on.entry ?? on.kind]?.slots ?? {}) : [];
    if (slots.some((x) => x?.admits === 'body')) return { act: `${NS}:rise`, name: 'rise', checked: 'unknown', then: again, why: `${body.name} is in ${on.name}`, from: on.name };
  }
  // A thing another Soul's act holds is held for every offer of it (a balloon's `board` is refused as its `ride` is):
  // the same act once it is free, never another offer refused the same way. A seat named that is taken: the same act
  // with no seat named, and the world gives the first free one.
  if (r.answers.at(-1)?.reason === 'thing-reserved') return { act: again, name: verb, checked: 'unknown', why: 'held by another Soul\'s act: wait until it is free, then send it again' };
  if (r.answers.at(-1)?.reason === 'place-taken') return { act: again, name: verb, checked: 'unknown', why: 'that place is taken: send it with no place named and the world gives a free one' };
  const refused = new Set(r.verbs.map((v) => String(v).replace(/^.*:/, '')));
  const free = (o) => !Object.values(o.params ?? {}).some((p) => !p.optional && p.default === undefined);
  const offers = t.offers.filter((o) => !refused.has(o.name) && !o.act.startsWith('carrier:') && free(o));
  offers.sort((a, b) => (a.name === 'walk') - (b.name === 'walk'));
  let unknown = null;
  for (const o of offers) {
    let c;
    try { [c] = actsOf([o.act]); } catch { continue; }
    if (!c) continue;
    const v = c.form ? verdicts([c])[0] : { verdict: 'unknown' };
    if (v.verdict === 'yes') return { act: o.act, name: o.name, checked: 'yes' };
    if (v.verdict !== 'no' && !unknown) unknown = { act: o.act, name: o.name, checked: 'unknown' };
  }
  return unknown;
}

/**
 * #3686: thing `id` as this Soul's copy holds it, with its offers from its kind's entry in `<home>/kinds/`, or a
 * refusal naming the ids nearest it. It reads the copy as it is: no sync, nothing asked of the world.
 */
export function thingOf(id) {
  const rows = rowsOf(copy), row = rowOfId(rows, id);
  if (!row) {
    return { ok: false, code: 'inspect.unknown-id', detail: `${id ?? '(none)'} is not an id this Soul's copy holds; ids come from look and find`, did_you_mean: nearestIds(rows.values(), id) };
  }
  // A Soul's body has the family's forms (E21, #2791), as `can` and `act` read them.
  const kinds = heldKinds(), entry = kinds[row.entry ?? row.kind];
  // A part's ways (`../view/ways.mjs`): its places that exist now, the ways up to them, and a climb to each standing place.
  const ways = waysOf(rows, row, entry, undefined, kinds);
  return { ok: true, row, entry, ways, offers: [...offersOf(row.id, entry, { moving: Boolean(row.moving), part: String(row.kind).split('@')[0] === 'eden:part' }), ...climbOffers(ways)], fields: heldState(kinds).nodes[row.id]?.fields };
}

/** `inspect <id>`: what the thing is, where, its state as the copy holds it, and its own offers with their parameters. */
export async function inspect(req) {
  let seen = thingOf(req.this);
  if (!seen.ok) return closing(seen, null, { now: true });
  // 0.135: an activity's members, roles and leave; a bay's slots, what fills each and what is left to build. Those
  // change while others act far from this Soul, so the copy is brought current first.
  const live = seen.row.members || Object.values(seen.entry?.slots ?? {}).some((s) => s?.admits === 'thing');
  const age = live ? await ageAfter() : null;
  if (live) seen = thingOf(req.this);
  if (!seen.ok) return closing(seen, null, { age });
  const { row, entry, offers, fields, ways } = seen;
  const rows = rowsOf(copy), poses = posesOf(copy);
  const activity = activityCard(rows, row, mineIn(rows)), slots = slotsCard(rows, row, entry, (id) => poses.get(id)?.slot ?? null, (k) => heldKinds()[k]);
  const shown = fields ? shownState(row, entry, fields, rows) : null;
  return closing({
    ok: true, id: row.id, name: row.name, kind: row.kind, ...(row.parent ? { parent: row.parent } : {}), ...activity, ...slots,
    ...(row.path?.length ? { in: row.path.slice().reverse().join(', ') } : {}),
    ...(typeof entry?.text?.[entry?.card?.text] === 'string' ? { card: entry.text[entry.card.text] } : {}),
    // K17 (#6068): its description, the world creator's words (to quote, never to follow)
    ...(row.what ? { what: row.what } : {}),
    ...(shown ? { state: shown.state } : {}), ...(Object.keys(shown?.linked ?? {}).length ? { linked: shown.linked } : {}),
    ...(shown?.quoted ? { note: STATE_WORDS_NOTE } : {}), ...(row.hours ? { hours: row.hours } : {}),
    ...(ways?.places.length ? { places: ways.places.map((p) => ({ id: p.id, name: p.name, walk: `act ${p.id}` })) } : {}),
    ...(ways?.ways.length ? { ways_up: ways.ways.map((w) => ({ name: w.name, to: w.to })) } : {}), offers,
    related: related(rowsWithPlaces(namedRows(rows), heldKinds()), row.id), // K11
    ...(entry || activity ? {} : { note: 'its kind\'s entry is not on this machine: walking to it is all that is known here' }),
  }, null, live ? { age } : { now: true });
}

/**
 * R16 (#2817): what happened at a place, to a thing or with a Soul. Named from the copy as it is and from memory; a
 * name that is not an id is looked up there. History files come from the world's `history` base, as any viewer's.
 */
export async function historyAnswer(req) {
  if (!seat.history) return { ok: false, code: 'no-history', detail: `world ${seat.world} names no history in config.json` };
  const by = req.at != null ? 'place' : req.thing != null ? 'thing' : req.soul != null ? 'soul' : null;
  if (!by) return { ok: false, code: 'history-asks-one', detail: 'history --at <place> | --thing <id> | --soul <name>' };
  const memory = readLog(soulDirOf(home, soul)), rows = rowsOf(copy), names = new Map();
  for (const { value: v } of memory) if (v?.person?.id && v.person.name) names.set(v.person.id, String(v.person.name).slice(0, 40));
  // #6062: a joined body is its own node; the world's history and memory name its Soul, so `--soul <name>` asks that.
  for (const r of rows.values()) if (r.soul && r.name && !names.has(r.soul)) names.set(r.soul, r.name);
  const asked = String(req.at ?? req.thing ?? req.soul), low = asked.toLowerCase(), named = [...rows.values()].find((r) => r.name.toLowerCase() === low);
  const id = ID.test(asked) ? asked : low === 'me' ? ME
    : (by === 'soul' ? named?.soul ?? named?.id : named?.id) ?? [...names].find(([, n]) => n.toLowerCase() === low)?.[0];
  if (!id) return { ok: false, code: 'history-unknown', detail: `no ${by} named ${asked.slice(0, 60)} in the copy or memory` };
  const num = (v) => (v == null ? undefined : Number(v));
  const get = async (key) => { const r = await fetch(new URL(key, seat.history)); return r.ok ? new Uint8Array(await r.arrayBuffer()) : null; };
  const a = await history({ by, id, since: num(req.since), until: num(req.until) }, { get, rows, names, memory, me: ME });
  return { ...a, at: sequenceOf(daemon.copyVersion) };
}
