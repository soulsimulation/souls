// The client release the worlds serve (v2/client/release.json), fetched by its hash and unpacked once (#7363), through
// v2's own helper loaded by path, as old-page.mjs loads pin.mjs (K14: nothing outside v2/ imports from it).
// → {version, root, src, cli, daemon}; `opts` are v2/client/test/compat/pinned/source.mjs pinnedClient's.
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { REPO_ROOT } from './paths.mjs';

export async function pinnedClient(opts) {
  const { pinnedClient: fetchPinned } = await import(pathToFileURL(join(REPO_ROOT, 'v2/client/test/compat/pinned/source.mjs')).href);
  return fetchPinned(opts);
}
