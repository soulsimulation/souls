// #8060: God Mode never waits without end to know whether the creator's agent is connected, through the real store
// (`watchInbox`), the creator's box and the panel: the exchange's word lapses, a failed box is made again and watched,
// and "Checking" ends after five seconds.
import test, { mock } from 'node:test';
import assert from 'node:assert/strict';
import { act } from 'react';
import { decode, encode } from 'cborg';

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
  showModal() {} close() {} getBoundingClientRect() { return { left: 0, right: 0, top: 0, bottom: 0 }; }
  buttons(): Node_[] { return [...(this.nodeName === 'BUTTON' ? [this] : []), ...this.childNodes.flatMap(c => c.buttons())]; }
}
const g = globalThis as Record<string, unknown>, page = new EventTarget();
const doc: Record<string, unknown> = { activeElement: null, visibilityState: 'visible', hidden: false, addEventListener() {}, removeEventListener() {} };
const create = (name: string) => new Node_(1, name.toUpperCase(), doc);
Object.assign(doc, { createElement: create, createElementNS: (_ns: string, name: string) => create(name), defaultView: g,
  createTextNode: (text: string) => Object.assign(new Node_(3, '#text', doc), { nodeValue: text }) });
const kept = new Map<string, string>();
const localStorage = { getItem: (k: string) => kept.get(k) ?? null, setItem: (k: string, v: string) => void kept.set(k, v), removeItem: (k: string) => void kept.delete(k) };
/** The gateway's view socket, as the box's socket drives it. */
class Ws {
  static made: Ws[] = [];
  binaryType = ''; readyState = 0; sent: Map<number, unknown>[] = [];
  onopen: (() => void) | null = null; onmessage: ((e: { data: unknown }) => void) | null = null; onclose: (() => void) | null = null; onerror: (() => void) | null = null;
  constructor() { Ws.made.push(this); }
  send(b: Uint8Array) { this.sent.push(decode(b, { useMaps: true }) as Map<number, unknown>); }
  close() { this.readyState = 3; this.onclose?.(); }
  opens() { this.readyState = 1; this.onopen?.(); this.onmessage?.({ data: encode(new Map([[1, 2]])).buffer }); }
  signsIn() { this.onmessage?.({ data: encode(new Map([[4, 'view.started']])).buffer }); }
  says(connected: boolean) { this.onmessage?.({ data: JSON.stringify({ agent: { grant: GRANT, connected, listening: connected } }) }); }
}
Object.assign(g, { document: doc, window: g, localStorage, HTMLIFrameElement: class {}, IS_REACT_ACT_ENVIRONMENT: true, location: new URL('http://localhost:5960/w/eden/'),
  addEventListener: page.addEventListener.bind(page), removeEventListener: page.removeEventListener.bind(page), dispatchEvent: page.dispatchEvent.bind(page), WebSocket: Ws,
  __simConfig: { v2Stream: '/s/w/x-0/views/a/b/', v2Gateway: '/v2/ws', v2Directory: '/' } });
const GRANT = `creator-${'2b'.repeat(16)}-7`;
const { createRoot } = await import('react-dom/client');
const { publishSession } = await import('../auth-session.ts');
const { keepGodHint } = await import('./god-early.ts');
const { v2Creator } = await import('./god-api.ts');
const { godState, watchInbox } = await import('./god-store.ts');
const { CHECKING_MOST_MS } = await import('./god-agent-state.ts');
const { OwnerGod } = await import('./GodModal.tsx');
const { AGENT_NOW_MS } = await import('../v2-engine/creator-socket.ts');
const { BoxSocket } = await import('../v2-engine/owner-mailbox.ts');
/** Each box made: its socket starts while the view token is asked (`BoxSocket.early`), and whether it has made its
 *  WebSocket when a refusal stops it depends on how soon `cborg` loads (CI's Node 22: before; Node 26: after), so the
 *  tests count boxes here, never sockets made. */
const early = mock.method(BoxSocket, 'early');
const boxes = () => early.mock.callCount();

const settle = () => act(async () => { for (let i = 0; i < 12; i++) await new Promise((ok) => setImmediate(ok)); });
/** `ms` pass, a quarter second at a time, what they start settled each time. */
const pass = async (ms: number) => { for (let left = ms; left > 0; left -= 250) { await act(async () => mock.timers.tick(Math.min(250, left))); await settle(); } };
const said = () => { const i = godState().inbox; return i && [i.connected, i.unknown === true, i.early !== undefined]; };

/** A returning owner's page: `exchange` and `view` answer the gateway's exchange and the directory's view token. */
async function owner(account: string, exchange: () => Response, view: () => Response | Promise<Response>) {
  const asked = { exchange: 0, view: 0 }, saved = globalThis.fetch;
  Ws.made = []; early.mock.resetCalls();
  mock.timers.enable({ apis: ['setTimeout', 'setInterval', 'Date'], now: 1_800_000_000_000 });
  globalThis.fetch = async (input) => {
    const path = new URL(String(input)).pathname;
    if (path.endsWith('/creator-token')) { asked.exchange++; return exchange(); }
    if (path.endsWith('/view-token')) { asked.view++; return view(); }
    return Response.json({}, { status: 503 });
  };
  keepGodHint(account);
  publishSession({ mode: 'clerk', ready: true, authed: true, scope: account, label: 'Owner', getToken: async () => `token-${account}`, login() {}, logout() {} } as never);
  const creator = await v2Creator()!;
  return { asked, creator, done: () => { globalThis.fetch = saved; mock.timers.reset(); } };
}
const agentIs = (connected: boolean) => () => Response.json({ token: 't', grant: GRANT, expires_in: 300, agent: { grant: GRANT, connected, listening: connected } });
const viewed = () => Response.json({ token: 'view', expires: Math.floor(Date.now() / 1000) + 300, owned: [{ grant: GRANT, follow: null }] });

for (const [how, view] of [['is refused', () => Response.json({ refused: 'busy' }, { status: 503 })], ['never comes', () => new Promise<Response>(() => {})]] as const) {
  for (const connected of [true, false]) test(`#8060: the exchange said ${connected ? 'connected' : 'not connected'} and the view token ${how}: its word stands ${AGENT_NOW_MS / 1000} s, then the panel does not know`, async () => {
    const o = await owner(`acct_${how.length}${connected}`, agentIs(connected), view), stop = watchInbox();
    try {
      await settle();
      assert.deepEqual(said(), [connected, false, true], 'the exchange\'s word, at once');
      await pass(AGENT_NOW_MS - 1000);
      assert.deepEqual(said(), [connected, false, true], 'it still stands');
      await pass(2000);
      assert.deepEqual(said(), [false, true, false], 'lapsed: not known, neither connected nor not');
      await pass(600_000);
      assert.deepEqual(said(), [false, true, false], 'and it does not come back');
    } finally { stop(); o.done(); }
  });
}

test('#8060: once the word has lapsed and the box has failed, the panel reads every two seconds, not four times a second', async () => {
  const o = await owner('acct_calm', agentIs(false), () => Response.json({}, { status: 503 })), stop = watchInbox();
  try {
    await settle(); await pass(AGENT_NOW_MS + 13_000);
    assert.deepEqual(said(), [false, true, false]); assert.equal(godState().inboxError, true);
    const inbox = o.creator.inbox.bind(o.creator); let reads = 0;
    o.creator.inbox = (text?: string) => { reads++; return inbox(text); };
    await pass(20_000);
    assert.ok(reads >= 9 && reads <= 11, `${reads} reads in 20 s`);
  } finally { stop(); o.done(); }
});

test('#8060: a box made again after a failure is the one watched: its word reaches the panel as it comes, with no poll', async () => {
  let up = false;
  const o = await owner('acct_again', agentIs(false), () => (up ? viewed() : Response.json({}, { status: 503 }))), stop = watchInbox();
  try {
    await settle();
    assert.deepEqual(said(), [false, false, true]);
    assert.equal(o.asked.view, 1); assert.equal(boxes(), 1);
    assert.ok(Ws.made.every((w) => w.readyState === 3), 'the refused box\'s socket, if it began, is closed');
    up = true;
    await pass(13_000);   // the wait, and the closed panel's next poll
    assert.equal(o.asked.view, 2); assert.equal(boxes(), 2, 'the box was made again');
    const ws = Ws.made.at(-1)!;
    assert.equal(ws.readyState, 0, 'the new box\'s own socket');
    ws.opens(); await settle(); ws.signsIn(); await settle();
    assert.deepEqual(said(), [false, false, true], 'the gateway has not said yet');
    ws.says(true); await settle();
    assert.deepEqual(said(), [true, false, false], 'the box\'s own word, at once');
  } finally { stop(); o.done(); }
});

test('#8060: a gateway that answers 503 is not asked again at each read: a failed box waits before it is made again', async () => {
  const o = await owner('acct_503', () => Response.json({ refused: 'creator-authority-unavailable' }, { status: 503 }), viewed);
  try {
    const read = async () => { const r = o.creator.inbox().then(() => 'told', () => 'failed'); await settle(); return r; };
    for (let i = 0; i < 5; i++) assert.equal(await read(), 'failed');
    assert.equal(boxes(), 1, 'five reads, one box');
    const first = o.asked.exchange;
    assert.ok(first <= 2, `five reads, ${first} exchanges`);
    await pass(1000); await read();
    assert.equal(boxes(), 2, 'made again after a second');
    await pass(1000); await read();
    assert.equal(boxes(), 2, 'the next wait is two');
    await pass(1000); await read();
    assert.equal(boxes(), 3);
    assert.ok(o.asked.exchange <= 3 * first);
  } finally { o.done(); }
});

test('#8060: Checking lasts five seconds: then the line, or in words that the world has not answered when there is no line; the world\'s word still decides', async () => {
  const o = await owner('acct_panel', agentIs(true), () => new Promise<Response>(() => {}));
  const box = create('div'), root = createRoot(box as unknown as Element);
  const panel = (over: object) => act(async () => root.render(<OwnerGod key={JSON.stringify(over)} connectUrl="https://soul.example/w/eden/creator.md" grant={GRANT} tools={null} forsake={null} paired={!!godState().inbox?.connected} ownTools {...over} />));
  const CHECKING = /Checking whether your agent is connected\./, LINE = /Give your agent this line:/, LATE = /This world has not answered yet\. Trying again\./;
  let stop = () => {};
  try {
    for (const [over, then] of [[{}, LINE], [{ loading: true }, LATE], [{ connectUrl: null }, LATE]] as const) {
      await panel(over);
      await act(async () => mock.timers.tick(CHECKING_MOST_MS - 1));
      assert.match(box.textContent, CHECKING); assert.doesNotMatch(box.textContent, LINE); assert.doesNotMatch(box.textContent, LATE);
      await act(async () => mock.timers.tick(1));
      assert.match(box.textContent, then); assert.doesNotMatch(box.textContent, CHECKING);
      assert.doesNotMatch(box.textContent, /Not connected|Loading God Mode/);
      assert.equal(LINE.test(box.textContent), then === LINE);
    }
    await panel({}); await act(async () => mock.timers.tick(CHECKING_MOST_MS));
    assert.match(box.textContent, /Not known/);
    stop = watchInbox(); await settle(); await panel({});
    assert.doesNotMatch(box.textContent, LINE, 'connected after all: the command box');
  } finally { stop(); await act(async () => root.unmount()); o.done(); }
});
