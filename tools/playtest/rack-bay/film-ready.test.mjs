import assert from 'node:assert/strict';
import test from 'node:test';
import {filmArtReady, waitForFilmArt} from './film-ready.mjs';
function pageState(extra = []) {
  const selectors = new Set(['[data-initial-revealed="true"]', '[data-viewer-live="true"]', ...extra]);
  return {doc: {querySelector: selector => selectors.has(selector) ? {} : null}, host: {__soulsEntity: {camera: {}}}};
}
test('camera readiness does not admit a filmed walk while art or arrival is pending', () => {
  for (const blocker of ['.asset-download-note[role="status"]', '.viewer-arrival']) {
    const {doc, host} = pageState([blocker]);
    assert.equal(filmArtReady(doc, host), false);
  }
  const {doc, host} = pageState();
  assert.equal(filmArtReady(doc, host), true);
  assert.equal(filmArtReady({querySelector: () => null}, host), false);
});
test('failed initial art is refused and the adapter waits for the real page predicate', async () => {
  const {doc, host} = pageState(['[data-initial-stage="failed"]']);
  assert.throws(() => filmArtReady(doc, host), /art failed/);
  let waited = false;
  await waitForFilmArt({waitForFunction: async (predicate, _, options) => {
    assert.equal(predicate, filmArtReady); assert.equal(options.timeout, 60_000); waited = true;
  }});
  assert.equal(waited, true);
});
