// Camera C08 (#5348): the new camera's ear on the live stream. The new Follow is the default (C13, #5353; `?camera=new`
// still works): the stream reader's snapshot and parts are also handed to the camera (world-facts.ts and the space map
// read them); with `?camera=old` (the old Follow) this is one check when the reader starts. Messages that come before the camera's own chunk has loaded are kept for it.
type StreamMsg = { t: string; s?: unknown; p?: unknown };

export const newCamera = (): boolean => typeof location !== 'undefined' && new URLSearchParams(location.search).get('camera') !== 'old';
/** C21 (#5361): Broadcast on the planner, with the new camera. The default since #5708, after the owner had looked;
 *  `?broadcast=old` (or `?camera=old`) keeps the old Broadcast for one release. */
export const newBroadcast = (): boolean => newCamera() && new URLSearchParams(location.search).get('broadcast') !== 'old';
/** #6506: `?director=stories` (off by default): Broadcast's director offers what Souls do together first and keeps
 *  their shots at 75 to 85% of the air time. Off until the planner films a story with its moving and close shots (#6507). */
export const storiesFirst = (): boolean => typeof location !== 'undefined' && new URLSearchParams(location.search).get('director') === 'stories';
/** `?camera-log=1` with `?camera=old` (C12): the camera log takes the stream itself, to read riding and rooms
 *  from the world's tree on the old camera too (log.ts). With the new camera the log reads the new Follow's tree. */
export const logTakesStream = (): boolean => typeof location !== 'undefined' && !newCamera() && new URLSearchParams(location.search).get('camera-log') === '1';

let waiting: StreamMsg[] = [];
let sink: ((m: StreamMsg, fresh: boolean) => void) | null = null;
let fresh = false;

/** Listens to a stream reader beside the page's own listeners (use-v2-souls.ts); returns the reader. */
export function watchCameraStream<W extends { addEventListener(type: 'message', f: (e: MessageEvent) => void): void }>(reader: W): W {
  if (!newCamera() && !logTakesStream()) return reader;
  waiting = []; fresh = true; // a new reader starts from its own snapshot
  reader.addEventListener('message', (e) => {
    const m = e.data as StreamMsg | null;
    // (a pointer only when it carries courses' places: a still world writes no part, yet its rides go on, C10)
    if (m?.t !== 'snapshot' && m?.t !== 'part' && !(m?.t === 'pointer' && (m.p as { courses?: unknown } | undefined)?.courses)) return;
    if (sink) { sink(m, fresh); fresh = false; } else waiting.push(m);
  });
  return reader;
}

/** The camera takes the stream: what was kept so far, then each message as it comes. `fresh` marks a new reader's first. */
export function takeCameraStream(f: (m: StreamMsg, fresh: boolean) => void): void {
  sink = f;
  for (const m of waiting) { f(m, fresh); fresh = false; }
  waiting = [];
}
