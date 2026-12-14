// node --test tools/world-launcher/share-card.test.mjs (launcher, a fake world, the web build's own index.html)
// #8158: every page shared the home page's picture, and a shared Soul (a `#soul/<id>` fragment) had no card at all. A
// world's page now carries its own cover, and a Soul's link is a path (`/w/<slug>/soul/<id>`) with its own card.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { copyFileSync, mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { openLauncher } from './launcher.mjs';
import { soulPathId, withWorldMeta } from './page-meta.mjs';
import { testPort } from '../lib/test-port.ts';

const indexHtml = new URL('../../apps/web/index.html', import.meta.url).pathname;
const tag = (html, k) => new RegExp(`<meta (?:property|name)="${k}" content="([^"]*)"`).exec(html)?.[1] ?? null;
const card = (html) => Object.fromEntries(['og:title', 'og:description', 'og:url', 'og:image', 'og:image:alt', 'og:image:width', 'og:image:height', 'twitter:card', 'twitter:title', 'twitter:image', 'twitter:image:alt'].map((k) => [k, tag(html, k)]));

test('soulPathId takes the page\'s public Soul ids and nothing else', () => {
  assert.equal(soulPathId('/soul/s_Avery'), 's_Avery');
  assert.equal(soulPathId('/soul/soul%3Aa.b/'), 'soul:a.b');
  for (const rest of ['/', '/soul/', '/soul/a/b', '/soul/%E0%A4%A', '/soul/-x', '/v1/soul/x', '/souls/x']) assert.equal(soulPathId(rest), null, rest);
});

test('a world\'s card is its cover; a Soul\'s card names the world; no cover keeps the build\'s card', () => {
  const html = readFileSync(indexHtml, 'utf8');
  const home = card(html);
  const w = card(withWorldMeta(html, { name: 'Eden', url: 'https://soul.game/w/eden/', image: { url: 'https://soul.game/__sim/thumbs/eden/a.jpg', width: 1280, height: 720 } }));
  assert.deepEqual([w['og:image'], w['twitter:image'], w['og:image:alt'], w['twitter:image:alt'], w['og:image:width'], w['og:image:height']],
    ['https://soul.game/__sim/thumbs/eden/a.jpg', 'https://soul.game/__sim/thumbs/eden/a.jpg', 'A view of Eden', 'A view of Eden', '1280', '720']);
  const o = card(withWorldMeta(html, { name: 'Eden', url: 'https://soul.game/w/eden/', image: { url: 'https://soul.game/__sim/thumbs/eden/b.jpg' } }));
  assert.deepEqual([o['og:image'], o['og:image:width'], o['og:image:height']], ['https://soul.game/__sim/thumbs/eden/b.jpg', null, null], 'an owner\'s picture of unknown size names none');
  const s = withWorldMeta(html, { name: 'Eden', url: 'https://soul.game/w/eden/', image: null, soul: 'soul:a.b' });
  assert.equal(card(s)['og:title'], 'A Soul in Eden · Souls');
  assert.equal(card(s)['og:url'], 'https://soul.game/w/eden/soul/soul%3Aa.b');
  assert.match(s, /<link rel="canonical" href="https:\/\/soul\.game\/w\/eden\/soul\/soul%3Aa\.b"/);
  assert.match(s, /<link rel="alternate" type="text\/markdown" href="https:\/\/soul\.game\/w\/eden\/instructions\.md"/, 'the instructions stay the world\'s');
  assert.equal(card(s)['og:image'], home['og:image'], 'no cover: the build\'s own card');
});

test('the launcher serves each world\'s own cover, and a Soul\'s path its card, to a crawler', async (t) => {
  const dir = mkdtempSync(join(tmpdir(), 'launcher-share-card-'));
  const webDir = join(dir, 'web'), templatesDir = join(dir, 'templates'), dataDir = join(dir, 'data'); mkdirSync(webDir); mkdirSync(templatesDir);
  copyFileSync(indexHtml, join(webDir, 'index.html'));
  const P = await testPort(5), base = `http://127.0.0.1:${P + 4}`, fake = new URL('./fake-world.mjs', import.meta.url).pathname;
  const binding = join(dir, 'binding.json'), routesFile = join(dir, 'routes.json');
  const L = await openLauncher({ port: P + 4, range: [P, P + 3], dataDir, webDir, templatesDir, eager: 0, log: () => {}, cutoverBindingFile: binding,
    publicOrigin: base, command: (w, port) => ({ cmd: process.execPath, args: [fake], env: { ...process.env, WORLD_KEY: w.slug, PORT: String(port) } }) });
  t.after(async () => { await L.close(); rmSync(dir, { recursive: true, force: true }); });
  const make = async (name) => { const r = await fetch(`${base}/__sim/worlds`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ name }) }); assert.equal(r.status, 201); return (await r.json()).slug; };
  const eden = await make('Eden'), other = await make('Willow Hollow');
  const shas = {};
  for (const [slug, c] of [[eden, 'a'], [other, 'b']]) {   // a drawn cover each, as coverKeeper keeps them
    const sha = c.repeat(64); shas[slug] = sha; mkdirSync(join(dataDir, 'covers', slug), { recursive: true });
    writeFileSync(join(dataDir, 'covers', slug, `${sha}.jpg`), 'jpeg');
    writeFileSync(join(dataDir, 'covers', slug, 'cover.json'), JSON.stringify({ schema: 'world-cover/1', sha, at: Date.now(), eye: '0,0,0', look: '0,0,0' }));
  }
  writeFileSync(routesFile, JSON.stringify({ schema: 'souls/world-routes/1', worlds: { eden: { canonical: true, stream: '/s/eden/' } } }));
  writeFileSync(binding, JSON.stringify({ oldWorldId: `${eden}-1`, canonicalSlug: 'eden', routesFile, clientDir: dir }));
  await new Promise((ok) => setTimeout(ok, 1100));   // the launcher looks at the binding file once a second

  const bot = { headers: { 'user-agent': 'Twitterbot/1.0', accept: '*/*' } };
  const got = {};
  // Eden is on the new engine (the launcher's page, as every new world's); the other is an old-engine world whose running
  // process serves its own front page, so only its Soul path is the launcher's
  for (const [slug, name, paths] of [[eden, 'Eden', ['/', '/soul/s_Avery']], [other, 'Willow Hollow', ['/soul/s_Avery']]]) {
    for (const path of paths.map((p) => `/w/${slug}${p}`)) {
      const r = await fetch(`${base}${path}`, bot);
      assert.equal(r.status, 200, path);
      const c = card(await r.text()); got[path] = c;
      assert.equal(c['og:image'], `${base}/__sim/thumbs/${slug}/${shas[slug]}.jpg`, path);
      assert.equal(c['twitter:image'], c['og:image'], path);
      assert.equal(c['og:image:alt'], `A view of ${name}`, path);
      assert.deepEqual([c['og:image:width'], c['og:image:height']], ['1280', '720'], path);
      assert.equal(c['og:title'], path.includes('/soul/') ? `A Soul in ${name} · Souls` : `${name} · Souls`, path);
      assert.equal(c['og:url'], `${base}${path}`, path);
    }
  }
  if (process.env.SHARE_CARD_OUT) writeFileSync(process.env.SHARE_CARD_OUT, JSON.stringify(got, null, 1));
  assert.equal((await fetch(`${base}/__sim/thumbs/${eden}/${shas[eden]}.jpg`)).status, 200, 'the picture itself is served');
});
