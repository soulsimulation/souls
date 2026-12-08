// #6356 A3: the world shell with a God Mode panel whose import rejects. The root boundary (boot-boundary.tsx, index.html's
// stopped card) must not be reached: the world keeps drawing and the panel's own boundary holds the failure.
import test from 'node:test'; import assert from 'node:assert/strict';
import { registerHooks } from 'node:module';
import { Suspense, act, type ReactNode } from 'react';

// The panel's chunk is gone (a flaky connection, or a release since the page was opened): every import of it rejects.
let godLoads = 0;
registerHooks({ resolve(specifier, context, next) {
  if (specifier === '../GodPanel.tsx' && context.parentURL?.endsWith('/god-ui/god-panel-part.tsx')) {
    godLoads++; throw new TypeError('Failed to fetch dynamically imported module: GodPanel.js');
  }
  return next(specifier, context);
} });

/** Just enough of a DOM for react-dom/client to mount, commit and unmount a few elements. */
class Node_ {
  childNodes: Node_[] = []; parentNode: Node_ | null = null; attributes: Record<string, string> = {}; style: Record<string, string> = {};
  nodeValue: string | null = null;
  constructor(readonly nodeType: number, readonly nodeName: string, readonly ownerDocument: unknown) {}
  get tagName() { return this.nodeName; } get namespaceURI() { return 'http://www.w3.org/1999/xhtml'; }
  get firstChild() { return this.childNodes[0] ?? null; }
  get textContent(): string { return this.nodeValue ?? this.childNodes.map((c) => c.textContent).join(''); }
  set textContent(v: string) { this.childNodes = []; if (v) this.appendChild(Object.assign(new Node_(3, '#text', this.ownerDocument), { nodeValue: v })); }
  appendChild(c: Node_) { c.parentNode?.removeChild(c); this.childNodes.push(c); c.parentNode = this; return c; }
  insertBefore(c: Node_, before: Node_ | null) { c.parentNode?.removeChild(c); const i = before ? this.childNodes.indexOf(before) : -1; if (i < 0) this.childNodes.push(c); else this.childNodes.splice(i, 0, c); c.parentNode = this; return c; }
  removeChild(c: Node_) { this.childNodes = this.childNodes.filter((x) => x !== c); c.parentNode = null; return c; }
  setAttribute(k: string, v: string) { this.attributes[k] = String(v); } removeAttribute(k: string) { delete this.attributes[k]; }
  getAttribute(k: string) { return this.attributes[k] ?? null; } hasAttribute(k: string) { return k in this.attributes; }
  addEventListener() {} removeEventListener() {}
  getRootNode() { return this.ownerDocument; }
  /** Its text and the data-part-failed attributes in it, for the assertions. */
  find(attr: string): Node_[] { return [...(attr in this.attributes ? [this] : []), ...this.childNodes.flatMap((c) => c.find(attr))]; }
}
function installDom() {
  const g = globalThis as Record<string, unknown>;
  const doc: Record<string, unknown> = { activeElement: null, addEventListener() {}, removeEventListener() {} };
  Object.assign(doc, {
    createElement: (t: string) => new Node_(1, t.toUpperCase(), doc),
    createTextNode: (t: string) => Object.assign(new Node_(3, '#text', doc), { nodeValue: t }),
    defaultView: g,
  });
  g.document = doc; g.window = g; g.HTMLIFrameElement ??= class {}; g.IS_REACT_ACT_ENVIRONMENT = true;
  return (doc.createElement as (t: string) => Node_)('div');
}

test('A3: a God Mode panel whose import rejects stays in its own boundary; the world shell draws on', async () => {
  const container = installDom();
  const { createRoot } = await import('react-dom/client');
  const { BootBoundary } = await import('../src/boot-boundary.tsx');
  const { GodPanel } = await import('../src/god-ui/god-panel-part.tsx');
  const { openGod, closeGod } = await import('../src/god-ui/god-store.ts');
  let rootFailed = 0;
  (globalThis as { __soulsBoot?: unknown }).__soulsBoot = { started() {}, fail() { rootFailed++; } };
  const errors: unknown[] = [], logged = console.error;
  console.error = (...a: unknown[]) => { errors.push(a); };   // React logs the caught error; that is expected here
  const World = ({ children }: { children: ReactNode }) => <main data-world="drawing">world{children}</main>;
  const root = createRoot(container as unknown as Element);
  try {
    // LiveWorld.tsx mounts the panel this way for every visitor once the arrival card has gone
    await act(async () => { root.render(<BootBoundary><World><Suspense fallback={null}><GodPanel flagMode={false} onFlagMode={() => {}} entitiesAt={() => []} soulName={() => null} /></Suspense></World></BootBoundary>); });
    await act(async () => { await new Promise((r) => setTimeout(r, 1500)); });   // the one retry (retry-import.ts RETRY_MS)
    assert.equal(rootFailed, 0, 'the root boundary (the stopped card) is not reached');
    assert.equal(godLoads, 2, 'the import is tried once more before it counts as failed');
    assert.equal(container.find('data-world').length, 1, 'the world shell still draws');
    assert.equal(container.find('data-part-failed').length, 0, 'nothing shows while God Mode is not asked for');
    await act(async () => { openGod(); });
    const retry = container.find('data-part-failed');
    assert.equal(retry.length, 1, 'asked for, God Mode shows one quiet retry in its place');
    assert.equal(retry[0]!.textContent, 'God Mode did not load · Try again');
    assert.equal(container.find('data-world').length, 1);
  } finally {
    await act(async () => { closeGod(); root.unmount(); });
    console.error = logged;
  }
});

test('A1: a part that throws while drawing shows one quiet retry in its place, and the retry draws it again', async () => {
  const container = installDom();
  const { createRoot } = await import('react-dom/client');
  const { BootBoundary } = await import('../src/boot-boundary.tsx');
  const { lazyPart } = await import('../src/optional-part.tsx');
  let rootFailed = 0, broken = true;
  (globalThis as { __soulsBoot?: unknown }).__soulsBoot = { started() {}, fail() { rootFailed++; } };
  const Day = lazyPart('Day', async () => function Day() { if (broken) throw new Error('drawing failed'); return <p data-day="1">day</p>; });
  const logged = console.error; console.error = () => {};
  const root = createRoot(container as unknown as Element);
  try {
    await act(async () => { root.render(<BootBoundary><main data-world="drawing"><Suspense fallback={null}><Day /></Suspense></main></BootBoundary>); });
    assert.equal(rootFailed, 0);
    assert.equal(container.find('data-world').length, 1);
    const [retry] = container.find('data-part-failed');
    assert.equal(retry?.textContent, 'Day did not load · Try again');
    broken = false;
    const props = Object.entries(retry!).find(([k]) => k.startsWith('__reactProps'))?.[1] as { onClick(): void };
    await act(async () => { props.onClick(); });
    await act(async () => { await new Promise((r) => setTimeout(r, 0)); });
    assert.equal(container.find('data-part-failed').length, 0);
    assert.equal(container.find('data-day').length, 1, 'the retry draws the part');
  } finally {
    await act(async () => { root.unmount(); });
    console.error = logged;
  }
});
