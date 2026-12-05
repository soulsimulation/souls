// A creator labels a part of a mesh (K15, #6065; the catalog design, docs/design/soul-catalog.md sections 4 and 5):
// "the screen in the cinema" is baked into the building's model and has no node, so no Soul can find it. `label`
// makes one: a thing of the library kind `eden:part`, which has no model and no solids. Its pose is where a Soul
// stands to use the part, on the floor and facing it, so `walk` goes there; field 108 is the part's own box in the
// node's frame. Its name, aliases and description are fields 4, 101 and 106, the creator's words, as a named place's
// (`places.mjs`), and `about <id>` changes them as it changes any node's. With `--as <kind>` (field 27) it borrows that
// kind's entry and offers its forms, as a Mars chair borrows `eden:chair`; never its walk boxes or slots (empty fields
// 12 and 13), and never a seat or a bed, whose heights come from a model's geometry (SEATDEF). It moves and is removed
// like any thing, and rides with its building.
//
//   label '<name>' (--here <soul> | --at x,y,z --in <floor, room or ground> [--yaw r]) [--box w,h,d [--ahead m]]
//                  [--alias '<a>' ...] [--what '<words>'] [--as <kind>]
//
// --here: where that Soul stands now, facing the way it faces; --at: metres in that node's frame, facing --yaw
// radians (0 faces +z). --box is the part's width, height and depth in metres, its middle --ahead metres (default 1)
// in front of where one stands, resting on the floor.

import { ALIASES_MOST, F, NAME_MOST, WHAT_MOST } from './places.mjs';

export const PART_VERBS = ['label'];
/** A labelled part's fields beyond a place's: the kind whose entry it borrows, its box, and its walk boxes and slots
 *  (none: a borrowed kind's would be given to it by the world when it is placed, `worldd` `stand_as_kinds`). */
export const F_PART = { AS: 27, BOX: 108, SOLIDS: 12, SLOTS: 13 };
/** How far in front of where one stands the part's middle is, by default (m). */
export const AHEAD_M = 1;
const HOW = "label '<name>' (--here <soul> | --at x,y,z --in <floor, room or ground> [--yaw r]) [--box w,h,d [--ahead m]] [--alias '<a>' ...] [--what '<words>'] [--as <kind>]";

const no = (code, detail) => ({ ok: false, code, detail });
const usage = (detail) => Object.assign(new Error(detail), { code: 'usage' });
const plain = (k) => String(k).split('@')[0];
const line = (t) => (typeof t === 'string' && t.trim() && !/[\r\n]/.test(t) ? t.trim() : null);
const round2 = (v) => Math.round(v * 100) / 100 + 0;
/** A node a part may stand on: a floor, a room or the open ground (a Soul in a seat or a bed is not standing). */
const standsOn = (n) => /:(floor|room|ground)$/.test(plain(n?.kind));

/** The words of `label` as the daemon reads them. */
export function partVerbOf(verb, words) {
  const args = [...words], out = { verb };
  const take = (k) => { const i = args.indexOf(k); if (i < 0) return undefined; const v = args[i + 1]; args.splice(i, 2); return v; };
  for (const f of ['here', 'at', 'in', 'yaw', 'box', 'ahead', 'what', 'as']) { const v = take(`--${f}`); if (v !== undefined) out[f] = v; }
  const aliases = [];
  for (let a; (a = take('--alias')) !== undefined;) aliases.push(a);
  if (aliases.length) out.aliases = aliases;
  if (args.length !== 1 || String(args[0]).startsWith('--')) throw usage(HOW);
  out.name = args[0];
  return out;
}

const numbers = (v, n) => { const p = String(v ?? '').split(',').map(Number); return p.length === n && p.every(Number.isFinite) ? p : null; };

/** Where `w` stands the part, on `nodes` (an export of the copy) and `rows` (its rows, for Souls' bodies): `{ in, at: [x,
 *  y, z] mm, yaw: mdeg }`, or a refusal by name. */
export function standOf(w, { nodes, rows = [] }) {
  if ((w.here === undefined) === (w.at === undefined)) return no('label.point', 'point one way: --here <your Soul>, or --at x,y,z --in <floor, room or ground>');
  const byId = new Map(nodes.map((n) => [n.id, n]));
  if (w.here !== undefined) {
    if (w.in !== undefined || w.yaw !== undefined) return no('label.point', '--in and --yaw go with --at; --here takes where the Soul stands and the way it faces');
    const want = String(w.here), lower = want.toLowerCase(), bare = want.replace(/^s_/, '');
    const body = rows.find((r) => r.soul && (r.soul === want || r.soul === bare || r.id === want)) ?? rows.find((r) => r.soul && String(r.name ?? '').toLowerCase() === lower);
    const parent = body && byId.get(body.parent);
    if (!body || !Array.isArray(body.pos) || !parent) return no('label.no-soul', `no Soul ${want} stands in this world now: give its id or name as status or look shows it`);
    if (!standsOn(parent)) return no('label.not-standing', `${want} is not standing on a floor or the ground: stand it up where one would use the part`);
    const rot = Array.isArray(body.rot) ? body.rot.map(Number) : [1, 0, 0, 0];
    const yaw = 2 * Math.atan2(rot[2], rot[0]);
    return { in: parent.id, at: body.pos.map((v) => Math.round(Number(v) / 1000)), yaw: mdeg(yaw) };
  }
  const at = numbers(w.at, 3);
  if (!at) return no('label.point', `--at x,y,z in metres, not ${w.at}`);
  if (w.in === undefined) return no('label.point', '--at goes with --in <the floor, room or ground it is on>');
  const parent = byId.get(String(w.in));
  if (!parent) return no('label.where', `--in names a floor, room or ground describe lists: no ${w.in} here`);
  if (!standsOn(parent)) return no('label.where', `${w.in} is a ${plain(parent.kind)}: a part stands on a floor, in a room or on the ground`);
  const yaw = w.yaw === undefined ? 0 : Number(w.yaw);
  if (!Number.isFinite(yaw)) return no('label.point', `--yaw is radians, not ${w.yaw}`);
  return { in: parent.id, at: at.map((v) => Math.round(v * 1000)), yaw: mdeg(yaw) };
}
/** Radians as millidegrees from 0 to 360,000, as a place op's yaw. */
const mdeg = (r) => ((Math.round((r * 180_000) / Math.PI) % 360_000) + 360_000) % 360_000;

/** Field 108 from `--box w,h,d` and `--ahead m`: `[cx, cy, cz, hx, hy, hz]` mm in the node's frame, or a refusal. */
export function boxOf(w) {
  if (w.box === undefined) return w.ahead === undefined ? undefined : no('label.box', '--ahead goes with --box w,h,d');
  const b = numbers(w.box, 3);
  if (!b || !b.every((v) => v > 0 && v <= 500)) return no('label.box', `--box w,h,d in metres, each more than 0 and at most 500, not ${w.box}`);
  const ahead = w.ahead === undefined ? AHEAD_M : Number(w.ahead);
  if (!(ahead >= 0 && ahead <= 500)) return no('label.box', `--ahead is 0 to 500 m, not ${w.ahead}`);
  const mm = (v) => Math.round(v * 1000);
  return [0, mm(b[1] / 2), mm(ahead), mm(b[0] / 2), mm(b[1] / 2), mm(b[2] / 2)];
}

/** The kind `--as` borrows, checked on `entries` (the world's kinds in the home): its plain name, or a refusal. A
 *  kind with a seat or a bed is refused: a part has no model, and seat heights come from one. */
export function asOf(as, entries = {}) {
  if (as === undefined) return undefined;
  const name = plain(as);
  if (!/^[a-z0-9_]+:[a-z0-9_]+$/.test(name)) return no('label.as', `--as names a kind as namespace:name (eden:television), not ${as}`);
  if (name === 'eden:part') return no('label.as', '--as names another kind: a part is one already');
  // Without the world's kinds here, a seat or a bed could not be told apart: refused, never left to the world.
  if (!Object.keys(entries).length) return no('label.as', `this home holds none of the world's kinds, so ${name} cannot be checked: sync the world's kinds (status), then label again`);
  const entry = entries[name];
  if (!entry) return no('label.as', `${name} is not a kind of this world: find <words> lists them`);
  const seats = Object.values(entry.slots ?? {}).filter((s) => s?.admits === 'body' || s?.posture);
  if (seats.length) return no('label.seat', `${name} has a seat or a bed, and a part has none: seat heights come from a model (SEATDEF). Place a thing of kind ${name} there instead`);
  return name;
}

/**
 * The batch `label` (`partVerbOf`) makes on the copy: `kind` the world's `eden:part`, `nodes` an export of the copy,
 * `rows` its rows, `entries` the world's kinds in the home. Gives { ops, says, part } or a refusal by name.
 */
export function partOps(kind, w, { nodes, rows = [], entries = {} }) {
  const name = line(w.name);
  if (!name || name.length > NAME_MOST) return no('label.words', `a part's name is one line of 1 to ${NAME_MOST} characters`);
  const aliases = (w.aliases ?? []).map(line);
  if (aliases.some((a) => !a) || aliases.length > ALIASES_MOST) return no('label.words', `aliases are 1 to ${ALIASES_MOST} lines of words`);
  const what = w.what === undefined ? undefined : String(w.what).trim();
  if (what !== undefined && (!what || Buffer.byteLength(what) > WHAT_MOST)) return no('label.words', `--what is 1 to ${WHAT_MOST} bytes of words`);
  const stand = standOf(w, { nodes, rows });
  if (stand.ok === false) return stand;
  const box = boxOf(w);
  if (box?.ok === false) return box;
  const as = asOf(w.as, entries);
  if (as?.ok === false) return as;
  // The world judges a place by the bounds of the kind it borrows, so it would refuse this one over the Soul that
  // stands on its spot (`edit.would-bury`), though a part has no walk box.
  if (as && w.here !== undefined) return no('label.here-as', `--as ${as} with --here: the world will not place a ${as}'s bounds over the Soul standing there. Note the spot, walk the Soul aside, and label it --at that spot --in its floor`);
  const fields = {
    [F.NAME]: { words: name },
    ...(aliases.length ? { [F.ALIASES]: { words: [...new Set(aliases)].join('\n') } } : {}),
    ...(what ? { [F.WHAT]: { words: what } } : {}),
    ...(box ? { [F_PART.BOX]: box } : {}),
    // A borrowed kind's bounds and slots would give the part a walk box where Souls stand to use it, and a seat or a
    // shelf in the air with nothing under it: it has neither of its own.
    ...(as ? { [F_PART.AS]: as, [F_PART.SOLIDS]: [], [F_PART.SLOTS]: [] } : {}),
  };
  const part = { in: stand.in, at: stand.at.map((v) => round2(v / 1000)), yaw: round2((stand.yaw / 1000) * (Math.PI / 180)), ...(box ? { box: box.map((v) => v / 1000) } : {}), ...(as ? { as } : {}) };
  return {
    ops: [{ op: 'place', name: 1, kind, in: stand.in, at: stand.at, yaw: stand.yaw, fields }],
    says: `labelled ${name}: where one stands to use it, ${part.at.join(', ')} m in ${stand.in}${as ? `, acting as ${as}` : ''}`,
    part,
  };
}
