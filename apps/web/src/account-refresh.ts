import {local} from './browser-storage.ts';
/** An invalidation is only a request to reread the signed-in directory; it carries no identity or authority. */
export const OWNED_CHANGED_EVENT = 'sim:v2-owned-changed';
export const ACCOUNT_REFRESH_KEY = 'sim.account-refresh';
export function notifyAccountChanged(target: Window = window, storage: Storage | null = local()): void {
  target.dispatchEvent(new Event(OWNED_CHANGED_EVENT));
  try {
    // Removing as well makes consecutive approvals observable even within the same millisecond.
    storage?.setItem(ACCOUNT_REFRESH_KEY, 'changed');
    storage?.removeItem(ACCOUNT_REFRESH_KEY);
  } catch { /* Return/focus still refreshes when storage is unavailable. */ }
}
export function watchAccountChanges(refresh: () => void, target: Window = window): () => void {
  const storage = (e: StorageEvent) => { if (e.key === ACCOUNT_REFRESH_KEY && e.newValue === 'changed') refresh(); };
  const visible = () => { if (target.document.visibilityState === 'visible') refresh(); };
  target.addEventListener(OWNED_CHANGED_EVENT, refresh);
  target.addEventListener('storage', storage);
  target.addEventListener('focus', refresh);
  target.addEventListener('pageshow', refresh);
  target.document.addEventListener('visibilitychange', visible);
  return () => {
    target.removeEventListener(OWNED_CHANGED_EVENT, refresh);
    target.removeEventListener('storage', storage);
    target.removeEventListener('focus', refresh);
    target.removeEventListener('pageshow', refresh);
    target.document.removeEventListener('visibilitychange', visible);
  };
}
