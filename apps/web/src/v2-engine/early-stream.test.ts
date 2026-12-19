// Time to Live: the stream reader the page's first phase starts is handed to the bridge with what it read meanwhile
// (early-stream.ts).
import { after, test } from 'node:test';
import assert from 'node:assert/strict';

// this file's own page address, whatever the suite's loader set (web-loader.mjs: http://fixture.invalid/w/eden/),
// put back when it is done; world-path.ts reads it once, at import, so it is set first
const g = globalThis as { location?: unknown }, suiteLocation = Object.getOwnPropertyDescriptor(g, 'location');
Object.defineProperty(g, 'location', { value: new URL('https://example.invalid/w/eden/'), configurable: true, writable: true });
after(() => { if (suiteLocation) Object.defineProperty(g, 'location', suiteLocation); else delete g.location; });
const { EarlyReader, claimEarlyReader, startEarlyReader, takeEarlyScene, v2Stream } = await import('./early-stream.ts');
/** Leaves no early reader, timer or scene request behind a test, whatever it asserted. */
async function settle() { claimEarlyReader('/s/none/', ''); await takeEarlyScene(); }

/** A stand-in for the reader's worker: what the page posted to it, and a way to post from it. */
class FakeWorker extends EventTarget {
  posted: unknown[] = [];
  terminated = false;
  postMessage(m: unknown) { this.posted.push(m); }
  terminate() { this.terminated = true; }
  say(data: unknown) { this.dispatchEvent(new MessageEvent('message', { data })); }
}
/** One task, after any the reader has queued by now (both are timers of 0 ms, which run in the order they were set):
 *  what it would do wrongly before it may, it has done. No real time is waited for. */
const turn = () => new Promise((r) => setTimeout(r, 0));
/** The runner ends a test whose reader never delivers; no test waits for this time. */
const LIMIT = { timeout: 30_000 };
/** The reader has delivered everything it held, however many tasks and however long that took. */
async function delivered(reader: { pending: number }, t: { signal: AbortSignal }) { while (reader.pending && !t.signal.aborted) await turn(); }
const STREAM = 'https://example.invalid/s/w/x-0/views/a/b/';

test('what the worker posted before the bridge started is delivered first, in order, then what it posts after', LIMIT, async (t) => {
  const worker = new FakeWorker(), reader = new EarlyReader(worker, STREAM, 'https://example.invalid/replica.js');
  assert.deepEqual(worker.posted, [{ stream: STREAM }], 'the stream is asked for at once');
  worker.say({ t: 'pointer', n: 1 }); worker.say({ t: 'snapshot', n: 2 });
  assert.equal(reader.pending, 2);
  // the bridge and its watchers: listeners first (watch), then onmessage, then the start
  const heard: unknown[] = [], got: unknown[] = [];
  reader.addEventListener('message', (e) => heard.push((e as MessageEvent).data));
  reader.onmessage = (e) => got.push(e.data);
  await turn();
  assert.deepEqual(got, [], 'nothing before the bridge starts it');
  reader.postMessage({ stream: STREAM });
  assert.deepEqual(worker.posted, [{ stream: STREAM }], 'the bridge\'s start is not sent to the worker again');
  worker.say({ t: 'part', n: 3 });   // during the replay: after the held ones
  await delivered(reader, t);
  worker.say({ t: 'part', n: 4 });   // after it: straight on
  const order = [{ t: 'pointer', n: 1 }, { t: 'snapshot', n: 2 }, { t: 'part', n: 3 }, { t: 'part', n: 4 }];
  assert.deepEqual(got, order);
  assert.deepEqual(heard, order, 'the watchers hear the same, in the same order');
  reader.postMessage({ other: 1 });
  assert.deepEqual(worker.posted.at(-1), { other: 1 }, 'any other message goes to the worker');
});

test('the bridge has all that was held first; then each held message reaches the listeners, one per task when slow', LIMIT, async (t) => {
  const worker = new FakeWorker(), reader = new EarlyReader(worker, STREAM, 'r');
  worker.say({ n: 1 }); worker.say({ n: 2 });
  const order: string[] = [];
  const busy = () => { const until = performance.now() + 10; while (performance.now() < until); };   // longer than a slice
  const n = (e: Event) => ((e as MessageEvent).data as { n: number }).n;
  // the snapshot costs a watcher hundreds of ms on a phone: a frame the page asked for meanwhile is drawn before the next
  reader.addEventListener('message', (e) => { order.push(`world ${n(e)}`); busy(); if (n(e) === 1) setTimeout(() => order.push('a frame'), 0); });
  reader.addEventListener('message', (e) => { order.push(`parts ${n(e)}`); busy(); if (n(e) === 1) worker.say({ n: 3 }); });
  reader.onmessage = (e) => order.push(`bridge ${n(e)}`);
  reader.postMessage({ stream: STREAM });
  await delivered(reader, t);
  assert.deepEqual(order, ['bridge 1', 'bridge 2', 'world 1', 'a frame', 'parts 1', 'bridge 3', 'world 2', 'parts 2', 'world 3', 'parts 3'],
    'the bridge first, and at once what comes while the watchers catch up; each watcher every message in order');
  assert.equal(reader.pending, 0);
  worker.say({ n: 4 });
  assert.deepEqual(order.slice(-3), ['world 4', 'parts 4', 'bridge 4'], 'after the replay, straight on, as from a worker');
});

test('a worker error held before the start reaches the bridge\'s onerror; a throwing listener stops nothing', LIMIT, async (t) => {
  const worker = new FakeWorker(), reader = new EarlyReader(worker, STREAM, 'r');
  worker.dispatchEvent(Object.assign(new Event('error'), { message: 'boom' }));
  worker.say({ t: 'part', n: 1 });
  const errors: string[] = [], got: unknown[] = [];
  reader.onerror = (e) => errors.push(e.message);
  let first = true;
  reader.onmessage = (e) => { got.push(e.data); if (first) { first = false; throw new Error('a listener failed'); } };
  const thrown: unknown[] = [], g = globalThis as { reportError?: unknown }, saved = g.reportError;
  g.reportError = (e: unknown) => thrown.push(e);
  try {
    worker.say({ t: 'part', n: 2 });
    reader.postMessage({ stream: STREAM });
    await delivered(reader, t);
  } finally { g.reportError = saved; }
  assert.deepEqual(errors, ['boom']);
  assert.deepEqual(got, [{ t: 'part', n: 1 }, { t: 'part', n: 2 }], 'the next message is still delivered');
  assert.equal(thrown.length, 1, 'the failure is still reported');
});

test('terminate stops the worker and drops what was held', async () => {
  const worker = new FakeWorker(), reader = new EarlyReader(worker, STREAM, 'r');
  worker.say({ t: 'part', n: 1 });
  const got: unknown[] = []; reader.onmessage = (e) => got.push(e.data);
  reader.terminate();
  reader.postMessage({ stream: STREAM }); worker.say({ t: 'part', n: 2 });
  await turn();
  assert.equal(worker.terminated, true);
  assert.deepEqual(got, []);
});

test('only a page whose config names a v2 stream starts one; the bridge takes it once, for that stream and replica', async () => {
  const w = globalThis as { window?: unknown; Worker?: unknown; __simConfig?: unknown; fetch?: unknown };
  const saved = { window: w.window, Worker: w.Worker, fetch: w.fetch };
  const scenes: string[] = [];
  w.window = globalThis; w.Worker = FakeWorker;
  w.fetch = async (u: string) => { scenes.push(String(u)); return new Response(JSON.stringify({ renderSceneRef: { rulesVersion: 'v' } })); };
  try {
    w.__simConfig = {};
    assert.equal(startEarlyReader(() => new FakeWorker()), null, 'no stream named: nothing started');
    w.__simConfig = { v2Stream: '/s/w/x-0/views/a/b/', v2Replica: '/w/eden/v2/replica/1/replica.js' };
    assert.equal(v2Stream(), '/s/w/x-0/views/a/b/');
    const made: FakeWorker[] = [], replicas: string[] = [];
    const reader = startEarlyReader((replica) => { replicas.push(replica); const f = new FakeWorker(); made.push(f); return f; });
    assert.ok(reader);
    assert.deepEqual(replicas, ['https://example.invalid/w/eden/v2/replica/1/replica.js']);
    assert.deepEqual(made[0].posted, [{ stream: 'https://example.invalid/s/w/x-0/views/a/b/' }]);
    assert.deepEqual(scenes, ['/w/eden/v1/scene'], 'the scene leaves with it');
    assert.deepEqual(await takeEarlyScene(), { renderSceneRef: { rulesVersion: 'v' } });
    assert.equal(takeEarlyScene(), null, 'taken once');
    assert.equal(claimEarlyReader('/s/w/x-0/views/a/b/', 'https://example.invalid/w/eden/v2/replica/1/replica.js'), reader);
    assert.equal(claimEarlyReader('/s/w/x-0/views/a/b/', 'https://example.invalid/w/eden/v2/replica/1/replica.js'), null, 'claimed once');
    reader!.terminate();
  } finally { await settle(); Object.assign(w, saved); delete w.__simConfig; }
});

test('a reader for another stream is stopped, not handed over', async () => {
  const w = globalThis as { window?: unknown; Worker?: unknown; __simConfig?: unknown; fetch?: unknown };
  const saved = { window: w.window, Worker: w.Worker, fetch: w.fetch };
  w.window = globalThis; w.Worker = FakeWorker; w.fetch = undefined;
  try {
    w.__simConfig = { v2Stream: '/s/w/y-0/views/a/b/', v2Views: false };
    let made: FakeWorker | null = null;
    const reader = startEarlyReader(() => (made = new FakeWorker()));
    assert.ok(reader && made);
    assert.equal(takeEarlyScene(), null, 'no old views: no scene asked for');
    assert.equal(claimEarlyReader('/s/w/z-0/views/a/b/', reader!.replica), null);
    assert.equal((made as unknown as FakeWorker).terminated, true);
  } finally { await settle(); Object.assign(w, saved); delete w.__simConfig; }
});
