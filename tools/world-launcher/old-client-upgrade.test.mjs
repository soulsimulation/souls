// An old-line Soul client (the released 2.36.x line, tools/world-launcher/soul/eden.mjs) whose world moved to the new
// engine is told the real way across: `client.upgrade-required` with `run` = fetch the world's served client and its
// hash, check it, run its `upgrade` (cutover.mjs oldClientRefusal). Through the real old CLI, paired in a home against a
// stand-in old world, then put in front of a launcher whose world is moved.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { createServer, request } from 'node:http';
import { spawn, spawnSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { openLauncher } from './launcher.mjs';
import { oldClientRefusal, upgradeSteps } from './cutover.mjs';
import { testPort } from '../lib/test-port.ts';

const cli = fileURLToPath(new URL('./soul/eden.mjs', import.meta.url));
const OLD = /const VERSION = "([0-9.]+)"/.exec(readFileSync(cli, 'utf8'))[1];
const scratch = new URL('../../.local/', import.meta.url);
mkdirSync(scratch, { recursive: true });
const json = (res, status, body) => { res.writeHead(status, { 'content-type': 'application/json' }); res.end(JSON.stringify(body)); };
const has = (tool) => spawnSync('sh', ['-c', `command -v ${tool}`]).status === 0;

test('the refusal is only for an old-line client\'s Soul calls', () => {
  const req = (h) => ({ headers: h }), world = 'https://site.example/w/eden';
  assert.equal(oldClientRefusal(req({ 'x-soul-client': OLD }), '/v1/agent/me', world).code, 'client.upgrade-required');
  assert.equal(oldClientRefusal(req({ 'x-soul-client': OLD }), '/v1/edge', world).code, 'client.upgrade-required');
  for (const [h, path] of [[{}, '/v1/agent/me'], [{ 'x-soul-client': 'new' }, '/v1/edge/act'], [{ 'x-soul-client': OLD }, '/v1/world/snapshot'],
    [{ 'x-soul-client': OLD }, '/v1/config'], [{ 'x-soul-client': OLD }, '/v1/edgeways'], [{ 'x-soul-client': OLD }, '/eden.mjs']]) {
    assert.equal(oldClientRefusal(req(h), path, world), null, `${JSON.stringify(h)} ${path}`);
  }
});

test('the released old client in a home is told the steps to the new client, and serve stops', { timeout: 120_000 }, async (t) => {
  const dir = mkdtempSync(new URL('old-client-upgrade-', scratch)), data = join(dir, 'data'), clientDir = join(dir, 'served'), routesFile = join(dir, 'routes.json');
  const home = join(dir, 'home'), folder = join(home, 'my-soul');
  for (const d of [data, clientDir, folder]) mkdirSync(d, { recursive: true });
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  // The world's served new client: a stand-in that records how it was run, its hash file as `shasum -a 256 -c` reads it,
  // and its `soulClient` (the new line is 0.x, below the old 2.x).
  const ran = join(dir, 'ran.json');
  const client = Buffer.from(`import { writeFileSync } from 'node:fs';\nwriteFileSync(${JSON.stringify(ran)}, JSON.stringify(process.argv.slice(2)));\n`);
  const sha = createHash('sha256').update(client).digest('hex');
  writeFileSync(join(clientDir, 'eden.mjs'), client); writeFileSync(join(clientDir, 'eden.mjs.sha256'), `${sha}  eden.mjs\n`);
  writeFileSync(join(clientDir, 'soul-client.json'), JSON.stringify({ contract: 'souls-v2/1', version: '0.9.0', minVersion: '0.9.0', bytes: client.length, sha256: sha }));
  writeFileSync(join(data, 'worlds.json'), JSON.stringify({ schema: 'world-launcher-registry/1', worlds: [{ slug: 'eden', worldId: 'eden-1', name: 'eden', template: 'empty', createdAt: 1, owner: 'synthetic-owner' }] }));
  writeFileSync(routesFile, JSON.stringify({ schema: 'souls/world-routes/1', worlds: { eden: { gateway: 'http://127.0.0.1:7312', stream: '/s/eden/', canonical: true } } }));

  // The address the Soul knows its world by: first a stand-in old world it pairs with, then the launcher, the world moved.
  let moved = false, P = 0;
  const hits = [], souls = new Map();
  const front = createServer((req, res) => {
    hits.push([req.method, req.url, moved]);
    if (moved) {
      const up = request({ host: '127.0.0.1', port: P, path: req.url, method: req.method, headers: req.headers }, (r) => { res.writeHead(r.statusCode, r.headers); r.pipe(res); });
      up.on('error', () => res.destroy()); req.pipe(up); return;
    }
    let raw = ''; req.on('data', (c) => { raw += c; }); req.on('end', () => {
      const path = req.url.replace(/^\/w\/eden/, '').split('?')[0], body = raw ? JSON.parse(raw) : {}, me = /^Bearer (sim_(s_[a-z0-9]+))$/.exec(req.headers.authorization ?? '');
      if (path === '/v1/config') return json(res, 200, { devAuth: true, worldId: 'eden-1', worldName: 'Eden' });
      if (path === '/v1/souls' && req.method === 'POST') { const id = `s_e${souls.size + 1}`; souls.set(id, body.name); return json(res, 200, { soul: { id, name: body.name } }); }
      if (path === '/v1/lifecycle') return json(res, 200, { requests: [] });
      const pair = /^\/v1\/souls\/(s_[a-z0-9]+)\/pair$/.exec(path); if (pair) return json(res, 200, { code: `code-${pair[1]}` });
      if (path === '/v1/agent/pair') return json(res, 200, { token: `sim_${body.code.slice(5)}` });
      if (me && path === '/v1/agent/me') return json(res, 200, { soul: { id: me[2], name: souls.get(me[2]) }, inbox: {} });
      json(res, 404, { code: 'no-route', path });
    });
  });
  await new Promise((r) => front.listen(0, '127.0.0.1', r));
  t.after(() => { front.closeAllConnections(); front.close(); });
  const origin = `http://127.0.0.1:${front.address().port}`, world = `${origin}/w/eden`;
  P = await testPort(3);
  const launcher = await openLauncher({ port: P, range: [P + 1, P + 2], dataDir: data, eager: 0, base: '/', log: () => {}, publicOrigin: origin,
    cutoverBinding: { oldWorldId: 'eden-1', canonicalSlug: 'eden', routesFile, clientDir },
    command: () => { throw Error('a moved world\'s old process is never started'); } });
  t.after(() => launcher.close());

  const run = (cwd, ...args) => new Promise((resolve) => {
    const c = spawn(process.execPath, [cli, ...args], { cwd, env: { ...process.env, HOME: home, SOULS_HOME: '', SOULS_PRINCIPAL: '', EDEN_TIME_SCALE: '0.01' }, stdio: ['ignore', 'pipe', 'pipe'] });
    let out = '', err = ''; c.stdout.on('data', (x) => { out += x; }); c.stderr.on('data', (x) => { err += x; });
    const kill = setTimeout(() => c.kill('SIGKILL'), 60_000);
    c.on('exit', (code, signal) => { clearTimeout(kill); let d = null; try { d = JSON.parse(out); } catch { /* words */ } resolve({ code, signal, d, out, err }); });
  });
  assert.equal((await run(folder, 'register', world)).code, 0);
  const made = await run(folder, 'create', 'Mira'); assert.equal(made.d?.created, true, made.err);
  const before = await run(folder, 'status');
  assert.deepEqual([before.d?.paired, before.d?.upgradeRequired], [true, undefined], `paired and answered before the move: ${before.out}${before.err}`);

  moved = true;
  const steps = upgradeSteps(world);
  const st = await run(folder, 'status');
  assert.equal(st.d.upgradeRequired?.min, "the new engine's eden.mjs", st.out + st.err);
  assert.equal(st.d.upgradeRequired.have, OLD);
  // the old client appends the home's world key (`upgradeRun`): the steps, then that one word
  assert.equal(st.d.next, `${steps} eden`, 'status names the upgrade steps');
  assert.equal(st.d.why, `This Soul client is too old for this world: it needs the new engine's eden.mjs or newer, and this is ${OLD}. Run: ${steps} eden`);
  assert.equal(st.d.worldSaid, undefined, 'not "the world is not answering"');

  // a write is the fence's (cutover.mjs): the old client's is told the same; anyone else's is the 409 it was
  const act = (h) => fetch(`${world}/v1/edge/act`, { method: 'POST', headers: { 'content-type': 'application/json', authorization: 'Bearer sim_s_e1', ...h }, body: '{}' });
  const told = await act({ 'x-soul-client': OLD });
  assert.equal(told.status, 426); assert.deepEqual(await told.json(), { ok: false, code: 'client.upgrade-required', message: `This world now runs on the new engine, and this Soul client (${OLD}) cannot reach it. Run: ${steps}`, min: "the new engine's eden.mjs", have: OLD, run: steps });
  const other = await act({}); assert.equal(other.status, 409); assert.equal((await other.json()).code, 'world.new-engine');
  const config = await fetch(`${world}/v1/config`, { headers: { 'x-soul-client': OLD } });
  assert.equal(config.status, 200, 'the route a client upgrades through is never refused'); assert.equal((await config.json()).soulClient.version, '0.9.0');
  // serve stops on it rather than retrying: it ends by itself, having asked the world a handful of times
  const asked = hits.length;
  const served = await run(folder, 'serve', '--foreground');
  assert.equal(served.signal, null, 'serve ended by itself'); assert.equal(served.code, 0, served.err);
  assert.ok(hits.length - asked < 10, `serve asked ${hits.length - asked} times`);
  const why = await run(folder, 'serve', '--status');
  assert.equal(why.d?.serving, false, why.out); assert.match(why.out, /client\.upgrade-required/);
  assert.match(why.out, new RegExp(steps.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')), 'serve --status names the steps');

  // The steps as the agent is given them, the appended word included, run as written: the client is fetched and
  // checked, and its `upgrade` runs with no other argument.
  if (!has('curl') || !has('shasum')) { t.diagnostic('curl or shasum missing: the steps were not run'); return; }
  const fresh = join(dir, 'fresh'); mkdirSync(fresh);
  // (not spawnSync: this process is the world that answers the downloads)
  const sh = await new Promise((resolve) => {
    const c = spawn('sh', ['-c', st.d.next], { cwd: fresh, stdio: ['ignore', 'pipe', 'pipe'] });
    let stdout = '', stderr = ''; c.stdout.on('data', (x) => { stdout += x; }); c.stderr.on('data', (x) => { stderr += x; });
    c.on('exit', (status) => resolve({ status, stdout, stderr }));
  });
  assert.equal(sh.status, 0, sh.stderr);
  assert.match(sh.stdout, /eden\.mjs: OK/); assert.match(sh.stdout, /^upgraded eden$/m);
  assert.deepEqual(JSON.parse(readFileSync(ran, 'utf8')), ['upgrade'], 'the new client\'s upgrade, with nothing after it');
});
