// The strangers' conference case (#5380, #5269 T10): its world, what the run records of the public stream, its judge
// and what it keeps of a seat's refusals. Nothing here is a hint to a seat, and no word of a seat decides a verdict.
//
// The world is the conference rehearsal's furniture where it stands there (tools/playtest/conference/rehearse.mjs),
// with two differences. The lecture is the revision Eden ships, not the rehearsal's own. Each thing is named for what
// it is: the rehearsal's "presentation-lectern" and "audience-left" would tell a Soul who goes where.
//
// The record is the public stream's alone, in the order the stream's player played it. `{t: 'part'}` is one part: its
// log entries (`rowOf`) and what the player's nodes and links showed after it (`readingOf`). `{t: 'poll'}` is a reading
// made by the run's loop, with what the stream's pointer named then (`stream`). `{t: 'break'}` is anything that may
// have hidden something. It stops at the verdict, so the record that is saved is the one that was judged.
//
// The judge (`judgeConference`) works out every rule every time, each `met`, `not met` or `not shown`:
//   started   the lecture's `phase` was set to speaking by a form's entry of the speaker's own Soul, and a reading
//             shows that speaker linked as speaker, in the lectern's slot, with the phase speaking
//   together  one reading shows one speaker and two or more other Souls, each linked as a listener and in a sitting slot
//   stayed    the same speaker and the same two listeners, in their places, for STAY_US of world time with no break
//   ended     that speaker's link was removed by a form's entry of its own Soul, caused by its intent
//   free      the last two polls and all between them show every Soul on the ground, in no slot, holding nothing, with
//             no link but its body's own, in no activity or crew. At both polls the player had played the newest part
//             the stream's pointer names, in one generation, and the pointer had moved on in world time between them
//             (`currentEnd`; a still world's moves on every 100 ms: worldd/src/view_out, PUBLIC_QUIET_EVERY_US)
// A run that ends as a generation closes on its last part (one part in 240), with none yet in the next, is "not shown":
// that can make a real pass NO RESULT, and never anything else a pass.
// Where the end is not current, or anything was not read, what was not seen may have happened: `not met` is `not shown`.
// The first four must all hold of one speaker's link, from the entry that makes it to the entry that removes it. A
// listener's place is a sitting slot no farther from the lecture than the lecture's entry says
// (`roles.listener.places.within_mm`). The log names no form: a form's effect is a `souls:effect` entry at its thing,
// and `step_down` is the only form of the lecture that removes a speaker's link (`conferenceGoal` refuses any other).
// An activity's leave removes the link with no event, and the world's own removals are the world's: neither is the
// speaker stepping down. A missing reading, cause or actor is `not shown`, never a pass.
//
// Reported, never judged: the furthest step, activities and their members, each move of a Soul's body by the world,
// and each refusal. This cannot see anything kept from the public stream (a private activity or link).
import { existsSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { REPO_ROOT } from '../../../lib/paths.mjs';
import { exportFacts } from './world.mjs';
import { REPLICA_PKG } from './seat.mjs';
import { commandIn } from './strangers-policy.mjs';
import { hookOnce } from '../../observer/new-engine/stream.mjs';
import { unpackedClientSrc } from '../../../../v2/client/test/compat/pinned/source.mjs';

/** How long the same speaker and two listeners must stay, µs of world time. Set before any run. */
export const STAY_US = 30_000_000;
/** A body's recorded place this far (mm) from where its last record put it is a jump. Set before any run. */
export const JUMP_MM = 50;
/** A body that moved this far (mm) with no act of its own open moved for a reason not known. Set before any run. */
export const MOVED_MM = 10;
/** An act's last place may be recorded this long after its end, µs. */
export const ACT_SLACK_US = 100_000;
const MOVES_KEPT = 50;
const Q30 = 2 ** 30;

const plain = (k) => String(k ?? '').split('@')[0];
/** A name as the log has them (`namespace:name`, v2/docs/effects.md rule 10), without its pin. The record keeps no other
 *  text of the stream's: what is not shaped like one (a path, an address) is `other:name`. */
const named = (k) => (/^[a-z][a-z0-9_-]*:[a-z][a-z0-9_-]*$/.test(plain(k)) ? plain(k) : 'other:name');
const readJson = (path) => JSON.parse(readFileSync(join(REPO_ROOT, path), 'utf8'));

// ---- the world ----

const NAMES = { 'presentation-lectern': 'hall-lecture', 'question-stand': 'conference-question', 'audience-left': 'bench-1', 'audience-right': 'bench-2' };

/** The case's template, from the rehearsal's (`rehearsalTemplate(eden)`): Eden's own lecture revision, neutral names.
 *  The rehearsal's screen lecture (#5766) is placed as Eden's lecture, where it stands: the judge reads Eden's entry. */
export function conferenceTemplate(rehearsal) {
  const ops = rehearsal.batches.flatMap((b) => b.ops)
    .filter((o) => !(o.op === 'define' && ((o.def.name === 'core-hall_lecture' && o.def.version !== 1) || o.def.name === 'core-screen_lecture')))
    .map((o) => {
      if (o.op !== 'place') return o;
      if (!Object.hasOwn(NAMES, o.name)) throw new Error(`the rehearsal places ${o.name}, which this case has no name for`);
      return { ...o, name: NAMES[o.name], ...(/^core\/(hall|screen)_lecture@/.test(o.def) ? { def: 'core/hall_lecture@1' } : {}) };
    });
  return { ...rehearsal, name: 'Hall', description: 'A hall.', batches: [{ group: 'hall', ops }] };
}

/** The case's world: its template written into `dir` and exported with Eden's map. → the facts' path */
export async function conferenceFacts(dir, exporting = exportFacts) {
  const { rehearsalTemplate } = await import('../../conference/rehearse.mjs');
  const template = join(dir, 'conference.template.json');
  writeFileSync(template, JSON.stringify(conferenceTemplate(rehearsalTemplate(readJson('worlds/templates/eden-2026.json')))));
  return exporting(template, join(dir, 'template.facts.json'), 'content/worlds/eden/map.json');
}

/** What the judge reads by, from the entries themselves. Refuses a lecture whose speaker's link any form but
 *  `step_down` removes: the log names no form, so `ended` would not know which it was. */
export function conferenceGoal(lecture = readJson('content/kinds/hall/lecture.json'), seats = [readJson('content/kinds/seating/bench.json')]) {
  const removes = Object.entries(lecture.forms).filter(([, f]) => (f.effects ?? []).some((e) => (e.change === 'unlink' && e.link === 'speaker') || (e.change === 'remove' && e.what === 'this' && f.who !== 'world'))).map(([n]) => n);
  if (removes.length !== 1 || removes[0] !== 'step_down') throw new Error(`the speaker's link must be removed by step_down alone: ${removes.join(', ') || 'no form'}`);
  const ns = lecture.kind.split(':')[0], within = lecture.roles?.listener?.places?.within_mm;
  const lectern = Object.keys(lecture.slots).indexOf(lecture.roles?.speaker?.places?.slots?.[0]) + 1;
  if (!Number.isInteger(within) || lecture.roles.listener.places.posture !== 'sit' || !lectern) throw new Error('the lecture says no place for its speaker or its listeners');
  return {
    kind: lecture.kind, speaker: `${ns}:speaker`, listener: `${ns}:listener`, lectern,
    phase: lecture.state.phase.n, speaking: 'speaking', withinUm: within * 1000,
    // where each slot is (mm), for a thing whose node does not list its own (the page does the same)
    points: Object.fromEntries([lecture, ...seats].map((e) => [e.kind, Object.values(e.slots).map((s) => s.at_mm)])),
    // each seat kind's sitting slots, numbered from 1 in the entry's order (v2/docs/intents.md)
    sits: Object.fromEntries(seats.map((e) => [e.kind, Object.values(e.slots).flatMap((s, i) => (s.posture === 'sit' ? [i + 1] : []))])),
  };
}

// ---- what the public stream says ----

const num = (v) => (typeof v === 'bigint' ? Number(v) : v);
const isId = (v) => Array.isArray(v) && v.length === 2 && v[0] instanceof Uint8Array && v[0].length === 16 && ['number', 'bigint'].includes(typeof v[1]);
/** A node's, Soul's, link's or intent's id, as the client writes it (`<scope>-<counter>`); null when it is none. */
const idOf = (v) => (isId(v) ? `${Buffer.from(v[0]).toString('hex')}-${v[1]}` : null);
/** A page node id (`<scope>.<counter>`) as a client id. */
const clientId = (id) => (id == null ? null : String(id).replace(/\.(\d+)$/, '-$1'));
/** A Soul's id without its prefix (`soul-`, `s_`). */
export const soulKey = (s) => (s == null ? null : String(s).replace(/^(soul-|s_)/, ''));
const listOf = (v, what) => { if (v === undefined) return []; if (!Array.isArray(v)) throw new Error(`${what} is no list`); return v; };

const ACTS = { 'souls:move-started': [1, 1], 'souls:form-started': [2, 1], 'souls:move-ended': [1, -1], 'souls:form-ended': [2, -1] };
/** The world's own moves of a body (worldd/src/unstick.rs `entry`, `restarted`): the field that must name the body the
 *  entry is on. A step-aside's is field 3, the body moved; field 1 is the walker it was moved for. */
export const WORLD_MOVES = { 'souls:step-aside': { body: 3, from: 4, to: 5 }, 'souls:walk-out': { body: 1, from: 4, to: 5 }, 'souls:walked-out': { body: 1, to: 3 }, 'souls:restarted': { body: 1, from: 4, to: 5 } };
/** The ladder's other rungs: each says something of a walk, and none is a move by the world. */
const NOT_MOVES = ['souls:make-way', 'souls:shoulder-turn', 'souls:reroute', 'souls:order-ended'];
const KEPT_FIELDS = new Set([...Object.keys(ACTS), ...Object.keys(WORLD_MOVES)]);

const fieldValue = (v) => (isId(v) ? idOf(v) : Array.isArray(v) && v.length === 3 && v.every((x) => ['number', 'bigint'].includes(typeof x)) ? v.map(num) : null);

/** The pose a change or a leave gives a body: {node, at?, parent, slot, pos, vel?} in its frame, µm and µm/s, or null. */
function poseIn(m, at) {
  const of = (node, pose, more = {}) => {
    const frame = pose instanceof Map ? pose.get(1) : null, pos = pose instanceof Map ? pose.get(2) : null;
    if (!idOf(node) || !Array.isArray(frame) || !idOf(frame[0]) || !Array.isArray(pos)) throw new Error('a pose is not readable');
    return { node: idOf(node), at, parent: idOf(frame[0]), slot: frame.length > 1 ? num(frame[1]) : null, pos: pos.map(num), ...more };
  };
  switch (num(m.get(1))) {
    case 1: return m.has(5) ? of(m.get(2), m.get(4)) : null;
    case 3: return of(m.get(2), m.get(4));
    case 7: { const h = m.get(2); return of(h.get(1), h.get(5), { at: num(h.get(2)), vel: h.get(6).map(num) }); }
    default: return null;
  }
}

/** One public log entry (v2/docs/effects.md) as the judge reads it. Throws when it is not one. */
export function rowOf(e) {
  if (!(e instanceof Map) || !Number.isFinite(num(e.get(2)))) throw new Error('an entry with no time');
  const who = (m, kinds, id) => (m instanceof Map && kinds[num(m.get(1))] ? { by: kinds[num(m.get(1))], ...(id(num(m.get(1))) ? { id: idOf(m.get(2)) } : {}) } : null);
  const row = {
    at: num(e.get(2)), node: idOf(e.get(6)),
    cause: who(e.get(3), { 1: 'intent', 2: 'entry', 3: 'world' }, (k) => k === 1),
    actor: who(e.get(4), { 1: 'soul', 2: 'creator', 3: 'world' }, (k) => k < 3),
    links: [], unlinks: [], sets: [], poses: [], events: [],
  };
  for (const c of listOf(e.get(7), 'changes')) {
    if (!(c instanceof Map)) throw new Error('a change is no map');
    const kind = num(c.get(1));
    if (kind === 4 && typeof c.get(4) === 'string') row.sets.push({ node: idOf(c.get(2)), field: num(c.get(3)), to: named(c.get(4)) });
    if (kind === 5) row.links.push({ id: idOf(c.get(2)), type: named(c.get(3)), ends: listOf(c.get(4), 'ends').map(idOf) });
    if (kind === 6) row.unlinks.push(idOf(c.get(2)));
    const pose = poseIn(c, row.at);
    if (pose) row.poses.push(pose);
  }
  const t = e.get(9); // a body's change of parent: its leave names where it goes
  if (t instanceof Map && num(t.get(1)) === 1) row.poses.push(poseIn(new Map([[1, 3], [2, t.get(3)], [4, t.get(6)]]), row.at));
  for (const ev of listOf(e.get(8), 'events')) {
    const name = named(ev.get(1)), f = ev.get(2);
    row.events.push({ name, fields: KEPT_FIELDS.has(name) && f instanceof Map ? Object.fromEntries([...f].map(([k, v]) => [num(k), fieldValue(v)])) : {} });
  }
  return row;
}

/** Reads a stream part's bytes as its log entries (the page's own unpacking, `source/sound-record.ts`). */
export async function partReader() {
  const { decode } = await import(pathToFileURL(join(REPO_ROOT, 'apps/web/node_modules/cborg/cborg.js')).href);
  const { unpack } = await import(pathToFileURL(join(REPO_ROOT, 'apps/web/src/v2-engine/source/sound-record.ts')).href);
  return (bytes) => {
    const entries = decode(unpack(decode(bytes, { useMaps: true }).get(6)), { useMaps: true }).get(2);
    if (!Array.isArray(entries)) throw new Error('a part with no list of entries');
    return entries.map(rowOf);
  };
}

/**
 * Gives `seen` a copy of the bytes of each part the stream's player plays (`proto`: its `StreamPlayer.prototype`), once
 * it has played. The player gets the same arguments, and answers or throws the same, as without this. → undo
 */
export function tapPlays(proto, seen) {
  const was = {};
  for (const name of ['play', 'playDeferred']) {
    const real = was[name] = proto[name];
    proto[name] = function (...args) {
      const out = real.apply(this, args);
      try { seen(Uint8Array.from(args[0])); } catch { /* `seen` keeps its own faults; none reaches the player */ }
      return out;
    };
  }
  return () => Object.assign(proto, was);
}

/** Gives `seen` each message the stream's worker posts (`scope`: the worker's `self`), once the viewer has it. */
export function tapPosts(scope, seen) {
  const real = scope.postMessage;
  scope.postMessage = function (...args) {
    const out = real.apply(this, args);
    try { seen(args[0]); } catch { /* as in `tapPlays` */ }
    return out;
  };
}

/** Vector `v` turned by a node's `rot` ([w, x, y, z], 2^30 or any scale). */
function turned(rot = [Q30, 0, 0, 0], v) {
  const n = Math.hypot(...rot) || 1, [w, x, y, z] = rot.map((r) => r / n);
  const t = [2 * (y * v[2] - z * v[1]), 2 * (z * v[0] - x * v[2]), 2 * (x * v[1] - y * v[0])];
  return [v[0] + w * t[0] + y * t[2] - z * t[1], v[1] + w * t[1] + z * t[0] - x * t[2], v[2] + w * t[2] + x * t[1] - y * t[0]];
}
/** `pos` in the frame (`parent`, `slot`) as a place in the world, and `vel` turned with it, µm; null when a frame on
 *  the way, or the slot's point, is not in the copy. As the page places a body (`v2-engine/bridge.ts` `world`). */
function worldOf(nodes, points, parent, slot, pos, vel = null) {
  let p = pos, v = vel, at = parent, s = slot;
  for (let depth = 0; at != null; depth++) {
    const n = nodes.get(at);
    if (!n || depth > 32) return null;
    if (s != null) {
      const point = n.slots?.find((r) => r[0] === s)?.slice(1, 4) ?? points[plain(n.kind)]?.[s - 1];
      if (!point) return null;
      p = p.map((x, i) => x + point[i] * 1000);
    }
    p = turned(n.rot, p).map((x, i) => x + n.pos[i]);
    if (v) v = turned(n.rot, v);
    at = n.parent; s = n.slot;
  }
  return { place: p, vel: v };
}

/**
 * What a copy of the world shows: the lecture (its phase, who is linked to it), each Soul of `souls` (its body, where
 * that is, its links, how many things it holds) and each activity. `nodes`: the viewer's, by page id; `links(id)`: a
 * node's `[{type, end}]` by client id. What is not there to read is null.
 */
export function readingOf({ nodes, links }, goal, souls) {
  const all = [...nodes.values()], lectures = all.filter((n) => plain(n.kind) === goal.kind), l = lectures.length === 1 ? lectures[0] : null;
  const ends = (type) => [...new Set(links(clientId(l.id)).filter((x) => x.type === type).map((x) => x.end))];
  const at = l && worldOf(nodes, goal.points, l.parent, l.slot, l.pos)?.place;
  const body = (soul) => {
    const mine = all.filter((n) => soulKey(n.soul) === soul && plain(n.kind).startsWith('souls:body'));
    if (mine.length !== 1) return null;
    const [n] = mine, on = nodes.get(n.parent), has = links(clientId(n.id)), place = worldOf(nodes, goal.points, n.parent, n.slot, n.pos)?.place;
    return {
      id: clientId(n.id), parent: clientId(n.parent), on: on ? named(on.kind) : null, slot: n.slot ?? null,
      awayUm: at && place ? Math.round(Math.hypot(place[0] - at[0], place[2] - at[2])) : null,
      // a body always has its own link to its Soul: without it, its links were not read
      links: has.some((x) => x.type === 'souls:body-of') ? has.map((x) => named(x.type)).filter((t) => t !== 'souls:body-of') : null,
      holds: all.filter((x) => x.parent === n.id && plain(x.kind) !== 'souls:facet').length,
    };
  };
  return {
    lecture: l ? { id: clientId(l.id), phase: typeof l.fields?.[goal.phase] === 'string' ? named(l.fields[goal.phase]).split(':').pop() : null, speakers: ends(goal.speaker), listeners: ends(goal.listener) } : null,
    souls: Object.fromEntries(souls.map((s) => [s, body(s)])),
    activities: all.filter((n) => Array.isArray(n.crewMembers) || /_activity$/.test(plain(n.kind))).map((n) => ({
      id: clientId(n.id), kind: named(n.kind), started: n.fields?.[2] === 2,
      members: Array.isArray(n.crewMembers) ? n.crewMembers.map((m) => ({ role: named(m.role), body: clientId(m.body), soul: clientId(m.soul) })) : null,
    })),
  };
}

/**
 * Keeps the record. `played(bytes)`: a part the player played (`tapPlays`). `message(m)`: what the stream's worker
 * then posted, once the viewer's nodes hold it. `poll()`: a reading now. Nothing is kept before `begin()`. A posted
 * part that does not follow the last, or whose entries were not read, or a whole new copy, or an error, is a break.
 */
export function conferenceRecorder({ name, goal, souls, view, entriesOf }) {
  const record = { case: name, souls, rows: [] };
  let on = false, pending = [], next = null;
  // the last pointer posted, and the newest part played in its generation: the worker posts a pointer before it plays
  // its parts, posts nothing for a part it cannot read, and posts the last one again when it finds none
  let pointer = null, played = null;
  const reading = () => readingOf(view, goal, souls);
  const cut = (why) => { if (on) record.rows.push({ t: 'break', why }); };
  const placed = (p) => {
    const parent = p.parent.replace(/-(\d+)$/, '.$1'), w = worldOf(view.nodes, goal.points, parent, p.slot, p.pos, p.vel ?? null);
    // #5709: a sitting slot's place is its seat, not the floor its sitter's feet are on
    const sit = p.slot != null && !!goal.sits[plain(view.nodes.get(parent)?.kind)]?.includes(p.slot);
    return { node: p.node, at: p.at, frame: `${p.parent}/${p.slot ?? ''}`, place: w?.place ?? null, vel: w?.vel ?? null, ...(sit ? { sit } : {}) };
  };
  const message = (m) => {
    if (m.t === 'pointer') {
      const { generation = null, newest, newestTo, quietUntil, anchorWorld, asleep = false } = m.p;
      // each generation's parts are numbered from 0; the player crosses to the next only from the state it starts at
      if (pointer && pointer.generation !== generation) { played = null; next = 0; }
      pointer = { generation, newest: newest ?? null, world: anchorWorld ?? null, through: Math.max(newestTo ?? -Infinity, quietUntil ?? -Infinity), asleep };
      if (!Number.isFinite(pointer.through)) pointer.through = null;
      return;
    }
    if (m.t === 'error' || m.t === 'format') { cut('error'); return; }
    if (m.t !== 'part' && m.t !== 'snapshot') return;
    const parts = pending;
    pending = [];
    if (m.t === 'snapshot') { next = null; played = null; cut('a whole new copy'); return; }
    const { number, from, to } = m.p;
    if (!Number.isInteger(number) || (next !== null && number !== next)) cut('a missing part');
    next = number + 1;
    played = pointer ? number : null;
    if (parts.length !== 1 || !parts[0].entries) cut('entries not read');
    if (!on) return;
    const entries = (parts.at(-1)?.entries ?? []).map((e) => ({ ...e, poses: e.poses.map(placed) }));
    record.rows.push({ t: 'part', from, to, entries, reading: reading() });
  };
  return {
    record,
    begin() { on = true; },
    /** Nothing more is kept: what is judged last is what is saved. */
    end() { on = false; },
    played(bytes) { try { pending.push({ entries: entriesOf(bytes) }); } catch { pending.push({ entries: null }); } },
    // a message this cannot read is a break, never a fault in the stream's own worker
    message(m) { try { message(m); } catch { cut('a message not read'); } },
    poll() { if (on) record.rows.push({ t: 'poll', stream: pointer && { ...pointer, played }, reading: reading() }); return record; },
  };
}

/** Records `viewer`'s stream (stream.mjs `streamViewer`). `begin(souls)` waits for the lecture and starts keeping it;
 *  `look(fresh)` gives the judge the record, with a poll first when `fresh`; without, it is the last look, and nothing
 *  more is kept after it. */
export async function conferenceWatch(viewer, { pkg = REPLICA_PKG } = {}) {
  const goal = conferenceGoal(), souls = [];
  const links = (id) => viewer.links(id);
  const recorder = conferenceRecorder({ name: 'conference', goal, souls, view: { nodes: viewer.nodes, links }, entriesOf: await partReader() });
  // the stream worker's own copy of the package, as `replica` resolves for it (stream.mjs `hookOnce`): imported by
  // its file URL, a package behind a link is a second copy the worker never plays on (#5720)
  hookOnce(pkg);
  const { StreamPlayer } = await import('replica');
  tapPlays(StreamPlayer.prototype, recorder.played);
  tapPosts(globalThis.self, recorder.message);
  return {
    async begin(ids) {
      souls.push(...ids.map(soulKey));
      if (!await viewer.until(() => readingOf({ nodes: viewer.nodes, links }, goal, []).lecture !== null)) throw new Error('the lecture is not in the stream');
      recorder.begin();
    },
    look: (fresh) => { if (!fresh) recorder.end(); return { record: fresh ? recorder.poll() : recorder.record }; },
  };
}

// ---- the judge ----

const MET = 'met', NOT = 'not met', UNSHOWN = 'not shown';
const rule = (result, why) => ({ result, why });
/** The best of several rules' results: met, else not shown, else not met. */
const best = (rs) => rs.find((r) => r.result === MET) ?? rs.find((r) => r.result === UNSHOWN) ?? rs[0];

/** The speaker and the listeners that a reading shows linked and in their places: {speaker, listeners: [Soul], unread}. */
function inPlace(r, goal) {
  if (!r?.lecture) return { speaker: null, listeners: [], unread: true };
  const l = r.lecture, of = (id) => Object.entries(r.souls).find(([, b]) => b?.id === id);
  let unread = [...l.speakers, ...l.listeners].some((id) => !of(id));
  const only = l.speakers.length === 1 ? of(l.speakers[0]) : null;
  const speaker = only && only[1].parent === l.id && only[1].slot === goal.lectern ? only[0] : null;
  const listeners = [];
  for (const id of l.listeners) {
    const found = of(id);
    if (!found || found[0] === only?.[0]) continue;
    const [soul, b] = found;
    if (!goal.sits[b.on]?.includes(b.slot)) continue;
    if (b.awayUm === null) unread = true;
    else if (b.awayUm <= goal.withinUm) listeners.push(soul);
  }
  return { speaker, listeners, unread };
}

/** The lecture's listener links of the record: link id → body. */
function listenerLinks(rows, goal, lecture) {
  const out = new Map();
  for (const e of rows.flatMap((r) => r.entries ?? [])) for (const k of e.links) if (k.type === goal.listener && k.ends.includes(lecture)) out.set(k.id, k.ends.find((x) => x !== lecture));
  return out;
}

/** Every link the record saw made, by id. */
const linksMade = (rows) => new Set(rows.flatMap((r) => r.entries ?? []).flatMap((e) => e.links.map((k) => k.id)));

/** Each speaker's link of the record, from the entry that makes it to the one that removes it, as row indexes. */
function termsOf(rows, goal, lecture) {
  const terms = [];
  rows.forEach((r, i) => {
    if (r.t !== 'part') return;
    for (const e of r.entries) {
      for (const k of e.links) if (k.type === goal.speaker && k.ends.includes(lecture)) terms.push({ link: k.id, body: k.ends.find((x) => x !== lecture), from: i, start: e, to: null, end: null });
      for (const id of e.unlinks) { const t = terms.find((x) => x.link === id && !x.end); if (t) Object.assign(t, { to: i, end: e }); }
    }
  });
  return terms;
}

/** Whether an entry is an effect of a form that Soul `soul` sent. */
const formOf = (e, soul) => e.events.some((v) => v.name === 'souls:effect') && e.actor?.by === 'soul' && e.actor.id === soul && e.cause?.by === 'intent' && !!e.cause.id;

/** The four rules of one speaker's link. */
function judgeTerm(rows, term, goal, lecture) {
  const until = term.to ?? rows.length - 1, span = rows.slice(term.from, until + 1);
  const listening = listenerLinks(rows, goal, lecture), made = linksMade(rows);
  const broken = span.some((r) => r.t === 'break');
  // an unlink of a link nobody saw made may be a listener's: the part it is in does not show who stayed
  const unsure = (r) => (r.entries ?? []).some((e) => e.unlinks.some((id) => !made.has(id)));
  const holes = span.some((r) => unsure(r) || (r.reading && inPlace(r.reading, goal).unread));
  const never = (why) => (broken || holes ? rule(UNSHOWN, `${why}, but some of it was not read`) : rule(NOT, why));
  const soul = span.map((r) => r.reading && Object.entries(r.reading.souls).find(([, b]) => b?.id === term.body)?.[0]).find(Boolean) ?? null;
  // the part that ends the link shows what came after it, whoever speaks then
  const seen = (r) => { const x = inPlace(r.reading, goal); return r !== rows[term.to] && x.speaker !== null && x.speaker === soul ? x : null; };
  /** Whether a body left where a reading shows it, inside that part: its listener link removed, or a place elsewhere. */
  const leftIn = (r, s) => {
    const b = r.reading.souls[s];
    return r.entries.some((e) => e.unlinks.some((id) => listening.get(id) === b.id) || e.poses.some((p) => p.node === b.id && p.frame !== `${b.parent}/${b.slot ?? ''}`));
  };

  const sets = span.flatMap((r) => r.entries ?? []).filter((e) => e.sets.some((s) => s.node === lecture && s.field === goal.phase && s.to.split(':').pop() === goal.speaking));
  const set = sets.find((e) => formOf(e, soul));
  const speaking = span.some((r) => r.reading && seen(r) && r.reading.lecture.phase === goal.speaking);
  const started = soul === null ? rule(UNSHOWN, 'whose body the speaker is was not read')
    : set && speaking ? rule(MET, 'its own form set the phase to speaking, and it stood in the lectern\'s slot as its speaker')
      : sets.some((e) => !e.actor || !e.cause || !e.events.length) && !set ? rule(UNSHOWN, 'an entry set the phase to speaking, and does not say whose form it was')
        : never(set ? 'it was not seen in the lectern\'s slot, as its speaker, with the phase speaking' : 'no form of its own set the phase to speaking');

  const most = Math.max(0, ...span.map((r) => (r.reading && seen(r)?.listeners.length) || 0));
  const together = most >= 2 ? rule(MET, `${most} listeners in their places with the speaker in one reading`)
    : never(`at most ${most} listener${most === 1 ? '' : 's'} in place with the speaker in one reading`);

  // how long each listener now in place has been, with the speaker in place: the second longest is how long two have
  let since = new Map(), longest = 0, now = null;
  for (const r of span) {
    if (r.t === 'break') { since = new Map(); now = null; continue; }
    if (r.t !== 'part') continue;
    const two = () => [...since.values()].sort((a, b) => a - b)[1];
    // nothing changes between one part and the next: the stay before this part lasts up to its start
    if (now !== null && since.size >= 2) longest = Math.max(longest, Math.max(now, r.from) - two());
    const x = seen(r);
    now = r.to;
    // who left and came back inside this part, or the speaker if it did, starts again at its end
    if (!x || x.unread || unsure(r) || leftIn(r, soul)) since = new Map();
    since = new Map((x && !x.unread && !unsure(r) ? x.listeners : []).map((s) => [s, leftIn(r, s) ? r.to : since.get(s) ?? r.to]));
    if (since.size >= 2) longest = Math.max(longest, now - two());
  }
  const stayed = longest >= STAY_US ? rule(MET, `${Math.floor(longest / 1e6)} s`) : never(`${Math.floor(longest / 1e6)} s of ${STAY_US / 1e6} s`);

  const e = term.end;
  const ended = !e ? rule(...(broken || rows.findLast((r) => r.reading)?.reading.lecture?.speakers.includes(term.body) !== true ? [UNSHOWN, 'no entry removes its link, and it is not shown still linked'] : [NOT, 'still the speaker']))
    : broken ? rule(UNSHOWN, 'some of the time it was the speaker was not read')
      : soul === null || !e.actor || !e.cause || (e.actor.by === 'soul' && !e.actor.id) || (e.cause.by === 'intent' && !e.cause.id) ? rule(UNSHOWN, 'who removed its link, or why, is not shown')
        : e.node === lecture && formOf(e, soul) ? rule(MET, 'it stepped down by its own act')
          : rule(NOT, `its link was removed by ${e.actor.by === 'soul' ? (e.actor.id === soul ? 'its own Soul' : 'another Soul') : `the ${e.actor.by}`}, not by its stepping down`);
  return { speaker: soul, started, together, stayed, ended };
}

/** Whether the record's end is as the world was then, or why that is not shown: at each of its last two polls the
 *  newest part the pointer names had been played, both in one generation, and the pointer moved on between them. */
function currentEnd(rows) {
  const [a, b] = rows.filter((r) => r.t === 'poll').slice(-2).map((r) => r.stream);
  if (!b) return 'fewer than two polls with the stream\'s pointer';
  for (const s of [a, b]) {
    if (!s || typeof s.generation !== 'string' || !s.generation || !Number.isInteger(s.newest) || !Number.isSafeInteger(s.world) || !Number.isSafeInteger(s.through)) return 'the stream\'s pointer was not read whole';
    if (s.asleep) return 'the world is asleep';
    if (s.played !== s.newest) return 'the newest part was not played';
  }
  if (a.generation !== b.generation) return 'the stream went on to another generation between the last two polls';
  if (b.newest < a.newest) return 'the newest part went back between the last two polls';
  if (!(b.world > a.world)) return 'the pointer\'s world time did not move on between the last two polls';
  if (!(b.through > a.through)) return 'what the stream shows did not move on between the last two polls';
  return null;
}

/** Whether the end shows every Soul free: the last two polls, of a current end (`stale`: why not), and all between. */
function judgeFree(record, stale) {
  const { rows, souls } = record;
  const polls = rows.flatMap((r, i) => (r.t === 'poll' ? [i] : [])), first = polls.at(-2);
  if (!souls.length) return rule(UNSHOWN, 'no Soul to read');
  if (stale) return rule(UNSHOWN, stale);
  const tail = rows.slice(first), error = rows.findLastIndex((r) => r.t === 'break' && r.why === 'error');
  if (tail.some((r) => r.t === 'break')) return rule(UNSHOWN, 'the stream broke between the last readings');
  if (error >= 0 && !rows.slice(error + 1).some((r) => r.t === 'part' || r.why === 'a whole new copy')) return rule(UNSHOWN, 'the stream said nothing after an error');
  const why = [];
  for (const { reading: r } of tail) {
    if (!r || r.activities.some((a) => a.members === null)) return rule(UNSHOWN, 'a reading, or an activity\'s members, is missing');
    for (const s of souls) {
      const b = r.souls[s];
      if (!b || b.links === null || b.on === null) return rule(UNSHOWN, `the body, its place or its links: ${s}`);
      if (b.slot !== null || !/:(ground|floor|room)$/.test(b.on)) why.push(`${s} is in ${b.on}${b.slot === null ? '' : `, slot ${b.slot}`}`);
      if (b.links.length) why.push(`${s} is linked: ${b.links.join(', ')}`);
      if (b.holds) why.push(`${s} holds ${b.holds}`);
      for (const a of r.activities) if (a.members.some((m) => m.body === b.id || m.soul === s)) why.push(`${s} is in ${a.kind}`);
    }
  }
  return why.length ? rule(NOT, [...new Set(why)].join('; ')) : rule(MET, 'in two polls and all between them');
}

/**
 * The moves of the Souls' bodies that were not their own walk or act, from the log: `named`, each the world says it
 * made (a step-aside is read only when its field 3 is the body its entry is on); `unnamed`, each with no such event: a
 * jump, in its own act or not, or any move of MOVED_MM with no act of its own open. A jump (#5709) is a move along the
 * ground JUMP_MM farther than the faster of its two recorded speeds carries it in the time between the records (a walk
 * that starts, stops or turns between two records is not one), or JUMP_MM up or down, except into or out of a sitting
 * slot, whose place is its seat (`sit`, the recorder's). `jumpMm` is still the offset from where the last record's place
 * and speed put it. `shown`: whether all of it could be read. It says what was recorded
 * and never why, and it does not say that anything is safe.
 */
export function movesOf(record) {
  const { rows } = record, bodies = new Map();
  for (const r of rows) for (const [s, b] of Object.entries(r.reading?.souls ?? {})) if (b) bodies.set(b.id, s);
  const out = { shown: true, why: [], named: [], unnamed: [], others: {} };
  const unshown = (why) => { out.shown = false; if (!out.why.includes(why)) out.why.push(why); };
  if (!rows.some((r) => r.t === 'part')) unshown('no part was read');
  for (const s of record.souls) if (![...bodies.values()].includes(s)) unshown('a Soul\'s body was never read');
  const acts = new Map(), open = new Map(), saidAt = new Map(), at = new Map();
  for (const r of rows) {
    if (r.t === 'break') { unshown('some of the stream was not read'); for (const m of [at, open, acts, saidAt]) m.clear(); continue; }
    if (r.t !== 'part') continue;
    for (const e of r.entries) {
      for (const { name, fields } of e.events) {
        if (NOT_MOVES.includes(name)) out.others[name] = (out.others[name] ?? 0) + 1;
        if (Object.hasOwn(WORLD_MOVES, name)) {
          const w = WORLD_MOVES[name], body = fields[w.body];
          if (!body || !e.node || body !== e.node) { unshown(`a ${name} does not name the body its entry is on`); continue; }
          if (!bodies.has(body)) continue;
          if (!fields[w.to]) unshown(`a ${name} does not say where to`);
          out.named.push({ event: name, soul: bodies.get(body), at: e.at, from: (w.from && fields[w.from]) ?? null, to: fields[w.to] ?? null });
          saidAt.set(body, e.at);
        }
        if (Object.hasOwn(ACTS, name)) {
          const [field, by] = ACTS[name], body = fields[field];
          if (!body) { unshown(`a ${name} names no body`); continue; }
          if (by > 0 && !(e.actor?.by === 'soul' && e.actor.id === bodies.get(body) && e.cause?.by === 'intent')) continue;
          const n = Math.max(0, (open.get(body) ?? 0) + by);
          open.set(body, n);
          acts.set(body, n ? Infinity : e.at + ACT_SLACK_US);
        }
      }
    }
    // the part's places are read after all its events: an act's start and its first place are in one part
    for (const p of r.entries.flatMap((e) => e.poses)) {
      if (!bodies.has(p.node)) continue;
      if (!p.place) { unshown('a place could not be worked out'); at.delete(p.node); continue; }
      const was = at.get(p.node);
      at.set(p.node, { ...p, vel: p.vel ?? was?.vel ?? [0, 0, 0] });
      if (!was) continue;
      const off = (from) => p.place.map((x, i) => Math.round((x - from[i]) / 1000)), far = (d) => Math.hypot(...d);
      const moved = off(was.place), jump = off(was.place.map((x, i) => x + (was.vel[i] * (p.at - was.at)) / 1e6));
      const own = (acts.get(p.node) ?? -Infinity) >= p.at, named = saidAt.has(p.node) && saidAt.get(p.node) >= was.at - ACT_SLACK_US;
      const flat = (v) => Math.hypot(v[0], v[2]), speed = Math.max(flat(was.vel), flat(p.vel ?? was.vel)) / 1000;
      const jumped = flat(moved) >= speed * ((p.at - was.at) / 1e6) + JUMP_MM || (!(p.sit || was.sit) && Math.abs(moved[1]) >= JUMP_MM);
      if (jumped || (!own && !named && far(moved) >= MOVED_MM)) {
        out.unnamed.push({ soul: bodies.get(p.node), at: p.at, movedMm: moved, jumpMm: jump, jump: jumped, ownAct: own, worldEventNear: named, frameChanged: p.frame !== was.frame, reason: 'not known' });
      }
    }
  }
  out.counts = { named: out.named.length, unnamed: out.unnamed.length, jumps: out.unnamed.filter((m) => m.jump).length };
  out.named = out.named.slice(0, MOVES_KEPT);
  out.unnamed = out.unnamed.slice(0, MOVES_KEPT);
  return out;
}

const STEPS = ['nobody seen', 'in the world', 'opened', 'a speaker in place', 'started', 'a listener in place with the speaker', 'two listeners together', 'stayed', 'the speaker stepped down', 'everyone free after it'];

/**
 * The verdict on a record (`conferenceRecorder`): every rule, always, whatever the others say. A record of another
 * case is never passed, and its rules are worked out all the same. A wrong or empty record shows nothing.
 */
export function judgeConference(given, goal = conferenceGoal()) {
  try { return judged(given, goal); } catch {
    // a record the judge cannot read shows nothing, and the run's watch goes on
    const r = rule(UNSHOWN, 'the record could not be read');
    return { case: given?.case ?? null, rules: { started: r, together: r, stayed: r, ended: r, free: r }, speakers: 0, furthest: 'not shown', activities: {}, moves: { shown: false, why: [r.why], named: [], unnamed: [], others: {}, counts: {} }, pass: false };
  }
}

function judged(given, goal) {
  const record = { case: given?.case ?? null, souls: given?.souls ?? [], rows: given?.rows ?? [] };
  const { rows } = record, readings = rows.flatMap((r) => (r.reading ? [r.reading] : []));
  const lecture = readings.find((r) => r.lecture)?.lecture.id ?? null;
  const terms = lecture ? termsOf(rows, goal, lecture).map((t) => judgeTerm(rows, t, goal, lecture)) : [];
  const linked = readings.some((r) => r.lecture?.speakers.length);
  // what was not seen may have happened where not all of the stream was read, up to a current end
  const stale = currentEnd(rows), whole = !stale && !rows.some((r) => r.t === 'break');
  const unread = !readings.length || !whole || readings.some((r) => !r.lecture) || linked;
  const none = rule(unread ? UNSHOWN : NOT, unread ? 'no entry that made a speaker was read' : 'nobody was ever the speaker');
  const rules = ['started', 'together', 'stayed', 'ended'], score = (t) => rules.filter((k) => t[k].result === MET).length;
  const term = terms.toSorted((a, b) => score(b) - score(a))[0] ?? Object.fromEntries(rules.map((k) => [k, none]));
  const read = (r) => (whole || r.result !== NOT ? r : rule(UNSHOWN, `${r.why}, but not all of the stream was read`));
  const out = { started: read(term.started), together: read(term.together), stayed: read(term.stayed), ended: read(term.ended), free: judgeFree(record, stale) };
  const moves = movesOf(record);
  if (stale) { moves.shown = false; moves.why.push(stale); }
  const met = (k) => out[k].result === MET, mine = record.case === 'conference';
  const now = readings.map((r) => inPlace(r, goal)), kinds = {};
  for (const r of readings) for (const a of r.activities) {
    const k = (kinds[a.kind] ??= { most: 0, started: false });
    k.most = Math.max(k.most, a.members?.length ?? 0);
    k.started ||= a.started;
  }
  const reached = [true, readings.some((r) => Object.values(r.souls).some(Boolean)),
    readings.some((r) => r.lecture?.speakers.length || r.lecture?.listeners.length || r.activities.some((a) => a.kind === `${goal.kind}_activity`)),
    now.some((x) => x.speaker), best([...terms.map((t) => t.started), none]).result === MET, now.some((x) => x.speaker && x.listeners.length),
    best([...terms.map((t) => t.together), none]).result === MET, best([...terms.map((t) => t.stayed), none]).result === MET,
    best([...terms.map((t) => t.ended), none]).result === MET, met('ended') && met('free')];
  return {
    case: record.case, ...(mine ? {} : { wrongCase: true }), rules: out, speakers: terms.length,
    furthest: readings.length ? STEPS[reached.lastIndexOf(true)] : UNSHOWN, activities: kinds, moves,
    pass: mine && Object.keys(out).every(met),
  };
}

// ---- what is kept of a seat's refusals ----

/** The commands whose refusals, tries and nexts may be kept. */
export const VERBS = ['act', 'walk', 'together', 'look', 'help', 'inspect', 'join', 'leave'];
const AFTER = new Set(['offer', 'accept', 'decline', 'leave', 'withdraw', 'kinds', 'any', 'walk', 'rise']);
const CODE = /^[a-z][a-z0-9_]*(?:[.:-][a-z0-9_]+)*$/;

/** Every word of the repository's own source where refusals are named (tests left out), as a whole: a word made while
 *  a run ran (a pairing code, a token, an id) is not one, nor is a piece of one. */
let sourced = null;
export function sourceWords() {
  if (sourced) return sourced;
  sourced = new Set();
  const walk = (dir) => {
    for (const f of readdirSync(dir, { withFileTypes: true })) {
      const at = join(dir, f.name);
      if (f.isDirectory()) { if (!['tests', 'node_modules', 'target', 'fixtures', 'cases'].includes(f.name)) walk(at); }
      else if (/\.(mjs|rs)$/.test(f.name) && !/(^|\.)tests?\.(mjs|rs)$/.test(f.name)) for (const m of readFileSync(at, 'utf8').matchAll(/[A-Za-z0-9_.:-]+/g)) if (m[0].length <= 48) sourced.add(m[0]);
    }
  };
  // the client the seats ran (#7363): soul's checkout, else the pinned release once a seat has unpacked it
  const client = process.env.SOUL_CLIENT_SRC ?? unpackedClientSrc();
  for (const d of [client, join(REPO_ROOT, 'v2/crates')]) if (d && existsSync(d)) walk(d);
  return sourced;
}

/** A refusal's code, when it is whole a name in the source; else `not kept`. */
const codeKept = (code, known) => (typeof code === 'string' && code.length <= 48 && CODE.test(code) && known.has(code) ? code : 'not kept');

/** What is kept of a `try` or a `next`: of a command VERBS names, its words from a closed list (never an id, a name or
 *  anything said); of any other command, and of any text that may be one, nothing; of free text (two words or more),
 *  its first when it is a plain word of the source, and never `pair`. Else null. */
function wordsKept(v, known, forms) {
  if (v == null) return null;
  const bare = typeof v === 'string' && !v.includes('`'), cmd = commandIn(bare ? `\`${v}\`` : v);
  if (cmd) {
    const [verb, ...rest] = cmd.split(/\s+/), name = (w) => w.split(':')[0], listed = (w) => AFTER.has(w) || forms.has(w);
    if (!VERBS.includes(verb)) return null;
    // a sentence may start with a command's word ("walk up to the Soul"): another plain word after it says so
    if (bare && rest.some((w) => /^[A-Za-z]+,?$/.test(w) && !listed(w))) return verb;
    return [verb, ...rest.map(name).filter(listed)].join(' ');
  }
  const text = typeof v === 'string' ? v : (v.line ?? v.text ?? null), [first, second] = typeof text === 'string' ? text.trim().split(/\s+/) : [];
  return second && /^[A-Za-z]?[a-z]{0,11}$/.test(first) && first.toLowerCase() !== 'pair' && known.has(first) ? first : null;
}

/** A seat's refusals from its own transcript's rows (`seat.mjs`: {words, answer}): each kind's `code`, `try` and
 *  `next`, and how many. Every other row and field, a pairing's first of all, is left out. */
export function refusalsOf(rows, { known = sourceWords(), forms = formNames() } = {}) {
  const kept = new Map();
  for (const { words, answer: a } of rows.filter((r) => r && typeof r === 'object')) {
    if (!Array.isArray(words) || !VERBS.includes(words[0]) || !a || !(a.ok === false || a.phase === 'refused')) continue;
    const r = { code: codeKept(a.code ?? a.receipt?.reason, known), try: wordsKept(a.try ?? a.receipt?.try, known, forms), next: wordsKept(a.next, known, forms) };
    const key = JSON.stringify(r);
    kept.set(key, { ...r, times: (kept.get(key)?.times ?? 0) + 1 });
  }
  return [...kept.values()];
}

/** How many commands VERBS does not name were refused. Nothing else of them is kept, not even their codes. */
export function otherRefusals(rows) {
  return rows.filter((r) => r && typeof r === 'object' && !(Array.isArray(r.words) && VERBS.includes(r.words[0])) && (r.answer?.ok === false || r.answer?.phase === 'refused')).length;
}

/** The forms of the things in the case's world, by name. */
function formNames() {
  return new Set(['hall/lecture', 'conference/conference_question', 'seating/bench'].flatMap((f) => Object.keys(readJson(`content/kinds/${f}.json`).forms)));
}

/** What the conference case keeps of a seat: its refusals and how many others it had (never the shared summary, which
 *  keeps more). It never throws, as the run's clean-up calls it. */
export function conferenceSeat(folder) {
  try {
    // a seat ended while it wrote leaves its last row unfinished: it is counted, and the rest are read
    const rows = readFileSync(join(folder, 'commands.jsonl'), 'utf8').split('\n').filter(Boolean).map((l) => { try { return JSON.parse(l); } catch { return null; } });
    const unread = rows.filter((r) => r === null).length;
    return { refusals: refusalsOf(rows), 'other refusals': otherRefusals(rows), ...(unread ? { unread } : {}) };
  } catch { return { refusals: 'not shown' }; }
}
