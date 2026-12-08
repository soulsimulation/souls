#!/usr/bin/env node
// #6555: the blobs folder follows the active release's Mars web files. Caddy's (blobs) snippet
// (deploy/blobs/sim-blobs.snippet) answers /mars-assets/<path> from <blobs root>/legacy/mars-assets/<path> whenever a
// file is staged there, before the request reaches the launcher, which would answer it from the release's mars-web.
// So a file the release changes (0.158: the cleaned static and campus manifests, tools/assets/mars-web/) never went live.
// activate.sh runs this after a production activation: every staged /mars-assets file the release's mars-web holds
// with other bytes is restaged from the release through tools/blobs/eden2-stage.mjs (content-addressed, the legacy
// name relinked; the old bytes stay in the store). A staged name the release lacks is left alone.
//   node blobs-follow.mjs <release mars-web dir> [--root <blobs root>]   (default $BLOBS_ROOT or /srv/sim-blobs)
import { createHash } from 'node:crypto';
import { existsSync, readdirSync, readFileSync, statSync, unlinkSync } from 'node:fs';
import { join } from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const SIDECARS = ['.br', '.gz', '.zst'];
const STAGE = fileURLToPath(new URL('../../blobs/eden2-stage.mjs', import.meta.url));
const sha = (f) => createHash('sha256').update(readFileSync(f)).digest('hex');
const isFile = (f) => { try { return statSync(f).isFile(); } catch { return false; } };

/** The staged /mars-assets names (relative paths, sidecars left out) whose bytes differ from the release's mars-web. */
export function stale(webDir, root) {
  const legacy = join(root, 'legacy', 'mars-assets');
  if (!existsSync(legacy)) return [];
  const out = [];
  const walk = (rel) => {
    for (const e of readdirSync(join(legacy, rel), { withFileTypes: true })) {
      const r = rel ? `${rel}/${e.name}` : e.name;
      if (e.isDirectory()) { walk(r); continue; }
      if (SIDECARS.some((s) => r.endsWith(s) && existsSync(join(legacy, r.slice(0, -s.length))))) continue;
      const web = join(webDir, r);
      if (isFile(web) && sha(web) !== sha(join(legacy, r))) out.push(r);
    }
  };
  walk('');
  return out.sort();
}

/** Restage each stale name from the release; returns the names restaged. */
export function follow(webDir, root) {
  const names = stale(webDir, root);
  if (!names.length) return names;
  // a sidecar of the old bytes would be served in place of the new file; eden2-stage writes fresh ones when it compresses
  for (const r of names) for (const s of SIDECARS) { const f = join(root, 'legacy', 'mars-assets', r + s); if (existsSync(f)) unlinkSync(f); }
  const rows = names.map((r) => `${sha(join(webDir, r))}\t/mars-assets/${r}\t${join(webDir, r)}`).join('\n') + '\n';
  execFileSync(process.execPath, [STAGE], { input: rows, env: { ...process.env, BLOBS_ROOT: root }, stdio: ['pipe', 'ignore', 'inherit'] });
  return names;
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const [webDir, ...rest] = process.argv.slice(2);
  if (!webDir) { console.error('usage: blobs-follow.mjs <release mars-web dir> [--root <blobs root>]'); process.exit(2); }
  const i = rest.indexOf('--root');
  const root = i >= 0 ? rest[i + 1] : process.env.BLOBS_ROOT || '/srv/sim-blobs';
  console.log(`blobs-follow: ${JSON.stringify({ restaged: follow(webDir, root) })}`);
}
