// Who was where in a span of a new-engine world's history (0.135 P3a), for the camera's planner. It plays the history
// with the old page's own history worker (apps/web/src/v2-engine/history-worker.ts: V4's bundle walk, applied on the
// replica's WASM) in this process, from the world's `history/` folder on disk or its address, and turns each bundle's
// body samples into places in the world frame. Nothing is sent to a world; a stopped world's folder is enough.
//
//   const { places, nodes } = await placesIn({ history: '<world folder>/history/', fromUs, toUs });
import { existsSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { REPO_ROOT } from '../lib/paths.mjs';
import { REPLICA_PKG } from '../playtest/arena/new-engine/seat.mjs';
import { hookOnce } from '../playtest/observer/new-engine/stream.mjs';

const WORKER = join(REPO_ROOT, 'apps/web/src/v2-engine/history-worker.ts');
const Q = 2 ** 30;

/** A rotation `[w, x, y, z]` (units of 2^30, the stream's) applied to `v`. */
export function rotate(q, v) {
  const [w, x, y, z] = q.map((c) => c / Q), [vx, vy, vz] = v;
  const tx = 2 * (y * vz - z * vy), ty = 2 * (z * vx - x * vz), tz = 2 * (x * vy - y * vx);
  return [vx + w * tx + (y * tz - z * ty), vy + w * ty + (z * tx - x * tz), vz + w * tz + (x * ty - y * tx)];
}
const mul = (a, b) => { const [aw, ax, ay, az] = a.map((c) => c / Q), [bw, bx, by, bz] = b.map((c) => c / Q);
  return [aw * bw - ax * bx - ay * by - az * bz, aw * bx + ax * bw + ay * bz - az * by, aw * by - ax * bz + ay * bw + az * bx, aw * bz + ax * by - ay * bx + az * bw].map((c) => c * Q); };

/** Each node's frame in the world: `{pos µm, rot}` composed up its parents. */
export function frames(nodes) {
  const byId = new Map(nodes.map((n) => [n.id, n])), done = new Map();
  const of = (id, depth = 0) => {
    if (done.has(id)) return done.get(id);
    const n = byId.get(id);
    if (!n || depth > 64) return { pos: [0, 0, 0], rot: [Q, 0, 0, 0] };
    const p = n.parent ? of(n.parent, depth + 1) : { pos: [0, 0, 0], rot: [Q, 0, 0, 0] };
    const r = rotate(p.rot, n.pos), f = { pos: [p.pos[0] + r[0], p.pos[1] + r[1], p.pos[2] + r[2]], rot: mul(p.rot, n.rot ?? [Q, 0, 0, 0]) };
    done.set(id, f);
    return f;
  };
  return of;
}

/** A body's sample (`[body, frame, slot, at µs, x, y, z µm]`) as a place in metres in the world frame. */
export function placeOf(sample, frameOf) {
  const [body, frame, , at, x, y, z] = sample, f = frameOf(frame), r = rotate(f.rot, [x, y, z]);
  return { id: body, at, p: [(f.pos[0] + r[0]) / 1e6, (f.pos[1] + r[1]) / 1e6, (f.pos[2] + r[2]) / 1e6] };
}

/** A seek as the history worker takes it (apps/web/src/v2-engine/history-worker.ts `onmessage`). `now`: the world's time
 *  now (world time is wall time), the last day the worker's walk may ask for (#5144). Without it every seek found no day
 *  at all ("no history in the year before …", #5780). */
export const seekMessage = ({ base, seq, at, toUs, nowMs = Date.now() }) => ({ base, seq, at, now: Math.max(toUs, nowMs * 1000) });

/** The places one seek of the history worker gives within [fromUs, toUs]: on the first seek the moment's own (each body
 *  where it stands), then the bundle's opening samples and every sample of its timeline's transitions (each move a body
 *  made in the bundle; without them a body would seem to move once a bundle, #5780). */
export function placesOfSeek(s, { fromUs, toUs, first = false, at = fromUs }) {
  const frameOf = frames(s.nodes), out = [], keep = (smp) => smp[3] >= fromUs && smp[3] <= toUs;
  if (first) for (const nd of s.nodes) if (nd.kind.startsWith('souls:body') && nd.parent) out.push(placeOf([nd.id, nd.parent, null, at, ...nd.pos], frameOf));
  for (const smp of [...s.samples, ...(s.timeline?.transitions ?? []).flatMap((t) => t.samples ?? [])]) if (keep(smp)) out.push(placeOf(smp, frameOf));
  return out;
}

let n = 0;
/** The places of every body in [fromUs, toUs], with the moment's nodes. `history`: a folder or an address ending in `/`.
 *  `last`: where the last seek was; `start`, `length`: that bundle's span (µs); `next`: the start of the bundle after it
 *  (null: none written yet). */
export async function placesIn({ history, fromUs, toUs, pkg = REPLICA_PKG }) {
  hookOnce(pkg);
  const base = /^https?:/.test(history) ? new URL(history).href : pathToFileURL(resolve(history) + '/').href;
  if (!/^https?:/.test(history) && !existsSync(join(resolve(history), 'header'))) throw Error(`no history at ${history} (a world writes it with a store: startWorld({history}))`);
  const self = { onmessage: null, postMessage: (m) => waiting?.(m) };
  let waiting = null;
  globalThis.self = self;
  await import(`${pathToFileURL(WORKER).href}?history=${++n}`);
  const seek = (at, seq) => new Promise((ok, no) => { waiting = (m) => (m.t === 'seeked' ? ok(m.s) : no(Error(m.message))); self.onmessage({ data: seekMessage({ base, seq, at, toUs }) }); });
  const places = [];
  let nodes = null, at = fromUs, seq = 0, next = null, start = null, length = null;
  for (let i = 0; i < 1000; i++) {
    const s = await seek(at, ++seq);
    nodes ??= s.nodes;
    places.push(...placesOfSeek(s, { fromUs, toUs, first: i === 0, at }));
    next = s.next; start = s.start; length = s.length;
    if (s.next === null || s.next > toUs || s.next <= at) break;
    at = s.next;
  }
  return { places, nodes: nodes ?? [], last: at, next, start, length };
}

/** A world's things as its public stream draws them (0.135 P7), in the shape of its facts' things (`obstaclesOfFacts`):
 *  each node that carries solids (import-eden's field 12, mm in its own frame), with its frame in the world, mm and
 *  mdeg (a node turns about the vertical only: yaw from its rotation). Names are the nodes' place names when known. */
export function thingsOf(nodes) {
  const list = nodes instanceof Map ? [...nodes.values()] : [...nodes];
  const frameOf = frames(list);
  return list.filter((n) => n.solids?.length).map((n) => {
    const f = frameOf(n.id), [w, , y] = f.rot.map((c) => c / Q);
    return { id: n.id, name: n.placeName ?? n.origin ?? n.id, world: [f.pos[0] / 1000, f.pos[1] / 1000, f.pos[2] / 1000, (2 * Math.atan2(y, w) * 180000) / Math.PI], solids: n.solids };
  });
}

/** A world's old page as soul.game serves it (its inline config: `v2Stream`, `v2History`), as absolute addresses. */
export async function pageSources(page) {
  const html = await (await fetch(page, { headers: { accept: 'text/html' }, signal: AbortSignal.timeout(15_000) })).text();
  const m = /window\.__simConfig=(\{.*?\})<\/script>/s.exec(html), cfg = m ? JSON.parse(m[1]) : {};
  if (!cfg.v2Stream) throw Error(`${page} is not a world on the new engine (its page names no v2Stream)`);
  return { stream: new URL(cfg.v2Stream, page).href, history: cfg.v2History ? new URL(cfg.v2History, page).href : null };
}
