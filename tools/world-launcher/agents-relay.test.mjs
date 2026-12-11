// node --test tools/world-launcher/agents-relay.test.mjs (launcher, a bound world, a stand-in gatewayd)
// #6553: the launcher relays every agent path (cutover.mjs AGENT_PATH), the socket and the bootstrap of a BOUND world
// the routes table routes to the new engine, as it does a world's with no old twin. A front door that lacks one of those
// paths then costs one more hop, never 404 world.new-engine. On main before this, /w/eden/v2/kinds of a bound eden was
// the launcher's 404 world.new-engine.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { connect } from 'node:net';
import { join } from 'node:path';
import { createHash } from 'node:crypto';
import { openLauncher } from './launcher.mjs';
import { v2Switch } from './v2-switch.mjs';
import { testPort } from '../lib/test-port.ts';

const scratch = new URL('../../.local/', import.meta.url);
mkdirSync(scratch, { recursive: true });

test('#6553: a bound world\'s agent paths, socket and bootstrap reach its gateway; an archived world and other paths keep today\'s answer', async (t) => {
  // the world's gatewayd: answers each path it is sent, and takes the socket
  const seen = [];
  const gateway = createServer((req, res) => {
    const chunks = []; req.on('data', (c) => chunks.push(c));
    req.on('end', () => { seen.push([req.method, req.url, req.headers.authorization ?? null, Buffer.concat(chunks).toString('utf8')]); res.writeHead(200, { 'content-type': 'application/json' }).end('{"from":"gatewayd"}'); });
  });
  gateway.on('upgrade', (req, socket) => { seen.push(['UPGRADE', req.url]); socket.end('HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n'); });
  const G = await testPort(1); await new Promise((r) => gateway.listen(G, '127.0.0.1', r));

  // two old worlds, both bound (moved): eden routed to the new engine, bramble routed but archived
  const dir = mkdtempSync(new URL('agents-relay-', scratch)), data = join(dir, 'data'), file = join(dir, 'binding.json'), routes = join(dir, 'routes.json');
  const client = join(dir, 'client'), bodies = join(dir, 'bodies'), web = join(dir, 'web');
  for (const d of [data, client, bodies, web]) mkdirSync(d, { recursive: true });
  const described = (name, text) => { const bytes = Buffer.from(text); writeFileSync(join(client, name), bytes); return { name, bytes: bytes.length, sha256: createHash('sha256').update(bytes).digest('hex') }; };
  const files = [described('replica.js', 'test module'), described('replica_bg.wasm', 'test wasm')];
  writeFileSync(join(client, 'soul-client.json'), JSON.stringify({ ...described('eden.mjs', 'client'), contract: 'souls-v2/1', version: '3.0.0', skill: described('skill.md', 'skill'), files }));
  writeFileSync(join(bodies, 'bodies.json'), '{"format":"souls/bodies/1","bodies":[]}');
  writeFileSync(join(web, 'index.html'), '<!doctype html><html><head><title>Souls</title></head><body><div id="root"></div></body></html>');
  writeFileSync(join(data, 'worlds.json'), JSON.stringify({ schema: 'world-launcher-registry/1', legacyBases: [], worlds: [
    { slug: 'eden', name: 'Eden', template: 'empty', createdAt: 1, owner: 'synthetic-owner' },
    { slug: 'bramble', name: 'Bramble', template: 'empty', createdAt: 2, owner: 'synthetic-owner' }] }));
  v2Switch({ binding: file, slug: 'eden', stream: '/s/eden/', routes, client, staticDir: join(dir, 'static-eden'), bodies });
  v2Switch({ binding: file, slug: 'bramble', oldWorld: 'bramble-1', stream: '/s/bramble/', staticDir: join(dir, 'static-bramble') });
  const route = (slug, extra) => {
    const table = JSON.parse(readFileSync(routes, 'utf8'));
    table.worlds[slug] = { ...table.worlds[slug], ...extra };
    writeFileSync(routes, JSON.stringify(table));
  };
  route('eden', { gateway: `http://127.0.0.1:${G}`, history: '/s/eden/history/' });
  route('bramble', { gateway: `http://127.0.0.1:${G}`, archived: true });

  const P = await testPort(3), base = `http://127.0.0.1:${P}`, started = [];
  const launcher = await openLauncher({ port: P, range: [P + 1, P + 2], dataDir: data, eager: 0, base: '/', log: () => {}, cutoverBindingFile: file, webDir: web,
    command: (w) => { started.push(w.slug); throw new Error('no old world may start'); } });
  t.after(async () => { await launcher.close(); gateway.close(); rmSync(dir, { recursive: true, force: true }); });
  const call = async (path, o = {}) => { const r = await fetch(`${base}${path}`, o); return { status: r.status, body: await r.json() }; };
  const post = (body, authorization) => ({ method: 'POST', headers: { 'content-type': 'application/json', ...(authorization ? { authorization } : {}) }, body });
  const gatewayd = { status: 200, body: { from: 'gatewayd' } };

  // A1/A2: every agent path of the bound world reaches its gatewayd at /v2/<path>, the query, body and bearer kept
  assert.deepEqual(await call('/w/eden/v2/kinds'), gatewayd, 'the kinds text (404 world.new-engine on main)');
  assert.deepEqual(await call('/w/eden/v2/creator-edit', post('{"edit":1}', 'Bearer creator-x')), gatewayd, 'a write: before the fence, which refuses a bound world\'s writes');
  assert.deepEqual(await call('/w/eden/v2/creator-upload', post('{"upload":1}', 'Bearer creator-x')), gatewayd);
  assert.deepEqual(await call('/w/eden/v2/creator-helper?minutes=3', post('{"ask":"helper"}', 'Bearer creator-x')), gatewayd);
  assert.deepEqual(await call('/w/eden/v2/entries', { headers: { authorization: 'Bearer soul-x' } }), gatewayd);
  assert.deepEqual(await call('/__sim/worlds/eden/v2/kinds'), gatewayd, 'the launcher\'s own world prefix too');
  assert.deepEqual(seen, [
    ['GET', '/v2/kinds', null, ''],
    ['POST', '/v2/creator-edit', 'Bearer creator-x', '{"edit":1}'],
    ['POST', '/v2/creator-upload', 'Bearer creator-x', '{"upload":1}'],
    ['POST', '/v2/creator-helper?minutes=3', 'Bearer creator-x', '{"ask":"helper"}'],
    ['GET', '/v2/entries', 'Bearer soul-x', ''],
    ['GET', '/v2/kinds', null, '']]);

  // the socket, a replaced agent's `?free=1` too
  const upgrade = (path) => new Promise((resolve) => {
    const s = connect(P, '127.0.0.1', () => s.write(`GET ${path} HTTP/1.1\r\nHost: x\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: ${Buffer.alloc(16).toString('base64')}\r\n\r\n`));
    let got = ''; s.on('data', (d) => { got += d; }); s.on('close', () => resolve(got)); s.on('error', () => resolve(got));
  });
  assert.match(await upgrade('/w/eden/v2/ws'), /^HTTP\/1\.1 101/);
  assert.match(await upgrade('/w/eden/v2/ws?free=1'), /^HTTP\/1\.1 101/);
  assert.deepEqual(seen.slice(6), [['UPGRADE', '/v2/ws'], ['UPGRADE', '/v2/ws?free=1']]);

  // #6339: the creator's bare listing and item removal use the same gateway and preserve its bearer.
  const hash = `1220${'ab'.repeat(32)}`, auth = { authorization: 'Bearer creator-x' };
  assert.deepEqual(await call('/w/eden/v2/uploads', { headers: auth }), gatewayd);
  assert.deepEqual(await call(`/w/eden/v2/uploads/${hash}`), gatewayd);
  assert.deepEqual(await call(`/w/eden/v2/uploads/${hash}`, { method: 'DELETE', headers: auth }), gatewayd);
  assert.deepEqual(seen.slice(8), [
    ['GET', '/v2/uploads', 'Bearer creator-x', ''],
    ['GET', `/v2/uploads/${hash}`, null, ''],
    ['DELETE', `/v2/uploads/${hash}`, 'Bearer creator-x', '']]);

  // the bootstrap and world.json, from its route, as for a world with no old twin
  const boot = { world: 'eden', stream: '/s/eden/', history: '/s/eden/history/', directory: '/', gateway: '/w/eden/v2/ws', creatorToken: '/w/eden/v2/creator-token' };
  assert.deepEqual(await call('/w/eden/v1/bootstrap'), { status: 200, body: boot });
  assert.deepEqual(await call('/w/eden/views/world.json'), { status: 200, body: boot });
  assert.equal((await call('/w/eden/v1/bootstrap', { method: 'POST' })).status, 405, 'read-only');

  // unchanged: a path outside the agent paths, the archived world's agent paths and socket, and an old route
  const newEngine = (r) => [r.status, r.body.code];
  for (const suffix of ['uploads/', 'uploads/abc', `uploads/${hash}/`]) assert.deepEqual(newEngine(await call(`/w/eden/v2/${suffix}`)), [404, 'world.new-engine']);
  assert.deepEqual(newEngine(await call('/w/eden/v2/not-an-agent-path')), [404, 'world.new-engine']);
  assert.deepEqual(newEngine(await call('/w/bramble/v2/kinds')), [404, 'world.new-engine'], 'archived: not relayed');
  assert.deepEqual((await call('/w/bramble/v1/bootstrap')).status, 404, 'archived: no bootstrap');
  assert.deepEqual(newEngine(await call('/w/eden/v1/edge/act', post('{}'))), [409, 'world.new-engine'], 'an old write is still the fence\'s');
  assert.equal(seen.length, 11, 'none of these reached the gatewayd');

  // a gateway not on loopback: refused, as for a world with no old twin
  route('eden', { gateway: 'http://192.0.2.1:9' });
  assert.deepEqual(await call('/w/eden/v2/kinds'), { status: 503, body: { refused: 'world-routing-unconfigured' } });
  assert.match(await upgrade('/w/eden/v2/ws'), /^HTTP\/1\.1 503/);
  assert.equal(seen.length, 11);
  assert.deepEqual(started, [], 'no old world process was started');
});
