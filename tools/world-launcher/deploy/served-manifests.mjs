#!/usr/bin/env node
// #6555: the static and campus manifests the front proxy serves at /mars-assets/ come from a folder on the host that no
// release writes, so the copies staged there by hand (with the keys sourcePath and localPath) outlived the cleaned ones
// in tools/assets/mars-web/. This replaces them. It reads the folders the proxy's own /mars-assets rules name (`root`
// lines of the Caddy files that mention mars-assets), keeps those under /srv/sim-* and /srv/souls-*, and in each looks
// for the two names, down to three folders. A copy that carries either key is replaced by the committed file
// (a new file renamed over the name, same owner and mode) and its precompressed sidecars are removed. Nothing else is
// read or changed. It prints each copy and its count of path keys, never a value.
//   node served-manifests.mjs <dir with the clean manifests> [--etc <caddy dir>] [--allow <regex>] [--dry-run]
import { chmodSync, chownSync, copyFileSync, existsSync, lstatSync, readdirSync, readFileSync, renameSync, unlinkSync } from 'node:fs';
import { basename, join } from 'node:path';
import { fileURLToPath } from 'node:url';

export const NAMES = ['static-manifest.json', 'campus-manifest.json'];
const SIDECARS = ['.br', '.gz', '.zst'];
const keys = (f) => (readFileSync(f, 'utf8').match(/"(sourcePath|localPath)"/g) ?? []).length;
const files = (dir) => { try { return readdirSync(dir, { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? files(join(dir, e.name)) : [join(dir, e.name)])); } catch { return []; } };

/** The regular files named as one of the two manifests in `dir`, down to `depth` folders; links are not followed. */
const named = (dir, depth) => {
  let es; try { es = readdirSync(dir, { withFileTypes: true }); } catch { return []; }
  return es.sort((a, b) => NAMES.indexOf(a.name) - NAMES.indexOf(b.name)).flatMap((e) => (e.isFile() && NAMES.includes(e.name) ? [join(dir, e.name)] : e.isDirectory() && depth > 0 ? named(join(dir, e.name), depth - 1) : []));
};

/** The folders the proxy's /mars-assets rules serve from: `root` values of the Caddy files under `etc` that mention it. */
export function servedRoots(etc, allow = /^\/srv\/(sim|souls)-[A-Za-z0-9._/-]*$/) {
  const out = new Set();
  for (const f of files(etc)) {
    let text; try { text = readFileSync(f, 'utf8'); } catch { continue; }
    if (!text.includes('mars-assets')) continue;
    for (const m of text.matchAll(/^\s*root\s+(?:\*\s+)?(\/\S+)/gm)) if (allow.test(m[1]) && !m[1].includes('..')) out.add(m[1]);
  }
  return [...out].sort();
}

/** Each served copy of the two manifests: [{file, keys, replaced}]. With `dry`, nothing is changed. */
export function restage(src, { etc = '/etc/caddy', allow, dry = false } = {}) {
  for (const n of NAMES) if (keys(join(src, n)) !== 0) throw Error(`the clean ${n} carries a path key`);
  const out = [];
  for (const root of servedRoots(etc, allow)) for (const f of named(root, 3)) {
    const st = lstatSync(f), n = basename(f);
    const row = { file: f, keys: keys(f), replaced: false };
    out.push(row);
    if (!row.keys || dry) continue;
    const tmp = `${f}.new${process.pid}`;
    copyFileSync(join(src, n), tmp); chmodSync(tmp, st.mode & 0o7777);
    try { chownSync(tmp, st.uid, st.gid); } catch { /* not the owner and not root: the mode is what the proxy needs */ }
    renameSync(tmp, f);
    for (const s of SIDECARS) if (existsSync(f + s)) unlinkSync(f + s);
    row.replaced = true;
  }
  return out;
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const [src, ...rest] = process.argv.slice(2);
  if (!src) { console.error('usage: served-manifests.mjs <dir with the clean manifests> [--etc <caddy dir>] [--allow <regex>] [--dry-run]'); process.exit(2); }
  const opt = (n) => { const i = rest.indexOf(n); return i >= 0 ? rest[i + 1] : undefined; };
  const dry = rest.includes('--dry-run');
  const rows = restage(src, { etc: opt('--etc'), allow: opt('--allow') ? new RegExp(opt('--allow')) : undefined, dry });
  for (const r of rows) console.log(`${r.file}: ${r.keys} path keys${r.replaced ? ', replaced with the committed file' : r.keys && dry ? ', would be replaced' : ''}`);
  console.log(`served-manifests: ${JSON.stringify({ dryRun: dry, found: rows.length, stale: rows.filter((r) => r.keys).length, replaced: rows.filter((r) => r.replaced).length })}`);
}
