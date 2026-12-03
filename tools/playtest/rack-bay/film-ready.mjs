// Observe the page's existing readiness/status contract before any filmed move.
// No fixed sleep stands in for loaded art, and a failed load stays a failure.
export function filmArtReady(doc = globalThis.document, host = globalThis.window) {
  if (doc.querySelector('[data-initial-stage="failed"]')) throw Error('film art failed to load');
  return !!host?.__soulsEntity?.camera
    && !!doc.querySelector('[data-initial-revealed="true"]')
    && !!doc.querySelector('[data-viewer-live="true"]')
    && !doc.querySelector('.viewer-arrival')
    && !doc.querySelector('.asset-download-note[role="status"]');
}
export async function waitForFilmArt(page) {
  await page.waitForFunction(filmArtReady, undefined, {timeout: 60_000});
}
