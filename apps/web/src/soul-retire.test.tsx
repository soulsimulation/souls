// #8081: the owner's Retire on a world that cannot be reached: the directory's answer decides, not the world's.
import test, { mock } from 'node:test';
import assert from 'node:assert/strict';
import { act } from 'react';

/** A small DOM for real React mounting and click handlers, as god-ui/launcher-home-intent.test.tsx uses. */
class Node_ {
  childNodes: Node_[] = []; parentNode: Node_ | null = null; attributes: Record<string, string> = {}; style: Record<string, string> = {}; nodeValue: string | null = null;
  readonly nodeType: number; readonly nodeName: string; readonly ownerDocument: unknown;
  constructor(nodeType: number, nodeName: string, ownerDocument: unknown) { this.nodeType = nodeType; this.nodeName = nodeName; this.ownerDocument = ownerDocument; }
  get tagName() { return this.nodeName; } get namespaceURI() { return 'http://www.w3.org/1999/xhtml'; }
  get firstChild() { return this.childNodes[0] ?? null; }
  get textContent(): string { return this.nodeValue ?? this.childNodes.map(c => c.textContent).join(''); }
  set textContent(value: string) { this.childNodes = []; if (value) this.appendChild(Object.assign(new Node_(3, '#text', this.ownerDocument), { nodeValue: value })); }
  appendChild(child: Node_) { child.parentNode?.removeChild(child); this.childNodes.push(child); child.parentNode = this; return child; }
  insertBefore(child: Node_, before: Node_ | null) { child.parentNode?.removeChild(child); const i = before ? this.childNodes.indexOf(before) : -1; if (i < 0) this.childNodes.push(child); else this.childNodes.splice(i, 0, child); child.parentNode = this; return child; }
  removeChild(child: Node_) { this.childNodes = this.childNodes.filter(c => c !== child); child.parentNode = null; return child; }
  setAttribute(key: string, value: string) { this.attributes[key] = String(value); } removeAttribute(key: string) { delete this.attributes[key]; }
  getAttribute(key: string) { return this.attributes[key] ?? null; } hasAttribute(key: string) { return key in this.attributes; }
  addEventListener() {} removeEventListener() {} focus() {} select() {} getRootNode() { return this.ownerDocument; }
  buttons(): Node_[] { return [...(this.nodeName === 'BUTTON' ? [this] : []), ...this.childNodes.flatMap(c => c.buttons())]; }
}
const g = globalThis as Record<string, unknown>, page = new EventTarget();
const doc: Record<string, unknown> = { activeElement: null, visibilityState: 'visible', hidden: false, addEventListener() {}, removeEventListener() {} };
const create = (name: string) => new Node_(1, name.toUpperCase(), doc);
Object.assign(doc, { createElement: create, createElementNS: (_ns: string, name: string) => create(name), defaultView: g,
  createTextNode: (text: string) => Object.assign(new Node_(3, '#text', doc), { nodeValue: text }) });
Object.assign(g, { document: doc, window: g, HTMLIFrameElement: class {}, IS_REACT_ACT_ENVIRONMENT: true, location: new URL('http://localhost:5960/w/eden/'), confirm: () => true,
  addEventListener: page.addEventListener.bind(page), removeEventListener: page.removeEventListener.bind(page), dispatchEvent: page.dispatchEvent.bind(page),
  // the world is stopped: a socket to its gateway never opens
  WebSocket: class { readyState = 0; send() {} close() {} },
  __simConfig: { v2Stream: '/s/w/x-0/views/a/b/', v2Gateway: '/v2/ws', v2Directory: '/' } });
const { publishSession } = await import('./auth-session.ts');
const { createRoot } = await import('react-dom/client');
const { SoulFocus } = await import('./SoulFocus.tsx');
const { SoulAccount } = await import('./SoulAccount.tsx');
const { soulIdOf } = await import('./v2-engine/bridge.ts');
const grant = `soul-${'ab'.repeat(16)}-1`, id = soulIdOf(grant);

/** The owner's page on a stopped world: the Soul's card and the account panel, over a stand-in directory. */
async function ownersPage(retireAnswer: () => Response) {
  const saved = globalThis.fetch;
  let retired = false;
  globalThis.fetch = async (input) => {
    const path = new URL(String(input), 'http://localhost:5960').pathname;
    if (path === '/v1/account/souls') return Response.json({ souls: retired ? [] : [{ soul: grant, world: 'eden', name: 'Fern' }] });
    // as directoryd answers: the account's grants, a retired Soul's too
    if (path === '/v1/account/view-token') return Response.json({ token: 'synthetic', expires: Math.floor(Date.now() / 1000) + 300, owned: [{ grant, follow: null }] });
    if (path === '/v1/account/souls/retire') {
      if (retired) return Response.json({ refused: 'soul-retired' }, { status: 400 });
      const r = retireAnswer(); retired = r.status === 200; return r;
    }
    return Response.json({ refused: 'world-unreachable' }, { status: 503 });
  };
  const session = { mode: 'clerk' as const, ready: true, authed: true, scope: 'acct_a', label: 'Owner', getToken: async () => 'synthetic', login() {}, logout() {} };
  publishSession(session);
  const auth = { ...session, debug: { accountIdentity: 'acct_a', privyUserId: null, wallet: null, linked: [] } };
  // the stopped world's last picture still holds the body: nothing says it left
  const soul = { id, entityId: 'h_1', name: 'Fern', description: '', doing: '', energy: 'fine' };
  const sim = { me: null, edge: [], conn: { welcome: { worldId: 'eden', epoch: 'v2' }, replica: { souls: new Map([[id, soul]]), entities: {}, tick: 0 } } };
  const api = async () => ({ status: 503, data: {} });
  const box = create('div'), root = createRoot(box as unknown as Element);
  const settle = () => act(async () => { for (let i = 0; i < 10; i++) await new Promise(r => setTimeout(r, 2)); });
  const shared = { sim, api, auth } as never as Parameters<typeof SoulFocus>[0];
  const show = async (selected: string | null) => { await act(async () => { root.render(<><SoulFocus {...shared} selected={selected} select={() => {}} manage={() => {}} /><SoulAccount {...shared} pairCode={null} clearPair={() => {}} /></>); }); await settle(); };
  await show(id);
  const button = (name: string) => box.buttons().find(b => b.textContent === name);
  const press = async (name: string) => {
    const b = button(name); assert.ok(b, `${name} is offered: ${box.textContent}`);
    const props = Object.entries(b).find(([key]) => key.startsWith('__reactProps'))![1] as { onClick(): void };
    await act(async () => { props.onClick(); }); await settle();
  };
  return { show, button, press, text: () => box.textContent, close: async () => { await act(async () => { root.unmount(); }); globalThis.fetch = saved; } };
}

test('a 200 from the retire route reads as retired on a world that cannot be reached, also when the card is opened again', async () => {
  const page = await ownersPage(() => Response.json({ ok: true, soul: grant }));
  try {
    assert.ok(page.button('Retire Fern'), 'the account panel lists it');
    await page.press('Retire'); await page.press('Retire for good');
    assert.match(page.text(), /Fern is retired and has left for good\./);
    assert.doesNotMatch(page.text(), /Not retired/);
    assert.equal(page.button('Retire Fern'), undefined, 'it left the account panel\'s list');
    // its body is still in the stopped world's picture, so its card can be opened again
    await page.show(null); await page.show(id);
    await page.press('Retire'); await page.press('Retire for good');
    assert.match(page.text(), /Fern is retired and has left for good\./);
    assert.doesNotMatch(page.text(), /Not retired/);
  } finally { await page.close(); }
});

test('a refused retire still says so, on the card and in the account panel', async () => {
  const page = await ownersPage(() => Response.json({ refused: 'store' }, { status: 500 }));
  try {
    await page.press('Retire'); await page.press('Retire for good');
    assert.match(page.text(), /Not retired\. Try again in a moment\./);
    await page.press('Retire Fern');
    assert.match(page.text(), /Not retired\. You can try again\./);
    assert.ok(page.button('Retire Fern'), 'it stays on the list');
  } finally { await page.close(); }
});

test('#8060: while the directory cannot be asked, the owned list is the last this account was given, never another\'s, and it is asked again', async () => {
  const { useV2OwnedSouls } = await import('./v2-engine/owner-mailbox.ts');
  const { notifyAccountChanged } = await import('./account-refresh.ts');
  const saved = globalThis.fetch;
  let up = true, owned = [{ grant, follow: null }], asks = 0;
  globalThis.fetch = async (input) => {
    if (!new URL(String(input), 'http://localhost:5960').pathname.endsWith('/view-token')) return Response.json({}, { status: 503 });
    asks++;
    return up ? Response.json({ token: 'synthetic', expires: Math.floor(Date.now() / 1000) + 300, owned }) : Response.json({}, { status: 503 });
  };
  mock.timers.enable({ apis: ['setTimeout', 'Date'], now: 1_900_000_000_000 });
  const sign = (scope: string) => publishSession({ mode: 'clerk', ready: true, authed: true, scope, label: scope, getToken: async () => `of-${scope}`, login() {}, logout() {} });
  const Owned = () => <p>{useV2OwnedSouls().join(',')}</p>;
  const settle = () => act(async () => { for (let i = 0; i < 12; i++) await new Promise((ok) => setImmediate(ok)); });
  const pass = async (ms: number) => { await act(async () => mock.timers.tick(ms)); await settle(); };
  sign('acct_one');
  const box = create('div'), root = createRoot(box as unknown as Element);
  try {
    await act(async () => root.render(<Owned />)); await settle();
    assert.equal(box.textContent, id);
    // the directory goes: the list stands, also for a new sign-in of the same account
    up = false; await pass(20_000);
    await act(async () => notifyAccountChanged()); await settle();
    assert.equal(box.textContent, id, 'the last list');
    await act(async () => sign('acct_one')); await settle();
    assert.equal(box.textContent, id, 'the same account, signed in again');
    // asked again after 1 s, 2 s, 4 s
    let was = asks;
    await pass(999); assert.equal(asks, was); await pass(1); assert.equal(asks, was + 1);
    await pass(1999); assert.equal(asks, was + 1); await pass(1); assert.equal(asks, was + 2);
    // another account never sees it
    await act(async () => sign('acct_two'));
    assert.equal(box.textContent, '', 'at once');
    await settle(); await pass(1000);
    assert.equal(box.textContent, '', 'nor after a failure');
    // the directory is back: that account's own list comes with no click; owning nothing is an answer, not asked again
    up = true; owned = []; await pass(2000);
    was = asks; await pass(120_000);
    assert.equal(box.textContent, ''); assert.equal(asks, was);
    owned = [{ grant, follow: null }]; await act(async () => sign('acct_one')); await settle();
    assert.equal(box.textContent, id);
  } finally { await act(async () => root.unmount()); mock.timers.reset(); globalThis.fetch = saved; }
});
