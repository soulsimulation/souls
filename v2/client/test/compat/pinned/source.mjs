// The pinned client's own files (#6739): the world-side tests of the `v2-client` leg drive the client people are served,
// the `soul` release v2/client/release.json pins, never the copy of an older client left under v2/client/src. The
// release is fetched by its hash through pin.mjs's served set (pin.mjs `served`: checked file by file, its kit's protocol
// the world's), and its client is unpacked once, by that hash, the way it unpacks for a person: its own `soul.mjs`, run
// in an empty home, writes `bin/client/<version>-<digest>/` (the client's `src/` and its `node_modules/`). The set holds
// no replica library: a person's client fetches it from the world by build hash, so a test passes this checkout's
// (`target/wasm-load/pkg`, or SOULS_REPLICA_PKG) as `--pkg`.
//
//   const client = await pinnedClient();     // {version, root, src, cli, daemon, module}
//   const { request } = await client.module('daemon/client.mjs');
//
// Fetching needs gh's sign-in or GH_TOKEN (pin.mjs); SOUL_RELEASE_FROM names a local release file instead.

import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, readdirSync, renameSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { pathToFileURL } from 'node:url';
import { CACHE, readPin, served } from '../../../pin.mjs';

/** The pinned release (or `release`, one the pin lists), unpacked once into `cache/unpacked/<sha256>/`. */
export async function pinnedClient({ pin = readPin(), release = pin, cache = CACHE } = {}) {
  const at = join(cache, 'unpacked', release.sha256), home = join(at, 'home', '.souls');
  let root = clientRoot(home, release.version);
  if (!root) {
    const part = `${at}.${process.pid}.part`;
    rmSync(part, { recursive: true, force: true });
    const set = join(part, 'set'), partHome = join(part, 'home', '.souls');
    mkdirSync(partHome, { recursive: true });
    await served({ out: set, pin: { ...pin, ...release }, ...(release === pin && process.env.SOUL_RELEASE_FROM ? { from: process.env.SOUL_RELEASE_FROM } : {}) });
    const r = spawnSync(process.execPath, [join(set, 'soul.mjs'), 'version'], { encoding: 'utf8', env: { PATH: process.env.PATH, SOULS_HOME: partHome, HOME: join(part, 'home') } });
    if (r.status !== 0 || !clientRoot(partHome, release.version)) throw new Error(`the pinned client ${release.version} did not unpack: ${r.stderr}${r.stdout}`);
    // Test files run at once each unpack into their own part folder; the first to rename wins and the rest keep its
    // copy (a folder is only ever renamed in whole, so one that exists is complete).
    try { renameSync(part, at); } catch (e) { if (!clientRoot(home, release.version)) throw e; }
    rmSync(part, { recursive: true, force: true });
    root = clientRoot(home, release.version);
  }
  const src = join(root, 'src');
  return {
    version: release.version, root, src,
    cli: join(src, 'cli', 'souls.mjs'), daemon: join(src, 'daemon', 'daemon.mjs'),
    /** One of the client's modules, by its path under `src/`. */
    module: (path) => import(pathToFileURL(join(src, path)).href),
  };
}

/** The pinned release's client source folder if it is already unpacked (`pinnedClient`), else null: fetches nothing. */
export function unpackedClientSrc({ pin = readPin(), cache = CACHE } = {}) {
  const root = clientRoot(join(cache, 'unpacked', pin.sha256, 'home', '.souls'), pin.version);
  return root ? join(root, 'src') : null;
}

function clientRoot(home, version) {
  const dir = join(home, 'bin', 'client');
  if (!existsSync(dir)) return null;
  const found = readdirSync(dir).find((d) => d.startsWith(`${version}-`));
  return found && existsSync(join(dir, found, 'src', 'cli', 'souls.mjs')) ? join(dir, found) : null;
}
