// The CDN walk's verdict on one page (cdn-walk-page.mjs): a world's own uploads are not site models, and a site model
// that bypasses the CDN still fails. No browser or network.
import test from 'node:test';
import assert from 'node:assert/strict';
import { judgePage, uploadOf, v2UploadOf } from './cdn-walk-page.mjs';

const cdnHost = 'cdn.soul.game', siteHost = 'soul.game', W = '/w/mars-college-2027';
const sha = (n) => n.toString(16).padStart(64, '0');
const row = (host, pathname, { listed = host === cdnHost, status = 200, ...more } = {}) => {
  const upload = uploadOf({ host, pathname, cdnHost, siteHost, listed });
  return { host, path: pathname, status, encoding: null, listed, ...(upload ? { upload } : {}), ...(v2UploadOf({ host, pathname, siteHost }) ? { v2: true } : {}), ...more };
};
const times = (n, f) => Array.from({ length: n }, (_, i) => f(i));
const site = times(38, (i) => row(cdnHost, `/assets/${sha(i)}.glb`));
const uploads = times(38, (i) => row(siteHost, `${W}/v2/uploads/1220${sha(1000 + i)}`));
const judge = (reqs, worker) => judgePage({ reqs, worker, cdnHost });

test('38 site models from the CDN and 38 worker deliveries of the world\'s own uploads pass, with the uploads counted', () => {
  const j = judge([...site, ...uploads], { delivered: 38, cdn: 0 });
  assert.deepEqual(j.problems, []);
  assert.equal(j.v2Uploads.length, 38);
});

test('the same page with one site model from the origin fails, listed in the manifest or not', () => {
  const listed = judge([...site.slice(1), row(siteHost, '/mars-assets/rover.glb', { listed: true }), ...uploads], { delivered: 39, cdn: 0 });
  assert.deepEqual(listed.problems, ['origin served a CDN-listed asset: /mars-assets/rover.glb', 'asset worker delivered 1 site models, 0 from the CDN']);
  const unlisted = judge([...site.slice(1), row(siteHost, `/assets/${sha(0)}.glb`), ...uploads], { delivered: 39, cdn: 0 });
  assert.deepEqual(unlisted.problems, ['asset worker delivered 1 site models, 0 from the CDN']);
});

test('a worker that bypasses the CDN fails with no upload on the page, and one that uses it passes', () => {
  assert.deepEqual(judge(site, { delivered: 38, cdn: 0 }).problems, ['asset worker delivered 38 site models, 0 from the CDN']);
  assert.deepEqual(judge(site, { delivered: 38, cdn: 38 }).problems, []);
});

test('uploads at the old path are the world\'s own too: from the CDN they do not stand in for site models', () => {
  const old = times(5, (i) => row(cdnHost, `${W}/assets/${sha(2000 + i)}.glb`));
  assert.deepEqual(judge([...site, ...old], { delivered: 5, cdn: 5 }).problems, []);
  assert.deepEqual(judge([...site, ...old], { delivered: 8, cdn: 5 }).problems, ['asset worker delivered 3 site models, 0 from the CDN']);
  // one upload the CDN missed and the origin then served is one delivery
  const missed = [row(cdnHost, `${W}/assets/${sha(3000)}.glb`, { status: 404 }), row(siteHost, `${W}/assets/${sha(3000)}.glb`)];
  assert.deepEqual(judge([...site, ...missed], { delivered: 1, cdn: 0 }).problems, [`CDN 404: ${W}/assets/${sha(3000)}.glb`]);
});

test('one upload asked for twice is one delivery, so it never hides a site model', () => {
  assert.deepEqual(judge([...site, uploads[0], uploads[0]], { delivered: 2, cdn: 0 }).problems, ['asset worker delivered 1 site models, 0 from the CDN']);
});

test('only this world\'s origin serves its uploads', () => {
  const pathname = `${W}/v2/uploads/1220${sha(1)}`;
  assert.equal(uploadOf({ host: siteHost, pathname, cdnHost, siteHost, listed: false }), sha(1));
  for (const o of [{ host: 'elsewhere.test', pathname }, { host: cdnHost, pathname }, { host: siteHost, pathname: `${W}/v2/uploads` }, { host: siteHost, pathname: '/assets/a.glb' }])
    assert.equal(uploadOf({ cdnHost, siteHost, listed: false, ...o }), undefined, JSON.stringify(o));
});
