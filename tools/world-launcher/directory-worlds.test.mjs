// node --test tools/world-launcher/directory-worlds.test.mjs (launcher and a stand-in directory)
// #6340: a god's handoff and archive and a creator's welcome words and visitors, posted at the site's root, are the
// directory's. When the front door's file does not send them there, the launcher relays them: body and Authorization
// as they came, the directory's status and JSON back unchanged, X-Souls-System v2. Never `/v1/worlds` or its settings.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createServer } from 'node:http';
import { mkdtempSync, mkdirSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { openLauncher } from './launcher.mjs';
import { DIRECTORY_WORLD_ROUTES } from './cutover.mjs';
import { testPort } from '../lib/test-port.ts';

const ROUTES = ['/v1/worlds/handoff/offer', '/v1/worlds/handoff/cancel', '/v1/worlds/handoff/accept', '/v1/worlds/archive', '/v1/worlds/welcome', '/v1/worlds/visitors', '/v1/worlds/mine'];

test('the directory\'s world routes are relayed to it; any other method is 405; the world list and settings are not', async (t) => {
  const dir = mkdtempSync(join(tmpdir(), 'launcher-directory-worlds-'));
  const templatesDir = join(dir, 'templates'), webDir = join(dir, 'web'); mkdirSync(templatesDir); mkdirSync(webDir);
  const asked = [];
  const directory = createServer((req, res) => {
    let body = ''; req.on('data', (c) => { body += c; });
    req.on('end', () => {
      asked.push({ method: req.method, path: req.url, authorization: req.headers.authorization ?? null, body });
      // the directory's own answers, in its shape: a refusal it chose, so the relay is seen to pass it on unchanged
      if (req.headers.authorization !== 'Bearer god-token') return res.writeHead(401, { 'content-type': 'application/json' }).end(JSON.stringify({ refused: 'signed-out' }));
      res.writeHead(req.url === '/v1/worlds/archive' ? 409 : 200, { 'content-type': 'application/json' }).end(JSON.stringify({ path: req.url, got: JSON.parse(body) }));
    });
  });
  await new Promise((ok) => directory.listen(0, '127.0.0.1', ok));
  const P = await testPort(5), base = `http://127.0.0.1:${P + 4}`;
  const L = await openLauncher({ port: P + 4, range: [P, P + 3], dataDir: join(dir, 'data'), webDir, templatesDir, eager: 0, log: () => {},
    v2DirectoryUrl: `http://127.0.0.1:${directory.address().port}` });
  t.after(async () => { await L.close(); directory.close(); rmSync(dir, { recursive: true, force: true }); });

  assert.deepEqual([...DIRECTORY_WORLD_ROUTES].sort(), [...ROUTES].sort(), 'cutover.mjs DIRECTORY_WORLD_ROUTES is these');
  for (const path of ROUTES) {
    const sent = { world: 'eden', to: 'bob', path };
    const r = await fetch(base + path, { method: 'POST', headers: { 'content-type': 'application/json', authorization: 'Bearer god-token' }, body: JSON.stringify(sent) });
    assert.equal(r.headers.get('x-souls-system'), 'v2', `${path}: says the new system answered`);
    assert.equal(r.status, path === '/v1/worlds/archive' ? 409 : 200, `${path}: the directory's status`);
    assert.deepEqual(await r.json(), { path, got: sent }, `${path}: the directory's JSON, unchanged`);
    assert.deepEqual(asked.at(-1), { method: 'POST', path, authorization: 'Bearer god-token', body: JSON.stringify(sent) }, `${path}: the stand-in saw the body and the sign-in as sent`);
  }
  // signed out: the directory decides, and its refusal stands
  const out = await fetch(base + '/v1/worlds/welcome', { method: 'POST', headers: { 'content-type': 'application/json' }, body: '{}' });
  assert.deepEqual({ status: out.status, body: await out.json() }, { status: 401, body: { refused: 'signed-out' } });
  assert.equal(asked.at(-1).authorization, null, 'no sign-in is added');

  const before = asked.length;
  for (const path of ROUTES) {
    const r = await fetch(base + path);
    assert.deepEqual({ status: r.status, body: await r.json() }, { status: 405, body: { refused: 'method' } }, `GET ${path}`);
  }
  const big = await fetch(base + '/v1/worlds/welcome', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ text: 'x'.repeat(5000) }) });
  assert.equal(big.status, 413, 'a body over 4 KB is refused here');
  for (const path of ['/v1/worlds/settings', '/v1/worlds/handoff', '/v1/worlds/archive/x']) {
    const r = await fetch(base + path, { method: 'POST', headers: { 'content-type': 'application/json', authorization: 'Bearer god-token' }, body: '{}' });
    await r.arrayBuffer();
    assert.notEqual(r.headers.get('x-souls-system'), 'v2', `${path} is not relayed`);
  }
  await (await fetch(base + '/v1/worlds')).arrayBuffer();
  assert.equal(asked.slice(before).filter((a) => a.path !== '/v1/worlds').length, 0, 'nothing else reached the directory but the launcher\'s own world-list read');

  // the directory down: 502, the directory's shape
  directory.close(); directory.closeAllConnections();
  const down = await fetch(base + '/v1/worlds/visitors', { method: 'POST', headers: { 'content-type': 'application/json' }, body: '{}' });
  assert.deepEqual({ status: down.status, body: await down.json() }, { status: 502, body: { refused: 'directory-unreachable' } });
});
