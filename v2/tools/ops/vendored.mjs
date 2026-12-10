// A package a tool imports by name, as files to carry beside it (install.sh `appearance_files`, #6798): its
// package.json and the files its ESM entry imports. Moved here from v2/client/served/build.mjs when the served set
// stopped building from the old client copy here (#7362). Imported by install.sh by environment.
import { existsSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join, relative, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const REPO = resolve(dirname(fileURLToPath(import.meta.url)), '../../..');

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
