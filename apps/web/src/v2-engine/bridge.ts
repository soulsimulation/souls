// Stage 3 (#4153): the old page's data source for a world the new engine runs. It starts the v2 page's own stream reader
// (v2/web/src/source/worker.ts: the stream's pointer and parts, played on the replica's WASM in a worker), keeps the
// public nodes and body samples it hands on, and keeps the page's `takes` and Souls list as the old socket would: the
// last chunks of every Soul's body (takes.ts) and one PublicSoul a body. Nothing here draws or decides; LiveWorld does.
import type { PlayDelay } from '../play-delay.ts';
import { quickTransfers } from './hand-line.ts';
import { activityAt, chunkEnd, chunkOf, laddersOf, motionAt, positionAt, standingFacingAt, facingHandoffs, TICK_US, type BeatGesture, heldToBeat, type Body, type Frame, type RecordedChunk, type StandingFacing, type Thing, type Turn, type WorldSample } from './takes.ts';
import { bodySlotsOf, defaultHandsOf, defaultLookOf, entityWithLook, legacyBodyOf, lookBodyOf, propOf, seatOf, seededLookOf, seededLooksReady, SEAT_REACH, type CatalogueBody, type Held, type Seat } from './take-bodies.ts';
import type { DefaultFamily } from './source/family-record.ts';
import { earshotOf, hearersOf, isPublic, saidKey, speechOf, talkOf, type Said, type Talk } from './take-speech.ts';
import { addGesture, REACH, reachAt, cut as cutGestures, endGesture, endReading, gestureFrom, readingFrom, isConsume, recordConsume, endConsumes, seatMoveFrom, recordSeatMove, cutSeatMoves, glideOf, riseLand, type Gesture, type SeatMove } from './take-gestures.ts';
import { keepPlaces, placeAt, seatKey, type CourseAt, type CoursePlaces } from './course-samples.ts';
import { ringTurn, setSeatTurns, type SeatTurn } from './seat-turns.ts';
import { privateTurnOf, tickerOf, turnKey } from './take-talk.ts';
import type { Heard } from './member-turns.ts';
import type { MoveRec } from './source/source.ts';
import type { CarryChange } from './source/carry-fields.ts';
import { reloadForFormat } from './stream-format.ts';
import { holdClimbFrom, recordHoldClimb, type HoldClimb } from './take-holds.ts';
import { kindEntry } from './kind-entries.ts';
import { KIND_SLOTS, type BodySlot } from './source/kind-bounds.ts';
import { localIsoAt } from './source/sky-record.ts';
import type { Fields } from './source/kinds-state.ts';
import { thingState } from './world-state.ts';
import { heldValue, type HeldEntry, type HeldSet, type ConsumeMove } from '../../../../mars/viewer/app/engine-view/held-entry.ts';

/** What the reader's worker posts (v2/web/src/source/source.ts: NodeRec, PartRec, Pointer; only the fields read here). */
type NodeRec = { id: string; kind: string; parent: string | null; slot: number | null; pos: [number, number, number]; rot: [number, number, number, number];
  at: number | null; origin?: string; soul?: string | null; name?: string | null; description?: string | null; sky?: Record<number, unknown>;
  /** Slots `[n, x, y, z, yaw mdeg, capacity]`, mm in its own frame. */
  slots?: number[][];
  /** Creator-defined canonical entry, already supplied by the stream reader. */
  defines?: string; entry?: Uint8Array;
  fields?: Fields; tint?: [string, number][]; def?: string; params?: Record<string, unknown>;
  /** Exact recorded body-kind hash (field 32); absent is the stated default. */
  body?: string;
  /** V3: the Soul's own look's params (field 33, G2's `life:look`), JSON. */
  look?: string;
  /** The world node's default body family (#5068, field 146): which slot of a default body is which hand. */
  family?: DefaultFamily;
  /** #8127: its public links, `[type, other end]` (source.ts): an activity's member, a role on a thing. */
  links?: [string, string][];
  /** A moving node's course (field 80, #3603), its canonical bytes, for the replica's `courseAt`. */
  course?: Uint8Array;
  /** N14: the courses of a ride's seats that move with their cabins (field 88), by slot, for `courseAt`. */
  seats?: Record<number, Uint8Array> };
export type { CourseAt };
type SampleRec = [string, string, number | null, number, number, number, number, [number,number,number,number]?];
/** A world record (sound/record.ts Happened); only the fields read here (B3-3). */
type Happened = { at: number; node: string; name?: string };
type PartRec = { number: number; from: number; to: number; nodes: NodeRec[]; removed: string[]; samples: SampleRec[]; said?: Said[]; happened?: Happened[];
  moves?: MoveRec[]; runEnds?: { body: string; at: number; run?: string; how?: string }[];
  /** K4 (0.135): where each node on a course is over the part, as the reader's worker worked it out (course-samples.ts). */
  courses?: CoursePlaces;
  /** First-day round 4: when each still node on a course moves on, world µs (course-samples.ts `courseLeaves`). */
  leaves?: Record<string, number>;
  /** The world's dated changes of frame (its transfer records), with carry's: #8364 dates a take and a put by them. */
  carryChanges?: CarryChange[] };
/** #8364: a thing into (`take`) or out of a body's hand at the world's time `at`, on hand slot `slot`: where the hand meets
 *  it (a take's, read before the part's records are in), or its pose in the hand (a put's, met where it then rests). */
type HandChange = { node: string; at: number; body: string; slot: number | null; take: boolean; touch: [number, number, number] | null; inHand?: [number, number, number] };
type Pointer = { newest: number | null; newestTo: number | null; period: number; anchorWorld: number; anchorWallMs: number; quietUntil: number | null; asleep?: true; stillUntil?: number | null;
  /** N14: the courses' places up to the time a still world is still to (the worker's), since it writes no part. */
  courses?: CoursePlaces; leaves?: Record<string, number>;
  /** #8089: the reader's direct asks so far (part-ask.ts). */
  asks?: { asked: number; early: number; fallbacks: number; looks: number; lateTurns: number } };
type Msg = { t: 'pointer'; p: Pointer } | { t: 'part'; p: PartRec } | { t: 'snapshot'; s: { nodes: NodeRec[]; removed: string[] } } | { t: 'error'; message: string } | { t: 'format'; format: number }
  | { t: 'catching'; behind: number } | { t: 'out-of-step'; waits: boolean };

/** N14: the def of a cabin a seat that moves with its cabin is drawn in (WorldRideCars, by LiveWorld). */
export const CABIN = 'ride-cabin';

/** The page's view of the world, updated as parts arrive (read by the hook's 200 ms re-render). */
export type V2View = {
  /** Samples not drawn: in a frame the public copy cannot place. */
  unplaced: number;
  /** The last frames (node ids) a sample could not be placed in, and the slot it named, newest last: for checks. */
  unplacedFrames: string[];
  /** `playDelay`: the ticks the page plays behind serverTick (LiveWorld's live delay for this source, B3-4). */
  takes: { serverTick: number; chunks: RecordedChunk[]; receivedAt: number; playDelay: number; follow?: PlayDelay; quiet?: boolean };
  /** #8093, counted, never sent: the delay this viewer's page plays at now, and how often it has changed. */
  follow?: PlayDelay;
  souls: Map<string, V2Soul>;
  /** World time (µs) the parts reach. */
  newestTo: number | null;
  error: string | null;
  /** #4535: the stream's format this bundle cannot read, while the page shows its notice and reloads (stream-format.ts). */
  reloading?: number;
  parts: number;
  /** #5566, counted, never sent: parts that came more than LATE_PART_MS after the one before them (the page's clock),
   *  and samples whose time is inside a chunk already made (drawn in the next one instead). */
  lateParts: number;
  lateSamples: number;
  /** #8089, counted, never sent: parts asked for by number before the pointer named them, the asks answered "not there",
   *  and whether a cache that keeps such an answer has switched them off. */
  directAsks: number;
  earlyAsks: number;
  askFallbacks: number;
  /** #8096, counted, never sent: reads of the origin's own pointer where a generation may end, and generations whose first part came late. */
  originLooks: number;
  lateTurns: number;
  /** #4684: the reader is catching up: how many parts it was behind at its latest word, and how many words it has said
   *  (each one the stream alive); absent once a part or a snapshot has come since. */
  catching?: { behind: number; said: number };
  /** #8808: the reader met a part it cannot play: it is to take a fresh copy ('anew'), or could not play it from that either
   *  and waits for the stream's next start ('waits'); absent once a part or a snapshot has come since. */
  outOfStep?: 'anew' | 'waits';
  /** What the Souls said aloud, as the old socket's edge `speech` messages (the dock and the speech layer read them as
   *  public, with the speaker's name), once each, in order, as their chunks come in (take-speech.ts). */
  speech: ReturnType<typeof speechOf>[];
  /** R3 (take-talk.ts): private turns as the dock shows them to anyone (members, a `…` line a turn), and the ticker. */
  conversations: (NonNullable<ReturnType<typeof privateTurnOf>>[number] | TurnLine)[];
  ticker: { tick: number; text: string }[];
  /** G1 (0.133): the world's own node (the one with no parent), for the creator panel's weather. */
  world: string | null;
};

/** R3b: a private turn with its words, for a member's page (an edge `conversation.turn`, dialogue-threads.ts). */
type Who = { soulId: string; name: string };
type TurnLine = { type: 'edge'; conversation: string; tick: number; at: number }
  & ({ kind: 'conversation.start'; private: true; from: Who } | { kind: 'conversation.turn'; turn: { seq: string; from: Who; text: string; at: number; tick: number } });

/** One Soul as the old page's card shows it (B3-3): its public name and description, and what it is doing now. */
export type V2Soul = { id: string; entityId: string; name: string; description: string; doing: Doing; state: 'awake' | Wound };
/** What a Soul is doing, derived from the copy as the v2 page derives its status (v2/web/src/souls/souls.ts), never sent. */
export type Doing = 'speaking' | 'walking' | 'standing' | Wound | (typeof DOING)[keyof typeof DOING] | `aboard — takes off in\u00a0${number}\u00a0s`;
/** First-day round 4: how near the place it was put a thing on a course stands to be at its stop, µm. */
const AT_STOP_UM = 500_000;
/** How long the public lines (and the keys that say each line once) are kept, in world time. */
const SAID_KEEP_US = 60_000_000;
type Wound = 'idle' | 'zombie' | 'asleep';
const WOUND = new Map<string, Wound | 'awake'>([['souls:awake', 'awake'], ['souls:idle', 'idle'], ['souls:zombie', 'zombie'], ['souls:asleep', 'asleep']]);
/** Walking while its track has a sample within this long of the time shown (souls.ts WALKING_US). */
const WALKING_US = 1_000_000;
/** What the card and label say for the activity the body is drawn with (takes.ts `activityAt`): first day, 25 Nov, they
 *  said "Seated" for a rider standing in a balloon's basket and "Standing" for a dancer. */
const DOING = {
  sit: 'sitting', lie: 'lying down', ride: 'riding', 'climb-up': 'climbing', 'climb-down': 'climbing down', dance: 'dancing', read: 'reading', 'jumping-jacks': 'exercising',
  pushups: 'exercising', situps: 'exercising', yoga: 'doing yoga', stretch: 'stretching',
} as const;

/** Speaking while a sentence of its own is on at `t`; then the world's wind-down word (B16); then what its drawn
 *  `activity` at `t` is (riding, sitting, lying down, dancing, exercising, reading…; sitting while in a slot when no
 *  activity is given); walking while it has a sample ahead of `t` or within the last second; else standing. */
export function doingOf(n: NodeRec | null, samples: readonly { at: number }[], t: number, speaking: boolean, wound: { at: number; word: Wound | 'awake' } | undefined, activity?: string, takesOffIn?: number): Doing {
  if (speaking) return 'speaking';
  if (wound && wound.at <= t && wound.word !== 'awake') return wound.word;
  // First-day round 4: aboard a balloon still at its stop, it says so and when it takes off; "riding" once under way
  if (activity === 'ride' && takesOffIn !== undefined) return `aboard — takes off in\u00a0${takesOffIn}\u00a0s`; // "in N s" stays on one line
  const shown = activity !== undefined ? DOING[activity as keyof typeof DOING] : n && n.slot !== null ? DOING.sit : undefined;
  if (shown) return shown;
  if (activity === 'walk') return 'walking';
  const last = samples[samples.length - 1];
  return samples.length > 1 && last && last.at > t - WALKING_US ? 'walking' : 'standing';
}

const Q = 2 ** 30;
/** How far behind the newest part a chunk is made (B3-4): past a walker's next sample, which comes every 0.2 s (p99
 *  0.25 s at 100 Souls), so a walking body is never held at its last one; was the v2 page's 2 s, which with LiveWorld's
 *  1.5 s and one-second chunks showed an act about 3.5 s after the world's answer. A part ends on the half-second grid
 *  the chunks are on, so from 0.25 s to one chunk it makes the same chunk (PL, measured with 16 and 20 Souls walking);
 *  0.1 s adds holds (a pointer's quiet time is not on the grid), and none at all draws a walker held short of where it
 *  is in 10 % of its frames. */
export const BEHIND_US = 300_000;
/** Ticks a chunk (B3-4): half a second, one stream part, so a new chunk is in as often as a part comes. */
export const CHUNK = 10;
/** Ticks the page plays behind the newest chunk's end (LiveWorld's live delay for this source, B3-4): one chunk and 0.1 s
 *  for a part that comes late, where the old socket's one-second chunks need 30. The least that holds no more frames
 *  (PL, measured: parts come 0.49 to 0.51 s apart nine times in ten; 11 ticks doubles the 0.1 s and longer holds). */
export const PLAY_DELAY = 12;
/** #5566: a part later than this after the one before it is counted late (`lateParts`): the play delay's 0.6 s. */
export const LATE_PART_MS = 600;
type Mat = { p: [number, number, number]; q: [number, number, number, number] };
const rotate = (q: Mat['q'], v: [number, number, number]): [number, number, number] => {
  const [w, x, y, z] = q, [vx, vy, vz] = v;
  const tx = 2 * (y * vz - z * vy), ty = 2 * (z * vx - x * vz), tz = 2 * (x * vy - y * vx);
  return [vx + w * tx + (y * tz - z * ty), vy + w * ty + (z * tx - x * tz), vz + w * tz + (x * ty - y * tx)];
};
const mul = (a: Mat['q'], b: Mat['q']): Mat['q'] => [a[0] * b[0] - a[1] * b[1] - a[2] * b[2] - a[3] * b[3], a[0] * b[1] + a[1] * b[0] + a[2] * b[3] - a[3] * b[2],
  a[0] * b[2] - a[1] * b[3] + a[2] * b[0] + a[3] * b[1], a[0] * b[3] + a[1] * b[2] - a[2] * b[1] + a[3] * b[0]];

/** A body: a node with a public Soul (its body-of link), or one of a body kind. */
const isBody = (n: NodeRec) => !!n.soul || /:(humanoid|body)$/.test(n.kind.split('@')[0]);
/** Adds what a hand holds from `h.at` in time order (heldAt reads it so): #8364 dates a take or a put inside its part. */
const inTime = (held: Held[], h: Held) => { let i = held.length; while (i > 0 && held[i - 1].at > h.at) i--; held.splice(i, 0, h); };
const samePlace = (a: NodeRec, b: NodeRec) => a.parent === b.parent && a.slot === b.slot && a.pos.every((v, i) => v === b.pos[i]);
/** World time the page keeps in chunks: 12 s, as useSouls keeps the socket's twelve one-second ones. */
const KEEP_CHUNKS_US = 12_000_000;

export class V2Bridge {
  readonly view: V2View = { unplaced: 0, unplacedFrames: [], takes: { serverTick: 0, chunks: [], receivedAt: 0, playDelay: PLAY_DELAY }, souls: new Map(), newestTo: null, error: null, parts: 0, lateParts: 0, lateSamples: 0, directAsks: 0, earlyAsks: 0, askFallbacks: 0, originLooks: 0, lateTurns: 0, speech: [], conversations: [], ticker: [], world: null };
  private readonly nodes = new Map<string, NodeRec>();
  private readonly kindSlots = new Map<string, BodySlot[]>(Object.entries(KIND_SLOTS));
  /** #8301: a creator's kind definitions in the stream, by kind, and each kind's contact points, mm in its frame, once read. */
  private readonly kindEntryBytes = new Map<string, Uint8Array>();
  private readonly kindContacts = new Map<string, Map<string, { role: string; at: [number, number, number] }>>();
  /** Each body's samples, its last record and, while the public copy cannot draw it (a frame that is not public, or it
   *  left), since when: it is not drawn from then until it is back. */
  private readonly tracks = new Map<string, { samples: WorldSample[]; node: NodeRec | null; gone: number | null; held: Held[]; heldEntries?: HeldSet[]; consumes?: ConsumeMove[]; said: Talk[]; gestures: BeatGesture[]; seatMoves?: SeatMove[]; holdClimbs?: HoldClimb[]; turns?: Turn[]; standing?: StandingFacing[] }>();
  /** Each held thing's holder (a body node id). */
  private readonly heldBy = new Map<string, string>();
  /** Saids kept (saidKey, with when each was said: the last SAID_KEEP_US only, so a part played again is said once), and
   *  those not yet in a chunk; the talk lines' next id. */
  private readonly saidSeen = new Map<string, number>();
  private pendingSaid: Said[] = [];
  private talkId = 1;
  /** The v2 body catalogue by hash (`souls/bodies/1`), once given (`looks`): a body-kind hash's old-page look. */
  private catalogue: Map<string, CatalogueBody> | null = null;
  private readonly built = new Map<number, RecordedChunk>();
  /** When the last part came (performance.now), for `lateParts`. */
  private lastPartAt: number | null = null;
  /** #5566: chunks made before a sample inside them came: made again at the next publish if the page has not begun
   *  playing them, so the body is not held through one and jumped at the next. */
  private readonly stale = new Set<number>();
  /** Public sentences still on (the last minute), and each body's newest wind-down record (B3-3). */
  private said: Said[] = [];
  private readonly wound = new Map<string, { at: number; word: Wound | 'awake' }>();
  private worker: Worker | null = null;
  /** World time of the first part played live: before it the reader caught up without samples, so no chunk is made. */
  private liveFrom: number | null = null;
  /** Wall time, ms (tests set it). */
  wallNow: () => number = () => Date.now();
  /** K4 (0.135): where each node on a course is, as the reader's worker posts it with the parts (course-samples.ts); the
   *  page never loads the replica itself. A thing on a course stands where it was placed until its places come. */
  private readonly places = new Map<string, number[]>();
  /** First-day round 4: when each thing on a course that stood still as the worker last read it moves on, world µs. */
  private readonly leaves = new Map<string, number>();
  /** K4: a `courseAt` to read a course with directly where no places were posted (a test's stand-in); `onCourse` is
   *  called once, when the first node with a course arrives. */
  courseAt: CourseAt | null = null;
  onCourse: (() => void) | null = null;
  /** #8088: called with `view.takes` each time it is replaced, inside the `receive` that did it, so the page's frame loop
   *  has a chunk when it is made, not at its next 200 ms look. Set before `start`; cleared by `stop`. */
  onTakes: ((takes: V2View['takes']) => void) | null = null;
  /** K4: the page's entity id for a thing, given its `origin` and where it was placed (world metres): the layer's thing
   *  of that id, else the one standing there (a world whose page scenery was made apart from its engine world has its
   *  own ids); undefined while the page cannot say. Unset: the origin. */
  thingKey: ((origin: string | undefined, at: [number, number, number]) => string | undefined) | null = null;
  private readonly thingKeys = new Map<string, string>();

  /** The world time a pointer says the world is still up to: its quiet time, or, while it sleeps (S4p, #4264), the
   *  world's time now (one second a second from the pointer's anchors, as the v2 page's main.ts) up to its next due
   *  change, `stillUntil` (none: no end). Nothing in a sleeping world changes before then, so it plays as still. */
  private stillTo(p: Pointer): number | null {
    if (!p.asleep) return p.quietUntil;
    const now = p.anchorWorld + (this.wallNow() - p.anchorWallMs) * 1000;
    const t = p.stillUntil == null ? now : Math.min(now, p.stillUntil);
    return p.quietUntil === null ? t : Math.max(p.quietUntil, t);
  }
  private readonly frame: Omit<Frame, 'datetime'>;
  private readonly hour: string | undefined;

  /** `hour` (HH:MM) shows the picture at that hour of the world's day; the world's clock is not changed. */
  /** Ticks a chunk: the live page's half second (CHUNK); a past window's one second, as the old `/v1/takes` (history.ts). */
  private readonly chunk: number;
  private readonly keep: number;
  constructor(frame: Omit<Frame, 'datetime'>, hour?: string, chunk = CHUNK) {
    this.frame = frame; this.hour = hour; this.chunk = chunk; this.keep = Math.round(KEEP_CHUNKS_US / (chunk * TICK_US));
  }

  start(stream: string, make: () => Worker): void {
    void seededLooksReady(); // #7620: loaded while the stream starts, for the Souls with no look of their own
    this.worker = make();
    this.worker.onmessage = (e: MessageEvent<Msg>) => this.receive(e.data);
    this.worker.onerror = (e) => { this.view.error = e.message || 'the v2 reader stopped'; };
    this.worker.postMessage({ stream: new URL(stream, location.href).href });
    // #6812: the live copy answers the page where its rides' seats have turned (seat-turns.ts)
    setSeatTurns({ at: (entity, t) => this.seatTurn(entity, t), entities: () => [...this.seatRings().keys()] });
  }

  /** The world's body catalogue (its `bodies` rows), so each body is drawn in the look the v2 world gives it. */
  looks(bodies: readonly CatalogueBody[]): void { this.catalogue = new Map(bodies.map((b) => [b.hash, b])); }

  stop(): void { this.onTakes = null; this.worker?.terminate(); this.worker = null; setSeatTurns(null); }

  /** #6359: tells the reader the page has been hidden a while (it reads nothing), or is shown again (it reads at once). */
  hidden(flag: boolean): void { this.worker?.postMessage({ hidden: flag }); }

  /** #4535: reload the page for a stream format its bundle cannot read (stream-format.ts); a test replaces it. */
  reloadFor: (format: number) => boolean = (format) => reloadForFormat(format);

  receive(m: Msg): void {
    if (m.t === 'error') { this.view.error = m.message; return; }
    if (m.t === 'out-of-step') { this.view.outOfStep = m.waits ? 'waits' : 'anew'; return; }
    if (m.t === 'catching') { this.view.catching = { behind: m.behind, said: (this.view.catching?.said ?? 0) + 1 }; return; }
    // #4535: the worker posts this at each try at a baseline it cannot read; a reload refused (one a minute ago for the
    // same format) is tried again at a later one
    if (m.t === 'format') { if (this.view.reloading === undefined && this.reloadFor(m.format)) this.view.reloading = m.format; return; }
    // B2-3: a still world writes no part; its pointer says it is quiet up to a time (worldd view_out `idle`, every half
    // second). That is the world's time as surely as a part's end (the v2 page's clock.ts caughtUp), so the chunks it
    // completes are made, and a line said just before the world went still is shown, not held until something moves.
    if (m.t === 'pointer') {
      if (m.p.asks) { this.view.directAsks = m.p.asks.asked; this.view.earlyAsks = m.p.asks.early; this.view.askFallbacks = m.p.asks.fallbacks; this.view.originLooks = m.p.asks.looks; this.view.lateTurns = m.p.asks.lateTurns; }
      keepPlaces(this.places, m.p.courses);
      this.keepLeaves(m.p.leaves);
      const q = this.stillTo(m.p);
      if (typeof q !== 'number' || q <= (this.view.newestTo ?? -Infinity)) return;
      // B2-4: a world already still when the page opens plays no part (the reader posts a quiet time only once it has
      // played every part there is): its first quiet time makes the current chunk from the snapshot, once, so its Souls
      // and things are drawn where they are, not when something next moves
      if (this.liveFrom === null) { if (!this.nodes.size) return; this.liveFrom = (chunkEnd(q - BEHIND_US, this.chunk) - this.chunk) * TICK_US; }
      this.view.newestTo = q;
      this.publish(true);
      return;
    }
    if (m.t === 'snapshot') { delete this.view.catching; delete this.view.outOfStep; this.nodesChanged(m.s.nodes, m.s.removed, this.view.newestTo ?? 0); this.standingChanged(m.s.nodes, this.view.newestTo ?? 0); this.publish(); return; }
    const p = m.p;
    this.liveFrom ??= p.from;
    for (const id of p.removed) for (const k of [...this.places.keys()]) if (k === id || k.startsWith(`${id}#`)) this.places.delete(k);
    keepPlaces(this.places, p.courses);
    this.keepLeaves(p.leaves);
    // K2: a record that changes a body's frame or slot (a sit, a stand, a step inside) lands after the part's own motion
    // samples of that body (its walk there), so the walk's last sample never draws a seated body standing again
    // A live part spans its time and its records are as at its end; a history bundle's state (history.ts) spans none:
    // its records are as at the moment it was read from, so a walker's is drawn there, before the bundle's motion.
    // Only a live part's nodes describe its end; a history bundle's nodes precede its motion.
    const sampleTimes = p.to > p.from ? new Map<string, number>() : undefined;
    if (sampleTimes) for (const [id, , , at] of p.samples) sampleTimes.set(id, Math.max(at, sampleTimes.get(id) ?? -Infinity));
    const quick = quickTransfers(p.carryChanges), hands = quick ? this.handSteps(quick) : this.handChanges(p.carryChanges ?? []);
    const moved = this.nodesChanged(p.nodes, p.removed, p.from, p.to > p.from ? 'walk' : 'frame', sampleTimes, p.to, hands);
    this.reach(hands);
    for (const [id, frame, slot, at, x, y, z] of p.samples) this.sample(id, frame, slot, at, [x, y, z]);
    for (const n of moved) this.sample(n.id, n.parent!, n.slot, Math.max(n.at ?? p.from, p.from, this.tracks.get(n.id)?.samples.at(-1)?.at ?? -Infinity), n.pos);
    this.standingChanged(p.nodes, p.from);
    // A gesture move plays on its body (take-gestures.ts); a run that ends early ends its gesture then, and a held move
    // let go (its record again, ended: 0.134 T2) ends that move's gesture when it was let go.
    for (const m of p.moves ?? []) {
      const t = this.tracks.get(m.body);
      if (!t) continue;
      if (isConsume(m.name)) { t.consumes = recordConsume(t.consumes, m); continue; }
      // #7453: a climb along a line of holds draws each hand and foot on the hold the world names (take-holds.ts)
      if (m.holds) { const c = holdClimbFrom(m.start, m.holds, (id) => this.world(id, 0, m.start)); if (c) recordHoldClimb(t.holdClimbs ??= [], c); }
      // P5d: a sit, lie or rise is drawn on the world's glide (takes.ts), not as a gesture; its record again, ended, cuts it
      const seat = seatMoveFrom(m);
      if (seat) { recordSeatMove(t.seatMoves ??= [], seat); continue; }
      if (m.ended) { endGesture(t.gestures, m.start, m.ended.at, m.run); continue; }
      // a move at a book in its own hand is reading it (the book's read form), drawn as the old read pose to the run's end
      const heldProp = m.target && this.heldBy.get(m.target) === m.body ? propOf(this.nodes.get(m.target)?.kind ?? '') : null;
      const g = readingFrom(m, heldProp) ?? gestureFrom(m, m.target === m.body ? null : this.toward(m.target));
      // #8301: a move whose record names a contact is drawn with its hand on that point: where its touch (#8300) says, or
      // else where its target's kind declares the contact (a point that no part carries is where its kind puts it)
      const touch = !g || !m.target || m.target === m.body || !m.contact ? null
        : m.touch ? this.worldMm(m.touch.on, m.touch.at, m.start) : this.touchOf(m.target, m.contact);
      if (g && touch) g.touch = touch;
      // A later target/ancestor pose in this part cannot supply a point's earlier arm bearing.
      if (g?.point) for (let n = this.nodes.get(m.target!), depth = 0; n && depth <= 32; n = this.nodes.get(n.parent ?? ''), depth++) {
        if (n.at !== null && n.at > m.start) { delete g.point; break; }
      }
      // #8300: a press whose record says where on its thing it touches puts the hand there (take-gestures.ts `FormPress.at`)
      if (g?.press && m.touch) { const w = this.world(m.touch.on, 0, m.start); if (w) { const v = rotate(w.q, m.touch.at); g.press.at = [(w.p[0] + v[0]) / 1e6, (w.p[1] + v[1]) / 1e6, (w.p[2] + v[2]) / 1e6]; } }
      if (g) t.gestures.push(this.memberMove(m, t.gestures) ? heldToBeat(g) : g);
    }
    // #8127: a member's move held to the beat (takes.ts `heldToBeat`) is cut only by a run that ends before its record does
    // #8364: a reach is dated by the world's moment of its take or put, which a run's end (often on that tick) never moves
    for (const e of p.runEnds ?? []) { const t = this.tracks.get(e.body); if (t) { cutGestures(t.gestures.filter((g) => g.activity !== REACH && !(g.recorded !== undefined && e.at >= g.recorded)), e.at, e.run); if (t.seatMoves) cutSeatMoves(t.seatMoves, e.at, e.run); t.consumes = endConsumes(t.consumes, e); } }
    for (const h of p.happened ?? []) {
      const word = h.name === undefined ? undefined : WOUND.get(h.name);
      if (word && (this.wound.get(h.node)?.at ?? -Infinity) <= h.at) this.wound.set(h.node, { at: h.at, word });
    }
    this.said = [...this.said, ...(p.said ?? []).filter((x) => x.words !== null)].filter((x) => x.at + x.length > p.to - SAID_KEEP_US);
    for (const s of p.said ?? []) if (isPublic(s) && !this.saidSeen.has(saidKey(s))) { this.saidSeen.set(saidKey(s), s.at); this.pendingSaid.push(s); }
    this.talk(p);
    // 2 Dec: kept in the order the parts said them; every key older than the horizon was kept for good before
    for (const [k, at] of this.saidSeen) { if (at >= p.to - SAID_KEEP_US) break; this.saidSeen.delete(k); }
    // #6361: ticker and heard keys come out of time order (moves and happenings joined; a member's own stream), so each
    // map is walked whole; it holds about a minute of world time
    for (const [k, at] of this.tickerSeen) if (at < p.to - SAID_KEEP_US) this.tickerSeen.delete(k);
    for (const [k, at] of this.heardSeen) if (at < p.to - SAID_KEEP_US) this.heardSeen.delete(k);
    this.view.newestTo = Math.max(this.view.newestTo ?? p.to, p.to);
    this.view.parts++;
    const now = performance.now();
    if (this.lastPartAt !== null && now - this.lastPartAt > LATE_PART_MS) this.view.lateParts++;
    this.lastPartAt = now;
    delete this.view.catching;
    delete this.view.outOfStep;
    this.publish();
  }

  /** `defer`: a body's record that changes its frame or slot ('frame'), or any place ('walk'), is returned, to be
   *  sampled after the part's motion samples. */
  private nodesChanged(nodes: NodeRec[], removed: string[], at: number, defer: 'frame' | 'walk' | null = null, sampleTimes?: ReadonlyMap<string, number>, observedAt = at, hands: readonly HandChange[] = []): NodeRec[] {
    const moved: NodeRec[] = [];
    if (nodes.length || removed.length) this.rings = null;
    // #5585: a removed body's track ends one chunk after those already made, not at the part's start: on a still world
    // the chunks run ahead of the parts, so `until` would fall in a chunk already made and no later one would carry its
    // `leaving` mark (takes.ts chunkOf). Any body that leaves the public stream is beamed; today that is a retire
    // (the world's life:leave).
    for (const id of removed) { this.nodes.delete(id); const t = this.tracks.get(id); if (t) t.gone ??= Math.max(at, (this.view.takes.serverTick + this.chunk) * TICK_US); this.letGo(id, at); }
    // V5 (0.133): every record first, so a body listed before the seat or room it is in is placed in it (a history
    // bundle's state lists a seated body before its bench: it was drawn nowhere for the whole bundle)
    for (const n of nodes) {
      this.nodes.set(n.id, n);
      if (n.defines && n.entry) {
        try { this.kindSlots.set(n.defines, bodySlotsOf(JSON.parse(new TextDecoder().decode(n.entry)))); } catch { /* malformed entry supplies no metadata */ }
        this.kindEntryBytes.set(n.defines, n.entry); this.kindContacts.delete(n.defines);
      }
    }
    if (this.onCourse && nodes.some((n) => n.course || n.seats)) { const f = this.onCourse; this.onCourse = null; f(); }
    for (const n of nodes) {
      if (n.parent === null) this.view.world = n.id;
      if (!isBody(n)) {
        // A thing whose frame is a body is in its hand (souls:hold); put down, it is not. #8364: from the world's own time
        // of the take, and to that of the put (the layer draws it where it rests from that tick: picture-hands.ts). #8850: by
        // the last of its changes in the part; those before it are in already (handSteps)
        const holder = n.parent && this.tracks.has(n.parent) ? n.parent : null, h = hands.filter((x) => x.node === n.id).at(-1);
        if (this.heldBy.get(n.id) !== (holder ?? undefined)) this.letGo(n.id, h?.at ?? at);
        if (holder) { this.heldBy.set(n.id, holder); inTime(this.tracks.get(holder)!.held, { at: h?.at ?? at, prop: propOf(n.kind) }); }
        continue;
      }
      const t = this.tracks.get(n.id);
      if (t) {
        // Every later move of its record (a frame, slot or place) with no motion sample: the body is where its record has
        // it from then on, so a body first seen standing is not held there until its next motion sample (#4217). Never
        // before the part that shows the move: a sit moves the record into the seat's slot without a motion sample, so
        // its `at` (its newest motion sample) is older than the move, and a sample there would be dropped (#4175).
        // In a live part a walker's record moves too: it is where the part's last motion sample put it, so it lands after
        // them. Before them it dropped the part's earlier samples, and at a walk's end (no `at`) it put the end of the
        // walk at the part's start: a jog's burst of speed, then a step back.
        if (n.parent && (!t.node || !samePlace(t.node, n))) { if (defer && t.node && (defer === 'walk' || t.node.parent !== n.parent || t.node.slot !== n.slot)) moved.push(n); else this.sample(n.id, n.parent, n.slot, Math.max(n.at ?? at, at), n.pos); }
        // The world turned it where it stands (a walk to a thing ends facing it): the take turns it then, from its old
        // facing to its new one (takes.ts turnedAt). A turn into or in a seat is the seat's.
        const was = t.node;
        if (was && was.parent === n.parent && was.slot === null && n.slot === null && was.rot.some((v, i) => v !== n.rot[i])) {
          const up = this.world(n.parent);
          const yaw = (r: NodeRec['rot']) => { const q = mul(up!.q, [r[0] / Q, r[1] / Q, r[2] / Q, r[3] / Q]); return -2 * Math.atan2(q[2], q[0]); };
          // A completed motion clears the node's `at`; its part still carries the actual final body sample.
          // Using the overlapping part's start would put this turn before its last step, so takes would discard it.
          if (up) (t.turns ??= []).push({ at: Math.max(n.at ?? sampleTimes?.get(n.id) ?? at, at), from: yaw(was.rot), to: yaw(n.rot) });
        }
        t.node = n; t.gone = null;
      }
      // A placed body with no motion yet stands where its record has it.
      else if (n.parent) this.sample(n.id, n.parent, n.slot, n.at ?? 0, n.pos);
    }
    // All records/body tracks must exist before deriving ownership: transfers are one observation, independent of
    // input order. Live nodes are observed at the part's end; n.at only dates motion, never contents changes.
    if (removed.length || nodes.some(n => !isBody(n)) || [...this.tracks.values()].some(t => !t.heldEntries)) this.observeHeld(observedAt, new Map(hands.map((h) => [h.body, h.at])));
    return moved;
  }

  /** `dated`: #8364, a body whose hand the part's take or put changes, by the world's time of it. */
  private observeHeld(observedAt: number, dated: ReadonlyMap<string, number> = new Map()): void {
    const sets = new Map<string, HeldEntry[]>();
    for (const n of this.nodes.values()) {
      if (isBody(n)) continue;
      // Same body-ancestor rule as world-state.inHand; keep each entry's raw immediate parent and local pose.
      let parent = n.parent ? this.nodes.get(n.parent) : undefined, depth = 0;
      while (parent && !isBody(parent) && depth++ < 32) parent = parent.parent ? this.nodes.get(parent.parent) : undefined;
      if (!parent || !isBody(parent) || !this.tracks.has(parent.id)) continue;
      const translated = thingState(n);
      // thingState's display projection uses numbers. Omit unsafe display integers; raw fields remain lossless.
      const state = translated && Object.fromEntries(Object.entries(translated).filter(([, v]) => typeof v !== 'number' || Number.isSafeInteger(v)));
      const entry = heldValue({ id: n.id, kind: n.kind, parent: n.parent, slot: n.slot, pos: n.pos, rot: n.rot,
        ...(n.fields ? { fields: n.fields } : {}), ...(state && Object.keys(state).length ? { state } : {}),
        ...(n.tint ? { tint: n.tint } : {}), ...(n.origin !== undefined ? { origin: n.origin } : {}),
        ...(n.def !== undefined ? { def: n.def } : {}), ...(n.params !== undefined ? { params: n.params } : {}) }) as unknown as HeldEntry;
      const entries = sets.get(parent.id) ?? [];
      entries.push(entry); sets.set(parent.id, entries);
    }
    for (const [id, t] of this.tracks) {
      const entries = (sets.get(id) ?? []).sort((a, b) => a.id.localeCompare(b.id)), last = t.heldEntries?.at(-1);
      if (last && JSON.stringify(last.entries) === JSON.stringify(entries)) continue;
      (t.heldEntries ??= []).push(Object.freeze({ observedAt: Math.max(dated.get(id) ?? observedAt, last?.observedAt ?? -Infinity), entries: Object.freeze(entries) }));
    }
  }

  /** Thing `id` leaves its holder's hand at world time `at`; the holder still holds whatever else it holds. */
  private letGo(id: string, at: number): void {
    const holder = this.heldBy.get(id);
    if (holder === undefined) return;
    this.heldBy.delete(id);
    const t = this.tracks.get(holder);
    if (!t) return;
    endReading(t.gestures, at);
    const other = [...this.heldBy].find(([, h]) => h === holder)?.[0];
    inTime(t.held, { at, prop: other ? propOf(this.nodes.get(other)?.kind ?? '') : null });
  }

  /** The world frame of a node: its parents' places and turns composed (positions µm, turns `[w, x, y, z]`); null when
   *  its chain of frames is not all public in the copy (as the v2 page: a missing frame is never the world's). */
  /** An aimed move's target, where it stands now: world x, z and the height aimed at (1.4 m above a body's root, 1.0 m
   *  above a thing's base), mm (the takes' units); null when it is none or the copy cannot place it. */
  private toward(target: string | null | undefined): [number, number, number] | null {
    const n = target ? this.nodes.get(target) : undefined, w = target ? this.world(target) : null;
    return w ? [w.p[0] / 1000, w.p[2] / 1000, w.p[1] / 1000 + (n && isBody(n) ? 1400 : 1000)] : null;
  }

  /** #8301: contact point `contact` of thing `target` where it stands now, world mm `[x, z, y]` (the takes' units), from
   *  the point its kind's entry declares (`points`, role contact: a creator's definition in the stream, else the content
   *  kinds the page has); null when the page has no such point or cannot place the thing. */
  private touchOf(target: string, contact: string): [number, number, number] | null {
    const n = this.nodes.get(target);
    if (!n) return null;
    const p = this.pointsOf(n.kind).get(contact), at = p?.role === 'contact' ? p.at : null;
    return at ? this.worldMm(target, [at[0] * 1000, at[1] * 1000, at[2] * 1000]) : null;
  }

  /** The points a kind's entry declares (a creator's definition in the stream, else the content kinds the page has), mm
   *  in its frame, by name; none from a malformed entry. */
  private pointsOf(kind: string): Map<string, { role: string; at: [number, number, number] }> {
    let points = this.kindContacts.get(kind);
    if (points === undefined) {
      const bytes = this.kindEntryBytes.get(kind) ?? kindEntry(kind.split('@')[0]);
      points = new Map();
      try {
        const e = bytes ? JSON.parse(new TextDecoder().decode(bytes)) as { points?: Record<string, { role?: string; at_mm?: unknown }> } : null;
        for (const [name, p] of Object.entries(e?.points ?? {})) {
          if (typeof p?.role === 'string' && Array.isArray(p.at_mm) && p.at_mm.length === 3 && p.at_mm.every(Number.isFinite)) points.set(name, { role: p.role, at: p.at_mm as [number, number, number] });
        }
      } catch { /* a malformed entry declares no points */ }
      this.kindContacts.set(kind, points);
    }
    return points;
  }

  /** #8364: where a hand holds thing `id` so that the thing does not move as it goes into or out of the hand, world mm
   *  `[x, z, y]` at time `t`: the grip its kind declares (its one `grip` point, else its origin) where the thing is, less
   *  where the world has it in the hand (`inHand`, µm in the body's frame, turned as the body `holder` is). */
  private gripAt(id: string, holder: string, inHand: [number, number, number], t: number): [number, number, number] | null {
    const n = this.nodes.get(id), b = this.world(holder, 0, t);
    if (!n || !b) return null;
    const grips = [...this.pointsOf(n.kind).values()].filter((p) => p.role === 'grip'), g = grips.length === 1 ? grips[0].at : [0, 0, 0];
    const at = this.worldMm(id, [g[0] * 1000, g[1] * 1000, g[2] * 1000], t), off = rotate(b.q, inHand);
    return at ? [at[0] - off[0] / 1000, at[1] - off[2] / 1000, at[2] - off[1] / 1000] : null;
  }

  /** #8364: the takes and puts of a part, by the world's own time of each (its transfer records), read before its
   *  records are in: a thing whose frame was or now is a body's hand, with where its holder's hand meets it. A take's
   *  thing is met where it rests until then; a put's is met where it rests from then (`landed`, once the records are in). */
  private handChanges(changes: readonly CarryChange[]): HandChange[] {
    const out: HandChange[] = [];
    for (const c of changes) {
      const n = this.nodes.get(c.node);
      if (!c.pose || !n || isBody(n)) continue;
      const from = n.parent && this.tracks.has(n.parent) ? n.parent : null, to = this.tracks.has(c.pose.parent) ? c.pose.parent : null;
      if (from === to) continue;
      // a hand to another hand: each is a change of its own (a put from the one, a take into the other)
      if (to) out.push({ node: c.node, at: c.at, body: to, slot: c.pose.slot, take: true, touch: this.gripAt(c.node, to, c.pose.pos, c.at) });
      if (from) out.push({ node: c.node, at: c.at, body: from, slot: n.slot, take: false, touch: null, inHand: n.pos });
    }
    return out;
  }

  /** #8850: the takes and puts of a part in which a thing changes hands more than once: one after another in their order, the
   *  copy and what each body holds following each at its own time, so that every one is drawn and met where the thing then is. */
  private handSteps(changes: readonly CarryChange[]): HandChange[] {
    const out: HandChange[] = [];
    for (const c of changes) {
      const n = this.nodes.get(c.node);
      if (!n || !c.pose || isBody(n)) continue;
      const now = this.handChanges([c]);
      this.nodes.set(n.id, { ...n, ...c.pose });
      if (!now.length) continue;
      for (const h of now) if (!h.take && h.inHand) h.touch = this.gripAt(h.node, h.body, h.inHand, h.at);
      this.letGo(n.id, c.at);
      const to = now.find((h) => h.take)?.body;
      if (to) { this.heldBy.set(n.id, to); inTime(this.tracks.get(to)!.held, { at: c.at, prop: propOf(n.kind) }); }
      this.observeHeld(c.at);
      out.push(...now);
    }
    return out;
  }

  /** #8364: each take's and put's reach on its holder's track, and the chunks it falls in made again (a reach starts
   *  before the part that names its moment is read). */
  private reach(changes: readonly HandChange[]): void {
    for (const h of changes) {
      const t = this.tracks.get(h.body);
      const touch = h.take || h.touch ? h.touch : h.inHand ? this.gripAt(h.node, h.body, h.inHand, h.at) : null;
      if (!t || !touch) continue;
      const g = reachAt(h.at, touch, h.slot);
      addGesture(t.gestures, g);
      for (let from = Math.floor(g.start / TICK_US / this.chunk) * this.chunk; from * TICK_US < g.end; from += this.chunk) if (this.built.has(from)) this.stale.add(from);
    }
  }

  /** #8301: point `at` (µm in node `on`'s frame) in the world at time `t`, mm `[x, z, y]` (the takes' units); null when
   *  the copy cannot place the node. */
  private worldMm(on: string, at: [number, number, number], t?: number): [number, number, number] | null {
    const w = this.world(on, 0, t);
    if (!w) return null;
    const r = rotate(w.q, at);
    return [(w.p[0] + r[0]) / 1000, (w.p[2] + r[2]) / 1000, (w.p[1] + r[1]) / 1000];
  }

  /** #8127: whether the world started this move on its own beat because the body is a member of something: its run is an
   *  activity's node (`<hex>.<n>`; a form's run is a plain number), or the body has a role (a kind's own public link) on
   *  the thing it stands in. Never by the record's start: the world writes a long move's record again at a repeat, off
   *  the beat, and a page opened midway has only that one. A run once so stays so, its record written again after
   *  the body left the role included. */
  private memberMove(m: { body: string; start: number; run?: string }, before: readonly BeatGesture[]): boolean {
    if (m.run?.includes('.') || (m.run !== undefined && before.some((g) => g.run === m.run && g.onBeat))) return true;
    const n = this.nodes.get(m.body);
    return !!n?.parent && !!n.links?.some(([type, thing]) => thing === n.parent && !type.startsWith('souls:'));
  }

  /** `t` (world time µs): a node on a course is where its course has it then (K4); without, where it was placed. */
  private world(id: string | null, depth = 0, t?: number): Mat | null {
    if (id === null) return { p: [0, 0, 0], q: [1, 0, 0, 0] };
    const n = this.nodes.get(id);
    if (!n || depth > 32) return null;
    const up = this.inSlot(this.world(n.parent, depth + 1, t), n.parent, n.slot, t);
    if (!up) return null;
    const q: Mat['q'] = [n.rot[0] / Q, n.rot[1] / Q, n.rot[2] / Q, n.rot[3] / Q], r = rotate(up.q, (t !== undefined && this.coursePos(n, t)) || n.pos);
    return { p: [up.p[0] + r[0], up.p[1] + r[1], up.p[2] + r[2]], q: mul(up.q, q) };
  }

  private keepLeaves(more: Record<string, number> | undefined): void {
    for (const [id, at] of Object.entries(more ?? {})) this.leaves.set(id, at);
  }

  /** First-day round 4: the whole seconds from world time `t` until the thing on a course that body `body` rides takes
   *  off, while it waits at its stop (where it was placed, its own loop's first station); undefined otherwise. Right after
   *  boarding a balloon waits out its boarding window, and the page said "Riding" over a basket still on the grass. */
  private takesOffIn(body: string, t: number): number | undefined {
    const on = this.nodes.get(this.nodes.get(body)?.parent ?? '');
    const leaves = on?.course ? this.leaves.get(on.id) : undefined;
    if (!on || leaves === undefined || !(leaves > t)) return undefined;
    const p = this.coursePos(on, t);
    if (!p || Math.hypot(p[0] - on.pos[0], p[1] - on.pos[1], p[2] - on.pos[2]) > AT_STOP_UM) return undefined;
    return Math.ceil((leaves - t) / 1_000_000);
  }

  /** Where node `n`'s course has it at world time `t` (µm, its parent's frame); null with no course or no reader yet. */
  private coursePos(n: NodeRec, t: number): [number, number, number] | null {
    if (!n.course) return null;
    const posted = placeAt(this.places.get(n.id), t);
    if (posted) return posted;
    const read = this.courseAt;
    if (!read) return null;
    try { const v = read(n.course, BigInt(Math.floor(t))); return [Number(v[0]), Number(v[1]), Number(v[2])]; } catch { return null; }
  }

  /** N14: where slot `slot` of node `id`, a ride's seat that moves with its cabin, is at world time `t` (µm, the node's
   *  frame): from its posted places, else its course read directly; null with no course or no reader yet. */
  private seatPos(id: string, slot: number, t: number): [number, number, number] | null {
    const course = this.nodes.get(id)?.seats?.[slot];
    if (!course) return null;
    const posted = placeAt(this.places.get(seatKey(id, slot)), t);
    if (posted) return posted;
    const read = this.courseAt;
    if (!read) return null;
    try { const v = read(course, BigInt(Math.floor(t))); return [Number(v[0]), Number(v[1]), Number(v[2])]; } catch { return null; }
  }

  /** #6812: the things whose seats move with their cabins round a ring, by the page's entity id (as `things` keys their
   *  cabins): node id and its moving seats' slot numbers. */
  private rings: Map<string, { id: string; slots: number[] }> | null = null;
  private seatRings(): Map<string, { id: string; slots: number[] }> {
    // asked each frame: made again only when the copy's nodes change, and while a ring's thing is not yet keyed
    if (this.rings && [...this.rings.keys()].every((k) => !k.startsWith('v2_'))) return this.rings;
    const out = new Map<string, { id: string; slots: number[] }>();
    for (const n of this.nodes.values()) {
      if (!n.seats || isBody(n)) continue;
      const slots = Object.keys(n.seats).map(Number).filter((slot) => this.slotRow(n, slot));
      if (slots.length < 3) continue;
      out.set(this.pageKey(n), { id: n.id, slots });
    }
    return (this.rings = out);
  }

  /** The page's entity id for thing `n` (the layer's thing it draws): `thingKey`'s answer by its origin or where it was
   *  placed, kept once known; else its origin, else its node's entity id. */
  private pageKey(n: NodeRec): string {
    let key = this.thingKeys.get(n.id);
    if (!key && this.thingKey) {
      const home = this.world(n.id);
      key = home ? this.thingKey(n.origin, [home.p[0] / 1e6, home.p[1] / 1e6, home.p[2] / 1e6]) : undefined;
      if (key) this.thingKeys.set(n.id, key);
    }
    return key ?? n.origin ?? entityOf(n.id);
  }

  /** #6812: the turn of thing `entity`'s ring of seats at world time `t`: from their declared points to where their
   *  courses have them (seat-turns.ts `ringTurn`); null when the world moves none of its seats round a ring. */
  seatTurn(entity: string, t: number): SeatTurn | null {
    const ring = this.seatRings().get(entity), n = ring && this.nodes.get(ring.id);
    if (!ring || !n) return null;
    const rests: [number, number, number][] = [], now: [number, number, number][] = [];
    for (const slot of ring.slots) {
      const row = this.slotRow(n, slot), at = this.seatPos(ring.id, slot, t);
      if (!row || !at) return null;
      rests.push([row[1] * 1000, row[2] * 1000, row[3] * 1000]); now.push(at);
    }
    return ringTurn(rests, now);
  }

  /** #6812: how high a seat that moves with its cabin is over the cabin's floor: the lowest of its ride's moving seats'
   *  declared heights (where its riders board), the same at every point of its course. A seat's own declared height is
   *  where it is at rest, not over the floor it is carried on (a big wheel's top gondola is 27 m up). */
  private movingSeatHeight(n: NodeRec, slot: number): number | undefined {
    if (!n.seats?.[slot]) return undefined;
    const heights = Object.keys(n.seats).map((s) => this.slotRow(n, Number(s))?.[2]).filter((h): h is number => h !== undefined);
    return heights.length ? Math.max(0, Math.min(...heights)) : undefined;
  }

  /** Whether node `id` or a frame above it is on a course (it moves with no sample of its own); with `slot`, also
   *  whether that slot of `id` is a seat that moves with its cabin (N14). */
  private onCourseFrame(id: string | null, slot: number | null = null): boolean {
    if (id !== null && slot !== null && this.nodes.get(id)?.seats?.[slot]) return true;
    for (let n = id ? this.nodes.get(id) : undefined, d = 0; n && d < 32; n = n.parent ? this.nodes.get(n.parent) : undefined, d++) if (n.course) return true;
    return false;
  }

  /** K4: the things on a course (a balloon), each where its course has it, as the takes carry them; keyed by the old
   *  page's entity id (the node's `origin`) where it has one, so the layer that draws it and the camera find it. */
  private things(): Thing[] {
    const out: Thing[] = [];
    for (const n of this.nodes.values()) {
      if (!n.course || isBody(n)) continue;
      const id = n.id;
      const plain = n.kind.split('@')[0].split(':').pop()!;
      out.push({ entity: this.pageKey(n), label: n.name ?? plain.replace(/_/g, ' '), def: plain, carrier: true,
        at: (t) => { const w = this.world(id, 0, t); return w ? { p: [w.p[0] / 1000, w.p[1] / 1000, w.p[2] / 1000], yaw: -2 * Math.atan2(w.q[2], w.q[0]) } : null; } });
    }
    // N14: each seat of a ride that moves with its cabin, a cabin the page draws where the seat's course has it (its
    // rider sits in it, `sample`); keyed by the ride's entity id and the slot.
    for (const n of this.nodes.values()) {
      if (!n.seats || isBody(n)) continue;
      const id = n.id, plain = n.kind.split('@')[0].split(':').pop()!;
      for (const slot of Object.keys(n.seats).map(Number)) {
        // its floor under the seat, where its rider's feet are (`sample`)
        const under = this.movingSeatHeight(n, slot) ?? seatOf(n.kind, n.slots?.find((x) => x[0] === slot)).height;
        out.push({ entity: `${n.origin ?? entityOf(id)}#cabin-${slot}`, label: `${n.name ?? plain.replace(/_/g, ' ')} cabin`, def: CABIN, carrier: true,
          at: (t) => { const w = this.inSlot(this.world(id, 0, t), id, slot, t); return w ? { p: [w.p[0] / 1000, w.p[1] / 1000 - under, w.p[2] / 1000], yaw: -2 * Math.atan2(w.q[2], w.q[0]) } : null; } });
      }
    }
    return out;
  }

  private declaredSlot(n: NodeRec | undefined, slot: number | null): BodySlot | undefined {
    return n && slot !== null ? (this.kindSlots.get(n.kind) ?? this.kindSlots.get(n.kind.split('@')[0]))?.find((s) => s.row[0] === slot) : undefined;
  }

  private slotRow(n: NodeRec | undefined, slot: number | null): number[] | undefined {
    return n?.slots?.find((s) => s[0] === slot) ?? this.declaredSlot(n, slot)?.row;
  }

  /** A frame moved to its declared/recorded slot; slot yaw does not turn the child frame. */
  private inSlot(f: Mat | null, id: string | null, slot: number | null, t?: number): Mat | null {
    if (!f || slot === null || id === null) return f;
    // N14: a seat that moves with its cabin is where its course has it at `t`
    const run = t !== undefined ? this.seatPos(id, slot, t) : null;
    const s = this.slotRow(this.nodes.get(id), slot);
    if (!s && !run) return f;
    const r = rotate(f.q, run ?? [s![1] * 1000, s![2] * 1000, s![3] * 1000]);
    return { p: [f.p[0] + r[0], f.p[1] + r[1], f.p[2] + r[2]], q: f.q };
  }

  private recordStanding(id: string, at: number, free = false): void {
    const n = this.nodes.get(id), t = this.tracks.get(id);
    if (!n || !t) return;
    let heading: number | null = null;
    if (!free && this.declaredSlot(this.nodes.get(n.parent ?? ''), n.slot)?.posture === 'stand' && !this.onCourseFrame(n.parent, n.slot)) {
      // Final node poses in a part may be newer than an earlier sample within that same part.
      for (let p: NodeRec | undefined = n, depth = 0; p && depth <= 32; p = this.nodes.get(p.parent ?? ''), depth++) if (p.at !== null && p.at > at) return;
      // Occupying a slot resets body-local Q; its declared front is +Z turned by slot yaw, as for a seat.
      const frame = this.world(n.parent), half = (this.slotRow(this.nodes.get(n.parent ?? ''), n.slot)?.[4] ?? 0) / 1000 * Math.PI / 360;
      const forward = frame && rotate(mul(frame.q, [Math.cos(half), 0, Math.sin(half), 0]), [0, 0, 1]);
      if (forward && Math.hypot(forward[0], forward[2]) > 1e-9) heading = Math.atan2(forward[2], forward[0]);
    }
    const last = t.standing?.at(-1);
    if ((!last && heading === null) || last && (at < last.at || last.heading === heading)) return;
    const ordinary = facingHandoffs(t.samples, heading ?? 0, t.turns, t.standing, t.seatMoves)(at)
      ?? motionAt(t.samples, at, heading ?? 0, t.turns, null, t.seatMoves).heading;
    const from = standingFacingAt(t.standing, at, ordinary) ?? ordinary;
    const record = { at, heading, from };
    if (last?.at === at) t.standing![t.standing!.length - 1] = record;
    else (t.standing ??= []).push(record);
  }

  /** A parent/local turn can change standing facing without a new position sample. */
  private standingChanged(nodes: readonly NodeRec[], at: number): void {
    if (!nodes.length) return;
    const changed = new Set(nodes.map(n => n.id));
    for (const [id, t] of this.tracks) {
      const n = this.nodes.get(id);
      if (!n || n.slot === null && t.standing?.at(-1)?.heading == null) continue;
      let changedAt = at, affected = false;
      for (let p: NodeRec | undefined = n, depth = 0; p && depth <= 32; p = this.nodes.get(p.parent ?? ''), depth++) {
        changedAt = Math.max(changedAt, p.at ?? at);
        if (changed.has(p.id)) affected = true;
      }
      if (affected) this.recordStanding(id, Math.max(changedAt, t.standing?.at(-1)?.at ?? at));
    }
  }

  /** One motion sample (µm, in `frame`'s frame) into the body's world track (mm); a sample in a frame the copy cannot
   *  place is not drawn. */
  private sample(id: string, frame: string, slot: number | null, at: number, pos: [number, number, number]): void {
    const into = Math.floor(at / TICK_US / this.chunk) * this.chunk;
    if (this.built.has(into)) { this.view.lateSamples++; this.stale.add(into); }
    // K4: in a frame on a course (a balloon's rider) the body is where the course has its frame at each time
    const moving = this.onCourseFrame(frame, slot);
    const placeAt = (t?: number): [number, number, number] | null => {
      const f = this.inSlot(this.world(frame, 0, t), frame, slot, t);
      if (!f) return null;
      const r = rotate(f.q, pos);
      return [(f.p[0] + r[0]) / 1000, (f.p[1] + r[1]) / 1000, (f.p[2] + r[2]) / 1000];
    };
    const f = this.inSlot(this.world(frame, 0, moving ? at : undefined), frame, slot, moving ? at : undefined);
    if (!f) {
      this.view.unplaced++;
      const why = `${frame}${slot !== null ? `/${slot}` : ''}${this.nodes.has(frame) ? ' (a frame above it is not public)' : ' (not in the public copy)'}`;
      this.view.unplacedFrames = [...this.view.unplacedFrames.filter((x) => x !== why), why].slice(-16);
      return;
    }
    const r = rotate(f.q, pos);
    const p: [number, number, number] = [(f.p[0] + r[0]) / 1000, (f.p[1] + r[1]) / 1000, (f.p[2] + r[2]) / 1000];
    // A declared standing slot keeps its root; a seat/bed supplies the floor-relative root and seat height.
    const thing = slot !== null ? this.nodes.get(frame) : undefined;
    let seat: Seat | undefined;
    // a slot of a thing on a course is a ride's place: the body stands in it and rides (take-bodies.ts postureOf)
    if (thing) {
      const row = this.slotRow(thing, slot);
      seat = thing.course ? { height: 0, lie: false, ride: true } : seatOf(thing.kind, row, this.declaredSlot(thing, slot));
      // #6812: a seat carried round by its cabin is as high over the cabin's floor wherever it is
      const carried = seat && slot !== null ? this.movingSeatHeight(thing, slot) : undefined;
      if (seat && carried !== undefined) seat = { ...seat, height: carried };
      // #6812: a seat above what the seated pose reaches from the floor is drawn from a raised ground point, so the
      // body sits on the world's slot point with its feet off the floor (a carousel's horse), not on the floor under it
      if (seat && !seat.lie && !seat.ride && seat.height > SEAT_REACH) seat = { ...seat, height: SEAT_REACH };
      // #6812: the body is drawn in the drawn frame of the thing it is in (a moored boat's bob and roll)
      if (seat) { seat.in = this.pageKey(thing); seat.of = thing.kind; }
      if (seat) p[1] -= seat.height;
      // A sitter faces out of its seat: the thing's +z turned by the slot's yaw (as a stand point lies in front of it)
      if (seat && !seat.lie && !seat.ride) {
        const half = (row?.[4] ?? 0) / 1000 * Math.PI / 360, out = rotate(mul(f.q, [Math.cos(half), 0, Math.sin(half), 0]), [0, 0, 1]);
        seat.heading = Math.atan2(out[2], out[0]);
      }
    }
    const on = moving ? (t: number) => { const q = placeAt(t); if (q && seat) q[1] -= seat.height; return q; } : undefined;
    const t = this.tracks.get(id) ?? this.tracks.set(id, { samples: [], node: this.nodes.get(id) ?? null, gone: null, held: [], said: [], gestures: [] }).get(id)!;
    const last = t.samples[t.samples.length - 1];
    // #7796, #7821: in any slot, a ride's included, the world holds the body at the slot's point, with no hover (takes.ts atSlotAt)
    const atSlot = slot !== null;
    if (last && at <= last.at) { if (at === last.at) { last.p = p; last.seat = seat; if (atSlot) last.atSlot = true; else delete last.atSlot; last.on = on; this.recordStandingSample(id, frame, slot, at); } return; }
    t.samples.push({ at, p, ...(seat ? { seat } : {}), ...(atSlot ? { atSlot: true as const } : {}), ...(on ? { on } : {}) });
    this.recordStandingSample(id, frame, slot, at);
  }

  private recordStandingSample(id: string, frame: string, slot: number | null, at: number): void {
    const n = this.nodes.get(id);
    // A public free-frame sample is an explicit release even if this part's final node has reentered a slot.
    if (slot === null) { this.recordStanding(id, at, true); return; }
    // A live part's final record must not lend its facing to earlier samples in a different frame/slot.
    if (n?.parent === frame && n.slot === slot) this.recordStanding(id, at);
  }

  nativeBodies:ReadonlyMap<string,string>=new Map();
  private bodies(): (Body & { node: string; description: string })[] {
    const out: (Body & { node: string; description: string })[] = [];
    let family: DefaultFamily | undefined; // #5068: the world node's own word on which slot of a default body is which hand
    for (const n of this.nodes.values()) if (n.parent === null && n.family) family = n.family;
    for (const [id, t] of this.tracks) {
      const n = this.nodes.get(id) ?? t.node;
      if (!n || !isBody(n)) continue;
      const w = this.nodes.has(id) ? this.world(id) : null;
      // The node's turn about +y as the old take's heading (the old model faces +x: heading = -rotation.y).
      const heading = w ? -2 * Math.atan2(w.q[2], w.q[0]) : 0;
      // The look the v2 page gives it: its body kind's, else its own look (field 33, V3) drawn by the old page's look code,
      // else, for a Soul, the seeded look of its Soul id (#7620: the home's My Souls draws the same face), else the
      // default person its id picks (on both pages alike).
      const own = n.body ? null : lookBodyOf(n.look), seeded = n.body || own || !n.soul ? null : seededLookOf(soulIdOf(n.soul));
      // A body that wears no catalogue body has the hands the world's default family names (else none are guessed).
      const hands = defaultHandsOf(n, family), worn = legacyBodyOf(n.body, this.catalogue) ?? own ?? seeded;
      const look = hands ? { ...(worn ?? { family: 'humanoid' }), ...hands } : worn, entity = n.body || own ? entityOf(id) : entityWithLook(entityOf(id), defaultLookOf(id));
      // #8364: a reach is on the hand whose slot the world handed the thing into or out of, as the body's hands name it
      for (const g of t.gestures) if (g.slot !== undefined && !g.hand) {
        const r = (look as { nativeResources?: readonly (readonly [string, number, number?])[] } | null)?.nativeResources?.find((x) => x[1] === 2 && x[2] === g.slot)?.[0];
        if (r === 'souls:hand-left' || r === 'souls:hand-right') g.hand = r === 'souls:hand-left' ? 'left' : 'right';
      }
      out.push({ node: id, entity, soul: soulIdOf(n.soul ?? id), name: nameOf(id, n), description: n.description ?? '', samples: t.samples, heading, ...(t.turns ? { turns: t.turns } : {}), held: t.held, said: t.said, gestures: t.gestures, ...(t.seatMoves ? { seatMoves: t.seatMoves } : {}), ...(t.holdClimbs ? { holdClimbs: t.holdClimbs } : {}),
        ...(t.standing ? { standing: t.standing } : {}), ...(t.heldEntries ? { heldEntries: t.heldEntries } : {}), ...(t.consumes ? { consumes: t.consumes } : {}), ...(look ? { look: { ...look, ...(look.nativeResources ? { nativeBody: id } : {}) } } : {}), ...(t.gone !== null ? { until: t.gone } : {}) });
    }
    this.nativeBodies=new Map(out.map(b=>[b.node,b.entity]));
    return out;
  }

  /** Rebuilds the chunks the parts now cover in full; a chunk once whole is kept as it is. `quiet`: a still world's pointer
   *  moved its time on, not a part (#8093). */
  private publish(quiet = false): void {
    const to = this.view.newestTo;
    if (to === null) return;
    // A body's samples come at its turns and steps, not every tick: a chunk is made once the world is BEHIND_US past its
    // end, so the sample after it is in and a walking body is not held at its last one.
    const end = chunkEnd(to - BEHIND_US, this.chunk), bodies = this.bodies(), things = this.things();
    const first = Math.max(end - this.keep * this.chunk, Math.ceil((this.liveFrom ?? Infinity) / TICK_US / this.chunk) * this.chunk);
    // what each is doing at the time the page shows (the world's newest time less the page's lag)
    const shown = to - BEHIND_US;
    // First day (25 Nov): a body-kind node with no Soul link (an imported resident figure) is drawn but is not a Soul:
    // the Souls panel, the navbar and the card list only bodies a Soul drives.
    const souls = new Map(bodies.filter((b) => !!this.nodes.get(b.node)?.soul).map((b) => {
      const doing = doingOf(this.nodes.get(b.node) ?? null, b.samples, shown, this.said.some((x) => x.speaker === b.node && x.at <= shown && shown < x.at + x.length), this.wound.get(b.node), activityAt(b, shown), this.takesOffIn(b.node, shown));
      const state = doing === 'idle' || doing === 'zombie' || doing === 'asleep' ? doing : 'awake';
      return [b.soul, { id: b.soul, entityId: b.entity, name: b.name, description: b.description, doing, state } satisfies V2Soul];
    }));
    if (JSON.stringify([...souls.values()]) !== JSON.stringify([...this.view.souls.values()])) this.view.souls = souls;
    // The page plays a little behind serverTick + the time since it came: it moves (and its time restarts) only when a
    // whole new chunk is in, so the page's estimate of the world's tick never steps back.
    const ladders = end !== this.view.takes.serverTick || this.stale.size ? laddersOf(this.nodes.values(), (id) => this.world(id)) : []; // E205: the floors' ladder rows, world mm
    // #5566: a chunk a late sample fell in is made again while the page has not reached it (LiveWorld's live target, with
    // a tick to spare); one playing or played is kept, so nothing jumps mid-chunk. The page's clock is left as it was.
    // #8093: by the shortest delay, also where the page follows a longer one: just after a raise its clock is still ahead.
    if (this.stale.size) {
      const t = this.view.takes, playing = t.serverTick + Math.min(2, Math.max(0, (performance.now() - t.receivedAt) / 1000)) / (TICK_US / 1e6) - t.playDelay + 1;
      let remade = false;
      for (const from of this.stale) if (from > playing && this.built.has(from)) { this.built.set(from, chunkOf(bodies, from, { ...this.frame, datetime: this.datetime((from + this.chunk) * TICK_US) }, this.chunk, things, ladders)); remade = true; }
      this.stale.clear();
      if (remade && end === t.serverTick) this.take({ ...t, chunks: [...this.built.values()].sort((a, b) => a.fromTick - b.fromTick) });
    }
    if (end === this.view.takes.serverTick) return;
    this.speak(end);
    const datetime = this.datetime(end * TICK_US);
    for (let from = first; from < end; from += this.chunk) if (from >= 0 && !this.built.has(from)) this.built.set(from, chunkOf(bodies, from, { ...this.frame, datetime }, this.chunk, things, ladders));
    for (const from of [...this.built.keys()]) if (from < first) this.built.delete(from);
    // samples kept a body: a minute of world time before the oldest chunk kept
    const cut = first * TICK_US - KEEP_CHUNKS_US - 60_000_000;
    keepPlaces(this.places, undefined, cut);
    for (const [id, t] of this.tracks) {
      if (t.gone !== null && t.gone < cut) { this.tracks.delete(id); continue; }
      let k = 0;
      while (k + 1 < t.samples.length && t.samples[k + 1].at < cut) k++;
      if (k) t.samples.splice(0, k);
      let h = 0;
      while (h + 1 < t.held.length && t.held[h + 1].at < cut) h++;
      if (h) t.held.splice(0, h);
      let hi = 0;
      while (t.heldEntries && hi + 1 < t.heldEntries.length && t.heldEntries[hi + 1].observedAt < cut) hi++;
      if (hi) t.heldEntries!.splice(0, hi);
      // Retain the last begun consume before the window, including its recorded endings.
      let ci = 0;
      while (t.consumes && ci + 1 < t.consumes.length && t.consumes[ci + 1].start < cut) ci++;
      if (ci) t.consumes!.splice(0, ci);
      // the newest turn before the cut still says how it stands
      let r = 0;
      while (t.turns && r + 1 < t.turns.length && t.turns[r + 1].at < cut) r++;
      if (r) t.turns!.splice(0, r);
      let f = 0;
      while (t.standing && f + 1 < t.standing.length && t.standing[f + 1].at < cut) f++;
      if (f) t.standing!.splice(0, f);
      t.said = t.said.filter((l) => l.tick >= first);
      t.gestures = t.gestures.filter((g) => g.end >= cut);
      if (t.seatMoves) t.seatMoves = t.seatMoves.filter((m) => Math.max(m.end, glideOf(m)?.[1] ?? -Infinity, m.kind === 'rise' ? riseLand(m) : -Infinity) >= cut);
      // the newest climb before the cut still says which holds a body standing at the top holds
      if (t.holdClimbs) { let c = 0; while (c + 1 < t.holdClimbs.length && t.holdClimbs[c + 1].start < cut) c++; if (c) t.holdClimbs.splice(0, c); }
    }
    this.take({ serverTick: end, chunks: [...this.built.values()].sort((a, b) => a.fromTick - b.fromTick), receivedAt: performance.now(), playDelay: PLAY_DELAY, ...(this.view.follow ? { follow: this.view.follow } : {}), ...(quiet ? { quiet } : {}) });
  }

  private take(takes: V2View['takes']): void { this.view.takes = takes; this.onTakes?.(takes); }

  /** R3: a part's private turns (take-talk.ts) and what its bodies did (the ticker), each once. */
  private talk(p: PartRec): void {
    const who = (id: string) => { const n = this.nodes.get(id) ?? this.tracks.get(id)?.node; return n ? { soulId: soulIdOf(n.soul ?? id), name: nameOf(id, n) } : null; };
    for (const s of p.said ?? []) {
      if (!s.private || this.saidSeen.has(saidKey(s))) continue;
      this.saidSeen.set(saidKey(s), s.at);
      const p = s.private as { conversation: string };
      const turn = privateTurnOf(s, Math.floor(s.at / TICK_US), Date.now(), who)
        ?.filter((m) => m.kind !== 'conversation.talking' || !this.heardSeen.has(turnKey(p.conversation, s.speaker, s.at))); // R3b: its words are shown
      if (turn) this.view.conversations = [...this.view.conversations, ...turn].slice(-300);
    }
    const did = [...(p.moves ?? []).map((m) => ({ node: m.body, name: m.name, at: m.start })), ...(p.happened ?? []).filter((h) => h.name).map((h) => ({ node: h.node, name: h.name!, at: h.at }))];
    for (const d of did) {
      const n = this.nodes.get(d.node), key = `${d.node}|${d.name}|${d.at}`;
      if (!n || !isBody(n) || this.tickerSeen.has(key)) continue;
      this.tickerSeen.set(key, d.at);
      const line = tickerOf(Math.floor(d.at / TICK_US), nameOf(d.node, n), d.name);
      if (line) this.view.ticker = [...this.view.ticker, line].slice(-40);
    }
  }
  /** Ticker lines shown (node|name|at, with its world time): the last SAID_KEEP_US only, as saidSeen. */
  private readonly tickerSeen = new Map<string, number>();

  /** R3b (member-turns.ts): a private turn one of the signed-in person's Souls heard, with its words, as the old page
   *  showed a member its conversation (a `conversation.turn`); its public record then adds no `…` line. Once each. */
  heard(h: Heard): void {
    const k = turnKey(h.conversation, h.speaker, h.at), n = this.nodes.get(h.speaker) ?? this.tracks.get(h.speaker)?.node;
    if (this.heardSeen.has(k) || !n || this.isSoulAudience(h.conversation)) return;
    this.heardSeen.set(k, h.at);
    const tick = Math.floor(h.at / TICK_US), from = { soulId: soulIdOf(n.soul ?? h.speaker), name: nameOf(h.speaker, n) };
    const conversation = `v2:${h.conversation}`, at = Date.now();
    // its thread is private (as the old page drew a member's sealed conversation), then the line with its words
    const lines: TurnLine[] = [{ type: 'edge', kind: 'conversation.start', conversation, private: true, from, tick, at },
      { type: 'edge', kind: 'conversation.turn', conversation, turn: { seq: k, from, text: h.words, at, tick }, tick, at }];
    this.view.conversations = [...this.view.conversations, ...lines].slice(-300);
    this.publish();
  }
  /** Heard turns shown (turnKey, with its world time): the last SAID_KEEP_US only, pruned at a part (by its clock). */
  private readonly heardSeen = new Map<string, number>();
  /** Whether audience `id` is a Soul's own or its body's (a whisper to it, B11), not a conversation's. */
  private isSoulAudience(id: string): boolean {
    const n = this.nodes.get(id), soul = soulIdOf(`soul-${id.replace('.', '-')}`);
    return (!!n && isBody(n)) || [...this.nodes.values()].some((x) => !!x.soul && soulIdOf(x.soul) === soul);
  }

  /** R3b: the bodies the stream says the Souls of `grants` (the view token's) drive, as the page keys them. */
  bodiesOf(grants: readonly string[]): string[] {
    const souls = new Set(grants.map(soulIdOf));
    return [...this.nodes.values()].filter((n) => isBody(n) && n.soul && souls.has(soulIdOf(n.soul))).map((n) => n.id);
  }

  /** The saids before chunk tick `end` become talk lines, in world-time order, each once: on its speaker's body (the
   *  take's events) and in the page's talk, timed by the wall clock at which the page draws its tick. */
  private speak(end: number): void {
    const now = Date.now(), due = this.pendingSaid.filter((s) => s.at < end * TICK_US).sort((a, b) => a.at - b.at);
    if (!due.length) return;
    this.pendingSaid = this.pendingSaid.filter((s) => s.at >= end * TICK_US);
    for (const s of due) {
      const t = this.tracks.get(s.speaker), n = this.nodes.get(s.speaker) ?? t?.node;
      if (!t || !n) continue;
      const tick = Math.floor(s.at / TICK_US), line = talkOf(s, this.talkId++, soulIdOf(n.soul ?? s.speaker), nameOf(s.speaker, n), TICK_US, now + (tick - end) * TICK_US / 1000);
      t.said.push(line);
      const others = [...this.tracks].filter(([id, o]) => id !== s.speaker && (o.gone === null || o.gone > s.at))
        .flatMap(([id, o]) => { const m = this.nodes.get(id) ?? o.node; return m && isBody(m) ? [{ soul: soulIdOf(m.soul ?? id), p: positionAt(o.samples, s.at) }] : []; });
      const heardBy = hearersOf(positionAt(t.samples, s.at), earshotOf(s.reach ?? 0) * 1000, others).filter((h) => h !== line.from);
      this.view.speech = [...this.view.speech, speechOf(line, s.reach ?? 0, heardBy)].slice(-300);
    }
  }

  /** The world's local time at world time `t` µs, from the world node's calendar and zone (sky-record.ts localIsoAt). */
  private datetime(t: number): string | null {
    for (const n of this.nodes.values()) {
      if (n.parent !== null) continue; // the world's own node holds the calendar (other kinds may use fields 60, 61)
      const iso = localIsoAt(n.sky, t);
      if (iso === null) continue;
      return this.hour ? `${iso.slice(0, 11)}${this.hour}${iso.slice(16)}` : iso;
    }
    return null;
  }
}

/** A body's name as the page lists it: its public name, else `Soul <n>` until the name is known. */
const nameOf = (id: string, n: NodeRec) => n.name ?? `Soul ${id.split('.').pop()}`;

/** The take entity id of a v2 body node (`<scope>.<counter>`). */
export const entityOf = (id: string) => `v2_${id.replace(/[^0-9a-z]/gi, '_')}`;
/** The page's public Soul id (`s_…`, what its chips, cards and follow accept) for a v2 Soul grant (`soul-<scope>-<n>`). */
export const soulIdOf = (grant: string) => `s_${grant.replace(/^soul-/, '').replace(/[^0-9a-z_-]/gi, '_')}`;
