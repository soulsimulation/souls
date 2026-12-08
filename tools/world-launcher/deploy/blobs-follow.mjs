#!/usr/bin/env node
// #6555: the blobs folder follows the active release's Mars web files. Caddy's (blobs) snippet
// (deploy/blobs/sim-blobs.snippet) answers /mars-assets/<path> from <blobs root>/legacy/mars-assets/<path> whenever a
// file is staged there, before the request reaches the launcher, which would answer it from the release's mars-web.
// So a file the release changes (0.158: the cleaned static and campus manifests, tools/assets/mars-web/) never went live.
// activate.sh runs this after a production activation: every staged /mars-assets file the release's mars-web holds
// with other bytes is restaged from the release through tools/blobs/eden2-stage.mjs (content-addressed, the legacy
// name relinked; the old bytes stay in the store). A staged name the release lacks is left alone.
//   node blobs-follow.mjs <release mars-web dir> [--root <blobs root>] [--only <name,name>] [--dry-run]
// (root: default $BLOBS_ROOT or /srv/sim-blobs). --only keeps to the named staged files; --dry-run names what is stale
// and changes nothing. blobs-follow.yml runs it this way on the host for a release activated before this file existed.
import { createHash } from 'node:crypto';
import { existsSync, readdirSync, readFileSync, statSync, unlinkSync } from 'node:fs';
import { join } from 'node:path';
import { execFileSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const SIDECARS = ['.br', '.gz', '.zst'];
const STAGE = fileURLToPath(new URL('../../blobs/eden2-stage.mjs', import.meta.url));
const sha = (f) => createHash('sha256').update(readFileSync(f)).digest('hex');
const isFile = (f) => { try { return statSync(f).isFile(); } catch { return false; } };

/** The staged /mars-assets names (relative paths, sidecars left out) whose bytes differ from the release's mars-web;
 *  with `only` (a list of names), those among them. */
export function stale(webDir, root, only) {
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
  return out.filter((r) => !only || only.includes(r)).sort();
}

/** Restage each stale name from the release; returns the names restaged. */
export function follow(webDir, root, only) {
  const names = stale(webDir, root, only);
  if (!names.length) return names;
  // a sidecar of the old bytes would be served in place of the new file; eden2-stage writes fresh ones when it compresses
  for (const r of names) for (const s of SIDECARS) { const f = join(root, 'legacy', 'mars-assets', r + s); if (existsSync(f)) unlinkSync(f); }
  const rows = names.map((r) => `${sha(join(webDir, r))}\t/mars-assets/${r}\t${join(webDir, r)}`).join('\n') + '\n';
  execFileSync(process.execPath, [STAGE], { input: rows, env: { ...process.env, BLOBS_ROOT: root }, stdio: ['pipe', 'ignore', 'inherit'] });
  return names;
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const [webDir, ...rest] = process.argv.slice(2);
  if (!webDir || !existsSync(webDir)) { console.error('usage: blobs-follow.mjs <release mars-web dir> [--root <blobs root>] [--only <name,name>] [--dry-run]'); process.exit(2); }
  const opt = (n) => { const i = rest.indexOf(n); return i >= 0 ? rest[i + 1] : undefined; };
  const root = opt('--root') || process.env.BLOBS_ROOT || '/srv/sim-blobs';
  const only = opt('--only')?.split(',').filter(Boolean);
  const out = rest.includes('--dry-run') ? { dryRun: true, stale: stale(webDir, root, only) } : { restaged: follow(webDir, root, only) };
  console.log(`blobs-follow: ${JSON.stringify(out)}`);
}
