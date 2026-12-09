// #6352: a release's feed item announces the client the worlds serve (the pin), on its line, and a home's `news` says
// from it whether that home is behind.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { spawn } from 'node:child_process';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { pinnedClient } from '../../v2/client/test/compat/pinned/source.mjs';
import { releaseItem, UPGRADE_015X } from './deploy/ship/release-item.mjs';
import { checkPost } from './feed.mjs';

const ORIGIN = 'https://soul.test';
const pin = (version, minVersion = '0.1.0') => ({ version, minVersion, sha256: 'a'.repeat(64), bytes: 1, kit: { version: '2.2', protocol: 2 } });

test('a release item names the pinned client and its line, never the release number or the launcher client', () => {
  const item = releaseItem({ version: '0.157', origin: ORIGIN, pin: pin('0.1.0'), lastPin: pin('0.0.9') });
  assert.deepEqual(item, {
    kind: 'release', version: '0.1.0', line: 'soul', title: 'Soul 0.157', url: `${ORIGIN}/changelog#v0.157`,
    body: `Release 0.157 is live. Soul client 0.1.0 on the soul line. ${UPGRADE_015X(ORIGIN)}`, minClient: '0.1.0',
  });
  const [why, stored] = checkPost(item, () => false);
  assert.equal(why, null);
  assert.equal(stored.line, 'soul', 'the feed keeps the line');
  assert.equal(stored.version, '0.1.0');
  assert.match(checkPost({ kind: 'event', title: 'x', line: 'soul' }, () => false)[0], /^line:/, 'only a release has a line');
});

test('a release that keeps the pinned client says the client is unchanged; a raised floor says who must upgrade', () => {
  assert.equal(releaseItem({ version: '0.158', origin: ORIGIN, pin: pin('0.4.2', '0.4.0'), lastPin: pin('0.4.2', '0.4.0') }).body,
    `Release 0.158 is live. The Soul client is unchanged: 0.4.2 on the soul line. ${UPGRADE_015X(ORIGIN)}`);
  assert.equal(releaseItem({ version: '0.158', origin: ORIGIN, pin: pin('0.4.2', '0.4.0'), lastPin: pin('0.4.1', '0.1.0') }).body,
    `Release 0.158 is live. Soul client 0.4.2 on the soul line. Clients older than 0.4.0 must upgrade: upgrade. ${UPGRADE_015X(ORIGIN)}`);
  // #6352 A4: the one command for a 0.15x home, at the release's own address
  assert.equal(UPGRADE_015X(ORIGIN), 'A home on a 0.15x client takes it with one command: `curl -fsSLo soul.mjs https://soul.test/w/eden/eden.mjs && node soul.mjs upgrade`.');
  assert.throws(() => releaseItem({ version: '0.158', origin: ORIGIN, pin: null }), /no client version/);
});

// The client's `news`, run as the client is run (K14: nothing outside v2/ imports from it), against a stand-in site that
// serves the item; its answer is read as data.
const CLIENT = (await pinnedClient()).cli;   // the client the worlds serve (#7363)
const news = (home) => new Promise((ok) => {
  const p = spawn(process.execPath, [CLIENT, 'news'], { cwd: home, env: { PATH: process.env.PATH, HOME: home, SOULS_HOME: home, BRAIN_MODE: 'fake' }, stdio: ['ignore', 'pipe', 'pipe'] });
  let out = '', err = '';
  p.stdout.on('data', (d) => { out += d; });
  p.stderr.on('data', (d) => { err += d; });
  p.on('close', () => { try { ok(JSON.parse(out.trim().split('\n').at(-1))); } catch { ok({ raw: out + err }); } });
});

test('with the pin at 0.1.0, the item for release 0.157 makes `news` say a 0.1.0 home is current and a 0.0.9 home behind', async () => {
  const item = { id: 'f38', at: '2026-12-06T10:17:49.320Z', ...checkPost(releaseItem({ version: '0.157', origin: ORIGIN, pin: pin('0.1.0') }), () => false)[1] };
  const server = createServer((req, res) => {
    if (new URL(req.url, 'http://x').pathname !== '/v1/feed') return res.writeHead(404).end('{}');
    res.setHeader('content-type', 'application/json');
    res.end(JSON.stringify({ items: [item], next: 'f38' }));
  });
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
  const site = `http://127.0.0.1:${server.address().port}`;
  const behindOn = async (client) => {
    const home = mkdtempSync(join(tmpdir(), 'release-item-'));
    try {
      writeFileSync(join(home, 'config.json'), JSON.stringify({ client, worlds: { eden: { url: `${site}/w/eden` } } }));
      const out = await news(home);
      const got = out.items?.find((i) => i.id === 'f38');
      assert.ok(got, JSON.stringify(out));
      return got.behind;
    } finally { rmSync(home, { recursive: true, force: true }); }
  };
  try {
    assert.equal(await behindOn('0.1.0'), false);
    assert.equal(await behindOn('0.0.9'), true);
  } finally { server.close(); }
});
