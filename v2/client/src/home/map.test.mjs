// #6110 (K45): the dashboard's overhead map: what the copy gives (map.mjs), how the page reads and keeps it
// (map-read.mjs), the page's own route, and a real client's `status` peek, which takes nothing meant for the agent.
import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:net';
import { dirname, join, resolve } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { DEFAULT_PKG, call, request } from '../daemon/client.mjs';
import { atSocket, runtimeOf } from './home.mjs';
import { mapOf } from './map.mjs';
import { soulMap } from './map-read.mjs';
import { startDashboard } from './dashboard.mjs';
import { sourceLine } from './map-app.mjs';

const repo = resolve(dirname(fileURLToPath(import.meta.url)), '../../../..');
const M = 1e6; // µm a metre
const ONE = 2 ** 30;
const row = (r, outline) => (outline ? Object.defineProperty(r, 'outline', { value: outline }) : r);
const titled = (r) => Object.defineProperty(r, 'titled', { value: true });
function rows() {
  const list = [
    { id: 'g', name: 'ground 1', kind: 'eden:ground', parent: null },
    { id: 'me', name: 'Wren', kind: 'souls:body', parent: 'g', pos: [10 * M, 0, 20 * M], soul: 'soul-a' },
    { id: 'near', name: 'Tamsin', kind: 'souls:body', parent: 'g', pos: [40 * M, 0, 20 * M], soul: 'soul-b' },
    { id: 'far', name: 'Oriel', kind: 'souls:body', parent: 'g', pos: [600 * M, 0, 20 * M], soul: 'soul-c' },
    { id: 'cup', name: 'cup 1', kind: 'eden:cup', parent: 'g', pos: [11 * M, 0, 20 * M] },
    titled(row({ id: 'green', name: 'artists-green', kind: 'eden:place', parent: 'g' }, [[0, 0], [40000, 0], [40000, 40000], [0, 40000]])),
    // a place turned a quarter round (yaw 90°) and moved: its outline is in its own frame
    titled(row({ id: 'pier', name: 'pier', kind: 'eden:place', parent: 'g', pos: [50 * M, 0, 0], rot: [Math.SQRT1_2 * ONE, 0, Math.SQRT1_2 * ONE, 0] }, [[0, 0], [10000, 0], [10000, 2000], [0, 2000]])),
    titled(row({ id: 'sea', name: 'far-sea', kind: 'eden:place', parent: 'g' }, [[900000, 900000], [950000, 900000], [950000, 950000]])),
    titled({ id: 'lost', name: 'no-outline', kind: 'eden:place', parent: 'g' }),
    row({ id: 'p0', name: 'place 0', kind: 'souls:place', parent: null }, [[0, 0], [1, 0], [1, 1]]),
  ];
  return new Map(list.map((r) => [r.id, r]));
}

test('the map holds the Soul, the Souls near it and the named places around it, in metres from above', () => {
  const m = mapOf(rows(), 'soul-a');
  assert.deepEqual(m.me, { id: 'me', name: 'Wren', at: [10, 20] });
  assert.deepEqual(m.souls, [{ id: 'near', name: 'Tamsin', at: [40, 20], m: 30 }], 'a Soul 590 m off and a cup are not drawn');
  assert.deepEqual(m.places.map((p) => p.id), ['green', 'pier'], 'the far sea, the unnamed place 0 and an outline-less place are not drawn');
  assert.deepEqual(m.places[0], { id: 'green', name: 'artists-green', kind: 'eden:place', at: [20, 20], outline: [[0, 0], [40, 0], [40, 40], [0, 40]] });
  // turned +90° about y, +x goes to -z: (10 m, 0) → (0, -10 m), then moved 50 m east
  assert.deepEqual(m.places[1].outline, [[50, 0], [50, -10], [52, -10], [52, 0]]);
  assert.deepEqual([m.unplaced, m.more], [1, { souls: 0, places: 0 }]);
  assert.deepEqual(mapOf(rows(), 'soul-x'), { radius: 100, me: null, souls: [], places: [], more: { souls: 0, places: 0 }, unplaced: 0 }, 'no body: nothing to centre on');
});

function home(t) {
  const root = resolve(repo, '.local/map-home'); mkdirSync(root, { recursive: true });
  const h = mkdtempSync(join(root, 'test-')); t.after(() => rmSync(h, { recursive: true, force: true }));
  writeFileSync(join(h, 'config.json'), JSON.stringify({ souls: { s_map: { name: 'Wren' } } }));
  mkdirSync(join(h, 'souls', 's_map'), { recursive: true });
  return h;
}
async function client(t, h, answer) {
  const seen = [], server = createServer((c) => { let buf = ''; c.on('data', (d) => { buf += d; if (buf.includes('\n')) { const req = JSON.parse(buf.split('\n')[0]); seen.push(req); c.end(JSON.stringify(answer(req)) + '\n'); } }); });
  await new Promise((r) => atSocket(runtimeOf(h, 's_map').socket, (socket) => server.listen(socket, r)));
  const close = () => new Promise((r) => server.close(r));
  t.after(close); return { seen, close };
}

test('the page reads the map from the Soul\'s own client as a peek, keeps it, and shows the kept one when the client is gone', async (t) => {
  const h = home(t), map = mapOf(rows(), 'soul-a'), file = join(h, 'souls', 's_map', 'runtime', 'map.json');
  assert.deepEqual(await soulMap(h, 's_map', { within: 300 }), { soul: 's_map', source: 'none', running: false, connected: false, readAt: null, map: null });
  let connected = true;
  const c = await client(t, h, () => ({ ok: true, soul: 's_map', connected, map }));
  const live = await soulMap(h, 's_map', { now: Date.parse('2026-12-05T12:00:00Z') });
  assert.deepEqual(c.seen, [{ op: 'status', peek: true, map: true }], 'one status, marked a peek');
  assert.deepEqual([live.source, live.connected, live.readAt, live.map], ['client', true, '2026-12-05T12:00:00.000Z', map]);
  assert.deepEqual(JSON.parse(readFileSync(file, 'utf8')), { readAt: '2026-12-05T12:00:00.000Z', connected: true, map });
  connected = false;
  const cut = await soulMap(h, 's_map', { now: Date.parse('2026-12-05T12:00:05Z') });
  assert.deepEqual([cut.source, cut.connected], ['client', false], 'a client cut off from its world still has its last known copy');
  assert.equal(JSON.parse(readFileSync(file, 'utf8')).readAt, '2026-12-05T12:00:00.000Z', 'kept at most every 15 s');
  assert.match(sourceLine(cut).text, /not connected to its world: this is its last known copy/);
  await c.close();
  const gone = await soulMap(h, 's_map', { within: 300 });
  assert.deepEqual([gone.source, gone.running, gone.connected, gone.readAt, gone.map], ['saved', false, false, '2026-12-05T12:00:00.000Z', map]);
  assert.match(sourceLine(gone).text, /^Its client is not running\. This is the last known copy, kept /);
  assert.deepEqual(await soulMap(h, 's_other'), { ok: false, code: 'not-a-soul-here' });
  assert.equal(existsSync(join(h, 'souls', 's_other')), false, 'an unknown Soul gets no folder');
});

test('a client older than the page gives no map, and the page says so', async (t) => {
  const h = home(t);
  await client(t, h, () => ({ ok: true, soul: 's_map', connected: true }));
  const d = await soulMap(h, 's_map');
  assert.deepEqual([d.source, d.running, d.older], ['none', true, true]);
  assert.match(sourceLine(d).text, /older than this page/);
});

test('the page serves the map only with its capability and asks nothing else', async (t) => {
  const asked = [];
  const page = await startDashboard({ read: async () => ({}), cancel: async () => ({}), map: async (soul) => { asked.push(soul); return { soul, source: 'none' }; } });
  t.after(() => { page.server.close(); page.server.closeAllConnections(); });
  const u = new URL(page.url), token = u.hash.slice(1), base = u.origin;
  assert.equal((await fetch(`${base}/api/map?soul=s_map`)).status, 403, 'no capability, no map');
  const r = await fetch(`${base}/api/map?soul=s_map`, { headers: { 'x-souls-dashboard': token } });
  assert.deepEqual([r.status, await r.json(), asked], [200, { soul: 's_map', source: 'none' }, ['s_map']]);
  const js = await fetch(`${base}/map-app.mjs`);
  assert.deepEqual([js.status, js.headers.get('content-type')], [200, 'text/javascript; charset=utf-8']);
  assert.match(await js.text(), /export function mapView/);
  assert.match(await (await fetch(`${base}/app.mjs`)).text(), /mapView\(section, b\.soul, api, node\)/, 'each Soul\'s section mounts it');
});

test('a real client answers `status` with its map, and a peek writes no trace line and takes nothing', async (t) => {
  const dir = mkdtempSync(join(repo, '.local', 'map-client-')), h = join(dir, '.souls'), soul = 's_maptest';
  const pkg = process.env.SOULS_REPLICA_PKG ?? DEFAULT_PKG;
  mkdirSync(h);
  writeFileSync(join(h, 'config.json'), JSON.stringify({ worlds: { test: { gateway: 'ws://127.0.0.1:1/v2/ws' } } }));
  writeFileSync(join(h, 'credentials.json'), JSON.stringify({ souls: { [soul]: { test: { token: `soul-${'6d'.repeat(16)}-2.${randomBytes(32).toString('hex')}` } } } }), { mode: 0o600 });
  const rt = runtimeOf(h, soul);
  t.after(async () => { await request(rt.socket, { op: 'stop' }).catch(() => {}); rmSync(dir, { recursive: true, force: true }); });
  assert.equal((await call(h, soul, { op: 'status' }, { pkg })).ok, true);
  const trace = join(rt.dir, 'trace.jsonl'), lines = () => (existsSync(trace) ? readFileSync(trace, 'utf8').split('\n').filter(Boolean).length : 0);
  const before = lines();
  const peek = await request(rt.socket, { op: 'status', peek: true, map: true });
  assert.deepEqual([peek.ok, peek.connected, peek.map], [true, false, { radius: 100, me: null, souls: [], places: [], more: { souls: 0, places: 0 }, unplaced: 0 }]);
  assert.equal(lines(), before, 'a peek is not a command of the agent');
  assert.equal('map' in (await request(rt.socket, { op: 'status' })), false, 'a plain status carries no map');
  assert.equal(lines(), before + 1, 'a plain status is traced as before');
});
