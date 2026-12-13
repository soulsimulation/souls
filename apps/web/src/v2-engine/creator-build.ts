// 0.133 item 6: the old page's creator panel places, moves and removes a thing on a world the new engine runs. The
// operations are the creator's own edit batch (`souls:edit`'s place, move and remove, as `souls-god place|move|remove`
// send them), sent on the creator socket (creator-socket.ts); this module makes them from what the page's stream reader
// has shown (creator-kinds.ts keeps every node) and a point on the ground in the world's frame, metres. The world's
// answer rules: build safety refuses an edit onto a Soul, and the panel shows the refusal's name.
import { entityId } from './creator-kinds.ts';
import { placedOf } from './world-state.ts';
import type { Asked, IdValue, Op, Spot, Turn } from './creator-socket.ts';
import { turned as turnedBy } from './creator-catalogue.ts';

/** A node as the stream reader keeps it (v2/web/src/source/source.ts NodeRec), the fields read here. */
export type BuildNode = { id: string; kind: string; parent: string | null; pos?: [number, number, number]; rot?: [number, number, number, number];
  slot?: number | null; slots?: number[][]; soul?: string | null; origin?: string; defines?: string; outline?: number[][]; tiles?: unknown[];
  placeName?: string | null; texts?: Record<number, string | null>; fields?: Record<number, unknown> };
type Nodes = ReadonlyMap<string, BuildNode>;

let nodesOf: (() => Nodes) | null = null;
/** The stream's nodes, set by the v2 page's reader (use-v2-souls.ts); null on an old world. */
export const setBuildNodes = (f: (() => Nodes) | null) => { nodesOf = f; };
export const buildNodes = (): Nodes | null => nodesOf?.() ?? null;

/** #8060: whether the stream has shown the world as the page found it. A reader starts at the world's last checkpoint
 *  and plays every part since, up to the newest its first pointer names (seconds of parts on soul.game); each of those
 *  shows things that stood in the world before the page opened. Found once a part that new has been played, or at once
 *  when that pointer names none. Watches the page's stream reader (use-v2-souls.ts). */
export class WorldFound {
  /** The newest part the reader's first pointer named; null: none to play; undefined: no pointer yet. */
  private upTo: number | null | undefined = undefined;
  found = false;
  take(m: unknown): void {
    if (this.found) return;
    const msg = m as { t?: unknown; p?: { newest?: unknown; number?: unknown } } | null;
    if (msg?.t === 'pointer' && this.upTo === undefined) {
      this.upTo = typeof msg.p?.newest === 'number' ? msg.p.newest : null;
      this.found = this.upTo === null;
    } else if (msg?.t === 'part' && typeof this.upTo === 'number' && typeof msg.p?.number === 'number' && msg.p.number >= this.upTo) this.found = true;
  }
  watch<W extends { addEventListener(type: 'message', fn: (e: MessageEvent) => void): void }>(w: W): W {
    w.addEventListener('message', (e) => this.take(e.data));
    return w;
  }
}
let foundOf: (() => boolean) | null = null;
/** Set by the v2 page's reader beside `setBuildNodes`; null on an old world. */
export const setBuildFound = (f: (() => boolean) | null) => { foundOf = f; };
export const buildFound = (): boolean => foundOf?.() ?? false;

let headerAt: string | null = null;
/** #5006 row 7: where the stream's header is (the kinds the world pins), noted from the reader's pointer as its worker
 *  reads it (`../../../headers/<hash>` of the stream); null until the first pointer. */
export const buildHeader = () => headerAt;
/** Notes the header's address from each pointer the reader's worker posts (`stream`: the address it reads); returns it. */
export function watchHeader<W extends { addEventListener(type: 'message', fn: (e: MessageEvent) => void): void }>(w: W, stream: string): W {
  w.addEventListener('message', (e) => {
    const m = e.data as { t?: string; p?: { header?: unknown } } | null;
    if (m?.t === 'pointer' && typeof m.p?.header === 'string' && /^[0-9a-f]{8,128}$/.test(m.p.header)) headerAt = new URL(`../../../headers/${m.p.header}`, stream).href;
  });
  return w;
}

let clicks = false;
/** While the panel's Build is open a click on the world is its own (place, select), not a thing card's (LiveWorld). */
export const setBuildClicks = (on: boolean) => { clicks = on; };
export const buildTakesClicks = () => clicks;

const plain = (k: string) => k.split('@')[0]!;
/** Kinds that are frames, not things: the ground, rooms and places, a definition, the engine's own. */
const FRAME = /:(ground|room|floor|place|extent|world|kind)$/;

/** A thing a creator may place, move or remove: not a body, a frame, an area's outline or the engine's own. */
export function isThing(n: BuildNode): boolean {
  return n.parent !== null && !!n.pos && !!n.rot && !n.soul && !/:(humanoid|body)$/.test(plain(n.kind)) && !n.kind.startsWith('souls:')
    && !FRAME.test(plain(n.kind)) && !n.outline?.length && !n.tiles?.length;
}

/** A kind as the panel names it: `eden:park_bench@…` is "park bench". */
export const shortKind = (k: string) => (plain(k).split(':').pop() ?? k).replace(/[_-]/g, ' ');

/** The kinds this world has pinned that a creator can place on the ground: the kind of each thing standing on it (not a
 *  building's door or window) and each creator-defined kind, by their full names (`ns:name@hash`), in the order of
 *  their short names. */
export function buildKinds(nodes: Nodes): string[] {
  const out = new Set<string>(), ground = groundOf(nodes);
  for (const n of nodes.values()) {
    if (isThing(n) && n.parent === ground && n.slot == null) out.add(n.kind);
    else if (plain(n.kind) === 'souls:kind' && n.defines && !n.id.startsWith('entry:')) out.add(n.defines);
  }
  return [...out].sort((a, b) => shortKind(a).localeCompare(shortKind(b)) || a.localeCompare(b));
}

/** Where a new thing goes: the open ground (`*:ground`), else the world's root. */
export function groundOf(nodes: Nodes): string | null {
  let root: string | null = null;
  for (const n of nodes.values()) {
    if (/:ground$/.test(plain(n.kind)) && n.pos && n.rot) return n.id;
    if (n.parent === null) root ??= n.id;
  }
  return root;
}

/** `v` turned by `yaw` about +y. */
const turned = (v: [number, number, number], yaw: number): [number, number, number] =>
  [v[0] * Math.cos(yaw) + v[2] * Math.sin(yaw), v[1], -v[0] * Math.sin(yaw) + v[2] * Math.cos(yaw)];

/** `at` (the world's frame, metres) in `parent`'s frame, µm; null when the page cannot place the parent. */
export function spotIn(nodes: Nodes, parent: string, at: [number, number, number]): Spot | null {
  const p = parent && nodes.get(parent);
  if (!p) return null;
  const f = p.parent === null && !p.pos ? { p: [0, 0, 0] as [number, number, number], yaw: 0 } : placedOf(nodes, parent);
  if (!f) return null;
  const local = turned([at[0] - f.p[0], at[1] - f.p[1], at[2] - f.p[2]], -f.yaw);
  const um = (v: number) => Math.round(v * 1e6) || 0; // never -0: T0 writes it as a float
  return { x: um(local[0]), y: um(local[1]), z: um(local[2]) };
}

/** Where a thing is in the world's frame, metres; null when the page cannot say. */
export const placedAt = (nodes: Nodes, id: string): [number, number, number] | null => placedOf(nodes, id)?.p ?? null;

/** The place of one thing of `kind` at `at` (metres, the world's frame) on the open ground, or why not. */
export function placeOp(nodes: Nodes, kind: string, at: [number, number, number]): Op | { why: string } {
  const parent = groundOf(nodes);
  const spot = parent ? spotIn(nodes, parent, at) : null;
  if (!parent || !spot) return { why: 'The world\'s ground is not loaded yet.' };
  return { op: 'place', name: 1, kind, parent, at: spot };
}

/** The move of thing `id` to `at` (metres, the world's frame), facing as it does; or why not. */
export function moveOp(nodes: Nodes, id: string, at: [number, number, number]): Op | { why: string } {
  const n = nodes.get(id);
  if (!n || !isThing(n) || n.parent === null) return { why: 'That thing is not in the world now.' };
  if (n.slot != null) return { why: `The ${shortKind(n.kind)} is held in a slot of what it is in: move that instead.` };
  const spot = spotIn(nodes, n.parent, at);
  if (!spot) return { why: 'The page cannot place what it is in.' };
  return { op: 'move', node: id, at: spot, ...(n.rot ? { rot: [...n.rot] as Turn } : {}) };
}

/** #5006 row 9: the turn of thing `id` by `yaw` radians about its parent's +y (counter-clockwise seen from above), where
 *  it stands: one move, its place kept, so the world's edit check (build safety's among it) judges it as any move. */
export function turnOp(nodes: Nodes, id: string, yaw: number): Op | { why: string } {
  const n = nodes.get(id);
  if (!n || !isThing(n) || n.parent === null || !n.pos || !n.rot) return { why: 'That thing is not in the world now.' };
  if (n.slot != null) return { why: `The ${shortKind(n.kind)} is held in a slot of what it is in: turn that instead.` };
  const whole = (v: number) => Math.round(v) || 0;
  return { op: 'move', node: id, at: { x: whole(n.pos[0]), y: whole(n.pos[1]), z: whole(n.pos[2]) }, rot: turnedBy(n.rot, yaw) };
}

/** The removal of thing `id` (and everything in it). */
export const removeOp = (id: string): Op => ({ op: 'remove', node: id });

/** The thing an entity of the page's layer draws: a creator's (its id made from the node's) or the world's own (its
 *  origin), or null. */
export function thingOf(nodes: Nodes, entity: string): string | null {
  for (const n of nodes.values()) if (isThing(n) && (n.origin === entity || entityId(n.id) === entity)) return n.id;
  return null;
}

/** Where new Souls arrive, on the world's root (`replica::arrival::F_ARRIVAL`, #5006): a place's id, or [] for none. */
export const ARRIVAL = 92;

/** A place Souls can arrive at: an area on the open ground (its outline, mm in the world's frame). */
export const isPlace = (nodes: Nodes, n: BuildNode) => !!n.parent && !!n.outline?.length && /:ground$/.test(plain(nodes.get(n.parent)?.kind ?? ''));

/** The middle of the box round a place's outline, metres: where new Souls named to it arrive. */
export function placeMiddle(n: BuildNode): [number, number] | null {
  const o = n.outline; if (!o?.length) return null;
  const xs = o.map((p) => p[0]!), zs = o.map((p) => p[1]!);
  return [(Math.min(...xs) + Math.max(...xs)) / 2000, (Math.min(...zs) + Math.max(...zs)) / 2000];
}

/** The smallest place whose outline holds `at` ([x, z] metres), or null. */
export function placeUnder(nodes: Nodes, at: [number, number]): string | null {
  const [x, z] = [at[0] * 1000, at[1] * 1000];
  let best: string | null = null, size = Infinity;
  for (const n of nodes.values()) {
    if (!isPlace(nodes, n)) continue;
    const o = n.outline!;
    let inside = false;
    for (let i = 0, j = o.length - 1; i < o.length; j = i++) {
      const [xi, zi] = o[i]!, [xj, zj] = o[j]!;
      if ((zi! > z) !== (zj! > z) && x < ((xj! - xi!) * (z - zi!)) / (zj! - zi!) + xi!) inside = !inside;
    }
    if (!inside) continue;
    const xs = o.map((p) => p[0]!), zs = o.map((p) => p[1]!);
    const s = (Math.max(...xs) - Math.min(...xs)) * (Math.max(...zs) - Math.min(...zs));
    if (s < size) (best = n.id), (size = s);
  }
  return best;
}

/** An id from the stream's text `<scope hex>.<counter>`, as an edit writes it (creator-socket.ts `idOf`). */
const idValue = (text: string): IdValue => {
  const [scope = '', counter = '0'] = text.split(/[.-]/);
  return [Uint8Array.from(scope.match(/../g) ?? [], (x) => parseInt(x, 16)), Number(counter)];
};

/** The set that has new Souls arrive at place `id`, on the world's root; or why not. */
export function arrivalSet(nodes: Nodes, id: string): Asked | { why: string } {
  const n = nodes.get(id);
  if (!n || !isPlace(nodes, n)) return { why: 'That is not a place on the open ground.' };
  let root: string | null = null;
  for (const m of nodes.values()) if (m.parent === null) { root = m.id; break; }
  if (!root) return { why: 'The world is not loaded yet.' };
  return { sets: [{ node: root, field: ARRIVAL, value: idValue(id) }] };
}

/** The thing standing nearest `at` ([x, z] metres), within `radius`, or null. */
export function thingNear(nodes: Nodes, at: [number, number], radius = 1.5): string | null {
  let best: string | null = null, d = radius;
  for (const n of nodes.values()) {
    if (!isThing(n)) continue;
    const p = placedOf(nodes, n.id)?.p;
    const e = p ? Math.hypot(p[0] - at[0], p[2] - at[1]) : Infinity;
    if (e <= d) (best = n.id), (d = e);
  }
  return best;
}

// K41 (#6097): the creator names things from the page. The edits are the creator command's own (K14, #6064):
// `name-place '<name>' --area '[[x,z],...]' [--in <building> [--level n]] [--alias ..] [--what ..]` for a box drawn on
// the ground (soul's src/creator/places.mjs `placeOps`), `about <id> --title | --alias | --what` for a thing or a
// place clicked (souls-god.mjs `aboutOps`), and `remove <id>` for a named place. The same fields, values and batch;
// the world's checks rule as for any creator edit.

/** The named place's fields (places.mjs `F`, shapes.mjs `F`): words, the outline mm, what it is derived from, its
 *  building and storey; a floor's level. */
export const NAMED = { NAME: 4, ALIASES: 101, WHAT: 106, OUTLINE: 11, PLACE_OF: 20, IN: 107, LEVEL: 5 } as const;
/** The most a name, an alias list and a description take (places.mjs `NAME_MOST`, `ALIASES_MOST`, `WHAT_MOST`). */
export const NAME_MOST = 120, ALIASES_MOST = 64, WHAT_MOST = 2000;
/** What a creator types for a node: its name, its aliases, its description. */
export type Naming = { name: string; aliases: string[]; what: string };

/** Words as a field holds them (`replica` `field_value`'s `{"words": ..}`: T8's `{23: words}`). */
export const wordsValue = (t: string) => new Map<number, Uint8Array>([[23, new TextEncoder().encode(t)]]);
const oneLine = (t: string) => (t.trim() && !/[\r\n]/.test(t) ? t.trim() : null);

/** What the page's copy says a node is called: its words fields (a creator's), else an import's place name. */
export function namingOf(n: BuildNode): Naming {
  const t = n.texts ?? {};
  return { name: t[NAMED.NAME] ?? n.placeName ?? '', aliases: (t[NAMED.ALIASES] ?? '').split('\n').filter(Boolean), what: t[NAMED.WHAT] ?? '' };
}

/** The naming tidied as the command tidies it, or why not: a name of one line, aliases each one line and once. */
function tidy(w: Naming, needName: boolean): Naming | { why: string } {
  const name = oneLine(w.name);
  if (needName && (!name || name.length > NAME_MOST)) return { why: `A name is one line of 1 to ${NAME_MOST} characters.` };
  const aliases = w.aliases.map((a) => a.trim()).filter(Boolean);
  if (aliases.some((a) => !oneLine(a)) || aliases.length > ALIASES_MOST) return { why: `Aliases are 1 to ${ALIASES_MOST} lines of words.` };
  const what = w.what.trim();
  if (new TextEncoder().encode(what).length > WHAT_MOST) return { why: `A description is at most ${WHAT_MOST} bytes.` };
  return { name: name ?? '', aliases: [...new Set(aliases)], what };
}

/** A box drawn from `a` to `b` ([x, z] metres, the world's frame), as `--area` takes it: corners to the centimetre. */
export function boxOf(a: [number, number], b: [number, number]): [number, number][] {
  const r = (v: number) => Math.round(v * 100) / 100 + 0;
  const [x0, x1] = [r(Math.min(a[0], b[0])), r(Math.max(a[0], b[0]))], [z0, z1] = [r(Math.min(a[1], b[1])), r(Math.max(a[1], b[1]))];
  return [[x0, z0], [x1, z0], [x1, z1], [x0, z1]];
}

const isFloor = (n: BuildNode | undefined) => !!n && /:floor$/.test(plain(n.kind));
/** The building and storey a node stands on: its nearest floor's parent and level; null on the open ground. */
function storeyOf(nodes: Nodes, id: string): { in: string; level: number } | null {
  for (let n = nodes.get(id), d = 0; n && d < 32; n = n.parent ? nodes.get(n.parent) : undefined, d++) {
    if (isFloor(n) && n.parent) return { in: n.parent, level: Number(n.fields?.[NAMED.LEVEL] ?? 0) };
  }
  return null;
}

/** Where a box names: a building (and its storey, when one) when every thing inside the box stands on that building's
 *  floors, as `--in <building> [--level n]`; else the open ground. */
export function boxIn(nodes: Nodes, area: [number, number][]): { in?: string; level?: number } {
  const xs = area.map((p) => p[0]), zs = area.map((p) => p[1]);
  const storeys: ({ in: string; level: number } | null)[] = [];
  for (const n of nodes.values()) {
    if (!isThing(n) || n.slot != null) continue;
    const p = placedOf(nodes, n.id)?.p;
    if (!p || p[0] < Math.min(...xs) || p[0] > Math.max(...xs) || p[2] < Math.min(...zs) || p[2] > Math.max(...zs)) continue;
    storeys.push(storeyOf(nodes, n.id));
  }
  if (!storeys.length || storeys.some((s) => !s) || new Set(storeys.map((s) => s!.in)).size !== 1) return {};
  const levels = new Set(storeys.map((s) => s!.level));
  return { in: storeys[0]!.in, ...(levels.size === 1 ? { level: storeys[0]!.level } : {}) };
}

/** The world's `eden:place` kind: as its nodes or its pinned kinds name it, else plain (the world's pinned one). */
export function placeKind(nodes: Nodes, pinned: readonly string[] = []): string {
  for (const n of nodes.values()) if (plain(n.kind) === 'eden:place' && n.kind.includes('@')) return n.kind;
  return pinned.find((k) => plain(k) === 'eden:place') ?? 'eden:place';
}

/** `name-place '<name>' --area <box> [--in <building> [--level n]] [--alias ..] [--what ..]`'s place: one `eden:place`
 *  on the open ground, at its origin and on it, with the words, the outline (mm), `eden:area` and, in a building, field
 *  107 `[[scope, counter], level]`; or why not. */
export function namePlaceOp(nodes: Nodes, kind: string, area: [number, number][], w: Naming, at: { in?: string; level?: number } = {}): Op | { why: string } {
  const t = tidy(w, true);
  if ('why' in t) return t;
  const ground = groundOf(nodes);
  if (!ground || !/:ground$/.test(plain(nodes.get(ground)?.kind ?? ''))) return { why: 'This world has no open ground: a named place stands on it.' };
  const fields = new Map<number, unknown>([[NAMED.NAME, wordsValue(t.name)]]);
  if (t.aliases.length) fields.set(NAMED.ALIASES, wordsValue(t.aliases.join('\n')));
  if (t.what) fields.set(NAMED.WHAT, wordsValue(t.what));
  if (at.in) fields.set(NAMED.IN, [idValue(at.in), ...(at.level !== undefined ? [at.level] : [])]);
  fields.set(NAMED.OUTLINE, area.map(([x, z]) => [Math.round(x * 1000) || 0, Math.round(z * 1000) || 0]));
  fields.set(NAMED.PLACE_OF, 'eden:area');
  return { op: 'place', name: 1, kind, parent: ground, at: { x: 0, y: 0, z: 0 }, on: true, fields: new Map([...fields].sort((a, b) => a[0] - b[0])) };
}

/** `about <id> --title .. [--alias ..] [--what ..]`'s sets for what changed from `was`: a name, the aliases (none
 *  clears them) and the description ('' clears it); or why not. */
export function aboutSets(id: string, w: Naming, was: Naming): Asked | { why: string } {
  const t = tidy(w, true), before = tidy(was, false);
  if ('why' in t) return t;
  const b = 'why' in before ? { name: '', aliases: [], what: '' } : before;
  const sets: Extract<Asked, { sets: unknown }>['sets'] = [];
  if (t.name !== b.name) sets.push({ node: id, field: NAMED.NAME, value: wordsValue(t.name) });
  if (t.aliases.join('\n') !== b.aliases.join('\n')) sets.push({ node: id, field: NAMED.ALIASES, value: t.aliases.length ? wordsValue(t.aliases.join('\n')) : 0 });
  if (t.what !== b.what) sets.push({ node: id, field: NAMED.WHAT, value: t.what ? wordsValue(t.what) : 0 });
  return sets.length ? { sets } : { why: 'Nothing changed.' };
}

/** A thing's names cleared, as `about <id> --clear` and `--what ''` clear them (a set to false, written 0). */
export const unnameSets = (id: string): Asked => ({ sets: [NAMED.NAME, NAMED.ALIASES, NAMED.WHAT].map((field) => ({ node: id, field, value: 0 })) });

/** A creator's named place (`eden:place` with an outline on the open ground): removed whole, as `remove <id>`. */
export const isNamedPlace = (nodes: Nodes, n: BuildNode) => plain(n.kind) === 'eden:place' && isPlace(nodes, n);
