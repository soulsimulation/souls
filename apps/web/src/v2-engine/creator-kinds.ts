import {entityId} from './entity-id.ts';
// 0.133 V1: kinds that exist only in the new format, drawn on the old page by its own kind layer. A creator's kind is a
// `souls:kind` node of the v2 world (replica::kinds::defined): its full name `ns:name@<hash>` (field 1) and its
// canonical `souls-entry/1` record (field 2), which the stream reader hands on as `defines` and `entry`. This module
// reads that record into the old page's own def (def/1: today's kit/2 shapes, or a mesh by its model's hash), and each
// thing of such a kind into an old entity at its world pose, and sends both to the entity layer as one `world-diff`, as
// world-state.ts sends doors and lamps. Nothing here draws: the layer draws the def as it draws any other.
//
// 0.133 V2: what a creator adds and removes. A thing of a kind the world already has (a bench beside the world's own
// benches) is drawn with the old def the world's own things of that kind have (learned from them: a node's `origin` is
// its old entity), and a thing of the world's own scene a creator removes leaves the layer. A thing moved (the world's
// own, B2-2's path in world-state.ts, or a creator's, here) moves as the layer eases any moved thing.
//
// The record's look, read as #3945 reads it for the v2 page (v2/web/src/kinds/catalogue.ts `recordEntry`, copied, not
// imported): `geometry.parts` (kit shapes in mm, millidegrees and permille, as `souls-god define-kit` writes them) and
// `geometry.palette`. A model (K3, #3725's design: an allowed upload named by its hash, `1220` and the SHA-256 in hex)
// is `looks.model: "upload:<hash>"`; the old page fetches it from where the world serves uploads (`/v2/uploads/<hash>`,
// gatewayd #3930). A record with neither draws its bounds as one box, so the thing is never invisible; so does a thing
// of a kind the page has no entry for at all (#7242: a content kind newer than the page's build), from its solids.
import { defSchema, hashOf, coreLibrary, type StoredDef } from '@souls/world-compiler';
import { KIT_ROLES } from '@souls/generators';
import { drawnState, inHand, placedOf, thingState, tintState, turnOf, within, type LayerLike, type WorldDiff } from './world-state.ts';
import { isFrame, layerDraws } from './layer-draws.ts';
import { planPlaces } from './plan-entry.ts';
import { outlineParam, placedDef, shapeOf } from './source/stream-scene.ts';
import { KIND_COVER } from './source/kind-bounds.ts';
import type { CoverFact } from '../gen-mesh/ground-cover-recipe.ts';
import { kindState, type Fields } from './source/kinds-state.ts';
import { setHeldKindResolver } from './held-kind.ts';
import { forgetText, showText } from '../gen-mesh/kits/slide.ts';
export { heldKindOf } from './held-kind.ts';

/** The reader's node record, the fields read here (v2/web/src/source/source.ts NodeRec). */
type NodeLike = { id: string; kind: string; parent: string | null; pos?: [number, number, number]; rot?: [number, number, number, number];
  def?: string; defBodies?: [string,string][]; slot?: number | null; slots?: number[][]; soul?: string | null; origin?: string; defines?: string; entry?: Uint8Array; tint?: [string, number][];
  line?: number[][]; lineWidth?: number; outline?: number[][]; fields?: Record<number, unknown>; texts?: Record<number, string | null>; solids?: number[][]; gone?: true };
type Msg = { t: 'part'; p: { nodes: NodeLike[]; removed: string[] } } | { t: 'snapshot'; s: { nodes: NodeLike[]; removed: string[] } } | { t: string };
type Json = Record<string, unknown>;

/** The definition id of a kind the world's canonical appearance binds (`appearances`). */
const APPEARANCE = 'entry:appearance:';
/** The engine's generic kind a creator's definition is a node of. */
export const DEFINITION = 'souls:kind';
const obj = (v: unknown): Json | null => (v && typeof v === 'object' && !Array.isArray(v) ? (v as Json) : null);
const point = (v: unknown): v is [number, number, number] => Array.isArray(v) && v.length === 3 && v.every((x) => typeof x === 'number' && Number.isFinite(x));
const UPLOAD = /^upload:(1220([0-9a-f]{64}))$/;
/** A body (bridge.ts isBody): the bodies' adapter draws it. */
const isBody = (n: NodeLike) => !!n.soul || /:(humanoid|body)$/.test(plain(n.kind));
/** A kind's plain name: `ns:name`, without its revision. */
const plain = (k: string) => k.split('@')[0];

/** Entry shape lengths in mm (kit/2: metres); angles in millidegrees (kit/2: radians); `scale` and `glow` in permille. */
const LENGTH = new Set(['r', 'r2', 'h', 'round', 'width', 'depth', 'thickness', 'tube']);
const POINTS = new Set(['path', 'profile', 'polygon']);
const ANGLE = new Set(['pitch', 'yaw', 'roll']);
const mm = (v: number) => v / 1000;

/** One record part as a kit/2 shape: a part written `from`/`to` stands at their middle, turned along them (#3945). */
export function kitShape(p: Json): Json | null {
  if (typeof p.kind !== 'string') return null;
  let s: Json = p;
  if (!point(p.at)) {
    if (!point(p.from) || !point(p.to)) return null;
    const a = p.from, b = p.to, d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]], len = Math.hypot(d[0], d[1], d[2]);
    const { from: _f, to: _t, ...rest } = p;
    s = { ...rest, at: a.map((x, i) => x + d[i] / 2) };
    // YXZ: the pitch tips +y towards +z, then the yaw turns it about +y, so +y runs from `from` to `to`
    if (len > 0) s = { ...s, pitch: (Math.acos(d[1] / len) * 180_000) / Math.PI, yaw: (Math.atan2(d[0], d[2]) * 180_000) / Math.PI, h: typeof p.h === 'number' ? p.h : len };
  }
  const out: Json = {};
  for (const [k, v] of Object.entries(s)) {
    if (k === 'at' || k === 'size' || k === 'pivot') out[k] = Array.isArray(v) ? v.map((x) => mm(Number(x))) : v;
    else if (POINTS.has(k) && Array.isArray(v)) out[k] = v.map((q) => (Array.isArray(q) ? q.map((x) => mm(Number(x))) : q));
    else if (LENGTH.has(k) && typeof v === 'number') out[k] = mm(v);
    else if (ANGLE.has(k) && typeof v === 'number') out[k] = (v / 1000) * (Math.PI / 180);
    else if ((k === 'scale' || k === 'glow') && (typeof v === 'number' || Array.isArray(v))) out[k] = Array.isArray(v) ? v.map((x) => Number(x) / 1000) : v / 1000;
    else if (k !== 'role') out[k] = v;
  }
  return out;
}

// A kind's own look (`looks.shape`, the content kinds' and a whole entry's): kit shapes in whole mm, millidegrees and
// permille, made metres, radians and fractions as the look gate makes them (tools/entry/look.mjs `shapeInMetres`, copied:
// the page imports nothing from tools/). A number under a key whose unit is not known here makes no look (the bounds box).
const SHAPE_LENGTH = new Set(['at', 'size', 'r', 'r2', 'h', 'round', 'profile', 'path', 'polygon', 'p', 'pivot', 'width', 'height', 'depth']);
const SHAPE_ANGLE = new Set(['roll', 'arc', 'yaw', 'pitch']);
const ROLES: ReadonlySet<string> = new Set(KIT_ROLES);
function inMetres(v: unknown, key = ''): unknown {
  if (Array.isArray(v)) return v.map((x) => inMetres(x, key));
  if (v && typeof v === 'object') return Object.fromEntries(Object.entries(v).map(([k, x]) => [k, inMetres(x, k)]));
  if (typeof v !== 'number') return v;
  if (SHAPE_LENGTH.has(key)) return v / 1000;
  if (SHAPE_ANGLE.has(key)) return (v * Math.PI) / 180_000;
  if (key === 'segments') return v;
  if (key === 'scale' || key === 'glow') return v / 1000;
  throw new Error(`looks.shape: no unit for ${key}`);
}
/** An entry's state field as the def declares it (look.mjs `defOf`): what a shape's `when` and the looks table read. */
export type EntryField = { n: number; type: string; unit?: string; values?: string[]; default?: unknown };
const pictured = (state: unknown) => Object.entries(obj(state) ?? {}).filter((e): e is [string, EntryField] => !!obj(e[1]) && typeof (e[1] as Json).n === 'number' && !['text', 'list', 'schedule'].includes(String((e[1] as Json).type)));
const defaultOf = (f: EntryField) => (f.type === 'timed' ? obj(f.default)?.value : f.default);
/** A whole-number state value as the picture draws it (permille is a fraction). */
export const drawnValue = (f: EntryField, v: unknown) => (f.type === 'int' && f.unit === 'permille' && typeof v === 'number' ? v / 1000 : v);
/** #5766: a face of `looks.shape.faces` that shows one of the entry's text fields (a board's `page`), drawn by the sign
 *  mesh as a slide: `at` (its centre), `width`, `height` in mm, `pitch`/`yaw` in millidegrees, `lit` (it glows while it
 *  shows words), `bg`/`ink` while it does, `off` while the field is empty. Metres and radians here. */
export type TextFace = { shows: string; at: [number, number, number]; w: number; h: number; pitch?: number; yaw?: number; lit: boolean; bg?: string; ink?: string; off?: string; slide: true };
const HEX = /^#[0-9a-fA-F]{6}$/;
/** The entry's text faces, each naming a text field of its state; a face that names none, or is malformed, is left out. */
export function textFaces(entry: Json): TextFace[] {
  const faces = obj(obj(entry.looks)?.shape)?.faces, state = obj(entry.state) ?? {};
  if (!Array.isArray(faces)) return [];
  return faces.flatMap((v) => {
    const f = obj(v), field = f && typeof f.shows === 'string' ? obj(state[f.shows]) : null;
    if (!f || field?.type !== 'text' || !point(f.at) || typeof f.width !== 'number' || typeof f.height !== 'number' || f.width <= 0 || f.height <= 0) return [];
    const angle = (x: unknown) => (typeof x === 'number' ? (x * Math.PI) / 180_000 : undefined), colour = (x: unknown) => (typeof x === 'string' && HEX.test(x) ? x : undefined);
    const out: TextFace = { shows: f.shows as string, at: f.at.map(mm) as [number, number, number], w: mm(f.width), h: mm(f.height), lit: f.lit === true, slide: true };
    for (const [k, x] of [['pitch', angle(f.pitch)], ['yaw', angle(f.yaw)], ['bg', colour(f.bg)], ['ink', colour(f.ink)], ['off', colour(f.off)]] as const) if (x !== undefined) (out as Record<string, unknown>)[k] = x;
    return [out];
  });
}
/** The def's make, palette and state from the entry's `looks.shape`, with its looks table; null when it has none. */
function shapeLook(entry: Json): { make: Json; palette: Record<string, string>; state: Json; tags: string[] } | null {
  const looks = obj(entry.looks), shape = obj(looks?.shape);
  if (!shape || !Array.isArray(shape.shapes) || !shape.shapes.length) return null;
  let args: Json;
  // a role the old page's kit does not know draws still, as a fixed part (kit/2 refuses the def otherwise)
  const parts = shape.shapes.map((p) => { const q = obj(p); if (!q || typeof q.role !== 'string' || ROLES.has(q.role)) return p; const { role: _r, pivot: _p, ...rest } = q; return rest; });
  try { args = inMetres({ ...(typeof shape.round === 'number' ? { round: shape.round } : {}), shapes: parts }) as Json; } catch { return null; }
  const fields = pictured(entry.state);
  if (Array.isArray(looks!.table)) args = { ...args, looks_table: looks!.table, looks_units: Object.fromEntries(fields.filter(([, f]) => f.unit).map(([k, f]) => [k, f.unit])) };
  const state = Object.fromEntries(fields.map(([k, f]) => [k, f.type === 'bool' ? { type: 'bool', default: f.default }
    : f.type === 'enum' ? { type: 'enum', values: f.values, default: f.default } : { type: 'number', default: drawnValue(f, defaultOf(f)) }]));
  const palette = Object.fromEntries(Object.entries(obj(shape.palette) ?? {}).filter(([, v]) => typeof v === 'string' && /^#[0-9a-fA-F]{6}$/.test(v))) as Record<string, string>;
  const tags = Array.isArray(shape.tags) ? shape.tags.filter((t): t is string => typeof t === 'string') : [];
  // #5766: text faces draw through the sign mesh (`tag:sign-text`), which reads them from the args' `faces`
  const faces = textFaces(entry);
  if (faces.length) { args = { ...args, faces }; if (!tags.includes('sign-text')) tags.push('sign-text'); }
  return { make: { kind: 'gen', gen: 'kit/2', args }, palette, state, tags };
}

/** A creator's kind's record (its bytes) as the old page's def, with the model's hash when it names one; null when it is
 *  not a `souls-entry/1` record. The def's name is the kind's, with its revision's hash, so a changed definition is a
 *  new def and the things placed from the old one keep theirs. Its look, in order: an uploaded model, its kit parts
 *  (`geometry.parts`), its own shape (`looks.shape`, with the state its `when`s and looks table read: `fields`), else its
 *  bounds as one box, named `…-box`, so a look that arrives later for the same kind is a new def. `plan`: the record is
 *  a building plan's (plan-entry.ts) and it draws only what stands for the plan: its marks, its frame (take-parts.ts
 *  `holderFrame`) or its bounds, never a model or kit parts of its own. */
export function kindDef(full: string, bytes: Uint8Array): { def: StoredDef; model: string | null; plan?: true; fields?: Record<string, EntryField>; texts?: Record<string, number>; points?: Record<string, { role: string; at: [number, number, number] }> } | null {
  let entry: Json | null;
  try { entry = obj(JSON.parse(new TextDecoder().decode(bytes))); } catch { return null; }
  if (!entry || entry.format !== 'souls-entry/1') return null;
  const m = /^([a-z0-9_-]+):([a-z0-9_-]+)@([0-9a-f]+)/i.exec(full);
  if (!m) return null;
  const name = `v2-${m[1]}-${m[2]}-${m[3].slice(-12)}`.toLowerCase().replace(/_/g, '-');
  const g = obj(entry.geometry) ?? {}, b = Array.isArray(g.bounds_mm) && point(g.bounds_mm) ? g.bounds_mm : [1000, 1000, 1000];
  const box = b.map((x) => Math.max(0.01, mm(x))) as [number, number, number];
  const palette = Object.fromEntries(Object.entries(obj(g.palette) ?? {}).filter(([, v]) => typeof v === 'string' && /^#[0-9a-fA-F]{6}$/.test(v)));
  const shapes = (Array.isArray(g.parts) ? g.parts : []).map((p) => (obj(p) ? kitShape(p as Json) : null)).filter((s): s is Json => !!s);
  const upload = UPLOAD.exec(String(obj(entry.looks)?.model ?? ''));
  const own = upload || shapes.length ? null : shapeLook(entry), boxed = !upload && !shapes.length && !own;
  const make = upload ? { kind: 'mesh' as const, asset: upload[2] } : own ? own.make
    : { kind: 'gen' as const, gen: 'kit/2', args: { shapes: shapes.length ? shapes : [{ kind: 'box', at: [0, box[1] / 2, 0], size: box, color: '#b8a58a' }] } };
  const colours = own ? { ...palette, ...own.palette } : palette;
  const card = obj(entry.text)?.card, named = boxed ? `${name}-box` : name;
  let def;
  try {
    def = defSchema.parse({ schema: 'def/1', name: named, version: 1, description: typeof card === 'string' ? card.slice(0, 4000) : '', form: 'point', make,
      size: { box }, ...(Object.keys(colours).length ? { palette: colours } : {}), ...(own && Object.keys(own.state).length ? { state: own.state } : {}),
      ...(own?.tags.length ? { tags: own.tags } : {}) });
  } catch { return null; }
  const { budget: _b, ...hashable } = def;
  const fields = own ? Object.fromEntries(pictured(entry.state)) : undefined;
  // #5766: the text fields its faces show, by name, with their numbers (a node's `texts` are by number)
  const texts = own ? Object.fromEntries(textFaces(entry).map((f) => [f.shows, Number((obj(entry.state)![f.shows] as Json).n)])) : {};
  const plan = !upload && (!shapes.length || g.frame === true) && planPlaces(entry) !== null;
  const cover = coverFact(entry.ground);
  return { def: { ...def, budget: { tris: 0, bytes: 0, textures: 0 }, hash: hashOf(hashable), ref: `${named}@1`, by: 'v2', born: 0 }, model: upload ? upload[1] : null, ...(plan ? { plan: true as const } : {}),
    ...(cover ? { cover } : {}),
    ...(fields && Object.keys(fields).length ? { fields } : {}), ...(Object.keys(texts).length ? { texts } : {}),
    points: Object.fromEntries(Object.entries(obj(entry.points) ?? {}).flatMap(([name, value]) => { const p = obj(value); return p && typeof p.role === 'string' && point(p.at_mm) ? [[name, { role: p.role, at: p.at_mm.map(mm) as [number, number, number] }]] : []; })) };
}

export {entityId} from './entity-id.ts';

/** #8371: what a kind's entry says it is as ground cover (its `ground`: plants or ground, and the palettes it lays), as
 *  the world checks it (replica `cover_of`); anything else says nothing. */
export function coverFact(v: unknown): CoverFact | undefined {
  const g = obj(v);
  if (!g || (g.cover !== 'plants' && g.cover !== 'ground') || Object.keys(g).some((k) => k !== 'cover' && k !== 'palettes')) return undefined;
  if (g.palettes === undefined) return { cover: g.cover };
  const p = g.palettes;
  if (!Array.isArray(p) || !p.length || p.length > 8 || new Set(p).size !== p.length || !p.every((x) => typeof x === 'string' && /^[a-z][a-z0-9_-]{0,31}$/.test(x))) return undefined;
  return { cover: g.cover, palettes: p as string[] };
}

type Drawn = NonNullable<ReturnType<typeof kindDef>> & { appearance?: {ref:string;hash:string;origins:readonly string[]} };
const same = (a: Uint8Array | undefined, b: Uint8Array) => a === b || (!!a && a.length === b.length && a.every((x, i) => x === b[i]));
/** A thing's state as its def's picture reads it, from its node's fields: plain values only (a timed value's is read
 *  where it is drawn, so it is left out here), a permille as a fraction. */
export function lookState(fields: Fields | undefined, defs: Record<string, EntryField>): Record<string, boolean | number | string> {
  const out: Record<string, boolean | number | string> = {};
  for (const [k, v] of Object.entries(kindState(fields, defs))) {
    if (typeof v === 'boolean' || typeof v === 'string') out[k] = v;
    else if (typeof v === 'number' || typeof v === 'bigint') out[k] = drawnValue(defs[k], Number(v)) as number;
  }
  return out;
}

/** What the stream says of the creator's kinds and the things of them, kept as parts arrive; `next` makes the diff. */
export class CreatorKinds {
  private nodes = new Map<string, NodeLike>();
  /** Defs by the full kind name they draw, and each definition node's full name. */
  private defs = new Map<string, Drawn>();
  private definers = new Map<string, string>();
  /** What the layer was last sent: each thing's def and place. */
  private sent = new Map<string, string>();
  /** #8364: the things taken out of the layer because they are in a hand: each set down is drawn where it rests at once. */
  private inHands = new Set<string>();
  /** K5: the things last sent tilted. */
  private readonly tilted = new Set<string>();
  /** V2: the old def each kind's own things have in the layer (its plain name → the def's ref), and the old entities
   *  whose nodes a creator removed. */
  private oldDefs = new Map<string, string>();
  private gone = new Set<string>();
  /** W2: content kinds' own shapes (take-parts.ts), by full and plain name: after the old and library defs. */
  private shapes = new Map<string, Drawn>();
  /** #7242: the box each kind the page has no entry for is drawn as (`solidsBox`), by full name. */
  private boxes = new Map<string, Drawn | null>();
  /** Parsed public source authority, rebuilt only when source declarations change, never on a draw lookup. */
  private sourceHashes = new Map<string, string | null>();
  /** Each definition node's entry bytes as last read (a later look for the same kind is read again). */
  private readonly read = new Map<string, Uint8Array>();
  /** Where a model's bytes are, by its upload hash (gatewayd's `/v2/uploads/<hash>`, same origin). */
  private readonly uploadUrl: (hash: string) => string;
  private readonly onModel: (sha: string, url: string) => void;
  /** #5766: where a thing's text field goes (its faces: slide.ts `showText`), as its node holds it. */
  private readonly onWords: (entity: string, field: string, held: string | null | undefined) => void;
  /** #5508: whether plans are drawn (`kindDef`'s `plan`). No viewer sees one (Gene, 29 Nov); its creator does while God
   *  Mode's Build is open (use-v2-souls.ts), where a thing is picked by what is drawn (god-ui/BuildBar.tsx). */
  showPlans = false;
  constructor(uploadUrl: (hash: string) => string = (h) => `/v2/uploads/${h}`, onModel: (sha: string, url: string) => void = () => {}, onWords: (entity: string, field: string, held: string | null | undefined) => void = showText) {
    this.uploadUrl = uploadUrl;
    this.onModel = onModel;
    this.onWords = onWords;
  }

  /** Every node the stream has shown, by id (read only: the panel's Build picks and places from it). */
  get seen(): ReadonlyMap<string, NodeLike> { return this.nodes; }

  apply(nodes: NodeLike[], removed: string[]): void {
    let sourcesChanged = false;
    for (const id of removed) {
      sourcesChanged ||= this.nodes.get(id)?.defBodies !== undefined;
      const o = this.nodes.get(id)?.origin;
      if (o && !o.includes('/')) this.gone.add(o);
      if (this.nodes.has(id)) forgetText(entityId(id)); // #5766: its slide's words and faces go with it
      this.nodes.delete(id);
      const full = this.definers.get(id);
      if (full === undefined) continue;
      this.definers.delete(id);
      this.read.delete(id);
      const shape = id.startsWith('entry:'), into = shape ? this.shapes : this.defs;
      const remaining = [...this.definers].filter(([other]) => other.startsWith('entry:') === shape).map(([, name]) => name);
      if (!remaining.includes(full)) into.delete(full);
      if (!remaining.some(f => f.split('@')[0] === full.split('@')[0])) into.delete(full.split('@')[0]);
    }
    for (const n of nodes) {
      sourcesChanged ||= this.nodes.get(n.id)?.defBodies !== n.defBodies;
      this.nodes.set(n.id, n);
      if (n.kind.split('@')[0] !== DEFINITION || !n.defines || !n.entry || (this.definers.get(n.id) === n.defines && same(this.read.get(n.id), n.entry))) continue;
      // #7092: a revision the world's appearance binds keeps the world's own entry; the page's build look of that name
      // (take-parts.ts: its bounds, or its looks file without points) never replaces it
      if (n.id.startsWith('entry:') && !n.id.startsWith(APPEARANCE) && this.definers.get(APPEARANCE + n.defines) === n.defines) { this.definers.set(n.id, n.defines); this.read.set(n.id, n.entry); continue; }
      const d = kindDef(n.defines, n.entry);
      if (!d) continue;
      this.definers.set(n.id, n.defines);
      this.read.set(n.id, n.entry);
      // a thing names its kind by the full name, or (as the creator places it) by the plain one: the newest definition.
      // W2: a content kind's own shape (take-parts.ts, `entry:` definers) is kept apart: it draws only what nothing else does
      const into = n.id.startsWith('entry:') ? this.shapes : this.defs;
      into.set(n.defines, d);
      into.set(n.defines.split('@')[0], d);
      if (d.model && d.def.make.kind === 'mesh') this.onModel(d.def.make.asset, this.uploadUrl(d.model));
    }
    if (sourcesChanged) {
      this.sourceHashes.clear();
      for (const n of this.nodes.values()) for (const [ref, body] of n.defBodies ?? []) {
        let hash: string | null = null;
        try { const d = JSON.parse(body); if (d?.ref === ref && /^[a-f0-9]{64}$/.test(d?.hash)) hash = d.hash; } catch { /* Malformed declarations remain unknown. */ }
        if (this.sourceHashes.has(ref) && this.sourceHashes.get(ref) !== hash) hash = null;
        this.sourceHashes.set(ref, hash);
      }
    }
  }

  /** Definition-only registration from the verified active world's appearance asset; scenery ownership is unchanged. */
  appearances(rows: import('./canonical-appearance.ts').AppearanceRow[]): void {
    for (const row of rows) {
      const id = APPEARANCE + row.kind, bytes = new TextEncoder().encode(JSON.stringify(row.entry));
      this.apply([{id,kind:'souls:kind',parent:null,defines:row.kind,entry:bytes}], []);
      const drawn = this.shapes.get(row.kind);
      // a row without a def is a kind the world pins for its entry alone (#7092): a held thing of it needs only its revision
      if (drawn && row.sourceDef && row.origins) drawn.appearance = {ref:row.sourceDef.ref,hash:row.sourceDef.sha256,origins:row.origins};
    }
  }

  /** An exact recorded revision, using the same loaded definition and state conversion as scenery. */
  held(entry: import('../../../../mars/viewer/app/engine-view/held-entry.ts').HeldEntry) {
    if (!entry.kind.includes('@') || ![...this.definers.values()].includes(entry.kind)) return null;
    const d = this.defs.get(entry.kind) ?? this.shapes.get(entry.kind);
    if (!d || d.def.ref.endsWith('-box@1')) return null;
    if (d.appearance) {
      if (entry.def !== d.appearance.ref || !entry.origin || !d.appearance.origins.includes(entry.origin)) return null;
      const hash = this.sourceHashes.has(d.appearance.ref) ? this.sourceHashes.get(d.appearance.ref) : coreLibrary().get(d.appearance.ref)?.hash;
      if (hash !== d.appearance.hash) return null;
    }
    const grips = Object.values(d.points ?? {}).filter(p => p.role === 'grip');
    if (grips.length !== 1) return null;
    // Recorded JSON preserves big/timed values losslessly, but this look converter has no recorded clock/decoder.
    // Refuse that representation rather than silently showing default contents.
    if (entry.fields && Object.values(entry.fields).some(value => value === null || typeof value === 'object' || typeof value === 'number' && !Number.isSafeInteger(value))) return null;
    const tint = tintState(entry.tint?.map(([name, colour]) => [name, colour]));
    const state: Record<string, boolean | number | string> = { ...(d.fields ? lookState(entry.fields as Fields | undefined, d.fields) : entry.state ?? {}), ...(tint !== undefined ? {tint} : {}) };
    return { def: d.def, grip: grips[0].at, points: d.points ?? {}, state };
  }

  /** #7242: a thing of a kind the page holds no entry for (a content kind newer than the page's build): the box the world
   *  gives it to walk round (its solids, from its entry's `bounds_mm`), as its bounds box, so it is never invisible. Its
   *  own shape replaces it once the page has that entry (`shapes`, a new def). Null with no solids (a flat thing). */
  private solidsBox(n: NodeLike): Drawn | null {
    if (n.kind.startsWith('souls:') || isFrame(n.kind) || !n.solids?.length) return null;
    let d = this.boxes.get(n.kind);
    if (d === undefined) {
      const s = n.solids.filter((r) => r.length >= 7 && r.slice(0, 7).every(Number.isFinite));
      const bounds = [Math.max(0, ...s.map((r) => 2 * (Math.abs(r[0]) + r[2]))), Math.max(0, ...s.map((r) => r[6])), Math.max(0, ...s.map((r) => 2 * (Math.abs(r[1]) + r[3])))];
      d = s.length && bounds.every((x) => x > 0) ? kindDef(n.kind, new TextEncoder().encode(JSON.stringify({ format: 'souls-entry/1', kind: plain(n.kind), geometry: { bounds_mm: bounds } }))) : null;
      this.boxes.set(n.kind, d);
    }
    return d;
  }

  /** The layer's id of a node: its own origin when the world's scene draws it, else the one this class gives it. */
  private entityOf(id: string): string { const n = this.nodes.get(id); return n?.origin && layerDraws(n) ? n.origin : entityId(id); }

  /** Whether a node the stream still holds has this origin (a thing removed and placed again under it: the layer's still). */
  private holds(o: string): boolean { for (const n of this.nodes.values()) if (n.origin === o) return true; return false; }

  /** Listens to the reader's worker, as WorldState.watch does; returns it. */
  watch<W extends { addEventListener(type: 'message', fn: (e: MessageEvent) => void): void }>(w: W): W {
    w.addEventListener('message', (e: MessageEvent) => {
      const m = e.data as Msg;
      if (m.t === 'part' && 'p' in m) this.apply(m.p.nodes, m.p.removed.filter((id) => !this.keeps(id)));
      else if (m.t === 'snapshot' && 's' in m) this.apply(m.s.nodes, m.s.removed);
    });
    return w;
  }

  /** #8850: whether a thing that leaves the world still has changes the picture has not reached (take-parts.ts): it stays
   *  until they and its leaving are drawn (`hand`). */
  keeps: (id: string) => boolean = () => false;

  /** #8850: these things as the picture has them now, and those gone from the world by now: the diff that puts them, and what
   *  is in or on them, right in the layer; null when they are. Nothing else is in it. */
  hand(layer: LayerLike | null | undefined, nodes: NodeLike[], removed: string[]): WorldDiff | null {
    const ids = new Set([...nodes.map((n) => n.id), ...removed]), only = new Set<string>();
    for (const id of this.nodes.keys()) if (within(this.nodes, id, ids)) only.add(id);
    this.apply(nodes, removed);
    return this.next(layer, 0, undefined, only);
  }

  /** The things of a creator's kind the layer does not draw as v2 has them yet, as one diff after sequence `after` (the
   *  layer's, or a diff already made this turn); null when there is nothing to send or no layer yet. `only`: of these nodes. */
  next(layer: LayerLike | null | undefined, at: number, after?: number, only?: ReadonlySet<string>): WorldDiff | null {
    const m = layer?.model, seq = layer?.seq;
    if (!m || typeof seq !== 'number') return null;
    const defs: StoredDef[] = [], upserts: unknown[] = [], removes: string[] = [], handed: string[] = [], inPlace: string[] = [], inHandNow = new Set<string>();
    const hand = (eid: string) => { handed.push(eid); };
    // a def goes with each diff while the layer does not hold it (a resync takes the world's own defs again)
    const held = (m as { defs?: { has(k: string): boolean } }).defs, need = (d: StoredDef) => !held?.has(d.ref) && !defs.includes(d);
    // V2: the old def of each kind the world's own things show (a node's origin is its entity in the layer)
    for (const n of this.nodes.values()) {
      const e = n.origin && !n.origin.includes('/') ? (m.entities.get(n.origin) as { def?: string } | undefined) : undefined;
      if (e?.def && !this.oldDefs.has(plain(n.kind))) this.oldDefs.set(plain(n.kind), e.def);
    }
    const live = new Set<string>();
    for (const [id, n] of this.nodes) {
      if (n.gone || (only && !only.has(id))) continue; // #8850 `gone`: out of the world for now (take-parts.ts)
      if (layerDraws(n)) continue; // the world's own scene: the layer has it, and world-state.ts moves it
      // W2 (0.135): a kind neither defined by a creator nor shown by the world's own things draws by its library def,
      // else by its content entry's own shape
      const own = this.defs.get(n.kind), old = own ? undefined : this.oldDefs.get(plain(n.kind));
      const tint = tintState(n.tint); // R4: a creator's tint, as world-state.ts gives the world's own things theirs
      const eid = entityId(id);
      // a road or an area a creator lays (`place --path | --area`): world-frame geometry along its line or outline, as an
      // imported one is (stream-scene.ts), with no pose of its own; by the world's own roads' def, else the library's
      const shaped = own || isBody(n) ? undefined : placedDef(n.kind, n), shape = shaped ? shapeOf(shaped, n) : null;
      if (shaped && shape) {
        const ref = old ?? shaped.ref, key = JSON.stringify([ref, shape, tint ?? null]), send = !old && need(shaped);
        live.add(eid);
        if (this.sent.get(eid) === key && m.entities.has(eid) && !send) continue;
        if (send) defs.push(shaped);
        // #8371: what its kind says it is as ground cover (the content kind's entry), for the page's ground cover
        const fact = KIND_COVER[plain(n.kind)];
        upserts.push({ id: eid, def: ref, in: { parent: 'world' }, shape, ...(tint !== undefined ? { state: { tint } } : {}), ...(fact ? { cover: fact } : {}) });
        this.sent.set(eid, key);
        continue;
      }
      const lib = own || old || isBody(n) ? undefined : placedDef(n.kind);
      const d = own ?? (lib ? { def: lib, model: null } : old ? undefined : this.shapes.get(n.kind) ?? this.solidsBox(n));
      if (!d && !old) continue;
      if (d && 'plan' in d && !this.showPlans) continue; // never sent, or removed below; its parts are placed by its node, not its drawing
      const to = placedOf(this.nodes, id);
      if (!to) { if (inHand(this.nodes, id)) inHandNow.add(eid); continue; }
      // a kind drawn from its own shape shows its state: the parts its `when`s and looks table pick; one drawn by a library
      // def or the world's own things' def, by that def's state keys (a campfire's `lit` is its def's `on`), as theirs are
      const libDef = lib ?? (!d && old ? m.resolvedDef?.(old) : undefined), kept = libDef ? thingState(n) : null, drawn = kept ? drawnState(kept, libDef) : null;
      // #5766: a thing's text fields its faces show (a slide is not its state: no def or rebuild follows it)
      if (d?.texts) for (const [name, k] of Object.entries(d.texts)) this.onWords(eid, name, n.texts?.[k]);
      const shown = d?.fields ? { ...lookState(n.fields as Fields | undefined, d.fields), ...(tint !== undefined ? { tint } : {}) }
        : drawn && Object.keys(drawn).length ? drawn : tint !== undefined ? { tint } : undefined;
      // #6895: a thing placed on an outline (`place --rect`, `--size`) is drawn on it, as the world lays its places
      const outline = outlineParam(n);
      const ref = d ? d.def.ref : old!, key = JSON.stringify([ref, to.p.map((v) => Math.round(v * 1000)), [to.yaw, ...(to.tilt ?? [])].map((v) => Math.round(v * 1000)), shown ?? null, outline ?? null]);
      live.add(eid);
      if (this.sent.get(eid) === key && m.entities.has(eid) && !(d && need(d.def))) continue;
      if (d && need(d.def)) defs.push(d.def);
      if (this.inHands.delete(eid) && !m.entities.has(eid)) hand(eid);
      // #8653: a thing made in a place of a thing already there (a roll laid on a table) appears in that place: the drop
      // from the sky is for what is put down on the ground
      else if (n.slot != null && n.parent && !m.entities.has(eid) && m.entities.has(this.entityOf(n.parent))) inPlace.push(eid);
      // K5: a part carried laid flat is drawn so (the layer's `r: [yaw, x, z]`), and stood up again once set down so
      const r = turnOf(to, this.tilted.has(eid));
      if (to.tilt) this.tilted.add(eid); else this.tilted.delete(eid);
      // #8371: a thing of a kind whose entry says it is ground cover, placed on an outline, covers it (ground-cover-recipe.ts)
      const cover = outline ? (d && 'cover' in d ? d.cover : KIND_COVER[plain(n.kind)]) : undefined;
      upserts.push({ id: eid, def: ref, in: { parent: 'world' }, p: [...to.p], r, ...(shown !== undefined ? { state: shown } : {}), ...(outline ? { params: { outline } } : {}), ...(cover ? { cover } : {}) });
      this.sent.set(eid, key);
    }
    // sent again with each diff until the layer has dropped it (a diff it did not apply loses nothing)
    if (!only) for (const o of this.gone) { if (m.entities.has(o) && !this.holds(o)) removes.push(o); else this.gone.delete(o); }
    const asked = only && new Set([...only].map(entityId));
    for (const eid of [...this.sent.keys()]) {
      if (live.has(eid) || (asked && !asked.has(eid))) continue;
      this.sent.delete(eid);
      if (m.entities.has(eid)) { removes.push(eid); if (inHandNow.has(eid)) { hand(eid); this.inHands.add(eid); } }
    }
    if (!upserts.length && !removes.length) return null;
    return { type: 'edge', kind: 'world-diff', seq: Math.max(seq, after ?? seq) + 1, at, by: 'engine', ...(handed.length ? { handed } : {}), ...(inPlace.length ? { inPlace } : {}), diff: { upserts, removes, defs, tiles: [] } };
  }
}

// A callback into the live hook's existing catalogue; no duplicate registry or definition ownership.
export const setHeldKinds = (kinds: CreatorKinds | null) => setHeldKindResolver(kinds ? entry => kinds.held(entry) : null);
