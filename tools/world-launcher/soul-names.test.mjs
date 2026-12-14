// node --test tools/world-launcher/soul-names.test.mjs (the launcher, a stand-in world stream, the web build's index.html)
// #8167: a shared Soul link's card named no Soul ("A Soul in Eden"). The launcher now reads the name the world publishes
// to its viewers (its public stream) within a fixed bound, and keeps "A Soul in <world>" when it cannot.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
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

const scope = new Uint8Array(16).fill(0x11), soulScope = new Uint8Array(16).fill(0xab), utf8 = new TextEncoder();
const SOUL = `s_${'ab'.repeat(16)}-3`, OTHER = `s_${'ab'.repeat(16)}-4`, TWO = `s_${'ab'.repeat(16)}-5`, HELD = `s_${'ab'.repeat(16)}-6`;
const publicly = new Map([[1, 1]]);
// the public state: a body is a node whose name is a reference (field 30 → {21: id}), and a `souls:body-of` link joins
// it to its Soul
const node = (n, named) => [[scope, n], new Map([[1, 'souls:humanoid@1'], [5, new Map(named ? [[30, new Map([[21, [scope, 100 + n]]])]] : [])]])];
const bodyOf = (n, soul, audience = publicly) => [[scope, 50 + soul], new Map([[1, 'souls:body-of@1'], [2, [[scope, n], [soulScope, soul]]], [4, audience]])];
const baseline = enc(new Map([[1, 2], [2, new Uint8Array(34).fill(7)], [3, new Map([
  [2, [node(1, true), node(2, false), node(3, true), node(9, true)]],
  [3, [bodyOf(1, 3), bodyOf(2, 4), bodyOf(3, 5), bodyOf(3, 7), bodyOf(9, 6, new Map([[1, 2]]))]]])], [4, 0]]));
const said = enc([1, 3, 9].map((n) => [[scope, 100 + n], utf8.encode(n === 1 ? 'Avery Quill' : `Name ${n}`)]));
const generation = createHash('sha256').update(baseline).digest();

/** A stand-in for a world's public address: its stream at /s/eden/, and every address asked of it. */
async function standIn(t, { delayMs = 0 } = {}) {
  const files = new Map([['/s/eden/pointer', enc(new Map([[1, 200], [2, 500000], [3, new Uint8Array(34).fill(7)], [8, generation]]))],
    [`/s/eden/g/${generation.toString('hex')}/baseline`, baseline], [`/s/eden/g/${generation.toString('hex')}/baseline.text`, said]]);
  const asked = [];
  const server = createServer((req, res) => {
    asked.push(req.url.split('/').pop());
    const body = files.get(req.url);
    setTimeout(() => (body ? res.writeHead(200).end(body) : res.writeHead(404).end()), delayMs).unref();
  });
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
  t.after(() => { server.closeAllConnections(); server.close(); });
  const origin = `http://127.0.0.1:${server.address().port}`;
  return { origin, stream: `${origin}/s/eden/`, asked };
}
const timed = async (p) => { const began = performance.now(); const v = await p; return [v, performance.now() - began]; };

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

test('a Soul\'s name is read from its world\'s newest baseline alone, and kept', async (t) => {
  const world = await standIn(t), names = soulNames();
  assert.equal(await names.nameOf(world.stream, SOUL), 'Avery Quill');
  assert.equal(await names.nameOf(world.stream, OTHER), null, 'a body with no name');
  assert.equal(await names.nameOf(world.stream, TWO), null, 'a body two Souls\' links name');
  assert.equal(await names.nameOf(world.stream, HELD), null, 'a link that is not public');
  assert.deepEqual(world.asked.sort(), ['baseline', 'baseline.text', 'pointer'], 'one read, and none of its 200 parts');
});

test('one read per world at a time: asks that come meanwhile share it, and a failed read is kept too', async (t) => {
  const world = await standIn(t, { delayMs: 100 }), names = soulNames({ mostReads: 50 });
  const got = await Promise.all(Array.from({ length: 40 }, (_, i) => names.nameOf(world.stream, i % 2 ? SOUL : OTHER)));
  assert.deepEqual([...new Set(got)], [null, 'Avery Quill']);
  assert.equal(world.asked.filter((u) => u === 'pointer').length, 1);
  const none = `${world.origin}/s/none/`;
  for (let i = 0; i < 3; i++) assert.equal(await names.nameOf(none, SOUL), null);
  assert.equal(world.asked.filter((u) => u === 'pointer').length, 2, 'the failed read is not asked again while kept');
});

test('a slow world: the ask is answered at its bound, and the read stops at its own', async (t) => {
  const slow = await standIn(t, { delayMs: 60_000 }), names = soulNames({ waitMs: 200, readMs: 600 });
  const [name, ms] = await timed(names.nameOf(slow.stream, SOUL));
  assert.equal(name, null);
  assert.ok(ms >= 190 && ms < 600, `answered in ${Math.round(ms)} ms`);
  assert.equal(names.reads(), 1);
  for (let i = 0; names.reads() && i < 100; i++) await new Promise((ok) => setTimeout(ok, 50));
  assert.equal(names.reads(), 0, 'its thread is gone');
});

test('a fixed cap on reads across all worlds: past it an ask gets no name at once and starts nothing', async (t) => {
  const slow = [await standIn(t, { delayMs: 60_000 }), await standIn(t, { delayMs: 60_000 })], third = await standIn(t);
  const names = soulNames({ waitMs: 1000, readMs: 2000 });   // the default cap: 2
  const held = slow.map((w) => names.nameOf(w.stream, SOUL));
  assert.equal(names.reads(), 2);
  const [name, ms] = await timed(names.nameOf(third.stream, SOUL));
  assert.equal(name, null);
  assert.ok(ms < 100, `answered in ${Math.round(ms)} ms`);
  assert.equal(names.reads(), 2);
  assert.deepEqual(third.asked, []);
  await Promise.all(held);
  for (let i = 0; names.reads() && i < 100; i++) await new Promise((ok) => setTimeout(ok, 50));
  assert.equal(await names.nameOf(third.stream, SOUL), 'Avery Quill', 'read once a thread is free: the refusal is not kept');
});

test('a shared Soul link\'s card names the Soul, and a Soul the world names nowhere keeps "A Soul in <world>"', async (t) => {
  const dir = mkdtempSync(join(tmpdir(), 'launcher-soul-names-'));
  const webDir = join(dir, 'web'), templatesDir = join(dir, 'templates'), dataDir = join(dir, 'data'); mkdirSync(webDir); mkdirSync(templatesDir);
  copyFileSync(new URL('../../apps/web/index.html', import.meta.url).pathname, join(webDir, 'index.html'));
  const P = await testPort(5), base = `http://127.0.0.1:${P + 4}`, fake = new URL('./fake-world.mjs', import.meta.url).pathname;
  const world = await standIn(t);
  const binding = join(dir, 'binding.json'), routesFile = join(dir, 'routes.json');
  const L = await openLauncher({ port: P + 4, range: [P, P + 3], dataDir, webDir, templatesDir, eager: 0, log: () => {}, cutoverBindingFile: binding,
    publicOrigin: base, soulNamesOrigin: world.origin,
    command: (w, port) => ({ cmd: process.execPath, args: [fake], env: { ...process.env, WORLD_KEY: w.slug, PORT: String(port) } }) });
  t.after(async () => { await L.close(); rmSync(dir, { recursive: true, force: true }); });
  const r = await fetch(`${base}/__sim/worlds`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ name: 'Eden' }) });
  assert.equal(r.status, 201);
  const eden = (await r.json()).slug;
  writeFileSync(routesFile, JSON.stringify({ schema: 'souls/world-routes/1', worlds: { eden: { canonical: true, stream: '/s/eden/' } } }));
  writeFileSync(binding, JSON.stringify({ oldWorldId: `${eden}-1`, canonicalSlug: 'eden', routesFile, clientDir: dir }));
  await new Promise((ok) => setTimeout(ok, 1100));   // the launcher looks at the binding file once a second

  const bot = { headers: { 'user-agent': 'Twitterbot/1.0', accept: '*/*' } };
  const tag = (html, k) => new RegExp(`<meta (?:property|name)="${k}" content="([^"]*)"`).exec(html)?.[1] ?? null;
  // only a Soul-shaped id of a world that exists starts a read
  for (const path of [`/w/${eden}/`, `/w/${eden}/soul/s_Avery`, `/w/${eden}/soul/soul-${'ab'.repeat(16)}-3`, `/w/${eden}/soul/${SOUL}x`, `/w/nowhere/soul/${SOUL}`]) await (await fetch(`${base}${path}`, bot)).text();
  assert.equal((await fetch(`${base}/w/nowhere/soul/${SOUL}`, bot)).status, 404);
  assert.deepEqual(world.asked, []);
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
  assert.equal(world.asked.length, 3, 'one read for them all');
  const page = await (await fetch(`${base}/w/${eden}/`, bot)).text();
  assert.equal(tag(page, 'og:title'), 'Eden · Souls', 'the world\'s own card is unchanged');
});
