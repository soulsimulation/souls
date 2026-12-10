// Camera C08 (#5348): the new camera's ear on the live stream. The stream reader's snapshot and parts are handed to the
// camera (world-facts.ts and the space map read them): the new Follow's, Broadcast's planner (#5366: always, with
// `?camera=old` too) and, with `?camera=old&camera-log=1`, the camera log. Messages that come before a taker's own
// chunk has loaded are kept for it.
type StreamMsg = { t: string; s?: unknown; p?: unknown };

export const newCamera = (): boolean => typeof location !== 'undefined' && new URLSearchParams(location.search).get('camera') !== 'old';
/** #5389: `?steer=1` (off by default): a drag or a zoom in Follow steers the planner instead of handing the camera to
 *  the old Follow (camera/follow-page.ts `handTakes`). The default once the owner prefers it (#6516). */
export const steerFollow = (): boolean => typeof location !== 'undefined' && new URLSearchParams(location.search).get('steer') === '1';
/** #6506: `?director=stories` (off by default): Broadcast's director offers what Souls do together first and keeps
 *  their shots at 60 to 70% of the air time (the reel reads 60 to 85%, #7069). Off until the planner films a story with its moving and close shots (#6507). */
export const storiesFirst = (): boolean => typeof location !== 'undefined' && new URLSearchParams(location.search).get('director') === 'stories';
/** #6509: Broadcast covers a choice by sequences of scales and moves (camera/broadcast-sequences.ts), the default since
 *  #7010: on the reel it had fewer wides while Souls act, closes and fewer repeats than the timetable, with the stories
 *  and without. `?shots=timetable` films with broadcast-programme.ts's timetable instead. */
export const sequencesOn = (): boolean => typeof location !== 'undefined' && new URLSearchParams(location.search).get('shots') !== 'timetable';
/** `?camera-log=1` with `?camera=old` (C12): the camera log takes the stream itself, to read riding and rooms
 *  from the world's tree on the old camera too (log.ts). With the new camera the log reads the new Follow's tree. */
export const logTakesStream = (): boolean => typeof location !== 'undefined' && !newCamera() && new URLSearchParams(location.search).get('camera-log') === '1';

type Taker = { f: (m: StreamMsg, fresh: boolean) => void; fresh: boolean };
const takers: Taker[] = [];
/** What this reader has said, kept until every taker that may ask has: the camera's world (follow-page.ts, shared by
 *  the new Follow and Broadcast's planner) and, with `logTakesStream()`, the camera log. */
let kept: StreamMsg[] = [];
const askers = () => 1 + (logTakesStream() ? 1 : 0);

/** Listens to a stream reader beside the page's own listeners (use-v2-souls.ts); returns the reader. */
export function watchCameraStream<W extends { addEventListener(type: 'message', f: (e: MessageEvent) => void): void }>(reader: W): W {
  kept = []; for (const t of takers) t.fresh = true; // a new reader starts from its own snapshot
  reader.addEventListener('message', (e) => {
    const m = e.data as StreamMsg | null;
    // (a pointer only when it carries courses' places: a still world writes no part, yet its rides go on, C10)
    if (m?.t !== 'snapshot' && m?.t !== 'part' && !(m?.t === 'pointer' && (m.p as { courses?: unknown } | undefined)?.courses)) return;
    for (const t of takers) { t.f(m, t.fresh); t.fresh = false; }
    if (takers.length < askers()) kept.push(m);
  });
  return reader;
}

/** A taker takes the stream: what was kept so far, then each message as it comes. `fresh` marks a new reader's first. */
export function takeCameraStream(f: (m: StreamMsg, fresh: boolean) => void): void {
  const t: Taker = { f, fresh: true };
  for (const m of kept) { f(m, t.fresh); t.fresh = false; }
  takers.push(t);
  if (takers.length >= askers()) kept = [];
}
