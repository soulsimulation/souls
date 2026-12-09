// The chat-app connector's tree (install.sh `mcp_files`, K31 #6082) and the appearance tool's packages (install.sh
// `appearance_files`, #6798): the client's modules in the repository's layout and the packages they import by name.
// Moved here from v2/client/served/build.mjs when the served set stopped building from v2/client/src (#7362); the
// connector reads v2/client/src until it ships from the pinned release (#7361). Imported by install.sh by environment.
import { existsSync, readdirSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const REPO = resolve(here, '../../..');
const CLIENT = join(REPO, 'v2/client');

/** Every file of v2/client/src but its tests, and whatever they import by a relative path, closed; repo-relative. */
export function payloadFiles() {
  const out = new Set();
  const walk = (d) => {
    for (const e of readdirSync(d, { withFileTypes: true })) {
      const p = join(d, e.name);
      if (e.isDirectory()) walk(p);
      else if (/\.(mjs|json|md)$/.test(e.name) && !/\.test\.mjs$/.test(e.name)) out.add(relative(REPO, p));
    }
  };
  walk(join(CLIENT, 'src'));
  const todo = [...out].filter((f) => f.endsWith('.mjs'));
  while (todo.length) {
    const f = todo.pop();
    const text = readFileSync(join(REPO, f), 'utf8');
    for (const m of text.matchAll(/(?:\bfrom|\bimport)\s*\(?\s*['"](\.\.?\/[^'"]+)['"]/g)) {
      const dep = relative(REPO, resolve(REPO, dirname(f), m[1]));
      if (!out.has(dep) && existsSync(join(REPO, dep))) { out.add(dep); if (/\.(mjs|ts)$/.test(dep)) todo.push(dep); }
    }
  }
  return [...out].sort();
}

/** The packages the payload's modules import by name (not `node:`), each with the payload file that imports it. */
export function namedImports(files = payloadFiles()) {
  const named = new Map();
  for (const f of files.filter((f) => /\.(mjs|ts)$/.test(f))) {
    const text = readFileSync(join(REPO, f), 'utf8');
    for (const m of text.matchAll(/^\s*(?:import|export)\b[^'"]*?\bfrom\s*['"]([^'"./][^'"]*)['"]|\bimport\(\s*['"]([^'"./][^'"]*)['"]\s*\)/gm)) {
      const spec = m[1] ?? m[2];
      if (spec.startsWith('node:')) continue;
      const name = spec.startsWith('@') ? spec.split('/').slice(0, 2).join('/') : spec.split('/')[0];
      if (!named.has(name)) named.set(name, f);
    }
  }
  return named;
}

/** A named package as served files, `node_modules/<name>/<path>` → text: its package.json and the files its ESM entry
 *  imports, closed over relative imports. Resolved as the importing file resolves it. A package not installed there
 *  stops the build when `strict` (the command line, which a release runs, so it never serves a client whose land verbs
 *  cannot load); otherwise it is left out (tests that build a client for other reasons). */
export function vendored(name, from, { strict = false } = {}) {
  let pj;
  try { pj = createRequire(join(REPO, from)).resolve(`${name}/package.json`); } catch (e) {
    if (!strict) return {};
    throw new Error(`${from} imports ${name}, which is not installed (pnpm install --frozen-lockfile --filter @souls/ground): ${e.message}`);
  }
  const dir = dirname(pj), pkg = JSON.parse(readFileSync(pj, 'utf8'));
  const dot = pkg.exports?.['.'] ?? pkg.exports;
  const entry = (typeof dot === 'string' ? dot : dot?.import ?? dot?.default) ?? pkg.module ?? pkg.main ?? 'index.js';
  const files = { [`node_modules/${name}/package.json`]: readFileSync(pj, 'utf8') };
  const todo = [resolve(dir, entry)];
  while (todo.length) {
    const f = todo.pop(), key = `node_modules/${name}/${relative(dir, f)}`;
    if (files[key] !== undefined) continue;
    const text = readFileSync(f, 'utf8');
    files[key] = text;
    for (const m of text.matchAll(/(?:\bfrom|\bimport)\s*\(?\s*['"](\.\.?\/[^'"]+)['"]/g)) {
      const dep = resolve(dirname(f), m[1]);
      if (dep.startsWith(dir) && existsSync(dep)) todo.push(dep);
    }
  }
  return files;
}
