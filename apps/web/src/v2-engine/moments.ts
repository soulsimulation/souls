// REC5 (#5783): a world's notable moments, read from what its public history already holds. Pure and page-independent:
// no DOM, no worker, no replica. The input is the public state the history reader decodes (each bundle's timeline:
// its first state and the changes after it, nodes read by history-nodes.ts), the output plain facts: what happened,
// where, when and which bodies were there. No score, no label, nothing a viewer could not see by watching.
//
// Kinds, each from a public fact:
// - `gathering`: at least GATHER_SOULS bodies within GATHER_M of one of them for at least GATHER_S world seconds.
// - `first-meeting`: two bodies within MEET_M of each other for the first time in the history read.
// - `arrival`: a body that was not in the world's public state appears in it.
// A finished build has no public fact behind it yet (no named event or record marks an assembly as done), so it is
// not a kind here.
import type { NodeRec } from './source/source.ts';

/** A gathering: this many bodies or more ... */
export const GATHER_SOULS = 3;
/** ... within this many metres of one of them ... */
export const GATHER_M = 4;
/** ... for at least this many world seconds. */
export const GATHER_S = 30;
/** Two bodies this close (m) have met. */
export const MEET_M = 2;
/** The state is looked at once a world second at most: a walking body's place is kept about once a second anyway. */
export const STEP_US = 1_000_000;

export type MomentKind = 'gathering' | 'first-meeting' | 'arrival';
export type Moment = {
  kind: MomentKind;
  world: string;
  /** Where: the node the bodies stood in (their parent, the most common one) and the ground point, world metres. */
  place: { node: string | null; x: number; z: number };
  /** World time µs: from when it held to when it stopped (an arrival's two are the same). */
  from: number;
  to: number;
  /** The bodies there, by their public node ids. */
  souls: string[];
  /** The page's link to that place and time (#5781's form). */
  link: string;
};
/** One bundle's public timeline: its state at `from`, then each change (`nodes` changed, `removed` gone). */
export type Timeline = { from: number; nodes: NodeRec[]; transitions: { at: number; nodes: NodeRec[]; removed: string[] }[] };

/** #5781's link (tools/recording-meta/meta.mjs `placeTimeLink`, PR #5804): `/w/<world>?at=<x>,<z>#t=<µs>`, metres to
 *  a tenth. `site` is the page's origin ('' for a path). */
export function momentLink(world: string, x: number, z: number, at: number, site = ''): string {
  const m = (v: number) => String(Math.round(v * 10) / 10);
  return `${site}/w/${encodeURIComponent(world)}?at=${m(x)},${m(z)}#t=${Math.round(at)}`;
}

/** A body, as the page tells one (bridge.ts `isBody`, without the Soul link history records do not carry). */
export const isBody = (n: NodeRec) => /:(humanoid|body)$/.test(n.kind.split('@')[0]!);

const Q = 2 ** 30;
function rotate(q: readonly number[], v: readonly number[]): [number, number, number] {
  const [w, x, y, z] = q.map((c) => c / Q) as [number, number, number, number], [vx, vy, vz] = v as [number, number, number];
  const tx = 2 * (y * vz - z * vy), ty = 2 * (z * vx - x * vz), tz = 2 * (x * vy - y * vx);
  return [vx + w * tx + (y * tz - z * ty), vy + w * ty + (z * tx - x * tz), vz + w * tz + (x * ty - y * tx)];
}
function mul(a: readonly number[], b: readonly number[]): number[] {
  const [aw, ax, ay, az] = a.map((c) => c / Q) as number[], [bw, bx, by, bz] = b.map((c) => c / Q) as number[];
  return [aw! * bw! - ax! * bx! - ay! * by! - az! * bz!, aw! * bx! + ax! * bw! + ay! * bz! - az! * by!, aw! * by! - ax! * bz! + ay! * bw! + az! * bx!, aw! * bz! + ax! * by! - ay! * bx! + az! * bw!].map((c) => c * Q);
}
/** A node's place on the ground (x, z metres), its parents' places and turns composed. A body in a seat is kept at its
 *  parent's origin, so it is placed there. */
function ground(nodes: ReadonlyMap<string, NodeRec>, id: string): [number, number] {
  let p: number[] = [0, 0, 0];
  const chain: NodeRec[] = [];
  for (let n = nodes.get(id), k = 0; n && k < 64; n = n.parent ? nodes.get(n.parent) : undefined, k++) chain.push(n);
  let q: number[] = [Q, 0, 0, 0];
  for (const n of chain.reverse()) { const r = rotate(q, n.pos); p = [p[0]! + r[0], p[1]! + r[1], p[2]! + r[2]]; q = mul(q, n.rot); }
  return [p[0]! / 1e6, p[2]! / 1e6];
}

type Seen = { id: string; parent: string | null; x: number; z: number };
type Open = { from: number; x: number; z: number; node: string | null; souls: Set<string>; lastX: number; lastZ: number };
const near = (a: { x: number; z: number }, b: { x: number; z: number }, m: number) => Math.hypot(a.x - b.x, a.z - b.z) <= m;
const mostCommon = (xs: (string | null)[]) => { const c = new Map<string | null, number>(); for (const x of xs) c.set(x, (c.get(x) ?? 0) + 1); return [...c].sort((a, b) => b[1] - a[1])[0]?.[0] ?? null; };

/** The groups of GATHER_SOULS or more bodies within GATHER_M of one of them: the body with the most others near it
 *  first (ties by id), its group taken out, again. */
function groups(bodies: Seen[]): Seen[][] {
  let left = [...bodies].sort((a, b) => a.id.localeCompare(b.id));
  const out: Seen[][] = [];
  for (;;) {
    let best: Seen[] = [];
    for (const b of left) { const g = left.filter((o) => near(b, o, GATHER_M)); if (g.length > best.length) best = g; }
    if (best.length < GATHER_SOULS) return out;
    out.push(best);
    left = left.filter((b) => !best.includes(b));
  }
}

/** The moments in `timelines` (consecutive bundles, oldest first), up to world time `until` (the end of what was read;
 *  the last change when not given). A body there when the read starts has not arrived; a pair near each other then
 *  meets then. Newest last. */
export function momentsOf({ world, timelines, until, site = '' }: { world: string; timelines: readonly Timeline[]; until?: number; site?: string }): Moment[] {
  const out: Moment[] = [], nodes = new Map<string, NodeRec>(), seenBodies = new Set<string>(), met = new Set<string>();
  const meeting = new Map<string, Open>();
  let gatherings: Open[] = [], started = false, lastLook = -Infinity, lastAt = -Infinity;
  const emit = (kind: MomentKind, o: Open, to: number) => out.push({ kind, world, place: { node: o.node, x: round(o.x), z: round(o.z) }, from: o.from, to, souls: [...o.souls].sort(), link: momentLink(world, o.x, o.z, o.from, site) });
  const arrive = (n: NodeRec, at: number) => {
    if (!isBody(n) || seenBodies.has(n.id)) return;
    seenBodies.add(n.id);
    if (!started) return;
    const [x, z] = ground(nodes, n.id);
    emit('arrival', { from: at, x, z, node: n.parent, souls: new Set([n.id]), lastX: x, lastZ: z }, at);
  };
  const look = (t: number) => {
    const bodies: Seen[] = [...nodes.values()].filter((n) => isBody(n) && n.parent !== null).map((n) => { const [x, z] = ground(nodes, n.id); return { id: n.id, parent: n.parent, x, z }; });
    // first meetings: a pair within MEET_M, the first time; it lasts while they stay so
    const close = new Set<string>();
    for (let i = 0; i < bodies.length; i++) for (let j = i + 1; j < bodies.length; j++) {
      const a = bodies[i]!, b = bodies[j]!;
      if (!near(a, b, MEET_M)) continue;
      const k = [a.id, b.id].sort().join(' ');
      close.add(k);
      if (met.has(k)) continue;
      met.add(k);
      const x = (a.x + b.x) / 2, z = (a.z + b.z) / 2;
      meeting.set(k, { from: t, x, z, node: mostCommon([a.parent, b.parent]), souls: new Set([a.id, b.id]), lastX: x, lastZ: z });
    }
    for (const [k, o] of meeting) if (!close.has(k)) { emit('first-meeting', o, t); meeting.delete(k); }
    // gatherings: a group goes on where an open one was; one not found again ends
    const next: Open[] = [];
    for (const g of groups(bodies)) {
      const x = g.reduce((s, b) => s + b.x, 0) / g.length, z = g.reduce((s, b) => s + b.z, 0) / g.length;
      const i = gatherings.findIndex((o) => near({ x: o.lastX, z: o.lastZ }, { x, z }, GATHER_M));
      const o = i >= 0 ? gatherings.splice(i, 1)[0]! : { from: t, x, z, node: mostCommon(g.map((b) => b.parent)), souls: new Set<string>(), lastX: x, lastZ: z };
      for (const b of g) o.souls.add(b.id);
      o.lastX = x; o.lastZ = z;
      next.push(o);
    }
    for (const o of gatherings) if (t - o.from >= GATHER_S * 1e6) emit('gathering', o, t);
    gatherings = next;
    lastLook = t;
  };
  for (const tl of timelines) {
    // a bundle's first state is the world's then: what it no longer holds has gone
    nodes.clear();
    for (const n of tl.nodes) nodes.set(n.id, n);
    for (const n of tl.nodes) arrive(n, tl.from);
    started = true;
    if (tl.from - lastLook >= STEP_US) look(tl.from);
    lastAt = Math.max(lastAt, tl.from);
    for (const c of tl.transitions) {
      for (const id of c.removed) nodes.delete(id);
      for (const n of c.nodes) nodes.set(n.id, n);
      for (const n of c.nodes) arrive(n, c.at);
      if (c.at - lastLook >= STEP_US) look(c.at);
      lastAt = Math.max(lastAt, c.at);
    }
  }
  const end = until ?? lastAt;
  if (Number.isFinite(end)) {
    if (end > lastLook) look(end);
    for (const o of meeting.values()) emit('first-meeting', o, end);
    for (const o of gatherings) if (end - o.from >= GATHER_S * 1e6) emit('gathering', o, end);
  }
  return out.sort((a, b) => a.from - b.from || a.kind.localeCompare(b.kind));
}

const round = (v: number) => Math.round(v * 10) / 10 || 0;
