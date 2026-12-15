#!/usr/bin/env node
// #8388: run.sh's page (`v2/web`, `vite build`) is built again only when what it is built from changed. A build run
// with V2_PAGE_INPUTS=<file> writes the files its bundles were made from (vite.config.ts `pageInputs`, the page's and
// its workers' modules); `record` adds what the build reads besides its modules (the config and what it imports, the
// changelog, the kinds, the released assets' manifest, the replica package, the installed packages) and keeps one
// hash of all their bytes beside it. `fresh` says whether a built page is still that build: the same files, the same
// bytes, the same options. Kept under v2/web/node_modules (never in dist/, which ships), so a fresh install rebuilds.
//   node v2/tools/dev/page-reuse.mjs fresh  <dist> <replica pkg>   exit 0: reuse it; 1: build it
//   node v2/tools/dev/page-reuse.mjs record <dist> <replica pkg>   after a build that wrote V2_PAGE_INPUTS
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { dirname, join, relative, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const REPO = resolve(dirname(fileURLToPath(import.meta.url)), '../../..');
const WEB = join(REPO, 'v2/web');
export const STATE = join(WEB, 'node_modules/.page-build');
export const INPUTS = join(STATE, 'inputs.json');
const KEY = join(STATE, 'key.json');
/** The build options that change what it makes (vite.config.ts reads them). */
const OPTIONS = ['V2_REPLICA_PKG', 'V2_CHANGELOG_FILE', 'V2_BODY_ASSETS'];

const files = (dir, skip = []) => (existsSync(dir) ? readdirSync(dir, { withFileTypes: true }).flatMap((e) => (skip.includes(e.name) ? [] : e.isDirectory() ? files(join(dir, e.name), skip) : e.isFile() ? [join(dir, e.name)] : [])) : []);
const sha = (bytes) => createHash('sha256').update(bytes).digest('hex');
const rel = (p) => relative(REPO, p).split(sep).join('/');

/** The relative imports of a config file, closed: what `vite build` runs before it bundles anything. */
export function configFiles(start = join(WEB, 'vite.config.ts')) {
  const out = new Set(), todo = [start];
  while (todo.length) {
    const f = todo.pop();
    if (out.has(f) || !existsSync(f)) continue;
    out.add(f);
    for (const [, spec] of readFileSync(f, 'utf8').matchAll(/(?:from|import\()\s*['"](\.{1,2}\/[^'"]+)['"]/g)) todo.push(resolve(dirname(f), spec));
  }
  return [...out];
}

/** Everything the page is built from besides the modules outside v2/web, by full path. */
export function extraFiles(pkg, env = process.env) {
  const changelog = resolve(WEB, env.V2_CHANGELOG_FILE ?? '../../CHANGELOG.md');
  // v2/web's own files whole (an asset a page names by its address is no module), its build and packages apart
  return [...configFiles(), ...files(WEB, ['node_modules', 'dist']), changelog, join(REPO, 'tools/changelog/public-journal.json'), join(REPO, 'tools/assets/manifest.json'),
    join(WEB, 'package.json'), join(WEB, 'package-lock.json'), join(WEB, 'node_modules/.package-lock.json'),
    ...files(join(REPO, 'content/kinds')), ...files(resolve(pkg)), ...(env.V2_BODY_ASSETS ? files(resolve(env.V2_BODY_ASSETS)) : [])];
}

/** One hash of the inputs' names and bytes (a missing file counts as missing) and of the build's options. */
export function keyOf(paths, env = process.env) {
  const h = createHash('sha256');
  for (const p of [...new Set(paths.map((x) => resolve(REPO, x)))].sort()) h.update(`${rel(p)}\0${existsSync(p) && statSync(p).isFile() ? sha(readFileSync(p)) : 'missing'}\n`);
  for (const o of OPTIONS) h.update(`${o}=${env[o] ?? ''}\n`);
  return h.digest('hex');
}

/** The modules the last build recorded (repository-relative), or null when it recorded none. */
function modules(file = INPUTS) {
  try { const m = JSON.parse(readFileSync(file, 'utf8')); return Array.isArray(m) && m.length ? m : null; } catch { return null; }
}

/** Whether `dist` holds the page the last recorded build made, from the inputs as they are now. */
export function fresh(dist, pkg, { env = process.env, state = STATE } = {}) {
  const m = modules(join(state, 'inputs.json'));
  if (!m || !existsSync(join(dist, 'index.html'))) return false;
  try { return JSON.parse(readFileSync(join(state, 'key.json'), 'utf8')).key === keyOf([...m, ...extraFiles(pkg, env)], env); } catch { return false; }
}

/** After a build: the hash of what it was built from, kept for the next start's `fresh`. */
export function record(pkg, { env = process.env, state = STATE } = {}) {
  const m = modules(join(state, 'inputs.json'));
  if (!m) throw Error(`no ${join(state, 'inputs.json')}: build with V2_PAGE_INPUTS set`);
  mkdirSync(state, { recursive: true });
  writeFileSync(join(state, 'key.json'), JSON.stringify({ key: keyOf([...m, ...extraFiles(pkg, env)], env), modules: m.length }) + '\n');
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [what, dist, pkg] = process.argv.slice(2);
  if (what === 'fresh' && dist && pkg) process.exit(fresh(resolve(dist), pkg) ? 0 : 1);
  else if (what === 'record' && pkg) record(pkg);
  else { console.error('usage: page-reuse.mjs fresh|record <dist> <replica pkg>'); process.exit(2); }
}
