// The launcher's install set (#6561). The release installs `pnpm install --frozen-lockfile --filter @souls/launcher...`
// on the host (deploy/release.sh), so tools/world-launcher/package.json must name exactly what the host's launcher code
// reaches through its imports: every workspace package one of its files lives in (reached by name, or by a relative
// path into packages/*/src, whose own dependencies only naming the package installs), and every registry package a
// file outside the workspace packages imports by name. A name missing there is a package missing on the host; an extra
// one is an install nobody needs. Followed: static `import`/`export ... from` and `import('<literal>')`; a path the
// code computes (createRequire, import(pathToFileURL(...))) is followed by listing its target as an entry point.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { isBuiltin } from 'node:module';
import { tmpdir } from 'node:os';
import { dirname, join, relative, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '../..');
const SELF = 'tools/world-launcher';

/** What the host runs from a release: the keeper and the launcher it forks, the scripts the launcher spawns or loads by a
 *  computed path, and every node script a deploy/*.service unit starts (read from the units, so a new unit is covered). */
export function entryPoints(root = ROOT) {
  const fixed = [
    'tools/world-launcher/keeper.mjs', 'tools/world-launcher/launcher.mjs',
    'tools/world-launcher/verify-session.mjs',                       // creator-auth.mjs spawns it
    'tools/world-launcher/usage.mjs', 'tools/world-launcher/place-shots.mjs', 'tools/world-launcher/world-covers.mjs', // spawn themselves
    'tools/playtest/lib/platform.mjs',                                // place-shots.mjs and world-covers.mjs import it by a computed path
    'tools/world-launcher/deploy/backup.mjs',                         // backup-restic.mjs spawns it
    'tools/world-launcher/deploy/blobs-follow.mjs', 'tools/blobs/eden2-stage.mjs', // activate.sh runs it; it runs eden2-stage.mjs
  ];
  const deploy = join(root, SELF, 'deploy');
  const units = readdirSync(deploy).filter(f => f.endsWith('.service'))
    .flatMap(f => [...readFileSync(join(deploy, f), 'utf8').matchAll(/^ExecStart=.*?\s(?:\S*\/)?(tools\/world-launcher\/\S+\.mjs)\b/gm)].map(m => m[1]));
  return [...new Set([...fixed, ...units])];
}

/** pnpm-workspace.yaml's packages: dir (repository-relative) -> { name, dependencies, exports }. */
export function workspacePackages(root = ROOT) {
  const globs = [...readFileSync(join(root, 'pnpm-workspace.yaml'), 'utf8').split(/^\w/m)[1].matchAll(/^\s+-\s+['"]?([^'"\s]+)/gm)].map(m => m[1]);
  const dirs = globs.flatMap(g => g.endsWith('/*') ? (existsSync(join(root, g.slice(0, -2))) ? readdirSync(join(root, g.slice(0, -2))).map(d => `${g.slice(0, -2)}/${d}`) : []) : [g]);
  const out = new Map();
  for (const d of dirs) {
    const f = join(root, d, 'package.json'); if (!existsSync(f)) continue;
    const p = JSON.parse(readFileSync(f, 'utf8'));
    out.set(d, { name: p.name, dependencies: p.dependencies ?? {}, exports: p.exports ?? p.main ?? null });
  }
  return out;
}

const SPEC = /^[ \t]*(?:import|export)\s+(?:[^'";]*?\s*from\s*)?['"]([^'"]+)['"]|\bimport\(\s*['"]([^'"]+)['"]\s*\)/gm;
const asFile = p => [p, `${p}.ts`, `${p}.mjs`, `${p}.js`, join(p, 'index.ts'), join(p, 'index.mjs'), join(p, 'index.js')].find(c => existsSync(c) && statSync(c).isFile()) ?? null;
const packageName = s => s.startsWith('@') ? s.split('/').slice(0, 2).join('/') : s.split('/')[0];

/** Follows the imports from the entry points. Returns the workspace packages and registry packages the launcher must
 *  name, each with the first file that reaches it, the files read and the imports that did not resolve. */
export function reach(entries, root = ROOT) {
  const pkgs = workspacePackages(root), byName = new Map([...pkgs].map(([d, p]) => [p.name, d]));
  const own = d => d === SELF;
  const ownerOf = f => [...pkgs.keys()].filter(d => f === d || f.startsWith(`${d}/`)).sort((a, b) => b.length - a.length)[0] ?? null;
  const workspace = new Map(), registry = new Map(), files = new Set(), unresolved = [];
  const todo = entries.map(e => join(root, e));
  for (const e of todo) if (!existsSync(e)) unresolved.push(`entry ${relative(root, e)} does not exist`);
  while (todo.length) {
    const abs = todo.pop(), f = relative(root, abs).split(sep).join('/');
    if (files.has(f) || !existsSync(abs)) continue;
    files.add(f);
    const owner = ownerOf(f);
    if (owner && !own(owner) && !workspace.has(pkgs.get(owner).name)) workspace.set(pkgs.get(owner).name, f);
    if (!/\.(?:mjs|cjs|js|ts|mts)$/.test(f)) continue;
    for (const m of readFileSync(abs, 'utf8').matchAll(SPEC)) {
      const s = m[1] ?? m[2];
      if (isBuiltin(s)) continue;
      if (s.startsWith('.') || s.startsWith('/')) { const r = asFile(resolve(dirname(abs), s)); if (r) todo.push(r); else unresolved.push(`${f} -> ${s}`); continue; }
      // a package's own imports by name are its own dependencies, installed with it
      if (owner && !own(owner)) continue;
      const name = packageName(s), d = byName.get(name);
      if (!d) { if (!registry.has(name)) registry.set(name, f); continue; }
      if (!own(d)) {
        if (!workspace.has(name)) workspace.set(name, f);
        const sub = s === name ? '.' : `.${s.slice(name.length)}`, ex = pkgs.get(d).exports;
        const target = typeof ex === 'string' ? (sub === '.' ? ex : null) : ex?.[sub];
        const r = typeof target === 'string' ? asFile(join(root, d, target)) : null;
        if (r) todo.push(r); else unresolved.push(`${f} -> ${s}`);
      }
    }
  }
  return { workspace, registry, files, unresolved };
}

/** What is wrong with the launcher's package file for these entry points: a reached package it does not name, a name
 *  nothing reaches, an import that does not resolve. Empty when the install set is exactly right. */
export function installSetProblems(entries, root = ROOT) {
  const { workspace, registry, unresolved } = reach(entries, root);
  const declared = workspacePackages(root).get(SELF)?.dependencies;
  if (!declared) return [`${SELF}/package.json is not a package in pnpm-workspace.yaml`];
  const out = unresolved.map(u => `unresolved: ${u}`);
  for (const [name, via] of workspace) if (!(name in declared)) out.push(`${name} is reached (${via}) but ${SELF}/package.json does not name it`);
  for (const [name, via] of registry) if (!(name in declared)) out.push(`${name} is imported (${via}) but ${SELF}/package.json does not name it`);
  for (const name of Object.keys(declared)) if (!workspace.has(name) && !registry.has(name)) out.push(`${SELF}/package.json names ${name}, which nothing the host runs reaches`);
  for (const [name, spec] of Object.entries(declared)) if (workspace.has(name) && spec !== 'workspace:*') out.push(`${name}: a workspace package is named workspace:*, not ${spec}`);
  return out;
}

test('#6561 the launcher package names exactly what the host\'s launcher code reaches', () => {
  const entries = entryPoints();
  assert.ok(entries.includes('tools/world-launcher/deploy/host-health.mjs') && entries.includes('tools/world-launcher/deploy/backup-restic.mjs'), 'the units\' scripts are entry points');
  assert.deepEqual(installSetProblems(entries), []);
  const { files } = reach(entries);
  assert.ok(files.has('tools/world-launcher/thumbnail.mjs') && files.has('tools/world-launcher/moderation/classifier.ts'), 'the walk follows the launcher\'s imports, .ts included');
});

test('#6561 the release installs the launcher\'s set and never the old server\'s', () => {
  const pkg = JSON.parse(readFileSync(join(ROOT, SELF, 'package.json'), 'utf8'));
  assert.equal(pkg.name, '@souls/launcher'); assert.equal(pkg.private, true); assert.equal(pkg.scripts, undefined);
  assert.ok(!('@souls/server' in (pkg.dependencies ?? {})));
  for (const f of ['deploy/release.sh', 'deploy/run-laptop.sh']) {
    const text = readFileSync(join(ROOT, SELF, f), 'utf8');
    assert.match(text, /--filter @souls\/launcher\.\.\./, f); assert.doesNotMatch(text, /@souls\/server/, f);
  }
});

test('#6561 a file under a workspace package, reached by a relative path, needs that package named', () => {
  // canonical-appearance.mjs (the v2 bundle's, not the launcher's) reaches the world compiler's sources by path
  const p = installSetProblems([...entryPoints(), 'tools/world-launcher/canonical-appearance.mjs']);
  assert.ok(p.some(l => /^@souls\/world-compiler is reached \(packages\/world-compiler\/src\/.+\) but tools\/world-launcher\/package\.json does not name it$/.test(l)), p.join('\n'));
});

test('#6561 the check fails when a dependency is removed from the launcher\'s package file, or one nobody needs is added', () => {
  const t = mkdtempSync(join(tmpdir(), 'install-set-'));
  const write = (f, s) => { mkdirSync(dirname(join(t, f)), { recursive: true }); writeFileSync(join(t, f), s); };
  write('pnpm-workspace.yaml', 'packages:\n  - packages/*\n  - tools/world-launcher\n\noverrides:\n  x: 1\n');
  write('packages/kit/package.json', JSON.stringify({ name: '@x/kit', exports: { '.': './src/index.ts' } }));
  write('packages/kit/src/index.ts', "import { z } from 'zod';\nexport const k = 1;\n");
  write('packages/far/package.json', JSON.stringify({ name: '@x/far', exports: { '.': './src/index.ts', './bits': './src/bits.ts' } }));
  write('packages/far/src/bits.ts', 'export const b = 2;\n');
  write('packages/unused/package.json', JSON.stringify({ name: '@x/unused' }));
  write('tools/lib/x.mjs', "import pad from 'left-pad';\nexport default pad;\n");
  write('tools/world-launcher/main.mjs', "import { readFileSync } from 'node:fs';\nimport { k } from '../../packages/kit/src/index.ts';\nimport x from '../lib/x.mjs';\nconst { b } = await import('@x/far/bits');\n");
  const full = { '@x/kit': 'workspace:*', '@x/far': 'workspace:*', 'left-pad': '^1.3.0' };
  const pkg = deps => write('tools/world-launcher/package.json', JSON.stringify({ name: '@souls/launcher', private: true, dependencies: deps }));
  const problems = () => installSetProblems(['tools/world-launcher/main.mjs'], t);
  pkg(full); assert.deepEqual(problems(), [], 'zod is the kit\'s own dependency, installed with it');
  for (const name of Object.keys(full)) {
    const less = { ...full }; delete less[name]; pkg(less);
    assert.deepEqual(problems().map(l => l.split(' ')[0]), [name], name);
  }
  pkg({ ...full, '@x/unused': 'workspace:*' }); assert.deepEqual(problems(), ['tools/world-launcher/package.json names @x/unused, which nothing the host runs reaches']);
  pkg({ ...full, '@x/kit': '^1.0.0' }); assert.deepEqual(problems(), ['@x/kit: a workspace package is named workspace:*, not ^1.0.0']);
  write('tools/world-launcher/main.mjs', "import './gone.mjs';\n"); pkg({});
  assert.deepEqual(problems(), ['unresolved: tools/world-launcher/main.mjs -> ./gone.mjs']);
});
