#!/usr/bin/env node
// montage.mjs — joins chosen scenes' side-by-side clips from a reel run (run.mjs) into one file, in the order given,
// each scaled into the same frame (landscape and portrait pairs alike, centred on a dark ground).
//
//   node tools/camera-reel/montage.mjs --run <run folder> [--scenes <id>,<id>… | --all] [--out <file.mp4>]
//        [--size 1920x720]
//
// Default out: <run>/montage.mp4. Each scene's left-to-right order is its scene.json `side.order`; the montage's own
// sidecar (<out>.json) lists the scenes, their order and where each starts.
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { isMain } from '../lib/is-main.mjs';
import { montageArgs } from './reel.mjs';
import { sidecar } from '../recording-meta/meta.mjs';

export function montage({ run, scenes = null, out = null, size = '1920x720' }) {
  run = resolve(run);
  const report = JSON.parse(readFileSync(join(run, 'report.json'), 'utf8'));
  const ids = scenes ?? report.scenes.filter((s) => s.side).map((s) => s.id);
  const parts = ids.map((id) => {
    const s = JSON.parse(readFileSync(join(run, id, 'scene.json'), 'utf8'));
    if (!s.side || !existsSync(join(run, id, s.side.file))) throw Error(`${id} has no side-by-side clip in this run`);
    return { id, file: join(run, id, s.side.file), order: s.side.order, seconds: s.align.lengthS, world: s.world };
  });
  if (!parts.length) throw Error('no scenes to join');
  const [width, height] = size.split('x').map(Number);
  out = resolve(out ?? join(run, 'montage.mp4'));
  execFileSync('ffmpeg', montageArgs(parts.map((p) => p.file), out, { width, height }), { stdio: ['ignore', 'ignore', 'pipe'] });
  let at = 0;
  const meta = { size, scenes: parts.map((p) => { const r = { id: p.id, order: p.order, startsAtS: +at.toFixed(2) }; at += p.seconds; return r; }) };
  writeFileSync(`${out}.json`, JSON.stringify(meta, null, 1));
  // the shared description (#5779): staged scenes joined; the world template when they share one
  const worlds = [...new Set(parts.map((p) => p.world))];
  sidecar(out, { tool: 'camera-reel/montage', kind: 'staged', world: worlds.length === 1 ? { template: worlds[0] } : undefined, camera: { mode: 'montage', scenes: parts.map((p) => p.id) } });
  return { out, ...meta };
}

if (isMain(import.meta.url)) {
  const a = process.argv.slice(2), opt = (k) => { const i = a.indexOf(`--${k}`); return i >= 0 ? a[i + 1] : null; };
  if (!opt('run')) { console.error('montage.mjs --run <run folder> [--scenes a,b | --all] [--out file.mp4] [--size 1920x720]'); process.exit(2); }
  const r = montage({ run: opt('run'), scenes: opt('scenes')?.split(',') ?? null, out: opt('out'), size: opt('size') ?? '1920x720' });
  console.log(`${r.out}  ${r.scenes.length} scenes`);
}
