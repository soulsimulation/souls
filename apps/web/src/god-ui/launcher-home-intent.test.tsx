import test from 'node:test';
import assert from 'node:assert/strict';
import { registerHooks } from 'node:module';
import { act } from 'react';
import { publishSession, type Session } from '../auth-session.ts';

// Keep the mounted homepage and its real creation form; unrelated video and Soul-list effects are inert.
registerHooks({ resolve(specifier, context, next) {
  if (context.parentURL?.endsWith('/LauncherHome.tsx')) {
    if (specifier === './HomeHero.tsx') return { url: 'data:text/javascript,export const HomeHero=()=>null;export const heroWorld=()=>null;', shortCircuit: true };
    if (specifier === './HomeSouls.tsx') return { url: 'data:text/javascript,export const HomeSouls=()=>null;', shortCircuit: true };
  }
  return next(specifier, context);
} });

/** A small DOM for real React mounting, effects and form handlers, as optional-part.test.tsx uses. */
class Element_ {
  childNodes: Element_[] = []; parentNode: Element_ | null = null;
  attributes: Record<string, string> = {}; style: Record<string, string> = {}; nodeValue: string | null = null;
  readonly nodeType: number; readonly nodeName: string; readonly ownerDocument: unknown;
  constructor(nodeType: number, nodeName: string, ownerDocument: unknown) {
    this.nodeType = nodeType; this.nodeName = nodeName; this.ownerDocument = ownerDocument;
  }
  get tagName() { return this.nodeName; } get namespaceURI() { return 'http://www.w3.org/1999/xhtml'; }
  get firstChild() { return this.childNodes[0] ?? null; }
  get textContent(): string { return this.nodeValue ?? this.childNodes.map(c => c.textContent).join(''); }
  set textContent(value: string) { this.childNodes = []; if (value) this.appendChild(Object.assign(new Element_(3, '#text', this.ownerDocument), { nodeValue: value })); }
  appendChild(child: Element_) { child.parentNode?.removeChild(child); this.childNodes.push(child); child.parentNode = this; return child; }
  insertBefore(child: Element_, before: Element_ | null) { child.parentNode?.removeChild(child); const i = before ? this.childNodes.indexOf(before) : -1; if (i < 0) this.childNodes.push(child); else this.childNodes.splice(i, 0, child); child.parentNode = this; return child; }
  removeChild(child: Element_) { this.childNodes = this.childNodes.filter(c => c !== child); child.parentNode = null; return child; }
  setAttribute(key: string, value: string) { this.attributes[key] = String(value); }
  removeAttribute(key: string) { delete this.attributes[key]; }
  getAttribute(key: string) { return this.attributes[key] ?? null; }
  hasAttribute(key: string) { return key in this.attributes; }
  addEventListener() {} removeEventListener() {} focus() {} select() {}
  getRootNode() { return this.ownerDocument; }
  find(attr: string): Element_[] { return [...(attr in this.attributes ? [this] : []), ...this.childNodes.flatMap(c => c.find(attr))]; }
}

function installDom(search = '') {
  const g = globalThis as Record<string, unknown>;
  const doc: Record<string, unknown> = { activeElement: null, addEventListener() {}, removeEventListener() {} };
  const create = (name: string) => new Element_(1, name.toUpperCase(), doc);
  Object.assign(doc, { createElement: create, createElementNS: (_ns: string, name: string) => create(name),
    createTextNode: (text: string) => Object.assign(new Element_(3, '#text', doc), { nodeValue: text }), defaultView: g });
  const address = new URL('https://sim.example/' + search);
  Object.assign(g, { document: doc, window: g, HTMLIFrameElement: class {}, IS_REACT_ACT_ENVIRONMENT: true,
    location: address, history: { replaceState(_state: unknown, _title: string, url: string) { address.href = new URL(url, address).href; } },
    addEventListener() {}, removeEventListener() {} });
  return create('div');
}

function props(node: Element_) {
  return Object.entries(node).find(([key]) => key.startsWith('__reactProps'))?.[1] as { onClick(): void; onSubmit(event: { preventDefault(): void }): Promise<void> };
}

async function mounted({ ready = false, search = '' } = {}) {
  const container = installDom(search);
  let logins = 0;
  const requests: string[] = [];
  const savedFetch = globalThis.fetch;
  globalThis.fetch = async (input, init) => {
    requests.push(`${init?.method ?? 'GET'} ${input}`);
    return new Response(JSON.stringify({ message: 'fixture stops after explicit confirmation' }), { status: 422 });
  };
  const state: Session = { mode: 'clerk', ready, authed: false, label: null, getToken: async () => 'test-token', login() { logins++; }, logout() {} };
  publishSession(state);
  const { createRoot } = await import('react-dom/client');
  const { LauncherHome } = await import('./LauncherHome.tsx');
  const root = createRoot(container as unknown as Element);
  await act(async () => { root.render(<LauncherHome initial={{ contract: 'local-worlds/1', launcher: 'test', worlds: [], templates: [] }} />); });
  return { container, requests, logins: () => logins,
    update: async (next: Partial<Session>) => { Object.assign(state, next); await act(async () => { publishSession({ ...state }); }); },
    click: async (attr: string) => { const node = container.find(attr)[0]; assert.ok(node, `${attr} is present`); await act(async () => { props(node).onClick(); }); },
    submit: async () => { const form = container.find('data-new-world-dialog')[0]; assert.ok(form); await act(async () => { await props(form).onSubmit({ preventDefault() {} }); }); },
    close: async () => { await act(async () => { root.unmount(); }); globalThis.fetch = savedFetch; },
  };
}

test('#7843: New world clicked before readiness opens once sign-in completes in the same mounted page', async () => {
  const page = await mounted();
  try {
    await page.click('data-new-world');
    assert.equal(page.logins(), 1);
    assert.equal(location.search, '?new=1');
    assert.equal(page.container.find('data-new-world-dialog').length, 0);
    await page.update({ ready: true, authed: false });
    assert.equal(page.container.find('data-new-world-dialog').length, 0, 'sign-in is still required');
    await page.update({ authed: true, label: 'Test creator' });
    assert.equal(page.container.find('data-new-world-dialog').length, 1, 'the original intent survives without navigation');
    assert.equal(page.container.find('data-world-name').length, 1, 'the existing form is usable');
    assert.deepEqual(page.requests, [], 'opening the form creates no world');
    await page.submit();
    assert.deepEqual(page.requests, ['POST /__sim/worlds'], 'only explicit form confirmation sends creation');
  } finally { await page.close(); }
});

test('#7843: cancelling the completed sign-in intent does not reopen on later account updates', async () => {
  const page = await mounted();
  try {
    await page.click('data-new-world');
    await page.update({ ready: true, authed: true });
    await page.click('data-cancel');
    assert.equal(location.search, '');
    await page.update({ authed: false });
    await page.update({ authed: true });
    assert.equal(page.container.find('data-new-world-dialog').length, 0);
    assert.deepEqual(page.requests, []);
  } finally { await page.close(); }
});

test('#7843: ordinary sign-in alone never opens a creation form', async () => {
  const page = await mounted({ ready: true });
  try {
    await page.click('data-home-signin');
    await page.update({ authed: true });
    assert.equal(page.logins(), 1);
    assert.equal(location.search, '');
    assert.equal(page.container.find('data-new-world-dialog').length, 0);
    assert.deepEqual(page.requests, []);
  } finally { await page.close(); }
});

test('#7843: a sign-in return with ?new waits for authentication before showing its form', async () => {
  const page = await mounted({ search: '?new=1' });
  try {
    assert.equal(page.container.find('data-new-world-dialog').length, 0);
    await page.update({ ready: true, authed: true });
    assert.equal(page.container.find('data-new-world-dialog').length, 1);
    assert.deepEqual(page.requests, []);
  } finally { await page.close(); }
});
