// What a run's end shows (#5442), from the public stream alone: every Soul still in a crew or holding something, every
// part still held and how far its hold is from its hands, the world's own named moves and whether the Soul moved held a
// part then, and the Souls under 300 mm apart. What can't be read is "not read". A Soul still in a crew or holding
// something is "way out not tested": nothing here tests one, so nobody is called stuck or free.
//
// The moves are read as each part of the stream is played (`follow`): a Soul moved by a step aside is field 3 of its
// event, which must be the event's own node (raise-check.mjs `factsIn`); anything else stops the reader. What it held
// then is its crew's last grips before that entry, while it was still a member.
import { pathToFileURL } from 'node:url';
import { join } from 'node:path';
import { REPO_ROOT } from '../../../lib/paths.mjs';
import { carryChanges, crewMembers } from '../../../../apps/web/src/v2-engine/source/carry-fields.ts';
import { isCrew } from '../../../../v2/client/src/carry/carry.mjs';
import { MOVED_BY_WORLD, factsIn } from '../../rack-bay/raise-check.mjs';
import { holdersOf, poseOn } from './holders.mjs';

/** Two Souls nearer than this, middle to middle on the plan, are listed (µm). */
export const NEAR = 300_000;

/** What these readings can't tell, said with every result. */
export const CANNOT_TELL = [
  'a quiet stream from a still world: with nothing new to play, both look the same',
  'whether any Soul could get out: nobody\'s way out is tried',
  'whether a counted holder physically holds anything: the count reads no place, so its distance from its hands is given, or "not read"',
  'where a Soul was, or how far from its hands, between readings 2 s apart',
  'a move by the world with no named event',
  'what any Soul was shown: the client\'s next and try are not in the world\'s log, and seat logs stay unread',
  'why anything happened: a match in time is not a cause',
];

const num = (v) => (typeof v === 'bigint' ? Number(v) : v);
const key = (v) => (Array.isArray(v) && v[0] instanceof Uint8Array ? `${Buffer.from(v[0]).toString('hex')}.${num(v[1])}` : null);

/** Follows the stream's entries for the world's named moves. `codes`: raise-check.mjs `namesInSource`. */
export function follow(codes) {
  const grips = new Map(), members = new Map(), self = { moves: [], gone: [], partsRead: 0, crossings: 0, fault: null };
  const holding = (body) => [...grips].filter(([crew, g]) => g.phase !== 'souls:released' && g.holds.some((h) => h.body === body) && (members.get(crew)?.has(body) ?? true))
    .map(([crew, g]) => ({ crew, part: g.load, phase: g.phase }));
  const one = (e) => {
    for (const c of e.get(7) ?? []) {
      const kind = num(c.get(1)), node = key(c.get(2));
      if (kind === 2) { grips.delete(node); members.delete(node); }
      const list = kind === 1 ? crewMembers(c.get(6)?.get?.(4)) : null;
      if (list) members.set(node, new Set(list.map((m) => m.body)));
    }
    for (const c of carryChanges([e])) {
      if (c.members) members.set(c.node, new Set(c.members.map((m) => m.body)));
      if (c.grips) grips.set(c.grips.crew, c.grips);
    }
    for (const ev of factsIn([e], codes).events) {
      const field = MOVED_BY_WORLD[ev.name], body = field && ev.fields[field];
      if (field && !body) throw new Error('a move names nobody');
      if (field) { const held = holding(body); self.moves.push({ at: ev.at, name: ev.name, moved: body, for: ev.fields[1] ?? null, from: ev.fields[4] ?? null, to: ev.fields[5] ?? null, holdingAPart: held.length > 0, holding: held }); }
      if (ev.name === 'souls:member-gone') { if (!ev.fields[2]) throw new Error('a member gone names nobody'); self.gone.push({ at: ev.at, crew: ev.fields[1] ?? null, body: ev.fields[2] }); }
    }
  };
  /** One part's number and its entries, in order. The first thing that can't be read stops it for good. */
  let expected = null;
  self.take = (number, entries) => {
    if (self.fault) return;
    if (expected !== null && number !== expected) { self.fault = `part ${expected} of the stream was expected, and part ${number} came`; return; }
    expected = number + 1;
    self.partsRead++;
    try { entries.forEach(one); } catch { self.fault = `part ${number} of the stream could not be read`; }
  };
  /** The stream's next generation, numbered from 0 again (`GENERATION_PARTS`, 240 parts). It loses nothing only when
   *  the viewer played the whole of the one before and its state is the new one's, which the page's worker checks before
   *  it asks the replica to `cross`. A viewer that starts again from a new baseline doesn't cross: that is a fault. */
  self.crossed = () => { if (!self.fault) { expected = 0; self.crossings++; } };
  /** What a body holds now by its crews' last grips, and whether it is in a crew (null when the crew isn't known). */
  self.holding = holding;
  self.isMember = (crew, body) => members.get(crew)?.has(body) ?? null;
  return self;
}

/** Gives `f` each part a `StreamPlayer` plays from now on, and each crossing it accepts. `entriesOf`: a part's bytes. */
export function tapPlayer(StreamPlayer, f, entriesOf) {
  for (const name of ['play', 'playDeferred']) {
    const real = StreamPlayer.prototype[name];
    StreamPlayer.prototype[name] = function (bytes) {
      const answer = real.call(this, bytes);
      try { f.take(JSON.parse(answer).number, entriesOf(bytes)); } catch { f.fault ??= 'a part of the stream could not be read'; }
      return answer;
    };
  }
  const cross = StreamPlayer.prototype.cross;
  StreamPlayer.prototype.cross = function (...args) {
    const answer = cross.apply(this, args);   // one it refuses throws, and isn't told
    f.crossed();
    return answer;
  };
}

/** `tapPlayer` for the replica in `pkg` (stream.mjs's viewers use it). */
export async function tap(pkg, f) {
  const { StreamPlayer } = await import(pathToFileURL(join(pkg, 'replica.js')).href);
  const { decode } = await import('../../../../apps/web/src/v2-engine/source/profile.ts');
  const { unpack } = await import(pathToFileURL(join(REPO_ROOT, 'apps/web/src/v2-engine/source/sound-record.ts')).href);
  tapPlayer(StreamPlayer, f, (bytes) => decode(unpack(decode(bytes).get(6))).get(2) ?? []);
}

/**
 * The end of a run. `souls`: [{label, soul}] (`soul-<id>`, as the stream says whose each body is); `followed`:
 * `follow`'s record; `ended`: the labels of seats whose client has ended, which the world takes out of their crews
 * 120 s later (`GONE_AFTER`): that is the test ending, never a way out.
 * → {souls, held, worldMoves, under300mm, cannotTell}
 */
export function endOfRun(nodes, { souls, followed, slotMm, ended = [] }) {
  const all = [...nodes.values()], holders = holdersOf(nodes, slotMm);
  const crews = all.filter((n) => Array.isArray(n.crewMembers));
  // copies: the followed lists go on growing after a reading is taken
  const moves = [...followed.moves], memberGone = [...followed.gone];
  const rows = souls.map(({ label, soul }) => {
    const bodies = all.filter((n) => /^souls:body/.test(n.kind) && n.soul === soul);
    if (bodies.length !== 1) return { label, way: `not read: ${bodies.length} bodies in the stream` };
    const id = bodies[0].id, at = poseOn(nodes, id, slotMm);
    const inCrews = crews.filter((c) => c.crewMembers.some((m) => m.body === id)).map((c) => c.id);
    const holds = [...holders.flatMap((h) => h.members.filter((m) => m.body === id).map((m) => ({ crew: h.crew, part: h.part, how: h.how, mm: m.mm, ...(m.why ? { why: m.why } : {}) }))),
      ...all.filter((n) => n.parent === id).map((n) => ({ part: n.id, how: 'in its hands', mm: null, why: 'not read: a thing in a Soul\'s own hands has no crew\'s grips' }))];
    const takenOut = followed.gone.some((g) => g.body === id);
    return { label, body: id, clientEnded: ended.includes(label), takenOutByTheWorld: followed.fault ? 'not read' : takenOut, at: at ? at.pos.map(Math.round) : 'not read', ground: at?.ground ?? null, inCrews, holds,
      way: inCrews.length || holds.length || takenOut || ended.includes(label) ? 'way out not tested' : 'in no crew or other activity and holding nothing here; no way out was tested' };
  });
  // every part still held, with each hold; a share kept for a Soul that left has no body to measure
  const held = holders.map((h) => ({ part: h.part, crew: h.crew, how: h.how, counted: h.counted, kept: h.kept,
    holds: [...h.members, ...Array.from({ length: h.kept }, () => ({ body: null, mm: null, why: 'not read: a kept share has no body' }))] }));
  const listed = new Set(held.map((h) => `${h.crew} ${h.part}`));
  for (const n of all) {
    const crew = nodes.get(n.parent);
    if (crew && isCrew(crew.kind) && !listed.has(`${crew.id} ${n.id}`)) held.push({ part: n.id, crew: crew.id, how: 'in its crew\'s slot', counted: 0, kept: 0, holds: [], why: 'not read: its crew has no members' });
    if (crew && /^souls:body/.test(crew.kind)) held.push({ part: n.id, crew: null, how: 'in a Soul\'s hands', holds: [{ body: crew.id, mm: null, why: 'not read: no crew\'s grips' }] });
  }
  const placed = rows.filter((r) => Array.isArray(r.at)), near = [];
  placed.forEach((a, k) => placed.slice(k + 1).forEach((b) => {
    const um = Math.hypot(a.at[0] - b.at[0], a.at[2] - b.at[2]);
    if (a.ground === b.ground && um < NEAR) near.push({ souls: [a.label, b.label], mm: Math.round(um / 100) / 10 });
  }));
  const unplaced = rows.filter((r) => !Array.isArray(r.at)).map((r) => r.label);
  return { souls: rows, held,
    worldMoves: followed.fault ? { read: false, why: `not read: ${followed.fault}`, seenBefore: moves, memberGoneBefore: memberGone }
      : !followed.partsRead ? { read: false, why: 'not read: no part of the stream was played' } : { read: true, partsRead: followed.partsRead, crossings: followed.crossings, moves, memberGone },
    under300mm: { pairs: near, ...(unplaced.length ? { notRead: unplaced } : {}) }, cannotTell: CANNOT_TELL };
}
