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
const { godHint, hintAfter, hintedOwner, godPanelNow, keepGodHintFor, keepMakersHint, keepGodGrant, keptGodGrant, dropGodHint, forgetGodGrant, asksExchangeFirst } = await import('./god-early.ts');
const { OwnerGod } = await import('./GodModal.tsx');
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

// #6461: the browser that makes a world keeps the answer then, so the new world's first page draws God at once.
test('a world\'s maker has the God button from the first paint: the kept hint draws while signing in, for that account only', () => {
  store.clear();
  keepGodHintFor('hamlet', 'acct_god');
  assert.equal(store.get('sim.godHint:hamlet'), 'acct_god');
  session({ ready: false, authed: false });
  assert.match(draw(), /data-god-open="owner"/, 'drawn while the sign-in loads');
  session({ ready: true, authed: true, scope: 'acct_god' });
  assert.match(draw(), /data-god-open="owner"/, 'drawn for the maker\'s account');
  session({ ready: true, authed: true, scope: 'acct_visitor' });
  assert.equal(draw(), '', 'another account: nothing');
  store.clear();
});

test('a successful create keeps the hint under the new world\'s key, as the world\'s page will name its maker', async () => {
  store.clear();
  const asked: string[] = [];
  globalThis.fetch = (async (u: string, init?: RequestInit) => { asked.push(`${u} ${(init?.headers as Record<string, string>).authorization}`);
    return new Response(JSON.stringify({ accountId: 'acct_maker', issuer: 'i', subject: 's' }), { status: 200 }); }) as typeof fetch;
  await keepMakersHint('/w/willow-hollow/?new=1', { mode: 'clerk', headers: { authorization: 'Bearer tok' } });
  assert.equal(store.get('sim.godHint:willow-hollow'), 'acct_maker', 'a provider sign-in: the account the world\'s sign-in check answers');
  assert.deepEqual(asked, ['/w/willow-hollow/v1/account/session Bearer tok']);
  await keepMakersHint('/w/dev-world/?dev=1&new=1', { mode: 'dev', creator: 'kim', headers: { authorization: 'Bearer dev:kim' } });
  assert.equal(store.get('sim.godHint:dev-world'), 'dev:kim', 'a local sign-in: the name the world page signs in under');
  globalThis.fetch = (async () => new Response('{}', { status: 401 })) as typeof fetch;
  await keepMakersHint('/w/no-account/?new=1', { mode: 'clerk', headers: { authorization: 'Bearer tok' } });
  await keepMakersHint('/w/signed-out/?new=1', { mode: 'clerk', headers: {} });
  await keepMakersHint('/w/no-name/?dev=1&new=1', { mode: 'dev', headers: {} });
  await keepMakersHint('https://elsewhere.example/w/away/', { mode: 'dev', creator: 'kim', headers: {} });
  assert.deepEqual([...store.keys()].sort(), ['sim.godHint:dev-world', 'sim.godHint:willow-hollow'], 'an account not known, or another origin: nothing written');
  store.clear();
});

test('#7516: God opened before the world answers shows God Mode at once: the kept line for the hint\'s own account, and that it is checking', () => {
  const GRANT = `creator-${'cd'.repeat(16)}-1`;
  keepGodGrant('acct_god', GRANT);
  assert.equal(keptGodGrant('acct_god'), GRANT);
  assert.equal(keptGodGrant('acct_other'), null, 'another account\'s line is never shown');
  assert.equal(keptGodGrant(null), null);
  const early = renderToStaticMarkup(<OwnerGod loading connectUrl="https://soul.example/w/hamlet/creator.md" grant={keptGodGrant('acct_god')} paired={false} tools={null} forsake={null} />);
  assert.match(early, /data-god-loading="1"/);
  assert.match(early, new RegExp(`data-connect-line="[^"]*--creator ${GRANT}`), 'the line to copy, at once');
  assert.match(early, /data-gateway-state="checking"/, 'not "Not connected": the world has not said yet');
  assert.doesNotMatch(early, /data-forsake-open|data-god-tools/, 'nothing that needs the world\'s answer');
  const first = renderToStaticMarkup(<OwnerGod loading connectUrl={null} grant={null} paired={false} tools={null} forsake={null} />);
  assert.match(first, /data-god-loading="1"[^>]*>Loading God Mode/, 'no line kept yet: what is loading, in place');
  assert.doesNotMatch(early, /gm-connect-dot|Connect your agent/, 'a neutral heading while it checks');
  assert.match(early, /Your agent\u2019s line/);
  dropGodHint();
  assert.equal(keptGodGrant('acct_god'), null, 'dropped with the hint');
  keepGodGrant('acct_god', GRANT);
  forgetGodGrant();
  assert.equal(keptGodGrant('acct_god'), null, 'dropped on sign-out');
});

test('#7516 review: another account gets no kept line, and the exchange is asked first only for the hint\'s own account', () => {
  const GRANT = `creator-${'ef'.repeat(16)}-2`;
  keepGodGrant('acct_god', GRANT);
  const other = keptGodGrant('acct_other');
  assert.equal(other, null);
  const shown = renderToStaticMarkup(<OwnerGod loading connectUrl={other ? 'https://soul.example/w/hamlet/creator.md' : null} grant={other} paired={false} tools={null} forsake={null} />);
  assert.doesNotMatch(shown, /data-connect-line|creator-/, 'nothing of the kept line for another account');
  const signedIn = (scope: string) => ({ ready: true, authed: true, scope, label: null });
  assert.equal(asksExchangeFirst('acct_god', signedIn('acct_god')), true, 'the hint\'s own account: the exchange at once');
  assert.equal(asksExchangeFirst('acct_god', signedIn('acct_other')), false, 'any other account: the directory\'s view first (mayCreate)');
  assert.equal(asksExchangeFirst(null, signedIn('acct_god')), false, 'no hint: the view first');
  assert.equal(asksExchangeFirst('acct_god', { ready: false, authed: false, scope: null, label: null }), false, 'not signed in yet: nothing asked early');
  assert.equal(asksExchangeFirst('acct_god', { ready: true, authed: false, scope: null, label: null }), false, 'signed out');
  dropGodHint();
});
