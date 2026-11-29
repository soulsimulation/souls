#!/usr/bin/env node
// sheet.mjs — contact sheets of one filmed scene (run.mjs): one frame a second of each variant's aligned take, or a
// dense strip, ten frames a second, of a stretch of it. Every variant's sheet covers the same world ticks.
//
//   node tools/camera-reel/sheet.mjs --run <run folder> --scene <id> [--dense <from>-<to>] [--blind] [--out <folder>]
//
// --dense 12-15  ten frames a second from 12 s to 15 s of the aligned takes, instead of one a second over all of it.
// --blind        the variants are shuffled and named A, B, C…; which is which is written to a separate key file
//                (key.json) beside the sheets, never in their names.
//
// Default out: <run>/<scene>/sheets/. Writes <variant or letter>.<1fps|10fps-from-to>.png and sheets.json. Each frame
// carries its label (the variant's name, or its letter when blind) and its scene time: the takes are recorded raw.
import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { randomInt } from 'node:crypto';
import { join, resolve } from 'node:path';
import { isMain } from '../lib/is-main.mjs';
import { renderLabels } from './labels.mjs';
import { sheetArgs } from './reel.mjs';

/** Fisher–Yates with the system's randomness (this is a blind for a reviewer, not part of a world). */
export function shuffled(list) {
  const a = [...list];
  for (let i = a.length - 1; i > 0; i--) { const j = randomInt(i + 1); [a[i], a[j]] = [a[j], a[i]]; }
  return a;
}

/** `12-15` → {from: 12, to: 15} */
export function parseRange(text) {
  const m = /^(\d+(?:\.\d+)?)-(\d+(?:\.\d+)?)$/.exec(String(text ?? ''));
  if (!m || !(Number(m[2]) > Number(m[1]))) throw Error(`--dense: <from>-<to> seconds, as 12-15, not ${text}`);
  return { from: Number(m[1]), to: Number(m[2]) };
}

export async function sheets({ run, scene, dense = null, blind = false, out = null }) {
  const dir = join(resolve(run), scene), s = JSON.parse(readFileSync(join(dir, 'scene.json'), 'utf8'));
  if (!s.side) throw Error(`${scene} was not filmed in this run (${s.reason ?? s.cutError ?? 'no side-by-side clip'})`);
  out = resolve(out ?? join(dir, 'sheets'));
  mkdirSync(out, { recursive: true });
  const range = dense ? parseRange(dense) : { from: 0, to: s.align.lengthS };
  const fps = dense ? 10 : 1, frames = Math.ceil((range.to - range.from) * fps);
  const cols = dense || s.shape === 'portrait' ? 10 : 6;
  const order = blind ? shuffled(s.side.order) : s.side.order;
  const label = (i) => (blind ? String.fromCharCode(65 + i) : order[i]);
  const tag = dense ? `10fps-${range.from}-${range.to}` : '1fps';
  // the takes are raw: each frame gets its label (the variant, or its letter when blind) and its scene time here
  const labels = await renderLabels(order.map((_, i) => label(i)), mkdirSync(join(out, '.labels'), { recursive: true }) ?? join(out, '.labels'));
  const made = order.map((name, i) => {
    const file = join(out, `${label(i)}.${tag}.png`);
    execFileSync('ffmpeg', sheetArgs(join(dir, 'aligned', `${name}.mp4`), file, { fps, from: range.from, to: range.to, cols, cellW: dense ? 192 : 256, frames, chip: labels.chips[i], glyphs: labels.glyphs }), { stdio: ['ignore', 'ignore', 'pipe'] });
    return { label: label(i), file };
  });
  const meta = { scene, fps, from: range.from, to: range.to, startTick: s.align.startTick, sheets: made.map((m) => m.file.slice(out.length + 1)), blind };
  writeFileSync(join(out, `sheets.${tag}.json`), JSON.stringify(meta, null, 1));
  if (blind) writeFileSync(join(out, `key.${tag}.json`), JSON.stringify(Object.fromEntries(order.map((name, i) => [label(i), name])), null, 1));
  return { out, ...meta };
}

if (isMain(import.meta.url)) {
  const a = process.argv.slice(2), opt = (k) => { const i = a.indexOf(`--${k}`); return i >= 0 ? a[i + 1] : null; };
  if (!opt('run') || !opt('scene')) { console.error('sheet.mjs --run <run folder> --scene <id> [--dense from-to] [--blind] [--out folder]'); process.exit(2); }
  const r = await sheets({ run: opt('run'), scene: opt('scene'), dense: opt('dense'), blind: a.includes('--blind'), out: opt('out') });
  console.log(`${r.out}: ${r.sheets.join(', ')}${r.blind ? ' (key in key.*.json)' : ''}`);
}
