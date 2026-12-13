// #7986: a part's words file holds only the words new to a reader, so one that is lost is not repaired by a later part.
// Playing never waits for it: a file that could not be had is kept here and asked for again, one read at a time and after
// a wait that grows while reads fail (backoffMs, at most 10 s), and its words are handed on when they come.

/** The wait, ms, after `fails` failed reads in a row: a random time within a window that doubles from 250 ms to 10 s. */
const backoffMs = (fails: number): number => Math.random() * Math.min(10_000, 250 * 2 ** (fails - 1));

/** How often a file that is not there (404) is asked for again: a generation that ended takes its files with it. */
const GONE_TRIES = 6;
/** How long to wait between looks while `paused`. */
const PAUSED_MS = 1000;

type Late = { url: URL; tries: number; gone: number };

/** One read of a words file, the body included: its bytes, null when it is not there, undefined when it was not had. */
export const readWords = async (url: URL, limitMs: number): Promise<Uint8Array | null | undefined> => {
  try {
    const res = await fetch(url, { cache: 'no-store', signal: AbortSignal.timeout(limitMs) });
    return res.ok ? new Uint8Array(await res.arrayBuffer()) : res.status === 404 ? null : undefined;
  } catch { return undefined; }
};

export class LateWords {
  private files = new Map<string, Late>();
  private timer: ReturnType<typeof setTimeout> | null = null;
  private reading = false;
  private fails = 0;
  private readonly got: (b: Uint8Array) => void;
  private readonly paused: () => boolean;
  private readonly limitMs: number;
  constructor(got: (b: Uint8Array) => void, limitMs: number, paused: () => boolean = () => false) { this.got = got; this.limitMs = limitMs; this.paused = paused; }
  get size() { return this.files.size; }
  /** Whether reads keep failing: a part then waits for one read of its words, not several. */
  get failing() { return this.fails >= 3; }
  add(url: URL) { if (!this.files.has(url.href)) this.files.set(url.href, { url, tries: 0, gone: 0 }); this.ask(); }
  clear() { this.files.clear(); this.fails = 0; }
  private ask() {
    if (this.timer !== null || this.reading || !this.files.size) return;
    this.timer = setTimeout(() => { this.timer = null; void this.read(); }, this.paused() ? PAUSED_MS : backoffMs(this.fails + 1));
    // unref: under Node (the reader's tests) a read still to be tried never holds the process open; a browser has none
    (this.timer as unknown as { unref?: () => void }).unref?.();
  }
  private async read() {
    // the one asked for least often first, so one that never comes does not hold back the others
    let file: [string, Late] | undefined;
    for (const f of this.files) if (!file || f[1].tries < file[1].tries) file = f;
    if (!file || this.paused()) return this.ask();
    const [name, late] = file;
    this.reading = true;
    let b = await readWords(late.url, this.limitMs);
    this.reading = false;
    if (this.files.get(name) === late) {
      late.tries++;
      if (b) try { this.got(b); } catch { b = undefined; } // not whole: asked for again
      if (b) { this.fails = 0; this.files.delete(name); } else { this.fails++; if (b === null && ++late.gone >= GONE_TRIES) this.files.delete(name); }
    }
    this.ask();
  }
}
