import { defineConfig, type Plugin } from 'vite';
import react from '@vitejs/plugin-react';
import { entryPrefetchScript } from './src/snapshot-prefetch.ts';
import { worldListPrefetchScript } from './src/world-list-prefetch.ts';
import { rewritePhasedHtml } from './src/phased-entry.ts';
import { bodySlotsOf } from './src/v2-engine/take-bodies.ts';
import { planPlaces, type PlanPlaces } from './src/v2-engine/plan-entry.ts';
import { anonymousHello } from '../../packages/client/src/hello.ts';
import { PWA_MANIFEST, pwaHeadTags, pwaManifest, type PwaIcons } from './src/pwa-manifest.ts';
import { archiveMonths, changelogHtml, parseChangelog } from './src/changelog-page.ts';
import { buildDocs } from './src/docs-site.ts';
import { chatAppDoorOn } from './src/chat-app-door-switch.ts';
import { createHash } from 'node:crypto';
import { brotliCompressSync, gzipSync } from 'node:zlib';
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { join, relative, resolve as resolvePath } from 'node:path';

// Lane L3h: a new world's /v1/world/snapshot GET leaves from index.html's head, before any chunk downloads
// (src/snapshot-prefetch.ts); WorldEntityLayer.start takes that response. The workbench page has no world.
// Lane W1: the same script GETs /v1/config and opens the world's socket with the anonymous hello useSouls's Connection sends
// (packages/client/src/hello.ts, one definition); the Connection adopts that socket.
function snapshotPrefetch(): Plugin {
  let base = '';
  return {
    name: 'souls-snapshot-prefetch',
    configResolved(c) { base = c.base.replace(/\/+$/, ''); },
    // after <title>: the charset meta stays first, and the script runs before the stylesheet links (a classic script
    // after one would wait for it) and the module script Vite adds to the head
    transformIndexHtml(html, ctx) {
      if (!/(^|\/)index\.html$/.test(ctx.path)) return;
      if (!html.includes('</title>')) throw Error('index.html: no </title> to place the snapshot prefetch after');
      // 25 Nov: the homepage's world list leaves here too (src/world-list-prefetch.ts)
      return html.replace('</title>', `</title>\n    <script>${entryPrefetchScript(base, undefined, anonymousHello(true))}${worldListPrefetchScript(base)}</script>`);
    },
  };
}

// t4-phone: with the asset CDN on, index.html opens the CDN's connection at once (DNS, TCP, TLS: ~4 round trips, ~0.6 s
// on a phone's 4G) instead of when the first GLB is asked for, which on a world with models at the arrival is on the
// poster's critical path. Build only; the GLB worker's fetches share the page's connection pool.
function cdnPreconnect(): Plugin {
  return {
    name: 'souls-cdn-preconnect',
    apply: 'build',
    transformIndexHtml(html, ctx) {
      if (!/(^|\/)index\.html$/.test(ctx.path) || process.env.SIM_ASSETS_CDN_ENABLED !== '1') return;
      const origin = new URL(process.env.SIM_ASSETS_CDN_ORIGIN ?? 'https://cdn.soul.game').origin;
      if (!html.includes('</title>')) throw Error('index.html: no </title> to place the CDN preconnect after');
      return html.replace('</title>', `</title>\n    <link rel="preconnect" href="${origin}" crossorigin>`);
    },
  };
}

// P7b: index.html loads a world page in two phases where that helps (src/phased-entry.ts): early-entry.ts is its own entry
// (rollupOptions.input `early`); this replaces Vite's module script and modulepreload tags with the loader. Build only.
function phasedEntry(): Plugin {
  return {
    name: 'souls-phased-entry',
    apply: 'build',
    transformIndexHtml: { order: 'post', handler(html, ctx) {
      if (!/(^|\/)index\.html$/.test(ctx.path)) return;
      const chunks = Object.values(ctx.bundle ?? {}).flatMap((c) => (c.type === 'chunk' ? [c] : []));
      const byFile = new Map(chunks.map((c) => [c.fileName, c]));
      const early = chunks.find((c) => c.isEntry && (c.facadeModuleId ?? '').replace(/\\/g, '/').endsWith('/src/early-entry.ts'));
      if (!ctx.chunk || !early) throw Error('index.html: the main or the early entry chunk is missing');
      const imports: string[] = [], seen = new Set<string>();
      const walk = (f: string) => { for (const i of byFile.get(f)?.imports ?? []) if (!seen.has(i)) { seen.add(i); walk(i); imports.push(i); } };
      walk(early.fileName);
      // #1266: the bytes of every file the page names (its code and style), for the boot light's first share of the bar
      const out = rewritePhasedHtml(html, ctx.chunk.fileName, early.fileName, imports), sizes: Record<string, number> = {};
      for (const [, url, file] of out.matchAll(/["'(]((?:[^"'()]*\/)?(assets\/[\w.-]+\.(?:js|css)))["')]/g)) {
        const item = ctx.bundle?.[file]; if (!item) continue;
        sizes[url.startsWith('/') ? url : '/' + url] = Buffer.byteLength(item.type === 'chunk' ? item.code : typeof item.source === 'string' ? item.source : Buffer.from(item.source));
      }
      return out.replace('</head>', `    <script>window.__simCodeBytes=${JSON.stringify(sizes)}</script>\n  </head>`);
    } },
  };
}

// Lane P4: the installable-app manifest and icons (src/pwa-manifest.ts). Build only, index.html only (the workbench page is
// not an app). Icons (the supplied halo resized to pwa/icon-<size>.png; 32 is the tab favicon) are hashed files in assets/; the manifest is
// dist/manifest.webmanifest, linked relative to the page and served beside every page (world servers and the launcher).
// The social card (pwa/icon-social.png, 1200x630) is emitted the same way; index.html names it by absolute URL on soul.game.
function pwa(): Plugin {
  let base = '/';
  const icons = new Map<string, Buffer>();
  const hashed = (name: string, data: Buffer) => { const file = `${name}-${createHash('sha256').update(data).digest('hex').slice(0, 10)}.png`; icons.set(file, data); return file; };
  let names: PwaIcons, social = '';
  return {
    name: 'souls-pwa',
    apply: 'build',
    configResolved(c) {
      base = c.base;
      const png = (n: number) => hashed(`sim-icon-${n}`, readFileSync(fileURLToPath(new URL(`./pwa/icon-${n}.png`, import.meta.url))));
      names = { icon32: png(32), icon180: png(180), icon192: png(192), icon512: png(512) };
      social = hashed('sim-social', readFileSync(fileURLToPath(new URL('./pwa/icon-social.png', import.meta.url))));
    },
    generateBundle() {
      for (const [file, source] of icons) this.emitFile({ type: 'asset', fileName: `assets/${file}`, source });
      this.emitFile({ type: 'asset', fileName: PWA_MANIFEST, source: JSON.stringify(pwaManifest(base, names), null, 1) + '\n' });
    },
    transformIndexHtml(html, ctx) {
      if (!/(^|\/)index\.html$/.test(ctx.path)) return;
      if (!html.includes('</title>')) throw Error('index.html: no </title> to place the app manifest after');
      if (!html.includes(`https://soul.game/assets/${social}`)) throw Error(`index.html: og:image must name the built social card, assets/${social}`);
      return html.replace('</title>', `</title>\n    ${pwaHeadTags(base, names)}`);
    },
  };
}

// Issue #388: the public changelog page (changelog.html, served at <base>/changelog by the world launcher) is the repo's
// CHANGELOG.md rendered at build time (src/changelog-page.ts): static HTML, no script, optional reviewed media. A
// CHANGELOG.md with no release headings fails the build. Dev server too, so `vite` shows the same page.
// #393: SIM_CHANGELOG_FILE names another copy to render; the release workflow points it at CHANGELOG.md with the
// shipping release's section already compiled in (tools/changelog/compile.mjs --out), so the page shows that release.
function changelogPage(): Plugin {
  let base = '/';
  const file = process.env.SIM_CHANGELOG_FILE ? resolvePath(process.env.SIM_CHANGELOG_FILE) : fileURLToPath(new URL('../../CHANGELOG.md', import.meta.url));
  const journalFile = fileURLToPath(new URL('../../tools/changelog/public-journal.json', import.meta.url));
  const templateFile = fileURLToPath(new URL('./changelog.html', import.meta.url));
  return {
    name: 'souls-changelog-page',
    configResolved(c) { base = c.base; },
    configureServer(server) { server.watcher.add([file, journalFile]); },
    transformIndexHtml(html, ctx) {
      if (!/(^|\/)changelog\.html$/.test(ctx.path)) return;
      // #896: the page names its Markdown twin (changelog.md, emitted by docsSite) for agents
      const page = changelogHtml(html, readFileSync(file, 'utf8'), base, JSON.parse(readFileSync(journalFile, 'utf8')));
      return page.replace('</title>', `</title>\n    <link rel="alternate" type="text/markdown" href="${base}changelog.md" />`);
    },
    // #8288: /changelog shows the newest releases; each month's are on changelog/<YYYY-MM>.html (served at
    // <base>changelog/<YYYY-MM>), from the same template, with its Markdown twin changelog/<YYYY-MM>.md (docsSite).
    generateBundle() {
      const md = readFileSync(file, 'utf8'), journal = JSON.parse(readFileSync(journalFile, 'utf8')), template = readFileSync(templateFile, 'utf8');
      for (const month of archiveMonths(parseChangelog(md))) {
        const page = changelogHtml(template, md, base, journal, month);
        this.emitFile({ type: 'asset', fileName: `changelog/${month}.html`,
          source: page.replace('</title>', `</title>\n    <link rel="alternate" type="text/markdown" href="${base}changelog/${month}.md" />`) });
      }
    },
  };
}

// #896 (#890 M3): the public docs, docs/site/**/*.md, rendered into this build beside the changelog: per page
// docs/<slug>/index.html and its Markdown twin docs/<slug>.md (/docs: docs/index.html and docs.md), llms.txt, llms-full.txt,
// docs/pages.json (the launcher's sitemap) and changelog.md (the changelog page's own source). Static files, no script, no
// chunk: the viewer bundle is untouched. SIM_SITE_ORIGIN (default https://soul.game) is the origin canonical URLs and
// llms.txt name. docs/site/WRITING.md is the writing guide, not a page.
function docsSite(): Plugin {
  let base = '/';
  const dir = fileURLToPath(new URL('../../docs/site', import.meta.url)), template = fileURLToPath(new URL('./docs-template.html', import.meta.url));
  const changelog = process.env.SIM_CHANGELOG_FILE ? resolvePath(process.env.SIM_CHANGELOG_FILE) : fileURLToPath(new URL('../../CHANGELOG.md', import.meta.url));
  const origin = (process.env.SIM_SITE_ORIGIN ?? 'https://soul.game').replace(/\/+$/, '');
  const files = (d: string): string[] => readdirSync(d).sort().flatMap((e) => { const f = join(d, e); return statSync(f).isDirectory() ? files(f) : f.endsWith('.md') ? [f] : []; });
  return {
    name: 'souls-docs-site',
    apply: 'build',
    configResolved(c) { base = c.base; },
    generateBundle() {
      const t0 = performance.now();
      const { pages, out } = buildDocs({ files: files(dir).map((f) => relative(dir, f)), read: (r) => readFileSync(join(dir, r), 'utf8'), template: readFileSync(template, 'utf8'),
        changelog: readFileSync(changelog, 'utf8'), base, origin });
      for (const [fileName, source] of out) this.emitFile({ type: 'asset', fileName, source });
      this.info(`docs: ${pages.length} pages (${pages.filter((p) => !p.stub).length} published) in ${(performance.now() - t0).toFixed(0)} ms`);
    },
  };
}

// #6514: the first phase's raw bytes (the early entry and every file it imports statically, code only) may not pass this
// ceiling: 2,051,548 bytes measured on 7 Dec 2026, rounded up to the next 50 KB (41 x 51,200). Lazy code may grow; this
// may not. Raise it only with the module table (PHASE_ONE_TABLE=1 pnpm --filter @souls/web build) and a line saying why.
// 10 Dec 2026, #6852: down 148,340 (2,058,403 to 1,910,063 measured) when the hand helpers left the walking code.
// 10 Dec 2026, #6854: the soundscape loads on the first gesture: 1,826,220 measured with #6852, rounded up (36 x 51,200).
// 10 Dec 2026, #6855: the build sites load with the first site: 1,795,725 measured with #6852 and #6854, which still rounds
// up to 36 x 51,200, so the ceiling stays.
export const PHASE_ONE_CEILING = 1_843_200;
type PhaseChunk = { fileName: string; name: string; code: string; imports: readonly string[]; modules: Record<string, { renderedLength: number }> };
export type PhaseModule = { id: string; bytes: number; file: string };
/** The first phase: `early` and the files it imports statically, each file's raw bytes, and the modules in them by
 *  rendered size, largest first. `total` is the files' raw bytes (a module's rendered size is before minification). */
export function phaseOne(chunks: readonly PhaseChunk[], early: string) {
  const byFile = new Map(chunks.map((c) => [c.fileName, c])), seen = new Set<string>([early]), order = [early];
  for (let i = 0; i < order.length; i++) for (const f of byFile.get(order[i])?.imports ?? []) if (!seen.has(f)) { seen.add(f); order.push(f); }
  const files = order.flatMap((f) => { const c = byFile.get(f); return c ? [{ file: f, name: c.name, bytes: Buffer.byteLength(c.code), code: c.code }] : []; });
  const modules: PhaseModule[] = files.flatMap(({ file }) => Object.entries(byFile.get(file)!.modules).map(([id, m]) => ({ id, bytes: m.renderedLength, file })));
  modules.sort((a, b) => b.bytes - a.bytes);
  return { files, modules, total: files.reduce((n, f) => n + f.bytes, 0) };
}
/** Throws when the first phase's raw total passes `ceiling`, naming the ten largest modules. */
export function checkPhaseOne(p: { total: number; modules: readonly PhaseModule[] }, ceiling = PHASE_ONE_CEILING) {
  if (p.total <= ceiling) return;
  const top = p.modules.slice(0, 10).map((m) => `${m.id.replace(/^.*?\/(apps|packages|mars|node_modules)\//, '$1/')} ${m.bytes} (${m.file})`);
  throw Error(`first phase: ${p.total} raw bytes, over the ceiling of ${ceiling} (PHASE_ONE_CEILING, apps/web/vite.config.ts). Largest modules: ${top.join('; ')}`);
}

// Lane VENDOR: the chunk graph vendorGroups promises, checked on every build. Phase one (early's static imports) loads no
// phase-two chunk, and no stable chunk (vendor*, app-shared) imports main, whose hash changes with every app change.
function checkChunks(): Plugin {
  return {
    name: 'souls-check-chunks',
    apply: 'build',
    generateBundle(_o, bundle) {
      const chunks = Object.values(bundle).flatMap((c) => (c.type === 'chunk' ? [c] : []));
      const byFile = new Map(chunks.map((c) => [c.fileName, c]));
      const main = chunks.find((c) => c.isEntry && c.name === 'main'), early = chunks.find((c) => c.isEntry && c.name === 'early');
      if (!main || !early) return; // not the app build
      const seen = new Set<string>(), walk = (f: string) => { for (const i of byFile.get(f)?.imports ?? []) if (!seen.has(i)) { seen.add(i); walk(i); } };
      walk(early.fileName);
      const late = [...seen].filter((f) => ['main', 'app-shared'].includes(byFile.get(f)?.name ?? ''));
      if (late.length) throw Error(`vendor chunks: phase one would load ${late.join(', ')}`);
      const p = phaseOne(chunks, early.fileName);
      if (process.env.PHASE_ONE_TABLE === '1') {
        // the table: each file raw and compressed; each module over 20 KB with its share of its file's raw bytes (rendered
        // sizes are before minification, so a module's raw share is its rendered size scaled by its file's) and the
        // shortest static import chain from the early entry that brings it in
        const short = (id: string) => id.replace(/^.*?\/(apps\/web\/src|packages|mars\/viewer|node_modules)\//, '').replace(/^\.pnpm\/[^/]+\/node_modules\//, '');
        const gz = (s: string) => gzipSync(s, { level: 9 }).length, br = (s: string) => brotliCompressSync(s).length;
        const via = new Map<string, string>([[early.facadeModuleId!, '']]), queue = [early.facadeModuleId!];
        for (let i = 0; i < queue.length; i++) for (const n of this.getModuleInfo(queue[i])?.importedIds ?? []) if (!via.has(n)) { via.set(n, queue[i]); queue.push(n); }
        const chain = (id: string) => { const out: string[] = []; for (let m = via.get(id); m; m = via.get(m)) out.unshift(short(m).replace(/^.*\//, '')); return out.join(' > '); };
        const scale = new Map(p.files.map((f) => [f.file, f.bytes / p.modules.filter((m) => m.file === f.file).reduce((n, m) => n + m.bytes, 0)]));
        const rows = p.files.map((f) => `| ${f.name} | ${f.bytes} | ${gz(f.code)} | ${br(f.code)} |`);
        const mods = p.modules.filter((m) => m.bytes * scale.get(m.file)! > 20_000).map((m) => `| ${short(m.id)} | ${Math.round(m.bytes * scale.get(m.file)!)} | ${m.bytes} | ${byFile.get(m.file)!.name} | ${chain(m.id)} |`);
        this.info(['', `first phase: ${p.files.length} files, ${p.total} raw, ${p.files.reduce((n, f) => n + gz(f.code), 0)} gzip, ${p.files.reduce((n, f) => n + br(f.code), 0)} brotli; ceiling ${PHASE_ONE_CEILING}`,
          '| file | raw | gzip | brotli |', '|---|---|---|---|', ...rows, '', 'modules over 20 KB raw:',
          '| module | raw (share of its file) | rendered | file | first imported by (from the early entry) |', '|---|---|---|---|---|', ...mods].join('\n'));
      }
      checkPhaseOne(p);
      const inMain = new Set(Object.keys(main.modules));
      for (const c of chunks) if (['vendor', 'app-shared'].includes(c.name) && c.imports.includes(main.fileName)) {
        const edges = Object.keys(c.modules).flatMap((m) => (this.getModuleInfo(m)?.importedIds ?? []).filter((i) => inMain.has(i)).map((i) => `${m} -> ${i}`));
        throw Error(`vendor chunks: ${c.fileName} imports main, so its hash would change with every app change (${edges.slice(0, 5).join('; ')})`);
      }
    },
  };
}

// Lane VENDOR (2026-10-22): caching grain. A chunk's file name carries a hash of its bytes and of the file names it imports,
// so before this one changed line in Shell.tsx renamed main-*.js and every lazy chunk that imports main (~2.35 MB a returning
// visitor downloaded again after each release). Now:
// - `vendor`: three's build, the three examples phase one surely uses, and zod: library code only phase one (early-entry.ts
//   and the early-render.ts it imports) loads, out of give-way-*.js. Same bytes before the arrival card, one more request.
// - `app-shared`: react/react-dom/scheduler and the app modules main shares with lazy chunks and the workbench page, so a
//   lazy chunk imports app-shared, not main; main keeps Shell.tsx and what only it uses. It replaces phase two's former
//   react chunk (same requests). A change to a module in it still renames it and its importers, as before.
// What is eager vs lazy does not change. checkChunks fails the build if phase one would load a phase-two chunk.
type ModuleGraph = { getModuleInfo(id: string): { code: string | null; importers: readonly string[]; importedIds: readonly string[]; dynamicallyImportedIds: readonly string[]; dynamicImporters: readonly string[] } | null };
function vendorGroups() {
  const pkg = (id: string) => id.match(/\/node_modules\/(?:\.pnpm\/[^/]+\/node_modules\/)?((?:@[^/]+\/)?[^/]+)\//)?.[1];
  const isReact = (id: string) => ['react', 'react-dom', 'scheduler'].includes(pkg(id) ?? '');
  const src = (f: string) => fileURLToPath(new URL(`./src/${f}`, import.meta.url));
  let graph: { vendor: (id: string) => boolean; shared: Set<string> } | undefined;
  const sets = (ctx: ModuleGraph) => {
    if (graph) return graph;
    // static closure from `roots`; `follow(id)` lists dynamic imports to follow as well
    const closure = (roots: string[], follow: (id: string, dyn: readonly string[]) => readonly string[] = () => [], stop = new Set<string>(), leaf = (_id: string) => false) => {
      const seen = new Set<string>(), stack = [...roots];
      while (stack.length) {
        const m = stack.pop()!;
        if (seen.has(m) || stop.has(m)) continue;
        const info = ctx.getModuleInfo(m);
        if (!info) continue;
        seen.add(m);
        if (!leaf(m)) stack.push(...info.importedIds, ...follow(m, info.dynamicallyImportedIds));
      }
      return seen;
    };
    const earlyEntry = src('early-entry.ts'), mainEntry = src('main.tsx'), workbench = src('gen-mesh/kits/workbench.ts');
    const isEarlyRender = (m: string) => m.endsWith('/src/early-render.ts');
    // zod and three's build: phase one parses kits and renders, so all of them it reaches is phase one's (the walk also
    // reaches them through barrels); three's examples only when phase one surely imports them
    const inVendor = (m: string) => (pkg(m) === 'zod' || (pkg(m) === 'three' && !m.includes('/examples/'))) ? phaseOne.has(m) : pkg(m) === 'three' && surely.has(m);
    const earlyFollow = (id: string, dyn: readonly string[]) => (id === earlyEntry ? dyn.filter(isEarlyRender) : []);
    // The module graph keeps edges the bundle's tree-shaking drops, so it over-states what phase one loads: a barrel's
    // unused re-exports (phase one imports @souls/world-compiler's index, which re-exports core-kit.ts, which main loads), and
    // modules something imports dynamically. `phaseOne` (walk into both) is a superset of the truth: nothing in it leaves
    // for a phase-two chunk. `surely` (walk into neither) is what phase one certainly loads.
    const every = closure([mainEntry, earlyEntry, workbench], (_id, dyn) => dyn);
    const lazyRoots = [...every].filter((m) => (ctx.getModuleInfo(m)?.dynamicImporters.length ?? 0) > 0 && !isEarlyRender(m));
    const stop = new Set(lazyRoots);
    const barrel = (m: string) => { const c = ctx.getModuleInfo(m)?.code; return !!c && /\bfrom\b/.test(c) && c.replace(/\/\*[\s\S]*?\*\/|\/\/[^\n]*/g, '').replace(/export\s[^;]*?\sfrom\s*["'][^"']+["'];?/g, '').trim() === ''; };
    const phaseOne = closure([earlyEntry], earlyFollow);
    const surely = closure([earlyEntry], earlyFollow, stop, barrel);
    const main = closure([mainEntry], undefined, stop);
    if (surely.size < 10 || main.size < 50) throw Error(`vendor chunks: entry module graphs not found (${surely.size}, ${main.size} modules)`);
    // Shell.tsx is the app itself (most of main): the one lazy chunk that imports it (the 0.5 KB PrivyAuth stub) keeps
    // importing main and changes with it, rather than Shell and all it imports leaving main for app-shared.
    const lazy = closure([workbench, ...lazyRoots.filter((m) => !main.has(m) && !phaseOne.has(m))], undefined, new Set([src('Shell.tsx')]));
    const shared = new Set([...lazy].filter((m) => main.has(m) && !phaseOne.has(m)));
    // app-shared must not import main: a candidate that imports a module whose chunk is unsure (not app-shared, not surely
    // phase one, not a vendor chunk) stays in main, and so do the candidates that import it.
    const vendorPkg = (m: string) => isReact(m) || inVendor(m);
    const out = [...shared].filter((m) => ctx.getModuleInfo(m)!.importedIds.some((i) => !shared.has(i) && !surely.has(i) && !vendorPkg(i)));
    while (out.length) { const m = out.pop()!; if (shared.delete(m)) out.push(...ctx.getModuleInfo(m)!.importers.filter((i) => shared.has(i))); }
    return (graph = { vendor: inVendor, shared });
  };
  return [
    { name: (id: string, ctx: ModuleGraph) => (sets(ctx).vendor(id) ? 'vendor' : null), priority: 3 },
    { name: (id: string, ctx: ModuleGraph) => (sets(ctx).shared.has(id) || isReact(id) ? 'app-shared' : null), priority: 1, includeDependenciesRecursively: false },
  ];
}

/** W2 (0.135): fills `src/v2-engine/source/kind-bounds.ts` with the size of each content kind that is a thing
 *  (`content/kinds`; not an activity), by its name: the old page draws a placed thing no library def draws as a box that
 *  size (v2-engine/source/stream-scene.ts). Outside the build the table is empty. The kinds with their own shape
 *  (`looks.shape`) go in one data file beside the bundle (`KIND_LOOKS_URL`, not code: fetched once, the first time the
 *  page draws a world from the stream), which draws each such thing as its shape, in its state; in dev there is none.
 *  `KIND_STATE_URL`: a data file of each kind's state fields by name and number, which the page names a thing's fields by
 *  (world-state.ts), fetched with the looks. `KIND_PLANS` (#5508), and a plan's looks: the places that say it is a plan.
 *  `KIND_JOINS` (#7967): how many bodies may join a thing at once, by its links from bodies (Explore's gatherings).
 *  `KIND_COVER` (#8371): what a kind says it is as ground cover (its entry's `ground`), for the page's ground cover. */
/** #7925: an entry's stand points (where a body stands to use the thing): the camera shoots a thing from that side. #8653:
 *  and its grip: a hand takes a thing and puts it down by it (bridge.ts `gripAt`). */
const pagePoints = (points: Record<string, { role?: unknown }> | undefined) => {
  const out = Object.fromEntries(Object.entries(points ?? {}).filter(([, p]) => p?.role === 'stand' || p?.role === 'grip'));
  return Object.keys(out).length ? out : null;
};
export function kindBounds(): Plugin {
  const dir = fileURLToPath(new URL('../../content/kinds', import.meta.url));
  let build = false;
  return {
    name: 'souls-kind-bounds',
    configResolved(c) { build = c.command === 'build'; },
    transform(_code, id) {
      if (!id.endsWith('/src/v2-engine/source/kind-bounds.ts')) return null;
      const slots: Record<string, ReturnType<typeof bodySlotsOf>> = {}, plans: Record<string, PlanPlaces> = {};
      const out: Record<string, number[]> = {}, looks: Record<string, unknown> = {}, state: Record<string, Record<string, unknown[]>> = {}, joins: Record<string, number> = {};
      const cover: Record<string, { cover: string; palettes?: string[] }> = {};
      for (const family of readdirSync(dir)) for (const f of readdirSync(join(dir, family))) {
        if (!f.endsWith('.json')) continue;
        const file = join(dir, family, f), e = JSON.parse(readFileSync(file, 'utf8')) as { kind?: unknown; owner?: unknown; roles?: unknown; state?: unknown; links?: Record<string, { from?: unknown; most?: unknown }>; points?: Record<string, { role?: unknown }>; geometry?: { bounds_mm?: unknown }; looks?: { shape?: { shapes?: unknown }; table?: unknown } };
        this.addWatchFile(file);
        // #8371: what the kind is as ground cover (a thing or a place), as the world publishes it with the kind
        const g = (e as { ground?: { cover?: unknown; palettes?: unknown } }).ground;
        if (typeof e.kind === 'string' && (g?.cover === 'plants' || g?.cover === 'ground')) cover[e.kind] = { cover: g.cover, ...(Array.isArray(g.palettes) ? { palettes: g.palettes.map(String) } : {}) };
        if (typeof e.kind !== 'string' || e.owner !== 'thing') continue;
        // #7967: how many bodies may join the thing at once, by its links from bodies (a party's host and 12 guests)
        const together = Object.values(e.links ?? {}).reduce((n, l) => n + (l?.from === 'body' && typeof l.most === 'number' ? l.most : 0), 0);
        if (together > 1) joins[e.kind] = together;
        const places = bodySlotsOf(e);
        if (places.length) slots[e.kind] = places;
        // Roles also belong to physical things (a lectern); only geometry distinguishes them from activities here.
        if (!Array.isArray(e.geometry?.bounds_mm)) continue;
        out[e.kind] = e.geometry.bounds_mm as number[];
        const plan = planPlaces(e);
        if (plan) plans[e.kind] = plan;
        // #5766: a text field only where a face of its look shows it (a slide), for world-state.ts to hand its words on
        const shown = new Set(((e.looks?.shape as { faces?: { shows?: unknown }[] } | undefined)?.faces ?? []).map((x) => x?.shows));
        for (const [k, f] of Object.entries((e.state ?? {}) as Record<string, { n?: unknown; type?: unknown; default?: unknown; values?: unknown }>)) {
          if (typeof f?.n !== 'number' || (f.type !== 'bool' && f.type !== 'int' && f.type !== 'enum' && !(f.type === 'text' && shown.has(k)))) continue;
          const d = typeof f.default === 'boolean' ? Number(f.default) : typeof f.default === 'number' || typeof f.default === 'string' ? f.default : null;
          (state[e.kind] ??= {})[k] = [f.n, f.type, d, ...(Array.isArray(f.values) ? [f.values] : [])];
        }
        if (Array.isArray(e.looks?.shape?.shapes)) looks[e.kind] = { format: 'souls-entry/1', kind: e.kind, state: e.state ?? {}, ...(plan ? { slots: plan } : {}), ...(pagePoints(e.points) ? { points: pagePoints(e.points) } : {}), geometry: { bounds_mm: e.geometry.bounds_mm }, looks: { shape: e.looks.shape, ...(e.looks.table ? { table: e.looks.table } : {}) } };
      }
      const url = build ? `import.meta.ROLLUP_FILE_URL_${this.emitFile({ type: 'asset', name: 'kind-looks.json', source: JSON.stringify(looks) })}` : 'null';
      const stateUrl = build ? `import.meta.ROLLUP_FILE_URL_${this.emitFile({ type: 'asset', name: 'kind-state.json', source: JSON.stringify(state) })}` : 'null';
      return { code: `export const KIND_BOUNDS = ${JSON.stringify(out)};\nexport const KIND_PLANS = ${JSON.stringify(plans)};\nexport const KIND_LOOKS_URL = ${url};\nexport const KIND_STATE_URL = ${stateUrl};\nexport const KIND_SLOTS = ${JSON.stringify(slots)};\nexport const KIND_JOINS = ${JSON.stringify(joins)};\nexport const KIND_COVER = ${JSON.stringify(cover)};`, map: null };
    },
  };
}

// PERF-EDEN: with SIM_DEV_API set, a world page carries the live world's inline config (apps/server/src/inline-config.ts
// writes `window.__simConfig` into <head>; without it the page takes `eden` for an old-engine world and never mounts the
// entity layer). The page is read from Vite (dev) or dist (preview) and the remote /v1/config is inlined the same way.
function remoteInlineConfig(): Plugin {
  const remote = process.env.SIM_DEV_API?.replace(/\/+$/, '');
  const serve = (html: (url: string) => Promise<string | null>) => async (req: { url?: string; method?: string }, res: { setHeader(k: string, v: string): void; end(b: string): void }, next: () => void) => {
    const m = req.method === 'GET' ? /^\/w\/([^/?#]+)\/?(?:[?#].*)?$/.exec(req.url ?? '') : null;
    if (!remote || !m) return next();
    try {
      const r = await fetch(`${remote}/w/${m[1]}/v1/config`); const config = r.ok ? await r.json() : null;
      const page = await html(req.url!); if (page === null) return next();
      const json = JSON.stringify(config).replace(/</g, '\\u003c');
      const at = page.search(/<head[^>]*>/i), end = page.indexOf('>', at) + 1;
      res.setHeader('content-type', 'text/html; charset=utf-8'); res.end(at < 0 || !config ? page : page.slice(0, end) + `<script>window.__simConfig=${json}</script>` + page.slice(end));
    } catch { next(); }
  };
  return {
    name: 'souls-remote-inline-config',
    configureServer(server) { if (remote) server.middlewares.use(serve(async (url) => server.transformIndexHtml(url, readFileSync(resolvePath(server.config.root, 'index.html'), 'utf8')))); },
    configurePreviewServer(server) { if (remote) server.middlewares.use(serve(async () => { try { return readFileSync(resolvePath(server.config.root, server.config.build.outDir, 'index.html'), 'utf8'); } catch { return null; } })); },
  };
}

// `pnpm dev` (issue #395): Vite serves the page and hands the server's routes to the server on PORT (the server's own
// variable, default 4500; WEB_PORT moves Vite off :5173). Under a world's path (/w/toy/) everything but the page itself is
// the server's: /w/toy/v1/config, the socket. At the root: the API, and the Mars web assets the server serves from
// mars/viewer/dist/client (src/mars-static.ts), among them the people's character set under /modular.
// PERF-EDEN: `SIM_DEV_API=https://souls.game pnpm --filter @souls/web dev` points the same proxy at a deployed site, so a local
// build can be measured against a live world (as an anonymous visitor) without copying its data.
function devProxy() {
  // One RegExp key (a key starting with ^ is one) matching whole path segments: /history/… goes to the server, a page
  // /history-x stays with Vite.
  const roots = 'v1|__sim|skill\\.md|cards\\.md|mcp|healthz|modular|mars-assets|world-assets|engine|models|history|2020|browser|data/manifest\\.json';
  const remote = process.env.SIM_DEV_API?.replace(/\/+$/, '');
  if (remote) { const opts = { target: remote, changeOrigin: true, secure: true, ws: true }; return { '^/w/[^/]+/[^?]+': opts, [`^/(?:${roots})(?:[/?]|$)`]: opts, '^/ws(?:[/?]|$)': opts }; }
  const http = `http://127.0.0.1:${process.env.PORT ?? 4500}`;
  return { '^/w/[^/]+/[^?]+': { target: http, ws: true }, [`^/(?:${roots})(?:[/?]|$)`]: http, '^/ws(?:[/?]|$)': { target: http.replace(/^http/, 'ws'), ws: true } };
}

// #4986: the built code names its own files by where it was loaded from, not by the site's base path, so the same build
// runs from the origin (`<base>assets/`) or from a copy on the asset CDN (app-cdn.ts decides which the page's loader
// asks for). A chunk's imports are relative already; this makes the rest follow: a file named from code (a JSON, an
// image, a preloaded chunk or style of a lazy import) or from a style sheet is resolved beside the file that names it.
// index.html keeps the base path (the loader rewrites what it asks for), and so does a worker's file named from code:
// a worker cannot be started from another origin, the loader's `Worker` wrapper (phased-entry.ts) maps it by file name
// whatever its path, and the site's path costs the page's first chunks no bytes.
const WORKER_FILE = /(?:^|[./-])worker-[A-Za-z0-9_-]{8}\.js$/;
function builtUrl(filename: string, { hostType }: { hostType: 'js' | 'css' | 'html' }) {
  return hostType === 'html' || (hostType === 'js' && WORKER_FILE.test(filename)) ? undefined : { relative: true };
}

export default defineConfig({
  experimental: { renderBuiltUrl: builtUrl },
  plugins: [snapshotPrefetch(), cdnPreconnect(), pwa(), phasedEntry(), checkChunks(), changelogPage(), docsSite(), react(), remoteInlineConfig(), kindBounds()],
  define: { __BUILD__: JSON.stringify(process.env.BUILD_ID ?? 'dev'), __SIM_ARRIVAL_ENABLED__: process.env.SIM_ARRIVAL_UI_ENABLED==='1', __SIM_CHAT_APP_DOOR__: chatAppDoorOn(process.env),   // #6424: on since #6242 passed; SIM_CHAT_APP_DOOR=0 turns it off
    __SIM_GOATCOUNTER__: JSON.stringify(process.env.SIM_GOATCOUNTER ?? 'simeden'),
    __SIM_ASSETS_CDN_ENABLED__: process.env.SIM_ASSETS_CDN_ENABLED==='1',
    __SIM_V2_REPLICA_SERVED__: !process.env.V2_REPLICA_PKG,   // #4177: the replica is the front door's (replica-served.ts)
    // CDN4: god uploads via the pull-through Worker on cdn.soul.game/w/* (default on; needs the CDN switch above)
    __SIM_GOD_UPLOADS_CDN__: process.env.SIM_GOD_UPLOADS_CDN!=='0',
    __SIM_ASSETS_CDN_ORIGIN__: JSON.stringify(process.env.SIM_ASSETS_CDN_ORIGIN ?? 'https://cdn.soul.game') },
  // #4153: the v2 stream reader's worker (src/v2-engine/source, copied from v2/web/src/source by X1) imports `replica` (the new engine's WASM)
  // and `cborg` (ours). #4177: the default build loads the replica the front door serves for a world routed to v2
  // (replica-served.ts), so no Rust build is needed and its bytes match the deployed v2; V2_REPLICA_PKG bundles a package.
  resolve: { alias: [
    { find: /^replica$/, replacement: process.env.V2_REPLICA_PKG ? resolvePath(process.env.V2_REPLICA_PKG, 'replica.js') : fileURLToPath(new URL('./src/v2-engine/replica-served.ts', import.meta.url)) },
    { find: /^cborg$/, replacement: fileURLToPath(new URL('./node_modules/cborg/cborg.js', import.meta.url)) },
  ] },
  server: { port: Number(process.env.WEB_PORT ?? 5173), proxy: devProxy() },
  preview: { port: Number(process.env.WEB_PORT ?? 5173), proxy: devProxy() },   // PERF-EDEN: `vite preview` serves a production build through the same proxy (SIM_DEV_API: a live world)
  // W1: standalone world-free studio, served by /god/workbench.
  // chunkSizeWarningLimit (kB, lane BUDGET 2026-10-22): just above the largest legitimate chunk, core-kit (1,491 kB raw /
  // 221 kB gzip on 3.62: the shared three.js + catalogue kit every world loads), so any chunk past it warns at build time.
  // The hard limit is the release gate's V3-bundle step (tools/test-harness/bundle-budget): +10% per chunk or total fails.
  build: { manifest: true, chunkSizeWarningLimit: 1600, rollupOptions: { input: { main: 'index.html', workbench: 'workbench.html', contextView: 'context-view.html', changelog: 'changelog.html', pairing: 'pair.html', early: 'src/early-entry.ts' },
    output: { codeSplitting: { groups: vendorGroups() } } } },
});
