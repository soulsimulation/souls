// X1 (0.134): copied from v2/web/src/source/source.ts, so the old page's stream reader needs nothing from v2/web.
// A source of the world for the page (V5, #2714): something that says where the world is (a pointer), how it starts
// (a snapshot) and what changed (parts). V1's stream of numbered files is the first; V9 (history) and V13 add theirs
// by implementing `Source`. Times are world microseconds; positions micrometres in the node's parent frame (T4).

import type { CarryChange, CarryGrips, CrewMember } from './carry-record.ts';
import type { Happened } from './sound-record.ts';
import type { SkyFields } from './sky-record.ts';
import type { DefaultFamily } from './family-record.ts';
import type { Fields } from './kinds-state.ts';

/** One node as the page needs it, read from R1's replica after a part. */
export type NodeRec = {
  id: string;
  kind: string;
  parent: string | null;
  slot: number | null;
  /** Position in the parent's frame, µm. */
  pos: [number, number, number];
  /** Orientation `[w, x, y, z]`, each scaled by 2^30. */
  rot: [number, number, number, number];
  /** The world time of its newest motion sample, when it has moved (a body). */
  at: number | null;
  /** Today's id of an imported thing (import-eden's field 1), the key of V17's model table (V8). */
  origin?: string;
  /** Soul grant from the existing public body-of link; null when missing or ambiguous. */
  soul?: string | null;
  /** C05 (#5345): its public links the camera reads (`WORLD_LINKS`), each `[type, other end]`: a body's `souls:member`
   *  to its activity's node and `souls:reserves` to the thing it is using; and (#6484) its kinds' own links (a band's
   *  `eden:player`), which the soundscape reads. Absent when it has none. */
  links?: [string, string][];
  /** Solids `[cx, cz, hx, hz, yaw mdeg, y0, y1, tag, abs]` mm in its own frame (import-eden's field 12). */
  solids?: number[][];
  /** Slots `[n, x, y, z, yaw mdeg, capacity]` mm (field 13). */
  slots?: number[][];
  /** An area's outline `[x, z]` mm, world (import-eden's field 11). */
  outline?: number[][];
  /** A floor's surfaces `[y, [[x, z] …]]` mm in its thing's frame (field 14). */
  surfaces?: [number, number[][]][];
  /** E205: a floor's stair and ladder links (field 21, `sim::links::F_STAIRS`), each the world's own row: the link, its
   *  kind (`eden:ladder` …), its width and bottom and top heights mm, and its points `[x, z]` mm in the floor's frame (a
   *  face's rungs give the foot twice: climbed straight up there, then across to the face). */
  ways?: WayRow[];
  /** Today's def ref of an imported thing (import-eden's field 2, `name@version`). */
  def?: string;
  /** Its def's params (import-eden's field 19, W3), when it has any. */
  params?: Record<string, unknown>;
  /** The open ground's: the defs the world defines itself (import-eden's field 102), `[ref, stored def's JSON text]`. */
  defBodies?: [string, string][];
  /** The open ground's palette (import-eden's field 103, `souls:<palette>`: desert, playa, grass …), when it names one. */
  groundPalette?: string;
  /** R4 (0.134): a creator's tint (replica `tint::F_TINT`, field 145): `[part, rgb]` rows, `tint:whole` for the whole
   *  thing and `part:<name>` for a part; empty once undone. Absent when the thing was never recoloured. */
  tint?: [string, number][];
  /** A path thing's or a river's line `[x, z]` mm, world (field 16), and its width mm (field 17). */
  line?: number[][];
  lineWidth?: number;
  /** Doorways it owns `[x, z, yaw mdeg, width, height]` mm in its frame (field 22). */
  doorways?: number[][];
  /** A water's level, mm (field 18). */
  waterLevel?: number;
  /** Scale in parts per million (field 23). */
  scale?: number;
  /** The open ground's terrain tiles: side mm (field 24) and `[tx, tz, heights, classes]` (field 25). */
  tileSize?: number;
  tiles?: [number, number, Uint8Array, Uint8Array][];
  /** A body's public name and one-line description (fields 30, 31, by reference; V1b), null while unknown. */
  name?: string | null;
  description?: string | null;
  /** Exact recorded body-kind hash (field32); absent is the stated default. */
  body?: string;
  /** A named place's (or room's, or thing's) public name: import-eden's field 4, by its hash, with the words from the
   *  text files' `[hash, words]` rows (#3574); null while unknown. */
  placeName?: string | null;
  /** K18 (#6069): a creator's aliases for it (field 101, one a line) and description (field 106), by reference until
   *  their words are read, then the words; null while unknown (docs/design/soul-catalog.md section 3). */
  aliases?: string | null;
  what?: string | null;
  /** Its field 4 holds a creator's words (`{21: id}`), not the import's name hash. */
  creatorNamed?: true;
  /** A named place's building and storey (field 107: the building's id, and its level when it names one). */
  placeIn?: { building: string; level: number | null };
  /** A labelled part's box (field 108): `[cx, cy, cz, hx, hy, hz]` mm in its own frame. */
  partBox?: number[];
  /** The world node's day, night and weather fields (E6; V19, `sky/record.ts`). */
  sky?: SkyFields;
  /** The world node's default body family (#5068, field 146; `family-record.ts`): which slot of a default body is which hand. */
  family?: DefaultFamily;
  /** A moving node's course (field 80, `replica::schedule::F_COURSE`), its value's canonical bytes, for the replica's
   *  `courseAt` (#3603). */
  course?: Uint8Array;
  /** N14: the courses of a ride's seats that move with their cabins (field 88, `replica::schedule::F_SEAT_COURSES`), by
   *  slot, each its value's canonical bytes for `courseAt`: the slot's point in the thing's frame. */
  seats?: Record<number, Uint8Array>;
  /** Its plain fields by number (record key 6: whole numbers, texts, timed values), which hold its kind's state by each
   *  state field's `n` (#3871, `kinds/state.ts`); absent when it has none. */
  fields?: Fields;
  /** #5766: its kind's text fields (a board's `page`), by field number: the words of each `{21: id}` reference, from the
   *  part's text file, null while unknown. Absent when it holds none. */
  texts?: Record<number, string | null>;
  /** Public native activity membership and load-local two-hand records. */
  crewMembers?: CrewMember[];
  carryGrips?: CarryGrips;
  /** Validated node field presence, distinct from an unknown or undecodable contact record. */
  carryField?: 'absent'|'valid'|'invalid';
  /** A creator's kind (`souls:kind`, #3697): the full name it defines (field 1) and its canonical `souls-entry/1`
   *  record (field 2), for the page's kind catalogue (`kinds/catalogue.ts`). */
  defines?: string;
  entry?: Uint8Array;
};

/** E205: one stair or ladder row of a floor (`NodeRec.ways`). */
export type WayRow = { link: string; kind: string; width: number; y0: number; y1: number; points: [number, number][] };

/** E205: a floor's field 21 as `WayRow`s, read only in the shape the importer writes it (`[[link, kind, to, width, y0,
 *  y1, [[x, z] …]] …]`); a row in any other shape says nothing. Undefined when there is none. */
export function wayRows(v: unknown, key: (id: unknown) => string): WayRow[] | undefined {
  if (!Array.isArray(v)) return undefined;
  const n = (x: unknown) => (typeof x === 'bigint' ? Number(x) : typeof x === 'number' ? x : NaN);
  const text = (t: unknown) => (typeof t === 'string' ? t : t instanceof Uint8Array ? new TextDecoder().decode(t) : null);
  let out: WayRow[] | undefined;
  for (const r of v) {
    if (!Array.isArray(r) || r.length < 7 || !Array.isArray(r[6])) continue;
    const kind = text(r[1]), [width, y0, y1] = [n(r[3]), n(r[4]), n(r[5])];
    const points = (r[6] as unknown[]).map((p) => (Array.isArray(p) && p.length >= 2 ? [n(p[0]), n(p[1])] as [number, number] : null));
    if (!kind || ![width, y0, y1].every(Number.isFinite) || points.some((p) => !p || !p.every(Number.isFinite))) continue;
    try { (out ??= []).push({ link: key(r[0]), kind, width, y0, y1, points: points as [number, number][] }); } catch { /* a link the page cannot name says nothing */ }
  }
  return out;
}

/** Where the world is: its newest part's end, world time against wall time, and the world time up to which a still
 * world wrote nothing (V5b, #3460); the worker gives the latest `quietUntil` it found with every part before it
 * played, and keeps it after (it never steps back). */
export type Pointer = { newest: number | null; newestTo: number | null; period: number; anchorWorld: number; anchorWallMs: number; quietUntil: number | null };

/** One motion sample, as the part carried it: node, frame (parent node and slot), world time µs, position µm (V6). */
export type SampleRec = [string, string, number | null, number, number, number, number, [number, number, number, number]?];

/** One `souls:said` event (V1b): the speaker's body, world time µs, length µs, reach mm, its words' reference and the
 * words from the part's text file (null when the file does not hold them, e.g. removed). */
export type SaidRec = { speaker: string; at: number; length: number; reach: number; ref: string; words: string | null; private?: Private };
/** A private turn's public record (`souls:said-privately`, #3775): the conversation and its members; never words. */
export type Private = { conversation: string; members: string[] };

/** A run's move as it started (`souls:form-move`, #3741): the body, B2's record (times world µs) and the thing it acts
 * on; and a run's ending (`souls:form-ended`): the body, when and how. The page draws gestures from these alone. */
export type MoveRec = { body: string; name: string; start: number; ends: number[]; target: string | null; run?: string;
  /** Recorded resource names and target point name; no inferred hand or point coordinates. */
  limbs?: string[]; contact?: string;
  /** The move's authoritative field9 release, when present; time is world µs. */
  ended?: { at: number; how: string };
  /** Field 10 (#6951): where and when the glide its contact began lands (world µs; `on` the node, position µm in its frame). */
  land?: { at: number; on: string; position: [number, number, number] };
  /** Field 11 (#7373): the line of holds a climb passes and when each limb takes one (`hold` its index in `line`) or lets
   *  go (no `hold`); world µs, `line` µm in `on`'s frame, foot to top, its last point the place. */
  holds?: HoldLineRec;
  /** Field 12 (#8300): where on its thing (`on`) the contact is, µm in `on`'s frame, as contact begins (`at`) and as the
   *  move ends (`to`): they differ when a moving part carries the point (a door's handle on its leaf). */
  touch?: { on: string; at: [number, number, number]; to: [number, number, number] } };
/** A climb's line of holds and its contacts as the world publishes them (`replica::moves::HoldLine`). */
export type HoldLineRec = { on: string; line: [number, number, number][]; contacts: { at: number; limb: string; hold?: number }[] };
export type RunEndRec = { body: string; at: number; how: string; run?: string };

/** What one part changed, in the order played; `samples` is every motion sample in it, in entry order; `said` every
 * utterance in it (V1b). */
export type PartRec = { number: number; from: number; to: number; nodes: NodeRec[]; removed: string[]; samples: SampleRec[]; hash: boolean | null; said?: SaidRec[]; happened?: Happened[]; moves?: MoveRec[]; runEnds?: RunEndRec[]; carryChanges?: CarryChange[];
  carryError?: string;
  /** #5584: the samples, in this part, of the drawn nodes it removed (`samples` has none of theirs), in entry order; absent
   *  when there are none. Only the carry recording reads them: a load's way down with a crew that goes as it lands. */
  removedSamples?: SampleRec[];
  /** K4 (0.135): where each node on a course is over the part (../course-samples.ts). */
  courses?: Record<string, number[]>;
  /** First-day round 4: when each still node on a course moves on, world µs (../course-samples.ts `courseLeaves`). */
  leaves?: Record<string, number> };

/** The COMPLETE currently drawable public state, including no opaque-frame descendants. A new source/worker
 * cannot know the caller's previous nodes. No invented part time, effects, events or motion. */
export type SnapshotRec = { nodes: NodeRec[]; removed: string[] };

/** Reconcile a full snapshot against the actual caller's retained state, including a history/live/source restart. */
export function reconcileSnapshot(previous: Iterable<string>, snapshot: SnapshotRec): SnapshotRec {
  const present = new Set(snapshot.nodes.map(n => n.id));
  const removed = new Set(snapshot.removed);
  for (const id of previous) if (!present.has(id)) removed.add(id);
  return { nodes: snapshot.nodes, removed: [...removed] };
}

export type SourceEvents = {
  snapshot?(s: SnapshotRec): void;
  pointer(p: Pointer): void;
  part(p: PartRec): void;
  error(message: string): void;
};

export interface Source {
  start(on: SourceEvents): void;
  stop(): void;
}

/** R1 query node key9 is [link id, type, other id, audience], not the Merkle node layout.
 * Only a unique public body-of relation names a Soul; malformed or ambiguous relations stay unknown. */
export function publicSoul(links: unknown): string | null {
  if (!Array.isArray(links)) return null;
  const souls = new Set<string>();
  for (const link of links) {
    if (!Array.isArray(link) || typeof link[1] !== 'string' || link[1].split('@')[0] !== 'souls:body-of') continue;
    const id = link[2], audience = link[3];
    if (!(audience instanceof Map) || audience.size !== 1 || audience.get(1) !== 1
        || !Array.isArray(id) || id.length !== 2 || !(id[0] instanceof Uint8Array) || id[0].length !== 16
        || !((typeof id[1] === 'number' && Number.isSafeInteger(id[1]) && id[1] >= 0)
          || (typeof id[1] === 'bigint' && id[1] >= 0n && id[1] <= 0xffffffffffffffffn))) return null;
    const scope = Array.from(id[0], (b: number) => b.toString(16).padStart(2, '0')).join('');
    souls.add(`soul-${scope}-${id[1]}`);
  }
  return souls.size === 1 ? [...souls][0] : null;
}

/** C05 (#5345): the link types a node's record keeps for the page (`camera/world-facts.ts`). */
export const WORLD_LINKS = new Set(['souls:member', 'souls:reserves']);

/** C05: the public links of `WORLD_LINKS` types and (#6484) of kinds' own (`<namespace>:<link>`, a band's `player`) in a
 *  query node's key 9, `[type, other end]` (the other end as `key` names a node); undefined when there are none. A row not
 *  readable, or not for everyone, says nothing. */
export function publicLinks(links: unknown, key: (id: unknown) => string): [string, string][] | undefined {
  if (!Array.isArray(links)) return undefined;
  let out: [string, string][] | undefined;
  for (const link of links) {
    if (!Array.isArray(link) || typeof link[1] !== 'string') continue;
    const type = link[1].split('@')[0], audience = link[3];
    if ((!WORLD_LINKS.has(type) && type.startsWith('souls:')) || !(audience instanceof Map) || audience.size !== 1 || audience.get(1) !== 1) continue;
    try { (out ??= []).push([type, key(link[2])]); } catch { /* an end the page cannot name says nothing */ }
  }
  return out;
}
