import { test } from 'node:test';
import assert from 'node:assert/strict';
import { chmodSync, existsSync, readdirSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { createHash } from 'node:crypto';
import { openLauncher } from './launcher.mjs';
import { bindingId, cutoverFence, internalWhat, searchPlaces, snapshotPlaces, withV2Stream } from './cutover.mjs';
import { newEngineClock } from './page-meta.mjs';
import { originCacheClass, originCacheProblem } from '../cdn/origin-cache.mjs';
import { testPort } from '../lib/test-port.ts';

const scratch = new URL('../../.local/', import.meta.url);
// A served set's soul-client.json as a release writes it: the client and its skill, also listed in `files` with the rest.
const listing = (described, files) => { const client = described('eden.mjs', 'client'), skill = described('skill.md', 'skill');
  return { ...client, contract: 'souls-v2/1', version: '3.0.0', skill, files: [client, skill, ...files] }; };
mkdirSync(scratch, { recursive: true });
// This test owns only its isolated fixture bytes; production activation writers remain in their own runtime.
const activate = (file) => {
  const data = JSON.parse(readFileSync(file));
  data.worlds.eden.canonical = true;
  writeFileSync(file, JSON.stringify(data));
};

test('configured binding damage refuses startup; an absent binding is disabled until one is written', () => {
  const none = cutoverFence({ file: '/etc/souls/cutover-binding.json' });
  assert.equal(none.v2Stream({ slug: 'eden' }), null); assert.equal(none.handle(), false); assert.equal(none.inspect(), undefined);
  assert.throws(() => cutoverFence({ binding: {} }), /cutover.binding-invalid/);
  const valid = { oldWorldId: 'w', canonicalSlug: 'eden', routesFile: '/synthetic/routes.json', clientDir: '/synthetic/client' };
  for (const bad of [{ staticDir: 'relative' }, { v2Bodies: '//elsewhere/' }, { v2Bodies: '/a/../b/' }, { v2Bodies: 'https://cdn.example/b/' },
    { v2Gateway: 'wss://elsewhere.example/ws' }, { v2Gateway: '//elsewhere/ws' }, { v2Directory: 'https://elsewhere.example' }]) assert.throws(() => cutoverFence({ binding: { ...valid, ...bad } }), /cutover.binding-invalid/, JSON.stringify(bad));
  // B3-1: the binding file is read again when it changes (once a second), so the switch command needs no restart
  const file = new URL(`b3-binding-${process.pid}.json`, scratch).pathname, logged = [];
  let clock = 0;
  rmSync(file, { force: true });
  const live = cutoverFence({ file, log: (s) => logged.push(s), now: () => clock });
  assert.equal(live.inspect(), undefined, 'no file yet: an ordinary launcher');
  writeFileSync(file, JSON.stringify({ oldWorldId: 'w', canonicalSlug: 'eden', routesFile: '/synthetic/routes.json', clientDir: '/synthetic/client' }));
  assert.equal(live.inspect(), undefined, 'not looked at again within the second');
  clock = 1000;
  assert.throws(() => live.inspect({ worlds: [] }), /cutover.binding-world-missing/, 'written: the binding is in force');
  writeFileSync(file, '{damaged'); clock = 2000;
  assert.throws(() => live.inspect({ worlds: [] }), /cutover.binding-world-missing/, 'damaged later: the last valid binding stays');
  assert.equal(logged.length, 1);
  assert.throws(() => cutoverFence({ file }), /cutover.binding-invalid/, 'damaged at startup: refused');
  rmSync(file); clock = 3000;
  assert.equal(live.inspect(), undefined, 'removed: an ordinary launcher again');
  const binding = { oldWorldId: '7:stable-world', canonicalSlug: 'eden', routesFile: '/synthetic/routes.json', clientDir: '/synthetic/client' };
  assert.doesNotThrow(() => cutoverFence({ binding }), 'stable identity is not constrained to a public slug');
  for (const patch of [{ oldWorldId: 'changed-world' }, { clientDir: '/synthetic/other-client' }]) assert.notEqual(bindingId({ ...binding, ...patch }), bindingId(binding), 'a different authoritative binding cannot pass launcher confirmation');
});

test('actual launcher fences stable identity and aliases, preserves reads/other worlds, and gives rollback guidance', async t => {
  const dir = mkdtempSync(new URL('o19c-launcher-', scratch)), data = join(dir, 'data'), clientDir = join(dir, 'served'), routesFile = join(dir, 'routes.json'), webDir = join(dir, 'web');
  mkdirSync(data); mkdirSync(clientDir); mkdirSync(webDir);
  writeFileSync(join(webDir, 'index.html'), '<!doctype html><html><head><title>Souls</title><link rel="canonical" href="https://x/"></head><body></body></html>');
  const described = (name, text) => { const bytes = Buffer.from(text); writeFileSync(join(clientDir, name), bytes); return { name, bytes: bytes.length, sha256: createHash('sha256').update(bytes).digest('hex') }; };
  const client = described('eden.mjs', 'actual served fixture bytes'), skill = described('skill.md', 'test skill');
  const files = [described('replica.js', 'test module'), described('replica_bg.wasm', 'test wasm')];
  writeFileSync(join(clientDir, 'soul-client.json'), JSON.stringify({ ...client, contract: 'souls-v2/1', version: '3.0.0', skill, files: [client, skill, ...files] }));
  const worlds = [{ slug: 'eden', worldId: 'eden-original-1', aliases: ['eden-2026'] }, { slug: 'other' }].map(w => ({ ...w, name: w.slug, template: 'empty', createdAt: 1, owner: 'synthetic-owner' }));
  writeFileSync(join(data, 'worlds.json'), JSON.stringify({ schema: 'world-launcher-registry/1', legacyBases: ['/worlds'], worlds }));
  writeFileSync(routesFile, JSON.stringify({ schema: 'souls/world-routes/1', worlds: { eden: { gateway: 'http://127.0.0.1:7312', stream: '/s/eden/', canonical: false } } }));
  const P = await testPort(3), base = `http://127.0.0.1:${P}`, hits = join(dir, 'hits');
  const fake = new URL('./fake-world.mjs', import.meta.url).pathname;
  const launcher = await openLauncher({ port: P, range: [P + 1, P + 2], dataDir: data, webDir, eager: 0, base: '/', log: () => {},
    cutoverBinding: { oldWorldId: 'eden-original-1', canonicalSlug: 'eden', routesFile, clientDir, staticDir: join(dir, 'origin/s/eden/static'), v2Bodies: '/v2/bodies/' },
    command: (w, port) => ({ cmd: process.execPath, args: [fake], env: { ...process.env, WORLD_KEY: w.slug, PORT: String(port), FAKE_ACT: '1', FAKE_HITS: hits } }) });
  t.after(async () => { await launcher.close(); rmSync(dir, { recursive: true, force: true }); });
  const staticDir = join(dir, 'origin/s/eden/static');
  const post = path => fetch(base + path, { method: 'POST', headers: { 'content-type': 'application/json', authorization: 'Bearer sim_s_soul1_secret' }, body: '{}' });
  assert.equal((await post('/w/eden/v1/edge/act')).status, 200);
  assert.equal((await fetch(base + '/__sim/op/cutover', { headers: { 'x-forwarded-for': 'forwarded' } })).status, 403);
  const prepared = await (await fetch(base + '/__sim/op/cutover')).json();
  assert.equal(prepared.configured, true); assert.equal(prepared.active, false);
  assert.equal(Object.hasOwn(prepared, 'routesFile'), false);
  // #4177: the page names its v2 stream in its inline config when, and only when, the world is routed to v2
  const pageConfig = async (path) => {
    const html = await (await fetch(base + path, { headers: { accept: 'text/html' } })).text();
    return JSON.parse(/<script>window\.__simConfig=(\{.*?\})<\/script>/.exec(html)[1]);
  };
  const notRouted = await pageConfig('/w/eden/');
  assert.equal(Object.hasOwn(notRouted, 'v2Stream') || Object.hasOwn(notRouted, 'v2Bodies'), false, 'not routed: no v2Stream, no v2Bodies');
  assert.equal((await fetch(base + '/w/eden/v1/world/snapshot')).headers.get('x-souls-static'), null, 'not routed: the old world answers');
  assert.equal(existsSync(staticDir), false, 'not routed: nothing published');
  activate(routesFile);
  for (let i = 0; i < 2; i++) {   // D2b: the launcher's own page, every time (its old process is never asked)
    const eden = await pageConfig('/w/eden/');
    assert.equal(eden.v2Stream, '/s/eden/', 'routed: the route\'s stream'); assert.equal(eden.worldKey, 'eden', 'the rest of the config kept');
    assert.equal(eden.v2Bodies, '/v2/bodies/', 'routed: the body catalogue\'s directory');
    assert.deepEqual([eden.v2Gateway, eden.v2Directory], ['/w/eden/v2/ws', '/'], 'routed (B3-2b): where the owner\'s box finds the gateway and the directory');
    assert.equal(eden.v2World, 'eden', 'routed: the world\'s name in the new engine, which the navbar asks the directory by');
    assert.equal(eden.v2Views, false, 'no old views published: the page asks for none (each would answer 404)');
    assert.equal(Object.hasOwn(await pageConfig('/w/other/'), 'v2Stream'), false, 'another world is never given it');
  }
  // cdn-walk (24 Nov): the routed page loads the replica by version, so both files are immutable; the plain addresses
  // the Soul client's upgrade reads, and any other version, are kept nowhere (no-store), and the cdn-walk rule passes
  const { v2Replica } = await pageConfig('/w/eden/');
  const version = createHash('sha256').update('test module').update('test wasm').digest('hex').slice(0, 16);
  assert.equal(v2Replica, `/w/eden/v2/replica/${version}/replica.js`, 'routed: the replica by its version');
  for (const [path, body, cc] of [[v2Replica, 'test module', 'public, max-age=31536000, immutable'], [v2Replica.replace('replica.js', 'replica_bg.wasm'), 'test wasm', 'public, max-age=31536000, immutable'],
    ['/w/eden/v2/replica/0000000000000000/replica_bg.wasm', 'test wasm', 'no-store'], [`${v2Replica}?x=1`, 'test module', 'no-store'], ['/w/eden/replica_bg.wasm', 'test wasm', 'no-store'], ['/w/eden/replica.js', 'test module', 'no-store']]) {
    const r = await fetch(base + path);
    assert.deepEqual([r.status, r.headers.get('cache-control'), await r.text()], [200, cc, body], path);
    if (cc !== 'no-store') assert.equal(originCacheProblem({ path, status: 200, headers: Object.fromEntries(r.headers) }), null, path);
  }
  assert.equal(originCacheClass(v2Replica.replace('replica.js', 'replica_bg.wasm')), 'stable', 'cdn-walk judges the versioned wasm');
  // D2b: nothing is published from the old process any more; a view none published is answered here, never by it
  const before = readFileSync(hits, 'utf8');
  assert.equal(existsSync(join(staticDir, 'manifest.json')), false, 'nothing published from the old process');
  for (const path of ['/w/eden/v1/world/snapshot', '/w/eden-2026/v1/world/snapshot', '/w/eden/v1/world/snapshot?defs=ref&cols=1', '/w/eden/v1/world/snapshot?other=1', '/w/eden/v1/scene']) {
    const r = await fetch(base + path); assert.equal(r.status, 404, path); assert.equal((await r.json()).code, 'world.new-engine', path);
  }
  for (const path of ['/w/eden/v1/edge/act', '/w/eden-2026/v1/god/edit', '/worlds/w/eden-2026/v1/edge/act', '/worlds/__sim/worlds/eden-2026/unlisted']) {
    const r = await post(path); assert.equal(r.status, 409, path);
    const b = await r.json(); assert.equal(b.code, 'world.new-engine'); assert.match(b.message, /node eden\.mjs upgrade/);
  }
  for (const method of ['GET', 'HEAD']) assert.equal((await fetch(base + '/w/eden/v1/edge/view?gaze=1', { method })).status, 409);
  assert.equal(readFileSync(hits, 'utf8'), before, 'no refused act/edit/gaze reached the old world');
  // D2b: Explore's place pictures are not refused as a write, nor asked of the old world: none is drawn (the place stays text)
  const views = await post('/w/eden/v1/world/context/views');
  assert.equal(views.status, 200); assert.deepEqual(await views.json(), { views: [] }, 'no refs asked: no pictures');
  assert.equal(readFileSync(hits, 'utf8'), before, 'nothing of the moved world reached its old process');
  assert.equal(await (await fetch(base + '/worlds/w/eden-2026/eden.mjs')).text(), 'actual served fixture bytes');
  assert.equal((await (await fetch(base + '/w/eden/v1/config')).json()).soulClient.version, '3.0.0');
  assert.equal((await post('/w/other/v1/edge/act')).status, 200, 'unrelated world still acts');
  writeFileSync(routesFile, '{damaged');
  const damaged = await post('/w/eden/v1/edge/act'); assert.equal(damaged.status, 503); assert.equal((await damaged.json()).code, 'cutover.activation-unavailable');
  for (const value of [null, { schema: 'wrong', worlds: {} }, { schema: 'souls/world-routes/1', worlds: [] },
    { schema: 'souls/world-routes/1', worlds: {} }, { schema: 'souls/world-routes/1', worlds: { eden: [] } },
    { schema: 'souls/world-routes/1', worlds: { eden: { canonical: 'true' } } }]) {
    writeFileSync(routesFile, JSON.stringify(value));
    const r = await post('/w/eden/v1/edge/act'); assert.equal(r.status, 503); assert.equal((await r.json()).code, 'cutover.activation-unavailable');
  }
  assert.equal((await post('/w/other/v1/edge/act')).status, 200, 'unrelated world never loads damaged Eden activation');
  writeFileSync(routesFile, JSON.stringify({ schema: 'souls/world-routes/1', worlds: { eden: { gateway: 'http://127.0.0.1:7312', stream: '/s/eden/', canonical: false } } }));
  assert.equal((await post('/w/eden-2026/v1/edge/act')).status, 200, 'rollback restores actual old act path');
  const rolledBack = await pageConfig('/w/eden/');
  assert.equal(Object.hasOwn(rolledBack, 'v2Stream') || Object.hasOwn(rolledBack, 'v2Bodies'), false, 'rollback: the kept page no longer names the stream or the bodies');
  assert.equal((await fetch(base + '/w/eden/v1/world/snapshot')).headers.get('x-souls-static'), null, 'rollback: the old world answers its snapshot again');
  assert.equal(existsSync(staticDir) ? readdirSync(staticDir).length : 0, 0, 'rollback: no published file');
  const old = await fetch(base + '/w/eden-2026/v1/config');
  assert.equal(old.headers.get('x-souls-engine'), 'old');
  assert.equal((await old.json()).worldId, 'eden-1', 'rollback returns the actual old world config with its engine header');
  writeFileSync(routesFile, JSON.stringify({ schema: 'souls/world-routes/1', worlds: { eden: {}, unrelated: 'not this reader\'s route' } }));
  assert.equal((await post('/w/eden/v1/edge/act')).status, 200, 'omitted canonical defaults false; old guard does not route or validate unrelated placements');
});

test('a mutation waiting for actual child boot is fenced again after activation changes', async t => {
  const dir = mkdtempSync(new URL('o19c-boot-', scratch)), data = join(dir, 'data'), routesFile = join(dir, 'routes.json');
  mkdirSync(data);
  writeFileSync(join(data, 'worlds.json'), JSON.stringify({ worlds: [{ slug: 'eden', template: 'empty', createdAt: 1 }] }));
  writeFileSync(routesFile, JSON.stringify({ schema: 'souls/world-routes/1', worlds: { eden: { gateway: 'http://127.0.0.1:7312', stream: '/s/eden/', canonical: false } } }));
  const P = await testPort(2), hits = join(dir, 'hits');
  let started;
  const booting = new Promise(resolve => { started = resolve; });
  const launcher = await openLauncher({ port: P, range: [P + 1, P + 1], dataDir: data, eager: 0, base: '/', log: () => {},
    cutoverBinding: { oldWorldId: 'eden-1', canonicalSlug: 'eden', routesFile, clientDir: dir },
    command: (w, port) => { started(); return { cmd: process.execPath, args: [new URL('./fake-world.mjs', import.meta.url).pathname],
      env: { ...process.env, WORLD_KEY: w.slug, PORT: String(port), FAKE_ACT: '1', FAKE_BOOT_MS: '200', FAKE_HITS: hits } }; } });
  t.after(async () => { await launcher.close(); rmSync(dir, { recursive: true, force: true }); });
  const pending = fetch(`http://127.0.0.1:${P}/w/eden/v1/edge/act`, { method: 'POST', headers: { authorization: 'Bearer sim_s_soul1_secret' }, body: '{}' });
  await Promise.race([booting, pending.then(r => { throw Error(`request answered ${r.status} before child boot`); })]);
  activate(routesFile);
  const r = await pending;
  assert.equal(r.status, 409); assert.equal((await r.json()).code, 'world.new-engine');
  assert.doesNotMatch(readFileSync(hits, 'utf8'), /\/v1\/edge\/act/, 'only startup health probes reached the old process');
});

test('first day, #7927: a search lists only places, the ones a newcomer means first', () => {
  // Eden's "park" (27 Nov): 51 things in id order, "Park pond lilies 3" first and Town Park 26th
  const thing = (id, name, about) => ({ id, def: 'core-thing@1', in: { parent: 'world' }, name, p: [0, 0, 0], r: 0, ...(about ? { about } : {}) });
  const entities = [thing('e_01', 'park-pond-lilies-3'), thing('e_02', 'park-drinking-water'), thing('e_03', 'park-gazebo', { title: 'Park Gazebo', what: 'The sheltered pavilion in Town Park.' }),
    thing('e_04', 'farm-hamlet', { title: 'Farm Hamlet', what: 'The small farming settlement west of Town Park.' }), thing('e_05', 'park-pond', { title: 'Park Pond', what: 'The pond within Town Park.' }),
    thing('e_06', 'park-slide'), thing('e_07', 'park-pond-jetty', { title: 'Park Pond Jetty', what: 'The small jetty over Park Pond.' }), thing('e_08', 'trees-south-park-canopy'),
    thing('e_09', 'town-park', { title: 'Town Park', what: 'A public green with a pond and a gazebo.' }), thing('e_10', 'sparkle-fountain', { title: 'Sparkle Fountain', what: 'A fountain.' }),
    thing('e_11', 'cafe', { title: 'Café', what: 'Coffee.', aliases: ['park cafe'] }), thing('e_12', 'park', { title: 'Park', what: 'The lawn.' })];
  const places = snapshotPlaces({ defs: [], entities });
  const titles = (q) => searchPlaces(places, q).map((p) => p.target.title);
  assert.deepEqual(titles('park'), [
    'Park', 'Town Park',                                   // the title itself, then a title that ends with it: a park
    'Park Pond', 'Park Gazebo', 'Park Pond Jetty',         // a word of the title, shorter first
    'Sparkle Fountain',                                    // inside a word
    'Café', 'Farm Hamlet',                                 // only its alias or its description
  ], 'a thing with no authored meaning (a slide, lilies, a drinking fountain) is not a place: never listed');
  assert.deepEqual(titles('town park'), ['Town Park', 'Park Pond', 'Farm Hamlet', 'Park Gazebo'], 'a phrase, the same way');
  assert.deepEqual(titles('drinking water'), []);
  assert.deepEqual(titles('lilies'), []);
  assert.deepEqual(titles('(park'), [], 'a query is text, never a pattern');
});

test('#7927: Eden\'s street notice boards: no search lists them, and a description repeating an internal name is not shown', () => {
  const thing = (id, name, about) => ({ id, def: 'core/notice-board@1', in: { parent: 'world' }, name, p: [0, 0, 0], r: 0, ...(about ? { about } : {}) });
  const places = snapshotPlaces({ defs: [], entities: [thing('e_cc388509', 'street-notice-board-noticeboard-1'), thing('e_ce25a209', 'street-notice-board-noticeboard-2'),
    thing('e_6db52381', 'commons-noticeboard-1', { title: 'Commons', what: 'noticeboard 1' }), thing('e_7', 'harbour', { title: 'Harbour', what: 'harbour-notices' }),
    thing('e_8', 'cafe', { title: 'Café', what: 'The village café, with a notice board by its door.' })] });
  assert.deepEqual(searchPlaces(places, 'notice').map((p) => p.target.title), ['Café'], 'the boards themselves are things');
  assert.deepEqual(places.map((p) => p.target.what ?? null), [null, null, null, null, 'The village café, with a notice board by its door.'],
    'a description that is a slug or repeats its import name or id is not shown; a sentence is');
  assert.equal(internalWhat('noticeboard 1', ['street-notice-board-noticeboard-1']), true);
  assert.equal(internalWhat('noticeboard 1', ['commons']), false, 'words no internal name holds are the creator\'s');
});

test('#4177: withV2Stream writes the stream into the inline config and leaves a page without one alone', () => {
  const page = '<html><head><script>window.__simConfig={"worldKey":"eden","n":"\\u003c/script>"}</script><title>x</title></head></html>';
  const out = withV2Stream(page, '/s/eden/');
  const config = JSON.parse(/<script>window\.__simConfig=(\{.*?\})<\/script>/.exec(out)[1]);
  assert.deepEqual(config, { worldKey: 'eden', n: '</script>', v2Stream: '/s/eden/' });
  assert.ok(out.endsWith('<title>x</title></head></html>'));
  for (const other of ['<html><head></head></html>', '<script>window.__simConfig=[1]</script>', '<script>window.__simConfig={bad}</script>']) assert.equal(withV2Stream(other, '/s/eden/'), other);
});

test('#4177: a rollback removes the published views, and a re-route whose snapshot read fails serves none of them', async t => {
  const dir = mkdtempSync(new URL('o4177-static-', scratch)), routesFile = join(dir, 'routes.json'), staticDir = join(dir, 'static');
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const routed = (canonical) => writeFileSync(routesFile, JSON.stringify({ schema: 'souls/world-routes/1', worlds: { eden: { gateway: 'http://127.0.0.1:7312', stream: '/s/eden/', canonical } } }));
  const fence = cutoverFence({ binding: { oldWorldId: 'eden-1', canonicalSlug: 'eden', routesFile, clientDir: join(dir, 'client'), staticDir } }), w = { slug: 'eden', worldId: 'eden-1' };
  const old = (path) => ({ status: path === '/v1/scene' || path === '/v1/world/snapshot' ? 200 : 404, body: Buffer.from(JSON.stringify({ path, at: 'first routing' })) });
  const served = () => { let body = null; const res = { writeHead: () => ({ end: (b) => { body = String(b); } }) };
    return fence.handle({ method: 'GET' }, res, w, new URL('http://x/w/eden/v1/world/snapshot')) ? body : null; };
  routed(true);
  assert.deepEqual(Object.keys((await fence.publish(w, old)).files), ['scene.json', 'snapshot.json']);
  assert.match(served(), /first routing/);
  routed(false);
  assert.equal(fence.v2Stream(w), null);
  assert.deepEqual(readdirSync(staticDir), [], 'rolled back: nothing left');
  routed(true);
  await assert.rejects(fence.publish(w, (path) => (path === '/v1/world/snapshot' ? { status: 503, body: Buffer.from('{}') } : old(path))), /cutover.static-snapshot-unavailable/);
  assert.deepEqual(readdirSync(staticDir), [], 'a failed publish leaves nothing to serve');
  assert.equal(served(), null, 'the snapshot falls through to the live old view');
});
test('24 Nov: a static folder the launcher cannot write holds the views in memory; the page reads them the same, and a rollback drops them', async t => {
  const dir = mkdtempSync(new URL('static-ro-', scratch)), routesFile = join(dir, 'routes.json'), staticDir = join(dir, 'static');
  mkdirSync(staticDir); chmodSync(staticDir, 0o555);
  t.after(() => { chmodSync(staticDir, 0o755); rmSync(dir, { recursive: true, force: true }); });
  // read-only as the unit's sandbox makes it (EROFS there; EACCES here). Root writes past a mode: then a file stands in its place
  let ro = staticDir;
  try { writeFileSync(join(staticDir, 'probe'), ''); rmSync(join(staticDir, 'probe')); writeFileSync(join(dir, 'file'), ''); ro = join(dir, 'file', 'static'); } catch { /* read-only, as wanted */ }
  const routed = (canonical) => writeFileSync(routesFile, JSON.stringify({ schema: 'souls/world-routes/1', worlds: { eden: { gateway: 'http://127.0.0.1:7312', stream: '/s/eden/', canonical } } }));
  const fence = cutoverFence({ binding: { oldWorldId: 'eden-1', canonicalSlug: 'eden', routesFile, clientDir: join(dir, 'client'), staticDir: ro } }), w = { slug: 'eden', worldId: 'eden-1' };
  let reads = 0;
  const hash = 'c'.repeat(64);   // the scene's capture: a freshly loaded old world answers it 404 (W4 prep), so it must be served
  const old = (path) => { reads++; return { status: path === '/v1/scene' || path === '/v1/world/snapshot' ? 200 : 404, body: Buffer.from(JSON.stringify({ path, at: 'held', ...(path === '/v1/scene' ? { renderSceneRef: { hash } } : {}) })) }; };
  const ask = (path) => { let out = null; const res = { writeHead: (status, headers) => ({ end: (b) => { out = { status, headers, body: String(b) }; } }) };
    return fence.handle({ method: 'GET' }, res, w, new URL(`http://x/w/eden${path}`)) ? out : null; };
  routed(true);
  const m = await fence.publish(w, old);
  assert.deepEqual(Object.keys(m.files), ['scene.json', 'snapshot.json']);
  assert.match(m.unwritable, /^.+: E[A-Z]+$/, 'the flight that held them names the folder and why, for the launcher\'s one log line');
  const got = ask('/v1/world/snapshot');
  assert.equal(got.status, 200); assert.equal(got.headers['x-souls-static'], 'published'); assert.match(got.body, /"at":"held"/, 'the page reads the held snapshot');
  assert.equal(ask('/v1/edge/items'), null, 'a view the old world did not answer: it answers live, as before');
  const capture = ask(`/v1/scenes/${hash}?world=eden-1`);
  assert.equal(capture.status, 200, 'the page\'s scenery from the held scene'); assert.equal(JSON.parse(capture.body).worldId, 'eden-1');
  const n = reads, again = await fence.publish(w, old);
  assert.equal(reads, n, 'once per routing: a later page arrival reads nothing again'); assert.equal(again.unwritable, undefined, 'and logs nothing again');
  routed(false);
  assert.equal(fence.v2Stream(w), null);
  routed(true);
  assert.equal(ask('/v1/world/snapshot'), null, 'rolled back: the held views are gone; a re-route publishes afresh');
});
test('W4 prep: a routed page\'s scenery is answered from the published scene, which the page verifies; any other hash passes through', async t => {
  const { captureRenderScene } = await import('../../packages/engine-contract/src/scene-capture.ts');
  const { decodeSceneCapturePublication } = await import('../../packages/protocol/src/scene-capture.ts');
  const dir = mkdtempSync(new URL('w4-scene-', scratch)), routesFile = join(dir, 'routes.json'), staticDir = join(dir, 'static');
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  writeFileSync(routesFile, JSON.stringify({ schema: 'souls/world-routes/1', worlds: { lab: { gateway: 'http://127.0.0.1:7312', stream: '/s/lab/', canonical: true } } }));
  const fence = cutoverFence({ binding: { oldWorldId: 'lab-1', canonicalSlug: 'lab', routesFile, clientDir: join(dir, 'client'), staticDir } }), w = { slug: 'lab', worldId: 'lab-1' };
  // the old world's /v1/scene answer: its render scene and that scene's reference (apps/server/src/http.ts)
  const scene = { scene: { name: 'lab' }, buildings: [{ file: 'hall.glb', p: [1, 0, 2] }], clock: { origin: 0, dayTicks: 72000 } };
  const ref = captureRenderScene('rules/1', scene).ref;
  const old = (path) => ({ status: path === '/v1/scene' || path === '/v1/world/snapshot' ? 200 : 404, body: Buffer.from(JSON.stringify(path === '/v1/scene' ? { ...scene, renderSceneRef: ref } : {})) });
  await fence.publish(w, old);
  const ask = (path) => { let out = null; const res = { writeHead: (status, headers) => ({ end: (b) => { out = { status, headers, body: String(b) }; } }) };
    return fence.handle({ method: 'GET' }, res, w, new URL(`http://x/w/lab${path}`)) ? out : null; };
  const got = ask(`/v1/scenes/${ref.hash}?world=lab-1`);
  assert.equal(got.status, 200); assert.equal(got.headers['x-souls-static'], 'published');
  const decoded = decodeSceneCapturePublication(JSON.parse(got.body));
  assert.equal(decoded.worldId, 'lab-1'); assert.deepEqual(decoded.ref, ref, 'the page re-hashes the body and finds the scene it was named');
  assert.equal(ask(`/v1/scenes/${ref.hash}`).status, 200, 'without the world: as the old world answers');
  assert.equal(ask(`/v1/scenes/${'0'.repeat(64)}?world=lab-1`), null, 'another scene: the old world answers');
  assert.equal(ask(`/v1/scenes/${ref.hash}?world=other-1`), null, 'another world named: the old world answers');
});

test('W1: one binding file, two worlds: each switches and turns back alone, its page names its own stream and static folder', async t => {
  const dir = mkdtempSync(new URL('w1-two-worlds-', scratch)), data = join(dir, 'data'), file = join(dir, 'binding.json'), routes = join(dir, 'routes.json');
  const client = join(dir, 'client'), bodies = join(dir, 'bodies'), webDir = join(dir, 'web');
  for (const d of [data, client, bodies, webDir]) mkdirSync(d, { recursive: true });
  writeFileSync(join(webDir, 'index.html'), '<!doctype html><html><head><title>Souls</title></head><body></body></html>');
  const described = (name, text) => { const bytes = Buffer.from(text); writeFileSync(join(client, name), bytes); return { name, bytes: bytes.length, sha256: createHash('sha256').update(bytes).digest('hex') }; };
  const files = [described('replica.js', 'test module'), described('replica_bg.wasm', 'test wasm')];
  writeFileSync(join(client, 'soul-client.json'), JSON.stringify(listing(described, files)));
  writeFileSync(join(bodies, 'bodies.json'), '{"format":"souls/bodies/1","bodies":[]}');
  const worlds = ['eden', 'mars'].map(slug => ({ slug, name: slug, template: 'empty', createdAt: 1, owner: 'synthetic-owner' }));
  writeFileSync(join(data, 'worlds.json'), JSON.stringify({ schema: 'world-launcher-registry/1', legacyBases: [], worlds }));
  const staticOf = (slug) => join(dir, `origin/s/${slug}/static`);
  // Eden's binding file as installed today: one world, read unchanged
  const { v2Switch } = await import('./v2-switch.mjs');
  v2Switch({ binding: file, slug: 'eden', stream: '/s/eden/', routes, client, staticDir: staticOf('eden'), bodies });
  const edenOnly = JSON.parse(readFileSync(file, 'utf8'));
  assert.equal(edenOnly.canonicalSlug, 'eden', 'one world bound: the file stays one world\'s'); assert.equal(Object.hasOwn(edenOnly, 'worlds'), false);
  const P = await testPort(3), base = `http://127.0.0.1:${P}`, fake = new URL('./fake-world.mjs', import.meta.url).pathname;
  const launcher = await openLauncher({ port: P, range: [P + 1, P + 2], dataDir: data, webDir, eager: 0, base: '/', log: () => {}, cutoverBindingFile: file,
    command: (w, port) => ({ cmd: process.execPath, args: [fake], env: { ...process.env, WORLD_KEY: w.slug, PORT: String(port), FAKE_ACT: '1' } }) });
  t.after(async () => { await launcher.close(); rmSync(dir, { recursive: true, force: true }); });
  const page = async (slug) => JSON.parse(/<script>window\.__simConfig=(\{.*?\})<\/script>/.exec(await (await fetch(`${base}/w/${slug}/`, { headers: { accept: 'text/html' } })).text())[1]);
  const act = (slug) => fetch(`${base}/w/${slug}/v1/edge/act`, { method: 'POST', headers: { 'content-type': 'application/json', authorization: 'Bearer sim_s_soul1_secret' }, body: '{}' });
  const settle = () => new Promise(r => setTimeout(r, 1100)); // the launcher looks at the binding file once a second

  assert.equal((await page('eden')).v2Stream, '/s/eden/', 'Eden switched'); assert.equal(launcher.pool.status('eden').status, 'stopped', 'D2b: with no old process');
  assert.equal(Object.hasOwn(await page('mars'), 'v2Stream'), false, 'Mars not bound: its page names no stream');
  assert.equal((await act('mars')).status, 200, 'Mars still acts on the old engine');
  assert.equal((await act('eden')).status, 409, 'Eden refuses old acts');

  // a second world is added: it shares the routes, client and bodies folders, never Eden's static folder
  assert.throws(() => v2Switch({ binding: file, slug: 'mars', stream: '/s/mars/', staticDir: staticOf('eden') }), /cutover.binding-invalid/, 'one static folder per world');
  v2Switch({ binding: file, slug: 'mars', stream: '/s/mars/', staticDir: staticOf('mars') });
  const both = JSON.parse(readFileSync(file, 'utf8'));
  assert.equal(both.schema, 'souls/cutover-binding/2'); assert.deepEqual(both.worlds.map(b => [b.canonicalSlug, b.oldWorldId, b.routesFile === routes]), [['eden', 'eden-1', true], ['mars', 'mars-1', true]]);
  await settle();
  const mars = await page('mars');
  assert.equal(mars.v2Stream, '/s/mars/', 'Mars names its own stream'); assert.equal(mars.v2Bodies, '/w/mars/v2/bodies/');
  assert.equal((await page('eden')).v2Stream, '/s/eden/', 'Eden unchanged');
  assert.equal((await act('mars')).status, 409);
  assert.equal((await (await fetch(`${base}/__sim/op/cutover`)).json()).worlds.map(w => [w.canonicalSlug, w.active]).join(), 'eden,true,mars,true');

  // --back for one world returns that one only
  assert.throws(() => v2Switch({ binding: file, back: true }), /v2-switch.slug-needed/, 'two bound: the slug is needed');
  v2Switch({ binding: file, back: true, slug: 'eden' });
  const edenBack = await page('eden');
  assert.equal(Object.hasOwn(edenBack, 'v2Stream'), false, 'Eden back on the old engine');
  assert.equal((await act('eden')).status, 200, 'Eden acts on the old engine again');
  assert.equal((await page('mars')).v2Stream, '/s/mars/', 'Mars still switched');
  assert.equal((await act('mars')).status, 409);
  const table = JSON.parse(readFileSync(routes, 'utf8')).worlds;
  assert.deepEqual([table.eden.canonical, table.mars.canonical], [false, true]);
});

test('D2: a world with only a new-engine route is served at /w/<slug>/ by the old page, with no old process, and listed', async t => {
  const dir = mkdtempSync(new URL('d2-route-only-', scratch)), data = join(dir, 'data'), file = join(dir, 'binding.json'), routes = join(dir, 'routes.json');
  const client = join(dir, 'client'), bodies = join(dir, 'bodies'), web = join(dir, 'web');
  for (const d of [data, client, bodies, web]) mkdirSync(d, { recursive: true });
  const described = (name, text) => { const bytes = Buffer.from(text); writeFileSync(join(client, name), bytes); return { name, bytes: bytes.length, sha256: createHash('sha256').update(bytes).digest('hex') }; };
  const files = [described('replica.js', 'test module'), described('replica_bg.wasm', 'test wasm')];
  writeFileSync(join(client, 'soul-client.json'), JSON.stringify(listing(described, files)));
  // #6398: the pin's copy the release lays beside the set (v2/client/pin.mjs `served`)
  writeFileSync(join(client, 'release.json'), JSON.stringify({ version: '3.0.0', sha256: 'a'.repeat(64), bytes: 1, kit: { version: '2.2', protocol: 2 }, minVersion: '2.9.0',
    supported: [{ version: '2.9.0', sha256: 'b'.repeat(64), bytes: 1 }], world: { release: '0.159', protocol: 2, kit: '2.2' } }));
  writeFileSync(join(bodies, 'bodies.json'), '{"format":"souls/bodies/1","bodies":[]}');
  writeFileSync(join(web, 'index.html'), '<!doctype html><html><head><title>Souls</title><link rel="canonical" href="https://example.test/"></head><body><div id="root"></div></body></html>');
  writeFileSync(join(data, 'worlds.json'), JSON.stringify({ schema: 'world-launcher-registry/1', legacyBases: [], worlds: [{ slug: 'eden', name: 'Eden', template: 'empty', createdAt: 1, owner: 'synthetic-owner' }] }));
  const { v2Switch } = await import('./v2-switch.mjs');
  v2Switch({ binding: file, slug: 'eden', stream: '/s/eden/', routes, client, staticDir: join(dir, 'static-eden'), bodies });
  // #6530: the site-wide stream CDN, as stream-cdn-switch.mjs --default on writes it
  writeFileSync(file, JSON.stringify({ ...JSON.parse(readFileSync(file, 'utf8')), streamOriginDefault: 'https://stream.soul.game' }));
  // four more routes, none bound and none in the registry: two routed to the new engine, one only previewed, one archived
  const table = JSON.parse(readFileSync(routes, 'utf8'));
  const route = (stream, more = {}) => ({ gateway: 'http://127.0.0.1:1', stream, history: stream.replace('/s/', '/s/h-'), ...more });
  table.worlds.fresh = route('/s/fresh/', { canonical: true }); table.worlds.quiet = route('/s/quiet/', { canonical: true });
  table.worlds.draft = route('/s/draft/', { canonical: false }); table.worlds.gone = route('/s/gone/', { canonical: true, archived: true });
  writeFileSync(routes, JSON.stringify(table));
  // the directory's world list names them; quiet is unlisted
  const { createServer } = await import('node:http');
  const directory = createServer((req, res) => res.writeHead(req.url === '/v1/worlds' ? 200 : 404, { 'content-type': 'application/json' })
    .end(JSON.stringify({ worlds: [{ name: 'fresh', label: 'Fresh Fields', template: 'empty', creator: 'abc:1', made: 1700000000, souls: 3, activities: 1 }, { name: 'quiet', label: 'Quiet', unlisted: true }] })));
  const D = await testPort(1); await new Promise(r => directory.listen(D, '127.0.0.1', r));
  const P = await testPort(3), base = `http://127.0.0.1:${P}`, fake = new URL('./fake-world.mjs', import.meta.url).pathname, started = [];
  const launcher = await openLauncher({ port: P, range: [P + 1, P + 2], dataDir: data, eager: 0, base: '/', log: () => {}, cutoverBindingFile: file, webDir: web, v2DirectoryUrl: `http://127.0.0.1:${D}`,
    command: (w, port) => { started.push(w.slug); return { cmd: process.execPath, args: [fake], env: { ...process.env, WORLD_KEY: w.slug, PORT: String(port) } }; } });
  t.after(async () => { await launcher.close(); directory.close(); rmSync(dir, { recursive: true, force: true }); });
  const get = (path, headers = {}) => fetch(`${base}${path}`, { headers: { accept: 'text/html', ...headers } });
  const config = (html) => JSON.parse(/<script>window\.__simConfig=(\{.*?\})<\/script>/.exec(html)[1]);

  const list = await (await get('/__sim/worlds.json', { accept: 'application/json' })).json();
  const fresh = list.worlds.find(w => w.slug === 'fresh');
  assert.equal(fresh?.name, 'Fresh Fields', 'listed under its directory label'); assert.equal(fresh.engine, 'new'); assert.equal(fresh.url, '/w/fresh/?dev=1');
  assert.deepEqual(list.worlds.map(w => w.slug).sort(), ['eden', 'fresh'], 'the unlisted, previewed and archived routes are not listed');
  assert.equal(fresh.souls, 3, '26 Nov: the Souls in it now, from the directory\'s row');
  assert.equal(fresh.activities, 1, '#6808: its started joint activities, from the directory\'s row');

  const page = await get('/w/fresh/');
  assert.equal(page.status, 200); assert.equal(page.headers.get('x-souls-engine'), 'new');
  const html = await page.text(), c = config(html);
  assert.match(html, /<title>Fresh Fields · Souls<\/title>/); assert.match(html, /<link rel="canonical" href="http:\/\/127\.0\.0\.1:\d+\/w\/fresh\/">/);
  // 27 Nov: the world's clock when the page was sent, before any script reads it, so the first frame has the world's light
  const sent = /<head[^>]*><script>window\.__simWorldClock="([^"]+)";<\/script>/.exec(html)?.[1];
  assert.ok(sent && Math.abs(Date.parse(`${sent}Z`) - Date.parse(`${newEngineClock()}Z`)) < 60_000, `the page's world clock: ${sent}`);
  assert.deepEqual([c.worldKey, c.worldPath, c.worldId, c.worldName, c.worldEngine, c.authProvider, c.devAuth], ['fresh', '/w/fresh', 'v2:fresh', 'Fresh Fields', true, 'dev', true]);
  assert.deepEqual([c.v2Stream, c.v2History, c.v2Bodies, c.v2Gateway, c.v2Directory], ['/s/fresh/', '/s/h-fresh/', '/w/fresh/v2/bodies/', '/w/fresh/v2/ws', '/']);
  assert.equal(c.v2StreamOrigin, 'https://stream.soul.game', '#6530 A2: a world placed in the routes table reads its stream through the CDN from its first page, no hand step');
  const { soulClient, world, ...routed } = await (await get('/w/fresh/v1/config', { accept: 'application/json' })).json();
  assert.equal(soulClient?.version, '3.0.0'); assert.deepEqual(routed, c, 'its /v1/config is the page\'s config, beside its client');
  // #6398 A1: the world's window over the client's own soul-client.json (which names none), and the world itself
  assert.deepEqual([soulClient.minVersion, soulClient.supported], ['2.9.0', ['2.9.0']]);
  assert.deepEqual(world, { release: '0.159', protocol: 2, kit: '2.2' });
  assert.equal((await get('/w/fresh/release.json')).status === 200, false, 'the pin\'s copy is not a served file');
  assert.equal((await get('/w/fresh/eden.mjs')).status, 200, 'its client is the binding\'s');
  assert.equal(await (await get('/w/fresh/v2/bodies/bodies.json')).text(), '{"format":"souls/bodies/1","bodies":[]}', 'its bodies are the binding\'s');
  const act = await fetch(`${base}/w/fresh/v1/edge/act`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: '{}' });
  assert.equal(act.status, 409); assert.equal((await act.json()).code, 'world.new-engine');
  const scene = await get('/w/fresh/v1/scene', { accept: 'application/json' });
  assert.equal(scene.status, 404); assert.equal((await scene.json()).code, 'world.new-engine', 'an old view is not here: the page draws from the stream');
  assert.equal((await get('/w/quiet/')).headers.get('x-robots-tag')?.includes('noindex'), true, 'an unlisted world is served, not indexed');
  for (const slug of ['draft', 'gone', 'nowhere']) assert.equal((await get(`/w/${slug}/`)).status, 404, `${slug}: not routed to the new engine`);
  assert.deepEqual(started, [], 'no old world process was started');

  // the route turned back off: the world leaves the page and the list at once
  table.worlds.fresh.canonical = false; writeFileSync(routes, JSON.stringify(table));
  assert.equal((await get('/w/fresh/')).status, 404);
  assert.equal((await (await get('/__sim/worlds.json', { accept: 'application/json' })).json()).worlds.some(w => w.slug === 'fresh'), false);
});

test('a routed world whose views are published gets its page and reads without its old process; with none published (D2b) too', async t => {
  // live, 24 Nov: with --unload-still the bare web page went out (no inline config); the page then read /v1/config, which
  // a routed world answers with the new client's fields only, and said "There is no world at this address". #4561 then
  // loaded the old world for its page (about 3 s); the page now is the launcher's own, and its views never wake it
  const dir = mkdtempSync(new URL('unloaded-routed-', scratch)), data = join(dir, 'data'), clientDir = join(dir, 'served'), routesFile = join(dir, 'routes.json'), webDir = join(dir, 'web');
  mkdirSync(data); mkdirSync(clientDir); mkdirSync(join(webDir, 'assets'), { recursive: true });
  writeFileSync(join(webDir, 'index.html'), '<!doctype html><html><head><title>Souls</title><link rel="canonical" href="https://x/"></head><body></body></html>');
  writeFileSync(join(webDir, 'assets', 'app.js'), 'console.log(1)');
  const described = (name, text) => { const bytes = Buffer.from(text); writeFileSync(join(clientDir, name), bytes); return { name, bytes: bytes.length, sha256: createHash('sha256').update(bytes).digest('hex') }; };
  const client = described('eden.mjs', 'served fixture bytes'), skill = described('skill.md', 'test skill');
  const files = [described('replica.js', 'test module'), described('replica_bg.wasm', 'test wasm')];
  writeFileSync(join(clientDir, 'soul-client.json'), JSON.stringify({ ...client, contract: 'souls-v2/1', version: '3.0.0', skill, files: [client, skill, ...files] }));
  const worlds = [{ slug: 'eden', worldId: 'eden-original-1' }, { slug: 'other' }].map(w => ({ ...w, name: w.slug, template: 'empty', createdAt: 1, owner: 'synthetic-owner' }));
  writeFileSync(join(data, 'worlds.json'), JSON.stringify({ schema: 'world-launcher-registry/1', legacyBases: ['/worlds'], worlds }));
  writeFileSync(routesFile, JSON.stringify({ schema: 'souls/world-routes/1', worlds: { eden: { gateway: 'http://127.0.0.1:7312', stream: '/s/eden/', canonical: true } } }));
  const P = await testPort(3), base = `http://127.0.0.1:${P}`;
  const fake = new URL('./fake-world.mjs', import.meta.url).pathname;
  const launcher = await openLauncher({ port: P, range: [P + 1, P + 2], dataDir: data, webDir, eager: 0, base: '/', log: () => {}, unloadStill: true, keepAlive: false, prewarm: false, stillEveryMs: 1e9, stillAlarmMs: 1e9,
    cutoverBinding: { oldWorldId: 'eden-original-1', canonicalSlug: 'eden', routesFile, clientDir, staticDir: join(dir, 'origin/s/eden/static') },
    command: (w, port) => ({ cmd: process.execPath, args: [fake], env: { ...process.env, WORLD_KEY: w.slug, PORT: String(port) } }) });
  t.after(async () => { await launcher.close(); rmSync(dir, { recursive: true, force: true }); });
  const page = (slug) => fetch(`${base}/w/${slug}/`, { headers: { accept: 'text/html' } });
  const view = (path, headers = {}) => fetch(`${base}/w/eden${path}`, { headers });
  assert.equal((await fetch(`${base}/w/eden/assets/app.js`)).status, 200, 'the build\'s files still come from here');
  assert.equal(launcher.pool.status('eden').status, 'stopped', 'and load nothing');
  // views published before (as a page of the running old world publishes them; kept on disk across restarts)
  const staticDir = join(dir, 'origin/s/eden/static'); mkdirSync(staticDir, { recursive: true });
  // its things as the old model names them: a dome with its authored meaning and viewpoint (turned 90 degrees), a pond
  // with none (found by a search), and a cup on a table (not at the root: never a place)
  const published = JSON.stringify({ contract: 'world/1', seq: 490, buildsRev: 3, defs: [{ name: 'eden-dome', version: 1, size: { box: [6, 4, 8] } }],
    entities: [{ id: 'e_1', def: 'eden-dome@1', in: { parent: 'world' }, name: 'eden-dome', p: [10, 0, 20], r: Math.PI / 2, about: { title: 'Eden Dome', what: 'A glass dome over a garden.', viewpoint: { eye: [0, 2, 5], at: [0, 1, 0] } } },
      { id: 'e_2', def: 'core-pond@1', in: { parent: 'world' }, name: 'garden-pond', p: [-4, 0, 3], r: 0 },
      { id: 'e_3', def: 'core-cup@1', in: { parent: 'e_1', slot: 'top' }, name: 'cup', p: [0, 0], r: 0, about: { title: 'Cup' } }] });
  writeFileSync(join(staticDir, 'snapshot.json'), published);
  writeFileSync(join(staticDir, 'manifest.json'), JSON.stringify({ schema: 'souls/old-static/1', world: 'eden', oldWorldId: 'eden-original-1', stream: '/s/eden/', files: { 'snapshot.json': {} } }));
  const eden = await page('eden');
  assert.equal(eden.status, 200); assert.notEqual(eden.headers.get('x-sim-cache'), 'unloaded', 'not the bare web page');
  assert.equal(eden.headers.get('x-souls-engine'), 'new', 'the launcher\'s page of a moved world');
  const config = JSON.parse(/<script>window\.__simConfig=(\{.*?\})<\/script>/.exec(await eden.text())?.[1] ?? 'null');
  assert.deepEqual([config?.worldKey, config?.worldId, config?.worldPath, config?.v2Stream, config?.v2Gateway], ['eden', 'eden-original-1', '/w/eden', '/s/eden/', '/w/eden/v2/ws']);
  // its /v1/config is that page config (every field an old world's gives) beside the served client's, without the old process
  const routed = await view('/v1/config');
  assert.equal(routed.status, 200); const { soulClient, ...pageConfig } = await routed.json();
  assert.equal(soulClient?.version, '3.0.0'); assert.deepEqual(pageConfig, config, 'the route answers what the page inlines');
  assert.deepEqual([config.accountAuthRequired, config.inviteRequired, config.accountApproval, config.soulProfile, config.authReady, config.worldEngine, config.worldName], [false, false, null, null, true, true, 'eden']);
  for (const k of ['authProvider', 'publicUrl', 'worldURL', 'instructionsURL', 'devAuth', 'build']) assert.ok(k in config, k);
  const snap = await view('/v1/world/snapshot?defs=ref&cols=1&v=k1');
  assert.equal(snap.status, 200); assert.equal(snap.headers.get('x-souls-static'), 'published'); assert.equal(snap.headers.get('x-defs-ref'), null, 'the plain snapshot, for the wire form');
  assert.equal(await snap.text(), published);
  // a view the old world did not publish: answered here, not by waking it
  for (const path of ['/v1/scene', '/v1/kernel']) { const r = await view(path); assert.equal(r.status, 404, path); assert.equal((await r.json()).code, 'world.new-engine', path); }
  // live, 24 Nov: the page's polled old reads answered 404 (Mars); they answer here in the old process's shapes
  const visitors = await view('/v1/world/visitors');   // apps/server http.ts: a world without travel; SoulTravel.tsx stops asking
  assert.equal(visitors.status, 200); assert.deepEqual(await visitors.json(), { contract: 'travel/1', world: 'eden-original-1', available: false, open: false, visitors: [], recent: [] });
  const seq = await view('/v1/world/seq');   // god/routes.ts, from the published snapshot: the page's heartbeat never resyncs for nothing
  assert.equal(seq.status, 200); assert.deepEqual(await seq.json(), { seq: 490, entities: 3, builds: 3 });
  // god/context-views.ts: Explore's places, from the published snapshot (the model the new engine's world came from)
  const context = await view('/v1/world/context');
  assert.equal(context.status, 200); const c = await context.json();
  assert.deepEqual([c.contract, c.revision, c.source, c.scope, c.total, c.nextCursor], ['world-context/1', 490, 'authored-meaning', 'semantic', 1, null]); assert.match(c.listingRevision, /^[0-9a-f]{64}$/);
  const round = (v) => v.map((n) => Math.round(n * 1000) / 1000);
  const [dome] = c.targets;
  assert.deepEqual([c.targets.length, dome.ref, dome.title, dome.what, round(dome.point), dome.radius, dome.enclosed], [1, 'e_1', 'Eden Dome', 'A glass dome over a garden.', [10, 2, 20], 5, false], 'the dome, at half its height, its radius half its diagonal');
  assert.deepEqual([round(dome.viewpoint.eye), round(dome.viewpoint.at)], [[15, 2, 20], [10, 1, 20]], 'its viewpoint carried out of its turned frame');
  const pond = await (await view('/v1/world/context?q=POND')).json();   // #7927: a search lists places, never a thing with no authored meaning
  assert.deepEqual([pond.scope, pond.total, pond.targets.map((t) => [t.ref, t.title])], ['search-all', 0, []]);
  const dome2 = await (await view('/v1/world/context?q=garden')).json();   // found by its description
  assert.deepEqual(dome2.targets.map((t) => t.ref), ['e_1']);
  const exact = await (await view('/v1/world/context?ref=e_2')).json();
  assert.deepEqual([exact.scope, exact.targets.map((t) => t.ref)], ['exact', ['e_2']]);
  assert.equal((await view('/v1/world/context?q=cup')).status, 200); assert.equal((await (await view('/v1/world/context?q=cup')).json()).total, 0, 'a thing on another is not a place');
  const stale = await view(`/v1/world/context?cursor=${'0'.repeat(64)}:100`);
  assert.equal(stale.status, 409, 'a cursor of another listing'); assert.equal((await stale.json()).code, 'context.changed');
  const me = await view('/v1/me', { authorization: 'Bearer dev:ada' });   // its sign-in, as a world's with no old twin
  assert.equal(me.status, 200); assert.equal((await me.json()).me?.userId, 'dev:ada');
  const anon = await view('/v1/me'); assert.equal(anon.status, 401); assert.equal((await anon.json()).code, 'signin-required');
  assert.equal(launcher.pool.status('eden').status, 'stopped', 'the page and its reads loaded nothing');
  // D2b: none published for its stream (a fresh move, or views held in memory before a restart): the same launcher's page,
  // drawn from its stream alone (0.135 W2, the world's own defs since #4588); its old world is never loaded for it
  rmSync(join(staticDir, 'manifest.json'));
  const fresh = await page('eden');
  assert.equal(fresh.status, 200); assert.equal(fresh.headers.get('x-souls-engine'), 'new', 'the launcher\'s page');
  assert.equal(JSON.parse(/<script>window\.__simConfig=(\{.*?\})<\/script>/.exec(await fresh.text())?.[1] ?? 'null')?.v2Stream, '/s/eden/');
  const unpublished = await view('/v1/world/snapshot?defs=ref&cols=1');
  assert.equal(unpublished.status, 404); assert.equal((await unpublished.json()).code, 'world.new-engine', 'the page draws from its stream');
  const empty = await (await view('/v1/world/context')).json();
  assert.deepEqual([empty.revision, empty.targets], [0, []], 'Explore: no places (revision 0), not "temporarily unavailable"');
  assert.equal(launcher.pool.status('eden').status, 'stopped', 'its old world was not loaded');
  // a world not routed keeps the unloaded page (#2304 A3)
  const other = await page('other');
  assert.equal(other.headers.get('x-sim-cache'), 'unloaded'); assert.equal(launcher.pool.status('other').status, 'stopped');
});

test('D2b: a moved world never gets an old process: page, views, reads, Explore, sockets, crawlers and keep-alive, with its old binary absent', async t => {
  const dir = mkdtempSync(new URL('d2b-no-old-', scratch)), data = join(dir, 'data'), clientDir = join(dir, 'served'), routesFile = join(dir, 'routes.json'), webDir = join(dir, 'web');
  mkdirSync(data); mkdirSync(clientDir); mkdirSync(webDir);
  writeFileSync(join(webDir, 'index.html'), '<!doctype html><html><head><title>Souls</title><link rel="canonical" href="https://x/"></head><body></body></html>');
  const described = (name, text) => { const bytes = Buffer.from(text); writeFileSync(join(clientDir, name), bytes); return { name, bytes: bytes.length, sha256: createHash('sha256').update(bytes).digest('hex') }; };
  const files = [described('replica.js', 'test module'), described('replica_bg.wasm', 'test wasm')];
  writeFileSync(join(clientDir, 'soul-client.json'), JSON.stringify(listing(described, files)));
  // eden is the newest world, so a start's wake-recent and the keep-alive would pick it first
  const worlds = [{ slug: 'eden', createdAt: 2, souls: 23, entities: 5020 }, { slug: 'other', createdAt: 1 }].map(w => ({ ...w, name: w.slug, template: 'empty', owner: 'synthetic-owner' }));
  writeFileSync(join(data, 'worlds.json'), JSON.stringify({ schema: 'world-launcher-registry/1', legacyBases: [], worlds }));
  writeFileSync(routesFile, JSON.stringify({ schema: 'souls/world-routes/1', worlds: { eden: { gateway: 'http://127.0.0.1:1', stream: '/s/eden/', canonical: true } } }));
  // the directory's world list counts the Souls in eden now (worldd's health.json, read by directoryd's list)
  const { createServer } = await import('node:http');
  let directoryAsked = 0;
  const directory = createServer((req, res) => { directoryAsked += req.url === '/v1/worlds'; res.writeHead(req.url === '/v1/worlds' ? 200 : 404, { 'content-type': 'application/json' }).end(JSON.stringify({ worlds: [{ name: 'eden', label: 'Eden', souls: 4, activities: 2 }] })); });
  const D = await testPort(1); await new Promise(r => directory.listen(D, '127.0.0.1', r));
  t.after(() => directory.close());
  const P = await testPort(3), base = `http://127.0.0.1:${P}`, fake = new URL('./fake-world.mjs', import.meta.url).pathname, asked = [];
  // the old world's program is not there: any start of eden's old process would be a spawn of a missing file
  const missing = join(dir, 'no-such-old-server');
  const launcher = await openLauncher({ port: P, range: [P + 1, P + 2], dataDir: data, webDir, base: '/', log: () => {}, eager: 4, keepAlive: true, keepAliveMs: 30, prewarm: false,
    cutoverBinding: { oldWorldId: 'eden-1', canonicalSlug: 'eden', routesFile, clientDir }, v2DirectoryUrl: `http://127.0.0.1:${D}`,
    command: (w, port) => { asked.push(w.slug); return w.slug === 'eden' ? { cmd: missing, args: [] } : { cmd: process.execPath, args: [fake], env: { ...process.env, WORLD_KEY: w.slug, PORT: String(port) } }; } });
  t.after(async () => { await launcher.close(); rmSync(dir, { recursive: true, force: true }); });
  const get = (path, headers = {}) => fetch(`${base}/w/eden${path}`, { headers });
  const page = await get('/', { accept: 'text/html' });
  assert.equal(page.status, 200); assert.equal(page.headers.get('x-souls-engine'), 'new');
  const bot = await get('/', { accept: 'text/html', 'user-agent': 'Googlebot/2.1' });
  assert.equal(bot.status, 200, 'a crawler gets the same page'); assert.equal(bot.headers.get('x-souls-engine'), 'new');
  for (const path of ['/v1/world/snapshot?defs=ref&cols=1', '/v1/scene', '/v1/kernel', '/v1/items', '/v1/world/souls']) {
    const r = await get(path); assert.equal(r.status, 404, path); assert.equal((await r.json()).code, 'world.new-engine', path);
  }
  // #6198: MCP is the chat-app connector's, behind the front door: here it is not found, never the old world's endpoint
  const mcp = await fetch(`${base}/w/eden/mcp`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: '{}' });
  assert.equal(mcp.status, 404); assert.equal((await mcp.json()).code, 'mcp.not-here');
  // the page's polled reads are never a 404, with nothing published either (the release walk fails on any same-origin 404)
  for (const path of ['/v1/world/visitors', '/v1/world/context', '/v1/world/context?q=pond']) assert.equal((await get(path)).status, 200, path);
  const seq = await get('/v1/world/seq'); assert.equal(seq.status, 200); assert.deepEqual(await seq.json(), { seq: 0, entities: 0 }, 'nothing published: seq 0');
  assert.equal((await get('/v1/me', { authorization: 'Bearer dev:ada' })).status, 200);
  const views = await fetch(`${base}/w/eden/v1/world/context/views`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: '{"refs":["r1"]}' });
  assert.equal(views.status, 200, 'Explore\'s place pictures: never a 404, and nothing asked of an old process');
  assert.deepEqual(await views.json(), { views: [{ ref: 'r1', status: 'unavailable', draw: 'page' }] }, 'a place with no kept picture: the page draws it itself (place-shots.mjs)');
  const act = await fetch(`${base}/w/eden/v1/edge/act`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: '{}' });
  assert.equal(act.status, 409);
  // its old live socket is never opened either
  const { connect } = await import('node:net');
  const upgrade = await new Promise((resolve) => { const s = connect(P, '127.0.0.1', () => s.write(`GET /w/eden/v1/ws HTTP/1.1\r\nHost: x\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: ${Buffer.alloc(16).toString('base64')}\r\n\r\n`)); let got = ''; s.on('data', (d) => { got += d; }); s.on('close', () => resolve(got)); s.on('error', () => resolve(got)); });
  assert.doesNotMatch(upgrade, /^HTTP\/1\.1 101/, 'no socket to an old world');
  // the site's own pages and the world list need no world process
  const listed = (await (await fetch(`${base}/__sim/worlds.json`)).json()).worlds.find(w => w.slug === 'eden');
  // (#6381: its route's gateway, port 1, answers nothing, so it is listed as not answering, never as an asleep old world)
  assert.deepEqual([listed?.status, listed?.engine], ['not-answering', 'new'], 'listed on the new engine by its gateway, not asleep');
  // 26 Nov: the registry's 23 is the old engine's count (the homepage showed "Eden 2026 · 23 Souls" while Explore listed 4):
  // the card shows the Souls in it now, the directory's count, and no "things" figure from the old engine
  assert.deepEqual([listed.souls, listed.entities], [4, null], 'the new engine\'s Souls, not the old engine\'s 23 Souls and 5020 things');
  // #6808: a moved world's started joint activities are its directory row's; a world the old engine runs counts none
  const all = (await (await fetch(`${base}/__sim/worlds.json`)).json()).worlds;
  assert.deepEqual(all.map(w => [w.slug, w.activities]).sort(), [['eden', 2], ['other', null]]);
  // the list asks the directory at most every 10 s, whatever the page asks
  for (let i = 0; i < 20; i++) await fetch(`${base}/__sim/worlds.json`).then(r => r.arrayBuffer());
  assert.equal(directoryAsked, 1, 'twenty more lists, no more asks of the directory');
  // wake-recent at start and the keep-alive have had their turns: they keep other living, never eden
  for (let i = 0; i < 100 && launcher.pool.status('other').status !== 'running'; i++) await new Promise(r => setTimeout(r, 20));
  await new Promise(r => setTimeout(r, 200));
  assert.equal(launcher.pool.status('other').status, 'running', 'a world not moved is still kept living');
  assert.deepEqual(asked.filter(s => s === 'eden'), [], 'eden\'s old process was never started');
  assert.equal(launcher.pool.status('eden').status, 'stopped');
});

test('#6381: a new-engine world is listed running only while its gateway answers; its seq is never the old engine\'s', async t => {
  const dir = mkdtempSync(new URL('6381-status-', scratch)), data = join(dir, 'data'), clientDir = join(dir, 'served'), routesFile = join(dir, 'routes.json'), webDir = join(dir, 'web');
  mkdirSync(data); mkdirSync(clientDir); mkdirSync(webDir);
  writeFileSync(join(webDir, 'index.html'), '<!doctype html><html><head><title>Souls</title></head><body></body></html>');
  const described = (name, text) => { const bytes = Buffer.from(text); writeFileSync(join(clientDir, name), bytes); return { name, bytes: bytes.length, sha256: createHash('sha256').update(bytes).digest('hex') }; };
  writeFileSync(join(clientDir, 'soul-client.json'), JSON.stringify(listing(described, [described('replica.js', 'test module'), described('replica_bg.wasm', 'test wasm')])));
  // eden: moved (bound), with the old engine's seq in the registry; fresh: no old twin. Each has its own gatewayd.
  writeFileSync(join(data, 'worlds.json'), JSON.stringify({ schema: 'world-launcher-registry/1', legacyBases: [], worlds: [{ slug: 'eden', name: 'Eden', template: 'empty', createdAt: 1, owner: 'synthetic-owner', seq: 14540 }] }));
  const { createServer } = await import('node:http');
  const asked = { eden: 0, fresh: 0 };
  const gatewayd = async (name) => { const s = createServer((req, res) => { asked[name]++; res.writeHead(404).end(); }); const port = await testPort(1); await new Promise(r => s.listen(port, '127.0.0.1', r)); return { s, port }; };
  const eden = await gatewayd('eden'), fresh = await gatewayd('fresh');
  writeFileSync(routesFile, JSON.stringify({ schema: 'souls/world-routes/1', worlds: {
    eden: { gateway: `http://127.0.0.1:${eden.port}`, stream: '/s/eden/', canonical: true },
    fresh: { gateway: `http://127.0.0.1:${fresh.port}`, stream: '/s/fresh/', canonical: true } } }));
  const directory = createServer((req, res) => res.writeHead(req.url === '/v1/worlds' ? 200 : 404, { 'content-type': 'application/json' }).end(JSON.stringify({ worlds: [{ name: 'eden', label: 'Eden' }, { name: 'fresh', label: 'Fresh' }] })));
  const D = await testPort(1); await new Promise(r => directory.listen(D, '127.0.0.1', r));
  const P = await testPort(3), base = `http://127.0.0.1:${P}`, lookMs = 100;
  const launcher = await openLauncher({ port: P, range: [P + 1, P + 2], dataDir: data, webDir, base: '/', log: () => {}, eager: 0, prewarm: false, gatewayLookMs: lookMs,
    cutoverBinding: { oldWorldId: 'eden-1', canonicalSlug: 'eden', routesFile, clientDir }, v2DirectoryUrl: `http://127.0.0.1:${D}`,
    command: () => { throw Error('no old world is started here'); } });
  t.after(async () => { await launcher.close(); for (const s of [eden.s, fresh.s, directory]) s.close(); rmSync(dir, { recursive: true, force: true }); });
  const list = async () => Object.fromEntries((await (await fetch(`${base}/__sim/worlds.json`)).json()).worlds.map(w => [w.slug, w]));
  const one = async (slug) => (await (await fetch(`${base}/__sim/worlds/${slug}`)).json()).world;
  const row = (w) => [w?.status, w?.state, w?.engine];
  // a due look runs behind the last answer: the list says what it found once it has answered
  const until = async (ok) => { let l; for (let i = 0; i < 50 && !ok(l = await list()); i++) await new Promise(r => setTimeout(r, 10)); return l; };

  let l = await list();
  assert.deepEqual([row(l.eden), row(l.fresh)], [['running', 'running', 'new'], ['running', 'running', 'new']], 'both gateways answer: running');
  assert.equal(l.eden.seq, null, 'A3: the registry\'s 14540 is the old engine\'s seq, not this world\'s');
  assert.equal(l.fresh.seq, null);
  // the gateway is asked at most once a look, whatever the page asks
  for (let i = 0; i < 10; i++) await list();
  assert.equal(asked.eden, 1, 'ten more lists within a look: no more asks of the gateway');

  // eden's gatewayd stops: once the look is due, the list (and the world's own row) says so
  await new Promise(r => eden.s.close(r)); eden.s.closeAllConnections?.();
  await new Promise(r => setTimeout(r, lookMs + 20));
  l = await until((l) => l.eden.status !== 'running');
  assert.deepEqual(row(l.eden), ['not-answering', 'not-answering', 'new'], 'A2: a moved world whose gateway is stopped is not listed running');
  assert.deepEqual(row(await one('eden')), ['not-answering', 'not-answering', 'new']);
  assert.deepEqual(row(l.fresh), ['running', 'running', 'new'], 'the other world is unaffected');

  // fresh's too, then eden's comes back
  await new Promise(r => fresh.s.close(r)); fresh.s.closeAllConnections?.();
  const back = createServer((req, res) => res.writeHead(404).end()); await new Promise(r => back.listen(eden.port, '127.0.0.1', r)); t.after(() => back.close());
  await new Promise(r => setTimeout(r, lookMs + 20));
  l = await until((l) => l.eden.status === 'running' && l.fresh.status !== 'running');
  assert.deepEqual([row(l.eden), row(l.fresh)], [['running', 'running', 'new'], ['not-answering', 'not-answering', 'new']], 'a world without an old twin, stopped: not running; eden back: running');
  assert.deepEqual(row(await one('fresh')), ['not-answering', 'not-answering', 'new']);
});

test('D2b: the child pool refuses a moved world: ensure answers new-engine, and a handover releases its old process and starts none', async () => {
  const { ChildPool, UNLOADED } = await import('./children.mjs');
  const dir = mkdtempSync(new URL('d2b-pool-', scratch)), spawned = [];
  try {
    const pool = new ChildPool({ root: dir, range: [1, 1], logDir: join(dir, 'logs'), pidFile: join(dir, 'children.json'), prewarm: true, refuse: (w) => w.slug === 'eden',
      command: (w) => { spawned.push(w.slug); return { cmd: join(dir, 'no-such-old-server'), args: [] }; } });
    await assert.rejects(pool.ensure({ slug: 'eden' }), (e) => e.code === 'new-engine');
    pool.adopt({ slug: 'eden' }, { port: 1 });   // the previous launcher's process of a world since moved
    let released = 0;
    assert.equal(await pool.takeOver('eden', async () => { released++; }), UNLOADED, 'released, then not started here');
    assert.deepEqual([released, spawned, pool.status('eden').status], [1, [], 'stopped']);
    await assert.rejects(pool.ensure({ slug: 'eden' }), (e) => e.code === 'new-engine');
    await pool.closeAll();
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

test('#4159: a binding naming the stream CDN gives the routed page v2StreamOrigin; a malformed one refuses the binding', () => {
  const dir = mkdtempSync(new URL('stream-cdn-', scratch).pathname);
  try {
    const routesFile = join(dir, 'worlds.json');
    writeFileSync(routesFile, JSON.stringify({ schema: 'souls/world-routes/1', worlds: { eden: { stream: '/s/eden/', canonical: true } } }));
    const valid = { oldWorldId: 'eden-1', canonicalSlug: 'eden', routesFile, clientDir: join(dir, 'client') };
    for (const bad of ['http://stream.soul.game', 'https://stream.soul.game/', 'https://stream.soul.game/s/', '//stream.soul.game', 'https://', 'stream.soul.game', 'https://Stream.soul.game', 7])
      assert.throws(() => cutoverFence({ binding: { ...valid, v2StreamOrigin: bad } }), /cutover.binding-invalid/, String(bad));
    const w = { slug: 'eden' };
    assert.equal(cutoverFence({ binding: valid }).v2Fields(w).v2StreamOrigin, undefined, 'none named: the page reads its own origin');
    const named = cutoverFence({ binding: { ...valid, v2StreamOrigin: 'https://stream.soul.game' } });
    assert.equal(named.v2Stream(w), '/s/eden/', 'the stream path is unchanged');
    assert.equal(named.v2Fields(w).v2StreamOrigin, 'https://stream.soul.game');
    assert.match(withV2Stream('<script>window.__simConfig={"worldKey":"eden"}</script>', named.v2Stream(w), named.v2Fields(w)), /"v2StreamOrigin":"https:\/\/stream\.soul\.game"/, 'written into the page');
    assert.equal(named.v2Fields({ slug: 'other' }), null, 'another world is never given it');
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

test('#6530: with the site-wide default, every routed world reads its stream from the CDN, bound or not; false turns one off', () => {
  const dir = mkdtempSync(new URL('stream-cdn-default-', scratch).pathname);
  try {
    const routesFile = join(dir, 'worlds.json'), CDN = 'https://stream.soul.game';
    writeFileSync(routesFile, JSON.stringify({ schema: 'souls/world-routes/1', worlds: { eden: { stream: '/s/eden/', canonical: true }, mars: { stream: '/s/mars/', canonical: true },
      fresh: { stream: '/s/fresh/', canonical: true }, quiet: { stream: '/s/quiet/', canonical: true } } }));
    const eden = { oldWorldId: 'eden-1', canonicalSlug: 'eden', routesFile, clientDir: join(dir, 'client') }, mars = { ...eden, oldWorldId: 'mars-1', canonicalSlug: 'mars' };
    const list = { schema: 'souls/cutover-binding/2', worlds: [eden, mars] };
    const origin = (fence, w) => fence.v2Fields(w)?.v2StreamOrigin ?? null;
    const W = { eden: { slug: 'eden' }, mars: { slug: 'mars' }, fresh: { worldId: 'v2:fresh' }, quiet: { worldId: 'v2:quiet' } };
    // today: only a world named in its own binding; a created world never
    const none = cutoverFence({ binding: list });
    assert.deepEqual(Object.values(W).map((w) => origin(none, w)), [null, null, null, null]);
    assert.equal(none.v2Fields(W.fresh).v2World, 'fresh', 'a created world is routed: only the stream origin is missing');
    const on = cutoverFence({ binding: { ...list, streamOriginDefault: CDN } });
    assert.deepEqual(Object.values(W).map((w) => origin(on, w)), [CDN, CDN, CDN, CDN], 'A1: the default reaches bound and created worlds');
    assert.match(withV2Stream('<script>window.__simConfig={"worldKey":"fresh"}</script>', on.v2Stream(W.fresh), on.v2Fields(W.fresh)), /"v2StreamOrigin":"https:\/\/stream\.soul\.game"/, 'written into the created world\'s page');
    const off = cutoverFence({ binding: { ...list, worlds: [eden, { ...mars, v2StreamOrigin: false }], streamOriginDefault: CDN, routeOnlyWorlds: { quiet: { v2StreamOrigin: false } } } });
    assert.deepEqual(Object.values(W).map((w) => origin(off, w)), [CDN, null, CDN, null], 'false, by binding or by name, keeps that world on its own origin');
    // the one world's binding, as installed, carries the site setting on itself
    assert.deepEqual([origin(cutoverFence({ binding: { ...eden, streamOriginDefault: CDN } }), W.fresh), origin(cutoverFence({ binding: { ...eden, v2StreamOrigin: false, streamOriginDefault: CDN } }), W.eden)], [CDN, null]);
    // false: the owner's off (stream-cdn-switch.mjs --default off), which a release keeps; a world named on keeps its own
    const siteOff = cutoverFence({ binding: { ...list, worlds: [{ ...eden, v2StreamOrigin: CDN }, mars], streamOriginDefault: false } });
    assert.deepEqual(Object.values(W).map((w) => origin(siteOff, w)), [CDN, null, null, null], 'off site-wide: only a world named on');
    for (const bad of [{ streamOriginDefault: 'http://stream.soul.game' }, { streamOriginDefault: true }, { streamOriginDefault: null }, { routeOnlyWorlds: [] }, { routeOnlyWorlds: { fresh: { v2StreamOrigin: 'stream.soul.game' } } },
      { routeOnlyWorlds: { fresh: { firstLoadOrigin: 'https://cdn.soul.game' } } }, { routeOnlyWorlds: { 'Not A Slug': {} } }, { worlds: [{ ...eden, v2StreamOrigin: true }] }])
      assert.throws(() => cutoverFence({ binding: { ...list, ...bad } }), /cutover.binding-invalid/, JSON.stringify(bad));
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

test('#6530: binding another world, or binding one again, keeps the site-wide stream default (v2-switch.mjs)', async () => {
  const dir = mkdtempSync(new URL('stream-cdn-rebind-', scratch).pathname);
  try {
    const file = join(dir, 'binding.json'), routes = join(dir, 'routes.json'), client = join(dir, 'client'), CDN = 'https://stream.soul.game';
    mkdirSync(client); writeFileSync(join(client, 'replica.js'), 'test module'); writeFileSync(join(client, 'replica_bg.wasm'), 'test wasm');
    const { v2Switch } = await import('./v2-switch.mjs'), { defaulted, streamOriginOf } = await import('./stream-cdn-switch.mjs');
    const read = () => JSON.parse(readFileSync(file, 'utf8')), on = () => writeFileSync(file, JSON.stringify(defaulted(read(), true)));
    v2Switch({ binding: file, slug: 'eden', stream: '/s/eden/', routes, client, staticDir: join(dir, 'static-eden'), unit: false });
    on();
    v2Switch({ binding: file, slug: 'eden', unit: false });
    assert.equal(read().streamOriginDefault, CDN, 'the one world bound again');
    v2Switch({ binding: file, slug: 'mars', stream: '/s/mars/', staticDir: join(dir, 'static-mars'), unit: false });
    const list = read();
    assert.deepEqual([list.streamOriginDefault, list.worlds.map((w) => Object.hasOwn(w, 'streamOriginDefault'))], [CDN, [false, false]], 'a one-world file become a list: the default at its top, on no world');
    v2Switch({ binding: file, slug: 'moon', stream: '/s/moon/', staticDir: join(dir, 'static-moon'), unit: false });
    v2Switch({ binding: file, slug: 'mars', unit: false });
    assert.deepEqual(['eden', 'mars', 'moon'].map((s) => streamOriginOf(read(), s)), [CDN, CDN, CDN], 'a list rebound: every world still follows it');
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

test('#4986: the routed page is told of the replica on the asset CDN only once the launcher has seen both files there', async () => {
  const dir = mkdtempSync(new URL('replica-cdn-', scratch).pathname);
  try {
    const routesFile = join(dir, 'worlds.json'), clientDir = join(dir, 'client');
    mkdirSync(clientDir);
    writeFileSync(routesFile, JSON.stringify({ schema: 'souls/world-routes/1', worlds: { eden: { stream: '/s/eden/', canonical: true }, fresh: { stream: '/s/fresh/', canonical: true } } }));
    writeFileSync(join(clientDir, 'replica.js'), 'test module'); writeFileSync(join(clientDir, 'replica_bg.wasm'), 'test wasm');
    const version = createHash('sha256').update('test module').update('test wasm').digest('hex').slice(0, 16);
    const valid = { oldWorldId: 'eden-1', canonicalSlug: 'eden', routesFile, clientDir }, w = { slug: 'eden' }, CDN = 'https://cdn.soul.game';
    for (const bad of ['http://cdn.soul.game', 'https://cdn.soul.game/', 'https://cdn.soul.game/assets/', 'cdn.soul.game', 7])
      assert.throws(() => cutoverFence({ binding: { ...valid, firstLoadOrigin: bad } }), /cutover.binding-invalid/, String(bad));
    const asked = [], settle = () => new Promise((r) => setTimeout(r, 5));
    let clock = 0, there = {};
    const headers = (name) => ({ 'content-type': name.endsWith('.wasm') ? 'application/wasm' : 'text/javascript; charset=utf-8', 'cache-control': 'public, max-age=31536000, immutable' });
    const fetcher = async (url, init) => {
      asked.push([init.method, url]);
      const name = url.split('/').pop(), a = there[name];
      if (a === 'down') throw Error('unreachable');
      return new Response(null, a ? { status: 200, headers: { ...headers(name), ...a } } : { status: 404 });
    };
    // no CDN named: never asked, never told
    const plain = cutoverFence({ binding: valid, fetcher, now: () => clock });
    assert.equal(plain.v2Fields(w).v2ReplicaCdn, undefined); assert.equal(plain.v2Fields(w).v2Replica, `/w/eden/v2/replica/${version}/replica.js`);
    await settle(); assert.deepEqual(asked, []);
    const fence = cutoverFence({ binding: { ...valid, firstLoadOrigin: CDN }, fetcher, now: () => clock });
    const cdn = () => fence.v2Fields(w).v2ReplicaCdn;
    // not mirrored yet: the page keeps this host's copy, and the CDN is asked again only a minute later
    assert.equal(cdn(), undefined); await settle();
    assert.deepEqual(asked, [['HEAD', `${CDN}/assets/replica/${version}/replica.js`], ['HEAD', `${CDN}/assets/replica/${version}/replica_bg.wasm`]]);
    assert.equal(cdn(), undefined); await settle(); assert.equal(asked.length, 2, 'not asked again within the minute');
    // one file there, a file a browser would not take (wrong type, not immutable), or the CDN unreachable: not told
    for (const partial of [{ 'replica.js': {} }, { 'replica.js': {}, 'replica_bg.wasm': { 'content-type': 'application/octet-stream' } }, { 'replica.js': { 'cache-control': 'no-store' }, 'replica_bg.wasm': {} }, { 'replica.js': 'down', 'replica_bg.wasm': {} }]) {
      there = partial; clock += 60_000;
      assert.equal(cdn(), undefined); await settle(); assert.equal(cdn(), undefined, JSON.stringify(partial));
    }
    // both there: told from the next page on, with this host's copy still named beside it; never asked again
    there = { 'replica.js': {}, 'replica_bg.wasm': {} }; clock += 60_000;
    assert.equal(cdn(), undefined, 'the page that started the look still gets this host\'s copy'); await settle();
    assert.equal(cdn(), `${CDN}/assets/replica/${version}/replica.js`);
    assert.equal(fence.v2Fields(w).v2Replica, `/w/eden/v2/replica/${version}/replica.js`);
    const n = asked.length; clock += 600_000; cdn(); await settle(); assert.equal(asked.length, n);
    assert.match(withV2Stream('<script>window.__simConfig={"worldKey":"eden"}</script>', fence.v2Stream(w), fence.v2Fields(w)), new RegExp(`"v2ReplicaCdn":"https://cdn\\.soul\\.game/assets/replica/${version}/replica\\.js"`), 'written into the page');
    // a world with no old twin reads the same replica, so its page is told too
    assert.equal(fence.v2Fields({ slug: 'fresh', worldId: 'v2:fresh' }).v2ReplicaCdn, `${CDN}/assets/replica/${version}/replica.js`);
    // a new release's replica is a new version: this host's copy again until that one is seen on the CDN
    writeFileSync(join(clientDir, 'replica_bg.wasm'), 'next wasm'); there = {};
    assert.equal(cdn(), undefined); await settle(); assert.equal(cdn(), undefined);
    assert.notEqual(fence.v2Fields(w).v2Replica, `/w/eden/v2/replica/${version}/replica.js`);
  } finally { rmSync(dir, { recursive: true, force: true }); }
});

test('bound body assets preserve admitted URLs, exact bytes and the world/upload fences', t => {
  const dir=mkdtempSync(new URL('bound-body-',scratch)), routesFile=join(dir,'routes.json'), bodiesDir=join(dir,'bodies');
  t.after(()=>rmSync(dir,{recursive:true,force:true})); mkdirSync(join(bodiesDir,'models'),{recursive:true});
  const route=canonical=>writeFileSync(routesFile,JSON.stringify({schema:'souls/world-routes/1',worlds:{lab:{canonical,stream:'/s/lab/'}}})); route(true);
  const bytes=Buffer.from('exact previously admitted model bytes'), hash=createHash('sha256').update(bytes).digest('hex'), file=join(bodiesDir,'models',hash+'.glb');writeFileSync(file,bytes);
  const fence=cutoverFence({binding:{oldWorldId:'lab-1',canonicalSlug:'lab',routesFile,clientDir:join(dir,'client'),bodiesDir}}), world={slug:'lab',worldId:'lab-1'};
  const path=`/v1/edge/body/assets/body_${hash}.glb`;
  const ask=(path,method='GET',w=world)=>{let result;const res={writeHead(status,headers){result={status,headers};return this;},end(body){result.body=body;return this;},setHeader(){}};
    return fence.handle({method},res,w,new URL('http://x/w/lab'+path))?result:null;};
  const got=ask(path);assert.equal(got.status,200);assert.deepEqual(got.body,bytes);assert.equal(got.headers['content-type'],'model/gltf-binary');
  const head=ask(path,'HEAD');assert.equal(head.status,200);assert.equal(head.body,undefined);assert.equal(head.headers['content-length'],bytes.length);
  assert.equal(ask(path,'GET',{slug:'other',worldId:'other-1'}),null);
  route(false);assert.equal(ask(path),null);route(true);
  assert.equal(ask(path,'POST').status,409,'existing new-engine mutation fence stays authoritative');
  for(const [p,m] of [[path+'?x=1','GET'],[path.replace(hash,'f'.repeat(64)),'GET'],[path.replace(hash,'INVALID'),'GET'],['/v1/edge/body/assets/../secret.glb','GET']])assert.equal(ask(p,m),null);
  writeFileSync(file,'damaged');assert.equal(ask(path).status,503,'present corrupted bytes cannot fall back to a different model');
  rmSync(file);assert.equal(ask(path),null,'missing package model preserves ordinary upload handling');
});


test('canonical appearance is immutable, active-world/stream/hash fenced and read-only',t=>{
 const dir=mkdtempSync(new URL('appearance-',scratch)),routesFile=join(dir,'routes.json'),file=join(dir,'appearance.json');t.after(()=>rmSync(dir,{recursive:true,force:true}));
 const route=(canonical,stream='/s/lab/')=>writeFileSync(routesFile,JSON.stringify({schema:'souls/world-routes/1',worlds:{lab:{canonical,stream}}}));route(true);
 const bytes=Buffer.from('{"public":"appearance"}'),hash=createHash('sha256').update(bytes).digest('hex');writeFileSync(file,bytes);
 const fence=cutoverFence({binding:{oldWorldId:'lab-1',canonicalSlug:'lab',routesFile,clientDir:join(dir,'client'),appearance:{file,sha256:hash,world:'lab',stream:'/s/lab/'}}}),w={slug:'lab',worldId:'lab-1'},path=`/v2/appearance/${hash}.json`;
 const ask=(p=path,method='GET',world=w)=>{let result;const res={writeHead(status,headers){result={status,headers};return this;},end(body){result.body=body;return this;},setHeader(){}};return fence.handle({method},res,world,new URL('http://x/w/lab'+p))?result:null;};
 assert.deepEqual(fence.v2Fields(w).v2Appearance,{url:'/w/lab'+path,sha256:hash,world:'lab',stream:'/s/lab/'});
 assert.deepEqual(ask().body,bytes);assert.equal(ask(''+path,'HEAD').body,undefined);assert.equal(ask().status,200);assert.equal(ask(path,'POST').status,409);
 assert.equal(ask(path,'GET',{slug:'other',worldId:'other-1'}),null);route(false);assert.equal(ask(),null);route(true);
 assert.equal(ask(path+'?x=1').status,404);assert.equal(ask(path.replace(hash,'f'.repeat(64))).status,404);
 route(true,'/s/changed/');assert.equal(fence.v2Fields(w).v2Appearance,undefined);assert.equal(ask().status,404);route(true);
 writeFileSync(file,'corrupt');assert.equal(ask().status,503);rmSync(file);assert.equal(ask().status,503);
});

test('#6341: a new-engine world serves every file its release lists, and a newly listed one, with no list of names here', async t => {
  const dir = mkdtempSync(new URL('served-list-', scratch)), data = join(dir, 'data'), file = join(dir, 'binding.json'), routes = join(dir, 'routes.json');
  const client = join(dir, 'client'), bodies = join(dir, 'bodies'), web = join(dir, 'web');
  for (const d of [data, client, bodies, web]) mkdirSync(d, { recursive: true });
  const described = (name, text) => { const bytes = Buffer.from(text); writeFileSync(join(client, name), bytes); return { name, bytes: bytes.length, sha256: createHash('sha256').update(bytes).digest('hex') }; };
  // a release's served set from 0.2.0: both names of the client, its check lines, the safety page
  const files = ['creator.md', 'eden.mjs.sha256', 'instructions.md', 'replica.js', 'replica_bg.wasm', 'safety.md', 'soul.mjs', 'soul.mjs.sha256'].map((n) => described(n, `bytes of ${n}`));
  const set = listing(described, files), write = (s) => writeFileSync(join(client, 'soul-client.json'), JSON.stringify(s));
  write(set);
  writeFileSync(join(bodies, 'bodies.json'), '{"format":"souls/bodies/1","bodies":[]}');
  writeFileSync(join(web, 'index.html'), '<!doctype html><html><head><title>Souls</title></head><body></body></html>');
  writeFileSync(join(data, 'worlds.json'), JSON.stringify({ schema: 'world-launcher-registry/1', legacyBases: [], worlds: [{ slug: 'eden', name: 'Eden', template: 'empty', createdAt: 1, owner: 'synthetic-owner' }] }));
  const { v2Switch } = await import('./v2-switch.mjs');
  v2Switch({ binding: file, slug: 'eden', stream: '/s/eden/', routes, client, staticDir: join(dir, 'static-eden'), bodies });
  const table = JSON.parse(readFileSync(routes, 'utf8'));
  table.worlds.fresh = { gateway: 'http://127.0.0.1:1', stream: '/s/fresh/', history: '/s/h-fresh/', canonical: true };
  writeFileSync(routes, JSON.stringify(table));
  const P = await testPort(3), base = `http://127.0.0.1:${P}`, fake = new URL('./fake-world.mjs', import.meta.url).pathname;
  const launcher = await openLauncher({ port: P, range: [P + 1, P + 2], dataDir: data, eager: 0, base: '/', log: () => {}, cutoverBindingFile: file, webDir: web,
    command: (w, port) => ({ cmd: process.execPath, args: [fake], env: { ...process.env, WORLD_KEY: w.slug, PORT: String(port) } }) });
  t.after(async () => { await launcher.close(); rmSync(dir, { recursive: true, force: true }); });
  const get = (path) => fetch(`${base}/w/fresh${path}`, { headers: { accept: 'application/json' } });
  const answers = async (name) => { const r = await get(`/${name}`); return [r.status, Buffer.from(await r.arrayBuffer())]; };
  for (const { name } of set.files) assert.deepEqual(await answers(name), [200, readFileSync(join(client, name))], name);
  for (const [name, type] of [['safety.md', /markdown/], ['soul.mjs', /javascript/], ['soul.mjs.sha256', /text\/plain/], ['replica_bg.wasm', /wasm/]]) assert.match((await get(`/${name}`)).headers.get('content-type'), type, name);
  // #8156: /llms.txt is the launcher's page about the world, linking the instructions, never the instructions themselves
  const llms = await get('/llms.txt'), page = await llms.text();
  assert.equal(llms.status, 200); assert.match(llms.headers.get('content-type'), /markdown/);
  assert.ok(page.startsWith('# ') && page.includes('/w/fresh/instructions.md') && page.includes('/w/fresh/creator.md') && page.includes('/w/fresh/ (in a browser, no sign-in)'), page);
  assert.notEqual(page, readFileSync(join(client, 'instructions.md'), 'utf8'));
  // what the list does not name falls through to today's answers
  for (const path of ['/nowhere.md', '/soul-client.json', '/node_modules/x/package.json']) {
    const r = await get(path); assert.equal(r.status, 404, path); assert.equal((await r.json()).code, 'world.new-engine', path);
  }
  // one more file in the release's list is served, with no code change; a name with a slash never is
  const more = described('later.md', 'a page a later release adds'), nested = { ...more, name: 'node_modules/x/package.json' };
  mkdirSync(join(client, 'node_modules/x'), { recursive: true }); writeFileSync(join(client, 'node_modules/x/package.json'), '{}');
  write({ ...set, files: [...set.files, more, nested] });
  assert.deepEqual(await answers('later.md'), [200, Buffer.from('a page a later release adds')]);
  assert.equal((await get('/node_modules/x/package.json')).status, 404);
  // a listed file that is missing: the fence says the client is unavailable
  rmSync(join(client, 'later.md'));
  const gone = await get('/later.md'); assert.equal(gone.status, 503); assert.equal((await gone.json()).code, 'cutover.client-unavailable');
});

test('#6537: the fence gives the launcher a gateway to dial only where the one check (world-machines.mjs) accepts it: 127.0.0.1 here as before, its machine\'s listed address elsewhere', t => {
  const dir = mkdtempSync(new URL('machines-', scratch)), routesFile = join(dir, 'routes.json'), machines = join(dir, 'machines.json');
  const env = { SOULS_MACHINES: process.env.SOULS_MACHINES, SOULS_MACHINE: process.env.SOULS_MACHINE, SOULS_MACHINES_OWNER: process.env.SOULS_MACHINES_OWNER };
  t.after(() => { rmSync(dir, { recursive: true, force: true }); for (const [k, v] of Object.entries(env)) if (v === undefined) delete process.env[k]; else process.env[k] = v; });
  const row = (gateway, machine) => ({ gateway, stream: '/s/x/', canonical: true, ...(machine ? { machine } : {}) });
  writeFileSync(routesFile, JSON.stringify({ schema: 'souls/world-routes/1', worlds: {
    lab: row('http://localhost:7312'), near: row('http://127.0.0.1:7313', 'm1'), far: row('http://10.0.0.2:7314', 'm2'), stray: row('http://10.0.0.9:7315', 'm2'), bare: row('http://10.0.0.2:7316'),
    odd: row('https://127.0.0.1:7317'), crossed: row('http://127.0.0.1:7318', 'm2'), portless: row('http://10.0.0.2', 'm2'), second: row('http://127.0.0.2:7319'), six: row('http://[::1]:7320'), plain: row('http://127.0.0.1:7321') } }));
  const fence = cutoverFence({ binding: { oldWorldId: 'lab-1', canonicalSlug: 'lab', routesFile, clientDir: join(dir, 'client') } });
  const dials = () => Object.fromEntries(['lab', 'near', 'far', 'stray', 'bare', 'odd', 'crossed', 'portless', 'second', 'six', 'plain'].map((slug) => { const a = fence.agent(slug, '/v2/ws'); return [slug, a?.port ? `${a.host}:${a.port}` : null]; }));
  const none = { near: null, far: null, stray: null, bare: null, odd: null, crossed: null, portless: null, second: null, six: null };
  // no machines list: exactly what the launcher dialled before the list existed: 127.0.0.1, for `127.0.0.1` or `localhost`
  // with a port, and no other loopback address; a route that names a machine is refused
  process.env.SOULS_MACHINES = join(dir, 'none.json'); delete process.env.SOULS_MACHINE; process.env.SOULS_MACHINES_OWNER = String(process.getuid());
  const before = { ...none, lab: '127.0.0.1:7312', plain: '127.0.0.1:7321' };
  assert.deepEqual(dials(), before);
  assert.deepEqual(fence.gatewayAt({ slug: 'lab', worldId: 'lab-1' }), { host: '127.0.0.1', port: 7312 }, 'the world list\'s look asks the same place');
  // a list: this machine's worlds at 127.0.0.1, another machine's at its listed address, anything else nowhere
  writeFileSync(machines, JSON.stringify({ schema: 'souls/machines/1', machines: { m1: { address: '10.0.0.1', memory_bytes: 2 ** 36, accepts: false }, m2: { address: '10.0.0.2', memory_bytes: 2 ** 36, accepts: true } } }));
  chmodSync(machines, 0o644);
  process.env.SOULS_MACHINES = machines; process.env.SOULS_MACHINE = 'm1';
  assert.deepEqual(dials(), { ...before, near: '127.0.0.1:7313', far: '10.0.0.2:7314' });
  // a list that is refused (it does not name this machine; then one others may write; then one root does not own): said
  // by name, the worlds here are dialled as with no list, and a world that names a machine nowhere
  const said = [], error = console.error;
  console.error = (line) => said.push(String(line));
  try {
    process.env.SOULS_MACHINE = 'm7';
    assert.deepEqual(dials(), before);
    process.env.SOULS_MACHINE = 'm1'; chmodSync(machines, 0o666);
    process.env.SOULS_MACHINES_OWNER = `${process.getuid()} `;   // a new key, so the list is read again
    assert.deepEqual(dials(), before);
    chmodSync(machines, 0o644); process.env.SOULS_MACHINES_OWNER = String(process.getuid() + 1);
    assert.deepEqual(dials(), before);
  } finally { console.error = error; }
  assert.equal(said.length, 3, 'once for each refused list');
  assert.ok(said[0].includes('machines-unconfigured') && said[0].includes('not in the list'), said[0]);
  assert.ok(said[1].includes('machines-unconfigured') && said[1].includes('writable by its group or by others'), said[1]);
  assert.ok(said[2].includes('machines-unconfigured') && said[2].includes('not owned by'), said[2]);
});

test('#6537: a world on another listed machine is listed running while its gateway answers there, and its agents\' paths and socket reach that gateway', async t => {
  const dir = mkdtempSync(new URL('6537-launcher-', scratch)), data = join(dir, 'data'), clientDir = join(dir, 'served'), routesFile = join(dir, 'routes.json'), webDir = join(dir, 'web'), machines = join(dir, 'machines.json');
  mkdirSync(data); mkdirSync(clientDir); mkdirSync(webDir);
  writeFileSync(join(webDir, 'index.html'), '<!doctype html><html><head><title>Souls</title></head><body></body></html>');
  const described = (name, text) => { const bytes = Buffer.from(text); writeFileSync(join(clientDir, name), bytes); return { name, bytes: bytes.length, sha256: createHash('sha256').update(bytes).digest('hex') }; };
  writeFileSync(join(clientDir, 'soul-client.json'), JSON.stringify(listing(described, [described('replica.js', 'test module'), described('replica_bg.wasm', 'test wasm')])));
  writeFileSync(join(data, 'worlds.json'), JSON.stringify({ schema: 'world-launcher-registry/1', legacyBases: [], worlds: [{ slug: 'eden', name: 'Eden', template: 'empty', createdAt: 1, owner: 'synthetic-owner', seq: 1 }] }));
  const { createServer } = await import('node:http');
  // Machine 2's address here is the one address a test can always listen on and reach; machine 1's own (this machine's)
  // is one nothing listens on, so an answer can only have come from the address the list gives machine 2.
  const M2 = '127.0.0.1', asked = [];
  const far = createServer((req, res) => { asked.push(`${req.method} ${req.url}`); res.writeHead(req.url === '/v2/kinds' ? 200 : 404, { 'content-type': 'text/plain' }).end(req.url === '/v2/kinds' ? 'kinds of far' : ''); });
  far.on('upgrade', (req, socket) => { asked.push(`UPGRADE ${req.url}`); socket.end('HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\n'); });
  const farPort = await testPort(1); await new Promise(r => far.listen(farPort, M2, r));
  writeFileSync(machines, JSON.stringify({ schema: 'souls/machines/1', machines: { m1: { address: '10.255.255.1', memory_bytes: 2 ** 36, accepts: false }, m2: { address: M2, memory_bytes: 2 ** 36, accepts: true } } }));
  chmodSync(machines, 0o644);
  writeFileSync(routesFile, JSON.stringify({ schema: 'souls/world-routes/1', worlds: {
    eden: { gateway: 'http://127.0.0.1:1', stream: '/s/eden/', canonical: true },
    far: { machine: 'm2', gateway: `http://${M2}:${farPort}`, stream: '/s/w/far/', canonical: true },
    stray: { machine: 'm2', gateway: `http://10.255.255.9:${farPort}`, stream: '/s/w/stray/', canonical: true } } }));
  const env = { SOULS_MACHINES: process.env.SOULS_MACHINES, SOULS_MACHINE: process.env.SOULS_MACHINE, SOULS_MACHINES_OWNER: process.env.SOULS_MACHINES_OWNER };
  process.env.SOULS_MACHINES = machines; process.env.SOULS_MACHINE = 'm1'; process.env.SOULS_MACHINES_OWNER = String(process.getuid());
  const directory = createServer((req, res) => res.writeHead(req.url === '/v1/worlds' ? 200 : 404, { 'content-type': 'application/json' }).end(JSON.stringify({ worlds: [{ name: 'eden', label: 'Eden' }, { name: 'far', label: 'Far' }, { name: 'stray', label: 'Stray' }] })));
  const D = await testPort(1); await new Promise(r => directory.listen(D, '127.0.0.1', r));
  const P = await testPort(3), base = `http://127.0.0.1:${P}`;
  const launcher = await openLauncher({ port: P, range: [P + 1, P + 2], dataDir: data, webDir, base: '/', log: () => {}, eager: 0, prewarm: false, gatewayLookMs: 100,
    cutoverBinding: { oldWorldId: 'eden-1', canonicalSlug: 'eden', routesFile, clientDir }, v2DirectoryUrl: `http://127.0.0.1:${D}`,
    command: () => { throw Error('no old world is started here'); } });
  t.after(async () => { await launcher.close(); for (const s of [far, directory]) { s.close(); s.closeAllConnections?.(); } rmSync(dir, { recursive: true, force: true }); for (const [k, v] of Object.entries(env)) if (v === undefined) delete process.env[k]; else process.env[k] = v; });
  const list = async () => Object.fromEntries((await (await fetch(`${base}/__sim/worlds.json`)).json()).worlds.map(w => [w.slug, w]));
  const l = await list();
  assert.deepEqual([l.far?.status, l.far?.engine], ['running', 'new'], 'the world on machine 2 answers at machine 2\'s listed address: running');
  assert.ok(asked.includes('GET /'), 'the look asked the gateway on its machine');
  // an agent's path of that world, through the launcher's own relay, with a made-up host and forwarding headers
  const kinds = await fetch(`${base}/w/far/v2/kinds`, { headers: { authorization: 'Bearer soul-token', 'x-forwarded-host': '127.0.0.1:1', forwarded: 'host=127.0.0.1:1' } });
  assert.deepEqual([kinds.status, await kinds.text()], [200, 'kinds of far']);
  // its agents' socket
  const { connect } = await import('node:net');
  const upgraded = await new Promise((ok, fail) => { const c = connect(P, '127.0.0.1', () => c.write(`GET /w/far/v2/ws HTTP/1.1\r\nHost: 127.0.0.1:${P}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\r\n`)); let got = ''; c.on('data', d => { got += d; }); c.on('close', () => ok(got)); c.on('error', fail); });
  assert.match(upgraded, /^HTTP\/1\.1 101 /, 'the socket reached the gateway on machine 2');
  assert.ok(asked.includes('UPGRADE /v2/ws'));
  // a route that names machine 2 and points at an unlisted address is dialled nowhere
  if (l.stray) assert.equal(l.stray.status, 'not-answering');
  const stray = await fetch(`${base}/w/stray/v2/kinds`);
  assert.ok(stray.status === 503 || stray.status === 404, `stray: ${stray.status}`);
  assert.ok(asked.every((a) => !a.includes('stray')), 'nothing asked machine 2 for the stray world');
});

/** #7963: Eden's places as its published snapshot carries them: each `place` at the world root, by its name, at its
 *  position (a shape-only place has none: the origin), with its shape and params, and the `about` set on it after. */
function edenSnapshot() {
  const t = JSON.parse(readFileSync(new URL('../../worlds/templates/eden-2026.json', import.meta.url), 'utf8'));
  const ops = t.batches.flatMap((b) => b.ops ?? []), byId = new Map();
  for (const o of ops) if (o.op === 'place' && !o.in && typeof o.name === 'string') byId.set(o.name, { id: o.name, name: o.name, def: o.def, in: { parent: 'world' }, p: o.p ?? [0, 0, 0], r: o.r ?? 0, ...(o.shape ? { shape: o.shape } : {}), ...(o.params ? { params: o.params } : {}) });
  for (const o of ops) if (o.op === 'set' && o.about && byId.has(o.id)) byId.get(o.id).about = o.about;
  return { defs: [], entities: [...byId.values()] };
}

test('#7963: every place Eden lists stands on its own geometry: none at the origin, the decks over water on their decks', () => {
  const snap = edenSnapshot(), unread = [];
  const places = snapshotPlaces(snap, { unread: (d) => unread.push(d) });
  const byRef = new Map(places.map((p) => [p.target.ref, p.target])), ent = new Map(snap.entities.map((e) => [e.id, e]));
  assert.deepEqual(unread, [], 'every Eden place\'s shape is read');
  for (const p of places.filter((x) => x.shown)) {
    const e = ent.get(p.target.ref), atOrigin = Math.abs(p.target.point[0]) < 0.01 && Math.abs(p.target.point[2]) < 0.01;
    // the origin only when its own geometry is there: its shape spans it (Commons Field), or it stands there
    const pts = e.shape?.area ?? e.shape?.path, spans = pts && Math.min(...pts.map((q) => q[0])) <= 0 && Math.max(...pts.map((q) => q[0])) >= 0 && Math.min(...pts.map((q) => q[1])) <= 0 && Math.max(...pts.map((q) => q[1])) >= 0;
    assert.ok(!atOrigin || (pts ? spans : Math.hypot(e.p[0], e.p[2]) < 0.01), `${p.target.title} is listed at the origin: ${JSON.stringify(p.target.point)}`);
  }
  for (const ref of ['land-harbour-boardwalk', 'land-harbour-east-pier', 'land-harbour-west-pier', 'land-lighthouse-breakwater', 'land-park-pond-jetty', 'land-west-lake-jetty']) {
    const { point, radius } = byRef.get(ref), e = ent.get(ref), line = e.shape.path, half = e.params.width / 2;
    // on the deck: within its width of the line it is drawn along, at the deck's top
    const off = Math.min(...line.slice(1).map((b, i) => {
      const a = line[i], dx = b[0] - a[0], dz = b[1] - a[1], f = Math.max(0, Math.min(1, ((point[0] - a[0]) * dx + (point[2] - a[1]) * dz) / (dx * dx + dz * dz)));
      return Math.hypot(point[0] - a[0] - f * dx, point[2] - a[1] - f * dz);
    }));
    assert.ok(off <= half, `${ref}: ${JSON.stringify(point)} is ${off} m off its deck`);
    assert.equal(point[1], e.params.height, ref);
    assert.ok(radius >= Math.hypot(line[0][0] - line.at(-1)[0], line[0][1] - line.at(-1)[1]) / 2, `${ref}: its radius ${radius} holds the deck`);
  }
});

test('#7963: a place whose shape cannot be read is left out and named, never listed at its position', () => {
  const thing = (id, extra) => ({ id, def: 'core/x@1', in: { parent: 'world' }, name: id, p: [0, 0, 0], r: 0, about: { title: id }, ...extra });
  const unread = [];
  const places = snapshotPlaces({ defs: [], entities: [thing('road', { shape: { path: [[0, 10], [0, 30]] }, params: { width: 4 } }), thing('blob', { shape: { area: [['x', 1]] } }), thing('kiosk', {})] }, { unread: (d) => unread.push(d) });
  assert.deepEqual(places.map((p) => [p.target.ref, p.target.point]), [['road', [0, 0, 20]], ['kiosk', [0, 0.5, 0]]]);
  assert.equal(places[0].target.radius, 12, 'half its length and half its width');
  assert.deepEqual(unread, [{ code: 'place.geometry-unreadable', ref: 'blob' }]);
});
