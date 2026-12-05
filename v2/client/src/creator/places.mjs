// A creator names a place (K14, #6064; the catalog design, docs/design/soul-catalog.md sections 3 and 5): "this room
// is the cinema" becomes an `eden:place` every Soul's `find` reaches by its name and aliases. The place always stands
// under the open ground, also when it is a room inside a building, as `shapes.mjs` lays a place by its shape; inside
// a building it names the building and the storey (field 107), so nothing in the building's tree changes. Made on the
// daemon's copy and sent as any edit is: checked, committed or refused whole, logged and undoable.
//
//   name-place '<name>' <where> [--alias '<a>' ...] [--what '<words>']    a new named place
//   reshape <place id> <where>                                            its outline (and building) again
//
// where is one of:
//   --around <id> [<id> ...] [--pad m]       the box round those things, padded (1.5 m); their building and storey
//   --here <soul> [--size w,d]               a box (6 by 6 m) round where that Soul stands, on its floor
//   --rect cx,cz,w,d | --circle cx,cz,r | --area '[[x,z],...]' [--in <building> [--level n]]   metres, the world's frame
//
// Its words change with `about <id> --title | --alias | --what`, and `remove <id>` removes it. A place does not ride
// with its building, since it is not under it: `withRiders` adds the same move or removal for every place whose
// field 107 names a node a batch moves or removes.

import { shapeOf, shapeOps } from './shapes.mjs';
import { framesOf, put, spotsOf } from './things.mjs';

export const PLACE_VERBS = ['name-place', 'reshape'];
/** A named place's fields (the design's section 3): name, aliases and description as words, the outline in mm in the
 *  world's frame, and the building and storey it is in. */
export const F = { NAME: 4, ALIASES: 101, WHAT: 106, OUTLINE: 11, IN: 107, LEVEL: 5 };
/** The padding round things (m), a box round a Soul (m), and the most words a field takes (`replica` WORDS_MOST). */
export const PAD_M = 1.5, SIZE_M = [6, 6], NAME_MOST = 120, ALIASES_MOST = 64, WHAT_MOST = 2000;
/** The most things an answer lists as held. */
export const HOLDS_MOST = 24;
const HOW = "name-place '<name>' (--around <id> ... [--pad m] | --here <soul> [--size w,d] | --rect cx,cz,w,d | --circle cx,cz,r | --area '[[x,z],...]' [--in <building> [--level n]]) [--alias '<a>' ...] [--what '<words>']";
const RESHAPE = 'reshape <place id> (--around <id> ... | --here <soul> [--size w,d] | --rect | --circle | --area [--in <building> [--level n]])';

const no = (code, detail) => ({ ok: false, code, detail });
const usage = (detail) => Object.assign(new Error(detail), { code: 'usage' });
const plain = (k) => String(k).split('@')[0];
const isFloor = (n) => /:floor$/.test(plain(n?.kind));
const round2 = (v) => Math.round(v * 100) / 100 + 0;
const line = (t) => (typeof t === 'string' && t.trim() && !/[\r\n]/.test(t) ? t.trim() : null);

/** The words of `name-place` or `reshape` as the daemon reads them. */
export function placeVerbOf(verb, words) {
  const args = [...words], out = { verb };
  const take = (k) => { const i = args.indexOf(k); if (i < 0) return undefined; const v = args[i + 1]; args.splice(i, 2); return v; };
  const k = args.indexOf('--around');
  if (k >= 0) {
    let j = k + 1;
    while (j < args.length && !String(args[j]).startsWith('--')) j++;
    out.around = args.slice(k + 1, j);
    args.splice(k, j - k);
  }
  for (const f of ['pad', 'here', 'size', 'rect', 'circle', 'area', 'in', 'level', 'what']) { const v = take(`--${f}`); if (v !== undefined) out[f] = v; }
  const aliases = [];
  for (let a; (a = take('--alias')) !== undefined;) aliases.push(a);
  if (aliases.length) out.aliases = aliases;
  if (args.length !== 1 || String(args[0]).startsWith('--')) throw usage(verb === 'reshape' ? RESHAPE : HOW);
  if (verb === 'reshape') {
    if (aliases.length || out.what !== undefined) throw usage(`${RESHAPE}: its words change with about <id> --title | --alias | --what`);
    out.ref = args[0];
  } else out.name = args[0];
  return out;
}

/** An id as a batch writes it inside a value: `[{hex: scope}, counter]`. */
const idValue = (id) => { const [scope, counter] = String(id).split('-'); return [{ hex: scope }, Number(counter)]; };
/** Field 107's value: `[[scope, counter], level]`, or `[[scope, counter]]` for every storey. */
const inValue = (at) => [idValue(at.in), ...(at.level !== undefined ? [at.level] : [])];
/** A box of `w` by `d` m round (x, z), as its four corners. */
const box = (x0, z0, x1, z1) => [[x0, z0], [x1, z0], [x1, z1], [x0, z1]];
const pairOf = (v, flag) => {
  const p = String(v ?? '').split(',').map(Number);
  return p.length === 2 && p.every((n) => n > 0 && n <= 500) ? p : no('place.point', `--${flag} w,d in metres, more than 0 and at most 500, not ${v}`);
};

/**
 * Where `w` points, on `nodes` (an export of the copy) and `rows` (the copy's rows, for Souls' bodies): `{ area: [[x,
 * z] m, ...], in?: <building id>, level?: n }`, or a refusal by name. Every way ends as coordinates in the world's frame.
 */
export function pointed(w, { nodes, rows = [] }) {
  const shaped = ['rect', 'circle', 'area'].filter((k) => w[k] !== undefined);
  const ways = [w.around !== undefined, w.here !== undefined, shaped.length > 0].filter(Boolean).length;
  if (ways !== 1) return no('place.point', 'point one way: --around <id> ..., --here <soul>, or --rect | --circle | --area');
  if (w.pad !== undefined && w.around === undefined) return no('place.point', '--pad goes with --around');
  if (w.size !== undefined && w.here === undefined) return no('place.point', '--size goes with --here');
  if ((w.in !== undefined || w.level !== undefined) && !shaped.length) return no('place.point', '--in and --level go with --rect, --circle or --area; --around and --here take the building of what they name');
  const byId = new Map(nodes.map((n) => [n.id, n])), frame = framesOf(nodes);
  /** The building and storey a node stands on: its nearest floor's thing and level; none on the open ground. */
  const storey = (id) => {
    for (let n = byId.get(String(id)); n; n = byId.get(n.parent)) if (isFloor(n)) return { in: n.parent, level: Number(n.fields?.[F.LEVEL] ?? 0) };
    return {};
  };
  if (w.around !== undefined) {
    const ids = w.around.map(String), missing = ids.filter((id) => !byId.has(id));
    if (!ids.length || missing.length) return no('place.where', `--around names things describe lists: no ${missing.join(', ') || 'id'} here`);
    const pad = w.pad === undefined ? PAD_M : Number(w.pad);
    if (!(pad >= 0 && pad <= 50)) return no('place.point', `--pad is 0 to 50 m, not ${w.pad}`);
    const spots = spotsOf(nodes), at = ids.map((id) => spots.get(id));
    const xs = at.map((s) => s.x), zs = at.map((s) => s.z);
    const storeys = ids.map(storey), buildings = new Set(storeys.map((s) => s.in ?? null));
    if (buildings.size > 1) return no('place.apart', 'those things are in different buildings (or some on the open ground): name things in one');
    const levels = new Set(storeys.map((s) => s.level));
    const area = box(Math.min(...xs) - pad, Math.min(...zs) - pad, Math.max(...xs) + pad, Math.max(...zs) + pad);
    return { area, ...(storeys[0].in ? { in: storeys[0].in, ...(levels.size === 1 ? { level: storeys[0].level } : {}) } : {}) };
  }
  if (w.here !== undefined) {
    const want = String(w.here), lower = want.toLowerCase(), bare = want.replace(/^s_/, '');
    const body = rows.find((r) => r.soul && (r.soul === want || r.soul === bare || r.id === want)) ?? rows.find((r) => r.soul && String(r.name ?? '').toLowerCase() === lower);
    const parent = body && byId.get(body.parent);
    if (!body || !Array.isArray(body.pos) || !parent) return no('place.no-soul', `no Soul ${want} stands in this world now: give its id or name as status or look shows it`);
    const size = w.size === undefined ? SIZE_M : pairOf(w.size, 'size');
    if (size.ok === false) return size;
    const p = put(frame(parent), Number(body.pos[0]) / 1e6, Number(body.pos[2]) / 1e6);
    return { area: box(p.x - size[0] / 2, p.z - size[1] / 2, p.x + size[0] / 2, p.z + size[1] / 2), ...storey(body.parent) };
  }
  const s = shapeOf(w);
  if (s.ok === false) return s;
  if (w.level !== undefined && w.in === undefined) return no('place.level', '--level goes with --in <building>');
  if (w.in === undefined) return { area: s.area };
  const b = byId.get(String(w.in));
  if (!b) return no('place.where', `--in names a building describe lists: no ${w.in} here`);
  const levels = nodes.filter((n) => n.parent === b.id && isFloor(n)).map((n) => Number(n.fields?.[F.LEVEL] ?? 0));
  if (!levels.length) return no('place.not-a-building', `${w.in} has no floors: --in names a building`);
  if (w.level === undefined) return { area: s.area, in: b.id };
  if (!/^-?\d+$/.test(String(w.level)) || !levels.includes(Number(w.level))) return no('place.level', `${w.in} has levels ${[...new Set(levels)].sort((a, c) => a - c).join(', ')}, not ${w.level}`);
  return { area: s.area, in: b.id, level: Number(w.level) };
}

/** Whether (x, z) is inside the ring `pts` ([[x, z], ...], the same units). */
function inside(pts, x, z) {
  let yes = false;
  for (let i = 0, j = pts.length - 1; i < pts.length; j = i++) {
    const [xi, zi] = pts[i], [xj, zj] = pts[j];
    if ((zi > z) !== (zj > z) && x < ((xj - xi) * (z - zi)) / (zj - zi) + xi) yes = !yes;
  }
  return yes;
}

/** What a place at `at` holds on `nodes`: the things and Souls whose spot is inside its outline, under its building and
 *  on its storey when it names them. `{ count, things: [{ id, name?, kind }] }`, at most HOLDS_MOST listed. */
export function holdsOf(at, { nodes, rows = [] }) {
  const byId = new Map(nodes.map((n) => [n.id, n])), spots = spotsOf(nodes), frame = framesOf(nodes), names = new Map(rows.map((r) => [r.id, r.name]));
  const on = (id) => {
    if (at.in === undefined) return true;
    for (let n = byId.get(String(id)); n; n = byId.get(n.parent)) if (isFloor(n)) return n.parent === at.in && (at.level === undefined || Number(n.fields?.[F.LEVEL] ?? 0) === at.level);
    return false;
  };
  const out = [];
  for (const n of nodes) {
    if (n.parent === null || n.id === at.in || /:(ground|floor|place|extent|room|world)$/.test(plain(n.kind))) continue;
    const s = spots.get(n.id);
    if (inside(at.area, s.x, s.z) && on(n.parent)) out.push({ id: n.id, ...(names.get(n.id) ? { name: names.get(n.id) } : {}), kind: plain(n.kind) });
  }
  for (const r of rows) {
    const parent = r.soul && Array.isArray(r.pos) ? byId.get(r.parent) : null;
    if (!parent) continue;
    const p = put(frame(parent), Number(r.pos[0]) / 1e6, Number(r.pos[2]) / 1e6);
    if (inside(at.area, p.x, p.z) && on(r.parent)) out.push({ id: r.id, ...(r.name ? { name: r.name } : {}), kind: 'soul' });
  }
  return { count: out.length, things: out.slice(0, HOLDS_MOST) };
}

/** The answer's view of a place at `at`: its outline (m), size, building and storey, and what it holds. */
function viewOf(at, world) {
  const xs = at.area.map((p) => p[0]), zs = at.area.map((p) => p[1]);
  const size = [round2(Math.max(...xs) - Math.min(...xs)), round2(Math.max(...zs) - Math.min(...zs))];
  const middle = [round2((Math.max(...xs) + Math.min(...xs)) / 2), round2((Math.max(...zs) + Math.min(...zs)) / 2)];
  return { outline: at.area.map((p) => p.map(round2)), middle, size, ...(at.in ? { in: at.in } : {}), ...(at.level !== undefined ? { level: at.level } : {}), holds: holdsOf(at, world) };
}
const said = (v) => `${v.size[0]} x ${v.size[1]} m round ${v.middle[0]}, ${v.middle[1]}${v.in ? ` in ${v.in}${v.level !== undefined ? ` level ${v.level}` : ''}` : ''}, holding ${v.holds.count}`;

/**
 * The batch `name-place` or `reshape` (`placeVerbOf`) makes on the copy: `nodes` an export of it, `rows` its rows,
 * `ground` the open ground's id, `kind` the world's `eden:place`. Gives { ops, says, place } or a refusal by name.
 */
export function placeOps(kind, w, { nodes, rows = [], ground }) {
  const at = pointed(w, { nodes, rows });
  if (at.ok === false) return at;
  if (w.verb === 'reshape') {
    const p = nodes.find((n) => n.id === String(w.ref));
    if (!p || plain(p.kind) !== 'eden:place') return no('place.where', `${w.ref} is not a named place: describe lists them (kind eden:place)`);
    const ops = [{ op: 'set', node: p.id, field: F.OUTLINE, value: at.area.map(([x, z]) => [Math.round(x * 1000), Math.round(z * 1000)]) }];
    if (at.in) ops.push({ op: 'set', node: p.id, field: F.IN, value: inValue(at) });
    else if (p.fields?.[F.IN] !== undefined) ops.push({ op: 'set', node: p.id, field: F.IN, value: false });
    const view = { id: p.id, ...viewOf(at, { nodes, rows }) };
    return { ops, says: `reshaped ${p.id}: ${said(view)}`, place: view };
  }
  const name = line(w.name);
  if (!name || name.length > NAME_MOST) return no('place.words', `a place's name is one line of 1 to ${NAME_MOST} characters`);
  const aliases = (w.aliases ?? []).map(line);
  if (aliases.some((a) => !a) || aliases.length > ALIASES_MOST) return no('place.words', `aliases are 1 to ${ALIASES_MOST} lines of words`);
  const what = w.what === undefined ? undefined : String(w.what).trim();
  if (what !== undefined && (!what || Buffer.byteLength(what) > WHAT_MOST)) return no('place.words', `--what is 1 to ${WHAT_MOST} bytes of words`);
  // The open ground: the node holding the tiles, else the one of kind `*:ground` (a flat ground holds none).
  const under = ground ?? nodes.find((n) => /:ground$/.test(plain(n.kind)))?.id;
  if (!under) return no('place.no-ground', 'this world has no open ground: a named place stands on it');
  const fields = {
    [F.NAME]: { words: name },
    ...(aliases.length ? { [F.ALIASES]: { words: [...new Set(aliases)].join('\n') } } : {}),
    ...(what ? { [F.WHAT]: { words: what } } : {}),
    ...(at.in ? { [F.IN]: inValue(at) } : {}),
  };
  const s = shapeOps(kind, { area: JSON.stringify(at.area), fields }, under);
  if (s.ok === false) return s;
  const view = viewOf(at, { nodes, rows });
  return { ops: s.ops, says: `named ${name}: ${said(view)}`, place: view };
}

/**
 * `ops` with, for each move or removal of a node, the same for every named place whose field 107 names that node or
 * a building under it (a kiosk on a hall's floor, a building on a deck); a place stands under the open ground, so it
 * does not ride with its building by itself. A removal removes it; a move carries its outline rigidly as the moved
 * node's frame moves and turns. `nodes` is an export of the copy as it is before the batch.
 */
export function withRiders(nodes, ops) {
  if (!Array.isArray(ops) || !ops.some((o) => o?.op === 'move' || o?.op === 'remove')) return ops;
  const places = nodes.filter((n) => plain(n.kind) === 'eden:place' && Array.isArray(n.fields?.[F.IN]) && n.fields[F.IN][0]?.id);
  if (!places.length) return ops;
  const byId = new Map(nodes.map((n) => [n.id, n])), frame = framesOf(nodes), out = [...ops];
  const removed = new Set(ops.filter((o) => o?.op === 'remove').map((o) => String(o.node)));
  const reshaped = new Set(ops.filter((o) => o?.op === 'set' && Number(o.field) === F.OUTLINE).map((o) => String(o.node)));
  for (const o of ops) {
    if (o?.op !== 'move' && o?.op !== 'remove') continue;
    const id = String(o.node), n = byId.get(id);
    /** Whether building `b` is the moved or removed node, or stands under it. */
    const within = (b) => { for (let x = byId.get(b); x; x = byId.get(x.parent)) if (x.id === id) return true; return false; };
    for (const p of places.filter((q) => within(q.fields[F.IN][0].id) && !removed.has(q.id))) {
      if (o.op === 'remove') { out.push({ op: 'remove', node: p.id }); removed.add(p.id); continue; }
      const to = movedFrame(o, n, byId, frame);
      const ring = p.fields[F.OUTLINE];
      if (!to || reshaped.has(p.id) || !Array.isArray(ring)) continue;
      const from = frame(n), c = Math.cos(from.yaw), s = Math.sin(from.yaw);
      const value = ring.map(([X, Z]) => {
        const dx = Number(X) / 1000 - from.x, dz = Number(Z) / 1000 - from.z;
        const q = put(to, dx * c - dz * s, dx * s + dz * c);
        return [Math.round(q.x * 1000), Math.round(q.z * 1000)];
      });
      out.push({ op: 'set', node: p.id, field: F.OUTLINE, value });
      reshaped.add(p.id);
    }
  }
  return out;
}

const yawOf = (o) => (Array.isArray(o) ? 2 * Math.atan2(Number(o[2]), Number(o[0])) : 0);
/** The frame a move op `o` gives node `n` on the open ground, or null when it names no spot. */
function movedFrame(o, n, byId, frame) {
  if (!n?.pose) return null;
  const local = Array.isArray(o.atUm) ? o.atUm.map((v) => Number(v) / 1e6) : Array.isArray(o.at) ? o.at.map((v) => Number(v) / 1000) : null;
  if (!local) return null;
  // As the world reads a move (`replica` `spot_of`): its yaw, else its orientation, else no turn at all.
  const turn = o.yaw !== undefined ? (Number(o.yaw) / 1000) * (Math.PI / 180) : o.orientation ? yawOf(o.orientation) : 0;
  const base = n.parent === null ? { x: 0, z: 0, yaw: 0 } : frame(byId.get(n.parent));
  return { ...put(base, local[0], local[2]), yaw: base.yaw + turn };
}
