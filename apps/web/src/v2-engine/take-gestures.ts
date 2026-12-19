// #3741 on the old page (0.132 B1-2): a v2 run's gesture move (the stream's `souls:form-move` record, read by
// v2/web/src/source) plays the old renderer's own gesture pose (mars/viewer/app/engine-view/activity-poses.ts) as the
// body's take activity, from the move's start to its end, or to the run's ending when that comes first. Pure.

import { recordedConsumeMove, type ConsumeMove } from '../../../../mars/viewer/app/engine-view/held-entry.ts';
import { ONE_HAND_GESTURES } from '../../../../mars/viewer/app/engine-view/one-hand-gestures.ts';
import { JUGGLE, juggleThrows, juggleTimes, type JuggleV1 } from '../../../../mars/viewer/engine/items/juggle-pattern.ts';
import { RISE_LEAN } from '../../../../mars/viewer/app/engine-view/seat-transition.ts';
import type { MoveRec } from './source/source.ts';
import { DRAWS } from './draws.generated.ts';

/** #6486: the activity each drawn move plays, by content move name (`content/moves`), read from its drawing file
 *  (`content/draws/<move>.json`, `draws.generated.ts`): the old renderer's pose its `pose` names, or, for a drawing made of
 *  keys, `keys:<move>` (activity-poses.ts plays the keys). A move with no drawing, or a hold, plays none. */
const DRAWN = Object.entries(DRAWS).filter(([, d]) => !d.hold && d.activity);
export const GESTURES: Readonly<Record<string, string>> = Object.fromEntries(DRAWN.map(([move, d]) => [move, d.activity!]));
/** Only moves whose drawing is not whole-body (`seated_ok`) may overlay an authoritative seat; and a reading. */
export const SEATED_GESTURES: ReadonlySet<string> = new Set([...DRAWN.filter(([, d]) => d.seated_ok).map(([m]) => GESTURES[m]), 'read', 'reach']);
/** Moves drawn as the old renderer's hand hold (`human.handHold`) with the member they reach, not as a pose (`hold`). */
const HOLDS: ReadonlySet<string> = new Set(Object.entries(DRAWS).filter(([, d]) => d.hold).map(([m]) => m));
/** 0.134 T3: looped activities (a drawing's `loop`) a dance on the beat repeats, one record a cycle, the next on the next
 *  whole beat after each ends. A cycle is drawn on until the next begins (at most a beat later), so the loop never drops
 *  to idle between cycles; the last one, when the member leaves, plays on that much past its end. */
export const LOOPS: ReadonlySet<string> = new Set(DRAWN.filter(([, d]) => d.loop).map(([m]) => GESTURES[m]));
/** Activities of moves that touch another body (a drawing's `pair`): the director frames both. */
export const PAIRED: ReadonlySet<string> = new Set(DRAWN.filter(([, d]) => d.pair).map(([m]) => GESTURES[m]));
/** How long a looped cycle is drawn past its end: a beat and a little (beats are about half a second), µs. */
export const LOOP_HOLD = 700_000;

/** A gesture as the take draws it: world time µs, its end (planned or cut, `Infinity`-like for a held move), the old
 *  activity id (null for a hold); the body it is aimed at, if any, and (0.134 B1's aimed moves) where its target stood
 *  when it began, world x and z in mm; whether it holds that body's hand. */
/** The existing humanoid resource names, with the move’s authoritative phase times in world µs. */
/** #8129: a move with a phase between its contact and its last (a slide, a turn, a tug) gives its press a `second` point:
 *  the hand stays on the thing and reaches the second point at that phase's end, then lowers over the last phase. */
/** #8300: `at`, where the world says the hand touches (its record's touch as contact begins), world metres [x, y, z]. */
export type FormPress = { hand: 'left' | 'right'; start: number; contact: number; second?: number; end: number; cut?: number; current?: boolean; at?: [number, number, number] };
export type Gesture = { press?: FormPress; point?: { hand: 'left' | 'right'; ends: readonly number[]; contact?: string }; hand?: 'left' | 'right'; start: number; end: number; activity: string | null; target?: string | null; toward?: [number, number] | [number, number, number]; hold?: boolean; run?: string; juggle?: Juggle;
  /** #8301: where the world says the hand touches (its record's contact, a point of the target's kind), world mm `[x, z, y]`. */
  touch?: [number, number, number];
  /** #8364: the body's hand slot a take's or a put's reach is on (its hand is named from the body's hands). */
  slot?: number };

export const isConsume = (name: string): boolean => name.slice(name.indexOf(':') + 1).split('@')[0] === 'consume';

/** Replace late move endings without mutating a record already published in a take. */
export function recordConsume(history: readonly ConsumeMove[] | undefined, move: MoveRec): ConsumeMove[] {
  const before = history ?? [], prior = before.find(c => c.body === move.body && c.run === move.run && c.start === move.start);
  const next = recordedConsumeMove({ ...move, ...(prior?.ended && !move.ended ? { ended: prior.ended } : {}), ...(prior?.runEnd ? { runEnd: prior.runEnd } : {}) });
  if (!next) return [...before];
  return [...before.filter(c => c !== prior), next].sort((a, b) => a.start - b.start);
}

/** Keep run termination distinct from the move's own native ending; never invent a completion. */
export function endConsumes(history: readonly ConsumeMove[] | undefined, end: { at: number; run?: string; how?: string }): ConsumeMove[] | undefined {
  return history?.map(c => end.run !== undefined && c.run === end.run && c.start <= end.at && c.runEnd === undefined
    ? recordedConsumeMove({ ...c, runEnd: { at: end.at, ...(end.how === undefined ? {} : { how: end.how }) } }) ?? c : c);
}

/** Last begun observation, including its recorded completion/recovery facts. This is not an active-pose claim. */
export function consumeAt(history: readonly ConsumeMove[] | undefined, t: number): ConsumeMove | undefined {
  let out: ConsumeMove | undefined;
  for (const c of history ?? []) if (c.start <= t && (!out || c.start >= out.start)) out = c;
  return out;
}

/** The old activity a move plays, or null: `souls:wave`, `wave@2` and `wave` alike. */
export function gestureOf(move: string): string | null {
  const name = move.slice(move.indexOf(':') + 1).split('@')[0];
  return GESTURES[name] ?? null;
}

/** P5d: a sit, lie or rise as the world records it (P4d's `souls:form-move`), world µs: its start S, its contact C (the
 *  body is handed into or out of the seat), its end E, when it was cut (its own `ended`, or its run's end), if that
 *  came before E, and when its step off lands L (the record again at contact, #6951). A sit or lie glides the root onto
 *  the seat over [S, C]; a rise glides it off over [C, L]. */
export type SeatMove = { kind: 'sit' | 'lie' | 'rise'; start: number; contact: number; end: number; cut?: number; run?: string; land?: number };
/** A rise's glide to its stand point when its record names no landing (one written before #6951), µs after contact:
 *  the world's shortest step off (P4d `STEP_OFF`). */
export const RISE_GLIDE = 600_000;
/** When a rise's step off lands, world µs: the world's landing, else contact + [`RISE_GLIDE`]. */
export const riseLand = (m: SeatMove): number => m.land ?? m.contact + RISE_GLIDE;
const SEAT_MOVES: Readonly<Record<string, SeatMove['kind']>> = { sit: 'sit', lie: 'lie', rise: 'rise' };

/** A sit, lie or rise record as a seat move (`souls:sit@1` and `sit` alike), or null. */
export function seatMoveFrom(move: { name: string; start: number; ends: readonly number[]; ended?: { at: number }; run?: string; land?: { at: number } }): SeatMove | null {
  const kind = SEAT_MOVES[move.name.slice(move.name.indexOf(':') + 1).split('@')[0]], contact = move.ends[0], end = move.ends[move.ends.length - 1];
  if (!kind || !(contact >= move.start) || !(end >= contact)) return null;
  return { kind, start: move.start, contact, end, ...(move.ended && move.ended.at < end ? { cut: Math.max(move.start, move.ended.at) } : {}), ...(move.run !== undefined ? { run: move.run } : {}), ...(move.land && move.land.at >= contact ? { land: move.land.at } : {}) };
}

/** Adds a seat move, or (the same move again, `ended` or landed) its cut or its landing; a run's end cuts the moves it
 *  interrupts. */
export function recordSeatMove(moves: SeatMove[], m: SeatMove): void {
  const same = moves.find(x => x.kind === m.kind && x.start === m.start);
  if (!same) { moves.push(m); moves.sort((a, b) => a.start - b.start); return; }
  if (m.cut !== undefined && (same.cut === undefined || m.cut < same.cut)) same.cut = m.cut;
  if (m.land !== undefined) same.land = m.land;
}
/** A run's end cuts the seat moves of that run it interrupts (as `cut` does a gesture's): another run's end does not. */
export function cutSeatMoves(moves: SeatMove[], at: number, run?: string): void {
  for (const m of moves) if ((run === undefined || m.run === undefined || m.run === run) && m.start <= at && at < m.end && (m.cut === undefined || at < m.cut)) m.cut = at;
}

/** The glide a seat move gives its body, world µs: [S, C] for a sit or lie; one cut before its contact glides back for
 *  as long as it had run (D1b), so [S, cut + that]; for a rise (cut before contact: none) [C, its landing], at most as
 *  long as the rise leans out of its seat (#7746, seat-transition.ts `RISE_LEAN`): the rest of a longer step off is
 *  walked at the world's pace, as any walk is. While world time is inside one, the body is carried, not walking. */
export function glideOf(m: SeatMove): [number, number] | null {
  if (m.kind === 'rise') return m.cut !== undefined && m.cut < m.contact ? null : [m.contact, Math.min(riseLand(m), m.contact + Math.round(RISE_LEAN * 1e6))];
  if (m.cut !== undefined && m.cut < m.contact) return m.cut > m.start ? [m.start, m.cut + Math.max(m.cut - m.start, TICK)] : null;
  return m.contact > m.start ? [m.start, m.contact] : null;
}
const TICK = 50_000;

/** A move record (start and phase ends, µs) as a gesture, or null when its move is not one. */
export function gestureFrom(move: { name: string; start: number; ends: readonly number[]; target?: string | null; run?: string; limbs?: readonly string[]; contact?: string }, toward?: [number, number] | [number, number, number] | null): Gesture | null {
  const juggle = juggleFrom(move);
  if (juggle) return juggle;
  const activity = gestureOf(move.name), last = move.ends[move.ends.length - 1];
  const hold = HOLDS.has(move.name.slice(move.name.indexOf(':') + 1).split('@')[0]);
  if (!(activity || hold) || !(last > move.start)) return null;
  const end = activity && LOOPS.has(activity) ? last + LOOP_HOLD : last;
  const hands = (move.limbs ?? []).filter(x => x === 'souls:hand-left' || x === 'souls:hand-right');
  const press: FormPress | undefined = activity === 'operate' && hands.length === 1 && move.ends.length >= 2 && move.ends[0] > move.start && last > move.ends[0]
    ? { hand: hands[0] === 'souls:hand-left' ? 'left' : 'right', start: move.start, contact: move.ends[0], ...(secondOf(move.ends) ? { second: secondOf(move.ends) } : {}), end: last } : undefined;
  const point: Gesture['point'] = activity === 'point' && hands.length === 1 && move.target && toward?.every(Number.isFinite)
    ? { hand: hands[0] === 'souls:hand-left' ? 'left' : 'right', ends: [...move.ends], ...(move.contact ? { contact: move.contact } : {}) } : undefined;
  const hand = hands.length === 1 ? hands[0] === 'souls:hand-left' ? 'left' : 'right' : undefined;
  return { ...(press ? { press } : {}), ...(point ? { point } : {}), ...(hand ? { hand } : {}), start: move.start, end, activity: hold ? null : activity, ...(move.target ? { target: move.target } : {}), ...(toward ? { toward: [...toward] as [number, number] | [number, number, number] } : {}), ...(hold ? { hold } : {}), ...(move.run ? { run: move.run } : {}) };
}

/** #8364: a take or a put has no move of its own: the world hands the thing into the hand, or out of it, in one tick. The
 *  page draws a reach around that tick, the hand at the thing's grip where it rests (the world's place, never a guess):
 *  out to it over REACH_IN, kept there for REACH_HOLD, back over REACH_OUT. These three are a listed stand-in: the world gives the moment, not how long an arm takes. */
export const REACH_IN = 400_000, REACH_HOLD = 300_000, REACH_OUT = 500_000;
/** The page's old activity for a take's or a put's reach (activity-poses.ts `reach`). */
export const REACH = 'reach';
/** The reach of a take or a put at world time `at` (µs), the hand's palm to `touch` (world mm `[x, z, y]`, the takes'
 *  units) on the body's hand slot `slot` (its hand is named from the body's hands, takes.ts). */
export function reachAt(at: number, touch: [number, number, number], slot: number | null): Gesture {
  return { start: at - REACH_IN, end: at + REACH_HOLD + REACH_OUT, activity: REACH, touch, ...(slot !== null ? { slot } : {}) };
}
/** Adds a gesture in the order of its start (a reach starts before the moment the part with it was read). */
export function addGesture(gestures: Gesture[], g: Gesture): void {
  let i = gestures.length;
  while (i > 0 && gestures[i - 1].start > g.start) i--;
  gestures.splice(i, 0, g);
}

/** The end of the phase before a move's last, when it has one after its contact (its ends are [contact, …, second, end]). */
const secondOf = (ends: readonly number[]): number | undefined => ends.length >= 3 && ends.at(-2)! > ends[0] && ends.at(-1)! > ends.at(-2)! ? ends.at(-2) : undefined;

/** #8301: the point the hand of the move drawn at `t` touches, world metres `[x, y, z]`, while its gesture runs (a looped
 *  one held on until the next begins); null with none. The page puts the hand there: drawing follows the world's contacts. */
export function touchAt(gestures: readonly Gesture[] | undefined, t: number): [number, number, number] | null {
  let g: Gesture | undefined = reachNow(gestures, t) ?? undefined;
  if (!g) for (const candidate of gestures ?? []) if (candidate.start <= t) g = candidate;
  return pointOf(g, t);
}
const pointOf = (g: Gesture | undefined, t: number): [number, number, number] | null => !g?.touch || t >= g.end ? null : [g.touch[0] / 1000, g.touch[2] / 1000, g.touch[1] / 1000];

/** #8653: while a reach is drawn at `t`, the point the body's other move under way touches (the bowl of a diner whose free
 *  hand takes a thing), as `touchAt` gives it; null with no reach or no such move. */
export function otherTouchAt(gestures: readonly Gesture[] | undefined, t: number): [number, number, number] | null {
  if (gestureNow(gestures, t)?.activity !== REACH) return null;
  let g: Gesture | undefined;
  for (const x of gestures ?? []) if (x.start <= t && t < x.end && x.activity && LOOPS.has(x.activity)) g = x;
  return pointOf(g, t);
}

/** Cosmetic named-target bearing only, metres/world µs. Retain the existing half-second point return. */
export function pointAimAt(gestures: readonly Gesture[] | undefined, t: number) {
  let g: Gesture | undefined;
  for (const candidate of gestures ?? []) if (candidate.start <= t) g = candidate;
  const point = g?.point;
  if (!g || !point || !g.target || !g.toward || t > g.end + 500_000) return null;
  return { target: g.target, at: g.toward.map(n => n / 1000) as [number, number] | [number, number, number], hand: point.hand, start: g.start,
    ends: [...point.ends], ...(g.end < point.ends.at(-1)! ? { cut: g.end } : {}), ...(point.contact ? { contact: point.contact } : {}), ...(g.run ? { run: g.run } : {}) };
}
/** How long a reading is drawn at most when its run's end never reaches the page, µs. */
export const READ_LONGEST = 600_000_000;
/** A move aimed at a book the body holds (a book's `read` form looks at its spine, then waits) as the old renderer's
 *  `read` pose, the book open in both hands, until the run ends (`cut`) or the book leaves the hand (`endReading`).
 *  `heldProp`: the prop of the move's target when this body holds it, else null. Null when it is not a reading. */
export function readingFrom(move: { start: number; run?: string }, heldProp: string | null): Gesture | null {
  return heldProp === 'book' ? { start: move.start, end: move.start + READ_LONGEST, activity: 'read', ...(move.run ? { run: move.run } : {}) } : null;
}
/** Ends the reading running at `at`: the book left the body's hand. */
export function endReading(gestures: Gesture[], at: number): void {
  for (const g of gestures) if (g.activity === 'read' && g.start <= at && at < g.end) g.end = at;
}

/** #5064: a repeated toss of a held thing (a move whose drawing is a `toss`, `content/draws`, at the thing the body
 *  holds): the thing, the hand that holds it (the other hand, the one the move claims, is the free one) and the move's
 *  planned end, world µs, which a cut (`Gesture.end`) never changes. */
export type Juggle = { item: string; hand: 'left' | 'right'; until: number };
/** The moves the page draws as a held thing's pieces in the air (`mars/viewer/engine/items/juggle.ts`'s pattern). */
const TOSSES: ReadonlySet<string> = new Set(Object.entries(DRAWS).filter(([, d]) => d.toss).map(([m]) => m));
/** A tossing move's record at a thing (its target, the thing in the hand: the form needs it held) as a gesture with no
 *  pose of its own, carrying the juggle; null for any other move. */
export function juggleFrom(move: { name: string; start: number; ends: readonly number[]; target?: string | null; run?: string; limbs?: readonly string[] }): Gesture | null {
  const last = move.ends[move.ends.length - 1];
  if (!TOSSES.has(move.name.slice(move.name.indexOf(':') + 1).split('@')[0]) || !move.target || !(last > move.start)) return null;
  const hands = (move.limbs ?? []).filter(x => x === 'souls:hand-left' || x === 'souls:hand-right');
  const hand = hands.length === 1 && hands[0] === 'souls:hand-right' ? 'left' : 'right';
  return { start: move.start, end: last, activity: null, juggle: { item: move.target, hand, until: last }, ...(move.run ? { run: move.run } : {}) };
}

/** Ticks of the pattern that are not throws: the raise, the last flight, the gather and the lowering, less one beat
 *  (juggle.ts `juggleTimes`: the end is RAISE + BEAT·(n − 1) + FLIGHT + GATHER + LOWER for n throws). */
const JUGGLE_EDGES = JUGGLE.RAISE + JUGGLE.FLIGHT + JUGGLE.GATHER + JUGGLE.LOWER - JUGGLE.BEAT;
/** The pattern's record for one juggle, in take ticks (TICK µs, the pattern's own twentieths of a second): as many
 *  throws as end, hands down, within the move's planned length. A cut never changes it: the drawing stops there. */
export function juggleRecord(g: Gesture): JuggleV1 | null {
  const j = g.juggle;
  if (!j) return null;
  const startTick = Math.round(g.start / TICK), length = Math.round(j.until / TICK) - startTick;
  let throws = juggleThrows(Math.max(0, length - JUGGLE_EDGES) / (1_000_000 / TICK));
  if (JUGGLE_EDGES + JUGGLE.BEAT * throws > length) throws = 0;
  return { item: j.item, hand: j.hand, startTick, throws };
}

/** The juggle drawn at world time t: the record of the newest begun, from its start until the world's move ends (its
 *  planned end, or the run's end when that cuts it first) or its hands are down, whichever is sooner. Nothing is drawn
 *  past the world's move: a gather after a cut would need a phase the world publishes. A later record of the same run
 *  on the same thing while the first is planned (a repeated move's record again for viewers who come in late)
 *  continues it. Null when none is drawn. */
export function juggleAt(gestures: readonly Gesture[] | undefined, t: number): JuggleV1 | null {
  let g: Gesture | undefined;
  for (const x of gestures ?? []) {
    if (!x.juggle || x.start > t) continue;
    if (g?.juggle && g.run === x.run && g.juggle.item === x.juggle.item && x.start < g.juggle.until) continue;
    g = x;
  }
  const s = g && t < g.end ? juggleRecord(g) : null;
  if (!s) return null;
  return t / TICK < s.startTick + juggleTimes(s).end ? s : null;
}

/** Ends the gesture of the move that started at `start` at `at` (a held move let go, 0.134 T2). */
export function endGesture(gestures: Gesture[], start: number, at: number, run?: string): void {
  for (const g of gestures) if ((run === undefined || g.run === run) && g.start === start && at < g.end) g.end = Math.max(g.start, at);
}

/** Ends a body's gesture running at `at` (its run ended early); one that has not begun or is over stays as it is. */
export function cut(gestures: Gesture[], at: number, run?: string): void {
  for (const g of gestures) if ((run === undefined || g.run === run) && g.start <= at && at < g.end) g.end = at;
}

/** #8653: for each hand, where the world had the thing it last took (or put) rest, world metres, and when, world µs: a
 *  seated body keeps what it took from beside it about that high (humans.ts). Null with none in the last TAKEN_FOR. */
export function takenAt(gestures: readonly Gesture[] | undefined, t: number): TakenAt | null {
  let out: TakenAt | null = null;
  for (const g of gestures ?? []) if (g.activity === REACH && g.hand && g.touch && g.start + REACH_IN <= t && t < g.start + REACH_IN + TAKEN_FOR) (out ??= {})[g.hand] = [g.touch[0] / 1000, g.touch[2] / 1000, g.touch[1] / 1000, g.start + REACH_IN];
  return out;
}
export type TakenAt = { left?: [number, number, number, number]; right?: [number, number, number, number] };
/** How long the page goes by that place, µs: a body's gestures are kept a little over a minute (bridge.ts). */
export const TAKEN_FOR = 60_000_000;

/** #8653: the reach still under way at `t` though a looped move has begun since: a loop lasts, so it is drawn from the
 *  reach's end and the hand is not taken off the thing partway (how long an arm takes is the page's stand-in, REACH_IN
 *  and the rest, so the loop's start is drawn late by what is left of it). Any other move begun since cuts the reach. */
function reachNow(gestures: readonly Gesture[] | undefined, t: number): Gesture | null {
  let out: Gesture | null = null;
  for (const g of gestures ?? []) if (g.start <= t && (g.activity === REACH || !g.activity || !LOOPS.has(g.activity))) out = g;
  return out?.activity === REACH && t < out.end ? out : null;
}

/** #8653: the gestures with each reach ended where the body starts to get up, sit or lie down during it: what was taken
 *  is taken, and the arm does not stay out at the place while the body leaves it. The same list when none is. */
export function reachesCut(gestures: readonly Gesture[] | undefined, moves: readonly SeatMove[] | undefined): readonly Gesture[] | undefined {
  if (!gestures || !moves?.length) return gestures;
  let out: Gesture[] | null = null;
  gestures.forEach((g, i) => { if (g.activity !== REACH) return; const m = moves.find((x) => x.start > g.start && x.start < g.end); if (m) (out ??= [...gestures])[i] = { ...g, end: m.start }; });
  return out ?? gestures;
}

/** The gesture playing at world time t (the newest begun, or the reach a loop waits for), or null. */
export function gestureNow(gestures: readonly Gesture[] | undefined, t: number): Gesture | null {
  let out: Gesture | null = reachNow(gestures, t);
  if (out) return out;
  for (const g of gestures ?? []) if (g.start <= t && t < g.end) out = g;
  return out;
}

/** Where the gesture playing at world time t is aimed (its target's world x and z, mm), or null. */
export function towardAt(gestures: readonly Gesture[] | undefined, t: number): [number, number] | null {
  const toward = gestureNow(gestures, t)?.toward;
  return toward ? [toward[0], toward[1]] : null;
}

/** How long a one-hand gesture's recorded hand still names the arm after its end, µs: past a wave's own return
 *  (wave-blend.ts, 2 s) and a gesture's crossfade back to rest, so the arm that lowers is the arm that rose. */
export const HAND_RETURN = 2_500_000;
/** #6028: the hand the world recorded for the newest begun one-hand gesture (ONE_HAND_GESTURES), while it plays and
 *  returns. Other moves (a look or a nod over a wave, a point on its own arm) leave it as it is. Null when that gesture
 *  names two hands or none, or there is none (drawn as it always was). */
export function gestureHandAt(gestures: readonly Gesture[] | undefined, t: number): 'left' | 'right' | null {
  let g: Gesture | undefined;
  for (const candidate of gestures ?? []) if (candidate.start <= t && candidate.activity && ONE_HAND_GESTURES.has(candidate.activity)) g = candidate;
  return g?.hand && t < g.end + HAND_RETURN ? g.hand : null;
}

/** The activity of the gesture playing at world time t, or null (none, or a hand hold). */
export function gestureAt(gestures: readonly Gesture[] | undefined, t: number): string | null {
  return gestureNow(gestures, t)?.activity ?? null;
}

/** How late a take may record that a gesture ended, µs: at the start of the next of the live page's half-second windows. */
const SAMPLE_LATE = 500_000;
/** Keep only the recorded free-hand recovery after an early run end; never extend the activity itself. */
export function pressAt(gestures: readonly Gesture[] | undefined, t: number): FormPress[] | null {
  const out: FormPress[] = [];
  const latest = (gestures ?? []).filter(g=>g.start<=t).at(-1);
  for (const g of gestures ?? []) {
    const p = g.press; if (!p || g.start > t) continue;
    const cut = g.end < p.end ? g.end : undefined;
    // Retain a zero-weight normal endpoint through the renderer's 0.3s generic fade window, which opens where the take
    // records the native end (SAMPLE_LATE): let go inside it, the hand is drawn out again by the generic pose (#8653).
    // This is metadata only: gestureAt still ends at the native end.
    const end = cut === undefined ? p.end + 300_000 + SAMPLE_LATE : cut + Math.max(300_000,p.end-p.contact);
    if (t < end) out.push({ ...p, current:g===latest, ...(cut === undefined ? {} : { cut }) });
  }
  return out.length ? out : null;
}
