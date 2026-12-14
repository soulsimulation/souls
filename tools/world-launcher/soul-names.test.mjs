// node --test tools/world-launcher/soul-names.test.mjs (the launcher, a stand-in world stream, the web build's index.html)
// #8167: a shared Soul link's card named no Soul ("A Soul in Eden"). The launcher now reads the name the world publishes
// to its viewers (its public stream) within a fixed bound, and keeps "A Soul in <world>" when it cannot.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createServer } from 'node:http';
import { copyFileSync, mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { openLauncher } from './launcher.mjs';
import { cbor, grantOf, soulNames } from './soul-names.mjs';
import { withWorldMeta } from './page-meta.mjs';
import { testPort } from '../lib/test-port.ts';

// a small CBOR writer for the stand-in stream's files (unsigned and negative integers, bytes, text, arrays, Maps)
function enc(v) {
  const out = [];
  const head = (major, n) => {
    if (n < 24) out.push((major << 5) | n);
    else if (n < 256) out.push((major << 5) | 24, n);
    else if (n < 65536) out.push((major << 5) | 25, n >> 8, n & 255);
    else { out.push((major << 5) | 26); for (const s of [24, 16, 8, 0]) out.push((n >>> s) & 255); }
  };
  const item = (x) => {
    if (x === null) out.push(0xf6);
    else if (typeof x === 'number') x >= 0 ? head(0, x) : head(1, -1 - x);
    else if (x instanceof Uint8Array) { head(2, x.length); out.push(...x); }
    else if (typeof x === 'string') { const b = new TextEncoder().encode(x); head(3, b.length); out.push(...b); }
    else if (Array.isArray(x)) { head(4, x.length); x.forEach(item); }
    else if (x instanceof Map) { head(5, x.size); for (const [k, y] of x) { item(k); item(y); } }
    else throw Error(`enc: ${typeof x}`);
  };
  item(v);
  return Uint8Array.from(out);
}

const scope = new Uint8Array(16).fill(0x11), soulScope = new Uint8Array(16).fill(0xab), words = new TextEncoder();
const SOUL = `s_${'ab'.repeat(16)}-3`, OTHER = `s_${'ab'.repeat(16)}-4`;
// a body named by reference (field 30 → {21: id}) and linked to its Soul (`souls:body-of`, public audience); one
// body of a Soul that is named nowhere; and a thing that is no body
const body = (n, soul, name) => new Map([[1, [scope, n]], [2, 'souls:humanoid@1'], [6, new Map(name ? [[30, new Map([[21, [scope, 100 + n]]])]] : [])],
  [9, [[[scope, 50 + n], 'souls:body-of@1', [soulScope, soul], new Map([[1, 1]])]]]]);
const records = [body(1, 3, true), body(2, 4, false), new Map([[1, [scope, 9]], [2, 'eden:place@1'], [6, new Map()]])];
const said = [[[scope, 101], words.encode('Avery Quill')]];
// the world's replica, a stand-in for its WASM: a player whose snapshot is these records
const fakeReplica = (snapshot) => `export default async function init() {}
const bytes = Uint8Array.from(atob(${JSON.stringify(Buffer.from(snapshot).toString('base64'))}), (c) => c.charCodeAt(0));
export class StreamPlayer { static fromBaseline() { return new StreamPlayer(); } next() { return 0n; } playDeferred() {} verify() {} snapshot() { return bytes; } }`;

/** A stand-in for a world's public addresses: its stream at /s/eden/, its replica at /w/eden/v2/replica/<v>/. */
async function standIn(port, { delayMs = 0, words: w = said } = {}) {
  const files = new Map([['/s/eden/pointer', enc(new Map([[2, 500000], [3, new Uint8Array(34).fill(7)], [8, new Uint8Array(32).fill(9)]]))],
    [`/headers/${'07'.repeat(34)}`, new Uint8Array([1])], [`/s/eden/g/${'09'.repeat(32)}/baseline`, new Uint8Array([2])],
    [`/s/eden/g/${'09'.repeat(32)}/baseline.text`, enc(w)]]);
  const asked = [];
  const server = createServer((req, res) => {
    asked.push(req.url);
    const path = new URL(req.url, 'http://x').pathname;
    const body = /^\/w\/eden\/v2\/replica\/[0-9a-f]{16}\/replica\.js$/.test(path) ? Buffer.from(fakeReplica(enc(records)))
      : /^\/w\/eden\/v2\/replica\/[0-9a-f]{16}\/replica_bg\.wasm$/.test(path) ? Buffer.from([0]) : files.get(path);
    setTimeout(() => (body ? res.writeHead(200).end(body) : res.writeHead(404).end()), delayMs);
  });
  await new Promise((ok) => server.listen(port, '127.0.0.1', ok));
  return { origin: `http://127.0.0.1:${port}`, asked, close: () => new Promise((ok) => server.close(ok)) };
}

test('grantOf takes the page\'s Soul ids of new-engine Souls and nothing else', () => {
  assert.equal(grantOf(SOUL), `soul-${'ab'.repeat(16)}-3`);
  for (const id of ['s_Avery', 'soul:a.b', `s_${'ab'.repeat(16)}`, `s_${'AB'.repeat(16)}-3`, `x_${'ab'.repeat(16)}-3`, null]) assert.equal(grantOf(id), null, String(id));
  assert.deepEqual(cbor(enc(new Map([[1, [new Uint8Array([1, 2]), 'a', -3]]]))), new Map([[1, [new Uint8Array([1, 2]), 'a', -3]]]));
});

test('a Soul\'s card takes its name as text, and only on its Soul\'s path', () => {
  const html = readFileSync(new URL('../../apps/web/index.html', import.meta.url), 'utf8');
  const s = withWorldMeta(html, { name: 'Eden', url: 'https://soul.game/w/eden/', soul: SOUL, soulName: ' Bo "<b>" ' });
  assert.match(s, /<meta property="og:title" content="Bo &quot;&lt;b&gt;&quot; in Eden · Souls"/);
  assert.match(s, /<meta property="og:description" content="Bo &quot;&lt;b&gt;&quot; living in Eden, a persistent world in Souls\. Watch it live\."/);
  assert.doesNotMatch(withWorldMeta(html, { name: 'Eden', url: 'https://soul.game/w/eden/', soulName: 'Bo' }), /Bo in Eden/, 'no Soul path: the world\'s card');
  assert.match(withWorldMeta(html, { name: 'Eden', url: 'https://soul.game/w/eden/', soul: SOUL, soulName: '  ' }), /<title>A Soul in Eden · Souls<\/title>/);
});

test('a Soul\'s name is read from its world\'s public stream, kept a while, and never waited on past the bound', async (t) => {
  const P = await testPort(2);
  const world = await standIn(P), slow = await standIn(P + 1, { delayMs: 2500 });
  t.after(async () => { await world.close(); await slow.close(); });
  const at = (s) => ({ stream: `${s.origin}/s/eden/`, replica: `${s.origin}/w/eden/v2/replica/${'0'.repeat(16)}/` });
  const names = soulNames({ waitMs: 1500, readMs: 3000, keepMs: 60_000 });
  assert.equal(await names.nameOf(at(world), SOUL), 'Avery Quill');
  assert.equal(await names.nameOf(at(world), OTHER), null, 'a body with no name');
  assert.equal(await names.nameOf(at(world), 's_Avery'), null, 'no new-engine Soul id: no read');
  assert.equal(world.asked.filter((u) => u.endsWith('/pointer')).length, 1, 'one read, kept');
  const began = Date.now();
  assert.equal(await names.nameOf(at(slow), SOUL), null, 'a slow world: no name in time');
  assert.ok(Date.now() - began < 2000, `answered in ${Date.now() - began} ms`);
});

test('a shared Soul link\'s card names the Soul, and a Soul the world names nowhere keeps "A Soul in <world>"', async (t) => {
  const dir = mkdtempSync(join(tmpdir(), 'launcher-soul-names-'));
  const webDir = join(dir, 'web'), templatesDir = join(dir, 'templates'), dataDir = join(dir, 'data'); mkdirSync(webDir); mkdirSync(templatesDir);
  copyFileSync(new URL('../../apps/web/index.html', import.meta.url).pathname, join(webDir, 'index.html'));
  writeFileSync(join(dir, 'replica.js'), 'export default 1;'); writeFileSync(join(dir, 'replica_bg.wasm'), 'wasm');   // the served replica, by version
  const P = await testPort(6), base = `http://127.0.0.1:${P + 4}`, fake = new URL('./fake-world.mjs', import.meta.url).pathname;
  const world = await standIn(P + 5);
  const binding = join(dir, 'binding.json'), routesFile = join(dir, 'routes.json');
  const L = await openLauncher({ port: P + 4, range: [P, P + 3], dataDir, webDir, templatesDir, eager: 0, log: () => {}, cutoverBindingFile: binding,
    publicOrigin: base, soulNamesOrigin: world.origin,
    command: (w, port) => ({ cmd: process.execPath, args: [fake], env: { ...process.env, WORLD_KEY: w.slug, PORT: String(port) } }) });
  t.after(async () => { await L.close(); await world.close(); rmSync(dir, { recursive: true, force: true }); });
  const r = await fetch(`${base}/__sim/worlds`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ name: 'Eden' }) });
  assert.equal(r.status, 201);
  const eden = (await r.json()).slug;
  writeFileSync(routesFile, JSON.stringify({ schema: 'souls/world-routes/1', worlds: { eden: { canonical: true, stream: '/s/eden/' } } }));
  writeFileSync(binding, JSON.stringify({ oldWorldId: `${eden}-1`, canonicalSlug: 'eden', routesFile, clientDir: dir }));
  await new Promise((ok) => setTimeout(ok, 1100));   // the launcher looks at the binding file once a second

  const bot = { headers: { 'user-agent': 'Twitterbot/1.0', accept: '*/*' } };
  const tag = (html, k) => new RegExp(`<meta (?:property|name)="${k}" content="([^"]*)"`).exec(html)?.[1] ?? null;
  const got = {};
  for (const [id, title] of [[SOUL, 'Avery Quill in Eden · Souls'], [OTHER, 'A Soul in Eden · Souls'], ['s_Avery', 'A Soul in Eden · Souls']]) {
    const path = `/w/${eden}/soul/${id}`, res = await fetch(`${base}${path}`, bot);
    assert.equal(res.status, 200, path);
    const html = await res.text();
    got[path] = Object.fromEntries(['og:title', 'twitter:title', 'og:description', 'og:url'].map((k) => [k, tag(html, k)]));
    assert.deepEqual([tag(html, 'og:title'), tag(html, 'twitter:title')], [title, title], path);
    assert.match(html, new RegExp(`<title>${title}</title>`), path);
    assert.equal(tag(html, 'og:url'), `${base}${path}`, path);
  }
  if (process.env.SOUL_NAMES_OUT) writeFileSync(process.env.SOUL_NAMES_OUT, JSON.stringify(got, null, 1));
  const page = await (await fetch(`${base}/w/${eden}/`, bot)).text();
  assert.equal(tag(page, 'og:title'), 'Eden · Souls', 'the world\'s own card is unchanged');
});
