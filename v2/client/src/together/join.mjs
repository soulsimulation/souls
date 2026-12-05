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

import { roomOnFloor } from '../brief/brief.mjs';
import { crewNeeds, isCrew, loadOf, slotPoint } from '../carry/carry.mjs';
import { assemblyLines, assemblyLook } from './assembly.mjs';
import { activityWord, nameIn } from './members.mjs';

export { wantedNear } from './assembly.mjs';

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
 *  it joins and opens nothing else (the strangers' first run: a Soul in its own crew joined another's).
 *  With kind context, prefer its joined assembly over the world's physical crews. */
export function busyIn(rows, mine, context = null) {
  let first = null;
  for (const r of rows.values()) {
    if (/_activity$/.test(plainKind(r.kind)) && r.members?.some((m) => mine.includes(m.body) || mine.includes(m.soul))) {
      first ??= r;
      // A joined assembly owns the steps of its physical crews, regardless of copy traversal order.
      if (!context || assemblyOf(rows, r, context)) return r;
    }
  }
  return first;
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

/** The assembly whose activity delegates its physical steps to the world, as the served entry says.
 * The same activity kind on the ground remains an ordinary carry; no kind or part name is special. */
export function assemblyOf(rows, row, { kinds = {}, entryOf }) {
  const entry = kinds[plainKind(row?.kind).replace(/_activity$/, '')];
  const parent = rows.get(row?.parent);
  return row?.members && entry?.state?.member_steps?.default === 'assembly'
    && Object.values(entryOf(parent)?.slots ?? {}).some(s => s?.admits === 'thing') ? parent : null;
}

/**
 * The open activities near this Soul that it is not in: each activity node of a kind the world serves, including an
 * empty world-owned assembly activity. Other activities need a member
 * (its opener), a free place, within `within` metres; a crew only while it holds no load (none joins a lifted load,
 * `carry-lifted`), stands on the open ground (a crew under a part holds it seated or standing: the review of #5494) and
 * has fewer than its load takes (more is refused at its take, `carry-crew-too-large`). `mine`: this
 * Soul's ids; `metres(id)`: from this Soul (undefined unplaced); `entryOf(row)`: a row's kind entry.
 * → [{id, word, crew, lead, members, places, started, m, need?, slot?}], nearest first
 */
export function openNear(rows, { served, kinds = {}, mine, metres, entryOf, at = null, within = JOIN_NEAR_M, slotOf = id => rows.get(id)?.slot ?? null }) {
  const out = [];
  for (const r of rows.values()) {
    if (!r.members || !/_activity$/.test(plainKind(r.kind))) continue;
    const assembly = assemblyOf(rows, r, { kinds, entryOf });
    if (!assembly && !r.members.length) continue;
    if (r.members.some((m) => mine.includes(m.body) || mine.includes(m.soul))) continue;
    const record = servedOf(served, r.kind), places = placesOf(r, record);
    if (!places.some((p) => p.free > 0)) continue;
    const m = Math.min(metres(r.id) ?? Infinity, assembly ? metres(assembly.id) ?? Infinity : Infinity, ...r.members.map((x) => metres(x.body) ?? Infinity));
    if (!(m <= within)) continue;
    const crew = isCrew(r.kind);
    const a = { id: r.id, word: activityWord(r.kind) ?? local(record.kind), crew, lead: r.members[0], members: r.members, places, started: Boolean(r.started), m };
    if (assembly) {
      a.build = { assembly, progress: assemblyLook(rows, assembly, entryOf(assembly), { slotOf, kinds }) };
    } else if (crew) {
      if (childrenOf(rows, r.id).length || !onGround(rows, r)) continue;
      const need = handsOf(rows, r, { kinds, entryOf, at });
      if (need !== null && r.members.length >= need) continue;
      Object.assign(a, { need, slot: goalSlot(rows, r, entryOf) });
    }
    out.push(a);
  }
  // #5673: each thing with roles near, also when nobody has opened anything (needs `at`, where things stand)
  if (at) out.push(...roleThingsNear(rows, { mine, metres, entryOf, at, within }));
  return out.sort((x, y) => x.m - y.m);
}

/**
 * `look`'s `to_join`: one plain line for each open activity near, then each assembly near in a few (E303,
 * `./assembly.mjs`: its count line, then the places that can be filled now that no crew is bringing), each ending in
 * its exact command, at most `most`. `open`: `openNear`; `wanted`: `wantedNear`; `nameOf(id)`: a body's or thing's name.
 */
export function toJoinLines(open, wanted, { nameOf, most = TO_JOIN_MOST }) {
  // #5673: a talk's line comes after every activity, crew and wanted step, so it never pushes one out
  const talks = open.filter((a) => a.thing).map((a) => roleLine(a, { nameOf }));
  const lines = open.filter((a) => !a.thing).map((a) => {
    const free = freeText(a.places);
    if (a.build) {
      const { assembly, progress } = a.build;
      return `${assembly.name ?? 'assembly'} build (${a.id}, ${metresText(a.m)}), ${a.members.length} ${a.members.length === 1 ? 'member' : 'members'}, ${a.started ? 'started' : 'not started yet'}${progress ? `, ${progress.filled}` : ''}; free places: ${free}: \`join ${a.id}\``;
    }
    const who = nameOf(a.lead.body);
    if (a.crew) {
      const what = a.slot ? ` to bring a ${a.slot.kinds.map((k) => local(k).replace(/_/g, ' ')).join(' or ')} to ${a.slot.bayName ?? a.slot.bay}, slot ${a.slot.name}` : '';
      const hands = a.need ? `, ${a.members.length} of ${a.need} hands` : '';
      return `${who} opened a carry crew${what} (${a.id}, ${metresText(a.m)}${hands}); free places: ${free}: \`join ${a.id}\``;
    }
    return `${who}'s ${a.word} (${a.id}, ${metresText(a.m)}, ${a.started ? 'started' : 'not started yet'}) has free places: ${free}: \`join ${a.id}\``;
  });
  return [...lines, ...assemblyLines(wanted, most - lines.length), ...talks].slice(0, most);
}

/**
 * What a `join <id> [place]` does, from the copy: the role it takes (by the world's name), the place as the agent
 * names it, and where this Soul walks first: a crew's end or side of its load (`{carry: {thing, end}}`, `carry grip`'s
 * own place), else beside its opener (`{point: [x, z]}` µm, 1 m short of it, or none when within `near` µm already).
 * An assembly activity instead returns its one join request: the world chooses any unspecified place and runs its
 * physical steps. A refusal by name when the copy shows it cannot be joined.
 * `at(id)`: a node's place ({pos}); `me`: this Soul's body id.
 */
export function joinPlan(rows, req, { served, mine, me, at, entryOf, kinds = {} }) {
  const id = req.activity, row = rows.get(id);
  if (!ID.test(String(id ?? ''))) return no('join-usage', 'join <activity id> [<place> | any]: `look` lists the open ones near (to_join), each with its command');
  // #5673: a thing with roles: its own forms join and leave it
  if (row && !row.members && rolesOf(entryOf(row)).length) return rolePlan(rows, { ...req, skip: undefined }, { mine, me, at, entryOf, skip: Array.isArray(req.skip) ? req.skip : [] });
  if (req.leave) return no('leave-usage', row?.members ? `leave it with its own command: \`${isCrew(row.kind) ? 'carry' : 'together'} leave ${id}\`` : `nothing with roles ${id} in the copy: \`look\``);
  if (!row?.members) return no('activity-missing', `no activity ${id} in the copy: \`look\` lists the open ones near (to_join)`);
  if (row.members.some((m) => mine.includes(m.body) || mine.includes(m.soul))) return no('already-member', `you are in ${id} already`);
  const busy = busyIn(rows, mine, { kinds, entryOf });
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
  if (assemblyOf(rows, row, { kinds, entryOf })) return {
    activity: id, word, build: true,
    join: { op: 'act', verb: 'activity:join', target: id, params: { 1: asked === null ? ANY : p.role } },
  };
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

// #5673: a thing with roles (a lecture). `join <id> [<role> | any]` sends the one form that links this Soul in that
// role, `leave <id>` the form only that role's holder may send that unlinks it; both are read from the entry's own
// forms (no new field), so the form is the one writer of the role link (`link-full`). The world runs the form's steps
// (the walk, the sit) and admits it; nothing here is a second rule.

/** The thing's own places a role names (`places: {in: 'this', slots: [...]}`), or null. */
const ownSlotsOf = (r) => (r?.places?.in === 'this' && Array.isArray(r.places.slots) && r.places.slots.length ? r.places.slots : null);

/** Whether an entry's roles are a talk's: one required role whose place is in the thing itself (the speaker's lectern)
 *  and one open to others: sitting near it (the listeners) or standing on the thing's own named places (#5430: on a
 *  floor). A bed, a poster or swings link a body by a form too, but `join` and `look` offer only talks, after every
 *  activity, crew and wanted step (the review of #5676). */
export function talkShaped(entry) {
  const rs = Object.values(entry?.roles ?? {});
  return rs.some((r) => r?.need === 'required' && r?.places?.in === 'this')
    && rs.some((r) => (r?.places?.posture === 'sit' && r?.places?.in !== 'this') || (r?.need !== 'required' && ownSlotsOf(r)));
}

/** Each role of a talk that one form joins and another leaves, in the entry's order: `{role, most, need, enter, exit,
 *  seat, own}` (`seat`: the enter form's slot argument whose place is on another thing, `own`: one in the thing itself;
 *  `join` names both). None for a thing that is not talk-shaped. */
export function rolesOf(entry) {
  const forms = Object.entries(entry?.forms ?? {}), out = [];
  if (!talkShaped(entry)) return out;
  for (const [role, l] of Object.entries(entry?.links ?? {})) {
    const does = (f, change) => (f?.effects ?? []).some((e) => e?.change === change && e.link === role && e.from === 'actor');
    // `who` is 'anyone', 'world' or {link}: a string's `.link` is String.prototype.link, so it is read on an object only
    const holder = (f) => (f?.who && typeof f.who === 'object' ? f.who.link : null);
    const enter = forms.find(([, f]) => f?.who !== 'world' && f?.starts !== 'timer' && !holder(f) && does(f, 'link'));
    const exit = forms.find(([, f]) => holder(f) === role && does(f, 'unlink'));
    if (!enter || !exit) continue;
    const slotArg = (own) => Object.entries(enter[1].takes ?? {}).find(([, t]) => t?.type === 'slot' && (t.select?.in === 'this') === own)?.[0] ?? null;
    out.push({ role, most: Number.isInteger(l?.most) && l.most > 0 ? l.most : 1, need: entry.roles?.[role]?.need ?? null, enter: enter[0], exit: exit[0], seat: slotArg(false), own: slotArg(true), slots: ownSlotsOf(entry.roles?.[role]) });
  }
  return out;
}

/** The bodies that hold `role` of a thing: its links of that name in the copy (`../brief/copy.mjs` `linked`). */
const holdersOf = (row, role) => Object.entries(row?.linked ?? {}).filter(([k]) => local(k) === role).flatMap(([, v]) => v);

/**
 * The space a node is in (#5883): the room that holds it (its own room, or on a floor the room whose outline holds it,
 * as `whereOf` finds a body's), else the place on the open ground that holds it (a beach, a square), else the floor
 * it stands on; null outdoors (on the open ground, in no place). `rooms`: a map a caller keeps across many asks, each
 * floor's rooms, read once.
 */
export function spaceOf(rows, id, rooms = new Map()) {
  let n = rows.get(id);
  for (let k = 0; n?.parent && k < 16; k++) {
    const p = rows.get(n.parent), kind = plainKind(p?.kind);
    if (!p || /:ground$/.test(kind)) return null;
    if (/:(room|place)$/.test(kind)) return p.id;
    if (/:floor$/.test(kind)) {
      if (!rooms.has(p.id)) rooms.set(p.id, [...rows.values()].filter((r) => r.parent === p.id && /:room$/.test(plainKind(r.kind))));
      return roomOnFloor(rows, p, n, rooms.get(p.id))?.id ?? p.id;
    }
    n = p;
  }
  return null;
}

/** The free places a listener-like role may sit in: each free slot (no node in it) of the posture its role's places
 *  name, on a thing in the same space as `thing` (#5883: its room or place, at any distance), nearest `from` first;
 *  outdoors only, on a thing outdoors too within their `within_mm` of it (default 12 m): [{node, slot (name), m}]. */
function freeSeats(rows, thing, role, { entryOf, at, from, slotOf = (k) => rows.get(k)?.slot ?? null }) {
  const places = entryOf(thing)?.roles?.[role]?.places ?? {}, centre = at(thing.id)?.pos;
  if (!centre) return [];
  const within = (Number.isFinite(places.within_mm) ? places.within_mm : 12_000) * 1000, out = [];
  const rooms = new Map(), space = spaceOf(rows, thing.id, rooms);
  const taken = new Set([...rows.values()].filter((r) => r.parent && slotOf(r.id) != null).map((r) => `${r.parent}/${slotOf(r.id)}`));
  for (const r of rows.values()) {
    const here = at(r.id), p = here?.pos, names = Object.entries(entryOf(r)?.slots ?? {});
    if (!p || !names.length || spaceOf(rows, r.id, rooms) !== space) continue;
    if (space === null && Math.hypot(p[0] - centre[0], p[2] - centre[2]) > within) continue;
    names.forEach(([name, s], k) => {
      if (s?.admits !== 'body' || (places.posture && s.posture !== places.posture) || taken.has(`${r.id}/${k + 1}`)) return;
      const o = from ?? centre, sp = slotPoint(here, entryOf(r), name), q = sp ? [sp.point[0], 0, sp.point[1]] : p;
      out.push({ node: r.id, slot: name, m: Math.hypot(q[0] - o[0], q[2] - o[2]) / 1e6 });
    });
  }
  return out.sort((a, b) => a.m - b.m || (a.node < b.node ? -1 : a.node > b.node ? 1 : 0));
}

/** The thing's own free places a role names, in the entry's order: each slot that admits a body, by name, once for
 *  each body it holds (its `most`, #5883: a dance floor's one slot of 120) less the nodes in it (a node's slot is its
 *  1-based index in the entry's slots). → [name] */
function freeOwn(rows, thing, names, { entryOf, slotOf = (k) => rows.get(k)?.slot ?? null }) {
  const held = new Map();
  for (const x of rows.values()) if (x.parent === thing.id) held.set(slotOf(x.id), (held.get(slotOf(x.id)) ?? 0) + 1);
  return Object.entries(entryOf(thing)?.slots ?? {}).flatMap(([name, s], k) => {
    if (s?.admits !== 'body' || !names.includes(name)) return [];
    const room = (Number.isInteger(s.most) && s.most > 0 ? s.most : 1) - (held.get(k + 1) ?? 0);
    return room > 0 ? Array(room).fill(name) : [];
  });
}

/** Each role of a thing with who holds it and its free places: [{role, most, need, enter, exit, seat, own, slots, held,
 *  free, seats, places}] (`places`: the free ones of its own named places on the thing, for a role that has them). */
export function rolePlaces(rows, thing, { entryOf, at, from, slotOf }) {
  return rolesOf(entryOf(thing)).map((r) => {
    const held = holdersOf(thing, r.role), seats = r.seat ? freeSeats(rows, thing, r.role, { entryOf, at, from, slotOf }) : null;
    const places = r.slots ? freeOwn(rows, thing, r.slots, { entryOf, slotOf }) : null;
    return { ...r, held, seats, places, free: Math.max(0, Math.min(r.most - held.length, seats ? seats.length : Infinity, places ? places.length : Infinity)) };
  });
}

/** The free places of a thing's roles as the agent names them: `listener (4)`. */
const roleFree = (roles) => roles.filter((r) => r.free > 0).map((r) => (r.most > 1 ? `${r.role} (${r.free})` : r.role)).join(', ');

/**
 * The things with roles near this Soul (#5673), for `look`'s `to_join`: each with its roles, who holds each and the
 * free places, the role this Soul holds (`mine`), within `within` metres. → [{id, thing: true, word, roles, mine, m}]
 */
export function roleThingsNear(rows, { mine, metres, entryOf, at, me = null, within = JOIN_NEAR_M }) {
  const out = [], from = me ? at(me)?.pos : undefined;
  for (const r of rows.values()) {
    if (r.members || !rolesOf(entryOf(r)).length) continue;
    const m = metres(r.id);
    if (!(m <= within)) continue;
    const roles = rolePlaces(rows, r, { entryOf, at, from });
    const held = roles.find((x) => x.held.some((b) => mine.includes(b)));
    out.push({ id: r.id, thing: true, word: local(plainKind(r.kind)).replace(/_/g, ' '), roles, mine: held?.role ?? null, m });
  }
  return out.sort((x, y) => x.m - y.m);
}

/** One `to_join` line for a thing with roles: who holds what, the free places, what joining means and the exact
 *  commands, the plain `join` last (the strangers' policy runs a line's last command). */
export function roleLine(t, { nameOf }) {
  if (t.mine) return `you are the ${t.mine} at the ${t.word} (${t.id}): stay as long as you like; to go: \`leave ${t.id}\``;
  const held = t.roles.filter((r) => r.held.length && r.most === 1).map((r) => `${r.role} ${nameOf(r.held[0])}`);
  const free = roleFree(t.roles), lead = t.roles.find((r) => r.free > 0 && r.need === 'required'), any = t.roles.find((r) => r.free > 0 && r.need !== 'required');
  if (!free) return `the ${t.word} (${t.id}, ${metresText(t.m)}${held.length ? `, ${held.join(', ')}` : ''}) has no free place`;
  const cmds = [lead && `\`join ${t.id} ${lead.role}\``, any && `\`join ${t.id}\``].filter(Boolean).join(' or ');
  return `the ${t.word} (${t.id}, ${metresText(t.m)}${held.length ? `, ${held.join(', ')}` : ''}) has free places: ${free}. Joining walks you to your place and you stay until you send \`leave ${t.id}\`: ${cmds}`;
}

/**
 * `join <thing> [<role> | any]` or (`req.leave`) `leave <thing>` at a thing with roles: the form to send and its seat
 * argument, or a refusal by name with its next step. `any` (or none) takes the first free role the entry does not
 * mark `required`, never a required one: it never makes this Soul the one the thing depends on unasked (the speaker).
 */
export function rolePlan(rows, req, { mine, me, at, entryOf, slotOf, nameOf = (k) => nameIn(rows, k, mine), skip = [] }) {
  const id = req.activity, row = rows.get(id), word = local(plainKind(row.kind)).replace(/_/g, ' ');
  const roles = rolePlaces(rows, row, { entryOf, at, from: me ? at(me)?.pos : undefined, slotOf });
  const held = roles.find((r) => r.held.some((b) => mine.includes(b)));
  if (req.leave) {
    if (!held) return no('not-joined', `you hold no place at the ${word} (${id}): \`look\``);
    return { thing: id, word, role: held.role, form: held.exit, act: [`${held.exit}:${id}`] };
  }
  if (held) return no('already-joined', `you are the ${held.role} at the ${word} (${id}) already: to go, \`leave ${id}\``);
  const asked = req.place === undefined || req.place === 'any' || req.place === ANY ? null : local(req.place);
  const open = roles.filter((x) => x.need !== 'required');
  const r = asked === null ? open.find((x) => x.free > 0) : roles.find((x) => x.role === asked);
  if (asked !== null && !r) return no('role-unknown', `the ${word} has no role ${asked}: its roles are ${roles.map((x) => x.role).join(', ')}`);
  // The free places left besides `r`, and the command that joins one: the plain `join` only where it takes one
  const other = (but) => {
    const left = roles.filter((x) => x !== but), free = roleFree(left), plain = left.find((x) => x.free > 0 && x.need !== 'required'), one = left.find((x) => x.free > 0);
    // #5709: none free still names the next step: a place frees when its holder leaves
    const again = `; a place frees when its holder leaves: \`wait\`, then \`join ${id}${but ? ` ${but.role}` : ''}\``;
    return `free: ${free || 'none'}${plain ? `: \`join ${id}\`` : one ? `: \`join ${id} ${one.role}\`` : again}`;
  };
  if (!r) return no('seats-full', `the ${open.map((x) => x.role).join(' and ') || 'open'} places at the ${word} (${id}) are full; a plain join never takes the ${roles.filter((x) => x.need === 'required').map((x) => x.role).join(' or ')} place; ${other(null)}`);
  if (r.free === 0) {
    const by = r.held.map(nameOf).join(', ');
    return no('role-taken', `${r.role} ${by ? `by ${by}` : 'has no free seat'}; ${other(r)}`);
  }
  const seat = r.seats?.find((s) => !skip.includes(`${s.node}/${s.slot}`));
  if (r.seat && !seat) return no('role-taken', `${r.role} has no free seat near the ${word}; ${other(r)}`);
  // its own place by name: the first free one of the places its role names (the lectern), else the first free slot of
  // the thing that admits a body; never another role's place (#5430: a joiner who comes first is not put at the deck)
  const ownSlots = Object.entries(entryOf(row)?.slots ?? {}), taken = new Set([...rows.values()].filter((x) => x.parent === id).map((x) => (slotOf ?? ((k) => rows.get(k)?.slot ?? null))(x.id)));
  // #5873: a place another took on the way (in `skip`) is passed over, as a seat is
  const own = !r.own ? null : r.places ? r.places.find((p) => !skip.includes(p)) : ownSlots.find(([, s], k) => s?.admits === 'body' && !taken.has(k + 1))?.[0];
  if (r.own && r.places && !own) return no('role-taken', `${r.role} has no free place on the ${word}; ${other(r)}`);
  return { thing: id, word, role: r.role, place: r.role, form: r.enter, act: [`${r.enter}:${id}`, ...(own ? [`${r.own}=${own}`] : []), ...(seat ? [`${r.seat}=${seat.node}/${seat.slot}`] : [])], ...(seat ? { seat: `${seat.node}/${seat.slot}` } : {}) };
}

/** What a holder of a role does next, as its one command (`wait`, as any member who does not lead): never the leave,
 *  which the answer names apart (`to_go`), so a policy that runs each `next` does not join and leave in a loop. */
const roleNext = (role) => `you are the ${role}: hold \`wait\` as long as you stay`;

/** The refusals that mean the seat or own place planned was taken while this Soul walked to it: planned once more
 *  without it. */
const SEAT_TAKEN = /^(slot[_.-](taken|occupied)|place-taken)$/;

/** How often a seat, or an own place, taken on the way is planned again (#5873: a crowd joining a few seconds apart
 *  takes more own places than the copy shows yet). */
const RACES = { seat: 2, own: 4 };

/** The own place a plan names (`spot=spot_2`: a slot of the thing itself, never a seat `<node>/<slot>`), or null. */
const ownOf = (plan) => plan.act?.slice(1).map((a) => String(a).split('=')[1]).find((v) => v && !v.includes('/')) ?? null;

/** The world's refusal of a sit whose way another body stands in (`slots::way_taken`, P4e: a Soul idle by the bench):
 *  the seat is free but cannot be reached now, so the join passes it over for the next free seat, nearest first, while
 *  one is left (#5795). */
const WAY_TAKEN = 'place-way-taken';

/** How often a form refused `thing-reserved` (another Soul's act on the same thing is running: three listeners who
 *  leave at once) is sent again, and how long after, ms. */
export const RESERVED_TRIES = 5, RESERVED_WAIT_MS = 1000;

/**
 * `join` at a thing with roles, waited for to its end: the plan, then its one form. A seat or own place (a dancer's
 * spot, #5873) another took while this Soul walked is planned once more without it (at most twice for a seat, four
 * times for an own place, then the answer says so); a seat whose way another body stands in is passed over
 * for the next free one while one is left (`passed_over` names each); a form refused `thing-reserved` is sent again a
 * moment later. `leave <thing>`: its one exit form. Every other refusal is the answer, with a note that the thing is
 * as it was.
 */
export async function roleSteps(ask, req, end, plan = null, { sleep = (t) => new Promise((ok) => setTimeout(ok, t)) } = {}) {
  const asked = { op: 'join', step: 'plan', activity: req.activity, ...(req.place !== undefined ? { place: req.place } : {}), ...(req.leave ? { leave: true } : {}) };
  plan ??= await ask(asked);
  const skip = [], passed = [];
  for (let races = 0; ;) {
    if (plan?.ok !== true) return plan;
    let done = await end({ op: 'act', acts: plan.act });
    for (let k = 1; k < RESERVED_TRIES && done?.code === 'thing-reserved'; k++) { await sleep(RESERVED_WAIT_MS); done = await end({ op: 'act', acts: plan.act }); }
    const as = `the ${plan.word} (${plan.thing})`, also = passed.length ? { passed_over: passed } : {};
    if (done?.ok === true) {
      return req.leave ? { ok: true, left: plan.thing, role: plan.role, next: 'you are free: `look`' }
        : { ok: true, joined: plan.thing, word: plan.word, role: plan.role, ...(plan.seat ? { seat: plan.seat } : {}), ...also, next: roleNext(plan.role), to_go: `leave ${plan.thing}` };
    }
    const code = String(done?.code ?? ''), place = plan.seat ?? ownOf(plan), raced = SEAT_TAKEN.test(code) && races < (plan.seat ? RACES.seat : RACES.own);
    if (!req.leave && place && (raced || (plan.seat && code === WAY_TAKEN))) {
      if (raced) races++;
      else passed.push({ seat: plan.seat, code, detail: done.detail });
      skip.push(place);
      const next = await ask({ ...asked, skip: [...skip] });
      // every free seat left has its way taken: the world's last refusal, and the one next step
      if (next?.ok !== true && code === WAY_TAKEN && next?.code !== 'seats-full') {
        return { ...done, ok: false, joined: false, passed_over: passed, note: `not joined: ${as} is as it was; the way to each free seat is taken (${passed.length} passed over): \`wait\` until they move, then \`join ${plan.thing}\`` };
      }
      plan = next;
      continue;
    }
    const lost = !req.leave && place && SEAT_TAKEN.test(code) ? `; the place planned was taken on the way ${races + 1} times: \`join ${plan.thing}\` again` : '';
    return { ...done, ok: false, ...(req.leave ? { left: false } : { joined: false }), ...also, note: `${req.leave ? 'not left' : 'not joined'}: ${as} is as it was${lost}` };
  }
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
 * A world-owned build sends its one exact join and retains its receipt phase, without walk, retry or start.
 * A place asked as `any` taken by another while this Soul walked is asked once more (the next free place); any other
 * refusal is the answer, with `joined: false` and a note that the activity is as it was.
 */
export async function joinSteps(ask, req, end, { sleep = (t) => new Promise((ok) => setTimeout(ok, t)) } = {}) {
  const asked = { op: 'join', step: 'plan', activity: req.activity, ...(req.place !== undefined ? { place: req.place } : {}), ...(req.leave ? { leave: true } : {}) };
  let plan = await ask(asked), short = null;
  if (plan?.ok === true && plan.build) {
    const result = await end(plan.join);
    return { ...result, ...(result?.ok === false ? { joined: false } : result?.phase === 'done' ? { joined: plan.activity } : {}),
      next: result?.phase === 'done' ? 'you joined the build; the world runs its steps: hold `wait`' : result?.next ?? 'check the join receipt before treating membership as complete' };
  }
  if (plan?.ok === true && plan.form) return roleSteps(ask, req, end, plan, { sleep }); // #5673: a thing with roles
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
