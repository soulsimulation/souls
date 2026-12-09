// #6356: a part's own chunk (God Mode, sign-in, a camera planner) can fail to load in ordinary life: a flaky phone
// connection, or a page left open across a release whose old hashed chunk is no longer served. Its import is tried once
// more before it counts as failed, then reported through client-errors.ts. optional-part.tsx gives a React part its
// own boundary on top of this.
import { report } from './client-errors.ts';

/** How long a failed import waits before its one retry. */
export const RETRY_MS = 1000;
const reported = new WeakSet<object>();
export const errorText = (e: unknown) => e instanceof Error ? `${e.name}: ${e.message}` : typeof e;
/** A failure retryImport has already reported (a boundary that catches it does not report it again). */
export const importFailure = (e: unknown) => !!e && typeof e === 'object' && reported.has(e);

/** `load()`, tried once more after `wait` ms if it rejects; a second rejection is reported under `name` and rethrown. */
export function retryImport<T>(name: string, load: () => Promise<T>, wait = RETRY_MS): Promise<T> {
  // (the wait holds no process open: a test that made a part without a page ends when it is done)
  return load().catch(() => new Promise<void>((r) => { const t = setTimeout(r, wait) as { unref?: () => void }; t.unref?.(); }).then(load)).catch((e: unknown) => {
    report('js', `${name} did not load: ${errorText(e)}`, name);
    if (e && typeof e === 'object') reported.add(e);
    throw e;
  });
}
