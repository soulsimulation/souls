// `converse`, `give` and `join`: doing things with other Souls (part of the resident daemon, daemon.mjs, moved here
// by #6098).

import { posesOf, rowsOf, sequenceOf } from '../brief/copy.mjs';
import { converseIntents, KIND_PLAIN, offerPlace } from '../converse/converse.mjs';
import { giveIntents, KIND as GIVE_KIND } from '../give/give.mjs';
import { activitiesIn, activityNamed, kindsListed, touchOf } from '../together/together.mjs';
import { placer } from '../carry/carry.mjs';
import { fillsLast, joinPlan, requiredRoles, servedOf } from '../together/join.mjs';
import { activitiesServed } from '../pair/pair.mjs';
import { ID, sendIntent, soulNamed } from './intents.mjs';

// The daemon's own names this file uses (daemon.mjs gives them once, before its first command): its constants and
// functions as they are, and through `daemon` the values it changes (shownVersion).
let ageAfter, ageNow, closing, copy, groundIn, heldKinds, home, logged, ME, mineIn, NS, seat, state, daemon;
export function bind(d) {
  ({ ageAfter, ageNow, closing, copy, groundIn, heldKinds, home, logged, ME, mineIn, NS, seat, state, daemon } = d);
}

/**
 * E26 (#3329): a conversation's intents (`../converse/converse.mjs`), each sent once as `act`'s are, in order; their
 * answers arrive as events. `list` names the conversations in the copy and those this Soul made private.
 */
export function converse(req) {
  state.conversations ??= {};
  if (req.do === 'list') {
    return closing({ ok: true }, (rows) => ({
      conversations: [...rows.values()].filter((r) => r.kind === KIND_PLAIN)
        .map((r) => ({ id: r.id, ...(state.conversations[r.id]?.private ? { private: true } : {}) })),
    }));
  }
  // The open ground, which takes the conversation as a child, else the node this Soul's body stands under (never
  // the seat it sits on: two Souls on a bench still talk).
  const place = offerPlace(rowsOf(copy), ME);
  if (req.do === 'start') {
    const to = soulNamed(req.with, 'converse-names-a-body', 'converse start <name or body id> "<text>"');
    if (to.code) return { ok: false, code: to.code, detail: to.detail };
    req = { ...req, with: to.id };
  }
  const intents = converseIntents(req, { ns: NS, place, privateOf: (id) => Boolean(state.conversations[id]?.private) });
  if (intents.code) return { ok: false, code: intents.code, detail: intents.detail };
  if (req.private && req.conversation) state.conversations[req.conversation] = { private: true };
  if (req.do === 'leave') delete state.conversations[req.conversation];
  const basis = daemon.shownVersion ?? state.cursor;
  const sent = intents.map((i) => ({ verb: i.verb, ...sendIntent([i.verb], { target: i.target, words: i.words, params: i.params, basis }) }));
  return closing({ ok: true, sent, basis: sequenceOf(basis) }, null, { now: true });
}

/** 0.133 R4: a give's intents (`../give/give.mjs`), sent once as `act`'s are; the answers arrive as events. The offer's
 *  node goes on the open ground, which admits activities (a floor or a room does not): where the two stand is the
 *  world's check at the accept. */
export async function give(req) {
  // The copy brought current first (a daemon just started has none yet): the offer goes on the ground it holds.
  await ageAfter();
  for (const until = Date.now() + 10_000; !groundIn(rowsOf(copy)) && Date.now() < until;) { await new Promise((ok) => setTimeout(ok, 250)); await ageAfter(); }
  const rows = [...rowsOf(copy).values()], kinds = heldKinds(), served = activitiesServed(home, seat.world), list = activitiesIn(served);
  const place = offerPlace(rows, ME);
  // 0.135: the activities this world serves, as it serves them, by the words `together offer` takes.
  if (req.do === 'kinds') {
    if (!served) return closing({ ok: false, code: 'together-not-served', detail: 'this world has served no list of its activities yet: `status`, then try again once the daemon has signed in' }, null, { now: true });
    return closing({ ok: true, activities: kindsListed(served) }, null, { now: true });
  }
  // The nearest thing of a kind in the copy, where an activity played at it is offered.
  const poses = posesOf(copy), at = placer(rowsOf(copy), (id) => poses.get(id)?.slot ?? null, (r) => kinds[r?.entry ?? r?.kind]);
  const mine = rows.find((r) => r.soul === ME)?.id, from = mine && at(mine)?.pos;
  const thingAt = (kind) => rows.filter((r) => String(r.entry ?? r.kind ?? '').split('@')[0] === kind)
    .map((r) => ({ id: r.id, d: from && at(r.id) ? Math.hypot(at(r.id).pos[0] - from[0], at(r.id).pos[2] - from[2]) : Infinity }))
    .sort((a, b) => a.d - b.d)[0]?.id ?? null;
  // A Soul named by its name (a body's name in the copy), not only by its body's id.
  if (req.do === 'offer' && req.to !== undefined) {
    const named = (w) => { const t = soulNamed(w, 'give-names-a-soul', req.touch !== undefined ? 'together offer <activity> <name or body id>' : 'give <thing id> --to <name or body id>'); return t.code ? t : t.id; };
    const to = Array.isArray(req.to) ? req.to.map(named) : named(req.to), bad = [to].flat().find((t) => t?.code);
    if (bad) return { ok: false, code: bad.code, detail: bad.detail, ...ageNow() };
    req = { ...req, to };
  }
  // An answer by the activity's word: the newest offer of it to this Soul.
  if (['accept', 'decline', 'leave'].includes(req.do) && req.offer !== undefined && !ID.test(String(req.offer))) {
    const named = activityNamed(list, req.offer), w = named?.word ?? String(req.offer).toLowerCase().replace(/_/g, '-');
    // A leave by word is of the newest activity of that kind in the copy (this Soul may have made it); an answer is of
    // the newest offer of it to this Soul, else, offered while this daemon was not running, the newest in the copy.
    const e = (req.do === 'leave' ? null : logged.findLast((x) => (x.kind === 'together' || x.kind === 'carry' || x.kind === 'give') && x.what === 'offered' && (x.touch === w || x.kind === w)))
      ?? (() => {
        // A leave is of the one this Soul is in, when the copy shows it a member of one (0.135).
        const of = named ? rows.filter((x) => x.kind === `${named.kind}_activity`) : [], mine = mineIn(rowsOf(copy));
        const r = (req.do === 'leave' && of.findLast((x) => x.members?.some((m) => mine.includes(m.body)))) || of.at(-1);
        return r ? { offer: r.id } : null;
      })();
    if (!e) return { ok: false, code: 'together-no-offer', detail: req.do === 'leave' ? `no ${w.slice(0, 40)} here: \`find activity\` lists the activities in the copy` : `no open offer of ${w.slice(0, 40)} to this Soul: \`wait\` shows each offer and its id`, ...ageNow() };
    req = { ...req, offer: e.offer };
  }
  // #4700: a withdraw by its word is of this Soul's own newest offer of it: the node of that kind its offer made (not
  // in the copy when it was sent), else the newest of that kind in the copy.
  if (req.do === 'withdraw' && req.offer !== undefined && !ID.test(String(req.offer))) {
    const w = String(req.offer).toLowerCase().replace(/_/g, '-');
    const kind = (activityNamed(list, w)?.pin ?? (w === 'give' ? GIVE_KIND : ''))?.split('@')[0];
    // An activity the world serves no entry for is known by its node's kind (`<ns>:<word>_activity`).
    const mine = (state.offersMade ?? []).findLast((o) => (kind ? o.kind === kind : touchOf(o.kind) === w));
    const of = rows.filter((r) => (kind ? r.kind === kind : touchOf(r.kind) === w));
    const r = of.filter((x) => mine && !mine.before.includes(x.id)).at(-1) ?? of.at(-1);
    if (!r) return { ok: false, code: 'together-no-offer', detail: `no offer of ${w.slice(0, 40)} of yours here: together withdraw <offer id>`, ...ageNow() };
    req = { ...req, offer: r.id };
  }
  const intents = giveIntents(req, { place, served, thingAt });
  if (intents.code) return { ok: false, code: intents.code, detail: intents.detail };
  const basis = daemon.shownVersion ?? state.cursor;
  // An offer's kind and the nodes of it the copy holds now, so a later withdraw by its word finds the node it made.
  const offered = intents.find((i) => i.verb === 'activity:offer')?.params?.[1];
  if (offered) {
    const kind = String(offered).split('@')[0];
    state.offersMade = [...(state.offersMade ?? []), { kind, before: rows.filter((r) => r.kind === kind).map((r) => r.id) }].slice(-8);
  }
  const sent = intents.map((i) => ({ verb: i.verb, ...sendIntent([i.verb], { target: i.target, params: i.params, basis }) }));
  // `sequence`: the command waits for its end, so a refused offer or accept (too far, already in one) is said.
  return closing({ ok: true, sequence: sent.at(-1).sequence, sent, basis: sequenceOf(basis) }, null, { now: true });
}

/**
 * #5375 (T5 of #5269): `join <activity> [place]`'s steps, each sent once and waited for by the command
 * (`../together/join.mjs` `joinSteps`): `plan` reads the copy for the place and where to walk; `take` sends
 * `activity:join` at that place (a plain name is the kind's role of that name); `start` sends `activity:start` when
 * this Soul's join filled the kind's last required place and it has not started, as an offer's accept starts it.
 */
export async function joinActivity(req) {
  const age = await ageAfter();
  const rows = rowsOf(copy), kinds = heldKinds(), served = activitiesServed(home, seat.world), poses = posesOf(copy), mine = mineIn(rows);
  const entryOf = (r) => (r ? kinds[r.entry ?? r.kind] : null), at = placer(rows, (id) => poses.get(id)?.slot ?? null, entryOf);
  const me = [...rows.values()].find((r) => r.soul === ME)?.id ?? null, row = rows.get(req.activity);
  const refused = (code, detail) => closing({ ok: false, code, detail }, null, { age });
  if (req.step === 'plan' || req.step === undefined) {
    const plan = joinPlan(rows, req, { served, mine, me, at, entryOf, kinds });
    return plan.code ? refused(plan.code, plan.detail) : closing({ ok: true, ...plan }, null, { age });
  }
  if (!row?.members) return refused('activity-missing', `no activity ${req.activity} in the copy: \`look\` lists the open ones near (to_join)`);
  const roles = servedOf(served, row.kind)?.roles?.map((r) => r.role) ?? [];
  const basis = daemon.shownVersion ?? state.cursor;
  if (req.step === 'take') {
    const role = String(req.role ?? '').includes(':') ? req.role : roles.find((r) => r.replace(/^[^:]*:/, '') === req.role);
    if (!role) return refused('role-unknown', `no place ${String(req.role).slice(0, 40)}: its places are ${roles.map((r) => r.replace(/^[^:]*:/, '')).join(', ')}`);
    const { sequence } = sendIntent(['activity:join'], { target: req.activity, params: { 1: role }, basis });
    return closing({ ok: true, sequence, basis: sequenceOf(basis) }, null, { now: true });
  }
  if (req.step === 'start') {
    const entryKind = String(row.kind).split('@')[0].replace(/_activity$/, '');
    if (!fillsLast(row, requiredRoles(kinds[entryKind], entryKind.split(':')[0]))) return closing({ ok: true, start: false, started: Boolean(row.started) }, null, { age });
    const { sequence } = sendIntent(['activity:start'], { target: req.activity, basis });
    return closing({ ok: true, sequence, basis: sequenceOf(basis) }, null, { now: true });
  }
  return refused('join-usage', 'join <activity id> [<place> | any]');
}
