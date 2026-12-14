// OWNER-DAY: a "Today" entry asks the world camera to look at where it happened. The timeline lives in the Soul's
// home panel; the camera belongs to the Shell's viewer handle, so this event carries the spot across (as
// follow-soul-request.ts does for a Soul id).
export const LOOK_AT_EVENT = 'sim:look-at';
export type LookAt = { x: number; z: number };

export function requestLookAt(at: LookAt, target: Pick<EventTarget, 'dispatchEvent'> | null = typeof window === 'undefined' ? null : window): boolean {
  if (!target || !Number.isFinite(at.x) || !Number.isFinite(at.z)) return false;
  target.dispatchEvent(new CustomEvent(LOOK_AT_EVENT, { detail: { x: at.x, z: at.z } }));
  return true;
}

/** #8151: God Mode's flights (a fresh build, a ticket's Go there, a flag) go through the world viewer's own camera, which
 *  owns the pivot the gaze turns on: the page's flight moved the eye while the gaze stayed on the old pivot, and over
 *  Broadcast the shot was taken back as it ended. True when a viewer took it; else the caller flies as before. */
export const FLY_TO_EVENT = 'sim:fly-to';
export type FlyTo = { x: number; y: number; z: number; distance: number };
export function requestFlyTo(at: FlyTo, target: Pick<EventTarget, 'dispatchEvent'> | null = typeof window === 'undefined' ? null : window): boolean {
  if (typeof target?.dispatchEvent !== 'function' || ![at.x, at.y, at.z, at.distance].every(Number.isFinite)) return false;
  const detail = { ...at, taken: false };
  target.dispatchEvent(new CustomEvent(FLY_TO_EVENT, { detail }));
  return detail.taken;
}
export function onFlyToRequest(cb: (at: FlyTo) => boolean, target: Pick<EventTarget, 'addEventListener' | 'removeEventListener'> = window): () => void {
  const listener = (e: Event) => { const d = (e as CustomEvent<FlyTo & { taken: boolean }>).detail; if (d && !d.taken) d.taken = cb({ x: d.x, y: d.y, z: d.z, distance: d.distance }); };
  target.addEventListener(FLY_TO_EVENT, listener);
  return () => target.removeEventListener(FLY_TO_EVENT, listener);
}

export function onLookAtRequest(cb: (at: LookAt) => void, target: Pick<EventTarget, 'addEventListener' | 'removeEventListener'> = window): () => void {
  const listener = (e: Event) => { const d = (e as CustomEvent<Partial<LookAt>>).detail; if (d && Number.isFinite(d.x) && Number.isFinite(d.z)) cb({ x: d.x!, z: d.z! }); };
  target.addEventListener(LOOK_AT_EVENT, listener);
  return () => target.removeEventListener(LOOK_AT_EVENT, listener);
}
