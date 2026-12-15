// A stream's first pointer (#8398). A fresh world listens before its public stream's first flush, so for a short while
// the stream has no pointer, and a page that opens in that gap would show an error until reloaded. The worker asks
// again until a pointer is there: first after 250 ms, then twice as long each time up to 5 s, for as long as it
// takes. Until then it posts nothing, so the page stays in its connecting state.

/** The wait before the second read; each later wait is twice the one before, up to [`FIRST_POINTER_MAX_MS`]. */
export const FIRST_POINTER_MS = 250;
export const FIRST_POINTER_MAX_MS = 5000;

const sleep = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));

/** The pointer's bytes, once `read` gives them; a missing pointer (null) or a failed read is asked again. */
export async function firstPointer(read: () => Promise<Uint8Array | null>, wait: (ms: number) => Promise<void> = sleep): Promise<Uint8Array> {
  for (let ms = FIRST_POINTER_MS; ; ms = Math.min(ms * 2, FIRST_POINTER_MAX_MS)) {
    const bytes = await read().catch(() => null);
    if (bytes) return bytes;
    await wait(ms);
  }
}
