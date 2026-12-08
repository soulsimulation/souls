// #6360: an unknown root path asked for by a browser is the site's "No page here" page, answered by the launcher;
// an API client keeps the JSON, and file requests are untouched.
// #6382: a malformed percent-escape under /world-assets/ is the client's 400, and the catch-all 500 never hands the
// exception's text to the caller (a fixed message and a request id; the exception goes to the log).
import { test, before, after } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { openLauncher } from './launcher.mjs';
import { testPort } from '../lib/test-port.ts';

const PORT = Number(process.env.ERROR_PAGES_TEST_PORT ?? await testPort(4));
const dir = mkdtempSync(join(tmpdir(), 'launcher-error-pages-test-'));
const templatesDir = join(dir, 'templates'); mkdirSync(templatesDir);
writeFileSync(join(templatesDir, 'plain.json'), JSON.stringify({ schema: 'genesis/1', name: 'Plain', description: 'x', batches: [] }));
const webDir = join(dir, 'web'); mkdirSync(join(webDir, 'assets'), { recursive: true });
writeFileSync(join(webDir, 'index.html'), '<!doctype html><title>Souls</title>');
const lines = [];
let L;
before(async () => { L = await openLauncher({ port: PORT, range: [PORT + 1, PORT + 3], dataDir: join(dir, 'data'), webDir, templatesDir, eager: 0, log: (s) => lines.push(s) }); });
after(async () => { await L?.close(); });
const BROWSER = 'text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8';
const ask = (p, accept, method = 'GET') => fetch(`http://127.0.0.1:${PORT}${p}`, { method, headers: accept ? { accept } : {} });

test('#6360: an unknown root path asked for by a browser is the "No page here" page, with a link home', async () => {
  for (const p of ['/nope', '/eden', '/no-page-check']) {
    const r = await ask(p, BROWSER), body = await r.text();
    assert.equal(r.status, 404, p);
    assert.equal(r.headers.get('content-type'), 'text/html; charset=utf-8', p);
    assert.equal(r.headers.get('cache-control'), 'no-store', p);
    assert.match(body, /<title>No page here<\/title>/, p);
    assert.ok(body.includes(`There is nothing at ${p}.`), p);
    assert.match(body, /<a href="\/">See the worlds<\/a>/, p);
    assert.doesNotMatch(body, /<script|<link|src=/i, `${p}: static, nothing loaded from elsewhere`);
  }
  const head = await ask('/nope', BROWSER, 'HEAD');
  assert.equal(head.status, 404); assert.equal(head.headers.get('content-type'), 'text/html; charset=utf-8'); assert.equal(await head.text(), '');
  const odd = await (await ask("/a'b&c", BROWSER)).text();
  assert.ok(odd.includes('There is nothing at /a&#39;b&#38;c.'), 'the path is escaped');
  assert.equal(L.registry.worlds.length, 0, 'no world is made or asked');
});

test('#6360: API clients, file requests, the stream and the API keep their answers', async () => {
  for (const [p, accept] of [['/nope', 'application/json'], ['/nope', undefined], ['/nope', '*/*'], ['/assets/nope.js', BROWSER], ['/nope.png', BROWSER],
    ['/s/nope', BROWSER], ['/v1/nope', BROWSER], ['/__/nope', BROWSER], ['/mcp/nope', BROWSER]]) {
    const r = await ask(p, accept);
    assert.equal(r.status, 404, `${p} ${accept}`);
    assert.ok(r.headers.get('content-type').startsWith('application/json'), `${p} ${accept}: ${r.headers.get('content-type')}`);
  }
  assert.equal((await (await ask('/nope', 'application/json')).json()).code, 'not-found');
  const post = await fetch(`http://127.0.0.1:${PORT}/nope`, { method: 'POST', headers: { accept: BROWSER } });
  assert.ok(post.headers.get('content-type').startsWith('application/json'), 'only a GET or HEAD is a page ask');
});

test('#6382: a malformed percent-escape under /world-assets/ is a 400 with no exception text', async () => {
  for (const p of ['/world-assets/%FF', '/world-assets/a%E0%A4%A']) {
    const r = await ask(p), body = await r.text();
    assert.equal(r.status, 400, p);
    assert.equal(JSON.parse(body).code, 'bad-path', p);
    assert.doesNotMatch(body, /malformed|URIError/i, p);
  }
});

test('#6382: the catch-all 500 carries a fixed message and a request id; the exception goes to the log only', async () => {
  const site = L.registry.site;
  L.registry.site = () => { throw new Error('boom at /internal/secret/path'); };
  try {
    const r = await ask('/healthz'), body = await r.json();
    assert.equal(r.status, 500);
    assert.equal(body.code, 'internal');
    assert.equal(body.message, 'Something went wrong on our side.');
    assert.match(body.requestId, /^[0-9a-f]{12}$/);
    assert.doesNotMatch(JSON.stringify(body), /boom|internal\/secret/);
    assert.ok(lines.some((s) => s.includes(body.requestId) && s.includes('boom at /internal/secret/path')), 'the log has the exception under the id');
  } finally { L.registry.site = site; }
});
