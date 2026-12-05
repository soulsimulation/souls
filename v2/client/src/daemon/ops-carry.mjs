// `carry`: a crew's carry of one load, step by step (part of the resident daemon, daemon.mjs, moved here by #6098).

import { posesOf, rowsOf, sequenceOf } from '../brief/copy.mjs';
import { metresFrom } from './reads.mjs';
import { byName, carryIntents, crewOffered, crewsIn, GO_MOST_MS, isCrew, NEAR_WORDS, nextStep, offerNear, openCrewOffers, placer } from '../carry/carry.mjs';
import { nameIn } from '../together/members.mjs';
import { busyIn, busyRefusal, crewLoad } from '../together/join.mjs';
import { activitiesServed } from '../pair/pair.mjs';
import { sendIntent, soulNamed } from './intents.mjs';

// The daemon's own names this file uses (daemon.mjs gives them once, before its first command): its constants and
// functions as they are, and through `daemon` the values it changes (shownVersion).
let ageAfter, closing, copy, groundIn, heldKinds, home, logged, ME, mineIn, NS, save, seat, seeGoals, soulsAround,
  state, daemon;
export function bind(d) {
  ({ ageAfter, closing, copy, groundIn, heldKinds, home, logged, ME, mineIn, NS, save, seat, seeGoals, soulsAround,
    state, daemon } = d);
}

/** 0.135 C, A: carrying together and building with parts (`../carry/carry.mjs`), each command's intents sent once as
 *  `act`'s are, in order; the answers arrive as events. Positions are read from the copy. `list` names the crews. */
export async function carry(req) {
  // The copy brought current first: each step reads where things are now (a daemon just started has no copy yet).
  let age = await ageAfter();
  for (const until = Date.now() + 10_000; !groundIn(rowsOf(copy)) && Date.now() < until;) { await new Promise((ok) => setTimeout(ok, 250)); age = await ageAfter(); }
  const rows = rowsOf(copy), all = [...rows.values()], kinds = heldKinds(), poses = posesOf(copy);
  const me = all.find((r) => r.soul === ME)?.id ?? null;
  const crews = crewsIn(rows), mine = mineIn(rows);
  seeGoals(rows); // #5377
  // A Soul named by its name (a body's name in the copy), as `together offer` takes it; `anyone` asks every Soul near.
  if (req.do === 'offer' && Array.isArray(req.to)) {
    if (req.to.length === 1 && NEAR_WORDS.has(String(req.to[0]).toLowerCase())) {
      const near = offerNear(soulsAround(rows, me ? metresFrom(rows, me, { placed: true }) : null));
      if (near.code) return closing({ ok: false, code: near.code, detail: near.detail }, null, { age });
      req = { ...req, to: near };
    } else {
      const to = req.to.map((w) => soulNamed(w, 'carry-names-a-soul', 'carry offer <name or body id> [...] | carry offer anyone')), bad = to.find((t) => t.code);
      if (bad) return closing({ ok: false, code: bad.code, detail: bad.detail }, null, { age });
      req = { ...req, to: to.map((t) => t.id) };
    }
  }
  // An offer accepted (or declined) by its offerer's name, or the newest open one with no word.
  if (req.kind !== 'part' && (req.do === 'accept' || req.do === 'decline')) {
    const o = crewOffered(req.crew, openCrewOffers(logged, rows, mine), (id) => nameIn(rows, id, []));
    if (o.code) return closing({ ok: false, code: o.code, detail: o.detail }, null, { age });
    req = { ...req, crew: o.crew };
  }
  // Who is in each crew: its members as the world's node holds them in the copy (0.135), front and back first.
  const ends = (crew) => ['front', 'back'].map((end) => rows.get(crew)?.members?.find((m) => m.role.endsWith(`:${end}`))?.body);
  if (req.do === 'list') {
    return closing({ ok: true, crews: crews.map((c) => ({ ...c, with: (rows.get(c.id)?.members ?? []).map((m) => ({ name: nameIn(rows, m.body, mine), role: m.role.replace(/^[^:]*:/, ''), body: m.body })), started: Boolean(rows.get(c.id)?.started) })) }, null, { age });
  }
  // #5375: `carry open` while this Soul is in an activity already opens nothing.
  if (req.do === 'open' && busyIn(rows, mine)) { const r = busyRefusal(busyIn(rows, mine)); return closing({ ok: false, code: r.code, detail: r.detail }, null, { age }); }
  // A thing named by its name ("rack frame 1"), as look and find show it, is that thing's id.
  const named = byName(req, rows);
  if (named.code) return closing({ ok: false, code: named.code, detail: named.detail }, null, { age });
  req = named;
  const kindOf = (id) => rows.get(id)?.entry ?? rows.get(id)?.kind;
  const at = placer(rows, (id) => poses.get(id)?.slot ?? null, (r) => kinds[r?.entry ?? r?.kind]);
  // Where a crew's load is now: between its front and its back (it is carried at their middle), else where the copy
  // places its load or its node (a lifted crew's node is placed by the carry's samples only once it moves).
  const crewMiddle = (crew) => {
    const both = ends(crew).map((b) => (b ? at(b) : null));
    if (both.every(Boolean)) return [(both[0].pos[0] + both[1].pos[0]) / 2, (both[0].pos[2] + both[1].pos[2]) / 2];
    const load = all.find((r) => r.parent === crew), p = load ? at(load.id) : rows.has(crew) ? at(crew) : null;
    return p ? [p.pos[0], p.pos[2]] : null;
  };
  const ground = groundIn(rows);
  // The parts in a node's slots, and the part a crew holds: a carry into a bay's slot is checked against the rest.
  const seated = (id) => all.filter((r) => r.parent === id && poses.get(r.id)?.slot != null).map((r) => ({ id: r.id, slot: poses.get(r.id).slot }));
  const heldBy = (crew) => all.find((r) => r.parent === crew && !r.soul)?.id ?? null;
  // A crew's front and back and where they stand: a carry into a slot lines up on the slot's axis nearest their line.
  const crewEnds = (crew) => { const ids = ends(crew), p = ids.map((b) => (b ? at(b) : null)); return p.every(Boolean) ? { ids, at: p.map((x) => [x.pos[0], x.pos[2]]) } : null; };
  // A loading spot (carry/spot.mjs): the crew's ends and size, and the things on the open ground that may fill a bay.
  const crewSize = (crew) => rows.get(crew)?.members?.length;
  const loose = () => all.filter((r) => r.parent === ground && !r.soul && !isCrew(r.kind) && !/:(place|humanoid|body)$/.test(String(r.kind ?? '').split('@')[0])).map((r) => r.id);
  // What a part is seated in (its parent): `carry grip <part> back --out <m>` stands outside it.
  const parentOf = (id) => rows.get(id)?.parent ?? null;
  const crewBodies = (crew) => (rows.get(crew)?.members ?? []).map((m) => m.body);
  const intents = carryIntents(req, { ns: NS, ground, kinds, me, placeOf: at, kindOf, parentOf, crewMiddle, crewEnds, crewSize, crewBodies, loose, seated, heldBy, served: activitiesServed(home, seat.world) });
  if (intents.code) return closing({ ok: false, code: intents.code, detail: intents.detail }, null, { age });
  // #5501: where `carry to` would step the crew clear first, from the copy, sending nothing (`clearNext`).
  if (req.plan) return closing({ ok: true, via: intents.via ?? null, where: req.where, ...(req.slot !== undefined ? { slot: req.slot } : {}) }, null, { age });
  // `--go <time>`: sent at the moment the crew's leader named, so every carrier sets off together. Carriers that set off
  // a second apart (each its own command, on a busy machine) drift past the world's 1 m stretch and the carry breaks off.
  let late = 0;
  if (req.go !== undefined) {
    const wait = Number(req.go) - Date.now();
    if (!Number.isFinite(wait) || wait > GO_MOST_MS) return closing({ ok: false, code: 'carry-go', detail: `--go names a moment at most ${GO_MOST_MS / 1000} s from now: hh:mm:ss (UTC), an ISO time or Unix ms` }, null, { age });
    if (wait > 0) await new Promise((ok) => setTimeout(ok, wait));
    late = Math.max(0, Date.now() - Number(req.go));
  }
  const basis = daemon.shownVersion ?? state.cursor;
  // An offer makes the crew's node: the crews already in the copy, so the command can name the new one once it is done.
  // #5377: a load an open crew is for already (its `load`, #5412), or that a crew holds, gets no second crew: two
  // Souls who both read the same wanted step would each lead one, and the second could never take its part.
  // Checked again when its goal is named (`carry open`'s last step): both walked to the load at once, and the first
  // to name its goal keeps it; the other's open then leaves the crew it made (`openSteps`).
  if (req.kind !== 'part' && (req.do === 'open' || req.do === 'goal') && req.load) {
    // the slot this goal names, by its number in the bay's entry; a crew that holds a load is past its claim
    const slotNo = req.do === 'goal' ? Object.keys(kinds[kindOf(req.into)]?.slots ?? {}).indexOf(req.slot) + 1 : 0;
    const childrenUnder = (id) => [...rows.values()].some((c) => c.parent === id && !c.soul);
    const holder = rows.get(rows.get(req.load)?.parent), other = isCrew(holder?.kind) ? holder : [...rows.values()].find((r) => r.id !== req.crew && isCrew(r.kind) && r.members?.length && !childrenUnder(r.id)
      && ((r.load ? r.load === req.load : r.goal && crewLoad(rows, r, { at, entryOf: (x) => (x ? kinds[x.entry ?? x.kind] : null) })?.id === req.load) || (r.goal && r.goal.bay === req.into && r.goal.slot === slotNo)));
    if (other) {
      const whose = `${nameIn(rows, other.members?.[0]?.body, mine)}'s crew (${other.id})`;
      return closing({ ok: false, code: 'carry-load-claimed', detail: other === holder ? `${whose} holds it: \`look\` for another` : `${whose} is for it already`, ...(other === holder ? {} : { next: `join it: \`join ${other.id}\`` }) }, null, { age });
    }
  }
  const before = req.do === 'offer' || req.do === 'open' ? crews.map((c) => c.id) : null;
  const sent = intents.map((i) => ({ verb: i.verb, ...sendIntent([i.verb], { target: i.target, params: i.params, basis }) }));
  const walked = intents.find((i) => /:walk$/.test(i.verb));
  // #5375: the load a crew was opened for (`carry open`), for its opener's take once every hand is in.
  if (req.kind === 'part' && req.do === 'put' && state.opened?.[req.crew] !== undefined) { delete state.opened[req.crew]; save(); }
  if (req.do === 'goal') {
    state.opened = Object.fromEntries([...Object.entries(state.opened ?? {}), [req.crew, req.load ?? null]].slice(-8));
    // #5377: the goal this Soul named, kept here too: the world's crew has none after a set-down on the way, and the
    // take that follows still says where its load goes.
    state.goals = Object.fromEntries([...Object.entries(state.goals ?? {}), [req.crew, { bay: req.into, slot: req.slot }]].slice(-8));
    save();
  }
  // What to do next, plainly; the command drops it when the step is refused. With the crew's goal (#5373), each step's
  // one command toward it (#5375).
  const g = rows.get(req.crew)?.goal, slotName = g ? Object.keys(kinds[kindOf(g.bay)]?.slots ?? {})[g.slot - 1] : null;
  const kept = !g && state.goals?.[req.crew]?.bay && rows.has(state.goals[req.crew].bay) ? state.goals[req.crew] : null;
  const goal = slotName && (req.do !== 'to' || req.where === g.bay) ? { bay: g.bay, slot: slotName } : kept && (req.do !== 'to' || req.where === kept.bay) ? kept : null;
  // #5377: a clear point kept from this crew's blocked carry is for its next walk only
  const via = state.vias?.[req.crew] ?? null;
  if (via && req.do === 'to') { delete state.vias[req.crew]; save(); }
  const next = nextStep(req, { load: rows.get(req.load ?? req.part)?.name ?? null, goal, via });
  return closing({ ok: true, sequence: sent.at(-1).sequence, sent, basis: sequenceOf(basis), ...(req.crew ? { crew: req.crew } : {}), ...(before ? { before } : {}), ...(walked ? { to: walked.params[1].filter((_, k) => k !== 1).map((v) => Math.round(v / 1000) / 1000) } : {}), ...(late > 50 ? { late_ms: late } : {}), ...(next ? { next } : {}), ...(intents.bay ? { bay: intents.bay } : {}), ...(intents.then ? { then: intents.then, via: intents.via, ...(intents.clear ? { clear: intents.clear } : {}) } : {}) }, null, { now: true });
}
