// node --test tools/world-launcher/world-covers.test.mjs — the launcher's own pictures of worlds for the home page (27 Nov).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, mkdirSync, mkdtempSync, readdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { EMPTY_DETAIL, coverFraming, coverKeeper, coverRetakes, detailOf, makeCover, pastTemplate, worldCovers } from './world-covers.mjs';

const scratch = new URL('../../.local/', import.meta.url);
mkdirSync(scratch, { recursive: true });
const browser = (bytes) => ({ launch: async () => ({ close: async () => {}, newPage: async () => ({ goto: async () => {}, waitForFunction: async () => {}, waitForTimeout: async () => {}, screenshot: async () => bytes }) }) });

test('framing: above and south-west of the places, far enough back to hold them; the origin when none is known', () => {
  assert.deepEqual(coverFraming([]), { eye: [-60.5, 41.3, 60.5], at: [0, 0, 0] });
  // Verdelis Eden's two places (soul.game, 27 Nov): the dome (radius 129 m) and the tree inside it
  const f = coverFraming([{ point: [0, 26.9, 0], radius: 128.8 }, { point: [30, 16.4, -3], radius: 24 }]);
  assert.deepEqual(f.at, [0, 0, 0]); assert.deepEqual(f.eye, [-141.7, 96.6, 141.7]);
  assert.deepEqual(coverFraming([{ point: [100, 0, 50], radius: 5 }]), { eye: [56, 30, 94], at: [100, 0, 50] }, 'never closer than 40 m');
});

test('kept: one picture per world, the older removed; only the kept one is served; due when missing, old or reframed', async () => {
  const dir = mkdtempSync(new URL('covers-', scratch).pathname), covers = worldCovers({ dir });
  assert.equal(covers.current('mars-lab'), null);
  assert.equal(covers.due('mars-lab', { maxAgeMs: 1000, eye: [1, 2, 3], look: [0, 0, 0] }), true);
  const a = await makeCover({ page: 'http://x/w/mars-lab/', out: join(dir, 'mars-lab'), eye: [1, 2, 3], at: [0, 0, 0], chromium: browser(Buffer.from('first')) });
  const b = await makeCover({ page: 'http://x/w/mars-lab/', out: join(dir, 'mars-lab'), eye: [1, 2, 3], at: [0, 0, 0], chromium: browser(Buffer.from('second')) });
  assert.deepEqual(readdirSync(join(dir, 'mars-lab')).filter((f) => f.endsWith('.jpg')), [`${b.sha}.jpg`]);
  await new Promise((r) => setTimeout(r, 1100));
  assert.equal(covers.current('mars-lab').sha, b.sha);
  assert.equal(covers.file('mars-lab', a.sha), null); assert.ok(existsSync(covers.file('mars-lab', b.sha)));
  assert.equal(covers.due('mars-lab', { maxAgeMs: 60_000, eye: [1, 2, 3], look: [0, 0, 0] }), false);
  assert.equal(covers.due('mars-lab', { maxAgeMs: 60_000, eye: [9, 2, 3], look: [0, 0, 0] }), true, 'the places moved: drawn again');
  assert.equal(covers.due('mars-lab', { maxAgeMs: 60_000, eye: [1, 2, 3], look: [0, 0, 0], now: Date.now() + 61_000 }), true, 'a day old: drawn again');
  assert.equal(covers.current('../etc'), null);
});

test('the keeper: one world at a time, none while busy or short of memory, a failed world not retried at once', async () => {
  const dir = mkdtempSync(new URL('covers-keep-', scratch).pathname), covers = worldCovers({ dir });
  let busy = false, mem = true; const runs = [];
  const run = async ({ slug, out, eye, at, page }) => { runs.push([slug, page]); if (slug === 'broken') return { code: 1 }; await makeCover({ page, out, eye, at, chromium: browser(Buffer.from(slug)) }); return { code: 0 }; };
  const k = coverKeeper({ covers, dir, run, worlds: () => [{ slug: 'broken', targets: [] }, { slug: 'mars-lab', targets: [] }], page: (s) => `http://x/w/${s}/`, busy: () => busy, canStart: () => mem, firstMs: 1e9, everyMs: 1e9 });
  try {
    busy = true; assert.equal(k.check(), null); assert.equal(runs.length, 0, 'another drawing on the host: wait');
    busy = false; mem = false; assert.equal(k.check(), null); assert.equal(runs.length, 0, 'short of memory: wait');
    mem = true; await k.check();
    assert.deepEqual(runs[0], ['broken', 'http://x/w/broken/']); assert.equal(k.status().last.kept, false);
    await new Promise((r) => setTimeout(r, 50));   // the next world follows at once
    assert.deepEqual(runs.map((r) => r[0]), ['broken', 'mars-lab']); assert.equal(k.status().last.kept, true);
    await new Promise((r) => setTimeout(r, 1100));
    runs.length = 0; assert.equal(k.check(), null); assert.equal(runs.length, 0, 'drawn, and the failed one waits for its retry');
  } finally { k.close(); }
});

// #7931: Verdelis Eden's card showed the empty plain's bare grass. A picture that is mostly sky or empty ground is taken
// again from a named place, or not kept.
const flat = (w, h, rgb) => Array.from({ length: w * h }, () => [...rgb, 255]).flat();
const checks = (w, h) => Array.from({ length: w * h }, (_, i) => ((i % w) + Math.floor(i / w)) % 2 ? [200, 180, 150, 255] : [40, 60, 50, 255]).flat();

test('#7931 detail: an even field has none, a busy picture much; the line between is EMPTY_DETAIL', () => {
  assert.equal(detailOf(flat(160, 90, [90, 160, 70]), 160, 90), 0);
  assert.ok(detailOf(checks(160, 90), 160, 90) > 0.9);
  assert.ok(EMPTY_DETAIL > 0 && EMPTY_DETAIL < 0.17, 'under every real cover measured on soul.game (0.17 to 0.38)');
});

test('#7931 retakes: each named place framed alone, the smallest first, at most three', () => {
  const places = [{ point: [0, 26.9, 0], radius: 128.8 }, { point: [30, 16.4, -3], radius: 24 }, { point: [5, 0, 5], radius: 2 }, { point: [9, 0, 9], radius: 1 }, { point: 'x' }];
  const r = coverRetakes(places);
  assert.equal(r.length, 3);
  assert.deepEqual(r[0], coverFraming([places[3]])); assert.deepEqual(r[2], coverFraming([places[1]]));
  assert.deepEqual(coverRetakes([]), []);
});

test('#7931 an empty view is taken again from the next view; all empty, nothing is kept', async () => {
  const dir = mkdtempSync(new URL('covers-empty-', scratch).pathname);
  // the tab's measure is the test's: the first view's picture is a flat field, the second's a busy one
  const tabFor = (pictures) => { let n = 0; const gone = []; return { gone, chromium: { launch: async () => ({ close: async () => {}, newPage: async () => ({
    goto: async (u) => { gone.push(new URL(u).searchParams.get('eye')); }, waitForFunction: async () => {}, waitForTimeout: async () => {},
    screenshot: async () => Buffer.from(`view ${n}`), evaluate: async () => pictures[n++] }) }) } }; };
  const views = { eye: [1, 2, 3], at: [0, 0, 0], retakes: [{ eye: [4, 5, 6], at: [1, 0, 1] }, { eye: [7, 8, 9], at: [2, 0, 2] }] };
  const one = tabFor([flat(160, 90, [90, 160, 70]), checks(160, 90)]);
  const r = await makeCover({ page: 'http://x/w/plain/', out: join(dir, 'plain'), ...views, chromium: one.chromium });
  assert.deepEqual(one.gone, ['1,2,3', '4,5,6'], 'the second view was taken, the third never');
  assert.deepEqual(r.took, views.retakes[0]);
  const kept = worldCovers({ dir }).current('plain');
  assert.deepEqual([kept.eye, kept.look, kept.took.eye], [[1, 2, 3], [0, 0, 0], [4, 5, 6]], 'due compares the view asked for, not the one taken');
  const none = tabFor([flat(160, 90, [90, 160, 70]), flat(160, 90, [150, 190, 230]), flat(160, 90, [90, 160, 70])]);
  await assert.rejects(makeCover({ page: 'http://x/w/void/', out: join(dir, 'void'), ...views, chromium: none.chromium }), /mostly sky or empty ground/);
  assert.equal(existsSync(join(dir, 'void', 'cover.json')), false, 'nothing kept');
});

test('#7931 a world with places of its own never shows its template\'s default picture', () => {
  const template = { thumbnail: '/__sim/thumbs/_template/x.jpg', thumbnailSource: 'template' };
  assert.deepEqual(pastTemplate(template, 2), { thumbnail: null, thumbnailSource: null });
  assert.equal(pastTemplate(template, 0), template, 'a world still as its template made it');
  const owner = { thumbnail: '/__sim/thumbs/w/y.jpg', thumbnailSource: 'owner' };
  assert.equal(pastTemplate(owner, 5), owner);
});
