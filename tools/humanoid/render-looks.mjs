#!/usr/bin/env node
// Render many core/humanoid@2 looks from chosen angles and poses on the CPU (apps/web/src/humanoid/portrait.ts), one PNG
// per look per view, and optionally a labelled contact sheet (one row per look) with ImageMagick `montage`.
//
//   node tools/humanoid/render-looks.mjs --seeded 12 --sheet --out .local/looks/t0
//   node tools/humanoid/render-looks.mjs looks.json --views full,full34 --clip Sitting_Idle_Loop --time 1 --sheet --out .local/looks/sit
//
// Input: a JSON file, or a folder of them, each holding [{label, look, ref?}]; `ref` is an image path (relative to its JSON
// file) shown as the row's first column. `--seeded N` renders appearanceFromSeed(1..N) instead (with `--seed-base B`, B+1..B+N).
// Views (comma list, default face,face34,full,full34): face | full | side, a suffix 34 for three-quarter (yaw 35°), or
// @<degrees> for any yaw (face@-60). --clip/--time pose the body (default Idle at 0.01 s), --size is the tile (default 384).
import {readFileSync, writeFileSync, mkdirSync, readdirSync, statSync, existsSync} from 'node:fs';
import {join, dirname, resolve, basename} from 'node:path';
import {parseArgs} from 'node:util';
import {spawnSync} from 'node:child_process';

const ROOT = new URL('../../', import.meta.url).pathname, M = ROOT + 'mars/viewer/';
{
  const {registerHooks, createRequire} = await import('node:module');
  const esbuild = createRequire(ROOT + 'apps/web/package.json')('esbuild');
  registerHooks({load(url, ctx, next) {
    if (url.startsWith('file://' + ROOT) && url.endsWith('.ts') && !url.includes('/node_modules/')) return {format: 'module', source: esbuild.transformSync(readFileSync(new URL(url), 'utf8'), {loader: 'ts', format: 'esm'}).code, shortCircuit: true};
    return next(url, ctx);
  }});
}

const {values: o, positionals} = parseArgs({allowPositionals: true, options: {
  out: {type: 'string', default: '.local/looks/render'}, views: {type: 'string', default: 'face,face34,full,full34'},
  clip: {type: 'string'}, time: {type: 'string'}, size: {type: 'string', default: '384'}, sheet: {type: 'boolean', default: false},
  seeded: {type: 'string'}, 'seed-base': {type: 'string', default: '0'}, help: {type: 'boolean', short: 'h'},
}});
if (o.help || (!o.seeded && !positionals.length)) { console.log(readFileSync(new URL(import.meta.url), 'utf8').split('\n').slice(1, 11).map(l => l.replace(/^\/\/ ?/, '')).join('\n')); process.exit(o.help ? 0 : 2); }

const VIEW = /^(face|full|side)(34|@(-?\d+(?:\.\d+)?))?$/;
const views = o.views.split(',').map(v => v.trim()).filter(Boolean).map(name => {
  const m = VIEW.exec(name); if (!m) throw Error(`render-looks: unknown view ${name} (face|full|side, then 34 or @<deg>)`);
  return {name, view: m[1] === 'face' ? 'portrait' : m[1], yaw: m[2] === '34' ? 35 : m[3] ? Number(m[3]) : 0};
});
const size = Number(o.size), pose = {clip: o.clip, time: o.time === undefined ? undefined : Number(o.time)};

const L = {...await import(ROOT + 'apps/web/src/humanoid/look.ts'), ...await import(ROOT + 'apps/web/src/humanoid/look-seeded.ts')};
let entries = [];
if (o.seeded) { const base = Number(o['seed-base']); entries = Array.from({length: Number(o.seeded)}, (_, i) => ({label: `seed ${base + i + 1}`, look: L.appearanceFromSeed(base + i + 1)})); }
for (const p of positionals) {
  const files = statSync(p).isDirectory() ? readdirSync(p).filter(f => f.endsWith('.json')).sort().map(f => join(p, f)) : [p];
  for (const f of files) for (const e of JSON.parse(readFileSync(f, 'utf8'))) entries.push({...e, ref: e.ref ? resolve(dirname(f), e.ref) : undefined});
}

const {createRequire} = await import('node:module'); // three as the web app resolves it (the kit test's copy)
const {GLTFLoader} = await import(createRequire(ROOT + 'apps/web/package.json').resolve('three/addons/loaders/GLTFLoader.js'));
const {HumanoidKit} = await import(ROOT + 'apps/web/src/humanoid/compose.ts');
const {humanoidPortraitPNG} = await import(ROOT + 'apps/web/src/humanoid/portrait.ts');
const kit = new HumanoidKit(new GLTFLoader(), '/modular/humanoid/', async url => { const b = readFileSync(M + 'public' + url); return b.buffer.slice(b.byteOffset, b.byteOffset + b.byteLength); });

const out = resolve(o.out); mkdirSync(out, {recursive: true});
const slug = s => String(s).replace(/[^\w.-]+/g, '-').replace(/^-+|-+$/g, '') || 'look';
const t0 = performance.now(), rows = [];
for (const [i, e] of entries.entries()) {
  const id = `${String(i + 1).padStart(3, '0')}-${slug(e.label)}`, tiles = [];
  for (const v of views) {
    const file = join(out, `${id}.${v.name}.png`);
    writeFileSync(file, await humanoidPortraitPNG(kit, e.look, size, v.view, '', {...pose, yaw: v.yaw}));
    tiles.push(file);
  }
  rows.push({label: e.label ?? id, ref: e.ref, tiles});
}
const ms = performance.now() - t0;
console.log(`render-looks: ${entries.length} looks × ${views.length} views (${views.map(v => v.name).join(',')}) at ${size}px${pose.clip ? `, ${pose.clip}@${pose.time ?? 0.01}s` : ''} in ${(ms / 1000).toFixed(1)} s (${(ms / Math.max(1, entries.length * views.length)).toFixed(0)} ms/render) -> ${out}`);

if (o.sheet) {
  const hasRef = rows.some(r => r.ref), cols = views.length + (hasRef ? 1 : 0), sheet = join(out, 'sheet.png');
  const which = spawnSync('montage', ['-version'], {encoding: 'utf8'});
  if (which.error || which.status !== 0) console.log('render-looks: no ImageMagick `montage` on PATH; skipped the sheet (the tiles are in the out folder)');
  else {
    // a font file by path: ImageMagick's font names need a configured type map, which many installs lack
    const font = ['/System/Library/Fonts/Supplemental/Arial.ttf', '/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf', '/usr/share/fonts/dejavu/DejaVuSans.ttf'].find(f => existsSync(f));
    const args = [...(font ? ['-font', font] : []), '-pointsize', String(Math.max(11, Math.round(size / 26))), '-background', '#f4f2ee', '-geometry', `${size}x${size}+4+4`, '-tile', `${cols}x`];
    for (const r of rows) {
      if (hasRef) args.push('-label', `${r.label} · ref`, r.ref && existsSync(r.ref) ? r.ref : 'xc:#dddddd');
      r.tiles.forEach((t, k) => args.push('-label', k === 0 && !hasRef ? `${r.label} · ${views[k].name}` : views[k].name, t));
    }
    args.push('-depth', '8', sheet);
    const run = spawnSync('montage', args, {encoding: 'utf8'});
    if (run.status !== 0) throw Error('render-looks: montage failed: ' + run.stderr);
    console.log(`render-looks: sheet ${basename(sheet)} (${rows.length} rows × ${cols} columns) -> ${sheet}`);
  }
}
