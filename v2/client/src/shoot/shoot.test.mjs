// G10 (#2800): `shoot` is anonymous, says why when there is no browser and answers in words, and sends the creator's
// list picture. The browser itself is driven in the proof (a local world, a warm profile), not here.
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { help } from '../cli/souls.mjs';
import { NO_BROWSER, anonymous, drawnOf, pageOf, parseShoot, runShoot, setListPicture, shoot } from './shoot.mjs';

test('the arguments: a name, --eyes, the output, the size; picture needs its world, directory and person', () => {
  const o = parseShoot(['the', 'west', 'chair', '--out', 'c.jpg', '--size', '640x360']);
  assert.deepEqual([o.name, o.out, o.size, o.eyes], ['the west chair', 'c.jpg', [640, 360], false]);
  assert.equal(parseShoot(['Oriel', '--eyes']).out, 'shot-Oriel.png');
  assert.throws(() => parseShoot([]), { code: 'usage' });
  assert.throws(() => parseShoot(['x', '--out', 'x.gif']), { code: 'usage' });
  assert.throws(() => parseShoot(['picture', 'a.png', '--world', 'w']), { code: 'usage' });
  assert.equal(parseShoot(['picture', 'a.png', '--world', 'w', '--directory', 'http://d', '--as', 'ann']).picture, 'a.png');
});

test('the browser opens the page anonymous: no sign-in parameter, no credentials, the moment kept', () => {
  const u = new URL(anonymous('https://u:p@soul.example/v2/?stream=/s/a/&directory=https://d&gateway=wss://g&as=ann&token=x#w=eden&l=ab&t=5'));
  assert.deepEqual([...u.searchParams.keys()].sort(), ['shot', 'stream']);
  assert.equal(u.username + u.password, '');
  assert.equal(u.hash, '#w=eden&l=ab&t=5', "V9's link places the shot in time");
});

test('the page: --page, SOULS_PAGE, else the home\'s one world', () => {
  const home = mkdtempSync(join(tmpdir(), 'g10-'));
  assert.throws(() => pageOf({}, home), { code: 'which-page' });
  writeFileSync(join(home, 'config.json'), JSON.stringify({ worlds: { eden: { url: 'https://soul.example/eden', page: 'https://soul.example/v2/?world=eden' } } }));
  assert.equal(pageOf({}, home), 'https://soul.example/v2/?world=eden');
  assert.equal(pageOf({}, home, { SOULS_PAGE: 'https://x/' }), 'https://x/');
  assert.equal(pageOf({ page: 'https://y/' }, home), 'https://y/');
});

test('A3: with no browser, the answer is words and why', async () => {
  const home = mkdtempSync(join(tmpdir(), 'g10-'));
  mkdirSync(home, { recursive: true });
  const asked = [];
  const ask = async (req) => (asked.push(req.op), req.op === 'look' ? { room: { name: 'room 1' }, here: ['lamp 7'] } : { found: [{ name: 'lamp 7' }] });
  const words = await runShoot(['lamp', '--page', 'https://soul.example/v2/'], { home, ask, pw: null });
  assert.equal(words.picture, null);
  assert.equal(words.why, NO_BROWSER);
  assert.deepEqual(words.words, { brief: { room: { name: 'room 1' }, here: ['lamp 7'] }, found: { found: [{ name: 'lamp 7' }] } });
  assert.deepEqual(asked.sort(), ['find', 'look']);
  const none = await runShoot(['lamp', '--page', 'https://soul.example/v2/'], { home, pw: null });
  assert.equal(none.words, null);
  assert.match(none.note, /no Soul/);
});

test('picture: the shot goes to the directory as base64url, signed in as the creator', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'g10-')), file = join(dir, 'shot.png');
  writeFileSync(file, Buffer.from([0x89, 0x50, 0x4e, 0x47]));
  let sent;
  const get = async (url, init) => ((sent = { url, init }), { ok: true, json: async () => ({ world: { picture: 'data:image/png;base64,iVBORw==' } }) });
  const r = await setListPicture({ directory: 'http://127.0.0.1:9/', world: 'mine', as: 'ann', file }, get);
  assert.equal(sent.url, 'http://127.0.0.1:9/v1/worlds/settings');
  assert.equal(sent.init.headers.authorization, 'Bearer test:ann');
  assert.deepEqual(JSON.parse(sent.init.body), { world: 'mine', picture: 'iVBORw' });
  assert.equal(r.ok, true);
  const refused = async () => ({ ok: false, status: 403, json: async () => ({ refused: 'not-the-creator' }) });
  await assert.rejects(setListPicture({ directory: 'http://d/', world: 'mine', as: 'bob', file }, refused), { code: 'not-the-creator' });
});

/** #5934: a stand-in for Playwright: a page that is ready by `how` ('capture', 'shot-ready' or neither), whose
 *  screenshots are `shotBytes` long, and whose full Chromium is missing when `noFull`. */
function fakePw({ how, shotBytes = 1000, noFull = false, shots = [] }) {
  const page = {
    goto: async () => {},
    waitForTimeout: async () => {},
    screenshot: async (o) => { shots.push(o); return Buffer.alloc(shotBytes); },
    waitForFunction: async (fn) => {
      const g = globalThis, kept = [g.v2, g.__shotReady];
      g.v2 = how === 'capture' ? { capture: { ready: () => true } } : undefined;
      g.__shotReady = how === 'shot-ready';
      try { const v = fn(); if (!v) throw new Error('timeout'); return { jsonValue: async () => v }; } finally { [g.v2, g.__shotReady] = kept; }
    },
    evaluate: async (fn, args) => {
      const src = String(fn);
      if (src.includes('webgl2')) return true;
      if (src.includes('capture.aim')) return { spot: { id: 'n-1', name: args[0], role: args[0] === 'Oriel' ? 'soul' : 'thing' }, aim: { eye: [1, 2, 3], target: [0, 0, 0] } };
      if (src.includes('director')) return 1_000_000;
      return undefined;
    },
  };
  return { chromium: { launchPersistentContext: async (_, o) => {
    if (noFull && o.channel === 'chromium') throw new Error("Executable doesn't exist at /x");
    return { pages: () => [page], clearCookies: async () => {}, close: async () => {} };
  } } };
}

test('#5934 A1, A2: a page with no capture hook is drawn with its own camera, and the answer says so; --eyes there is refused', async () => {
  const home = mkdtempSync(join(tmpdir(), 'g10-')), out = join(home, 'lamp.png'), shots = [];
  const r = await shoot(parseShoot(['lamp']), { page: 'https://soul.example/w/x/', out, profile: join(home, 'p'), pw: fakePw({ how: 'shot-ready', shots }) });
  assert.deepEqual([r.ok, r.picture, r.spot, r.camera.mode, r.eyes], [true, out, null, 'page', false]);
  assert.match(r.camera.is, /page's own camera/);
  assert.match(r.fallback, /no capture hook/);
  assert.equal(shots.at(-1).path, out);
  await assert.rejects(shoot(parseShoot(['Oriel', '--eyes']), { page: 'https://soul.example/w/x/', out, profile: join(home, 'p'), pw: fakePw({ how: 'shot-ready' }) }), { code: 'eyes-need-capture' });
});

test('#5934 A2: with the capture hook the camera is named: aimed at a thing, or the Soul\'s own eyes', async () => {
  const home = mkdtempSync(join(tmpdir(), 'g10-')), out = join(home, 'x.png');
  const aimed = await shoot(parseShoot(['lamp']), { page: 'https://soul.example/v2/', out, profile: join(home, 'p'), pw: fakePw({ how: 'capture' }) });
  assert.deepEqual([aimed.camera.mode, aimed.camera.eye, aimed.spot.name], ['aimed', [1, 2, 3], 'lamp']);
  const eyes = await shoot(parseShoot(['Oriel', '--eyes']), { page: 'https://soul.example/v2/', out, profile: join(home, 'p'), pw: fakePw({ how: 'capture' }) });
  assert.deepEqual([eyes.camera.mode, eyes.eyes], ['eyes', true]);
  assert.match(eyes.camera.is, /own eyes/);
});

test('#5934 A1: no flag at all: a page that stays drawn counts, a blank one is refused', async () => {
  const home = mkdtempSync(join(tmpdir(), 'g10-'));
  const page = (bytes) => fakePw({ how: null, shotBytes: bytes }).chromium.launchPersistentContext(home, {}).then((c) => c.pages()[0]);
  assert.equal((await drawnOf(await page(60_000), { fallback: true, held: 0 })).ready, 'canvas');
  await assert.rejects(drawnOf(await page(5_000), { fallback: true, held: 0 }), { code: 'page-not-drawing' });
  await assert.rejects(drawnOf(await page(60_000), { fallback: false }), { code: 'page-not-drawing' }, 'callers that need the hook still wait for it');
});

test('#5934 A3: the answer names the browser that drew it, and the words name the install', async () => {
  const home = mkdtempSync(join(tmpdir(), 'g10-')), out = join(home, 'x.png');
  const full = await shoot(parseShoot(['lamp']), { page: 'https://soul.example/v2/', out, profile: join(home, 'p'), pw: fakePw({ how: 'capture' }) });
  assert.equal(full.browser, 'chromium');
  const shell = await shoot(parseShoot(['lamp']), { page: 'https://soul.example/v2/', out, profile: join(home, 'p'), pw: fakePw({ how: 'capture', noFull: true }) });
  assert.equal(shell.browser, 'default', 'only the headless shell: Playwright\'s default drew it');
  assert.match(NO_BROWSER, /npx playwright install chromium/);
  assert.match(NO_BROWSER, /--only-shell/);
  const pictures = help(home, null, 'pictures').text; // K32 (#6083): the pictures page
  assert.match(pictures, /npx playwright install chromium/);
  for (const camera of ['eyes', 'aimed', 'page']) assert.ok(pictures.includes(`("${camera}")`), camera);
});
