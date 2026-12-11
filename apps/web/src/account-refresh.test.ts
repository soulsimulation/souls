import test from 'node:test';
import assert from 'node:assert/strict';
import { ACCOUNT_REFRESH_KEY, OWNED_CHANGED_EVENT, notifyAccountChanged, watchAccountChanges } from './account-refresh.ts';

test('approval invalidates this window and other windows; return refreshes; cleanup removes listeners', () => {
  const target = new EventTarget(), doc = Object.assign(new EventTarget(), { visibilityState: 'visible' });
  const writes: unknown[] = [];
  Object.assign(target, { document: doc, localStorage: { setItem: (...args: unknown[]) => writes.push(args), removeItem: (...args: unknown[]) => writes.push(args) } });
  let reads = 0;
  const stop = watchAccountChanges(() => reads++, target as Window);
  notifyAccountChanged(target as Window, (target as any).localStorage);
  assert.equal(reads, 1);
  assert.deepEqual(writes, [[ACCOUNT_REFRESH_KEY, 'changed'], [ACCOUNT_REFRESH_KEY]]);
  target.dispatchEvent(Object.assign(new Event('storage'), { key: ACCOUNT_REFRESH_KEY, newValue: 'changed' }));
  target.dispatchEvent(Object.assign(new Event('storage'), { key: ACCOUNT_REFRESH_KEY, newValue: null }));
  target.dispatchEvent(Object.assign(new Event('storage'), { key: 'unrelated', newValue: 'changed' }));
  assert.equal(reads, 2, 'only the invalidation asks for fresh authority');
  target.dispatchEvent(new Event('focus')); target.dispatchEvent(new Event('pageshow'));
  doc.dispatchEvent(new Event('visibilitychange'));
  doc.visibilityState = 'hidden'; doc.dispatchEvent(new Event('visibilitychange'));
  assert.equal(reads, 5);
  stop(); target.dispatchEvent(new Event(OWNED_CHANGED_EVENT)); target.dispatchEvent(new Event('focus'));
  assert.equal(reads, 5);
});

test('disabled browser storage still allows local refresh', () => {
  const target = new EventTarget();
  const storage = { setItem() { throw Error('blocked'); } } as unknown as Storage;
  let reads = 0; target.addEventListener(OWNED_CHANGED_EVENT, () => reads++);
  assert.doesNotThrow(() => notifyAccountChanged(target as Window, storage));
  assert.equal(reads, 1);
});
