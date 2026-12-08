// #6355: with site storage blocked, reading `localStorage` or `sessionStorage` throws; nothing a visitor reaches may.
import test from 'node:test'; import assert from 'node:assert/strict';
import { renderToStaticMarkup } from 'react-dom/server';
import { local, session } from './browser-storage.ts';
import { readHeldSouls, writeHeldSouls } from './owned-souls-hold.ts';
import { readDraft, writeDraft } from './input-draft.ts';
import { keepAccountSouls, keptAccountSouls } from './v2-engine/owner-mailbox.ts';
import { GodPanel } from './GodPanel.tsx';
import { NewWorldDialog } from './god-ui/LauncherHome.tsx';

const NAMES = ['localStorage', 'sessionStorage'] as const;

/** Runs `f` with both stores' getters on globalThis throwing, as a browser that blocks site storage does. */
function blocked<T>(f: () => T): T {
  const g = globalThis as Record<string, unknown>, saved = NAMES.map((n) => Object.getOwnPropertyDescriptor(g, n));
  for (const n of NAMES) Object.defineProperty(g, n, { configurable: true, get() { throw new Error('SecurityError: the operation is insecure'); } });
  try { return f(); } finally { NAMES.forEach((n, i) => { const d = saved[i]; if (d) Object.defineProperty(g, n, d); else delete g[n]; }); }
}

function memoryStore(): Storage {
  const m = new Map<string, string>();
  return { get length() { return m.size; }, clear: () => m.clear(), key: (i: number) => [...m.keys()][i] ?? null, getItem: (k: string) => m.get(k) ?? null, setItem: (k: string, v: string) => { m.set(k, v); }, removeItem: (k: string) => { m.delete(k); } };
}

test('local() and session() are null where reading the store throws, or where there is none', () => {
  blocked(() => { assert.equal(local(), null); assert.equal(session(), null); });
  const g = globalThis as Record<string, unknown>, saved = NAMES.map((n) => Object.getOwnPropertyDescriptor(g, n));
  try {
    for (const n of NAMES) delete g[n];
    assert.equal(local(), null); assert.equal(session(), null);
  } finally { NAMES.forEach((n, i) => { const d = saved[i]; if (d) Object.defineProperty(g, n, d); }); }
});

test('local() and session() return a working store', () => {
  const g = globalThis as Record<string, unknown>, saved = NAMES.map((n) => Object.getOwnPropertyDescriptor(g, n));
  const l = memoryStore(), s = memoryStore();
  Object.defineProperty(g, 'localStorage', { configurable: true, value: l });
  Object.defineProperty(g, 'sessionStorage', { configurable: true, value: s });
  try { assert.equal(local(), l); assert.equal(session(), s); }
  finally { NAMES.forEach((n, i) => { const d = saved[i]; if (d) Object.defineProperty(g, n, d); else delete g[n]; }); }
});

test('A1: the held Souls, a draft and the kept account Souls read and write without a store, storage blocked', () => {
  blocked(() => {
    assert.equal(readHeldSouls('k'), null);
    writeHeldSouls('k', null);
    assert.equal(readDraft('k'), '');
    writeDraft('k', 'hello');
    assert.deepEqual(keptAccountSouls('w', { ready: true, authed: true, label: 'u' }), []);
    keepAccountSouls('w', { ready: true, authed: true, label: 'u' }, []);
  });
});

test('A2: the God Mode panel and the New World dialog render with storage blocked', () => {
  const panel = blocked(() => renderToStaticMarkup(<GodPanel flagMode={false} onFlagMode={() => {}} />));
  assert.equal(typeof panel, 'string');  // it rendered: an empty panel for a visitor with no god session
  const dialog = blocked(() => renderToStaticMarkup(<NewWorldDialog templates={[{ id: 'empty', name: 'Empty', description: '', batches: 0 }]} onClose={() => {}} />));
  assert.match(dialog, /Empty/);
});
