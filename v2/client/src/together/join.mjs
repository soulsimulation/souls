// Joining what is open near (#5375, T5 of #5269): `look`'s `to_join`, `join <id> [place|any]` and `carry open <load>
// --to <bay> <slot>`. Facts only, from the copy's rows (`../brief/copy.mjs`), the activities the world serves
// (`souls-activities/1`: each kind's roles and how many places each has) and the kind entries held here; each line
// ends in the exact command that does it. The world decides every admission (`v2/docs/intents.md`, `activity:join`);
// nothing here is a second rule.
//
//   join <activity id> [<place> | any]   walks this Soul to its place and joins there, in one call: a crew's place is
//                                        its end or side of the load (`carry grip`), any other activity's is beside
//                                        its opener (the world walks a member to its stand). A place by its plain
//                                        name (`back`, `side`), or `any` (or none): the first free in the kind's order.
//                                        The join that fills the last required place starts the activity.
//   carry open <load> --to <bay> <slot>  walks to the load's front, opens a crew there (proposed, nobody asked: anyone
//                                        near joins it), joins it at the front and names its goal, the bay's slot
//
// After joining, a member who does not lead (only the first member, its opener, leads) holds `wait` until it is done;
// the opener's every answer and event says its one next command.

import { crewNeeds, isCrew, loadOf } from '../carry/carry.mjs';
import { activityWord, nameIn } from './members.mjs';

/** The world's name for "the first free place" (`replica::activity::ANY`). */
export const ANY = 'souls:any';
const ID = /^[0-9a-f]{32}-\d+$/;
const local = (v) => String(v ?? '').replace(/^[^:]*:/, '');
const plainKind = (k) => String(k ?? '').split('@')[0];
const metresText = (m) => `${m < 10 ? Math.round(m * 10) / 10 : Math.round(m)} m`;
const no = (code, detail) => ({ code, detail });
/** How far an open activity or a wanted step may be for `to_join` to list it, metres. */
export const JOIN_NEAR_M = 40;
/** The most lines `to_join` shows. */
export const TO_JOIN_MOST = 4;

/** The activity (a `<kind>_activity` node, not a conversation or a give) this Soul is in already, or null: while in one
 *  it joins and opens nothing else (the strangers' first run: a Soul in its own crew joined another's). */
export function busyIn(rows, mine) {
  for (const r of rows.values()) {
    if (/_activity$/.test(plainKind(r.kind)) && r.members?.some((m) => mine.includes(m.body) || mine.includes(m.soul))) return r;
  }
  return null;
}
/** The refusal of a join or an open while this Soul is in `row`. */
export const busyRefusal = (row) => no('join-already-in', `you are in ${activityWord(row.kind) ?? local(row.kind)} (${row.id}): finish it, or leave it first (${isCrew(row.kind) ? 'carry' : 'together'} leave ${row.id})`);

/** The served record of an activity row's kind (`mars:carry_activity` is the record of `mars:carry`), or null. */
export function servedOf(served, kind) {
  const entry = plainKind(kind).replace(/_activity$/, '');
  return (Array.isArray(served?.activities) ? served.activities : []).find((a) => a?.kind === entry && Array.isArray(a.roles)) ?? null;
}

/** Each role of an activity with its free places: [{role, place (plain), most, free}], in the kind's order. */
export function placesOf(row, record) {
  return (record?.roles ?? []).filter((r) => typeof r?.role === 'string').map((r) => {
    const most = Number.isInteger(r.most) && r.most > 0 ? r.most : 1;
    const held = (row.members ?? []).filter((m) => m.role === r.role).length;
    return { role: r.role, place: local(r.role), most, free: Math.max(0, most - held) };
  });
}

/** The free places as the agent names them: `back, side (4)`. */
export const freeText = (places) => places.filter((p) => p.free > 0).map((p) => (p.most > 1 ? `${p.place} (${p.free})` : p.place)).join(', ');

/** Whether a crew stands on the open ground, where `carry open` and `carry offer` put it; a crew under a part holds
 *  that part where it is (in its bay, standing). */
const onGround = (rows, crew) => /:ground$/.test(plainKind(rows.get(crew.parent)?.kind));
/** The things the copy holds directly under a node (a crew's load). */
const childrenOf = (rows, id) => [...rows.values()].filter((r) => r.parent === id && !r.soul);

/** How many carry the part a crew is for: its load's entry, else the part kinds its goal slot takes, else (`at`
 *  given) the load its opener stands at (`crewLoad`: a crew set down has no goal any more); null if unknown. */
function handsOf(rows, crew, { kinds, entryOf, at = null }) {
  const held = childrenOf(rows, crew.id)[0];
  if (held) return crewNeeds(entryOf(held));
  const slot = goalSlot(rows, crew, entryOf);
  const each = (slot?.kinds ?? []).map((k) => kinds[plainKind(k)]).filter(Boolean).map(crewNeeds);
  if (each.length) return Math.max(...each);
  const load = at && crewLoad(rows, crew, { at, entryOf });
  return load ? crewNeeds(entryOf(rows.get(load.id))) : null;
}

/** A crew's goal slot: `{bay, n, name, kinds}` from its goal (#5373) and the bay's entry, or null. */
function goalSlot(rows, crew, entryOf) {
  const g = crew.goal, bay = g && rows.get(g.bay);
  const names = Object.keys(entryOf(bay)?.slots ?? {}), name = names[(g?.slot ?? 0) - 1];
  return name ? { bay: bay.id, bayName: bay.name, n: g.slot, name, kinds: entryOf(bay).slots[name].kinds ?? [] } : null;
}

/**
 * The open activities near this Soul that it is not in: each activity node of a kind the world serves, with a member
 * (its opener), a free place, within `within` metres; a crew only while it holds no load (none joins a lifted load,
 * `carry-lifted`), stands on the open ground (a crew under a part holds it seated or standing: the review of #5494) and
 * has fewer than its load takes (more is refused at its take, `carry-crew-too-large`). `mine`: this
 * Soul's ids; `metres(id)`: from this Soul (undefined unplaced); `entryOf(row)`: a row's kind entry.
 * → [{id, word, crew, lead, members, places, started, m, need?, slot?}], nearest first
 */
export function openNear(rows, { served, kinds = {}, mine, metres, entryOf, at = null, within = JOIN_NEAR_M }) {
  const out = [];
  for (const r of rows.values()) {
    if (!r.members?.length || !/_activity$/.test(plainKind(r.kind))) continue;
    if (r.members.some((m) => mine.includes(m.body) || mine.includes(m.soul))) continue;
    const record = servedOf(served, r.kind), places = placesOf(r, record);
    if (!places.some((p) => p.free > 0)) continue;
    const m = Math.min(metres(r.id) ?? Infinity, ...r.members.map((x) => metres(x.body) ?? Infinity));
    if (!(m <= within)) continue;
    const crew = isCrew(r.kind);
    const a = { id: r.id, word: activityWord(r.kind) ?? local(record.kind), crew, lead: r.members[0], members: r.members, places, started: Boolean(r.started), m };
    if (crew) {
      if (childrenOf(rows, r.id).length || !onGround(rows, r)) continue;
      const need = handsOf(rows, r, { kinds, entryOf, at });
      if (need !== null && r.members.length >= need) continue;
      Object.assign(a, { need, slot: goalSlot(rows, r, entryOf) });
    }
    out.push(a);
  }
  return out.sort((x, y) => x.m - y.m);
}

/**
 * The slots near this Soul that want a part now, each with a loose part that fits: an empty slot of a structure
 * (`../together/members.mjs` `slotsCard`'s `can_seat: now`, the world's own check, else with no such statement in the
 * copy the first empty slot), no crew bringing it, and the nearest part of a kind it takes that is not in this bay, a
 * bay of its kind or a crew, nor the load an open crew is for (`claimed`, `crewLoad`'s ids). One per structure.
 * `cards`: [{row, card, entry}] of the structures near (slotsCard each).
 * → [{bay, slot, takes, hands, part, m, pm}]
 */
export function wantedNear(rows, cards, { metres, entryOf, kinds = {}, claimed = new Set(), within = JOIN_NEAR_M }) {
  const out = [];
  for (const { row, card, entry } of cards) {
    const m = metres(row.id);
    if (!card?.slots || !(m <= within)) continue;
    const stated = card.slots.some((s) => s.can_seat || s.waits_on);
    const s = card.slots.find((x) => x.empty && !x.bringing && (stated ? x.can_seat === 'now' : true));
    if (!s) continue;
    const takes = new Set((entry.slots[s.slot]?.kinds ?? []).map(plainKind));
    const parts = [...rows.values()].filter((r) => takes.has(plainKind(r.entry ?? r.kind)) && r.parent !== row.id && !isCrew(rows.get(r.parent)?.kind) && !claimed.has(r.id)
      && plainKind(rows.get(r.parent)?.entry ?? rows.get(r.parent)?.kind) !== plainKind(row.entry ?? row.kind))
      .map((r) => ({ r, pm: metres(r.id) })).filter((x) => x.pm <= within).sort((a, b) => a.pm - b.pm);
    if (!parts.length) continue;
    const part = parts[0].r;
    out.push({ bay: row, slot: s.slot, takes: s.takes ?? local(part.kind).replace(/_/g, ' '), hands: crewNeeds(entryOf(part) ?? kinds[plainKind(part.kind)]), part, m, pm: parts[0].pm });
  }
  return out.sort((a, b) => a.m - b.m);
}

/**
 * `look`'s `to_join`: one plain line for each open activity near and each wanted step, each ending in its exact
 * command. `open`: `openNear`; `wanted`: `wantedNear`; `nameOf(id)`: a body's or thing's name.
 */
export function toJoinLines(open, wanted, { nameOf, most = TO_JOIN_MOST }) {
  const lines = open.map((a) => {
    const who = nameOf(a.lead.body), free = freeText(a.places);
    if (a.crew) {
      const what = a.slot ? ` to bring a ${a.slot.kinds.map((k) => local(k).replace(/_/g, ' ')).join(' or ')} to ${a.slot.bayName ?? a.slot.bay}, slot ${a.slot.name}` : '';
      const hands = a.need ? `, ${a.members.length} of ${a.need} hands` : '';
      return `${who} opened a carry crew${what} (${a.id}, ${metresText(a.m)}${hands}); free places: ${free}: \`join ${a.id}\``;
    }
    return `${who}'s ${a.word} (${a.id}, ${metresText(a.m)}, ${a.started ? 'started' : 'not started yet'}) has free places: ${free}: \`join ${a.id}\``;
  });
  for (const w of wanted) {
    lines.push(`${w.bay.name ?? 'a structure'} (${w.bay.id}, ${metresText(w.m)}) slot ${w.slot} wants a ${w.takes}, ${w.hands} hands, and can be seated now; `
      + `${w.part.name ?? 'a part'} (${w.part.id}, ${metresText(w.pm)}) fits it: \`carry open ${w.part.id} --to ${w.bay.id} ${w.slot}\``);
  }
  return lines.slice(0, most);
}

/**
 * What a `join <id> [place]` does, from the copy: the role it takes (by the world's name), the place as the agent
 * names it, and where this Soul walks first: a crew's end or side of its load (`{carry: {thing, end}}`, `carry grip`'s
 * own place), else beside its opener (`{point: [x, z]}` µm, 1 m short of it, or none when within `near` µm already).
 * A refusal by name (the world's own codes where it would answer the same) when the copy shows it cannot be joined.
 * `at(id)`: a node's place ({pos}); `me`: this Soul's body id.
 */
export function joinPlan(rows, req, { served, mine, me, at, entryOf, kinds = {} }) {
  const id = req.activity, row = rows.get(id);
  if (!ID.test(String(id ?? ''))) return no('join-usage', 'join <activity id> [<place> | any]: `look` lists the open ones near (to_join), each with its command');
  if (!row?.members) return no('activity-missing', `no activity ${id} in the copy: \`look\` lists the open ones near (to_join)`);
  if (row.members.some((m) => mine.includes(m.body) || mine.includes(m.soul))) return no('already-member', `you are in ${id} already`);
  const busy = busyIn(rows, mine);
  if (busy) return busyRefusal(busy);
  const record = servedOf(served, row.kind), places = placesOf(row, record), word = activityWord(row.kind) ?? local(row.kind);
  if (!places.length) return no('join-not-served', `the world serves no places for ${word}: \`together kinds\``);
  const asked = req.place === undefined || req.place === 'any' || req.place === ANY ? null : local(req.place);
  const p = asked === null ? places.find((x) => x.free > 0) : places.find((x) => x.place === asked);
  if (asked !== null && !p) return no('role-unknown', `${word} has no place ${asked}: its places are ${places.map((x) => x.place).join(', ')}`);
  if (!p) return no('activity-full', `${word} (${id}) has no free place`);
  if (p.free === 0) {
    const by = row.members.filter((m) => m.role === p.role).map((m) => nameIn(rows, m.body, mine)).join(', ');
    return no('role-taken', `${p.place} by ${by}; free: ${freeText(places) || 'none'}`);
  }
  const crew = isCrew(row.kind), out = { activity: id, word, role: p.role, place: p.place, crew };
  if (crew) {
    if (childrenOf(rows, id).length) return no('carry-lifted', `${id} holds its load: nobody joins a lifted load; join it at a set-down`);
    if (!onGround(rows, row)) return no('carry-holding', `${id} holds a part where it stands: it wants no more hands`);
    // More hands than its load takes are refused at the take (`carry-crew-too-large`): none is added here.
    const need = handsOf(rows, row, { kinds, entryOf, at });
    if (need !== null && row.members.length >= need) return no('carry-crew-full', `${id} has the ${need} hands its load takes: \`look\` for another`);
    const load = crewLoad(rows, row, { at, entryOf, kinds });
    const sides = row.members.filter((m) => local(m.role) === 'side').length;
    const end = p.place === 'side' ? `side${sides + 1}` : p.place;
    if (load && /^(front|back|side[1-4])$/.test(end)) return { ...out, load: load.id, walk: { carry: { thing: load.id, end } } };
  }
  const lead = at(row.members[0].body), mine0 = me && at(me);
  if (!lead || !mine0) return { ...out, walk: null };
  const d = [lead.pos[0] - mine0.pos[0], lead.pos[2] - mine0.pos[2]], dist = Math.hypot(...d);
  const near = Number.isFinite(record?.near_m) ? record.near_m * 1_000_000 : 2_000_000;
  if (dist <= near) return { ...out, walk: null };
  const k = (dist - 1_000_000) / dist;
  return { ...out, walk: { point: [mine0.pos[0] + d[0] * k, mine0.pos[2] + d[1] * k] } };
}

/**
 * The load a crew that holds nothing yet is for: the load its node names (#5412's field), else among the things near its opener (6 m) a part its goal slot takes
 * (#5373's goal), else any thing that is carried (`loadOf` of its entry), the one whose middle is nearest the opener
 * (who stands at its front). Null when none.
 */
export function crewLoad(rows, crew, { at, entryOf }) {
  // #5377: the load the world writes on the crew (#5412's field, from its goal) is the one; two frames stacked on one
  // stand are the same distance from the opener, so the nearest is a guess
  if (crew.load && rows.has(crew.load) && !isCrew(rows.get(rows.get(crew.load).parent)?.kind)) return { id: crew.load, d: 0 };
  const lead = crew.members?.[0] && at(crew.members[0].body);
  if (!lead) return null;
  const slot = goalSlot(rows, crew, entryOf), takes = slot ? new Set(slot.kinds.map(plainKind)) : null;
  let best = null;
  for (const r of rows.values()) {
    if (r.soul || isCrew(rows.get(r.parent)?.kind) || (takes ? !takes.has(plainKind(r.entry ?? r.kind)) : !loadOf(entryOf(r)))) continue;
    if (slot && r.parent === slot.bay) continue;
    const p = at(r.id), d = p ? Math.hypot(p.pos[0] - lead.pos[0], p.pos[2] - lead.pos[2]) : Infinity;
    if (d <= 6_000_000 && (!best || d < best.d)) best = { id: r.id, d };
  }
  return best;
}

/** The kind's roles that must be filled before it starts (an entry's `need: required`), by the world's names. */
export function requiredRoles(entry, ns) {
  return Object.entries(entry?.roles ?? {}).filter(([n, v]) => n !== 'now' && v?.need === 'required').map(([n]) => (n.includes(':') ? n : `${ns}:${n}`));
}

/** Whether this join leaves every required role held, the activity not started: the joiner then starts it. */
export function fillsLast(row, required) {
  return Boolean(row?.members) && !row.started && required.length > 0 && required.every((r) => row.members.some((m) => m.role === r));
}

/** What a member does next, plainly, as one command (#5375): one who does not lead holds `wait` until it is done. */
export const HOLD_WAIT = 'you are in it and do not lead it: hold `wait` until it is done';

/**
 * The one command a member event (`wait`'s joined, started, left, ended) leaves for this Soul (#5375), or null: an
 * activity it is in but does not lead (it is not the first member), `wait`; one that is over, `look`; a crew it leads
 * that holds nothing yet, `wait` until its hands are in and it has started, then the take of the load it opened it for
 * (`opened(crew)`, the load `carry open` named). Once the crew holds its load each step's answer says the next.
 */
export function memberNext(rows, id, what, { mine, opened = () => null, entryOf, kinds = {} }) {
  const row = rows.get(id);
  // Over: `look`, unless this Soul is in another activity still (its events say what to do there).
  if (!row?.members) return (what === 'ended' || what === 'expired') && !busyIn(rows, mine) ? 'it is over: `look`' : null;
  const k = row.members.findIndex((m) => mine.includes(m.body) || mine.includes(m.soul));
  if (k < 0) return null;
  if (k > 0) return HOLD_WAIT;
  // A crew that holds its load, or holds a part where it stands (seated: its node is under the part), has no take.
  if (!isCrew(row.kind) || childrenOf(rows, id).length || !onGround(rows, row)) return null;
  const need = handsOf(rows, row, { kinds, entryOf }), load = opened(id);
  if (!row.started || (need !== null && row.members.length < need)) {
    return `you lead it, ${row.members.length} of ${need ?? 2} hands in: hold \`wait\` until they join`;
  }
  return load && rows.has(load) ? `every hand is in: take it: \`part take ${id} ${load}\`` : null;
}

/**
 * `join`'s steps, each waited for to its end (`end(request)`: the daemon's answer once its intent ended, as `act
 * --wait`'s): the plan, the walk to the place, the join, and the start when this join fills the last required place.
 * A place asked as `any` taken by another while this Soul walked is asked once more (the next free place); any other
 * refusal is the answer, with `joined: false` and a note that the activity is as it was.
 */
export async function joinSteps(ask, req, end, { sleep = (t) => new Promise((ok) => setTimeout(ok, t)) } = {}) {
  const asked = { op: 'join', step: 'plan', activity: req.activity, ...(req.place !== undefined ? { place: req.place } : {}) };
  let plan = await ask(asked), short = null;
  for (let tries = 0; ; tries++) {
    if (plan?.ok !== true) return plan;
    const as = `${plan.word} (${plan.activity})`;
    if (plan.walk) {
      const w = await end(plan.walk.carry ? { op: 'carry', do: 'grip', thing: plan.walk.carry.thing, end: plan.walk.carry.end }
        : { op: 'act', acts: [`walk:${(plan.walk.point[0] / 1e6).toFixed(2)},${(plan.walk.point[1] / 1e6).toFixed(2)}`] });
      // A walk that ended short of its place (a crowd, `walk.stopped-short`) still joins: the world checks the
      // distance itself (`together.too-far`). Any other refusal (refused before it moved) joins nothing.
      if (w?.ok !== true && !/^walk\.stopped-short$|^move\.held-off/.test(String(w?.code ?? ''))) return { ...w, ok: false, joined: false, note: `could not walk to the ${plan.place} place: not joined, and ${as} is as it was` };
      if (w?.ok !== true) short = w.code;
    }
    const j = await end({ op: 'join', step: 'take', activity: plan.activity, role: plan.role });
    if (j?.ok === true) break;
    const any = req.place === undefined || req.place === 'any';
    if (tries === 0 && any && j?.code === 'role-taken') { plan = await ask({ ...asked, place: 'any' }); continue; }
    return { ...j, ok: false, joined: false, note: `not joined: ${as} is as it was` };
  }
  // #5377: joined from short of its end of a load (another walker or a box in the way): the take would be refused
  // `part.grip-out-of-reach` naming this Soul, which only it can mend, so it walks on to its end once the way may be clear
  for (let k = 0; short && plan.walk?.carry && k < 2; k++) {
    await sleep(1500);
    const w = await end({ op: 'carry', do: 'grip', thing: plan.walk.carry.thing, end: plan.walk.carry.end });
    if (w?.ok === true) short = null;
  }
  const s = await end({ op: 'join', step: 'start', activity: plan.activity });
  const started = s?.started === true || (s?.ok === true && s.sequence !== undefined);
  return {
    ok: true, joined: plan.activity, word: plan.word, place: plan.place,
    ...(started ? { started: true } : s?.ok === false ? { not_started: s.code ?? 'refused' } : {}),
    ...(short ? { walked: `${short}: joined from where the walk ended` } : {}),
    next: HOLD_WAIT,
  };
}

/**
 * `carry open <load> --to <bay> <slot>`'s steps, each waited for to its end: walk to the load's front (`carry grip`),
 * propose the crew on the open ground, join it at the front, name its goal. The crew is the one new in the copy since
 * the proposal with no member yet (two opened at once: each tried in turn). A goal refused (a filled slot, one that
 * takes another part) leaves the crew again, so nothing is left open, and says so.
 */
export async function openSteps(ask, req, end, { tries = 25, sleep = (t) => new Promise((ok) => setTimeout(ok, t)) } = {}) {
  const g = await end({ op: 'carry', do: 'grip', thing: req.load, end: 'front' });
  if (g?.ok !== true) return { ...g, ok: false, opened: false, note: 'could not walk to its front: nothing opened' };
  const p = await end({ op: 'carry', do: 'open', load: req.load });
  if (p?.ok !== true) return { ...p, ok: false, opened: false, note: 'nothing opened' };
  let fresh = [];
  for (let i = 0; i < tries && !fresh.length; i++) {
    const listed = await ask({ op: 'carry', do: 'list' });
    fresh = (listed?.crews ?? []).filter((c) => !(p.before ?? []).includes(c.id) && !(c.with ?? []).length).map((c) => c.id);
    if (!fresh.length) await sleep(200);
  }
  let crew = null, j = null;
  for (const c of fresh.sort().reverse()) {
    j = await end({ op: 'join', step: 'take', activity: c, role: 'front' });
    if (j?.ok === true) { crew = c; break; }
  }
  if (!crew) return { ...(j ?? {}), ok: false, opened: false, note: fresh.length ? 'the crew opened, but you could not join it at the front: it lapses by itself' : 'the crew is not in the copy yet: `carry list` names it' };
  const goal = await end({ op: 'carry', do: 'goal', crew, into: req.bay, slot: req.slot, load: req.load });
  if (goal?.ok !== true) {
    const left = await end({ op: 'carry', do: 'leave', crew });
    return { ...goal, ok: false, opened: false, crew, note: `the goal was refused: ${left?.ok === true ? 'you left the crew you opened, so nothing is left open' : `you could not leave the crew you opened (${left?.code ?? 'no answer'}): \`carry leave ${crew}\``}` };
  }
  return { ok: true, crew, load: req.load, goal: { bay: req.bay, slot: req.slot }, next: goal.next ?? `you lead it: hold \`wait\` until its hands have joined` };
}
