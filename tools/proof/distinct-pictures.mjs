#!/usr/bin/env node
// How many distinct pictures a page film really has. A headless page drawn in software (SwiftShader) can draw far fewer
// pictures than its film's frame rate, and the recorder repeats the last one: motion judged from such a film reads as
// held poses that switch in one frame. Count before judging motion; under 15 a second a film cannot show whether a
// sit, a rise, a climb or a gesture is smooth.
//
// The film is read by ffmpeg at 25 frames a second, scaled to 640x480 grey. A new picture is a frame in which at least
// 20 pixels moved by more than 4 levels from the frame before. Every second of the film that has at least one new
// picture is a moving second; a film whose picture does not change (a page waiting on a setup review) has none there.
//
// usage: node tools/proof/distinct-pictures.mjs FILM [FROM_S TO_S]   (needs ffmpeg)
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';

export const ENOUGH = 15;
const FPS = 25, W = 640, H = 480, LEVELS = 4, PIXELS = 20;

const quantile = (sorted, q) => sorted.length ? sorted[Math.min(sorted.length - 1, Math.floor(q * (sorted.length - 1) + 0.5))] : null;
const round = (v, d = 2) => v === null ? null : Math.round(v * 10 ** d) / 10 ** d;

/** A counter fed one 8-bit grey frame at a time, sampled `fps` times a second → {push(frame), result(): {times, frames}}. */
export function pictureCounter({ fps = FPS, levels = LEVELS, pixels = PIXELS } = {}) {
  const times = []; let previous = null, index = 0;
  return {
    push(frame) {
      if (previous) {
        let moved = 0;
        for (let i = 0; i < frame.length && moved < pixels; i++) { const d = frame[i] - previous[i]; if (d > levels || d < -levels) moved++; }
        if (moved >= pixels) times.push(index / fps);
      }
      previous = Buffer.from(frame); index++;
    },
    result: () => ({ times, frames: index }),
  };
}

/** The count over the film (or the window from..to s): pictures, a second, gaps, and the moving seconds' median. */
export function summarize({ times, frames }, { from = null, to = null, fps = FPS } = {}) {
  const film = frames / fps, lo = from ?? 0, hi = to ?? film, span = Math.max(0, hi - lo);
  const inside = times.filter(t => t >= lo && t <= hi), gaps = inside.slice(1).map((t, i) => t - inside[i]).sort((a, b) => a - b);
  const perSecondOf = new Map(); for (const t of inside) { const s = Math.floor(t); perSecondOf.set(s, (perSecondOf.get(s) ?? 0) + 1); }
  const moving = [...perSecondOf.values()].sort((a, b) => a - b);
  const perSecond = span ? inside.length / span : 0, movingPerSecond = quantile(moving, 0.5) ?? 0;
  return { filmSeconds: round(film), from: lo, to: round(hi), pictures: inside.length, perSecond: round(perSecond, 1),
    movingSeconds: moving.length, movingPerSecond, gaps: { median: round(quantile(gaps, 0.5)), p90: round(quantile(gaps, 0.9)), longest: round(gaps.at(-1) ?? null) },
    enough: movingPerSecond >= ENOUGH, times: inside };
}

/** Read `film` with ffmpeg and count its distinct pictures (see the file's head). → summarize()'s record. */
export async function distinctPictures(film, { from = null, to = null, ffmpeg = 'ffmpeg', timeoutMs = 600000 } = {}) {
  const size = W * H;
  const child = spawn(ffmpeg, ['-v', 'error', '-i', film, '-vf', `fps=${FPS},scale=${W}:${H},format=gray`, '-f', 'rawvideo', '-'], { stdio: ['ignore', 'pipe', 'pipe'] });
  const timer = setTimeout(() => child.kill('SIGKILL'), timeoutMs);
  let errors = ''; child.stderr.on('data', d => { errors += d; });
  const exited = new Promise((resolve, reject) => { child.once('error', reject); child.once('close', code => resolve(code)); });
  async function* frames() {
    let pending = Buffer.alloc(0);
    for await (const chunk of child.stdout) {
      pending = pending.length ? Buffer.concat([pending, chunk]) : chunk;
      while (pending.length >= size) { yield pending.subarray(0, size); pending = pending.subarray(size); }
    }
  }
  const counter = pictureCounter();
  try {
    for await (const frame of frames()) counter.push(frame);
    const code = await exited;
    if (code !== 0) throw Error(`distinct-pictures: ffmpeg exited ${code}: ${errors.trim().split('\n').at(-1) ?? ''}`);
  } finally { clearTimeout(timer); }
  return summarize(counter.result(), { from, to });
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [film, from, to] = process.argv.slice(2);
  if (!film) { console.error('usage: node tools/proof/distinct-pictures.mjs FILM [FROM_S TO_S]'); process.exit(2); }
  const r = await distinctPictures(film, to !== undefined ? { from: Number(from), to: Number(to) } : {});
  console.log(`${r.pictures} distinct pictures in ${(r.to - r.from).toFixed(1)} s = ${r.perSecond} a second; median ${r.movingPerSecond} a second over the ${r.movingSeconds} seconds in which the picture moved`);
  if (r.pictures > 1) console.log(`gap between pictures: median ${r.gaps.median} s, 90th percentile ${r.gaps.p90} s, longest ${r.gaps.longest} s`);
  console.log('new picture at (s): ' + r.times.slice(0, 400).map(t => t.toFixed(2)).join(' '));
  console.log(r.enough ? 'ENOUGH to judge motion' : `NOT ENOUGH to judge motion (under ${ENOUGH} a second while the picture moves): do not call a pop from this film`);
}
