// #6303: a returning owner's God button is in the page's first draw (not after the sign-in and the world's answer), and
// a click on God mounts the panel at once (not after the arrival card).
import test from 'node:test';
import assert from 'node:assert/strict';
import { renderToStaticMarkup } from 'react-dom/server';

const store = new Map<string, string>();
const storage = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => { store.set(k, v); }, removeItem: (k: string) => { store.delete(k); } };
Object.assign(globalThis, { localStorage: storage, sessionStorage: storage,
  location: { origin: 'https://soul.example', pathname: '/w/hamlet/', search: '', hash: '', href: 'https://soul.example/w/hamlet/' } });
const { GodButton } = await import('./GodButton.tsx');
const { godHint, hintAfter, hintedOwner, godPanelNow } = await import('./god-early.ts');
const { publishSession } = await import('../auth-session.ts');

const session = (s: { ready: boolean; authed: boolean; scope?: string | null; label?: string | null }) =>
  publishSession({ mode: 'clerk', label: null, getToken: async () => null, login: () => {}, logout: () => {}, ...s });
const draw = () => renderToStaticMarkup(<GodButton />);

test('a returning owner\'s God button is drawn with the page, before the sign-in or the world answers', () => {
  store.set('sim.godHint:hamlet', 'acct_god');
  session({ ready: false, authed: false });
  assert.match(draw(), /data-god-open="owner"/, 'drawn while the sign-in loads');
  session({ ready: true, authed: true, scope: 'acct_god' });
  assert.match(draw(), /data-god-open="owner"/, 'drawn for the hint\'s own account before the world answers');
});

test('the hint draws nothing for a page known to be signed out or signed in as someone else, or with no hint', () => {
  store.set('sim.godHint:hamlet', 'acct_god');
  session({ ready: true, authed: false });
  assert.equal(draw(), '');
  session({ ready: true, authed: true, scope: 'acct_visitor' });
  assert.equal(draw(), '');
  store.clear();
  session({ ready: false, authed: false });
  assert.equal(draw(), '', 'a first visit waits for the world\'s answer, as before');
});

test('the world\'s answer keeps or drops the hint only for a signed-in page', () => {
  const god = { ready: true, authed: true, scope: 'acct_god', label: null };
  assert.equal(hintAfter(true, god, null), 'acct_god');
  assert.equal(hintAfter(false, god, 'acct_god'), null, 'no longer god: dropped');
  assert.equal(hintAfter(false, { ready: false, authed: false, label: null }, 'acct_god'), 'acct_god', 'an anonymous read while signing in says nothing');
  assert.equal(hintedOwner(null, god), false);
  assert.equal(godHint(), null);
});

test('God opened before the arrival card is gone mounts the panel at once, on a new world', () => {
  assert.equal(godPanelNow({ newWorld: true, entityWorld: false, afterCard: false, open: true }), true);
  assert.equal(godPanelNow({ newWorld: true, entityWorld: true, afterCard: false, open: false }), false, 'unopened, it still waits for the card');
  assert.equal(godPanelNow({ newWorld: true, entityWorld: true, afterCard: true, open: false }), true);
  assert.equal(godPanelNow({ newWorld: false, entityWorld: false, afterCard: false, open: true }), false, 'an old world has no God panel');
});
