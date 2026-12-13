import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { ALLOW, GL_LOST, LIVE_WAIT_MS, arrivalLine, lagS, NO_SOUL_TO_FOLLOW, SKIPPED_AFTER_GL_LOST, SKIPPED_AFTER_LOAD, badResponse, brief, dayOfTick, feedGaps, feedLine, readFeedGaps, followSoul, glLossWatch, manifestPathFindings, settleMisses, siteProbes, verdict, walkBackMiss } from './controls.mjs';

test('the allow-list is empty: every same-origin 4xx/5xx fails', () => {
  assert.deepEqual(ALLOW, []);
  assert.equal(badResponse({ method: 'GET', path: '/w/eden/v1/world/seq', status: 404 }), true);
  assert.equal(badResponse({ method: 'GET', path: '/w/eden/', status: 200 }), false);
  assert.equal(badResponse({ method: 'GET', path: '/x', status: 404 }, [{ method: 'GET', path: /^\/x$/, status: 404, why: 'test' }]), false);
  assert.equal(badResponse({ method: 'GET', path: '/x', status: 500 }, [{ method: 'GET', path: /^\/x$/, status: 404, why: 'test' }]), true);
});

test('site probes: view-token 401, both asset manifests 200 with a body check, each world /v1/me 401', () => {
  const p = siteProbes(['eden', 'rna-studio']);
  assert.deepEqual(p.map((x) => `${x.method} ${x.path} ${x.want}`), ['POST /v1/account/view-token 401', 'GET /mars-assets/static-manifest.json 200', 'GET /mars-assets/campus-manifest.json 200', 'GET /w/eden/v1/me 401', 'GET /w/rna-studio/v1/me 401']);
  assert.deepEqual(p.filter((x) => x.body).map((x) => x.path), ['/mars-assets/static-manifest.json', '/mars-assets/campus-manifest.json']);
});

test('#6555: a served manifest fails on a sourcePath or localPath key or a string that starts with / or ~', () => {
  const committed = (n) => JSON.parse(readFileSync(new URL(`../../assets/mars-web/${n}`, import.meta.url), 'utf8'));
  assert.deepEqual(manifestPathFindings(committed('static-manifest.json')), []);
  assert.deepEqual(manifestPathFindings(committed('campus-manifest.json')), []);
  assert.deepEqual(manifestPathFindings({ sha256: 'ab', sourcePath: 'x' }), ['key sourcePath']);
  assert.deepEqual(manifestPathFindings({ files: [{ name: 'a', localPath: 'a' }] }), ['key localPath']);
  assert.deepEqual(manifestPathFindings({ files: [{ name: 'a', from: '/srv/a' }] }), ['a string value that is a folder path']);
  assert.deepEqual(manifestPathFindings({ note: '~/example' }), ['a string value that is a folder path']);
  assert.deepEqual(manifestPathFindings({ source: 'existing published campus derivative', renderAt: [40, 0.16, -30] }), []);
});

test('a world fails on any failed step and names it', () => {
  const v = verdict('eden', [{ name: 'Live', ok: true, errors: [] }, { name: 'Back 1 min', ok: false, detail: 'never landed', errors: ['404 GET /s/x'] }]);
  assert.equal(v.ok, false);
  assert.deepEqual(v.failures, ['Back 1 min: never landed | 404 GET /s/x']);
  assert.equal(verdict('eden', [{ name: 'Live', ok: true, errors: [] }]).ok, true);
});

test('steps skipped after a failed load fail the world, named in one line after the load failure', () => {
  const skip = (name) => ({ name, ok: false, skipped: SKIPPED_AFTER_LOAD, detail: SKIPPED_AFTER_LOAD, errors: [] });
  const v = verdict('eden', [{ name: 'load', ok: false, detail: 'no moment drawn in 60 s', errors: [] }, skip('Live'), skip('Pause')]);
  assert.equal(v.ok, false);
  assert.deepEqual(v.failures, ['load: no moment drawn in 60 s', '2 step(s) skipped-after-load-failure: Live, Pause']);
  // a skipped step is never a pass, even alone
  assert.equal(verdict('eden', [{ name: 'load', ok: true, errors: [] }, { ...skip('Live'), ok: true }]).ok, false);
});

test('a lost WebGL context fails the world with one line naming the runner fault and the world, not the timeouts', () => {
  const skip = (name) => ({ name, ok: false, skipped: SKIPPED_AFTER_GL_LOST, detail: SKIPPED_AFTER_GL_LOST, errors: [] });
  const steps = [{ name: 'load', ok: true, errors: [] }, { name: 'Search (Explore)', ok: false, detail: 'locator.waitFor: Timeout 5000ms exceeded', errors: [] }, skip('Follow a Soul')];
  const v = verdict('little-martians-arium', steps, { glLost: 'Search (Explore)' });
  assert.equal(v.ok, false);
  assert.deepEqual(v.failures, [`${GL_LOST} (little-martians-arium, during "Search (Explore)")`]);
  assert.equal(GL_LOST, 'the GPU runner lost the WebGL context');
  // no loss: the steps decide, as before
  assert.deepEqual(verdict('eden', steps.slice(0, 2)).failures, ['Search (Explore): locator.waitFor: Timeout 5000ms exceeded']);
});

test('#7106: a context the page releases itself is no GPU loss; one it did not ask for still is', () => {
  // a stand-in page: two GL context kinds whose getExtension hands out one WEBGL_lose_context per context
  const listeners = {}, lost = [];
  const g = { addEventListener: (t, f) => { (listeners[t] ??= []).push(f); }, __controlsGlLost: () => lost.push(1) };
  const fire = (t, target) => listeners[t].forEach((f) => f({ target }));
  for (const k of ['WebGLRenderingContext', 'WebGL2RenderingContext']) {
    g[k] = class { constructor(canvas) { this.canvas = canvas; this.ext = { loseContext: () => fire('webglcontextlost', canvas) }; } getExtension(n) { return n === 'WEBGL_lose_context' ? this.ext : null; } };
  }
  glLossWatch(g);
  const light = { isConnected: true }, world = { isConnected: true }, gone = { isConnected: false };
  // the arrival light's end: loseContext on a canvas still in the page (fetched twice: wrapped once)
  const gl = new g.WebGL2RenderingContext(light);
  gl.getExtension('WEBGL_lose_context'); gl.getExtension('WEBGL_lose_context').loseContext();
  assert.equal(lost.length, 0);
  // three's forceContextLoss on a WebGL1 context: also the page's own
  new g.WebGLRenderingContext(world).getExtension('WEBGL_lose_context').loseContext();
  assert.equal(lost.length, 0);
  // restored, then lost without the page asking: a GPU loss
  fire('webglcontextrestored', light); fire('webglcontextlost', light);
  assert.equal(lost.length, 1);
  // a GPU loss on a canvas the page never released, and none on a canvas no longer in the page
  fire('webglcontextlost', { isConnected: true }); fire('webglcontextlost', gone);
  assert.equal(lost.length, 2);
  assert.equal(gl.getExtension('OES_texture_float'), null);
});

test('release.yml: the controls job runs on the GPU runner with a hardware SHIP_GPU', () => {
  const y = readFileSync(new URL('../../../.github/workflows/release.yml', import.meta.url), 'utf8');
  const job = y.slice(y.indexOf('\n  controls:\n'), y.indexOf('\n  # feed_only:'));
  assert.match(job, /runs-on: \[self-hosted, souls-timed\]/);
  assert.match(job, /pickHardwareGl/);
  assert.match(job, /SHIP_GPU=/);
});

test('printed errors collapse numbered paths and drop the console copy of a listed response', () => {
  assert.deepEqual(brief(['404 GET /s/w/dev/history/bundles/00020780/index', 'console: Failed to load resource: 404 ()', '404 GET /s/w/dev/history/bundles/00020779/index', '404 GET /w/eden/v1/world/seq']),
    ['404 GET /s/w/dev/history/bundles/N/index (x2)', '404 GET /w/eden/v1/world/seq']);
});

// A page as followSoul reads it: Explore open or not, the Soul rows it lists, the camera a click leaves.
// `ys`: where the first row is at each read (Explore's dialog grows when its location search comes in).
function fakePage({ open = true, souls = [], follows = true, ys = [], searching = 0 } = {}) {
  const st = { open, camera: 'free', pressed: [], y: 0, clickedAt: null };
  const loc = (sel) => ({
    sel,
    first: () => loc(sel),
    locator: () => ({ first: () => ({ textContent: async () => souls[0] }) }),
    isVisible: async () => (sel === 'input.explore-search' ? st.open : false),
    count: async () => (sel === '.explore-soul' && st.open ? souls.length : 0),
    waitFor: async () => { if (!(sel === '.explore-soul' && st.open && souls.length)) throw Error('locator.waitFor: Timeout 10000ms exceeded.'); },
    boundingBox: async () => { if (ys.length) st.y = ys.shift(); return { x: 10, y: st.y }; },
    textContent: async () => (searching-- > 0 ? 'Searching locations…' : '100 of 340 locations'),
  });
  const press = async (l) => {
    st.pressed.push(l.sel);
    if (l.sel === '.explore-open') st.open = true;
    if (l.sel === '.explore-soul') { st.clickedAt = st.y; if (follows) st.camera = 'follow'; }
  };
  const until = async (fn, ms) => { for (let i = 0; i < 50; i++) { const v = await fn(); if (v) return v; } return null; };
  return { st, page: { locator: loc }, helpers: { press, until, camera: async () => st.camera } };
}

test('Follow a Soul: a listed Soul is followed by its name; none listed passes and says so; a dead row fails', async () => {
  let f = fakePage({ open: false, souls: ['Fern'] });
  assert.equal(await followSoul(f.page, f.helpers), 'following Fern');
  assert.deepEqual(f.st.pressed, ['.explore-open', '.explore-soul']);
  // release run of 26 Nov: six worlds whose Explore lists no Soul failed on a 10 s wait for a row
  f = fakePage({ open: false, souls: [] });
  assert.equal(await followSoul(f.page, f.helpers), NO_SOUL_TO_FOLLOW);
  assert.deepEqual(f.st.pressed, ['.explore-open']);
  // Explore never opened: still the timeout, not a pass
  f = fakePage({ open: false, souls: [] });
  await assert.rejects(followSoul(f.page, { ...f.helpers, press: async () => {} }), /Timeout 10000ms/);
  f = fakePage({ souls: ['Fern'], follows: false });
  await assert.rejects(followSoul(f.page, f.helpers), /clicking Fern did not follow \(camera free\)/);
});

test('Follow a Soul clicks the row once Explore has its locations and the row holds still (release 0.138 on Eden)', async () => {
  // the dialog grows as the locations come and the row moves up: the click waits for it to stop
  const f = fakePage({ souls: ['Fern'], searching: 2, ys: [410, 300, 300] });
  assert.equal(await followSoul(f.page, f.helpers), 'following Fern');
  assert.equal(f.st.clickedAt, 300);
});

test('release.yml: publish needs the controls job, which runs after the engine move', () => {
  const y = readFileSync(new URL('../../../.github/workflows/release.yml', import.meta.url), 'utf8');
  assert.match(y, /needs: \[preflight, ship, v2-move, eden-check, controls, look\]/);
  assert.match(y, /needs\.controls\.result == 'success'/);
  assert.match(y, /controls:\n    needs: \[preflight, ship, v2-move\]/);
  assert.match(y, /node tools\/test-harness\/e2e-controls\/controls\.mjs/);
});

// #5144's walk-back: a world still for days has no index for them, and the page's walk asks each on its way back.
const BASE = '/s/w/x/history/';
const ix = (day) => `${BASE}bundles/${String(day).padStart(8, '0')}/index`;
const held = (...days) => days.map((d) => ({ path: ix(d), line: `404 GET ${ix(d)}` }));
const reads = (o) => new Map([[BASE, new Map(Object.entries(o).map(([d, s]) => [Number(d), s]))]]);
const noEvents = async () => false;

test('a world still for several days: the walk-back misses before the first found day pass', async () => {
  // Back 1 min on day 20790: 20790, 20789 and 20788 have no index (still), 20787 has one (its last bundle)
  const r = reads({ 20790: 404, 20789: 404, 20788: 404, 20787: 200 });
  assert.deepEqual(await settleMisses(held(20790, 20789, 20788), r, { nowDay: 20790, eventful: noEvents }), []);
  // a later step reads only today's again (the worker keeps the days before): still a miss over the same still days
  assert.deepEqual(await settleMisses(held(20790), r, { nowDay: 20790, eventful: noEvents }), []);
  // a created world, in its own day 3 after two still days (world time from its start, v2/docs/time.md rule 1)
  assert.deepEqual(await settleMisses(held(3, 2), reads({ 3: 404, 2: 404, 1: 200 }), { nowDay: 3, eventful: noEvents }), []);
  assert.equal(walkBackMiss(20789, reads({ 20790: 404, 20789: 404, 20788: 404, 20787: 200 }).get(BASE)), true);
});

test('a real day\'s index missing still fails', async () => {
  const r = reads({ 20790: 404, 20789: 404, 20788: 404, 20787: 200 });
  // 20789 had public events: it wrote bundles, so its index is real and missing
  const busy = async (base, day) => base === BASE && day === 20789;
  assert.deepEqual(await settleMisses(held(20790, 20789, 20788), r, { nowDay: 20790, eventful: busy }),
    [`404 GET ${ix(20789)} (a day with public events: its index is missing)`]);
  assert.equal(walkBackMiss(20789, r.get(BASE), { eventful: true }), false);
  // the walk found no index at all: it ran past the world's first day
  assert.deepEqual(await settleMisses(held(2, 1, 0), reads({ 2: 404, 1: 404, 0: 404 }), { eventful: noEvents }), held(2, 1, 0).map((h) => h.line));
  // a day after the world's own today (#5140: a created world in day 0 asked for day 1)
  assert.deepEqual(await settleMisses(held(1), reads({ 0: 200, 1: 404 }), { nowDay: 0, eventful: noEvents }), [`404 GET ${ix(1)}`]);
  // a day between the found day and the miss never read: not the walk
  assert.deepEqual(await settleMisses(held(5), reads({ 5: 404, 3: 200 }), { nowDay: 5, eventful: noEvents }), [`404 GET ${ix(5)}`]);
});

test('a tick is 50 ms of world time', () => {
  assert.equal(dayOfTick(0), 0);
  assert.equal(dayOfTick(86_400 * 20 - 1), 0);
  assert.equal(dayOfTick(86_400 * 20), 1);
});

test('#6353: the feed check names each release item whose changelog link has no entry, following `next`', async () => {
  const rel = (id, v) => ({ id, kind: 'release', title: `Soul ${v}`, url: `https://soul.test/changelog#v${v}` });
  const html = '<h2 id="v0.157">0.157</h2><h3 id="v0.157-h">x</h3><h2 id="v0.156">0.156</h2>';
  const pages = { '': { items: [rel('f1', '0.131'), { id: 'f2', kind: 'service', title: 'Hello', url: 'https://soul.test/changelog#v0.1' }], next: 'f2' },
    f2: { items: [rel('f3', '0.156'), rel('f4', '0.157')], next: 'f4' }, f4: { items: [], next: 'f4' } };
  const get = async (url) => {
    const u = new URL(url);
    if (u.pathname === '/changelog') return { ok: true, text: async () => html };
    return { ok: true, json: async () => pages[u.searchParams.get('after') ?? ''] };
  };
  const gaps = await readFeedGaps('https://soul.test', get);
  assert.deepEqual(gaps, { releases: 3, missing: ['f1 Soul 0.131'] });
  assert.equal(feedLine(gaps), 'feed: 3 release items, 1 without a changelog entry: f1 Soul 0.131');
  assert.equal(feedLine(feedGaps([rel('f4', '0.157')], html)), 'feed: 1 release items, 0 without a changelog entry');
});

test('#8042: the load waits for Live within the arrival bound and records the last tick and its lag', async () => {
  const { ARRIVAL_CATCH_MS } = await import('../../../apps/web/src/arrival-catching.ts');
  assert.ok(LIVE_WAIT_MS >= ARRIVAL_CATCH_MS && LIVE_WAIT_MS <= ARRIVAL_CATCH_MS + 10000);
  const now = 1_800_000_000_000, tick = (now - 2500) / 50;
  assert.equal(lagS(tick, now), 2.5);
  assert.equal(arrivalLine({ pill: 'Live', tick }, 12_300, now), `Live 12.3 s after the first moment (last drawn tick ${tick}, 2.5 s behind)`);
  const behind = (now - 95_000) / 50;
  assert.equal(arrivalLine({ pill: 'Catching up', tick: behind }, 65_000, now), `not Live 65.0 s after the first moment: the pill reads "Catching up" (last drawn tick ${behind}, 95.0 s behind)`);
  assert.equal(arrivalLine({ pill: null, tick: null }, 65_000, now), 'not Live 65.0 s after the first moment: the pill reads "" (no tick drawn)');
});
