// The reel runner's own parts, without a world: variants, a scene's words, and tick alignment.
//   node --test tools/camera-reel/reel.test.mjs
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { alignFrames, alignTakes, drawnFps, findKey, pickList, loadCatalogue, matchThing, parseVariants, selectScenes, substitute, takeoffIn, backIn, variantUrl, parseHand } from './reel.mjs';
import { parseRange } from './sheet.mjs';
import { faultsOf, watchFaults } from './take.mjs';
import { REPO_ROOT } from '../lib/paths.mjs';
import { resolvePlaywright } from '../playtest/lib/platform.mjs';

test('a take keeps the page\'s errors and its lost and restored graphics contexts (#5836)', async () => {
  const pw = resolvePlaywright({ serverRoot: REPO_ROOT });
  assert.ok(pw, 'Playwright not found: run `pnpm install --frozen-lockfile`');
  const browser = await pw.chromium.launch({ headless: true, args: ['--no-sandbox', '--enable-unsafe-swiftshader'] });
  try {
    const page = await browser.newPage(), seen = { errors: [], contexts: [] }, start = Date.now();
    await watchFaults(page, seen);
    // a page that draws with WebGL, throws once, and restores its context when it is lost (as the page does)
    await page.goto(`data:text/html,${encodeURIComponent(`<canvas id=c></canvas><script>
      const c = document.getElementById('c'), gl = c.getContext('webgl');
      c.addEventListener('webglcontextlost', (e) => e.preventDefault());
      window.lose = gl.getExtension('WEBGL_lose_context');
      setTimeout(() => { throw new Error('reel test: thrown'); });
    </script>`)}`);
    const until = async (ok) => { for (let i = 0; i < 100 && !ok(); i++) await new Promise((r) => setTimeout(r, 50)); };
    await until(() => seen.errors.length > 0);
    await page.evaluate(() => window.lose.loseContext());
    await until(() => seen.contexts.length > 0);
    await page.evaluate(() => window.lose.restoreContext());
    await until(() => seen.contexts.length > 1);
    const f = faultsOf({ ...seen, frames: [] }, start);
    assert.deepEqual(f.errors.map((e) => e.message), ['reel test: thrown']);
    assert.deepEqual(f.contexts.map((c) => [c.event, c.canvas, c.connected]), [['lost', 0, true], ['restored', 0, true]]);
    assert.ok(f.errors[0].t >= 0 && f.contexts[0].t >= f.errors[0].t && f.contexts[1].t >= f.contexts[0].t, JSON.stringify(f));
  } finally { await browser.close(); }
});

test('variants are named query strings; new ones need no code', () => {
  assert.deepEqual(parseVariants('old,new'), [{ name: 'old', query: 'camera=old' }, { name: 'new', query: '' }]);
  assert.deepEqual(parseVariants('old,old-b=camera=old'), [{ name: 'old', query: 'camera=old' }, { name: 'old-b', query: 'camera=old' }]);
  assert.deepEqual(parseVariants('new,new-b='), [{ name: 'new', query: '' }, { name: 'new-b', query: '' }]);
  assert.deepEqual(parseVariants('wide=camera=new&shot=wide'), [{ name: 'wide', query: 'camera=new&shot=wide' }]);
  assert.throws(() => parseVariants('old,old'), /each name once/);
  assert.throws(() => parseVariants('mystery'), /no variant mystery/);
  const url = variantUrl('http://127.0.0.1:7440/w/hello/', { query: 'camera=new' }, 's_ab12-3');
  assert.equal(url, 'http://127.0.0.1:7440/w/hello/?camera=new&follow=1#soul/s_ab12-3');
});

test('a scene\'s words: things, bodies and captured values', () => {
  const ctx = { things: { bench: 'T1', 'seat-b': 'T2' }, bodies: { b: 'B2' }, vars: { crew: 'C9' } };
  assert.deepEqual(substitute(['act', 'sit:@seat-b', '--wait'], ctx), ['act', 'sit:T2', '--wait']);
  assert.deepEqual(substitute(['carry', 'offer', '$b'], ctx), ['carry', 'offer', 'B2']);
  assert.deepEqual(substitute(['carry', 'lift', '{crew}', '@bench'], ctx), ['carry', 'lift', 'C9', 'T1']);
  assert.throws(() => substitute(['act', 'sit:@nope'], ctx), /unknown thing/);
  assert.equal(findKey({ ok: true, events: [{ invite: { conversation: 'cv-1' } }] }, 'conversation'), 'cv-1');
  assert.equal(takeoffIn({ aboard: 'you are aboard; it takes off in 42 s' }), 42);
  assert.equal(takeoffIn({ ok: true }), null);
  // (#7704: a ride away from its stop names when it is back, and boarding waits that long)
  assert.equal(backIn({ reason: 'boarding-frame-away', detail: 'eden-balloon (x-5740) is not at its stop; back at its stop at 1796904844067707 us, in 172 s' }), 172);
  assert.equal(backIn({ reason: 'boarding-frame-away', detail: 'not at its station' }), null);
  assert.deepEqual(matchThing([{ id: 1, name: 'bench', in: 'garden' }, { id: 2, name: 'bench', in: 'cottage, hamlet' }, { id: 3, name: 'bench', kind: 'souls:body' }], { name: 'bench', in: 'cottage' }).map((r) => r.id), [2]);
});

test('every catalogue scene can be selected; the sets split it', () => {
  const cat = loadCatalogue();
  assert.equal(selectScenes(cat, { set: 'tuning' }).length + selectScenes(cat, { set: 'held-out' }).length, cat.scenes.length);
  assert.deepEqual(selectScenes(cat, { scene: 'walk-jog-hamlet,walk-open-hamlet' }).map((s) => s.n), [10, 1]);
  assert.throws(() => selectScenes(cat, {}), /--scene/);
});

test('takes are cut to start on the same tick, and drift is what is left', () => {
  // two pages of one world: B began recording 1.7 s after A and shows each tick 0.3 s later (its own latency)
  const log = (lagMs) => Array.from({ length: 160 }, (_, i) => ({ at: lagMs + i * 250, tick: 1000 + i * 5 }));
  const a = { name: 'a', startedAtMs: 0, durationSec: 40, ticks: log(0) };
  const b = { name: 'b', startedAtMs: 1700, durationSec: 40, ticks: log(300) };
  const r = alignTakes([a, b], { startEpochMs: 5000, lengthS: 30 });
  assert.equal(r.startTick, 1100);
  assert.equal(r.trims[0].startSec, 5);
  assert.equal(r.trims[1].startSec, 3.6);
  assert.equal(r.lengthS, 30);
  assert.ok(r.drift.maxS < 0.001, JSON.stringify(r.drift));
  // the same B, but playing 1% slow: 0.3 s apart over 30 s, cut at the median offset, so ±0.15 s at the ends
  const slow = { ...b, ticks: b.ticks.map((x) => ({ ...x, at: x.at + (x.at - 5300) * 0.01 })) };
  assert.ok(Math.abs(alignTakes([a, slow], { startEpochMs: 5000, lengthS: 30 }).drift.maxS - 0.15) < 0.02);
  assert.deepEqual(parseRange('12-15'), { from: 12, to: 15 });
});

test('takes are picked frame by frame by the tick each frame showed; a stall is what is left', () => {
  // two pages of one world (epoch ms): A draws and is captured every 20 ms and shows the world as it is; B shows each
  // tick 300 ms late, is captured 7 ms after it draws, and draws nothing for 800 ms from 10 s; with `resumeLate` it
  // then plays on from where it stopped (800 ms later still), else it jumps back to 300 ms late
  const page = (late, stall = null, resumeLate = false) => {
    const rows = [], frames = [];
    for (let at = 0; at < 40_000; at += 20) {
      if (stall && at > stall[0] && at < stall[0] + stall[1]) continue;
      const lag = late + (resumeLate && stall && at >= stall[0] + stall[1] ? stall[1] : 0);
      rows.push([at, 1000 + (at - lag) / 50]);
      frames.push({ f: `${at}.jpg`, at: at + (late ? 7 : 0) });
    }
    return { rows, frames };
  };
  const a = { name: 'a', ...page(0) };
  const r = alignFrames([a, { name: 'b', ...page(300, [10_000, 800]) }], { startEpochMs: 5000, lengthS: 30 });
  assert.equal(r.startTick, 1100);
  assert.equal(r.lengthS, 30);
  assert.equal(r.takes[0].pick.length, 750);
  assert.equal(r.takes[0].pick[0], '5000.jpg');
  assert.equal(r.takes[1].pick[0], '5300.jpg');           // B shows tick 1100 300 ms later
  assert.ok(Math.abs(r.takes[1].stallS - 0.8) < 0.01, String(r.takes[1].stallS));
  // away from the stall both show the same world moment to within a capture; during it B holds its last frame
  assert.ok(r.residual.p95S <= 0.04, JSON.stringify(r.residual));
  assert.ok(r.residual.maxS > 0.7 && r.residual.maxS < 0.85, JSON.stringify(r.residual));
  // B resumes 800 ms later than before: frame by frame it still shows each moment; one offset per take is 0.8 s out
  // for the rest of the scene
  const late = alignFrames([a, { name: 'b', ...page(300, [10_000, 800], true) }], { startEpochMs: 5000, lengthS: 30 });
  assert.ok(late.residual.maxS <= 0.04, JSON.stringify(late.residual));
  assert.ok(late.residualOneOffset.maxS > 0.7, JSON.stringify(late.residualOneOffset));
  assert.equal(pickList(['a.jpg', 'b.jpg']), "ffconcat version 1.0\nfile 'a.jpg'\nduration 0.040000\nfile 'b.jpg'\nduration 0.040000\nfile 'b.jpg'\n");
});

test('a take\'s drawn frame rate: the median and the slowest twentieth, inside the scene only', () => {
  // 40 frames at 20 ms, then one 500 ms stall, then 2 more; frames before the scene are left out
  const rows = [[0, 1], [400, 1]];
  for (let i = 0; i <= 40; i++) rows.push([1000 + i * 20, 2]);
  rows.push([2300, 3], [2320, 3]);
  assert.deepEqual(drawnFps(rows, { fromMs: 1000, toMs: 3000 }), { frames: 43, medianFps: 50, p5Fps: 50 });
  const slow = Array.from({ length: 20 }, (_, i) => [i * 100, 1]);
  slow.push([1900 + 400, 1]);
  assert.deepEqual(drawnFps(slow), { frames: 21, medianFps: 10, p5Fps: 2.5 });
  assert.deepEqual(drawnFps([[5, 1]]), { frames: 1, medianFps: null, p5Fps: null });
});

test('#5389: --hand is the viewer’s drags and wheel turns at fixed times, in time order', () => {
  assert.deepEqual(parseHand('20:wheel:600; 8:drag:-160,0'), [{ at: 8, kind: 'drag', by: [-160, 0] }, { at: 20, kind: 'wheel', by: 600 }]);
  assert.deepEqual(parseHand(''), []);
  for (const bad of ['8:drag:10', '8:wheel:1,2', 'x:drag:1,1', '8:pinch:3']) assert.throws(() => parseHand(bad), /--hand/);
});
