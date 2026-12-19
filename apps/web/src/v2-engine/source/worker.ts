// X1 (0.134): copied from v2/web/src/source/worker.ts, so the old page's stream reader needs nothing from v2/web.
// The stream's worker (V5, #2714): fetches V1's pointer and parts, plays each part on R1's replica (WASM) in number
// order, and reads back the nodes the part changed, so the page's thread only draws. Started by `StreamSource`.
// The words path (V1b, #3361): it hands on each part's `souls:said` events (replica's event query) and a body's name
// and description (fields 30, 31), each with its words from the part's text file `<n>.text` (`[[reference, words],
// ...]`, the public audience's, written by V1's writer beside the part), a known node's kept by reference across
// parts (WORDS_SPARE: a said line's are not needed after its part). A named
// place's name (import-eden's field 4, a SHA-256 of its words) is a `[hash, words]` row of the same files (#3574).
import init, { StreamPlayer, readPointer } from 'replica';
import * as replica from 'replica';
import { decode } from 'cborg';
import { encode } from './profile.ts';
import { sha256Hex } from '@souls/world-compiler';
import { publicLinks, publicSoul, wayRows, type MoveRec, type RunEndRec, type NodeRec, type PartRec, type Pointer, type SaidRec, type SnapshotRec } from './source.ts';
import { happenedInPart } from './sound-record.ts';
import { readChanged } from './changed.ts';
import { skyFields } from './sky-record.ts';
import { defaultFamilyOf } from './family-record.ts';
import { BEHIND_US, CUT_US } from './clock.ts';
import { LateWords, readWords } from './late-words.ts';
import { fieldsOf } from './kinds-state.ts';
import { courseLeaves, coursePlaces, type CoursePlaces } from '../course-samples.ts';
import { unreadFormat } from '../stream-format.ts';
import {nativeId as key,carryFields,carryChangesInPart} from './carry-record.ts';
import { moveRec } from './move-record.ts';
import { backoffMs } from './backoff.ts';
import { PollDue } from './poll-due.ts';
import { PartAsk, varied, WAITS } from './part-ask.ts';
import { JoinedError, joinedFor, readJoined } from './joined.ts';

/** Parts fetched at once from the one played (#3822): a joiner far behind is not one round trip a part. 64 (#4898):
 *  a cold arrival on an hour-old checkpoint reads some 7,000 small part files. Only while no read is refused (#5068). */
const AHEAD = 64;
/** How often a catch-up says how far behind it is (#4684). */
const CATCHING_MS = 1000;
/** The fixed pointer cadence: while a starting world has no pointer yet, and the live reads' fallback when no part is
 *  due that the page can tell (#7644, poll-due.ts). */
const POLL_MS = 250;
/** While parts come by direct asks (#8089, part-ask.ts) the pointer is read this often: an edge changes it no faster.
 *  Read just after a part, so it is never out when the next is due; the fixed poll stands in half a second later. */
const POINTER_MS = 1000;
/** How far back from the stream's newest time a course's places are worked out: the page keeps them only for its newest
 *  84 s (bridge.ts publish: 12 s of chunks and a minute before them). A part that ends before that (every part of a cold
 *  arrival's catch-up but the last few) is given no places; one that spans it, only from there. Working out every
 *  course over every old part was 5 of the 5.7 s a cold Eden took to reach now (27 Nov). */
const COURSE_KEEP_US = 90_000_000;
/** Words held beyond those the known nodes name before the rest are let go (2 Dec): a said line is resolved in its own
 *  part, from that part's text file, and handed on as text, so nothing here asks for it again; kept, every line said
 *  stayed for as long as the page was open. A later part that names a let-go word reads its own text file, as now. */
const WORDS_SPARE = 1024;
/** #8808: how many fresh copies a page takes for the parts it cannot play in one generation. A generation's baseline is its
 *  first state, so a part refused from that too is refused until the next one. */
const RETAKES = 3;
/** #8808: a fresh copy is asked for at a random moment in this time after the part that called for it: every page of a world
 *  meets the same part at once, and a busy world's baseline is megabytes. */
const RETAKE_MS = 4000;
/** #8808: a baseline's first bytes, which name its format (stream-format.ts). */
const HEAD = 16;
/** #8096: for this long after the page went on to a new generation, a pointer that names the one it left is an edge's old
 *  copy. And how late after it was due a generation's first part is counted late. */
const LEFT_MS = 10_000, LATE_MS = 250;
/** #8808: after this many direct asks in a row that took SLOW_PARTS times as long as a part lasts, the pointer alone is read
 *  for the first of SLOW_MS, then, each time they are as slow again, for the next; a quick answer starts it over, so a short slow
 *  spell costs a good line little. Not at once the time passes a part's: up to about 680 ms the asks, one at a time, still bring parts sooner
 *  (asking.test.ts's made-up line: 1.5 s behind the world against 2.05 at 550 ms, 2.05 against 1.8 at 700). */
const SLOW = 3, SLOW_PARTS = 1.35, SLOW_MS = [4000, 8000, 16_000, 30_000] as const;

type Msg = { t: 'snapshot'; s: SnapshotRec } | { t: 'pointer'; p: Pointer } | { t: 'part'; p: PartRec } | { t: 'error'; message: string } | { t: 'format'; format: number }
  | { t: 'catching'; behind: number } | { t: 'out-of-step'; waits: boolean };
// This worker's own scope, taken once: a test harness that loads several workers in one process gives each its own.
const scope = self as unknown as Worker & { location?: { origin?: string } };
const post = (m: Msg, transfer: Transferable[] = []) => scope.postMessage(m, transfer);
/** #6359: the page has been hidden a while (bridge.ts `hidden`): the reader reads nothing until it is shown again, then
 *  polls at once. Only the poll pauses; a first install goes on to its end. */
let hidden = false;
/** The live poll, once the first install holds: run at once when the page is shown again. */
let wake: (() => void) | null = null;

const num = (v: unknown): number => (typeof v === 'bigint' ? Number(v) : (v as number));
const hex = (b: Uint8Array) => Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('');
type IdValue = [Uint8Array, number];
/** The id a `key` was made of. */
const idOf = (k: string): IdValue => { const [tag, n] = k.split('.') as [string, string]; return [Uint8Array.from(tag.match(/../g) ?? [], (x) => parseInt(x, 16)), Number(n)]; };
const rows = (v: unknown) => (v as unknown[][] | undefined)?.map((r) => r.map(num));

/** How long a pointer or part read may take before it is given up (25 Nov): a read that never answers would hold the
 *  poll, which waits for it, for good; given up, it is an error like a failed read, and the next poll reads again. */
const READ_MS = 5000;
/** #8096: and how long the origin's own pointer may take. No part is asked for or played meanwhile, though the edge may
 *  have them all; given up, the edge's pointer says what comes next. Shorter would give up on a viewer far from the
 *  origin whose connection to it has to be opened first. */
const LOOK_MS = 1000;
/** #6354: how long a baseline or its words may take: the largest (about 9 MB) at 1 Mbit/s is about 72 s, and this stays
 *  under the page's 120 s first-load limit (stream-health.ts). A read given up is a failed try like any other. */
const BASELINE_MS = 90_000;
/** #7986: how many times words are read before the page goes on without them (late-words.ts then asks for them), and the
 *  wait before the second (then twice it before the third). All of it takes no longer than READ_MS. */
const WORDS_TRIES = 3;
const WORDS_RETRY_MS = 250;
/** #7986: a world that has written no part for this long is still: it writes one each half second while anything moves. */
const STILL_MS = 1000;

/** #5068 item 13: whether a read was refused (any answer but a 2xx or a 404) or did not answer since this was last
 *  cleared, and how many polls in a row had one. A 404 is a file not written yet (the next part, a starting world's
 *  pointer): read again at the usual pace, as before. */
let refused = false;
let fails = 0;

/** `limitMs`: the read, body included, is given up after it (0: never). `head` (#8808) is given the first HEAD bytes as
 *  soon as they are here; when it throws, the rest is not read. */
async function get(url: URL, limitMs = 0, onRefused?: () => void, head?: (b: Uint8Array) => void): Promise<Uint8Array | null> {
  const res = await fetch(url, { cache: 'no-store', ...(limitMs ? { signal: AbortSignal.timeout(limitMs) } : {}) }).catch((e) => { refused = true; onRefused?.(); throw e; });
  if (!res.ok && res.status !== 404) { refused = true; onRefused?.(); }
  if (!res.ok) return null;
  if (!head || !res.body) return new Uint8Array(await res.arrayBuffer());
  const reader = res.body.getReader(), came: Uint8Array[] = [];
  let size = 0, looked = false;
  const all = () => { const b = new Uint8Array(size); let at = 0; for (const c of came) { b.set(c, at); at += c.length; } return b; };
  for (let r = await reader.read(); !r.done; r = await reader.read()) {
    came.push(r.value);
    size += r.value.length;
    if (looked || size < HEAD) continue;
    looked = true;
    try { head(all()); } catch (e) { void reader.cancel().catch(() => {}); throw e; }
  }
  return all();
}

function readPtr(bytes: Uint8Array): StreamPointer {
  const p = JSON.parse(readPointer(bytes));
  return { newest: p.newest, newestTo: p.newestTo ?? null, period: p.period, anchorWorld: p.anchorWorld, anchorWallMs: p.anchorWallMs, quietUntil: p.quietUntil ?? null, header: p.header, ...(p.baseline ? { baseline: p.baseline, generation: p.generation } : {}), ...(p.legacyHash ? { legacyVersion: p.legacyVersion, legacyNext: p.legacyNext, legacyHash: p.legacyHash } : {}), ...(p.handoffFrom ? { handoffFrom: p.handoffFrom } : {}), ...(p.asleep ? { asleep: true, stillUntil: p.stillUntil ?? null } : {}) };
}

/** A text reference has only its identity and optional removed/words fields (audience rules 6–8).
 * A kind's ordinary record may also have key 21, such as a plan's prerequisite slots. */
const refOf = (v: unknown): string | null => {
  if (!(v instanceof Map) || !v.has(21) || [...v.keys()].some(k => k !== 21 && k !== 22 && k !== 23)) return null;
  const id = v.get(21);
  return id ? key(id) : null;
};
/** The key of a name's hash (field 4), kept apart from `{21: id}` references. */
const nameKey = (b: Uint8Array) => `n:${hex(b)}`;
const SAID = 'souls:said';
const SAID_PRIVATELY = 'souls:said-privately'; // #3775: who spoke in a private conversation, and when; no words
const PLACE_NAME = 4;
const ALIASES = 101, WHAT = 106, PLACE_IN = 107, PART_BOX = 108; // the catalog's fields (docs/design/soul-catalog.md)
const MOVED = 'souls:form-move', RUN_ENDED = 'souls:form-ended';
const NAME = 30;
const DESCRIPTION = 31;
const COURSE = 80; // a moving node's course (#3603)
const SEATS = 88; // N14: the courses of a ride's seats that move with their cabins, by slot

function nodeRec(v: Map<number, unknown>): NodeRec {
  const pose = v.get(7) as Map<number, unknown> | undefined;
  const moved = v.get(8) as Map<number, unknown> | undefined;
  const f = (v.get(6) as Map<number, unknown>) ?? new Map();
  const rec: NodeRec = {
    id: key(v.get(1) as IdValue),
    kind: v.get(2) as string,
    parent: v.has(3) ? key(v.get(3) as IdValue) : null,
    slot: v.has(4) ? num(v.get(4)) : null,
    pos: ((pose?.get(2) as unknown[]) ?? [0, 0, 0]).map(num) as NodeRec['pos'],
    rot: ((pose?.get(3) as unknown[]) ?? [1 << 30, 0, 0, 0]).map(num) as NodeRec['rot'],
    at: moved ? num(moved.get(1)) : null,
    soul: publicSoul(v.get(9)),
  };
  const links = publicLinks(v.get(9), key); // C05 (#5345): membership and reservations, for the camera
  if (links) rec.links = links;
  // The importer's fields share numbers with a kind's own state fields (a fridge's `open` is field 1): each is read
  // only in the shape the importer writes it.
  const o = f.get(1);
  if (o instanceof Uint8Array) {
    rec.origin = new TextDecoder().decode(o);
    // W2 (0.135): the def it was imported from (import-eden's field 2), which the old page draws it by
    const d = f.get(2);
    if (d instanceof Uint8Array || typeof d === 'string') rec.def = typeof d === 'string' ? d : new TextDecoder().decode(d);
    // W3: its def's params (import-eden's field 19, today's JSON text)
    const p = f.get(19);
    if (p instanceof Uint8Array) try { const v = JSON.parse(new TextDecoder().decode(p)); if (v && typeof v === 'object' && !Array.isArray(v)) rec.params = v; } catch { /* drawn with the def's defaults */ }
  } else if (typeof o === 'string' && f.get(2) instanceof Uint8Array) (rec.defines = o), (rec.entry = f.get(2) as Uint8Array); // #3697: a creator's kind
  // the defs the world defines itself, on the open ground (import-eden's field 102: [[ref, today's JSON text] …])
  const own = f.get(102);
  if (Array.isArray(own)) rec.defBodies = own.flatMap((r) => (Array.isArray(r) && r[0] instanceof Uint8Array && r[1] instanceof Uint8Array
    ? [[new TextDecoder().decode(r[0]), new TextDecoder().decode(r[1])] as [string, string]] : []));
  // the open ground's palette (import-eden's field 103, `souls:<palette>`), which the page colours its ground by
  const palette = f.get(103);
  if (typeof palette === 'string' && f.has(25)) rec.groundPalette = palette;
  if (Array.isArray(f.get(11))) rec.outline = rows(f.get(11));
  if (Array.isArray(f.get(12))) rec.solids = rows(f.get(12));
  if (Array.isArray(f.get(13))) rec.slots = rows(f.get(13));
  if (f.has(14)) rec.surfaces = (f.get(14) as unknown[][]).map((r) => [num(r[0]), rows(r[1])!]);
  const ways = wayRows(f.get(21), key); // E205: a floor's stair and ladder links (`sim::links::F_STAIRS`)
  if (ways) rec.ways = ways;
  if (Array.isArray(f.get(16))) rec.line = rows(f.get(16));
  if (f.has(17)) rec.lineWidth = num(f.get(17));
  if (f.has(18)) rec.waterLevel = num(f.get(18));
  // C06: a doorway's owning end, `[link, kind, x, z, yaw mdeg, width, height]` (import-eden's field 22), for the space map
  if (Array.isArray(f.get(22))) rec.doorways = (f.get(22) as unknown[]).flatMap((r) => (Array.isArray(r) && r.length >= 7 ? [r.slice(2, 7).map(num)] : []));
  if (f.has(23)) rec.scale = num(f.get(23));
  if (f.has(24)) rec.tileSize = num(f.get(24));
  if (f.has(25)) rec.tiles = (f.get(25) as unknown[][]).map((t) => [num(t[0]), num(t[1]), t[2] as Uint8Array, t[3] as Uint8Array]);
  if (f.has(NAME)) rec.name = refOf(f.get(NAME));
  if (f.has(DESCRIPTION)) rec.description = refOf(f.get(DESCRIPTION));
  if (f.has(COURSE)) rec.course = encode(f.get(COURSE)); // #3603: re-encoded canonically, as the record holds it
  const seats = f.get(SEATS);
  if (seats instanceof Map) rec.seats = Object.fromEntries([...seats].map(([k, c]) => [num(k), encode(c)]));
  if (f.has(32)) rec.body = hex(f.get(32) as Uint8Array);
  if (f.get(33) instanceof Uint8Array) (rec as NodeRec & { look?: string }).look = new TextDecoder().decode(f.get(33) as Uint8Array); // V3: a Soul's own look's params (G2)
  // A place's name: the import's 32-byte hash, or (K18, #6069) a creator's words by reference, as are its aliases
  // (field 101) and description (106); a named place's building (107) and a labelled part's box (108).
  const placeName = f.get(PLACE_NAME), nameRef = refOf(placeName);
  if (placeName instanceof Uint8Array && placeName.length === 32) rec.placeName = nameKey(placeName);
  else if (nameRef) (rec.placeName = nameRef), (rec.creatorNamed = true);
  const aliases = refOf(f.get(ALIASES)), what = refOf(f.get(WHAT));
  if (aliases) rec.aliases = aliases;
  if (what) rec.what = what;
  const inside = f.get(PLACE_IN);
  if (Array.isArray(inside) && Array.isArray(inside[0])) rec.placeIn = { building: key(inside[0] as IdValue), level: inside.length > 1 ? num(inside[1]) : null };
  const box = f.get(PART_BOX);
  if (Array.isArray(box) && box.length === 6) rec.partBox = box.map(num);
  // R4 (0.134): a creator's tint, `[part, rgb]` rows (field 145)
  const tint = f.get(145);
  const text = (t: unknown) => (typeof t === 'string' ? t : t instanceof Uint8Array ? new TextDecoder().decode(t) : null);
  if (Array.isArray(tint)) rec.tint = tint.flatMap((r) => (Array.isArray(r) && r.length === 2 && text(r[0]) !== null ? [[text(r[0])!, num(r[1])] as [string, number]] : []));
  carryFields(rec,f); // membership, holds and (#5134) where an activity's node holds its slots' riders
  const fields = fieldsOf(f); // #3871: its kind's state, by field number
  if (fields) rec.fields = fields;
  // #5766: its kind's text fields (a board's page) by reference, their words put in beside them (resolveWords); the
  // name and description too (#7902: a kind's text field numbered 30, a calendar entry's words, is shown on its face)
  for (const [k, v] of f) {
    const ref = typeof k === 'number' ? refOf(v) : null;
    if (ref) (rec.texts ??= {})[k] = ref;
  }
  const sky = skyFields(f); // V19: the world node's day, night and weather
  if (sky) rec.sky = sky;
  const family = defaultFamilyOf(f); // #5068: what the world's default body is made of (the world node's field 146)
  if (family) rec.family = family;
  return rec;
}

function runKey(run: unknown): string | undefined {
  return run === undefined ? undefined : typeof run === 'number' || typeof run === 'bigint' ? String(run) : key(run as IdValue);
}

type StreamPointer = Pointer & { header: string; baseline?: string; generation?: string; legacyVersion?: number; legacyNext?: number; legacyHash?: string; handoffFrom?: string };

async function run(stream: URL) {
  // #4898: the first pointer is asked for while the WASM loads; only reading it needs the WASM.
  refused = false;
  let asked: Promise<Uint8Array | null> | null = get(new URL('pointer', stream), READ_MS).catch(() => null);
  await init();
  // A starting/restarting world may not have published its pointer yet. Keep one bounded read in flight;
  // parse only after it answers, outside the retry catch, so invalid pointer bytes remain a visible error.
  let first: Uint8Array | null = null;
  while (!first) {
    if (!asked) refused = false;
    first = await (asked ?? get(new URL('pointer', stream), READ_MS).catch(() => null));
    asked = null;
    fails = refused ? fails + 1 : 0;
    if (!first) await new Promise((resolve) => setTimeout(resolve, Math.max(POLL_MS, backoffMs(fails))));
  }
  let ptr = readPtr(first) as StreamPointer;
  let player: StreamPlayer;
  let active: string | undefined;
  let version = 0;
  let busy = false;
  let quiet: number | null = null;
  /** Up to when the courses' places are posted (K4): a still world writes no part, yet its rides go on moving. */
  let coursedTo = -Infinity;
  const words = new Map<string, string>();
  /** The words each known node names (name, description, place name): the only ones a later part may need again. */
  const named = new Map<string, string[]>();
  let wordsKept = 0;
  /** #7986: the known nodes that name words the page does not hold (lost, late or hidden), and whether any words have
   *  come since those were last looked at: a node whose words came is said again with the next part (`filled`), or at once in a still world. */
  const lacking = new Map<string, string[]>();
  let came = false;
  /** When a part was last played, by this page's clock. */
  let playedAt = -Infinity;
  const letWordsGo = () => {
    if (words.size <= Math.max(WORDS_SPARE, 2 * wordsKept)) return;
    const keep = new Set<string>();
    for (const refs of named.values()) for (const r of refs) keep.add(r);
    for (const ref of words.keys()) if (!keep.has(ref)) words.delete(ref);
    wordsKept = words.size;
  };
  const known = new Map<string, NodeRec>();
  let drawn = new Set<string>();
  const text = new TextDecoder();
  const path = (p: StreamPointer, file: string) => p.generation ? `g/${p.generation}/${file}` : file;
  const addWords = (b: Uint8Array | null) => {
    if (!b) return;
    for (const [id, w] of decode(b, { useMaps: true }) as [IdValue | Uint8Array, Uint8Array][]) came = true, words.set(id instanceof Uint8Array ? nameKey(id) : key(id), text.decode(w));
  };
  // A part's file (`suffix` '') or its words ('.text'), with the next AHEAD up to `upTo` (the newest the pointer names)
  // already asked for. `undefined`: it was to come in a joined object and did not, so it is read on its own (#5239).
  const fetching = new Map<string, Promise<Uint8Array | null | undefined>>();
  // While reads are refused (#5068 item 13), and after they were until a part is read again, only the part played is asked
  // for, never AHEAD at once; and a read ahead that was refused is not kept for its part's turn, which reads it again (it
  // used to leave one part a poll after an outage). A file that is not there (404: a part with no words) is kept, as
  // before, so it is asked for once, not again with every later part's read ahead.
  let partRead = false;
  const partFile = (p: StreamPointer, n: number, suffix: string, upTo = p.newest ?? n): Promise<Uint8Array | null> => {
    const ahead = refused || (fails > 0 && !partRead) ? 1 : AHEAD;
    for (let k = n; k < n + ahead && k <= upTo; k++) {
      const file = path(p, `${k}${suffix}`);
      if (fetching.has(file)) continue;
      let lost = false;
      const read = get(new URL(file, stream), READ_MS, () => { lost = true; }).catch(() => null);
      fetching.set(file, read);
      void read.then((b) => { if (b) partRead = true; else if (lost && fetching.get(file) === read) fetching.delete(file); });
    }
    const file = path(p, `${n}${suffix}`);
    const bytes = fetching.get(file) ?? get(new URL(file, stream), READ_MS);
    fetching.delete(file);
    return bytes.then((b) => (b === undefined ? partFile(p, n, suffix, upTo) : b));
  };
  // #7986: a part's words file holds only the words new to a reader, so a lost one is not repaired by a later part. It is
  // lost unless its bytes came whole: the writer puts one beside every part before the pointer names the part, so one
  // that is not there (404) is lost too. It is read again at once, `tries` in all and only while such reads do not keep failing,
  // and then left to `late`: the page plays on without it.
  const late = new LateWords((b) => addWords(b), BASELINE_MS, () => hidden);
  const wordsFile = async (file: string, first: Promise<Uint8Array | null>, tries: number): Promise<Uint8Array | null> => {
    const url = new URL(file, stream), began = performance.now();
    let b = await first.catch(() => null);
    for (let k = 1; !b && k < tries && !late.failing; k++) {
      await new Promise((resolve) => setTimeout(resolve, WORDS_RETRY_MS * k));
      const left = READ_MS - (performance.now() - began);
      if (left <= 0) break;
      b = await readWords(url, Math.ceil(left));
    }
    if (!b) late.add(url);
    return b;
  };
  const partWords = (p: StreamPointer, n: number, tries: number, upTo?: number) => wordsFile(path(p, `${n}.text`), partFile(p, n, '.text', upTo), tries);
  // #8089: the writer puts a part in place, then its words, then the pointer that names it. A part got by a direct ask can
  // be here before its words, so a words file that is not there means "not yet" until the pointer names the part.
  const askedWords = async (p: StreamPointer, n: number): Promise<Uint8Array | null> => {
    const url = new URL(path(p, `${n}.text`), stream), began = performance.now(), left = () => Math.ceil(READ_MS - (performance.now() - began));
    let b = await readWords(url, READ_MS);
    for (let k = 0, final = false; !b && !final; k++) {
      await new Promise((resolve) => setTimeout(resolve, varied(WAITS[Math.min(k, WAITS.length - 1)]!)));
      if (left() <= 0) break;
      // past the waits, or at once where words files keep failing (one lost for good is asked for all generation)
      if (late.failing || k >= WAITS.length - 1) final = await get(new URL('pointer', stream), left()).then((x) => { const q = x && readPtr(x) as StreamPointer; return !!q && (q.generation !== p.generation || (q.newest ?? -1) >= n); }, () => false);
      if (left() > 0) b = await readWords(url, left());
    }
    if (!b) late.add(url);
    return b;
  };
  // #5239: a page that has just put a generation's first picture in place asks for its parts and their words joined
  // (joined.ts), and each is played as it comes, as if it had been asked for alone. What does not come, or comes wrong,
  // is read on its own; so is everything from an origin that joins nothing (a 404, not asked again).
  // After an error nothing more of what was joined is used: wrong bytes are refused once, not at each part after them.
  let cold = false, joins = true, joined = false;
  /** #8808: the last part asked for in a joined object, and the one refused out of one: it is read on its own first. */
  let joinedTo = -1, joinedBad = -1;
  const join = (p: StreamPointer) => {
    if (!cold) return;
    cold = false;
    if (!joins || refused || fails > 0 || !p.generation || p.newest === null || Number(player.next()) !== 0) return;
    for (const j of joinedFor(p.newest)) {
      joined = true;
      if (j.kind === 'parts') joinedTo = Math.max(joinedTo, j.to);
      const waiting = new Map<number, { file: string; read: Promise<Uint8Array | null | undefined>; give: (b: Uint8Array | null | undefined) => void }>();
      for (let n = j.from; n <= j.to; n++) {
        const file = path(p, j.kind === 'parts' ? String(n) : `${n}.text`);
        let give!: (b: Uint8Array | null | undefined) => void;
        const read = new Promise<Uint8Array | null | undefined>((ok) => { give = ok; });
        waiting.set(n, { file, read, give });
        fetching.set(file, read);
      }
      readJoined(new URL(path(p, `${j.from}-${j.to}.${j.kind}`), stream), j, (n, b) => {
        if (b) partRead = true;
        waiting.get(n)!.give(b);
        waiting.delete(n);
      }).catch((e: unknown) => {
        // Only an answer that refuses, or a failed read, is a refused read (backoffMs); a wrong or stalled object is not.
        const status = e instanceof JoinedError ? e.status : 0;
        if (status === 404 || status === 200) joins = false;
        else if (status !== undefined) refused = true;
        for (const w of waiting.values()) if (fetching.get(w.file) === w.read) fetching.delete(w.file);
        for (const w of waiting.values()) w.give(undefined);
      });
    }
  };
  const query = (q: Map<number, unknown>) => decode(player.query(encode(q)), { useMaps: true });
  // #4684: the changed nodes in one query (7), read at the part's size; null once a replica refuses it (an older one).
  let manyOk = true;
  const many = (ids: readonly IdValue[]): Map<string, Map<number, unknown>> | null => {
    if (!manyOk) return null;
    try {
      return new Map((query(new Map<number, unknown>([[1, 7], [2, ids]])) as Map<number, unknown>[]).map(v => [key(v.get(1) as IdValue), v]));
    } catch { manyOk = false; return null; }
  };
  const resolveWords = (nodes: NodeRec[]) => {
    for (const r of nodes) {
      // #7986: and its text fields' (a board's, a sign's): a part that changes the node no longer carries their words
      const refs = [r.name, r.description, r.placeName, r.aliases, r.what, ...Object.values(r.texts ?? {})].filter((x): x is string => !!x);
      if (refs.length) named.set(r.id, refs); else named.delete(r.id);
      const lacks = refs.filter((x) => !words.has(x));
      if (lacks.length) lacking.set(r.id, lacks); else lacking.delete(r.id);
      if (r.name) r.name = words.get(r.name) ?? null;
      if (r.description) r.description = words.get(r.description) ?? null;
      if (r.placeName) r.placeName = words.get(r.placeName) ?? null;
      if (r.aliases) r.aliases = words.get(r.aliases) ?? null;
      if (r.what) r.what = words.get(r.what) ?? null;
      if (r.texts) for (const k in r.texts) { const ref = r.texts[k]; r.texts[k] = ref ? words.get(ref) ?? null : null; }
    }
  };
  // Preserve opaque local records in the WASM/public copy and here. Drawing may only observe a complete actual
  // public frame chain; a missing private frame is never an identity/world transform. Its depth from the root, or -1.
  const depthOf = (id: string): number => {
    const seen = new Set<string>();
    for (let depth = 0; depth <= 32; depth++) {
      if (seen.has(id)) return -1;
      seen.add(id);
      const n = known.get(id);
      if (!n) return -1;
      if (n.parent === null) return depth;
      id = n.parent;
    }
    return -1;
  };
  // #4684: what a part changes is worked out from the nodes it changed and the nodes under them, not the whole world:
  // the records by their frame (kept whether or not the frame is known), and the nodes on a course.
  const under = new Map<string, Set<string>>();
  const coursed = new Set<string>();
  const unhang = (n: NodeRec | undefined) => {
    if (n?.parent == null) return;
    const s = under.get(n.parent);
    if (s?.delete(n.id) && !s.size) under.delete(n.parent);
  };
  const onCourse = () => [...coursed].filter(id => drawn.has(id)).map(id => known.get(id)!);
  const observe = (nodes: NodeRec[], removed: string[], samples: PartRec['samples'], rest?: Omit<PartRec, 'nodes' | 'removed' | 'samples'>) => {
    for (const id of removed) { unhang(known.get(id)); known.delete(id); coursed.delete(id); named.delete(id); lacking.delete(id); }
    for (const node of nodes) {
      unhang(known.get(node.id));
      known.set(node.id, node);
      if (node.parent !== null) { let s = under.get(node.parent); if (!s) under.set(node.parent, s = new Set()); s.add(node.id); }
      if (node.course || node.seats) coursed.add(node.id); else coursed.delete(node.id);
    }
    // Only a changed or removed node, or one under it, can become drawable or stop being: every other one stays as it was.
    const touched = new Set<string>([...removed, ...nodes.map(n => n.id)]);
    for (const id of touched) for (const k of under.get(id) ?? []) touched.add(k);
    const changed = new Set(nodes.map(n => n.id));
    const shown: [number, string][] = [], gone: string[] = [];
    for (const id of touched) {
      const d = depthOf(id);
      if (d < 0) { if (drawn.delete(id)) gone.push(id); continue; }
      if (changed.has(id) || !drawn.has(id)) shown.push([d, id]);
      drawn.add(id);
    }
    shown.sort((a, b) => a[0] - b[0]); // a frame before what is in it
    const visible = shown.map(([, id]) => {
      const n = known.get(id)!;
      return { ...n, ...(n.tiles ? { tiles: n.tiles.map(t => [t[0], t[1], t[2].slice(), t[3].slice()] as NonNullable<NodeRec['tiles']>[number]) } : {}) };
    });
    const transfer: Transferable[] = [];
    // A retained unresolved record may become drawable later; transfer fresh buffers, retaining its exact bytes.
    for (const n of visible) for (const t of n.tiles ?? []) transfer.push(t[2].buffer as ArrayBuffer, t[3].buffer as ArrayBuffer);
    // K4 (0.135): where each node on a course is over the part, so the page never loads the replica (course-samples.ts)
    // Only over the time the page keeps (COURSE_KEEP_US): the places it is given for that time are the same as before.
    const keepFrom = (ptr.newestTo ?? rest?.to ?? 0) - COURSE_KEEP_US, kept = !!rest && rest.to >= keepFrom && !!replica.courseAt;
    const courses = kept ? coursePlaces(replica.courseAt, onCourse(), Math.max(rest.from, keepFrom), rest.to) : {};
    if (rest) coursedTo = Math.max(coursedTo, rest.to);
    // First-day round 4: when each still thing on a course moves on (a balloon at its stop takes off). A part that spans
    // the kept time's start also says it as of that start, as the parts before it, which are given none, would have.
    const leaves = kept ? { ...(rest.from < keepFrom ? courseLeaves(replica.courseAt, onCourse(), keepFrom) : {}), ...courseLeaves(replica.courseAt, onCourse(), rest.to) } : {};
    // #5584: a node this part removed (not one only hidden: it is still known), in a frame that is still drawn
    const ended = new Set(gone.filter(id => !known.has(id)));
    const removedSamples = ended.size ? samples.filter(s => ended.has(s[0]) && drawn.has(s[1])) : [];
    if (rest) post({ t: 'part', p: { ...rest, nodes: visible, removed: gone, samples: samples.filter(s => drawn.has(s[0])), ...(removedSamples.length ? { removedSamples } : {}), ...(Object.keys(courses).length ? { courses } : {}), ...(Object.keys(leaves).length ? { leaves } : {}) } }, transfer);
    else post({ t: 'snapshot', s: { nodes: visible, removed: gone } }, transfer);
    letWordsGo();
  };
  // #4535: a baseline in a format this page's bundle cannot read is never played: the page reloads for the new one
  // (stream-format.ts) instead of sitting frozen.
  // #8808: a generation's baseline never changes, so one whose format was refused is not read again; the page is told at each try.
  // #8096: at a crossing the new baseline's first bytes are read beside its first part, not before it: looked at before that part is played.
  let newHead: Promise<void> | null = null;
  const checkHead = async (p: StreamPointer) => {
    await newHead;
    newHead = null;
    refuseFormat(p);
  };
  let unread: { generation: string; format: number } | null = null;
  const refuseFormat = (p: StreamPointer, b?: Uint8Array) => {
    const format = b ? unreadFormat(b) : unread && unread.generation === p.generation ? unread.format : null;
    if (format === null) return;
    unread = { generation: p.generation!, format };
    post({ t: 'format', format });
    throw new Error(`stream-format ${format}`);
  };
  // #8808: a part refused when it is applied never stands in the way for longer than it must. The page drops its copy and
  // takes the current baseline, which helps when its own copy was wrong (a hand-off is crossed without reading the new
  // baseline); the picture drawn stays meanwhile. The same part refused again is wrong for every reader: only the next
  // generation helps, so the page says that it is out of step and reads the pointer alone, ever less often, until then.
  let retake = false, stuck = false;
  let bad: { generation?: string; n: number; times: number } = { n: -1, times: 0 };
  /** The part just refused, until the read that met it ends. */
  let refusedPart: number | null = null;
  /** The last part of this generation the page has shown. */
  let shownTo = -1;
  const apply = <T>(n: number, play: () => T): T => { try { return play(); } catch (e) { refusedPart = n; throw e; } };
  /** Puts the page's copy aside; whether a new one is to be taken (after a random wait, RETAKE_MS). */
  const putAside = (n: number): boolean => {
    if (bad.generation !== active) bad = { generation: active, n: -1, times: 0 };
    stuck = n === bad.n || ++bad.times > RETAKES;
    bad.n = n;
    retake = true;
    post({ t: 'out-of-step', waits: stuck });
    return !stuck;
  };
  const install = async (p: StreamPointer) => {
    refuseFormat(p);
    newHead = null;
    // #4898: a baseline's words are asked for beside it. #7986: if they cannot be had the picture is shown without them.
    const said = /^[0-9a-f]{64}$/.test(p.generation ?? '') ? get(new URL(path(p, 'baseline.text'), stream), BASELINE_MS) : null;
    said?.catch(() => {});
    const header = await get(new URL(`../../../headers/${p.header}`, stream), READ_MS);
    if (!header) throw new Error('no header');
    if (!p.generation) { player = new StreamPlayer(header); active = undefined; retake = stuck = false; return; }
    if (!/^[0-9a-f]{64}$/.test(p.generation) || p.baseline !== p.generation) throw new Error('stream-generation-record');
    const baseline = await get(new URL(path(p, 'baseline'), stream), BASELINE_MS, undefined, (b) => refuseFormat(p, b));
    // #6354: refused or not there is not corruption: only bytes that came and do not match are a hash error
    if (!baseline) throw new Error('stream-baseline-refused');
    // Private HTTP viewers may lack SubtleCrypto; keep exact SHA-256 verification on both paths.
    if ((globalThis.crypto?.subtle ? hex(new Uint8Array(await crypto.subtle.digest('SHA-256', baseline as BufferSource))) : sha256Hex(baseline)) !== p.baseline) throw new Error('stream-baseline-hash');
    refuseFormat(p, baseline);
    const nextPlayer = StreamPlayer.fromBaseline(header, baseline);
    let nodes: NodeRec[], nextVersion: number;
    try {
      const baselineRecord = decode(baseline, { useMaps: true }) as Map<number, unknown>;
      nextVersion = num((baselineRecord.get(3) as Map<number, unknown>).get(1));
      if (p.legacyHash && nextPlayer.publicHash() !== p.legacyHash) throw new Error('stream-handoff-baseline');
      late.clear(); // this baseline's words hold all its state names
      if (said) addWords(await wordsFile(path(p, 'baseline.text'), said, WORDS_TRIES));
      nodes = (decode(nextPlayer.snapshot(), { useMaps: true }) as Map<number, unknown>[]).map(nodeRec);
    } catch (error) { nextPlayer.free(); throw error; }
    const previous = player;
    // #8808: a copy taken again starts before what is drawn: it is shown once it is as far (catchUp), never going back
    if (active !== p.generation) shownTo = -1;
    player = nextPlayer; version = nextVersion; active = p.generation; cold = true; retake = stuck = false; joinedTo = -1;
    for (const file of fetching.keys()) if (!file.startsWith(path(p, ''))) fetching.delete(file); // an older generation's
    previous?.free();
    if (shownTo >= 0) return;
    resolveWords(nodes);
    showAll(nodes);
  };
  // The whole public copy as one snapshot: what a baseline or a catch-up shows.
  const showAll = (nodes: NodeRec[]) => {
    const present = new Set(nodes.map(n => n.id));
    observe(nodes, [...known.keys()].filter(id => !present.has(id)), []);
  };
  // #3822: a joiner far behind plays the parts the clock would cut past anyway (more than BEHIND_US + CUT_US before
  // the newest) deferred: no digest each, nothing read back or posted. The state they make is then checked against
  // the newest claimed digest once and shown as one snapshot; the parts after it play as before.
  // #4684: it says how far behind it is as it goes (at most every CATCHING_MS, across polls), so a page whose reader is
  // catching up says so rather than that the stream is not there; only for a part it played, so a reader whose parts
  // stop coming says nothing and the page's silence notice still shows.
  let saidAt = -Infinity;
  const catchUp = async (p: StreamPointer, last: number): Promise<boolean> => {
    let any = false;
    while (Number(player.next()) <= last) {
      const n = Number(player.next());
      const said = partFile(p, n, '.text', last).catch(() => null);
      const bytes = await partFile(p, n, '');
      if (!bytes) break;
      await checkHead(p);
      version = JSON.parse(apply(n, () => player.playDeferred(bytes))).version;
      addWords(await wordsFile(path(p, `${n}.text`), said, 1));
      any = true;
      playedAt = performance.now();
      if (performance.now() - saidAt >= CATCHING_MS) { saidAt = performance.now(); post({ t: 'catching', behind: (p.newest ?? n) - n }); }
    }
    if (!any || Number(player.next()) <= shownTo) return false;
    apply(Number(player.next()) - 1, () => player.verify());
    const nodes = (decode(player.snapshot(), { useMaps: true }) as Map<number, unknown>[]).map(nodeRec);
    resolveWords(nodes);
    showAll(nodes);
    shownTo = Number(player.next()) - 1;
    return true;
  };
  // #7986: the nodes whose words came since they were last said, but those the part itself says, as they are now.
  const filled = (said: Set<string>): NodeRec[] => {
    if (!came) return [];
    came = false;
    const ids = [...lacking].filter(([id, refs]) => !said.has(id) && refs.some((x) => words.has(x))).map(([id]) => idOf(id));
    if (!ids.length) return [];
    const now = readChanged(ids, key,
      (id) => query(new Map<number, unknown>([[1, 1], [2, id]])) as Map<number, unknown>,
      () => new Map((decode(player.snapshot(), { useMaps: true }) as Map<number, unknown>[]).map(v => [key(v.get(1) as IdValue), v])),
      nodeRec, many);
    for (const id of now.removed) lacking.delete(id);
    return now.nodes;
  };
  /** Up to when the part last played goes (world µs). */
  let playedTo: number | null = null;
  // `asked`: the part's bytes, got by a direct ask (#8089)
  const playOne = async (p: StreamPointer, asked?: Uint8Array): Promise<boolean> => {
    const n = Number(player.next());
    refuseFormat(p);
    const bytes = asked ?? await partFile(p, n, '');
    if (!bytes) return false;
    await checkHead(p);
    // #3822: the state's digest is worked out once a batch, at the newest part, not at each one before it.
    const played = JSON.parse(apply(n, () => (n < (p.newest ?? n) ? player.playDeferred(bytes) : player.play(bytes))));
    const changed = query(new Map<number, unknown>([[1, 5], [2, version]])) as [IdValue, number][];
    version = played.version;
    playedTo = played.to;
    playedAt = performance.now();
    const { nodes, removed } = readChanged(
      changed.map(([id]) => id), key,
      (id) => query(new Map<number, unknown>([[1, 1], [2, id]])) as Map<number, unknown>,
      () => new Map((decode(player.snapshot(), { useMaps: true }) as Map<number, unknown>[]).map(v => [key(v.get(1) as IdValue), v])),
      nodeRec,
      many,
    );
    const samples = JSON.parse(player.samples());
    let happened: PartRec['happened'] = [];
    try { happened = happenedInPart(bytes); } catch { /* sound observes only a successfully played part */ }
    const events = decode(player.events(), { useMaps: true }) as Map<number, unknown>[];
    const said: SaidRec[] = [], moves: MoveRec[] = [], runEnds: RunEndRec[] = [];
    for (const e of events) {
      if (e.get(1) === SAID_PRIVATELY) {
        const f = e.get(2) as Map<number, unknown>, conv = f.get(1) as IdValue | undefined;
        if (conv) said.push({ speaker: key(e.get(3) as IdValue), at: num(e.get(4)), length: 0, reach: 0, ref: `private:${key(conv)}`, words: null,
          private: { conversation: key(conv), members: ((f.get(3) ?? []) as IdValue[]).map(key) } });
        continue;
      }
      if (e.get(1) === MOVED || e.get(1) === RUN_ENDED) {
        const f = e.get(2) as Map<number, unknown>;
        try {
          if (e.get(1) === RUN_ENDED) runEnds.push({ body: key(f.get(2) as IdValue), at: num(e.get(4)), how: text.decode(f.get(3) as Uint8Array), ...(f.has(1) ? { run: runKey(f.get(1)) } : {}) });
          else moves.push(moveRec(f.get(3) as Map<number, unknown>, f.get(1)));
        } catch { /* a record the page cannot read is not drawn */ }
        continue;
      }
      if (e.get(1) !== SAID) continue;
      const f = e.get(2) as Map<number, unknown>, ref = refOf(f.get(1));
      if (ref) said.push({ speaker: key(e.get(3) as IdValue), at: num(e.get(4)), length: num(f.get(4)), reach: num(f.get(2)), ref, words: null });
    }
    const refs = [...said.filter(x => !x.private).map(x => x.ref), ...nodes.flatMap(r => [r.name, r.description, r.placeName, r.aliases, r.what, ...Object.values(r.texts ?? {})])].filter((r): r is string => !!r);
    // N8 (28 Nov): its words through the read ahead, as a catch-up's are: read one part at a time, they were 4.8 of the
    // 10 to 12 s a cold Verdelis Eden took to reach now (44 parts, each naming a word none had given). Not needed, the
    // read ahead's is let go.
    // #7986: while a known node lacks words, each part's are read, not waited for: a part may bring those of a node it
    // does not change (words restored after a hide).
    if (refs.some(r => !words.has(r))) addWords(await (asked ? askedWords(p, n) : partWords(p, n, WORDS_TRIES)));
    else if (lacking.size) void partWords(p, n, 1).then(addWords).catch((e) => post({ t: 'error', message: String((e as Error)?.stack ?? e) }));
    else fetching.delete(path(p, `${n}.text`));
    nodes.push(...filled(new Set([...removed, ...nodes.map(r => r.id)])));
    for (const x of said) if (!x.private) x.words = words.get(x.ref) ?? null;
    resolveWords(nodes);
    let carryChanges:PartRec['carryChanges']=[],carryError:string|undefined;
    try{carryChanges=carryChangesInPart(bytes);}catch(error){carryError=String(error);}
    observe(nodes, removed, samples, { number: played.number, from: played.from, to: played.to, hash: played.hash, said, happened, moves, runEnds, carryChanges, ...(carryError?{carryError}:{}) });
    shownTo = n;
    return true;
  };
  // #8089: the next part, asked for by its number when it is due; null with `?ask=pointer` (stream-cdn.ts), which keeps
  // the pointer-led reads alone, for comparing.
  const ask = /[#&]ask=pointer(&|$)/.test(stream.hash) ? null : new PartAsk();
  const tell = () => {
    const q = ptr.quietUntil;
    if (q !== null && (ptr.newest === null || Number(player.next()) > ptr.newest)) quiet = Math.max(quiet ?? q, q);
    // N14: a still or sleeping world writes no part, but a balloon and a ride's seats go on along their courses: their
    // places up to the time it is still to come with its pointer (the bridge's stillTo), else they stand at the last.
    const now = ptr.anchorWorld + (Date.now() - ptr.anchorWallMs) * 1000;
    const sleep = ptr as StreamPointer & { asleep?: true; stillUntil?: number | null };
    const to = sleep.asleep ? Math.max(quiet ?? -Infinity, sleep.stillUntil == null ? now : Math.min(now, sleep.stillUntil)) : quiet;
    let courses: CoursePlaces = {}, leaves: Record<string, number> = {};
    if (to !== null && to > coursedTo && Number.isFinite(coursedTo) && replica.courseAt) {
      courses = coursePlaces(replica.courseAt, onCourse(), Math.max(coursedTo, to - COURSE_KEEP_US), to);
      leaves = courseLeaves(replica.courseAt, onCourse(), to);
      coursedTo = to;
    }
    post({ t: 'pointer', p: { ...ptr, quietUntil: quiet, ...(Object.keys(courses).length ? { courses } : {}), ...(Object.keys(leaves).length ? { leaves } : {}), ...(ask?.asked ? { asks: { asked: ask.asked, early: ask.early, fallbacks: ask.fallbacks, looks: ask.looks, lateTurns: ask.lateTurns } } : {}) } });
  };
  // #6354: the first install is tried until it holds, as the first pointer is read: a refused or unanswered header or
  // baseline at page start (a 503, a dropped connection, a release swapping the stream) is said and tried again, the
  // pointer read again first (a release may have moved the stream to a new generation). A baseline this page cannot
  // read is not read again (refuseFormat: the page reloads; #8808: one whose reload brought the same page waits here for
  // the next, ever longer), nor are pointer bytes that do not parse.
  for (;;) {
    refused = false;
    try { await install(ptr); fails = 0; break; } catch (e) {
      post({ t: 'error', message: String((e as Error)?.stack ?? e) });
      fails++;
      // unref: under Node (the reader's tests) a worker still trying never holds the process open; a browser has none
      await new Promise((resolve) => (setTimeout(resolve, Math.max(POLL_MS, backoffMs(fails))) as unknown as { unref?: () => void }).unref?.());
      // a hidden page waits to be shown before it looks for a format it can read (a reload is of no use to it)
      while (hidden && unread) await new Promise((resolve) => (setTimeout(resolve, 1000) as unknown as { unref?: () => void }).unref?.());
      const b = await get(new URL('pointer', stream), READ_MS).catch(() => null);
      if (b) ptr = readPtr(b) as StreamPointer;
    }
  }
  // #5068 item 13: a poll with a refused or unanswered read is followed by a wait that grows (backoffMs), counted in
  // polls passed over; the first poll whose reads are all good goes back to the usual pace.
  let wait = 0;
  // #7644: once the page has played all the pointer names, a read is asked for when the next part is due, and again
  // while it is late (poll-due.ts); the fixed poll passes over a tick that comes within POLL_MS of such a read, so a
  // live stream is read about as often as before. With none due that the page can tell, or while reads fail, the
  // fixed poll reads alone, as before.
  const due = new PollDue();
  let dueTimer: ReturnType<typeof setTimeout> | null = null, dueRead = -Infinity;
  let askTimer: ReturnType<typeof setTimeout> | null = null, pointerRead = -Infinity;
  /** A part asked for directly that was not there (#8089). */
  let notThere: string | null = null;
  /** #8808: direct asks in a row that took so long that, one at a time, they cannot keep up, and until when
   *  (this page's clock) none is made after SLOW of them. */
  let slow = 0, spells = 0, askAfter = -Infinity;
  /** When to ask for the next part by its number (wall ms), or null. */
  const askAt = () => (!ask || hidden || fails || wait || retake || performance.now() < askAfter || Number(player.next()) !== (ptr.newest ?? -1) + 1 ? null
    // #8808: the page's own quiet time: two caches' pointers may disagree about it, and one that goes back would start the asks for an absent part again
    : ask.at({ ...ptr, quietUntil: quiet }, Date.now()));
  // #8096: the site's own origin has the stream at the same path (stream-cdn.ts), and no edge in front of it keeps its pointer
  const origin = new URL('pointer', scope.location?.origin?.startsWith('http') ? new URL(stream.pathname, scope.location.origin) : stream);
  /** The generation last left, and when (this page's clock). */
  let left: string | undefined, leftAt = -Infinity;
  /** Part `n` of `p` has come: whether it is the first after a change of generation, and late. */
  const turned = (p: StreamPointer, n: number) => {
    if (n === 0 && left !== undefined && Date.now() - PollDue.wallOf(p, p.newestTo! - p.newest! * p.period) > ask!.lagNow() + LATE_MS) ask!.lateTurns++;
  };
  const lookUp = async () => {
    if (hidden || busy || askAt() === null) return;
    const n = Number(player.next()), sent = Date.now();
    let p: StreamPointer | null = null;
    busy = true;
    ask!.looks++;
    try { const b = await get(origin, LOOK_MS); p = b && readPtr(b) as StreamPointer; } catch { /* the edge's pointer says it */ }
    busy = false;
    if (p?.generation && p.generation !== ptr.generation) return void poll(p);
    if (p) ask!.looked(n, p.newest ?? -1, sent, Date.now()); else ask!.stop();
    askDue();
  };
  /** How many parts the world's writer puts in a generation (worldd view_out GENERATION_PARTS): what this one is taken to
   *  have while the pointer gives no count of the one before, in a world's first. A wrong guess costs one read. */
  const GENERATION_PARTS = 240;
  const askDue = () => {
    if (dueTimer !== null) clearTimeout(dueTimer);
    if (askTimer !== null) clearTimeout(askTimer);
    const at = askAt();
    const look = at === null ? null : ask!.lookAt(ptr, Number(player.next()), ptr.legacyNext ?? GENERATION_PARTS, at);
    askTimer = at === null ? null : setTimeout(() => { askTimer = null; void (look === null ? askPart() : lookUp()); }, Math.max(0, Math.ceil((look ?? at) - Date.now())));
    (askTimer as unknown as { unref?: () => void } | null)?.unref?.();
    const caught = ptr.newest === null || Number(player.next()) > ptr.newest;
    // while direct asks bring the parts, they stand in for the read of the pointer at the next one's time
    const ms = fails || wait || (at !== null && ask!.going) ? null : due.dueIn(ptr, Date.now(), caught);
    // unref: under Node (the reader's tests) a pending read never holds the process open; a browser has none
    dueTimer = ms === null ? null : setTimeout(() => { dueTimer = null; dueRead = performance.now(); void poll(); }, ms);
    (dueTimer as unknown as { unref?: () => void } | null)?.unref?.();
  };
  // #8808: by a clock that is never put back
  const tick = () => (performance.now() - dueRead < POLL_MS || (ask?.going && askAt() !== null && performance.now() - pointerRead < POINTER_MS + 2 * POLL_MS) ? undefined : poll());
  // #8089: one ask for the next part by its number, under the pointer reads' lock (the player plays one part at a time).
  // What holds the lock plans the next ask as it lets go. A part that comes is played as any other, and what the page
  // knows as the newest moves on with it.
  const askPart = async () => {
    if (hidden || busy || askAt() === null) return;
    const n = Number(player.next()), file = path(ptr, String(n));
    busy = true;
    refused = false;
    partRead = false;
    let done = false, anew = false;
    const began = performance.now();
    try {
      ask!.asked++;
      const bytes = await get(new URL(file, stream), READ_MS);
      if (performance.now() - began > SLOW_PARTS * ptr.period / 1000) slow++; else slow = spells = 0;
      if (bytes) {
        ask!.got();
        notThere = null;
        partRead = true;
        const p = { ...ptr, newest: n, newestTo: ptr.newestTo! + ptr.period };
        turned(p, n);
        done = await playOne(p, bytes);
        ptr = { ...p, newestTo: playedTo };
      } else if (refused) ask!.stop();
      else { ask!.missed(Date.now()); notThere = file; }
    } catch (e) {
      ask!.stop();   // the pointer's reads go on from here, and say what is wrong as they do
      if (String((e as Error)?.message).startsWith('stream-format')) refused = retake = true;
      if (refusedPart !== null) anew = putAside(refusedPart);
      refusedPart = null;
      post({ t: 'error', message: String((e as Error)?.stack ?? e) });
    } finally {
      busy = false;
      fails = refused ? fails + 1 : 0;
      wait = Math.floor((anew ? Math.random() * RETAKE_MS : backoffMs(fails)) / POLL_MS);
      if (slow >= SLOW) { slow = 0; askAfter = performance.now() + SLOW_MS[Math.min(spells++, SLOW_MS.length - 1)]!; ask!.stop(); }
      askDue();
    }
    if (done && performance.now() - pointerRead >= POINTER_MS) void poll();
  };
  /** `given` (#8096): a pointer the origin has just given, in place of a read of the edge's. */
  const poll = async (given?: StreamPointer) => {
    if (hidden || busy) return;
    if (wait > 0 && !given) return void wait--;
    busy = true;
    refused = false;
    partRead = false;
    // #8808: `anew`: a new copy is to be taken; `starting`: a baseline is being read, or its format
    let anew = false, starting = false;
    try {
      pointerRead = performance.now();
      const b = given ? null : await get(new URL('pointer', stream), READ_MS);
      let latest = given ?? (b ? readPtr(b) as StreamPointer : ptr);
      if (!given && left !== undefined && latest.generation === left && performance.now() - leftAt < LEFT_MS) latest = ptr;
      // #7644: a newer part than the last read named, for when the next is due
      if (b && latest.generation === ptr.generation && latest.newest !== null && (ptr.newest === null || latest.newest > ptr.newest)) { due.arrived(latest, Date.now()); ask?.named(latest, Date.now()); }
      // #8089: an edge's pointer can be older than the parts this page has asked for: what it knows as the newest stays
      else if (latest.generation === ptr.generation && ptr.newest !== null && (latest.newest ?? -1) < ptr.newest) latest = { ...latest, newest: ptr.newest, newestTo: ptr.newestTo };
      // #8808: out of step, and the world is in the same generation still: what this page cannot play is not asked for again
      if (stuck && latest.generation === active) { refused = true; return; }
      if (retake || latest.generation !== active) {
        // #3825: the handoff names the generation it closes (none for the legacy stream). A viewer on it drains it and
        // crosses over; one further behind starts again from the newest baseline, as a new viewer does.
        const handoff = !retake && Number(player.next()) > shownTo && latest.legacyNext !== undefined && latest.legacyVersion !== undefined && !!latest.legacyHash && latest.handoffFrom === active;
        if (handoff) {
          // Drain exactly the old published bytes, even when its public terminal lies within a source Part. All of
          // them were written before the pointer named the next generation, so a missing one has been pruned.
          // A page that has just put its baseline in place has all its parts still to play, so they are joined (#5239).
          join({ ...ptr, newest: latest.legacyNext! - 1 });
          let drained = true;
          while (drained && Number(player.next()) < latest.legacyNext!) drained = await playOne(ptr);
          if (drained && (version !== latest.legacyVersion || player.publicHash() !== latest.legacyHash)) { retake = anew = true; post({ t: 'out-of-step', waits: false }); throw new Error('stream-handoff-state'); }
          if (!drained && active === undefined) return;
          // A live viewer on a generation holds the state the new baseline holds (the digest just checked): it goes on
          // in the new generation without fetching that baseline, and nothing on the page moves. #4535: but its format
          // first, from the baseline's first bytes only (a release may raise it at a rollover); a head that cannot be
          // had says nothing, and the crossing goes on.
          starting = true;
          if (drained && active !== undefined) {
            refuseFormat(latest);
            newHead = fetch(new URL(path(latest, 'baseline'), stream), { headers: { Range: `bytes=0-${HEAD - 1}` }, cache: 'no-store', signal: AbortSignal.timeout(READ_MS) }).then((r) => (r.ok ? r.arrayBuffer() : null)).catch(() => null).then((head) => {
              // a format it cannot read is kept in mind, and refused before its first part is played
              const format = head ? unreadFormat(new Uint8Array(head)) : null;
              if (format !== null) { unread = { generation: latest.generation!, format }; return; }
              // #7986: words still missing are in the new baseline's, which holds all its state names
              if (late.size) { late.clear(); late.add(new URL(path(latest, 'baseline.text'), stream)); }
            });
            try { player.cross(latest.generation!, latest.legacyHash!); } catch (e) { retake = anew = true; post({ t: 'out-of-step', waits: false }); throw e; }
            left = active; leftAt = performance.now();
            active = latest.generation; shownTo = joinedTo = -1;
          } else await install(latest);
        } else if (!latest.generation && active !== undefined) throw new Error('stream-generation-gap');
        else { starting = true; await install(latest); }
        starting = false;
        ask?.crossed();
      }
      ptr = latest;
      tell();
      join(ptr);
      const far = Math.ceil((BEHIND_US + CUT_US) / ptr.period);
      while (ptr.newest !== null && Number(player.next()) <= ptr.newest) {
        // #8808: and what a copy taken again has to play before it is as far as what is drawn
        if (Number(player.next()) <= shownTo || ptr.newest - Number(player.next()) > far) {
          if (!(await catchUp(ptr, Math.max(shownTo, ptr.newest - far)))) break;
          continue;
        }
        const n = Number(player.next());
        if (await playOne(ptr)) { if (ask) turned(ptr, n); }
        else {
          // #8089, a safety net: the pointer names it, yet it is still not there: a cache keeps the answer of an early ask
          if (!refused && notThere === path(ptr, String(Number(player.next())))) ask?.fallback();
          break;
        }
        if (Number(player.next()) > (ptr.newest ?? -1)) tell();
      }
      // #7986: a world that writes no part (none for STILL_MS) has none to say late words with: the page shows the whole
      // picture again with them, as a baseline does. While parts come a part says them, so nothing in motion is cut.
      if (came && performance.now() - playedAt >= STILL_MS && Number(player.next()) > (ptr.newest ?? -1)) {
        const nodes = filled(new Set()).length ? (decode(player.snapshot(), { useMaps: true }) as Map<number, unknown>[]).map(nodeRec) : [];
        if (nodes.length) { resolveWords(nodes); showAll(nodes); }
      }
    } catch (e) {
      const n = refusedPart;
      refusedPart = null;
      // a part that came in a joined object is read on its own before the page's copy is put aside for it
      if (joined && (n === null || n <= joinedTo)) { joined = joins = false; joinedBad = n ?? -1; fetching.clear(); }
      else if (n !== null) { if (n === joinedBad) joins = true; anew = putAside(n); }
      if (starting) refused = true;
      // known only after the crossing: the next generation's baseline is taken, as this one's parts are not played
      if (String((e as Error)?.message).startsWith('stream-format')) refused = retake = true;
      post({ t: 'error', message: String((e as Error)?.stack ?? e) });
    } finally {
      busy = false;
      fails = refused ? fails + 1 : 0;
      wait = Math.floor((anew ? Math.random() * RETAKE_MS : backoffMs(fails)) / POLL_MS);
      askDue();
    }
  };
  // a back-off left from before a pause does not hold the read on return: the pointer is read at once
  wake = () => { wait = 0; dueRead = -Infinity; pointerRead = -Infinity; void poll(); };
  await poll();
  setInterval(tick, POLL_MS);
}

scope.onmessage = (e: MessageEvent<{ stream: string } | { hidden: boolean }>) => {
  if ('hidden' in e.data) { hidden = e.data.hidden; if (!hidden) wake?.(); return; }
  run(new URL(e.data.stream)).catch((err) => post({ t: 'error', message: String(err?.stack ?? err) }));
};
