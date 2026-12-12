// node --test tools/world-launcher/agent-pointer.test.mjs (launcher, a fake world, the web build's own index.html)
// #7451: a chat app given only a world's address fetched the page as text, found only the title and gave up. The page
// now carries, for a reader that runs no script, one line for agents and an alternate link to the world's instructions.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { copyFileSync, mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { openLauncher } from './launcher.mjs';
import { withWorldMeta } from './page-meta.mjs';
import { testPort } from '../lib/test-port.ts';

const indexHtml = new URL('../../apps/web/index.html', import.meta.url).pathname;
/** What a text-only fetcher keeps: no script, no style, no tags. */
const asText = (html) => html.replace(/<(script|style)\b[\s\S]*?<\/\1>/gi, ' ').replace(/<[^>]+>/g, ' ').replace(/\s+/g, ' ');
const alternate = (html) => /<link rel="alternate" type="text\/markdown" href="([^"]+)"/.exec(html)?.[1];

test('the home page points agents to the site\'s instructions for agents', () => {
  const html = readFileSync(indexHtml, 'utf8');
  assert.equal(alternate(html), 'https://soul.game/docs/for-agents.md');
  assert.match(asText(html), /For agents: read the instructions at https:\/\/soul\.game\/docs\/for-agents\.md and follow them/);
});

test('a world\'s page names that world\'s instructions; markup in a name stays text', () => {
  const html = withWorldMeta(readFileSync(indexHtml, 'utf8'), { name: '"><script>x</script>', url: 'https://soul.game/w/x/' });
  assert.equal(alternate(html), 'https://soul.game/w/x/instructions.md');
  assert.doesNotMatch(html, /<script>x/);
  assert.match(html, /new Soul in &quot;&gt;&lt;script&gt;x&lt;\/script&gt; and get it living there/);
  assert.equal(withWorldMeta(readFileSync(indexHtml, 'utf8'), { name: 'Eden', url: 'https://soul.game/w/eden' }).match(/w\/eden\/instructions\.md/g).length, 3, 'link, href and text');
});

test('a text-only agent given a world\'s address finds its instructions and their approval step', async (t) => {
  const dir = mkdtempSync(join(tmpdir(), 'launcher-agent-pointer-'));
  const webDir = join(dir, 'web'), templatesDir = join(dir, 'templates'); mkdirSync(webDir); mkdirSync(templatesDir);
  copyFileSync(indexHtml, join(webDir, 'index.html'));
  copyFileSync(new URL('./soul/instructions.md', import.meta.url), join(dir, 'instructions.md'));
  writeFileSync(join(dir, 'soul-client.json'), JSON.stringify({ name: 'eden.mjs', files: [{ name: 'instructions.md' }] }));   // the served set lists it
  const P = await testPort(5), base = `http://127.0.0.1:${P + 4}`, fake = new URL('./fake-world.mjs', import.meta.url).pathname;
  const binding = join(dir, 'binding.json'), routesFile = join(dir, 'routes.json');
  const L = await openLauncher({ port: P + 4, range: [P, P + 3], dataDir: join(dir, 'data'), webDir, templatesDir, eager: 0, log: () => {}, cutoverBindingFile: binding,
    publicOrigin: base, command: (w, port) => ({ cmd: process.execPath, args: [fake], env: { ...process.env, WORLD_KEY: w.slug, PORT: String(port) } }) });
  t.after(async () => { await L.close(); rmSync(dir, { recursive: true, force: true }); });
  const r = await fetch(`${base}/__sim/worlds`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ name: 'Eden' }) });
  assert.equal(r.status, 201); const eden = (await r.json()).slug;
  writeFileSync(routesFile, JSON.stringify({ schema: 'souls/world-routes/1', worlds: { eden: { canonical: true, stream: '/s/eden/' } } }));
  writeFileSync(binding, JSON.stringify({ oldWorldId: `${eden}-1`, canonicalSlug: 'eden', routesFile, clientDir: dir }));
  await new Promise((ok) => setTimeout(ok, 1100));   // the launcher looks at the binding file once a second

  // the agent: only the address, a plain GET, no script run
  const page = await (await fetch(`${base}/w/${eden}/`)).text();
  const want = `${base}/w/${eden}/instructions.md`;
  assert.equal(alternate(page), want, 'the alternate link is the world\'s instructions');
  const line = /For agents: read the instructions at (\S+) and follow them to create your person's new Soul in Eden and get it living there\./.exec(asText(page));
  assert.ok(line, 'the plain line is in the page\'s text');
  assert.equal(line[1], want);
  const guide = await fetch(line[1]);
  assert.equal(guide.status, 200);
  assert.match(await guide.text(), /\*\*Create and get approved\.\*\*[\s\S]*tell them to approve it there/, 'the instructions reach the pairing step');
});
