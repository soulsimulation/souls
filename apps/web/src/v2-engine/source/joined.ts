// #5239: the joined objects a page that joins a world's stream reads, so it makes a few reads, not one for each part
// and each part's words. The viewers' origin makes them of a generation's own files (v2/tools/origin/origin.mjs):
// `<from>-<to>.parts` and `<from>-<to>.words`, each file as its length (4 bytes, big-endian) and its bytes, in number
// order; a words file that is not there is `ABSENT` and no bytes. Every page asks for the same few: blocks from a fixed
// start, the last one to a cut-off that moves each `STEP` parts, so a cache answers them for all. A name always means
// the same files. The parts after the cut-off are read on their own, as live pages read them.

/** The most parts one object of parts holds, and the most parts' words one object of words does; blocks start at their multiples. */
export const PARTS_MOST = 128, WORDS_MOST = 1024;
/** Objects end at a multiple of this: 4 parts, 2 s of a busy world. */
export const STEP = 4;
/** With fewer parts than this each is read on its own. */
export const LEAST = 8;
/** The length that says a words file is not there. */
export const ABSENT = 0xffffffff;
/** How long nothing more of an object may come before the rest is read another way. */
const STALL_MS = 5000;

export type Joined = { from: number; to: number; kind: 'parts' | 'words' };

/** The objects that hold a generation's parts, and their words, from its first up to the cut-off at or before `newest`. */
export function joinedFor(newest: number): Joined[] {
  if (newest + 1 < LEAST) return [];
  const end = Math.floor((newest + 1) / STEP) * STEP - 1;
  const blocks = (kind: Joined['kind'], most: number) => Array.from({ length: Math.ceil((end + 1) / most) },
    (_, k): Joined => ({ from: k * most, to: Math.min((k + 1) * most - 1, end), kind }));
  return [...blocks('parts', PARTS_MOST), ...blocks('words', WORDS_MOST)];
}

/** Why an object was not read whole: `status` is its answer's (200: its bytes were wrong), undefined when it stalled. */
export class JoinedError extends Error {
  readonly status: number | undefined;
  constructor(why: string, status?: number) { super(why); this.status = status; }
}

/**
 * Reads one object and hands each file's bytes to `each` as they come (`null`: a words file that is not there). Throws
 * a JoinedError when it is refused, ends early or late, says something else than the files asked for, or nothing more
 * of it comes for `stallMs`; what `each` was given before that is whole and right.
 */
export async function readJoined(url: URL | string, j: Joined, each: (n: number, bytes: Uint8Array | null) => void, stallMs = STALL_MS): Promise<void> {
  const stop = new AbortController();
  let reader: ReadableStreamDefaultReader<Uint8Array> | undefined, stalled = false, timer: ReturnType<typeof setTimeout> | undefined;
  const wait = () => {
    clearTimeout(timer);
    timer = setTimeout(() => { stalled = true; stop.abort(); void reader?.cancel().catch(() => {}); }, stallMs);
  };
  wait();
  try {
    const res = await fetch(url, { cache: 'no-store', signal: stop.signal });
    if (!res.ok || !res.body) throw new JoinedError(`joined-status ${res.status}`, res.status);
    reader = res.body.getReader();
    let held: Uint8Array = new Uint8Array(0), n = j.from;
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      wait();
      const next = new Uint8Array(held.length + value.length);
      next.set(held);
      next.set(value, held.length);
      held = next;
      let at = 0;
      while (n <= j.to && held.length - at >= 4) {
        const size = new DataView(held.buffer, held.byteOffset + at, 4).getUint32(0);
        if (size === ABSENT) {
          if (j.kind !== 'words') throw new JoinedError('joined-absent', res.status);
          each(n++, null);
          at += 4;
        } else if (held.length - at - 4 >= size) {
          each(n++, held.slice(at + 4, at + 4 + size));
          at += 4 + size;
        } else break;
      }
      held = held.subarray(at);
      if (n > j.to && held.length) throw new JoinedError('joined-long', res.status);
    }
    if (stalled) throw new JoinedError('joined-stalled');
    if (n <= j.to || held.length) throw new JoinedError('joined-short', res.status);
  } finally {
    clearTimeout(timer);
    void reader?.cancel().catch(() => {});
  }
}
