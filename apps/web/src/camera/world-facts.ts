// Camera C05 (#5345): what the world already publishes about each Soul's body, read from the page's stream records
// (`v2-engine/source`), so the camera knows instead of guessing (tracking issue #5340, sections 4.2, 4.10, 4.11).
// It observes only: nothing here draws, moves or changes anything a viewer sees.
//
// Feed it what the stream source gives the page, in order:
//
//   const facts = new WorldFacts();
//   facts.snapshot(s);              // a SnapshotRec (a baseline, a catch-up)
//   facts.part(p);                  // each PartRec: its nodes, removed ids, motion samples and private turns
//
// and ask, as often as every frame (answers are cached until the next snapshot or part changes something):
//
//   facts.of(body)                  // BodyFacts | null: everything below for one body (its node id)
//   facts.partners(body)            // the other bodies it shares an activity or a conversation with
//   facts.activity(id)              // one activity by its node id
//   facts.roomAt(floor, x, z)       // the room of `floor` that holds the point (mm, the floor's frame), or null
//   facts.version                   // goes up whenever anything changed: a planner can skip work while it stands
//   facts.changesSince(version)     // #6510: things added, removed or with a published state field changed since then
//
// What each answer is read from (all of it public, at the page's audience):
//
// - **activities**: a joint activity (a carry, a dance, a game, a lecture, a talk; `replica::activity`) is a node; each
//   member's body has a `souls:member` link to it, and the node's field 4 lists `[role, body, soul, link, intent]`.
//   An activity's members are the union of both. Its node may be private while the links are not: then `kind` is
//   null and the roles unknown. `started` is its field 2 (1 proposed, 2 started), null when the node is not public.
// - **reserved**: the thing a body is walking to use or using (a bench, a load, a ride), from its `souls:reserves`
//   link (`sim::forms`), written when the form is accepted, so it is known before the body arrives. A form that only
//   takes a seat still links the whole thing.
// - **ride**: the thing whose frame holds the body (a balloon's or a wheel's seat, a bench's, a group's carried
//   rider), from the tree, never from a footprint. `moving` is true for a thing on a course or with moving seats
//   (fields 80 and 88): `course` says the thing itself travels, `seat` that the body's own seat moves with its cabin.
//   `box` is the thing's size from its solids (field 12), scaled (field 23). `pose` is where the thing was placed in
//   the world (metres, unit quaternion) and `frame` its parent's pose: a course's places are in that frame (C10).
// - **place**: the floor the body stands on (an `eden:floor`, its level from field 5), the room that holds it (an
//   `eden:room` ancestor, else the room of that floor whose outline, field 11, holds the body's point) and the
//   building (the floor's parent thing). Null parts on the open ground.
// - **conversation**: the newest private conversation the body spoke or heard in, from `souls:said-privately`
//   (who and when, never words), with the world time of that turn. A public turn names no conversation.
//
// Positions are kept from node records and motion samples, so `place` follows a walk between parts; `roomAt` answers
// for any point the camera has interpolated itself. Units: positions µm in node records and samples, mm in outlines,
// solids and every answer here.
import type { NodeRec, PartRec, SampleRec, SaidRec, SnapshotRec } from '../v2-engine/source/source.ts';
import type { Happened } from '../v2-engine/source/sound-record.ts';
import { mul, rotate } from './space-map/inputs.ts';
import { entityId } from '../v2-engine/entity-id.ts';
import { layerDraws } from '../v2-engine/layer-draws.ts';
import { kindState, type Fields, type StateDef } from '../v2-engine/source/kinds-state.ts';
import { kindEntriesGeneration, kindEntry } from '../v2-engine/kind-entries.ts';
import type { LookRow } from '../../../../packages/form-rules/src/looks.ts';

export type Member = { body: string; role: string | null; soul: string | null };
export type Activity = {
  /** The activity's node id. */
  id: string;
  /** Its kind's full name (`namespace:name@hash`), and the plain name (`carry`, `dance` …); null when the node is not public. */
  kind: string | null;
  name: string | null;
  /** Field 2: true started, false proposed; null when the node is not public. */
  started: boolean | null;
  /** Every member body, the node's rows first in join order, then bodies known only by their link. */
  members: Member[];
};
/** A thing's size, mm in its own frame: the box around its solids. */
export type Box = { cx: number; cz: number; hx: number; hz: number; y0: number; y1: number };
/** A world pose: metres and a unit quaternion `[w, x, y, z]`. */
export type Pose = { p: [number, number, number]; q: [number, number, number, number] };
export type Ride = { id: string; kind: string; slot: number | null; moving: boolean; box: Box | null; course: boolean; seat: boolean; pose: Pose | null; frame: Pose | null };
/** `pose`: where the thing stands in the world (C15: a thing in use is framed where it is; a thing walked to is a
 *  destination), null when its node is not known. */
export type Reserved = { id: string; kind: string | null; box: Box | null; pose: Pose | null };
export type Place = {
  floor: string | null; level: number | null;
  room: string | null; roomName: string | null;
  building: string | null; buildingName: string | null;
};
export type Conversation = { id: string; members: string[]; at: number };
/** #6510: a thing added, removed, or with a published state field (its plain fields, its texts) changed, as a part told
 *  it: its node id, the `version` it came at, its world time (µs, the part's end), and where it stands (metres; null when
 *  its frame is not known). Place is not state: a thing that only moved is no change. Bodies, activities and the places
 *  bodies stand in (ground, floors, rooms) are never changes. */
export type Change = { id: string; what: 'added' | 'removed' | 'state'; at: number; t: number; place: [number, number, number] | null };
export type BodyFacts = {
  body: string;
  soul: string | null;
  activities: Activity[];
  reserved: Reserved | null;
  ride: Ride | null;
  place: Place;
  conversation: Conversation | null;
};

/** The parts of a node record kept here. */
type Node = {
  id: string; kind: string; plain: string; parent: string | null; slot: number | null;
  pos: [number, number, number]; rot: [number, number, number, number]; at: number;
  soul: string | null; links?: [string, string][]; crew?: Member[]; state?: number; origin?: string;
  solids?: number[][]; scale?: number; moving: boolean; course: boolean; seats?: number[]; outline?: number[][]; level?: number; name?: string | null;
  /** #6510: its published state, as text: its plain fields, and its texts whose words are known. */
  sig?: string; texts?: Record<number, string>;
  /** #6832: its plain fields (the same record the stream gave), from which a thing's state is read (`looks`). */
  fields?: Fields;
};

const MEMBER = 'souls:member', RESERVES = 'souls:reserves';
/** `eden:floor@…` → `floor`. */
const plainOf = (kind: string) => kind.split('@')[0].split(':').pop() ?? '';
const nameOf = (kind: string) => plainOf(kind) || null;
/** Kinds that are where a body is, never what it rides. */
const PLACES = new Set(['world', 'ground', 'floor', 'room', 'window', 'place', 'doorway']);
/** #6510: changes are kept CHANGES_FOR seconds of world time, at most CHANGES_MOST of them. */
export const CHANGES_FOR = 30, CHANGES_MOST = 200;
/** #6510: a value as text, its keys in order (a field's value is whole numbers, big ones too, texts, timed values or
 *  lists of them). */
const canon = (v: unknown): string => typeof v === 'bigint' ? `${v}n` : v instanceof Uint8Array ? `b${[...v].join(',')}` : Array.isArray(v) ? `[${v.map(canon).join(',')}]`
  : v && typeof v === 'object' ? `{${Object.keys(v).sort().map((k) => `${k}:${canon((v as Record<string, unknown>)[k])}`).join(',')}}` : JSON.stringify(v) ?? 'u';

/** #6484: the page's entity for a node: its old entity when the layer draws it (creator-kinds.ts), else one made from it. */
const entityOfNode = (n: Node) => (n.origin && layerDraws(n) ? n.origin : entityId(n.id));

function slim(n: NodeRec): Node {
  const plain = plainOf(n.kind);
  const level = n.fields?.[5];
  const state = n.crewMembers ? n.fields?.[2] : undefined;
  return {
    id: n.id, kind: n.kind, plain, parent: n.parent, slot: n.slot, pos: n.pos, rot: n.rot, at: n.at ?? -Infinity,
    soul: n.soul ?? null,
    ...(n.links ? { links: n.links } : {}),
    ...(n.origin ? { origin: n.origin } : {}),
    ...(n.crewMembers ? { crew: n.crewMembers.map((m) => ({ body: m.body, role: m.role, soul: m.soul })) } : {}),
    ...(typeof state === 'number' ? { state } : {}),
    ...(n.solids ? { solids: n.solids } : {}),
    ...(n.scale ? { scale: n.scale } : {}),
    moving: !!(n.course || n.seats), course: !!n.course,
    ...(n.seats ? { seats: Object.keys(n.seats).map(Number) } : {}),
    ...(plain === 'room' && n.outline ? { outline: n.outline } : {}),
    ...((plain === 'floor' || plain === 'room') && typeof level === 'number' ? { level } : {}),
    ...(n.placeName !== undefined ? { name: n.placeName } : {}),
    ...(n.fields ? { sig: canon(n.fields), fields: n.fields } : {}),
    ...(n.texts ? { texts: Object.fromEntries(Object.entries(n.texts).filter((e): e is [string, string] => e[1] !== null)) } : {}),
  };
}

/** #6832: a kind's looks table and state fields from its canonical entry bytes; null when its table plays no tune. */
type Sounding = { table: LookRow[]; state: Record<string, StateDef> };
/** #6832: the kind whose entry a thing follows: its own, or the entry an imported thing borrows (import-eden's field 27,
 *  a Mars chair's `eden:chair`), as world-state.ts reads its state. */
const entryOf = (n: Node): string => (typeof n.fields?.[27] === 'string' ? (n.fields[27] as string) : n.kind);
function soundingOf(bytes: Uint8Array): Sounding | null {
  let e: { looks?: { table?: unknown }; state?: Record<string, StateDef> };
  try { e = JSON.parse(new TextDecoder().decode(bytes)); } catch { return null; }
  const table = (Array.isArray(e?.looks?.table) ? e.looks.table : []) as LookRow[];
  if (!table.some((r) => (r as { do?: unknown; sound?: unknown })?.do === 'sound' && (r as { sound?: unknown }).sound === 'tune')) return null;
  const state = Object.fromEntries(Object.entries(e.state ?? {}).filter(([, d]) => typeof d?.n === 'number' && !['text', 'list', 'schedule'].includes(String(d.type))));
  return { table, state };
}

/** #6510: whether a node is a thing whose changes are told: not a body (a Soul's, or a body kind), not an activity (it
 *  has members), not a place bodies stand in, not the root. */
const toldOf = (n: Node) => n.parent !== null && !n.soul && n.plain !== 'body' && n.plain !== 'humanoid' && !n.crew && !PLACES.has(n.plain);
/** #6510: whether `b`'s published state differs from `a`'s: its plain fields, or a text whose words both know. */
function restated(a: Node, b: Node): boolean {
  if ((a.sig ?? '') !== (b.sig ?? '')) return true;
  for (const k in b.texts ?? {}) if (a.texts?.[+k] !== undefined && a.texts[+k] !== b.texts![+k]) return true;
  return false;
}

/** The box around a thing's solids `[cx, cz, hx, hz, yaw mdeg, y0, y1, …]`, mm in its frame, scaled; null with none. */
export function boxOf(solids: number[][] | undefined, scalePpm?: number): Box | null {
  if (!solids?.length) return null;
  let x0 = Infinity, x1 = -Infinity, z0 = Infinity, z1 = -Infinity, y0 = Infinity, y1 = -Infinity;
  for (const [cx, cz, hx, hz, yaw = 0, b = 0, t = 0] of solids) {
    const a = (yaw / 1000) * (Math.PI / 180), c = Math.abs(Math.cos(a)), s = Math.abs(Math.sin(a));
    const ex = hx * c + hz * s, ez = hx * s + hz * c;
    x0 = Math.min(x0, cx - ex); x1 = Math.max(x1, cx + ex); z0 = Math.min(z0, cz - ez); z1 = Math.max(z1, cz + ez);
    y0 = Math.min(y0, b); y1 = Math.max(y1, t);
  }
  const k = scalePpm ? scalePpm / 1e6 : 1;
  return { cx: ((x0 + x1) / 2) * k, cz: ((z0 + z1) / 2) * k, hx: ((x1 - x0) / 2) * k, hz: ((z1 - z0) / 2) * k, y0: y0 * k, y1: y1 * k };
}

/** Whether point (x, z) lies inside polygon `ring` (`[x, z]` rows). */
function inside(ring: number[][], x: number, z: number): boolean {
  let hit = false;
  for (let i = 0, j = ring.length - 1; i < ring.length; j = i++) {
    const [xi, zi] = ring[i], [xj, zj] = ring[j];
    if ((zi > z) !== (zj > z) && x < ((xj - xi) * (z - zi)) / (zj - zi) + xi) hit = !hit;
  }
  return hit;
}

/** Point (x, z) in a child's frame, given in its parent's: undo the child's position and rotation (`[w, x, y, z]` × 2^30). */
function intoFrame(pos: [number, number, number], rot: [number, number, number, number], x: number, z: number): [number, number] {
  const dx = x - pos[0] / 1000, dz = z - pos[2] / 1000;
  const [w, , y] = rot.map((v) => v / 2 ** 30);
  // A node's rotation is a turn about the vertical: the angle is 2·atan2(y, w); the inverse turns the point back.
  const a = -2 * Math.atan2(y, w), c = Math.cos(a), s = Math.sin(a);
  return [c * dx + s * dz, -s * dx + c * dz];
}

export class WorldFacts {
  /** Goes up whenever a snapshot or part changed anything this module answers from. */
  version = 0;
  private nodes = new Map<string, Node>();
  /** Nodes holding links of either type, and activity nodes (those with members): the few the indexes are built from. */
  private linked = new Set<string>();
  private crews = new Set<string>();
  /** Each floor's rooms. */
  private rooms = new Map<string, Set<string>>();
  private talks = new Map<string, Conversation>();
  private lastTalk = new Map<string, string>();
  // Built from the above once per version, on the first question after a change.
  private built = -1;
  private byActivity = new Map<string, Activity>();
  private activitiesOf = new Map<string, Activity[]>();
  private reservedBy = new Map<string, string>();
  /** #6484: each node's links read from either end, `[type, other end]` (built), the node the page draws as each entity
   *  and each Soul's body (kept). */
  private linksAt = new Map<string, [string, string][]>();
  private byEntity = new Map<string, string>();
  private bodyBySoul = new Map<string, string>();
  /** #6832: each kind's entry the stream defines (a creator's kind), by full name; each kind's sound rows (its looks
   *  table) and state fields, null for a kind whose table plays no tune or whose entry the page lacks; and the things
   *  of the kinds that sound, as of a version and the content entries' generation. */
  private defined = new Map<string, Uint8Array>();
  private sounding = new Map<string, Sounding | null>();
  private sounderIds: string[] = [];
  private soundersAt = '';
  private cache = new Map<string, BodyFacts | null>();

  /** #6510: what changed, newest last (CHANGES_FOR seconds of world time, at most CHANGES_MOST), and whether the page
   *  has had its first look (a snapshot, else a first part): what that holds is no change. */
  private changes: Change[] = [];
  private looked = false;

  /** A baseline (a first look, a catch-up): what it holds is no change. */
  snapshot(s: SnapshotRec): void { this.looked = true; this.apply(s.nodes, s.removed, [], [], null); }

  part(p: PartRec): void { const first = !this.looked; this.looked = true; this.apply(p.nodes, p.removed, p.samples, p.said ?? [], first ? null : p.to, p.happened); }

  /** #6510: the changes told after `version` (a `version` read earlier; -1 or less for every one kept), oldest first.
   *  The first look is no change: nothing is told until a part has been read after it. */
  changesSince(version: number): readonly Change[] {
    let i = this.changes.length;
    while (i > 0 && this.changes[i - 1].at > version) i--;
    return this.changes.slice(i);
  }

  /** `t`: a part's end (world µs); null for a snapshot, whose records are no change. */
  /** `happened`: the part's field sets (sound-record.ts): a thing's field set where its record is not sent again (a
   *  light switched on keeps its record) is a change of its state all the same. */
  private apply(nodes: NodeRec[], removed: string[], samples: SampleRec[], said: SaidRec[], t: number | null, happened: readonly Happened[] = []): void {
    if (!nodes.length && !removed.length && !samples.length && !said.some((x) => x.private) && !happened.length) return;
    const at = this.version + 1, told: Change[] = [];
    const tell = (id: string, what: Change['what']) => { if (t !== null) told.push({ id, what, at, t, place: this.pose(id, true)?.p ?? null }); };
    for (const id of removed) {
      const n = this.nodes.get(id);
      if (n && toldOf(n)) tell(id, 'removed');
      this.drop(id);
    }
    const added: [string, Change['what']][] = [];
    for (const rec of nodes) {
      const was = this.nodes.get(rec.id);
      this.drop(rec.id);
      const n = slim(rec);
      if (toldOf(n) && (!was || restated(was, n))) added.push([n.id, was ? 'state' : 'added']);
      this.nodes.set(n.id, n);
      this.byEntity.set(entityOfNode(n), n.id);
      if (rec.defines && rec.entry) { this.defined.set(rec.defines, rec.entry); this.sounding.delete(rec.defines); }
      if (n.soul) this.bodyBySoul.set(n.soul, n.id);
      if (n.links) this.linked.add(n.id);
      if (n.crew) this.crews.add(n.id);
      if (n.plain === 'room' && n.parent) { let r = this.rooms.get(n.parent); if (!r) this.rooms.set(n.parent, r = new Set()); r.add(n.id); }
    }
    for (const h of happened) {
      const n = h.field !== undefined ? this.nodes.get(h.node) : undefined;
      if (n && toldOf(n) && !added.some(([id]) => id === h.node)) added.push([h.node, 'state']);
    }
    // (placed once every record of the part is in: a thing added with its parent)
    for (const [id, what] of added) tell(id, what);
    if (told.length) {
      this.changes.push(...told);
      const keep = this.changes.findIndex((c) => c.t >= t! - CHANGES_FOR * 1e6);
      this.changes = this.changes.slice(Math.max(keep < 0 ? this.changes.length : keep, this.changes.length - CHANGES_MOST));
    }
    // A sample newer than its node's record moves it on (a walk between records); its frame comes with it.
    for (const [id, parent, slot, at, x, y, z] of samples) {
      const n = this.nodes.get(id);
      if (!n || at < n.at) continue;
      n.parent = parent; n.slot = slot; n.at = at; n.pos = [x, y, z];
    }
    for (const x of said) {
      const p = x.private;
      if (!p) continue;
      const members = [...new Set([x.speaker, ...p.members])];
      const was = this.talks.get(p.conversation);
      const c: Conversation = { id: p.conversation, members: was && was.at > x.at ? was.members : members, at: Math.max(x.at, was?.at ?? -Infinity) };
      this.talks.set(p.conversation, c);
      for (const m of members) {
        const last = this.talks.get(this.lastTalk.get(m) ?? '');
        if (!last || last.id === c.id || last.at <= x.at) this.lastTalk.set(m, c.id);
      }
    }
    this.version++;
  }

  private drop(id: string): void {
    const n = this.nodes.get(id);
    if (!n) return;
    this.nodes.delete(id); this.linked.delete(id); this.crews.delete(id);
    if (this.byEntity.get(entityOfNode(n)) === id) this.byEntity.delete(entityOfNode(n));
    if (n.soul && this.bodyBySoul.get(n.soul) === id) this.bodyBySoul.delete(n.soul);
    if (n.plain === 'room' && n.parent) this.rooms.get(n.parent)?.delete(id);
  }

  private build(): void {
    if (this.built === this.version) return;
    this.built = this.version;
    this.cache.clear(); this.byActivity.clear(); this.activitiesOf.clear(); this.reservedBy.clear(); this.linksAt.clear();
    const at = (id: string, type: string, other: string) => {
      let l = this.linksAt.get(id);
      if (!l) this.linksAt.set(id, l = []);
      if (!l.some(([t, o]) => t === type && o === other)) l.push([type, other]);
    };
    for (const id of this.linked) for (const [type, other] of this.nodes.get(id)!.links!) { at(id, type, other); at(other, type, id); }
    const add = (activity: string, m: Member) => {
      let a = this.byActivity.get(activity);
      if (!a) {
        const node = this.nodes.get(activity);
        a = { id: activity, kind: node?.kind ?? null, name: node ? nameOf(node.kind) : null,
          started: node?.state === 2 ? true : node?.state === 1 ? false : null, members: [] };
        this.byActivity.set(activity, a);
      }
      if (!a.members.some((x) => x.body === m.body)) a.members.push(m);
    };
    for (const id of this.crews) for (const m of this.nodes.get(id)!.crew!) add(id, m);
    // A link's record lists its other end: on a body it names the activity or the thing; on the activity or the thing
    // it names the body. For a membership the activity's end is the node with members, when it is public; otherwise,
    // as for a reservation, the body's end is the one that is a body (a `souls:body` kind, a Soul, or a crew lists it).
    const crewBodies = new Set<string>();
    for (const id of this.crews) for (const m of this.nodes.get(id)!.crew!) crewBodies.add(m.body);
    const isBody = (id: string) => { const n = this.nodes.get(id); return !!n?.soul || n?.plain === 'body' || crewBodies.has(id); };
    for (const id of this.linked) {
      for (const [type, other] of this.nodes.get(id)!.links!) {
        let body: string | null = null, end: string | null = null;
        if (type === MEMBER && this.crews.has(other) !== this.crews.has(id)) [body, end] = this.crews.has(other) ? [id, other] : [other, id];
        else if (isBody(id) !== isBody(other)) [body, end] = isBody(id) ? [id, other] : [other, id];
        if (!body || !end) continue;
        if (type === MEMBER) add(end, { body, role: null, soul: this.nodes.get(body)?.soul ?? null });
        else if (type === RESERVES) this.reservedBy.set(body, end);
      }
    }
    for (const a of this.byActivity.values()) {
      for (const m of a.members) {
        let l = this.activitiesOf.get(m.body);
        if (!l) this.activitiesOf.set(m.body, l = []);
        l.push(a);
      }
    }
  }

  /** #6484: the other ends of the links named `link` (its kind's own, `<its namespace>:<link>`) at the thing the page
   *  draws as `entity`, each a node id (a body) or a Soul's body; null when the page holds no node for that entity. */
  ends(entity: string, link: string): string[] | null {
    this.build();
    const id = this.byEntity.get(entity), n = id ? this.nodes.get(id) : undefined;
    if (!id || !n) return null;
    const type = `${n.kind.split(':')[0]}:${link}`;
    return [...new Set((this.linksAt.get(id) ?? []).flatMap(([t, other]) => (t === type ? [this.bodyOf(other) ?? other] : [])))];
  }

  /** #6484: the bodies that hold the thing the page draws as `entity`: the body it is in (held in the hand) and the
   *  bodies, or Souls' bodies, at the other end of its links. */
  holders(entity: string): string[] {
    this.build();
    const id = this.byEntity.get(entity), n = id ? this.nodes.get(id) : undefined;
    if (!id || !n) return [];
    const out = new Set<string>(), isBody = (b: string) => { const x = this.nodes.get(b); return !!x?.soul || x?.plain === 'body'; };
    if (n.parent && isBody(n.parent)) out.add(n.parent);
    for (const [, other] of this.linksAt.get(id) ?? []) { const b = this.bodyOf(other); if (b && isBody(b)) out.add(b); }
    return [...out];
  }

  /** #6832: the things (as the page draws them) whose kind's looks table plays a tune. */
  sounders(): readonly string[] {
    const at = `${this.version}:${kindEntriesGeneration()}`;
    if (this.soundersAt !== at) {
      this.soundersAt = at; this.sounderIds = [];
      for (const n of this.nodes.values()) if (!n.soul && n.parent !== null && this.soundOf(entryOf(n))) this.sounderIds.push(entityOfNode(n));
    }
    return this.sounderIds;
  }

  /** #6832: a kind's sound rows and state fields: from the entry the stream defines, else the page's content entry. */
  private soundOf(kind: string): Sounding | null {
    if (this.soundingGen !== kindEntriesGeneration()) { this.soundingGen = kindEntriesGeneration(); this.sounding.clear(); }
    let k = this.sounding.get(kind);
    if (k === undefined) { const bytes = this.defined.get(kind) ?? kindEntry(kind.split('@')[0]); this.sounding.set(kind, k = bytes ? soundingOf(bytes) : null); }
    return k;
  }
  private soundingGen = -1;

  /** #6832: the looks table of the thing the page draws as `entity`, as its kind's published entry has it, its state by
   *  field name from its node's fields, each enum field's values, and where it is (metres); null when the page holds no
   *  node for it or its kind's table plays no tune. The world's own facts: the page's drawing (a library def, a model)
   *  may carry no table. */
  looks(entity: string): { table: readonly LookRow[]; state: Record<string, boolean | number | string>; values(field: string): readonly string[] | undefined; at: [number, number, number] | null } | null {
    this.build();
    const id = this.byEntity.get(entity), n = id ? this.nodes.get(id) : undefined, k = n ? this.soundOf(entryOf(n)) : null;
    if (!id || !n || !k) return null;
    const state: Record<string, boolean | number | string> = {};
    for (const [name, v] of Object.entries(kindState(n.fields, k.state))) if (typeof v === 'boolean' || typeof v === 'string' || typeof v === 'number') state[name] = v; else if (typeof v === 'bigint') state[name] = Number(v);
    return { table: k.table, state, values: (f) => k.state[f]?.values, at: this.pose(id)?.p ?? null };
  }

  /** #6484: where node `id` is in the world (metres); null when its frame is not known. */
  at(id: string): [number, number, number] | null { return this.pose(id)?.p ?? null; }

  /** A link's end as a body: the node itself, or the body of the Soul it names (`<scope>.<n>` is `soul-<scope>-<n>`). */
  private bodyOf(end: string): string | null {
    return this.nodes.has(end) ? end : this.bodyBySoul.get(`soul-${end.replace('.', '-')}`) ?? null;
  }

  /** One activity by its node id, or null when nothing public names it. */
  activity(id: string): Activity | null { this.build(); return this.byActivity.get(id) ?? null; }

  /** Everything known about one body (its node id); null when the page has no such node and nothing names it. */
  of(body: string): BodyFacts | null {
    this.build();
    if (this.cache.has(body)) return this.cache.get(body)!;
    const n = this.nodes.get(body);
    const activities = this.activitiesOf.get(body) ?? [];
    const talk = this.talks.get(this.lastTalk.get(body) ?? '') ?? null;
    const out: BodyFacts | null = !n && !activities.length && !talk ? null : {
      body, soul: n?.soul ?? null, activities,
      reserved: this.reserved(body), ride: n ? this.ride(n) : null, place: this.place(n), conversation: talk,
    };
    this.cache.set(body, out);
    return out;
  }

  /** The other bodies `body` shares an activity or its newest conversation with. */
  partners(body: string): string[] {
    const f = this.of(body);
    if (!f) return [];
    const out = new Set<string>();
    for (const a of f.activities) for (const m of a.members) out.add(m.body);
    for (const m of f.conversation?.members ?? []) out.add(m);
    out.delete(body);
    return [...out];
  }

  /** The room of floor `floor` whose outline holds point (x, z), mm in the floor's frame; null for none. */
  roomAt(floor: string, x: number, z: number): string | null {
    for (const id of this.rooms.get(floor) ?? []) {
      const r = this.nodes.get(id);
      if (!r?.outline) continue;
      const [rx, rz] = intoFrame(r.pos, r.rot, x, z);
      if (inside(r.outline, rx, rz)) return id;
    }
    return null;
  }

  private reserved(body: string): Reserved | null {
    const id = this.reservedBy.get(body);
    if (!id) return null;
    const t = this.nodes.get(id);
    return { id, kind: t?.kind ?? null, box: boxOf(t?.solids, t?.scale), pose: t ? this.pose(id) : null };
  }

  private ride(n: Node): Ride | null {
    const p = n.parent ? this.nodes.get(n.parent) : undefined;
    if (!p || PLACES.has(p.plain)) return null;
    return { id: p.id, kind: p.kind, slot: n.slot, moving: p.moving, box: boxOf(p.solids, p.scale), course: p.course,
      seat: n.slot !== null && !!p.seats?.includes(n.slot), pose: this.pose(p.id), frame: this.pose(p.parent) };
  }

  /** Where node `id` was placed in the world (a course moves it on from there); the world's own frame for null.
   *  `loose` (#6510): an ancestor the page does not hold (the world's root is not published) is taken as the world's
   *  frame, rather than no answer. */
  private pose(id: string | null, loose = false): Pose | null {
    let p: Pose['p'] = [0, 0, 0], q: Pose['q'] = [1, 0, 0, 0];
    for (let n = id === null ? undefined : this.nodes.get(id), depth = 0; id !== null; depth++) {
      if (!n || depth > 32) return loose && !n && depth > 0 ? { p, q } : null;
      const nq: Pose['q'] = n.rot.every((v) => v === 0) ? [1, 0, 0, 0] : [n.rot[0] / 2 ** 30, n.rot[1] / 2 ** 30, n.rot[2] / 2 ** 30, n.rot[3] / 2 ** 30];
      const r = rotate(nq, p);
      p = [n.pos[0] / 1e6 + r[0], n.pos[1] / 1e6 + r[1], n.pos[2] / 1e6 + r[2]]; q = mul(nq, q);
      if (n.parent === null) break;
      n = this.nodes.get(n.parent);
    }
    return { p, q };
  }

  private place(n: Node | undefined): Place {
    const out: Place = { floor: null, level: null, room: null, roomName: null, building: null, buildingName: null };
    // Up the tree: the first room and the first floor; the point is the body's, or the ancestor's that stands on the floor.
    let at: Node | undefined = n;
    for (let i = 0; at && i < 32; i++) {
      const up: Node | undefined = at.parent ? this.nodes.get(at.parent) : undefined;
      if (!up) break;
      if (up.plain === 'room' && !out.room) { out.room = up.id; out.roomName = up.name ?? null; }
      if (up.plain === 'floor') {
        out.floor = up.id; out.level = up.level ?? null;
        if (!out.room) { out.room = this.roomAt(up.id, at.pos[0] / 1000, at.pos[2] / 1000); out.roomName = out.room ? this.nodes.get(out.room)?.name ?? null : null; }
        const b = up.parent ? this.nodes.get(up.parent) : undefined;
        if (b && !PLACES.has(b.plain)) { out.building = b.id; out.buildingName = b.name ?? null; }
        break;
      }
      at = up;
    }
    return out;
  }
}
