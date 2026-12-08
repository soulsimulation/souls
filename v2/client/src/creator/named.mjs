// A reviewed content fix as a creator's edits (`souls-god.mjs apply-batch <file> [--dry-run]`): a `souls-named-batch/1`
// file (worlds/patches/*/batch.json) names each thing by its name in the template, or `<building>/<thing>` inside a
// building, never by a live id. Each name is resolved on the creator's own copy of the world (an export of it,
// `genesis.mjs`): a thing whose name field (4, the SHA-256 of its name, as import-eden keeps names) or title is that
// name, of that def when the op gives one, inside that building when the name gives one. A name that matches nothing,
// or more than one thing, is reported and skipped, never guessed. So is a thing that stands neither where the op says
// it was (`from`) nor where it goes (`at`): moved since (`moved-since`); one already there is `already` and sends
// nothing, so a second run sends nothing. The rest go as ordinary creator edits, at most OPS_MOST operations an edit,
// in the file's order; the world checks each (BUILDSAFE among its rules). An edit the world refuses is sent again one
// op at a time, so each op's outcome is its own; one it does not answer in the daemon's time is never sent again
// (`unanswered`: a dry run says whether it landed). Each op's outcome is printed as one line.
//
// The ops (metres; r in radians about +y, the thing's own origin; `from*` is where it was, the rest where it goes):
//   move           {node, from: [x,y,z], at: [x,y,z], room?, from_r?, r?}   in the room's frame when `room` names the
//                  room it stands in, else the world's
//   turn           {node, at_ground: [x,z], from_r, r}        turned in place; what is in it turns with it
//   move-to-ground {node, from_ground: [x,z] | from_roof: [x,y,z], at_ground: [x,z], from_r?, r?}   to that point on
//                  the open ground, resting on the terrain. A thing on the open ground moves keeping its height over
//                  it; one on a building's floor (a roof) is removed and placed again on the open ground with its
//                  fields (a new parent is not a move: replica `edit::Op::Move`), so it takes a new id
//   set-param      {node, param, from, to}                     one of its def's params (field 19, JSON); `height`
//                  also moves the walked surfaces of its floors that stood at `from` (field 14); a floor with no room
//                  brought to a step or less is ground cover, as import-eden makes it: it goes, and what stood on it
//                  is placed again on the open ground, lowered with it (a later move of such a thing in the file
//                  places it there instead). A thing whose def keeps no params (an older revision, as live Eden's
//                  `core-deck@1`) has only its floors moved: they are what a walk stands on
//   about          {node, title?, aliases?: [..], what?}     the creator's words for it, as `about` sets them (fields 4,
//                  101, 106): a field holding no creator's words yet is set, one holding other words of a creator is
//                  kept (`changed-since`). A thing goes by its import name also when an alias holds it, so a batch's
//                  about keeps that name among the aliases (import-eden `export/about.ts` writes it so)
//   place          {name, kind, in | on, at?: [x,y,z], yaw?, slot?, title?, aliases?: [..], fields?: {"<n>": value}}
//                  a new thing (S01, #6218). `name` is the file's own name for it, kept as the first line of its
//                  aliases (field 101), so a later run finds it by that name: one already there is `already` and
//                  sends nothing. `in` names its parent: a template name, `<building>/<thing>`, `ground` (the open
//                  ground) or the `name` of a place earlier in the file; `at` is metres in that parent's frame, `yaw`
//                  radians about +y. `on` is `in` with the parent's first free slot for a thing, as `place --on` does;
//                  `slot` names one. `title` is the name Souls see it by (field 4); `fields` are set as kept
//   remove         {node, def?}   the thing and what is in it; one whose name names nothing here is gone (`already`).
//                  One a Soul owns (an owner mark, field 143, on it or in it) is refused here (`edit.owned`); one a
//                  Soul stands, sits or lies on, holds or uses is refused by the world (`edit.in-use`, BUILDSAFE)
//
// `--dry-run` sends nothing: each op's line gives what would be sent (`sends`) and the copy's check of it (`code` on a
// refusal, as the world would answer: `edit.kind-unknown`, `edit.would-bury`, `edit.in-use`, `edit.would-cut-off`).
//
// The terrain (`--terrain <file>`): a copy whose open ground holds its tile size (field 24) but not its tiles (field
// 25) has no heights to place a thing on the ground by. The file gives them, `{ tileSize, tiles }` as field 25 holds
// them (an export's `[tx, tz, { hex }, { hex }]` rows); it is read only for such a copy, and only at the same tile
// size.
import { createHash } from 'node:crypto';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { batchValue, depthOf, OPS_MOST, PLACE_DEPTH } from './genesis.mjs';

export const SCHEMA = 'souls-named-batch/1';
/** import-eden's field numbers: origin, def, name, walked surfaces, params, tile size, tiles, a place's source. */
export const F = { ORIGIN: 1, DEF: 2, NAME: 4, SURFACES: 14, PARAMS: 19, TILE_SIZE: 24, TILES: 25, PLACE_OF: 20, ALIASES: 101, OWNER: 143 };
/** How near a thing must stand to `from` or `at` to count as there: 10 mm, 0.01 rad. */
export const NEAR_UM = 10_000, NEAR_RAD = 0.01;
const Q = 2 ** 30;

const sha = (t) => createHash('sha256').update(String(t)).digest('hex');
const text = (v) => (v && typeof v === 'object' && typeof v.hex === 'string' ? Buffer.from(v.hex, 'hex').toString() : typeof v === 'string' ? v : null);
const num = (v) => Number(v);

// --- poses: positions in µm, orientations [w, x, y, z] scaled 2^30, as the export writes them --------------------
const qmul = ([aw, ax, ay, az], [bw, bx, by, bz]) => [aw * bw - ax * bx - ay * by - az * bz, aw * bx + ax * bw + ay * bz - az * by, aw * by - ax * bz + ay * bw + az * bx, aw * bz + ax * by - ay * bx + az * bw];
const unit = (q) => { const n = Math.hypot(...q) || 1; return q.map((c) => c / n); };
const conj = ([w, x, y, z]) => [w, -x, -y, -z];
const rot = (q, [x, y, z]) => { const r = qmul(qmul(q, [0, x, y, z]), conj(q)); return [r[1], r[2], r[3]]; };
/** An orientation as the pose's sign rule takes it: its first non-zero part positive (q and -q are one turn). */
export const signed = (q) => (q.find((c) => c !== 0) < 0 ? q.map((c) => (c === 0 ? 0 : -c)) : q);
/** A turn about +y by `yaw` radians, as the pose writes it (replica `Quat::from_yaw_mdeg`, `things.mjs`). */
export const quatOfYaw = (yaw) => signed([Math.round(Math.cos(yaw / 2) * Q), 0, Math.round(Math.sin(yaw / 2) * Q), 0]);
const yawOf = (q) => { const [w, , y] = unit(q); return 2 * Math.atan2(y, w); };
const angle = (a, b) => { const d = (((a - b) % (2 * Math.PI)) + 3 * Math.PI) % (2 * Math.PI) - Math.PI; return Math.abs(d); };
const near = (a, b) => a.every((v, k) => Math.abs(v - b[k]) <= NEAR_UM);
const um = (m) => m.map((v) => Math.round(Number(v) * 1e6));

/** The copy's nodes, by id, with what resolving and posing need. */
export function indexOf(world) {
  const byId = new Map(world.nodes.map((n) => [n.id, n]));
  const byName = new Map(), keysById = new Map(), aliased = new Map();
  const words = world.words ?? {};
  const wordsIn = (f) => (Array.isArray(f?.map) && f.map.length === 1 ? words[f.map[0][1]?.id] : undefined);
  for (const n of world.nodes) {
    const f = n.fields?.[F.NAME];
    const keys = [];
    if (f?.hex) keys.push(f.hex);
    const w = wordsIn(f);
    if (typeof w === 'string') keys.push(sha(w.trim()));
    // K17: a thing titled by an `about` keeps its import name among its aliases (field 101), and goes by it still
    const a = wordsIn(n.fields?.[F.ALIASES]);
    if (typeof a === 'string') for (const line of a.split('\n')) if (line.trim()) keys.push(sha(line.trim()));
    // S01: a thing a batch placed carries no def (field 2); it goes by the batch's name, its first alias
    if (typeof a === 'string') aliased.set(n.id, new Set(a.split('\n').map((l) => l.trim()).filter(Boolean).map(sha)));
    const own = [...new Set(keys)];
    keysById.set(n.id, own);
    for (const k of own) { if (!byName.has(k)) byName.set(k, []); byName.get(k).push(n); }
  }
  const kids = new Map();
  for (const n of world.nodes) { if (!kids.has(n.parent)) kids.set(n.parent, []); kids.get(n.parent).push(n); }
  // The open ground: the node holding the terrain, or its tile size when the copy came without the tiles
  const ground = world.nodes.find((n) => n.fields?.[F.TILES] !== undefined) ?? world.nodes.find((n) => n.fields?.[F.TILE_SIZE] !== undefined) ?? null;
  return { byId, byName, keysById, aliased, kids, ground };
}

/** `id`'s pose in the world: `{ at: [x,y,z] µm, q }`, its parents' poses composed (the root's is none). */
export function worldPose(ix, id) {
  const chain = [];
  for (let n = ix.byId.get(id); n; n = ix.byId.get(n.parent)) chain.push(n);
  let at = [0, 0, 0], q = [1, 0, 0, 0];
  for (const n of chain.reverse()) {
    if (!n.pose) continue;
    const local = n.pose.at.map(num), lq = unit(n.pose.orientation.map(num));
    const r = rot(q, local);
    at = [at[0] + r[0], at[1] + r[1], at[2] + r[2]];
    q = unit(qmul(q, lq));
  }
  return { at, q };
}

/**
 * The one thing `name` names on the copy: `{ node }`, or `{ status, detail }` when it names none or several. A thing
 * carries a def (field 2): a named place (an area import-eden derived from it) shares its name and is not it.
 */
export function resolveName(ix, name, def, { rooms = false } = {}) {
  const parts = String(name ?? '').split('/');
  if (!name || parts.length > 2 || parts.some((p) => !p)) return { status: 'unresolved', detail: `a node is <thing> or <building>/<thing>, not ${name}` };
  const [building, thing] = parts.length === 2 ? parts : [null, parts[0]];
  const key = sha(thing);
  // A place's parent may be a room or a floor (`rooms`), which carries no def either
  let found = (ix.byName.get(key) ?? []).filter((n) => (rooms || n.fields?.[F.DEF] !== undefined || ix.aliased?.get(n.id)?.has(key)) && n.fields?.[F.PLACE_OF] === undefined);
  if (building) {
    const b = sha(building);
    found = found.filter((n) => { for (let p = ix.byId.get(n.parent); p; p = ix.byId.get(p.parent)) if ((ix.keysById?.get(p.id) ?? [p.fields?.[F.NAME]?.hex]).includes(b)) return true; return false; });
  }
  if (def && found.length) {
    const want = String(def).replace('/', '-'), of = found.filter((n) => text(n.fields[F.DEF]) === want);
    if (!of.length) return { status: 'def-differs', detail: `${name} is ${[...new Set(found.map((n) => text(n.fields[F.DEF])))].join(', ')}, not ${def}` };
    found = of;
  }
  if (!found.length) return { status: 'unresolved', detail: `nothing here is named ${name}` };
  if (found.length > 1) return { status: 'ambiguous', detail: `${found.length} things are named ${name}`, choices: found.map((n) => n.id) };
  return { node: found[0] };
}

const spotOf = (n) => ({ ...(n.pose.slot !== undefined ? { slot: n.pose.slot } : {}), support: { which: n.pose.support.which, ...(n.pose.support.node ? { node: n.pose.support.node } : {}), ...(n.pose.support.height !== undefined ? { height: num(n.pose.support.height) } : {}) } });
const moveTo = (n, atUm, q) => ({ op: 'move', node: n.id, atUm: atUm.map(Math.round), orientation: signed(q.map(Math.round)), ...spotOf(n) });
/** Where it stands and faces now against where it was and where it goes: already, ready or moved-since. */
function where(cur, from, to, yaw, fromR, r) {
  const turned = r === undefined || angle(yaw, r) <= NEAR_RAD, was = fromR === undefined || angle(yaw, fromR) <= NEAR_RAD;
  if (near(cur, to) && turned) return 'already';
  if (near(cur, from) && was) return 'ready';
  return 'moved-since';
}
const metresOf = (a) => a.map((v) => Math.round(v / 1000) / 1000);

/**
 * One op of the file as the creator's operations, on the copy `ix`: `{ status, id, ops, detail? }`. `lift(x, z)` is
 * the open ground's height at (x, z) µm (null off it).
 */
export function planOp(ix, op, lift) {
  if (op.op === 'place') return placePlan(ix, op, lift);
  const r = resolveName(ix, op.node, op.def);
  if (op.op === 'remove') return removePlan(ix, op, r);
  // Moved off its roof by an earlier run, it stands on the open ground under its own name, where the op put it.
  if (!r.node && op.op === 'move-to-ground' && String(op.node).includes('/') && ix.ground && Array.isArray(op.at_ground)) {
    const down = resolveName(ix, String(op.node).split('/')[1], op.def).node;
    if (down?.parent === ix.ground.id && down.pose && near([num(down.pose.at[0]), num(down.pose.at[2])], um(op.at_ground))) return { status: 'already', id: down.id, ops: [] };
  }
  if (!r.node) return { status: r.status, detail: r.detail, ...(r.choices ? { choices: r.choices } : {}), ops: [] };
  if (op.op === 'about') return aboutPlan(ix, r.node, op);
  const n = r.node, id = n.id, parent = ix.byId.get(n.parent);
  if (!n.pose) return { status: 'no-pose', id, detail: `${op.node} has no spot`, ops: [] };
  const wp = worldPose(ix, n.parent), local = n.pose.at.map(num), lq = n.pose.orientation.map(num);
  const mine = worldPose(ix, id), yawW = yawOf(mine.q);
  const toLocal = (w) => rot(conj(wp.q), [w[0] - wp.at[0], w[1] - wp.at[1], w[2] - wp.at[2]]);
  const localQ = (yaw) => unit(qmul(conj(wp.q), quatOfYaw(yaw).map((c) => c / Q))).map((c) => c * Q);
  const said = (status, ops, detail) => ({ status, id, ops: status === 'ready' ? ops : [], ...(detail ? { detail } : {}) });
  if (op.op === 'move') {
    if (!Array.isArray(op.from) || !Array.isArray(op.at)) return said('bad-op', [], 'a move gives from and at, [x, y, z] m');
    const by = ix.replaced.get(id);
    if (by && op.room === undefined) {
      // Placed again on the open ground by an earlier op of this file: it is placed where this op puts it.
      if (!near(mine.at, um(op.from))) return said('moved-since', [], `at ${metresOf(mine.at)}`);
      by.place.atUm = um(op.at);
      if (op.r !== undefined) by.place.orientation = quatOfYaw(op.r);
      return { status: 'ready', id, ops: [], with: by.i, detail: `placed with op ${by.i}, on the open ground` };
    }
    if (op.room !== undefined) {
      const origin = text(parent?.fields?.[F.ORIGIN]) ?? '';
      if (!origin.endsWith(`/${op.room}`)) return said('room-differs', [], `${op.node} stands in ${origin || parent?.id}, not room ${op.room}`);
      const s = where(local, um(op.from), um(op.at), yawOf(lq), op.from_r, op.r);
      return said(s, [moveTo(n, um(op.at), op.r === undefined ? lq : quatOfYaw(op.r))], s === 'moved-since' ? `at ${metresOf(local)} in its room` : undefined);
    }
    const s = where(mine.at, um(op.from), um(op.at), yawW, op.from_r, op.r);
    return said(s, [moveTo(n, toLocal(um(op.at)), op.r === undefined ? lq : localQ(op.r))], s === 'moved-since' ? `at ${metresOf(mine.at)}` : undefined);
  }
  if (op.op === 'turn') {
    if (!Array.isArray(op.at_ground) || op.r === undefined) return said('bad-op', [], 'a turn gives at_ground [x, z] m and r');
    const [x, z] = um(op.at_ground);
    if (!near([mine.at[0], mine.at[2]], [x, z])) return said('moved-since', [], `at ${metresOf(mine.at)}`);
    const s = angle(yawW, op.r) <= NEAR_RAD ? 'already' : op.from_r === undefined || angle(yawW, op.from_r) <= NEAR_RAD ? 'ready' : 'moved-since';
    return said(s, [moveTo(n, local, localQ(op.r))], s === 'moved-since' ? `turned ${yawW.toFixed(4)} rad` : undefined);
  }
  if (op.op === 'move-to-ground') {
    if (!Array.isArray(op.at_ground) || !ix.ground || !lift) return said('bad-op', [], 'a move to the ground gives at_ground [x, z] m, on a world with open ground');
    const [x, z] = um(op.at_ground), h = lift(x, z);
    if (h === null) return said('off-the-ground', [], `${op.at_ground} is off the world's ground`);
    const yaw = op.r ?? yawW;
    if (n.parent === ix.ground.id) {
      const from = op.from_ground ? um(op.from_ground) : null;
      const s = where([mine.at[0], mine.at[2]], from ?? [NaN, NaN], [x, z], yawW, op.from_r, op.r);
      const h0 = lift(mine.at[0], mine.at[2]);
      return said(s, [moveTo(n, [x, local[1] + (h - (h0 ?? h)), z], localQ(yaw))], s === 'moved-since' ? `at ${metresOf(mine.at)}` : undefined);
    }
    // On a building's floor (a roof): placed again on the open ground, with its fields, and removed from the roof.
    if (op.from_roof && !near([local[0], local[2]], [um(op.from_roof)[0], um(op.from_roof)[2]])) return said('moved-since', [], `at ${metresOf(local)} on its floor`);
    if ((ix.kids.get(id) ?? []).length) return said('holds-things', [], `${op.node} holds things; move them first`);
    const { ops, dropped } = onGround(ix, n, [x, h, z], quatOfYaw(yaw), 1);
    return said('ready', [{ op: 'remove', node: id }, ...ops], dropped.length ? `fields not carried: ${dropped.join(', ')}` : 'placed again on the open ground: a new id');
  }
  if (op.op === 'set-param') {
    let params;
    try { params = JSON.parse(text(n.fields?.[F.PARAMS]) ?? 'null'); } catch { params = null; }
    const height = op.param === 'height' && typeof op.from === 'number' && typeof op.to === 'number';
    const [was, now] = height ? [Math.round(op.from * 1000), Math.round(op.to * 1000)] : [];
    const floors = (ix.kids.get(id) ?? []).filter((f) => Array.isArray(f.fields?.[F.SURFACES]));
    const at = (mm) => floors.some((f) => f.fields[F.SURFACES].some((row) => num(row[0]) === mm));
    const ops = [];
    let only;
    if (params && typeof params === 'object' && typeof op.param === 'string') {
      const cur = params[op.param], same = (a, b) => (typeof a === 'number' && typeof b === 'number' ? Math.abs(a - b) < 1e-9 : JSON.stringify(a) === JSON.stringify(b));
      const s = same(cur, op.to) ? 'already' : same(cur, op.from) ? 'ready' : 'moved-since';
      if (s !== 'ready') return said(s, [], s === 'moved-since' ? `${op.param} is ${JSON.stringify(cur)}` : undefined);
      ops.push({ op: 'set', node: id, field: F.PARAMS, value: { hex: Buffer.from(JSON.stringify({ ...params, [op.param]: op.to })).toString('hex') } });
    } else if (height) {
      // No params (an older def revision): its floors alone. Already when a floor stands at `to`, or when none is
      // left and `to` is ground cover (its floor went).
      only = `${op.node} keeps no params: its floors only`;
      if (!at(was)) return said(at(now) || (!floors.length && now <= STEP_MM) ? 'already' : 'moved-since', [], only);
    } else return said('bad-op', [], `${op.node} keeps no params`);
    if (height) {
      for (const f of ix.kids.get(id) ?? []) {
        const rows = f.fields?.[F.SURFACES], on = ix.kids.get(f.id) ?? [];
        if (!Array.isArray(rows) || !rows.some((row) => num(row[0]) === was)) continue;
        // A floor with no room, a step high or less, is ground cover, walked as the open ground (import-eden
        // `on_floor`): it goes, and what stood on it stands on the open ground, lowered with it (a new id each).
        if (now <= STEP_MM && ix.ground && on.every((c) => c.fields?.[F.DEF] !== undefined && !(ix.kids.get(c.id) ?? []).length)) {
          for (const c of on) {
            const w = worldPose(ix, c.id), again = onGround(ix, c, [w.at[0], w.at[1] - (was - now) * 1000, w.at[2]], unit(w.q).map((v) => v * Q), 1 + ops.filter((o) => o.op === 'place').length);
            ops.push(...again.ops);
            ix.replaced.set(c.id, { place: again.ops[0], i: ix.current });
          }
          ops.push({ op: 'remove', node: f.id });
        } else ops.push({ op: 'set', node: f.id, field: F.SURFACES, value: rows.map((row) => (num(row[0]) === was ? [now, row[1]] : row)) });
      }
    }
    return said('ready', ops, only);
  }
  return { status: 'bad-op', detail: `no op ${op.op}`, ops: [] };
}

const plainKind = (k) => String(k ?? '').replace(/@.*$/, '');
/** One kind, written with or without its namespace and pin. */
const sameKind = (a, b) => { const [x, y] = [plainKind(a), plainKind(b)]; return x === y || ((!x.includes(':') || !y.includes(':')) && x.split(':').pop() === y.split(':').pop()); };
const lineOk = (t) => typeof t === 'string' && !!t.trim() && !/[\r\n]/.test(t);
/** Radians about +y as the wire's whole millidegrees, 0 to a turn. */
const mdegOf = (yaw) => ((Math.round((yaw * 180_000) / Math.PI) % 360_000) + 360_000) % 360_000;

/**
 * S01 (#6218): a `place` op. Already there when a thing goes by its name (an earlier run placed it); else one place,
 * in its parent: an id on the copy, or `{ entry: i }`, the place of op i of this file (`editsOf` names it).
 */
function placePlan(ix, op, lift) {
  const name = typeof op.name === 'string' ? op.name.trim() : '';
  const mine = { i: ix.current, kind: op.kind };
  const out = (r) => { mine.status = r.status; if (r.status === 'already') mine.id = r.id; return r; };
  const bad = (detail) => out({ status: 'bad-op', detail, ops: [] });
  if (!lineOk(name) || name.includes('/')) return bad('a place gives its name: one line of words, no /');
  if (ix.placing.has(name)) return { status: 'bad-op', detail: `op ${ix.placing.get(name).i} places ${name} already`, ops: [] };
  ix.placing.set(name, mine);
  if (typeof op.kind !== 'string' || !op.kind) return bad('a place gives its kind');
  const where = op.in ?? op.on;
  if ((op.in === undefined) === (op.on === undefined) || typeof where !== 'string' || where.trim() === name) return bad('a place gives in or on: a template name, <building>/<thing>, ground or an earlier place\'s name');
  if (op.at !== undefined && !(Array.isArray(op.at) && op.at.length === 3 && op.at.every((v) => Number.isFinite(Number(v))))) return bad('at is [x, y, z] m in the parent');
  if (op.at === undefined && op.on === undefined && op.slot === undefined) return bad('a place gives at, [x, y, z] m in the parent, or on, or a slot');
  if (op.yaw !== undefined && !Number.isFinite(op.yaw)) return bad('yaw is radians about +y');
  if (op.slot !== undefined && !(Number.isInteger(op.slot) && op.slot >= 0)) return bad('slot is a whole number');
  if (op.fields !== undefined && (!op.fields || typeof op.fields !== 'object' || Array.isArray(op.fields))) return bad('fields is {"<field number>": value}');
  if (op.title !== undefined && !lineOk(op.title)) return bad('a title is one line of words');
  if (op.aliases !== undefined && !(Array.isArray(op.aliases) && op.aliases.every(lineOk))) return bad('aliases are lines of words');
  // Placed by an earlier run: it goes by its name. Never guessed: several of that name are reported.
  const have = resolveName(ix, name);
  if (have.node) return out(sameKind(have.node.kind, op.kind) ? { status: 'already', id: have.node.id, ops: [] } : { status: 'kind-differs', id: have.node.id, detail: `${name} is ${have.node.kind}, not ${op.kind}`, ops: [] });
  if (have.status === 'ambiguous') return out({ ...have, ops: [] });
  // Its parent: a place earlier in the file, the open ground, or a name on the copy
  let parent, parentNode = null, parentKind;
  const earlier = ix.placing.get(where.trim());
  if (earlier && earlier !== mine) {
    if (earlier.id) parent = earlier.id;
    else if (earlier.status === 'ready') { parent = { entry: earlier.i }; parentKind = earlier.kind; }
    else return out({ status: 'parent-unplaced', detail: `its parent ${where} (op ${earlier.i}) is ${earlier.status}`, ops: [] });
  } else if (where === 'ground') {
    if (!ix.ground || !lift) return bad('this world has no open ground with heights (--terrain gives them)');
    parent = ix.ground.id;
  } else {
    const p = resolveName(ix, where, undefined, { rooms: true });
    if (!p.node) return out({ status: p.status, detail: `its parent: ${p.detail}`, ...(p.choices ? { choices: p.choices } : {}), ops: [] });
    parent = p.node.id;
  }
  if (typeof parent === 'string') { parentNode = ix.byId.get(parent); parentKind = parentNode?.kind; }
  // on: the parent's first slot a thing may take and nothing holds, as `place --on` picks it
  let slot = op.slot;
  if (op.on !== undefined && slot === undefined) {
    const entry = Object.entries(ix.kinds ?? {}).find(([k]) => sameKind(k, parentKind))?.[1];
    const held = new Set((parentNode ? ix.kids.get(parentNode.id) ?? [] : []).map((c) => c.pose?.slot).filter((s) => s !== undefined).map(Number));
    // describe gives each slot as what it admits (`["thing"]`, kinds by name); a kind's entry as `{admits, posture}`
    const takes = (s) => (Array.isArray(s) ? s.some((a) => a === 'thing' || sameKind(a, op.kind)) : s?.admits !== 'body' && !s?.posture);
    const free = Object.entries(entry?.slots ?? {}).find(([k, s]) => takes(s) && !held.has(Number(k)));
    if (!free) return out({ status: 'no-free-slot', detail: `${where} (${parentKind}) has no free slot for a thing${entry ? '' : ' known here'}`, ops: [] });
    slot = Number(free[0]);
  }
  const aliases = [name, ...(op.aliases ?? []).map((t) => t.trim()).filter((t) => t !== name)];
  const fields = { ...(op.fields ?? {}), [F.ALIASES]: { words: aliases.join('\n') }, ...(op.title !== undefined ? { [F.NAME]: { words: op.title.trim() } } : {}) };
  // On the open ground, `at`'s y is the height over the ground there, and it rests on the ground (as `onGround`)
  let atUm = op.at === undefined ? undefined : um(op.at), support;
  if (where === 'ground' && parent === ix.ground.id && atUm) {
    const h = lift(atUm[0], atUm[2]);
    if (h === null) return out({ status: 'off-the-ground', detail: `${op.at} is off the world's ground`, ops: [] });
    atUm = [atUm[0], atUm[1] + h, atUm[2]];
    if (Number(op.at[1]) === 0) support = { which: 1, node: ix.ground.id, height: 0 };
  } else if (atUm && slot === undefined && Number(op.at[1]) === 0 && /:(room|floor)$/.test(plainKind(parentKind)) && typeof parent === 'string') {
    // On a room's floor it rests on the room, as the template's things do
    support = { which: 1, node: parent, height: 0 };
  }
  const place = { op: 'place', name: 1, kind: op.kind, in: parent, ...(atUm ? { atUm } : {}), ...(slot !== undefined ? { slot } : {}), ...(op.yaw !== undefined ? { yaw: mdegOf(op.yaw) } : {}), ...(support ? { support } : {}), fields };
  return out({ status: 'ready', ops: [place], ...(typeof parent === 'object' ? { after: parent.entry } : {}) });
}

/** S01 (#6218): a `remove` op: the thing and what is in it. Gone already is `already`; one a Soul owns is refused here,
 *  as the world refuses one a Soul uses (BUILDSAFE). */
function removePlan(ix, op, r) {
  if (!r.node) {
    const gone = r.status === 'unresolved' && typeof op.node === 'string' && String(r.detail).startsWith('nothing here');
    return gone ? { status: 'already', detail: `nothing here is named ${op.node}: gone`, ops: [] } : { status: r.status, detail: r.detail, ...(r.choices ? { choices: r.choices } : {}), ops: [] };
  }
  const id = r.node.id, owned = [];
  for (const stack = [r.node]; stack.length;) {
    const n = stack.pop(), mark = n.fields?.[F.OWNER];
    // A Soul's id (an id value); 0 is none, `owner:god` and `group:<name>` are not a Soul's (`who_may::Owner`)
    if (mark && typeof mark === 'object') owned.push(n.id);
    stack.push(...(ix.kids.get(n.id) ?? []));
  }
  if (owned.length) return { status: 'refused', code: 'edit.owned', id, detail: `a Soul owns ${owned[0] === id ? op.node : `${owned.join(', ')} in it`}`, ops: [] };
  return { status: 'ready', id, ops: [{ op: 'remove', node: id }] };
}

/** K17 (#6068): `about`'s fields, as `souls-god.mjs` `about` sets them: title 4, aliases 101, description 106. */
export const ABOUT_FIELDS = { title: 4, aliases: 101, what: 106 };

/**
 * An `about` op: the creator's words for `n` (its title, aliases and description, each optional), as `about` sets
 * them. A field that holds no creator's words (an import's name, or nothing) is set; one that holds these words
 * already sends nothing; one whose creator's words differ was changed since and is kept (`changed-since`).
 */
function aboutPlan(ix, n, op) {
  const want = {};
  const line = (t) => (typeof t === 'string' && t.trim() && !/[\r\n]/.test(t) ? t.trim() : null);
  if (op.title !== undefined) want.title = line(op.title);
  if (op.aliases !== undefined) want.aliases = Array.isArray(op.aliases) && op.aliases.every(line) ? [...new Set(op.aliases.map(line))].join('\n') : null;
  if (op.what !== undefined) want.what = typeof op.what === 'string' && op.what.trim() ? op.what.trim() : null;
  const bad = Object.keys(want).filter((k) => want[k] === null || (k === 'aliases' && !want[k]));
  if (!Object.keys(want).length || bad.length) return { status: 'bad-op', id: n.id, detail: `about gives title, aliases or what as words${bad.length ? `, not ${bad.join(', ')}` : ''}`, ops: [] };
  const ops = [], kept = [];
  for (const [k, words] of Object.entries(want)) {
    const f = n.fields?.[ABOUT_FIELDS[k]];
    const now = Array.isArray(f?.map) && f.map.length === 1 ? ix.words?.[f.map[0][1]?.id] : undefined;
    if (typeof now === 'string' && now.trim() === words) continue;
    if (typeof now === 'string') { kept.push(k); continue; }
    ops.push({ op: 'set', node: n.id, field: ABOUT_FIELDS[k], value: { words } });
  }
  const detail = kept.length ? `kept the creator's own ${kept.join(', ')}` : undefined;
  return { status: ops.length ? 'ready' : kept.length ? 'changed-since' : 'already', id: n.id, ops, ...(detail ? { detail } : {}) };
}

/** A step, mm: a floor no higher is ground cover (`sim::ground::STEP`, import-eden `BODY_SPAN.0`). */
export const STEP_MM = 220;

/** `n` placed again on the open ground at `atUm` (the ground's frame is the world's), turned `q`, with its fields: the
 *  place named `name`, then the sets of fields too deep for a place; and the fields not carried. */
function onGround(ix, n, atUm, q, name) {
  const fields = {}, dropped = [];
  for (const [k, v] of Object.entries(n.fields ?? {})) { const b = batchValue(v, new Map(), ix.words ?? {}); if (b === null) dropped.push(Number(k)); else fields[k] = b; }
  const deep = Object.keys(fields).filter((k) => depthOf(fields[k]) > PLACE_DEPTH).map((k) => { const value = fields[k]; delete fields[k]; return { op: 'set', node: name, field: Number(k), value }; });
  return { ops: [{ op: 'place', name, kind: n.kind, in: ix.ground.id, atUm: atUm.map(Math.round), orientation: signed(q.map(Math.round)), support: { which: 1, node: ix.ground.id, height: 0 }, fields }, ...deep], dropped };
}

/** The file's ops planned on the copy, in order: `[{ i, op, node, status, id?, ops, with?, detail? }]`; an op whose
 *  thing an earlier op places again goes `with` that op. */
export function planOf(batch, world, lift, kinds = {}) {
  const ix = { ...indexOf(world), words: world.words ?? {}, replaced: new Map(), placing: new Map(), kinds, current: 0 };
  return batch.ops.map((op, i) => { ix.current = i; return { i, op: op.op, node: op.node ?? op.name, ...planOp(ix, op, lift) }; });
}

/** The ready entries grouped in edits of at most `most` operations, file order. */
function groupsOf(plan, most) {
  const groups = [];
  let cur = null;
  for (const e of plan.filter((x) => x.status === 'ready' && x.with === undefined)) {
    if (!cur || cur.n + e.ops.length > most) groups.push((cur = { entries: [], n: 0 }));
    cur.entries.push(e);
    cur.n += e.ops.length;
  }
  return groups;
}

/** One edit's operations: each place named within the edit; a place in one an earlier op of the file places (S01)
 *  names that place, in this edit, or its id (`placed`, by op) once an earlier edit placed it. */
function opsOfEdit(entries, placed = new Map()) {
  const ops = [], names = new Map();
  for (const e of entries) {
    const base = ops.filter((o) => o.op === 'place').length;
    if (e.ops.some((o) => o.op === 'place')) names.set(e.i, base + 1);
    const parent = (o) => (o.in && typeof o.in === 'object' ? { in: names.get(o.in.entry) ?? placed.get(o.in.entry) ?? o.in } : {});
    ops.push(...e.ops.map((o) => (o.op === 'place' ? { ...o, name: o.name + base, ...parent(o) } : o.op === 'set' && typeof o.node === 'number' ? { ...o, node: o.node + base } : o)));
  }
  return { ops, names };
}

/** The ready entries in edits of at most `most` operations, file order; each place's name is its own in its edit. */
export function editsOf(plan, most = OPS_MOST, placed = new Map()) {
  return groupsOf(plan, most).map((g) => ({ entries: g.entries, ...opsOfEdit(g.entries, placed) }));
}

/** Whether every place of `entries` has its parent: in these entries, or placed already (`placed`). */
const parentsKnown = (entries, placed) => entries.every((e) => e.after === undefined || placed.has(e.after) || entries.some((x) => x.i === e.after));

/**
 * Sends the plan's edits through `ask` (the daemon), in file order; an edit refused is sent again one entry at a time.
 * `verb` `check` (a dry run) checks each on the copy instead: nothing is sent, and what would be sent is each entry's
 * `sends`. A place whose parent an earlier op places is sent once that op's edit placed it (the answer's names).
 */
export async function sendPlan(plan, ask, verb = 'edit') {
  let edits = 0;
  const placed = new Map(), dry = verb === 'check';
  const unplaced = (e) => Object.assign(e, dry ? { sends: e.ops, detail: `checked when sent: op ${e.after}, its parent, is placed by an earlier edit` } : { status: 'parent-unplaced', detail: `op ${e.after}, its parent, was not placed` });
  const took = (a, names, entries) => { for (const e of entries) if (names.has(e.i) && a.names?.[names.get(e.i)] !== undefined && e.op === 'place') placed.set(e.i, (e.id = a.names[names.get(e.i)])); };
  const outcome = (a) => (a.ok ? { status: dry ? 'ready' : 'applied' } : a.code === 'edit.unanswered' ? { status: 'unanswered', detail: 'the world did not answer in time: run --dry-run to see whether it landed (already) or not (ready)' } : { status: 'refused', code: a.code, ...(a.detail ? { detail: a.detail } : {}) });
  for (const group of groupsOf(plan, OPS_MOST)) {
    const entries = [];
    for (const e of group.entries) if (parentsKnown([e, ...entries], placed)) entries.push(e); else unplaced(e);
    if (!entries.length) continue;
    const { ops, names } = opsOfEdit(entries, placed);
    if (dry) for (const e of entries) e.sends = opsOfEdit([e], placed).ops;
    const a = await ask({ op: verb, ops });
    edits++;
    if (a.ok) { took(a, names, entries); for (const e of entries) Object.assign(e, outcome(a)); continue; }
    // Not answered in the daemon's time, it may still land: never sent again; a dry run says which ops did.
    if (a.code === 'edit.unanswered') { for (const e of entries) Object.assign(e, outcome(a)); continue; }
    if (entries.length === 1) { Object.assign(entries[0], outcome(a)); continue; }
    for (const e of entries) {
      if (!parentsKnown([e], placed)) { unplaced(e); continue; }
      const one = opsOfEdit([e], placed);
      const b = await ask({ op: verb, ops: one.ops });
      edits++;
      if (b.ok) took(b, one.names, [e]);
      Object.assign(e, outcome(b));
    }
  }
  for (const e of plan) if (e.with !== undefined && e.status === 'ready' && !dry) { const by = plan.find((x) => x.i === e.with); e.status = by.status; if (by.code) e.code = by.code; }
  return edits;
}

/** The open ground's height at (x, z) µm on an export (null off it), as the engine reads it (`terrain/terrain.mjs`).
 *  `terrain` (`{ tileSize, tiles }`, the `--terrain` file) gives the tiles to a copy whose ground came without them. */
export async function liftOf(world, terrain = null) {
  let g = world.nodes.find((n) => n.fields?.[F.TILES] !== undefined);
  if (!g && terrain) {
    const bare = world.nodes.find((n) => n.fields?.[F.TILE_SIZE] !== undefined);
    if (!bare) return null;
    if (num(terrain.tileSize) !== num(bare.fields[F.TILE_SIZE]) || !Array.isArray(terrain.tiles)) throw Object.assign(new Error(`the terrain file's tiles are ${terrain.tileSize} mm, the ground's ${bare.fields[F.TILE_SIZE]} mm`), { code: 'named.terrain' });
    g = { fields: { [F.TILE_SIZE]: bare.fields[F.TILE_SIZE], [F.TILES]: terrain.tiles } };
  }
  if (!g) return null;
  const { heightAt } = await import('./terrain/terrain.mjs');
  const tiles = g.fields[F.TILES].map(([tx, tz, h, c]) => {
    const b = Buffer.from(h.hex, 'hex'), heights = new Int32Array(b.length / 4);
    for (let i = 0; i < heights.length; i++) heights[i] = b.readInt32LE(i * 4);
    return { tx: num(tx), tz: num(tz), heights, classes: new Uint8Array(Buffer.from(c.hex, 'hex')) };
  });
  const tileMm = num(g.fields[F.TILE_SIZE]);
  return (x, z) => { const h = heightAt(tiles, tileMm, BigInt(Math.round(x)), BigInt(Math.round(z))); return h === null ? null : Number(h); };
}

/** One op's line as printed: where it is in the file, its name, its id and its outcome. */
const lineOf = (e) => ({ i: e.i, op: e.op, node: e.node, ...(e.id ? { id: e.id } : {}), status: e.status, ...(e.code ? { code: e.code } : {}), ...(e.detail ? { detail: e.detail } : {}), ...(e.choices ? { choices: e.choices } : {}), ...(e.sends ? { sends: e.sends } : {}) });

/**
 * `apply-batch <file> [--dry-run] [--terrain <file>]`: the file resolved on the copy (`ask` export), each op's line given to `print`,
 * then sent unless dry. The summary: counts by outcome and the edits sent.
 */
export async function runNamed({ file, dry, terrain: terrainFile = null }, ask, print) {
  let batch;
  try { batch = JSON.parse(readFileSync(file, 'utf8')); } catch (e) { return { ok: false, code: 'named.file', detail: `${file}: ${e.code ?? e.message}` }; }
  if (batch?.schema !== SCHEMA || !Array.isArray(batch.ops) || !batch.ops.length) return { ok: false, code: 'named.format', detail: `a ${SCHEMA} file with a list of ops` };
  const tmp = mkdtempSync(join(tmpdir(), 'named-batch-'));
  let world;
  try {
    const out = join(tmp, 'world.souls.json'), x = await ask({ op: 'export', file: out });
    if (x.ok === false) return x;
    world = JSON.parse(readFileSync(out, 'utf8'));
  } finally { rmSync(tmp, { recursive: true, force: true }); }
  let terrain = null, lift;
  if (terrainFile) try { terrain = JSON.parse(readFileSync(terrainFile, 'utf8')); } catch (e) { return { ok: false, code: 'named.terrain', detail: `${terrainFile}: ${e.code ?? e.message}` }; }
  try { lift = await liftOf(world, terrain); } catch (e) { return { ok: false, code: e.code ?? 'named.terrain', detail: e.message }; }
  // A place `on` a thing takes its first free slot: the kinds' slots, as describe gives them
  let kinds = {};
  if (batch.ops.some((o) => o?.op === 'place' && o.on !== undefined && o.slot === undefined)) {
    const d = await ask({ op: 'describe' });
    if (d.ok === false) return d;
    kinds = d.kinds ?? {};
  }
  const plan = planOf(batch, world, lift, kinds);
  // A dry run sends nothing: each edit is checked on the copy, as the world would check it
  const edits = await sendPlan(plan, ask, dry ? 'check' : 'edit');
  for (const e of plan) print(lineOf(e));
  const counts = {};
  for (const e of plan) counts[e.status] = (counts[e.status] ?? 0) + 1;
  const left = plan.filter((e) => !['applied', 'already', 'ready'].includes(e.status)).length;
  return { ok: left === 0, dryRun: !!dry, schema: SCHEMA, world: batch.world ?? null, ops: plan.length, counts, ...(dry ? { checks: edits } : { edits }) };
}
