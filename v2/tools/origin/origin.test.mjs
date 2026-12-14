// A1 of Engine v2 V2 (#2711): the origin's headers on a part, on the pointer and on a 404, as
// v2/docs/viewer-cache.md states them. Run: node --test v2/tools/origin/
import assert from 'node:assert/strict';
import { createHash, randomBytes } from 'node:crypto';
import { existsSync, readFileSync, readdirSync, mkdirSync, mkdtempSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { Agent, get, request } from 'node:http';
import { connect, createServer as createNetServer } from 'node:net';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { after, before, test } from 'node:test';
import { brotliDecompressSync, gunzipSync } from 'node:zlib';
import { COMPRESS_FROM, IMMUTABLE, REVALIDATE, TEXT, createOrigin, sharedFiles, watchedSender } from './origin.mjs';
import { joinedFor, readJoined } from '../../../apps/web/src/v2-engine/source/joined.ts';
import { readWorldRoutes } from './world-routes.mjs';
import { localAddresses, worldAddress } from '../../web/src/source/address.ts';
import { updateWorldRoute } from '../ops/proxy/route-config.mjs';
import { makeRoutes } from '../ops/proxy/routes.mjs';
import { pinnedClient } from '../../client/test/compat/pinned/source.mjs';
import { canonicalRows } from '../../web/src/home/list.ts';
// the address a pairing client reads, from the client people are served (#7364; gh's sign-in or GH_TOKEN)
const { pairAddress, worldOf } = await (await pinnedClient()).module('cli/souls.mjs');

const stream = 'ab12/cd-1/0/ef-2/0/everyone';
const part = Buffer.from([0xa1, 0x01, 0x07]);
let dir;
let server;
let base;

before(async () => {
  const scratch = fileURLToPath(new URL('../../../.local/', import.meta.url));
  mkdirSync(scratch, { recursive: true });
  dir = mkdtempSync(join(scratch, 'v2-origin-'));
  mkdirSync(join(dir, stream), { recursive: true });
  writeFileSync(join(dir, stream, '7'), part);
  writeFileSync(join(dir, stream, '7.text'), Buffer.from([0x80]));
  writeFileSync(join(dir, stream, '8.tmp'), part);
  writeFileSync(join(dir, stream, 'pointer'), Buffer.from([0xa0]));
  ({ server } = createOrigin(dir));
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
  base = `http://127.0.0.1:${server.address().port}/${stream}`;
});

after(() => {
  server.close();
  rmSync(dir, { recursive: true, force: true });
});

test('a part is public, kept a year, immutable, not transformed, with its SHA-256 as a strong ETag', async () => {
  const r = await fetch(`${base}/7`);
  assert.equal(r.status, 200);
  assert.equal(r.headers.get('cache-control'), 'public, max-age=31536000, immutable, no-transform');
  assert.equal(r.headers.get('etag'), `"${createHash('sha256').update(part).digest('hex')}"`);
  assert.equal(r.headers.get('content-type'), 'application/octet-stream');
  assert.deepEqual(Buffer.from(await r.arrayBuffer()), part);
});

test('W7 (#2826): a text file is kept a minute at most, so its words written again without a removed sentence reach every cache', async () => {
  const r = await fetch(`${base}/7.text`);
  assert.equal(r.status, 200);
  assert.equal(r.headers.get('cache-control'), 'public, max-age=60, no-transform');
  const purged = Buffer.from([0x80]);
  assert.equal(r.headers.get('etag'), `"${createHash('sha256').update(purged).digest('hex')}"`);
  // Written again (whole, then renamed, as a removal does): the next read answers the new bytes.
  writeFileSync(join(dir, stream, '7.text.tmp'), Buffer.from([0x81, 0x80]));
  renameSync(join(dir, stream, '7.text.tmp'), join(dir, stream, '7.text'));
  const again = await fetch(`${base}/7.text`);
  assert.deepEqual(Buffer.from(await again.arrayBuffer()), Buffer.from([0x81, 0x80]));
});

test('the pointer is kept for half a period, rounded up to the one whole second max-age can say', async () => {
  const r = await fetch(`${base}/pointer`);
  assert.equal(r.status, 200);
  assert.equal(r.headers.get('cache-control'), 'public, max-age=1, no-transform');
});

test('every 404 is no-store: a part not yet written, a temporary file, a query string, a path outside', async () => {
  for (const path of [`${base}/8`, `${base}/8.tmp`, `${base}/7?x=1`, `${base}/../../../../../../etc/hosts`]) {
    const r = await fetch(path);
    assert.equal(r.status, 404, path);
    assert.equal(r.headers.get('cache-control'), 'no-store', path);
  }
});

test('W18: installed origin config allowlists public fields, refuses missing/mismatched config and public test keys', async () => {
  const auth = {
    AUTH_PROVIDER: 'clerk', CLERK_PUBLISHABLE_KEY: `pk_live_${Buffer.from('clerk.example.test$').toString('base64')}`,
    CLERK_ISSUER_URL: 'https://clerk.example.test', CLERK_SATELLITE_DOMAIN: 'world.example.test', CLERK_SIGN_IN_URL: 'https://primary.example.test/sign-in',
    BACKEND_KEY: 'never-public', SESSION_TOKEN: 'never-public', ACCOUNT: 'never-public',
  };
  const { server: s } = createOrigin(dir, { auth });
  await new Promise(ok => s.listen(0, '127.0.0.1', ok));
  const at = `http://127.0.0.1:${s.address().port}/v1/auth/config`;
  try {
    const r = await fetch(at);
    assert.equal(r.status, 200);
    assert.equal(r.headers.get('cache-control'), 'no-store');
    assert.equal(r.headers.get('x-content-type-options'), 'nosniff');
    assert.deepEqual(await r.json(), { authProvider: 'clerk', clerkPublishableKey: auth.CLERK_PUBLISHABLE_KEY, clerkIssuer: auth.CLERK_ISSUER_URL, clerkSatellite: { domain: auth.CLERK_SATELLITE_DOMAIN, signInUrl: auth.CLERK_SIGN_IN_URL } });
    assert.equal(await (await fetch(at, { method: 'HEAD' })).text(), '');
    assert.equal((await fetch(at, { method: 'POST' })).status, 405);
    auth.CLERK_ISSUER_URL = 'https://other.example.test';
    assert.equal((await fetch(at)).status, 503);
    auth.CLERK_ISSUER_URL = 'https://clerk.example.test';
    auth.CLERK_PUBLISHABLE_KEY = auth.CLERK_PUBLISHABLE_KEY.replace('pk_live_', 'pk_test_');
    assert.equal((await fetch(at)).status, 200);
    const publicStatus = await new Promise((ok, fail) => get(at, { headers: { host: 'world.example.test' } }, r => { r.resume(); ok(r.statusCode); }).on('error', fail));
    assert.equal(publicStatus, 503);
    auth.AUTH_PROVIDER = '';
    const absent = await fetch(at);
    assert.equal(absent.status, 503);
    assert.match((await absent.json()).message, /Sign-in is not configured/);
  } finally { s.close(); }
});

test('O19b: trusted world metadata exposes only public bootstrap, isolates worlds, and refuses unsafe targets/requests', async () => {
  const file = join(dir, 'world-routes.json');
  const worlds = { eden: { gateway: 'http://127.0.0.1:1', stream: '/s/eden/', history: '/s/history/eden/', canonical: true }, other: { gateway: 'http://127.0.0.1:2', stream: '/s/other/', canonical: true } };
  const write = () => writeFileSync(file, JSON.stringify({ schema: 'souls/world-routes/1', worlds }));
  write();
  assert.deepEqual(Object.keys(readWorldRoutes(file)), ['eden', 'other']);
  const { server: s } = createOrigin(dir, { worldRoutes: file });
  await new Promise(ok => s.listen(0, '127.0.0.1', ok));
  const at = `http://127.0.0.1:${s.address().port}`;
  try {
    for (const prefix of ['', '/preview']) for (const name of ['eden', 'other']) {
      const path = `${prefix}/w/${name}`, r = await fetch(`${at}${path}/v1/bootstrap`), body = await r.json();
      assert.equal(r.status, 200);
      assert.equal(r.headers.get('cache-control'), 'no-store');
      assert.equal(body.world, name); assert.equal(body.stream, `/s/${name}/`);
      assert.equal(body.directory, '/'); assert.equal(body.gateway, `${path}/v2/ws`); assert.equal(body.creatorToken, `${path}/v2/creator-token`);
      assert.ok(!JSON.stringify(body).includes('127.0.0.1'));
      assert.equal(await (await fetch(`${at}${path}/v1/bootstrap`, { method: 'HEAD' })).text(), '');
    }
    assert.equal((await fetch(`${at}/w/missing/v1/bootstrap`)).status, 404);
    assert.equal((await fetch(`${at}/w/eden/v1/bootstrap?gateway=http://untrusted.example.test`)).status, 400);
    assert.equal((await fetch(`${at}/w/eden/v2/creator-token`, { method: 'POST', headers: { origin: 'https://untrusted.example.test' } })).status, 403);
    const publicTest = await new Promise((ok, fail) => get(`${at}/w/eden/v1/bootstrap`, { headers: { host: 'world.example.test', authorization: 'Bearer test:owner' } }, r => { r.resume(); ok(r.statusCode); }).on('error', fail));
    assert.equal(publicTest, 403);
    worlds.eden.canonical = false; write();
    assert.equal((await fetch(`${at}/w/eden/v1/bootstrap`)).status, 404);
    assert.equal((await fetch(`${at}/w/eden/v2/creator-token`, { method: 'POST' })).status, 404);
    assert.equal((await fetch(`${at}/preview/w/eden/v1/bootstrap`)).status, 200);
    worlds.eden.canonical = true;
    const credentialTarget = new URL('http://127.0.0.1'); credentialTarget.username = 'fixture';
    for (const gateway of ['https://127.0.0.1', 'http://untrusted.example.test', credentialTarget.href, 'http://127.0.0.1/other', 'http://127.0.0.1?target=x', 'http://127.0.0.1#x']) {
      worlds.eden.gateway = gateway; write();
      assert.throws(() => readWorldRoutes(file));
      assert.equal((await fetch(`${at}/w/eden/v1/bootstrap`)).status, 503);
    }
  } finally { s.close(); }
});

test('O19b: coordinated metadata updates preserve other worlds and only explicitly active listed worlds enter canonical routing', async () => {
  const file = join(dir, 'placement-routes.json'), out = join(dir, 'routes');
  await updateWorldRoute(file, 'eden', { gateway: 'http://127.0.0.1:1', stream: '/s/eden/' });
  await Promise.all([
    updateWorldRoute(file, 'eden', { canonical: true }),
    updateWorldRoute(file, 'new-town', { gateway: 'http://127.0.0.1:2', stream: '/s/new-town/', canonical: true }),
  ]);
  let value = readWorldRoutes(file);
  assert.equal(value.eden.stream, '/s/eden/'); assert.equal(value.eden.canonical, true); assert.equal(value['new-town'].canonical, true);
  const fetchImpl = async url => new Response(url.endsWith('/v1/worlds') ? JSON.stringify({ worlds: [{ name: 'eden' }, { name: 'new-town' }, { name: 'unmapped' }] }) : '<?xml version="1.0"?><urlset></urlset>');
  const options = { directory: 'https://directory.example.test', launcher: 'https://today.example.test', origin: 'https://world.example.test', worldRoutes: file, out, fetchImpl };
  assert.deepEqual((await makeRoutes(options)).slugs, ['eden', 'new-town']);
  await updateWorldRoute(file, 'eden', { canonical: false });
  assert.deepEqual((await makeRoutes(options)).slugs, ['new-town']);
  value = readWorldRoutes(file);
  assert.equal(value.eden.gateway, 'http://127.0.0.1:1'); assert.equal(value['new-town'].canonical, true);
});

test('O19b: browser canonical and preview locations use same-origin bootstrap, ignoring public endpoint queries', async () => {
  for (const prefix of ['', '/preview']) {
    const base = `${prefix}/w/eden`, href = `https://world.example.test${base}/?directory=https://untrusted.example.test&gateway=wss://untrusted.example.test`;
    let asked;
    const get = async (url, options) => {
      asked = { url, options };
      return new Response(JSON.stringify({ world: 'eden', stream: '/s/eden/', directory: '/', gateway: `${base}/v2/ws`, creatorToken: `${base}/v2/creator-token` }));
    };
    const address = await worldAddress(href, get);
    assert.equal(asked.url, `https://world.example.test${base}/v1/bootstrap`);
    assert.equal(asked.options.redirect, 'error'); assert.equal(asked.options.credentials, 'omit');
    assert.equal(address.stream, 'https://world.example.test/s/eden/');
    assert.equal(address.directory, 'https://world.example.test'); assert.equal(address.gateway, `wss://world.example.test${base}/v2/ws`);
    await assert.rejects(worldAddress(href, async () => new Response(JSON.stringify({ world: 'eden', stream: '/s/eden/', directory: 'https://untrusted.example.test', gateway: `${base}/v2/ws`, creatorToken: `${base}/v2/creator-token` }))));
  }
  assert.equal(await worldAddress('https://world.example.test/'), null);
  assert.deepEqual(localAddresses('https://world.example.test/?directory=https://untrusted.example.test&gateway=wss://untrusted.example.test'), { directory: null, gateway: null });
  assert.deepEqual(localAddresses('http://localhost:9/?directory=http://localhost:8&gateway=ws://localhost:7/v2/ws'), { directory: 'http://localhost:8', gateway: 'ws://localhost:7/v2/ws' });
  assert.throws(() => localAddresses('http://localhost:9/?directory=https://untrusted.example.test'));
  assert.throws(() => localAddresses('http://localhost:9/?gateway=ws://untrusted.example.test/v2/ws'));
});

test('O19b: canonical pairing confirms its same-origin bootstrap and refuses a foreign bearer destination', async () => {
  assert.deepEqual(worldOf('https://world.example.test/w/eden/?gateway=wss://untrusted.example.test/v2/ws'), { directory: 'https://world.example.test', world: 'eden', gateway: 'wss://world.example.test/w/eden/v2/ws' });
  assert.deepEqual(worldOf('https://world.example.test/preview/w/new-town/'), { directory: 'https://world.example.test', world: 'new-town', gateway: 'wss://world.example.test/preview/w/new-town/v2/ws' });
  assert.throws(() => worldOf('http://localhost:9/local?gateway=wss://untrusted.example.test/v2/ws'), { code: 'pair-names-a-world' });
  const url = 'https://world.example.test/w/eden/';
  let asked;
  const get = async (address, options) => { asked = { address, options }; return new Response(JSON.stringify({ world: 'eden', directory: '/', gateway: '/w/eden/v2/ws' })); };
  assert.deepEqual(await pairAddress(url, get), worldOf(url));
  assert.equal(asked.address, `${url}v1/bootstrap`);
  assert.equal(asked.options.redirect, 'error');
  await assert.rejects(pairAddress(url, async () => new Response(JSON.stringify({ world: 'eden', directory: 'https://untrusted.example.test', gateway: '/w/eden/v2/ws' }))), { code: 'pair-world-routing' });
  await assert.rejects(pairAddress(url, async () => new Response(null, { status: 404 })), { code: 'pair-world-routing' });
});

test('O19b: home keeps today during preview and advertises only valid canonical bootstrap rows', async () => {
  const directory = { worlds: [{ name: 'eden' }, { name: 'preview-only' }, { name: 'new-town' }] };
  const today = { worlds: [{ slug: 'eden', name: 'Eden today' }] };
  const get = async url => {
    const world = /\/w\/([^/]+)/.exec(url)[1];
    if (world !== 'new-town') return new Response(null, { status: 404 });
    return new Response(JSON.stringify({ world, stream: `/s/${world}/`, directory: '/', gateway: `/w/${world}/v2/ws`, creatorToken: `/w/${world}/v2/creator-token` }));
  };
  const listed = await canonicalRows(directory, today, 'https://world.example.test', get);
  assert.deepEqual(listed.map(w => [w.slug, w.system]), [['new-town', 'v2'], ['eden', 'today']]);
  assert.equal(listed.some(w => w.slug === 'preview-only'), false);
});

test('W17 archived canonical and preview endpoints refuse and address markers survive without sitemap entry',async()=>{
  const file=join(dir,'archived-routes.json'),out=join(dir,'archived-map');
  await updateWorldRoute(file,'garden',{gateway:'http://127.0.0.1:1',stream:'/s/w/instance/views/',canonical:true});
  const initial=readWorldRoutes(file).garden;
  await updateWorldRoute(file,'garden',{archived:true},{expected:initial});
  const {server:s}=createOrigin(dir,{worldRoutes:file});await new Promise(ok=>s.listen(0,'127.0.0.1',ok));const at=`http://127.0.0.1:${s.address().port}`;
  try {
    for(const prefix of ['', '/preview'])for(const tail of ['v1/bootstrap','views/world.json','v2/creator-token']) {
      const response=await fetch(`${at}${prefix}/w/garden/${tail}`);assert.equal(response.status,410);assert.equal((await response.json()).refused,'world-archived');
    }
    const options={directory:'https://directory.example.test',launcher:'https://today.example.test',origin:'https://world.example.test',worldRoutes:file,out,
      fetchImpl:async url=>new Response(url.endsWith('/v1/worlds')?'{}':'<?xml version="1.0"?><urlset><url><loc>https://world.example.test/w/garden/</loc></url><url><loc>https://world.example.test/about</loc></url></urlset>')};
    assert.deepEqual((await makeRoutes(options)).slugs,['garden']);
    assert.ok(existsSync(join(out,'slugs/garden')));assert.ok(!readFileSync(join(out,'sitemap.xml'),'utf8').includes('/w/garden/'));
    await assert.rejects(updateWorldRoute(file,'garden',{archived:false},{expected:{...initial,gateway:'http://127.0.0.1:2'}}),/occupied/);
    assert.equal(readWorldRoutes(file).garden.archived,true);
    await updateWorldRoute(file,'garden',{archived:false});
    assert.deepEqual((await makeRoutes(options)).slugs,['garden'],'restoring or unlisted canonical address remains routed before the row becomes public');
  }finally{s.close();}
});


test('V9b: only public history/live refreshes its cache and strong ETag across epoch changes', async () => {
  const folder = join(dir, 'w', 'native-instance', 'history');
  mkdirSync(folder, { recursive: true });
  const url = `${new URL(base).origin}/w/native-instance/history/live`;
  const first = JSON.stringify({ format: 'souls/history-live/1', world: 'native-instance', lineage: 'ab'.repeat(16), stream: '../views/epoch-7/' });
  const next = first.replace('epoch-7', 'epoch-8');
  writeFileSync(join(folder, 'live'), first);
  const a = await fetch(url);
  assert.equal(a.status, 200); assert.equal(await a.text(), first);
  assert.equal(a.headers.get('cache-control'), 'public, max-age=1, no-transform');
  const old = a.headers.get('etag');
  assert.equal(old, `"${createHash('sha256').update(first).digest('hex')}"`);
  writeFileSync(join(folder, 'live'), next);
  const b = await fetch(url, { headers: { 'if-none-match': old } });
  assert.equal(b.status, 200); assert.equal(await b.text(), next);
  assert.equal(b.headers.get('cache-control'), 'public, max-age=1, no-transform');
  assert.equal(b.headers.get('etag'), `"${createHash('sha256').update(next).digest('hex')}"`);
  assert.notEqual(b.headers.get('etag'), old);
  writeFileSync(join(dir, 'live'), first);
  assert.equal((await fetch(`${new URL(base).origin}/live`)).headers.get('cache-control'), 'public, max-age=31536000, immutable, no-transform');
  assert.equal((await fetch(`${url}.tmp`)).status, 404);
});

test('V4: a day\'s event index is served at the day\'s URL, as a file or beside its split hours as `day`', async () => {
  const events = join(dir, 'w', 'split-instance', 'history', 'history', 'everyone', 'events');
  mkdirSync(join(events, '00020781'), { recursive: true });
  writeFileSync(join(events, '00020781', 'day'), 'day index');
  writeFileSync(join(events, '00020781', '05'), 'hour five');
  writeFileSync(join(events, '00020782'), 'whole day');
  const at = `${new URL(base).origin}/w/split-instance/history/history/everyone/events/`;
  const get = async (p) => { const r = await fetch(at + p); return [r.status, await r.text()]; };
  assert.deepEqual(await get('00020781'), [200, 'day index']);
  assert.deepEqual(await get('00020781/05'), [200, 'hour five']);
  assert.deepEqual(await get('00020782'), [200, 'whole day']);
  assert.equal((await get('00020783'))[0], 404);
});

test('V4: history objects rewritten in place are revalidated (no-cache, 304 on their ETag); content-addressed bundles and the header stay immutable', async () => {
  const history = join(dir, 'w', 'cache-instance', 'history');
  const files = {
    'history/everyone/events/00020781/day': 'day', 'history/everyone/events/00020781/05': 'hour',
    'history/everyone/events/00020782': 'whole day', 'history/everyone/counts/day/00020781': 'counts',
    'history/everyone/counts/year/0057': 'year', 'bundles/00020781/index': 'bundle index', 'bundles/00020781/123': 'open bundle',
    [`bundles/00020781/123-${'ab'.repeat(32)}`]: 'sealed bundle', header: 'header',
  };
  for (const [k, v] of Object.entries(files)) { mkdirSync(join(history, k, '..'), { recursive: true }); writeFileSync(join(history, k), v); }
  const at = `${new URL(base).origin}/w/cache-instance/history/`;
  for (const k of ['history/everyone/events/00020781', 'history/everyone/events/00020781/05', 'history/everyone/events/00020782',
    'history/everyone/counts/day/00020781', 'history/everyone/counts/year/0057', 'bundles/00020781/index', 'bundles/00020781/123']) {
    const r = await fetch(at + k);
    assert.equal(r.status, 200, k); await r.arrayBuffer();
    assert.equal(r.headers.get('cache-control'), REVALIDATE, k);
    const again = await fetch(at + k, { headers: { 'if-none-match': r.headers.get('etag') } });
    assert.equal(again.status, 304, k);
    assert.equal(again.headers.get('etag'), r.headers.get('etag'), k);
  }
  writeFileSync(join(history, 'history/everyone/events/00020782'), 'whole day, later');
  const later = await fetch(at + 'history/everyone/events/00020782', { headers: { 'if-none-match': `"${createHash('sha256').update('whole day').digest('hex')}"` } });
  assert.equal(later.status, 200); assert.equal(await later.text(), 'whole day, later');
  for (const k of [`bundles/00020781/123-${'ab'.repeat(32)}`, 'header']) {
    const r = await fetch(at + k);
    assert.equal(r.status, 200, k); await r.arrayBuffer();
    assert.equal(r.headers.get('cache-control'), IMMUTABLE, k);
  }
});

test('C1 (#3673) A3: a browser asking for an unknown page gets a 404 "No page here" linking home; programs and APIs keep theirs', async () => {
  const at = base.slice(0, base.indexOf('/', 'http://'.length)), html = { accept: 'text/html,application/xhtml+xml,*/*;q=0.8' };
  for (const path of ['/nope', '/l/old-lab', '/w/eden/nope', '/preview/w/eden/no/such/page', '/nope?x=1', '/w/eden/%3Cb%3E']) {
    const r = await fetch(`${at}${path}`, { headers: html }), body = await r.text();
    assert.equal(r.status, 404, path);
    assert.equal(r.headers.get('content-type'), 'text/html; charset=utf-8', path);
    assert.equal(r.headers.get('cache-control'), 'no-store', path);
    assert.match(body, /<h1>No page here<\/h1>/, path);
    assert.match(body, /<a href="\/">See the worlds<\/a>/, path);
    assert.ok(!body.includes('<b>'), 'the path is escaped');
    const head = await fetch(`${at}${path}`, { method: 'HEAD', headers: html });
    assert.equal(head.status, 404);
    assert.equal(await head.text(), '');
  }
  // A program (no text/html in Accept) and the API paths keep their empty or JSON 404s.
  for (const [path, headers] of [['/nope', {}], [`/${stream}/8`, {}], ['/v1/nope', html], ['/w/eden/v1/nope', html], ['/s/nope', html], ['/preview/w/eden/v2/x', html]]) {
    const r = await fetch(`${at}${path}`, { headers });
    assert.equal(r.status, 404, path);
    assert.notEqual(r.headers.get('content-type'), 'text/html; charset=utf-8', path);
    assert.equal(await r.text(), '', path);
  }
  // A world route's own refusal stays JSON.
  const routed = await fetch(`${at}/w/missing/v1/bootstrap`, { headers: html });
  assert.equal(routed.headers.get('content-type'), 'application/json');
});

test('#4018: concurrent requests for one immutable file share one read and one buffer; a replaced or removed file answers as on disk', async () => {
  const big = Buffer.alloc(4 << 20, 7), name = join(dir, stream, '9');
  writeFileSync(name, big);
  for (const cacheBytes of [64 << 20, 0]) {
    const { server: s, stats } = createOrigin(dir, {}, { cacheBytes });
    await new Promise((ok) => s.listen(0, '127.0.0.1', ok));
    const url = `http://127.0.0.1:${s.address().port}/${stream}/9`;
    try {
      // as they are: an encoded body's length is its own (the test after this one)
      const rs = await Promise.all(Array.from({ length: 40 }, () => fetch(url, { headers: { 'accept-encoding': 'identity' } })));
      for (const r of rs) {
        assert.equal(r.status, 200);
        assert.equal(r.headers.get('etag'), `"${createHash('sha256').update(big).digest('hex')}"`);
        assert.equal(r.headers.get('cache-control'), 'public, max-age=31536000, immutable, no-transform');
        assert.equal(r.headers.get('content-length'), String(big.length));
        assert.ok(big.equals(Buffer.from(await r.arrayBuffer())));
      }
      assert.equal(stats.reads, 1, `40 concurrent requests read the file once (cacheBytes ${cacheBytes})`);
      assert.equal(stats.immutable, 40);
      await fetch(url).then((r) => r.arrayBuffer());
      if (cacheBytes) assert.equal(stats.reads, 1, 'a held file is not read again');
      const other = Buffer.from([1, 2, 3]);
      writeFileSync(`${name}.tmp`, other);
      renameSync(`${name}.tmp`, name);
      const r = await fetch(url);
      assert.deepEqual(Buffer.from(await r.arrayBuffer()), other);
      assert.equal(r.headers.get('etag'), `"${createHash('sha256').update(other).digest('hex')}"`);
      rmSync(name);
      const gone = await fetch(url);
      assert.equal(gone.status, 404);
      assert.equal(gone.headers.get('cache-control'), 'no-store');
      writeFileSync(name, big);
    } finally {
      s.close();
    }
  }
  rmSync(name);
});

/** Reads each path as it is written (fetch would tidy it), a few at a time: how many of each status. */
async function readAll(port, paths, method = 'GET') {
  const agent = new Agent({ keepAlive: true, maxSockets: 16 }), seen = {};
  for (let at = 0; at < paths.length; at += 16) {
    await Promise.all(paths.slice(at, at + 16).map((path) => new Promise((ok, no) => {
      request({ host: '127.0.0.1', port, path, method, agent }, (res) => {
        seen[res.statusCode] = (seen[res.statusCode] ?? 0) + 1;
        res.resume();
        res.on('end', ok);
      }).on('error', no).end();
    })));
  }
  agent.destroy();
  return seen;
}

test('#5667 what is kept to count paths has a fixed limit, however many files viewers read; the totals stay exact', async () => {
  // What a page reads: a generation's parts, some with their words, its baseline and the baseline's words.
  const gen = `counted/views/s/g/${'a'.repeat(64)}`, files = ['baseline', 'baseline.text'];
  for (let n = 0; n < 5000; n++) files.push(String(n), ...(n % 5 ? [] : [`${n}.text`]));
  mkdirSync(join(dir, gen), { recursive: true });
  let bytes = 0;
  for (const f of files) { writeFileSync(join(dir, gen, f), f); bytes += f.length; }
  const { server: s, stats } = createOrigin(dir);
  await new Promise((ok) => s.listen(0, '127.0.0.1', ok));
  const port = s.address().port, paths = files.map((f) => `/${gen}/${f}`);
  try {
    assert.deepEqual(await readAll(port, paths), { 200: files.length });
    assert.ok(stats.perPath.size <= 4096, `${stats.perPath.size} paths are kept`);
    assert.ok(stats.perPath.size >= 2048, `the newest are counted (${stats.perPath.size})`);
    assert.deepEqual([stats.immutable, stats.bytes], [files.length, { counted: bytes }], 'the totals are exact');
    const kept = stats.perPath.size;
    // Not served, so not counted: a part not written yet, a temporary file, a query string.
    assert.deepEqual(await readAll(port, [`/${gen}/5000`, `/${gen}/7.tmp`, `/${gen}/7?x=1`]), { 404: 3 });
    assert.deepEqual([stats.perPath.size, stats.immutable, stats.miss], [kept, files.length, 3]);
    assert.deepEqual(await readAll(port, [`/${gen}/4999`], 'HEAD'), { 200: 1 });
    assert.deepEqual([stats.perPath.size, stats.immutable, stats.bytes.counted], [kept, files.length + 1, bytes]);
  } finally { s.close(); }
});

test('#5667 one file is one path and one world, however its path is written: no name a viewer made up is kept', async () => {
  mkdirSync(join(dir, 'spelled', 'g'), { recursive: true });
  writeFileSync(join(dir, 'spelled', 'g', '7'), 'part 7');
  const { server: s, stats } = createOrigin(dir);
  await new Promise((ok) => s.listen(0, '127.0.0.1', ok));
  try {
    const paths = ['/spelled/g/7', '/spelled//g/7', '/./spelled/g/./7', '/spelled/g/%37'];
    for (let k = 0; k < 300; k++) paths.push(`/made-up-${k}/../spelled/g/7`);
    assert.deepEqual(await readAll(s.address().port, paths), { 200: paths.length }, 'each is served, as before');
    assert.deepEqual(stats.bytes, { spelled: paths.length * 6 });
    assert.equal(stats.perPath.size, 1);
    assert.equal(stats.immutable, paths.length);
  } finally { s.close(); }
});

test('#5667 counting the newest paths: never more than the limit, a path in use keeps its count, one let go starts again', async () => {
  const { recentCounts } = await import('./origin.mjs');
  const counts = recentCounts(8), of = (key) => new Map(counts.entries()).get(key);
  for (let k = 0; k < 1000; k++) {
    counts.add(`only once ${k}`);
    counts.add('in use');
    assert.ok(counts.size <= 8, `${counts.size} kept`);
  }
  assert.equal(of('in use'), 1000);
  assert.equal(counts.size + counts.dropped, 1001, 'each path is kept or was let go, once');
  assert.equal(new Set(counts.entries().map(([key]) => key)).size, counts.size, 'none is kept twice');
  // One that comes back while it is still kept, even as the first that needs room, goes on from its count.
  const back = recentCounts(8);
  for (const key of ['a', 'a', 'b', 'c', 'd', 'e', 'f', 'g', 'h']) back.add(key);
  assert.deepEqual([back.size, back.dropped], [8, 0]);
  back.add('a');
  assert.equal(new Map(back.entries()).get('a'), 3);
  assert.deepEqual([back.size, back.dropped], [5, 3]);
  // One that comes back after it was let go starts again, and was counted as let go.
  back.add('b');
  assert.equal(new Map(back.entries()).get('b'), 1);
  assert.deepEqual([back.size, back.dropped], [6, 3]);
});

test('#5667 files held in memory count what keeping each one costs, not only its bytes: tiny and empty ones have a limit too', async () => {
  const folder = join(dir, 'tiny');
  mkdirSync(folder, { recursive: true });
  for (const size of [0, 1]) {
    const shared = sharedFiles(256 * 1024), all = [];
    for (let n = 0; n < 1000; n++) {
      const file = join(folder, `${size}-${n}`);
      writeFileSync(file, Buffer.alloc(size, 7));
      all.push([file, await shared(file)]);
    }
    // From the newest back: one still held is the same entry.
    let held = 0;
    for (const [file, entry] of all.toReversed()) {
      if (await shared(file) !== entry) break;
      held++;
    }
    assert.ok(held >= 200 && held <= 256, `${held} of 1000 files of ${size} bytes are held in 256 KB`);
  }
});

const raw = (url, headers = {}) => new Promise((ok, no) => get(url, { headers }, (res) => {
  const chunks = [];
  res.on('data', (c) => chunks.push(c)).on('end', () => ok({ res, body: Buffer.concat(chunks) }));
}).on('error', no));
const packable = Buffer.from(Array.from({ length: 4000 }, (_, i) => `node ${i % 97} at ${i % 13}\n`).join(''));

/** A part's words file: as the writer does, each part has one, and most hold no words. */
const wordsOf = (n) => (n % 3 ? '-' : `words ${n}`);
/** A generation of `count` parts in the stream `name`: its folder. */
function generation(name, count, part = (n) => Buffer.from(`part ${n}`)) {
  const gen = join(dir, name, 'g', createHash('sha256').update(name).digest('hex'));
  mkdirSync(gen, { recursive: true });
  for (let n = 0; n < count; n++) {
    writeFileSync(join(gen, String(n)), part(n));
    writeFileSync(join(gen, `${n}.text`), wordsOf(n));
  }
  return gen;
}
async function origin(options) {
  const { server: s, stats } = createOrigin(dir, {}, options);
  await new Promise((ok) => s.listen(0, '127.0.0.1', ok));
  return { s, stats, url: (gen, file) => `http://127.0.0.1:${s.address().port}${gen.slice(dir.length)}/${file}` };
}

test('#5239 joined parts and words: what the page reads of them is each file, with its own lifetime, and nothing else is joined', async () => {
  const gen = generation('joined-1', 243), o = await origin();
  try {
    assert.deepEqual(joinedFor(242), [{ from: 0, to: 127, kind: 'parts' }, { from: 128, to: 239, kind: 'parts' }, { from: 0, to: 239, kind: 'words' }]);
    for (const j of joinedFor(242)) {
      const url = o.url(gen, `${j.from}-${j.to}.${j.kind}`), got = [];
      await readJoined(url, j, (n, b) => got.push([n, b && Buffer.from(b).toString()]));
      const want = Array.from({ length: j.to - j.from + 1 }, (_, k) => j.from + k)
        .map((n) => [n, j.kind === 'parts' ? `part ${n}` : wordsOf(n)]);
      assert.deepEqual(got, want, url);
      const r = await raw(url, { 'accept-encoding': 'identity' });
      assert.equal(r.res.headers['cache-control'], j.kind === 'parts' ? IMMUTABLE : TEXT);
      assert.match(r.res.headers.etag, /^"[0-9a-f]{64}"$/);
      assert.equal(Number(r.res.headers['content-length']), r.body.length);
    }
    // Not a block's start, not a cut-off, too many, backwards, past the newest part, not in a generation's folder.
    for (const bad of ['1-4.parts', '64-127.parts', '0-125.parts', '0-131.parts', '128-131.words', '0-1027.words', '4-3.parts', '00-127.parts',
      '128-243.parts', '0-243.words', '0-127.parts.tmp', '0-127.other', '0-127']) {
      const r = await raw(o.url(gen, bad));
      assert.deepEqual([r.res.statusCode, r.res.headers['cache-control'], r.body.length], [404, 'no-store', 0], bad);
    }
    const outside = join(dir, 'joined-1', 'plain');
    mkdirSync(outside, { recursive: true });
    for (let n = 0; n < 8; n++) writeFileSync(join(outside, String(n)), 'x');
    assert.equal((await raw(o.url(outside, '0-7.parts'))).res.statusCode, 404);
  } finally { o.s.close(); }
});

test('#7960 joined words go packed as br to a reader that takes it: each part repeats the whole table of words', async () => {
  // as Eden's writer makes them: every part's words file holds the same long table, so an object of them packs far
  const table = Array.from({ length: 4000 }, (_, k) => `name ${k} of the world`).join('\n');
  const gen = generation('joined-br', 64), o = await origin();
  for (let n = 0; n < 64; n++) writeFileSync(join(gen, `${n}.text`), `${table}\nsaid ${n}`);
  try {
    const url = o.url(gen, '0-63.words'), j = { from: 0, to: 63, kind: 'words' }, got = [];
    await readJoined(url, j, (n, b) => got.push(Buffer.from(b).toString()));   // fetch takes br, as a page does
    assert.deepEqual(got, Array.from({ length: 64 }, (_, n) => `${table}\nsaid ${n}`));
    const br = await raw(url, { 'accept-encoding': 'gzip, deflate, br' }), plain = await raw(url, { 'accept-encoding': 'gzip' });
    assert.equal(br.res.headers['content-encoding'], 'br');
    assert.equal(br.res.headers.vary, 'accept-encoding');
    assert.match(br.res.headers.etag, /^W\/"[0-9a-f]{64}"$/);
    assert.equal(br.res.headers['cache-control'], TEXT);
    assert.deepEqual(brotliDecompressSync(br.body), plain.body);
    assert.ok(br.body.length * 100 < plain.body.length, `${br.body.length} packed of ${plain.body.length}`);
    // gzip finds nothing to pack across files: the object goes as it is, with its length
    assert.equal(plain.res.headers['content-encoding'], undefined);
    assert.equal(Number(plain.res.headers['content-length']), plain.body.length);
    // parts are already packed, and are never encoded
    assert.equal((await raw(o.url(gen, '0-63.parts'), { 'accept-encoding': 'br' })).res.headers['content-encoding'], undefined);
  } finally { o.s.close(); }
});

test('#7960 (scaling): joined words are packed once for many joiners, kept within a bound, and packed again when written again', async () => {
  const table = Array.from({ length: 2000 }, (_, k) => `name ${k} of the world`).join('\n');
  const gen = generation('joined-kept', 16), o = await origin({ packedBytes: 64 * 1024 });
  for (let n = 0; n < 16; n++) writeFileSync(join(gen, `${n}.text`), `${table}\nsaid ${n}`);
  try {
    const url = o.url(gen, '0-15.words'), br = { 'accept-encoding': 'br' };
    const answers = await Promise.all(Array.from({ length: 8 }, () => raw(url, br)));
    const plain = await raw(url, { 'accept-encoding': 'gzip' });
    for (const a of answers) { assert.equal(a.res.headers['content-encoding'], 'br'); assert.deepEqual(brotliDecompressSync(a.body), plain.body); }
    assert.equal(o.stats.packedWords.packs, 1, 'eight joiners at once: one packing');
    assert.equal(o.stats.packedWords.hits, 7);
    assert.equal(Number(answers[0].res.headers['content-length']), answers[0].body.length);
    assert.ok(o.stats.packedWords.bytes > 0 && o.stats.packedWords.bytes <= 64 * 1024);
    // W7: a removed sentence writes a words file again: a new object, packed anew, and the old one is not served
    writeFileSync(join(gen, '3.text'), `${table}\nsaid nothing`);
    const again = await raw(url, br);
    assert.match(brotliDecompressSync(again.body).toString(), /said nothing/);
    assert.equal(o.stats.packedWords.packs, 2);
    // the bound: many objects keep only the newest within it
    for (let k = 0; k < 40; k++) { writeFileSync(join(gen, '5.text'), `${table}\nsaid ${k}`); await raw(url, br); }
    assert.ok(o.stats.packedWords.bytes <= 64 * 1024, `${o.stats.packedWords.bytes} kept`);
    assert.ok(o.stats.packedWords.entries < 42);
  } finally { o.s.close(); }
});

test('#5239 a joined object is never sent, or kept by a cache, before all its files are there: the writer names a part before its words', async () => {
  const gen = generation('joined-2', 7), o = await origin();
  const missing = async (url, kind, why) => {
    const r = await raw(url(gen, `0-7.${kind}`));
    assert.deepEqual([r.res.statusCode, r.res.headers['cache-control']], [404, 'no-store'], `${kind}: ${why}`);
  };
  try {
    for (const kind of ['parts', 'words']) await missing(o.url, kind, 'not written');
    // worldd's PublicWriter::flush names the part, then its words, then the pointer.
    writeFileSync(join(gen, '7'), 'part 7');
    await missing(o.url, 'words', 'its part alone is not enough');
    writeFileSync(join(gen, '7.text'), 'words 7');
    const got = [];
    await readJoined(o.url(gen, '0-7.words'), { from: 0, to: 7, kind: 'words' }, (n, b) => got.push(b && Buffer.from(b).toString()));
    assert.deepEqual(got, [0, 1, 2, 3, 4, 5, 6].map(wordsOf).concat('words 7'));
    // A generation being pruned loses its files one by one, in any order: words whose part is still there too.
    renameSync(join(gen, '3.text'), join(gen, 'three.tmp'));
    const pruned = await origin();
    try { await missing(pruned.url, 'words', 'one gone'); } finally { pruned.s.close(); }
    const parts = (await raw(o.url(gen, '0-7.parts'))).body;
    writeFileSync(join(gen, '8'), 'part 8');
    assert.ok(parts.equals((await raw(o.url(gen, '0-7.parts'))).body), 'later parts never change it');
    // A part missing in the middle (a generation being pruned) is a miss, not an object without it.
    renameSync(join(gen, '4'), join(gen, 'four.tmp'));
    const { s, url } = await origin();
    try {
      for (const kind of ['parts', 'words']) assert.equal((await raw(url(gen, `0-7.${kind}`))).res.statusCode, 404, kind);
    } finally { s.close(); }
  } finally { o.s.close(); }
});

test('#5239 a removed sentence leaves the joined words within a second, and each cache within its minute (W7)', async () => {
  const gen = generation('joined-3', 8), o = await origin();
  try {
    const words = async () => {
      const got = [];
      await readJoined(o.url(gen, '0-7.words'), { from: 0, to: 7, kind: 'words' }, (n, b) => got.push(b && Buffer.from(b).toString()));
      return got[3];
    };
    assert.equal(await words(), 'words 3');
    writeFileSync(join(gen, '3.text.tmp'), 'gone');
    renameSync(join(gen, '3.text.tmp'), join(gen, '3.text'));
    const until = Date.now() + 5000;
    let at = await words();
    const t0 = Date.now();
    while (at !== 'gone' && Date.now() < until) { await new Promise((r) => setTimeout(r, 50)); at = await words(); }
    assert.equal(at, 'gone');
    assert.ok(Date.now() - t0 < 2000, `within about a second (${Date.now() - t0} ms)`);
  } finally { o.s.close(); }
});

const noise = (size) => () => randomBytes(size);
const wantOf = (gen, last) => Buffer.concat(Array.from({ length: last + 1 }, (_, n) => {
  const b = readFileSync(join(gen, String(n))), h = Buffer.alloc(4);
  h.writeUInt32BE(b.length);
  return Buffer.concat([h, b]);
}));
const isMiss = (r) => r.res.statusCode === 404 && r.res.headers['cache-control'] === 'no-store' && r.body.length === 0;

test('#5239 joined objects are sent straight from their files to many worlds at once: each whole, none a miss, nothing packed or kept', async () => {
  const gens = Array.from({ length: 12 }, (_, w) => generation(`joined-world-${w}`, 128, noise(1000)));
  const o = await origin(), agent = new Agent({ keepAlive: true, maxSockets: 96 });
  const read = (url) => new Promise((ok, no) => get(url, { agent, headers: { 'accept-encoding': 'br' } }, (res) => {
    const chunks = [];
    res.on('data', (c) => chunks.push(c)).on('end', () => ok({ res, body: Buffer.concat(chunks) }));
  }).on('error', no));
  try {
    const rs = await Promise.all(gens.flatMap((gen) => Array.from({ length: 40 }, () => read(o.url(gen, '0-127.parts')))));
    rs.forEach((r, k) => {
      assert.equal(r.res.statusCode, 200);
      assert.equal(r.res.headers['content-encoding'], undefined);
      assert.ok(r.body.equals(wantOf(gens[Math.floor(k / 40)], 127)));
    });
    assert.deepEqual(o.stats.joined, { sent: 480, cut: 0, sending: 0, sendingMost: o.stats.joined.sendingMost });
    assert.ok(o.stats.joined.sendingMost > 1, 'they are sent together');
  } finally { agent.destroy(); o.s.close(); }
});

test('#5239 viewers that take nothing hold one small buffer each, and are let go; a slow one gets every byte; others are sent as ever', async () => {
  const gen = generation('joined-slow', 256, noise(40_000)), path = `${gen.slice(dir.length)}/0-127.parts`, want = wantOf(gen, 127);
  const o = await origin({ cacheBytes: 0, stallMs: 1500 });
  const port = o.s.address().port, sockets = [];
  try {
    assert.ok((await raw(o.url(gen, '0-127.parts'))).body.equals(want));
    const before = process.memoryUsage().arrayBuffers;
    for (let k = 0; k < 2; k++) {
      const c = connect(port, '127.0.0.1', () => { c.pause(); c.write(`GET ${path} HTTP/1.1\r\nHost: x\r\n\r\n`); });
      c.on('error', () => {});
      sockets.push(c);
    }
    const slow = new Promise((ok, no) => get({ port, host: '127.0.0.1', path, agent: false }, (res) => {
      const chunks = [];
      res.on('data', (c) => { chunks.push(c); res.pause(); setTimeout(() => res.resume(), 4); });
      res.on('end', () => ok(Buffer.concat(chunks)));
      res.on('error', no);
    }).on('error', no));
    while (o.stats.joined.sending < 3) await new Promise((ok) => setTimeout(ok, 5));
    assert.ok(process.memoryUsage().arrayBuffers - before < 4 << 20, 'two stalled answers of 5 MB, and a slow one, hold less than one of them');
    assert.ok((await raw(o.url(gen, '128-255.parts'))).body.equals(wantOf(gen, 255).subarray(want.length)), 'another is sent as ever');
    assert.equal((await raw(o.url(gen, '5'))).res.statusCode, 200, 'a single file is sent as ever');
    assert.ok((await slow).equals(want), 'the slow one gets every byte');
    while (o.stats.joined.sending) await new Promise((ok) => setTimeout(ok, 20)); // the two stalled are let go
    assert.ok(o.stats.stalled >= 2 && o.stats.joined.sendingMost >= 3);
  } finally { for (const c of sockets) c.destroy(); o.s.close(); }
});

test('#5239 a large object is whole and never packed; one whose file goes while it is sent is cut short of its length, never whole', async () => {
  const gen = generation('joined-large', 128, (n) => Buffer.alloc(40_000, n)), want = wantOf(gen, 127);
  const o = await origin();
  try {
    for (const encoding of ['br', 'gzip', 'identity']) {
      const r = await raw(o.url(gen, '0-127.parts'), { 'accept-encoding': encoding, range: 'bytes=0-9' });
      assert.deepEqual([r.res.statusCode, r.res.headers['content-encoding'], r.res.headers['content-length']], [200, undefined, String(want.length)], encoding);
      assert.match(r.res.headers.etag, /^"[0-9a-f]{64}"$/);
      assert.ok(r.body.equals(want), encoding);
      const head = await fetch(o.url(gen, '0-127.parts'), { method: 'HEAD', headers: { 'accept-encoding': encoding } });
      assert.equal(head.headers.get('content-length'), String(want.length));
    }
    const got = await new Promise((ok) => get(o.url(gen, '0-127.parts'), (res) => {
      const chunks = [];
      let moved = false;
      res.on('data', (c) => {
        chunks.push(c);
        if (moved) return;
        moved = true;
        res.pause();
        renameSync(join(gen, '100'), join(gen, 'hundred.tmp'));
        setTimeout(() => res.resume(), 20);
      });
      res.on('end', () => ok({ length: Number(res.headers['content-length']), body: Buffer.concat(chunks) }));
      res.on('error', () => ok({ length: Number(res.headers['content-length']), body: Buffer.concat(chunks) }));
      res.on('aborted', () => {});
    }));
    assert.ok(got.body.length < got.length, `cut short: ${got.body.length} of ${got.length}`);
    while (o.stats.joined.sending) await new Promise((ok) => setTimeout(ok, 5));
    assert.deepEqual([o.stats.joined.cut, o.stats.joined.sending], [1, 0]);
    assert.ok(isMiss(await raw(o.url(gen, '0-127.parts'))), 'then it is a miss');
  } finally { o.s.close(); }
});

test('#5239 every file a page reads today is answered as before, joined objects asked for or not', async () => {
  const gen = generation('joined-old', 12), o = await origin();
  try {
    const all = async () => Promise.all(readdirSync(gen).toSorted().map(async (f) => {
      const r = await raw(o.url(gen, f));
      return [f, r.res.statusCode, r.res.headers['cache-control'], r.res.headers.etag, r.body.toString()];
    }));
    const before = await all();
    assert.equal((await raw(o.url(gen, '0-11.parts'))).res.statusCode, 200);
    assert.deepEqual(await all(), before);
    for (const [f, status, cache, etag, body] of before) {
      assert.deepEqual([status, cache], [200, f.endsWith('.text') ? TEXT : IMMUTABLE], f);
      assert.equal(etag, `"${createHash('sha256').update(body).digest('hex')}"`, f);
    }
  } finally { o.s.close(); }
});

test('a large immutable file goes br, else gzip, to a reader that takes it; as it is to one that does not; its ETag is the decoded bytes\' hash', async () => {
  writeFileSync(join(dir, stream, 'big'), packable);
  const etag = `"${createHash('sha256').update(packable).digest('hex')}"`;
  const br = await raw(`${base}/big`, { 'accept-encoding': 'gzip, deflate, br' });
  assert.equal(br.res.headers['content-encoding'], 'br');
  assert.equal(br.res.headers.vary, 'accept-encoding');
  assert.equal(br.res.headers.etag, `W/${etag}`, 'an encoded copy\'s tag is weak');
  assert.equal(br.res.headers['cache-control'], 'public, max-age=31536000, immutable, no-transform');
  assert.equal(Number(br.res.headers['content-length']), br.body.length);
  assert.ok(br.body.length < packable.length / 4);
  assert.deepEqual(brotliDecompressSync(br.body), packable);
  const gz = await raw(`${base}/big`, { 'accept-encoding': 'gzip, br;q=0' });
  assert.equal(gz.res.headers['content-encoding'], 'gzip');
  assert.deepEqual(gunzipSync(gz.body), packable);
  const plain = await raw(`${base}/big`);
  assert.equal(plain.res.headers['content-encoding'], undefined);
  assert.equal(plain.res.headers.vary, 'accept-encoding');
  assert.equal(plain.res.headers.etag, etag, 'the bytes as they are keep the strong tag');
  assert.deepEqual(plain.body, packable);
  const small = await raw(`${base}/7`, { 'accept-encoding': 'br' });
  assert.equal(small.res.headers['content-encoding'], undefined);
  assert.deepEqual(small.body, part);
  assert.deepEqual(Buffer.from(await (await fetch(`${base}/big`)).arrayBuffer()), packable); // fetch decodes it
});

test('one Range gets those bytes of the decoded file (206), never encoded; an invalid one is ignored (200); a range past the end is a no-store 416', async () => {
  writeFileSync(join(dir, stream, 'big'), packable);
  const head = await raw(`${base}/big`, { range: 'bytes=0-15', 'accept-encoding': 'br' });
  assert.equal(head.res.statusCode, 206);
  assert.equal(head.res.headers['content-range'], `bytes 0-15/${packable.length}`);
  assert.equal(head.res.headers['content-encoding'], undefined);
  assert.deepEqual(head.body, packable.subarray(0, 16));
  assert.deepEqual((await raw(`${base}/big`, { range: 'bytes=-4' })).body, packable.subarray(-4));
  const invalid = await raw(`${base}/big`, { range: 'bytes=5-3' });
  assert.equal(invalid.res.statusCode, 200);
  assert.deepEqual(invalid.body, packable);
  const past = await raw(`${base}/big`, { range: `bytes=${packable.length}-` });
  assert.equal(past.res.statusCode, 416);
  assert.equal(past.res.headers['cache-control'], 'no-store');
  assert.equal(past.res.headers['content-range'], `bytes */${packable.length}`);
});

test('a viewer that takes nothing for stallMs is let go; a slow one that keeps taking finishes; an idle keep-alive stays', async () => {
  const big = Buffer.alloc(16 << 20, 3), name = join(dir, stream, '10');
  writeFileSync(name, big);
  const { server: s, stats } = createOrigin(dir, {}, { stallMs: 300 });
  await new Promise((ok) => s.listen(0, '127.0.0.1', ok));
  const port = s.address().port, path = `/${stream}/10`;
  try {
    // Asks for 16 MB and never reads: the origin closes it, rather than holding the socket and its buffer for as long
    // as the reader stays connected.
    // (The paused reader cannot see its socket close, so this watches the origin's side.)
    const c = connect(port, '127.0.0.1', () => { c.pause(); c.write(`GET ${path} HTTP/1.1\r\nHost: x\r\n\r\n`); });
    c.on('error', () => {});
    const connections = () => new Promise((ok) => s.getConnections((_, n) => ok(n)));
    const t0 = Date.now();
    while (Date.now() - t0 < 3000 && (stats.stalled < 1 || (await connections()) > 0)) await new Promise((ok) => setTimeout(ok, 50));
    c.destroy();
    assert.equal(stats.stalled, 1, 'a stalled reader is let go');
    assert.equal(await connections(), 0, 'and its connection is closed');
    // Reads 16 MB a slice at a time with a pause after each, taking far longer than stallMs in all: never let go.
    const agent = new Agent({ keepAlive: true, maxSockets: 1 });
    const t1 = Date.now();
    const body = await new Promise((ok, no) => {
      get({ port, host: '127.0.0.1', path, agent }, (res) => {
        const chunks = [];
        res.on('data', (c) => { chunks.push(c); res.pause(); setTimeout(() => res.resume(), 2); });
        res.on('end', () => ok(Buffer.concat(chunks)));
        res.on('error', no);
      }).on('error', no);
    });
    assert.ok(Date.now() - t1 > 300, `the slow read took longer than stallMs (${Date.now() - t1} ms)`);
    assert.ok(big.equals(body), 'the slow reader got every byte');
    assert.equal(stats.stalled, 1);
    // Idle past stallMs between requests: the connection is kept (keepAliveTimeout governs idle, not stallMs).
    await new Promise((ok) => setTimeout(ok, 600));
    const reused = await new Promise((ok, no) => {
      const r = get({ port, host: '127.0.0.1', path: `/${stream}/7`, agent }, (res) => { res.resume(); res.on('end', () => ok(r.reusedSocket)); });
      r.on('error', no);
    });
    assert.equal(reused, true, 'an idle keep-alive connection outlives stallMs');
    agent.destroy();
  } finally {
    s.close();
    rmSync(name);
  }
});

test('concurrent encoded requests for one file share one compression, and a later one compresses nothing', async () => {
  writeFileSync(join(dir, stream, 'shared'), packable);
  const { server: s, stats } = createOrigin(dir);
  await new Promise((ok) => s.listen(0, '127.0.0.1', ok));
  const url = `http://127.0.0.1:${s.address().port}/${stream}/shared`;
  try {
    const rs = await Promise.all(Array.from({ length: 20 }, () => raw(url, { 'accept-encoding': 'br' })));
    for (const r of rs) { assert.equal(r.res.headers['content-encoding'], 'br'); assert.deepEqual(brotliDecompressSync(r.body), packable); }
    assert.equal(stats.compressions, 1, '20 concurrent br requests, one compression');
    await raw(url, { 'accept-encoding': 'br' });
    assert.equal(stats.compressions, 1, 'a held copy is not compressed again');
    await raw(url, { 'accept-encoding': 'gzip' });
    assert.equal(stats.compressions, 2, 'gzip is its own copy');
  } finally {
    s.close();
  }
});

test('V4: a large rewritten history object\'s 304 carries the ETag and Vary its 200 would, weak when encoded (br, gzip, identity)', async () => {
  const history = join(dir, 'w', 'big-history', 'history', 'history', 'everyone', 'events');
  mkdirSync(history, { recursive: true });
  writeFileSync(join(history, '00020781'), packable);
  assert.ok(packable.length >= COMPRESS_FROM);
  const url = `${new URL(base).origin}/w/big-history/history/history/everyone/events/00020781`;
  const strong = `"${createHash('sha256').update(packable).digest('hex')}"`;
  for (const [accept, encoding, etag] of [['gzip, deflate, br', 'br', `W/${strong}`], ['gzip, br;q=0', 'gzip', `W/${strong}`], ['identity', undefined, strong]]) {
    const ok = await raw(url, { 'accept-encoding': accept });
    assert.equal(ok.res.statusCode, 200, accept);
    assert.equal(ok.res.headers['content-encoding'], encoding, accept);
    assert.equal(ok.res.headers.etag, etag, accept);
    assert.equal(ok.res.headers.vary, 'accept-encoding', accept);
    assert.equal(ok.res.headers['cache-control'], REVALIDATE, accept);
    for (const held of [etag, strong, `W/${strong}`]) {
      const again = await raw(url, { 'accept-encoding': accept, 'if-none-match': held });
      assert.equal(again.res.statusCode, 304, `${accept} ${held}`);
      assert.equal(again.res.headers.etag, ok.res.headers.etag, `${accept} ${held}`);
      assert.equal(again.res.headers.vary, ok.res.headers.vary, `${accept} ${held}`);
      assert.equal(again.res.headers['cache-control'], REVALIDATE, `${accept} ${held}`);
      assert.equal(again.body.length, 0);
    }
  }
});

test('#6531: a world\'s stream pointer served tells the alarm daemon `watched <world>`, at most once a minute; nothing else does', async () => {
  const world = `${'ab'.repeat(16)}-${'01'.repeat(16)}-7`;
  const root = mkdtempSync(join(fileURLToPath(new URL('../../../.local/', import.meta.url)), 'v2-watched-'));
  mkdirSync(join(root, 'w', world, 'views', 's1'), { recursive: true });
  writeFileSync(join(root, 'w', world, 'views', 's1', 'pointer'), Buffer.from([0xa0]));
  mkdirSync(join(root, 'w', world, 'history'), { recursive: true });
  writeFileSync(join(root, 'w', world, 'history', 'live'), Buffer.from([0xa0]));
  mkdirSync(join(root, 'loose'), { recursive: true });
  writeFileSync(join(root, 'loose', 'pointer'), Buffer.from([0xa0]));
  const said = [];
  const daemon = createNetServer((c) => { c.on('data', (b) => said.push(...b.toString().split('\n').filter(Boolean))); c.on('end', () => c.end('ok\n')); });
  const alarms = join(root, 'a.sock');
  await new Promise((ok) => daemon.listen(alarms, ok));
  const { server: s } = createOrigin(root, {}, { alarms });
  await new Promise((ok) => s.listen(0, '127.0.0.1', ok));
  const at = `http://127.0.0.1:${s.address().port}`;
  try {
    for (const path of [`w/${world}/views/s1/pointer`, `w/${world}/views/s1/pointer`, `w/${world}/history/live`, 'loose/pointer']) {
      assert.equal((await fetch(`${at}/${path}`)).status, 200, path);
    }
    await new Promise((ok) => setTimeout(ok, 300));
    assert.deepEqual(said, [`watched ${world}`]);
    let t = 0;
    const send = watchedSender(alarms, { now: () => t });
    assert.equal(send(`w/${world}/views/s1/pointer`), true);
    t = 59_999;
    assert.equal(send(`w/${world}/views/s1/pointer`), false, 'within the minute');
    t = 60_000;
    assert.equal(send(`w/${world}/views/s1/pointer`), true, 'a minute on');
    assert.equal(watchedSender(undefined)(`w/${world}/views/s1/pointer`), false, 'no daemon named: nothing sent');
  } finally {
    s.close();
    daemon.close();
    rmSync(root, { recursive: true, force: true });
  }
});
