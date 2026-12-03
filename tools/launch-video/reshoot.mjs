#!/usr/bin/env node
// reshoot.mjs — film a staged recording's moment again with another camera (#5780): another move or subject, portrait
// or square, another lens, another speed. The world is the same; only the camera differs.
//
//   node tools/launch-video/reshoot.mjs --recording <id | scene dir> --from <s> --to <s> [--camera plan|follow|<move>[,<move>…]]
//        [--subject <soul>] [--aspect 16:9|9:16|1:1] [--lens <mm>] [--framing wide|medium|close] [--speed 1|2|4|8]
//        [--short 720] [--out <file.mp4>] [--root .local/launch-video]
//
// <id> is a scene's name as scene.mjs recorded it (<root>/<id>/: run.json, the world's folder, the take), with the world
// kept up (`scene.mjs <scene> --keep`): the page replays the world's history, so the world must serve it. --from and --to
// are seconds into the scene's take. The rest passes through to what exists, unchanged:
//   --camera   `plan` (default: the planner's best move), a planner move or several (track, lead, chase, orbit, crane-up,
//              crane-down, push-in, pull-out, pan; packages/camera/src/moves.ts), or `follow` (its tracking moves,
//              track and lead, as scene.mjs --span follows a body);
//   --subject  a scene Soul's id (default: whoever travels furthest, shoot.mjs `auto`);
//   --aspect   the frame and the planner's aspect; --short its short side in pixels (default 720: 1280x720, 720x1280, 720x720);
//   --lens     a 35 mm-equivalent focal length: the vertical field of view 2·atan(12/mm) for every framing, the framing's
//              size in frame kept (the planner's `fov`; default each framing's own);
//   --speed    the page's own ×1, ×2, ×4, ×8 (capture.mjs).
// shoot.mjs plans the move from the world's folder, capture.mjs films the range on the page (GPU, uncut), with the page's
// camera log (`?camera-log=1`: every drawn frame's tick, eye and each Soul's place and head on screen). Then two checks:
//   same world: each Soul's drawn place at three sampled ticks matches every earlier render of the recording that kept a
//              log (the scene's planned take, earlier re-shoots) within 1 cm, where their ranges overlap;
//   framing:    the subject's head is never off the frame 3 s or more, the eye never under the ground, and the eye's path
//              never meets anything drawn (the page's `blocked`; the planner already refuses moves into or through solids).
// Written beside the clip: <clip>.meta.json (tools/recording-meta: the recording's id, its world ticks, the camera's
// settings), <clip>.camera-log.json, <clip>.shot.json and <clip>.reshoot.json (the checks). Exits 1 when a check fails.
// Default clip: <root>/<id>/reshoots/<from>-<to>s-<aspect>-<camera>[-<lens>mm][-x<speed>].mp4. Never commit them.
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { basename, dirname, join, resolve } from 'node:path';
import { isMain } from '../lib/is-main.mjs';
import { REPO_ROOT } from '../lib/paths.mjs';
import { capture } from './capture.mjs';

export const ASPECTS = { '16:9': [16, 9], '9:16': [9, 16], '1:1': [1, 1] };
export const MOVES = ['track', 'lead', 'chase', 'orbit', 'crane-up', 'crane-down', 'push-in', 'pull-out', 'pan'];
export const FRAMINGS = ['wide', 'medium', 'close'];
/** The two checks' limits: a Soul's place between renders (m), and the longest the subject may be off the frame (s). */
export const SAME_WORLD_M = 0.01, OFF_FRAME_S = 3;
/** One world tick, seconds (shoot.mjs TICK_US). The planner and the ground load when a re-shoot runs, not with these helpers. */
const TICK_S = 0.05;

/** A 35 mm-equivalent focal length → the vertical field of view in degrees (a 24 mm-tall frame). */
export const lensFov = (mm) => +((2 * Math.atan(12 / mm) * 180) / Math.PI).toFixed(3);

/** An aspect's frame with `short` pixels on its short side → [width, height] (even numbers, for the encoder). */
export function sizeOf(aspect, short = 720) {
  const [a, b] = ASPECTS[aspect], even = (x) => 2 * Math.round(x / 2);
  return a >= b ? [even((short * a) / b), short] : [short, even((short * b) / a)];
}

/** The command's words → its settings, or throws with what is wrong. */
export function settingsOf(args) {
  const s = { recording: args.recording, from: Number(args.from), to: Number(args.to), camera: args.camera ?? 'plan', subject: args.subject ?? null,
    aspect: args.aspect ?? '16:9', lens: args.lens == null ? null : Number(args.lens), framing: args.framing ?? null, speed: Number(args.speed ?? 1), short: Number(args.short ?? 720) };
  const errs = [];
  if (!s.recording) errs.push('--recording: a staged recording\'s id or folder');
  if (!(Number.isFinite(s.from) && s.from >= 0 && Number.isFinite(s.to) && s.to > s.from)) errs.push('--from, --to: seconds into the take, from before to');
  const moves = s.camera.split(',');
  if (!(s.camera === 'plan' || s.camera === 'follow' || moves.every((m) => MOVES.includes(m)))) errs.push(`--camera: plan, follow or moves of ${MOVES.join(', ')}`);
  if (!ASPECTS[s.aspect]) errs.push(`--aspect: ${Object.keys(ASPECTS).join(', ')}`);
  if (s.lens !== null && !(s.lens >= 10 && s.lens <= 300)) errs.push('--lens: millimetres, 10 to 300');
  if (s.framing !== null && !FRAMINGS.includes(s.framing)) errs.push(`--framing: ${FRAMINGS.join(', ')}`);
  if (![1, 2, 4, 8].includes(s.speed)) errs.push('--speed: 1, 2, 4 or 8');
  if (!(Number.isInteger(s.short) && s.short >= 240)) errs.push('--short: pixels, at least 240');
  if (errs.length) throw Error(errs.join('; '));
  return s;
}

/** The planner's moves for a camera setting (undefined: all of them). */
export const movesOf = (camera) => (camera === 'plan' ? undefined : camera === 'follow' ? ['track', 'lead'] : camera.split(','));

/** A staged recording's id or folder → {dir, id, run}. Its take's start and length come from run.json. */
export function recordingOf(ref, root = join(REPO_ROOT, '.local/launch-video')) {
  const dir = existsSync(join(resolve(ref), 'run.json')) ? resolve(ref) : resolve(root, ref);
  if (!existsSync(join(dir, 'run.json'))) throw Error(`no staged recording ${ref} (looked for ${join(dir, 'run.json')})`);
  const run = JSON.parse(readFileSync(join(dir, 'run.json'), 'utf8'));
  if (!run.take?.startedAtMs || !(run.take.seconds > 0)) throw Error(`${ref}: its run.json has no take (a scene recorded before 0.135 P3a)`);
  return { dir, id: run.scene?.name ?? basename(dir), run };
}

/** Seconds into the take → world µs, inside the take. */
export function spanOf(run, from, to) {
  if (to > run.take.seconds + 1e-6) throw Error(`--to ${to}: the take is ${run.take.seconds} s long`);
  const start = run.take.startedAtMs * 1000;
  return { fromUs: start + Math.round(from * 1e6), toUs: start + Math.round(to * 1e6) };
}

/** A body id in any of its forms (`<hex>-<n>`, the planner's `<hex>.<n>`, the stream's `<hex>:<n>`, the page's camera
 *  log's `v2_<hex>_<n>`) → one form. */
export const bodyKey = (id) => String(id).replace(/^v2_/, '').replace(/[._:-](\d+)$/, '-$1');

/** The re-shoot's own fields for its metadata (the take's ticks and wall times are capture.mjs's). */
export function metaOf(rec, s, shot) {
  return { kind: 'staged', recording: { id: rec.id }, world: rec.run.scene?.world?.template ? { template: basename(rec.run.scene.world.template, '.json') } : undefined,
    camera: { asked: s.camera, subject: s.subject ?? undefined, aspect: s.aspect, lens: s.lens ?? undefined, fov: s.lens ? lensFov(s.lens) : undefined, framing: s.framing ?? undefined, take: { from: s.from, to: s.to }, score: shot.score } };
}

/** The page's camera log (`camera-reel-log/1`) → frames: {t, tick, eye, blocked, souls: {<body>: {p, head: [x, y, d]}}}. */
export function framesOf(log) {
  if (!log?.rows) return [];
  const F = log.frame, S = log.subject, f = (k) => F.indexOf(k), sf = (k) => S.indexOf(k), out = [];
  for (const r of log.rows) {
    const souls = {}, n = r[f('n')];
    for (let i = 0; i < n; i++) {
      const b = r.slice(F.length + i * S.length, F.length + (i + 1) * S.length), id = log.bodies?.[b[sf('id')]];
      if (id != null) souls[bodyKey(id)] = { p: [b[sf('px')], b[sf('py')], b[sf('pz')]], head: [b[sf('hx')], b[sf('hy')], b[sf('hd')]] };
    }
    out.push({ t: r[f('t')], tick: r[f('tick')], eye: [r[f('ex')], r[f('ey')], r[f('ez')]], blocked: r[f('blocked')], souls });
  }
  return out;
}

/** Each Soul's drawn place at `tick`, between the two drawn frames either side of it (the frames' own order). */
export function placesAt(frames, tick) {
  const out = {};
  for (let i = 1; i < frames.length; i++) {
    const a = frames[i - 1], b = frames[i];
    // a seek between them is not a span; up to 4 ticks (0.2 s of the world) is: a ×2 take advances about 0.7 tick a
    // frame and a 66 ms frame 2.7 (farm run 10's 1:1 ×2 lost its middle tick to that under a 1-tick limit)
    if (!(a.tick <= tick && tick <= b.tick && b.tick - a.tick < 4)) continue;
    const u = b.tick === a.tick ? 0 : (tick - a.tick) / (b.tick - a.tick);
    for (const id of Object.keys(a.souls)) if (b.souls[id] && !out[id]) out[id] = a.souls[id].p.map((x, k) => x + (b.souls[id].p[k] - x) * u);
  }
  return out;
}

/** Same world (R2): each Soul's place at three ticks of the ranges' overlap, in two renders. → {ticks, rows, maxM, pass} */
export function sameWorld(a, b, rangeA, rangeB) {
  const lo = Math.max(rangeA[0], rangeB[0]), hi = Math.min(rangeA[1], rangeB[1]);
  if (!(hi > lo)) return { ticks: [], rows: [], maxM: null, pass: null, why: 'the renders\' ranges do not overlap' };
  const ticks = [0.25, 0.5, 0.75].map((q) => +(lo + (hi - lo) * q).toFixed(2)), rows = [];
  for (const tick of ticks) {
    const pa = placesAt(a, tick), pb = placesAt(b, tick);
    for (const id of Object.keys(pa)) if (pb[id]) rows.push({ tick, body: id, m: +Math.hypot(...pa[id].map((x, k) => x - pb[id][k])).toFixed(4) });
  }
  const sampled = new Set(rows.map((r) => r.tick)).size, maxM = rows.length ? Math.max(...rows.map((r) => r.m)) : null;
  return { ticks, rows, maxM, pass: sampled === 3 && maxM <= SAME_WORLD_M, ...(sampled < 3 ? { why: `Souls drawn in both at ${sampled} of the 3 ticks` } : {}) };
}

/** Framing (R4) over a render's frames in its range: the subject's longest time off the frame (its head's centre outside
 *  the frame or behind the eye), the eye under the ground, the eye's path through something drawn. */
export function framing(frames, subject, range, ground = () => -Infinity) {
  let off = 0, longest = 0, start = null, under = 0, blocked = 0, seen = 0;
  for (const fr of frames) {
    if (fr.tick < range[0] || fr.tick > range[1]) continue;
    seen++;
    const h = fr.souls[subject]?.head, out = !h || !(h[2] > 0 && Math.abs(h[0]) <= 1 && Math.abs(h[1]) <= 1);
    if (out) { start ??= fr.tick; off++; longest = Math.max(longest, (fr.tick - start) * TICK_S); } else start = null;
    if (fr.eye[1] < ground(fr.eye[0], fr.eye[2])) under++;
    if (fr.blocked === 1) blocked++;
  }
  return { frames: seen, offFrames: off, longestOffS: +longest.toFixed(2), underGround: under, blocked, pass: seen > 0 && longest < OFF_FRAME_S && under === 0 && blocked === 0 };
}

/** Earlier renders of a recording that kept a log: the scene's take and its re-shoots. → [{name, log, range}] */
export function earlierRenders(dir, except) {
  const out = [], add = (file) => {
    if (resolve(file) === resolve(except) || !existsSync(`${file}.camera-log.json`) || !existsSync(`${file}.meta.json`)) return;
    const w = JSON.parse(readFileSync(`${file}.meta.json`, 'utf8')).worldTime;
    if (w?.unit === 'tick') out.push({ name: basename(file), frames: framesOf(JSON.parse(readFileSync(`${file}.camera-log.json`, 'utf8'))), range: [w.from, w.to] });
  };
  for (const f of readdirSync(dir)) if (f.endsWith('.mp4')) add(join(dir, f));
  if (existsSync(join(dir, 'reshoots'))) for (const f of readdirSync(join(dir, 'reshoots')).sort()) if (f.endsWith('.mp4')) add(join(dir, 'reshoots', f));
  return out;
}

export async function reshoot(s, { root, out = null, log = (x) => console.error(`reshoot: ${x}`) } = {}) {
  const rec = recordingOf(s.recording, root), { run, dir } = rec;
  const [{ shoot }, { heightAt }] = await Promise.all([import('./shoot.mjs'), import('../../packages/ground/src/index.ts')]);
  if (!run.page) throw Error(`${rec.id}: its run.json names no page (stage it again with this checkout's scene.mjs --keep)`);
  if (!(await fetch(run.page, { signal: AbortSignal.timeout(10_000) }).then((r) => r.ok, () => false))) throw Error(`${rec.id}: its world is not up (stage it with scene.mjs --keep; the page replays the world's history)`);
  const { fromUs, toUs } = spanOf(run, s.from, s.to), [w, h] = sizeOf(s.aspect, s.short), worldDir = join(dir, 'world/world/world');
  const subject = s.subject ? run.bodies?.[s.subject] : null;
  if (s.subject && !subject) throw Error(`--subject ${s.subject}: not one of the scene's Souls (${Object.keys(run.bodies ?? {}).join(', ')})`);
  const name = `${s.from}-${s.to}s-${s.aspect.replace(':', 'x')}-${s.camera.replace(/,/g, '+')}${s.lens ? `-${s.lens}mm` : ''}${s.speed > 1 ? `-x${s.speed}` : ''}`;
  out = resolve(out ?? join(dir, 'reshoots', `${name}.mp4`));
  mkdirSync(dirname(out), { recursive: true });
  const planned = await shoot({ world: worldDir, fromUs, from: 0, seconds: s.to - s.from, aspect: w / h, subjects: subject ? [subject.replace(/-(\d+)$/, '.$1')] : ['auto'],
    moves: movesOf(s.camera), framings: s.framing ? [s.framing] : undefined, fov: s.lens ? lensFov(s.lens) : undefined, log });
  const shot = planned.shot;
  writeFileSync(`${out}.shot.json`, JSON.stringify(shot));
  const sidecar = await capture({ url: run.page, out, shot, speed: s.speed, size: `${w}x${h}`, hour: run.scene?.hour ?? null, cameraLog: true, meta: metaOf(rec, s, shot), log });
  // the checks, on what the page drew
  const frames = framesOf(JSON.parse(readFileSync(`${out}.camera-log.json`, 'utf8'))), range = [shot.fromTick, shot.toTick];
  const facts = JSON.parse(readFileSync(join(worldDir, 'facts.json'), 'utf8')), recipe = JSON.parse(facts.ground.recipe);
  const checks = {
    framing: framing(frames, bodyKey(shot.subjects[0]), range, (x, z) => heightAt(recipe, x, z)),
    sameWorld: earlierRenders(dir, out).map((e) => ({ against: e.name, ...sameWorld(frames, e.frames, range, e.range) })),
  };
  const result = { recording: rec.id, settings: s, clip: basename(out), range, move: shot.move, subject: shot.subjects[0], gpu: sidecar.gpu, fps: sidecar.pacing?.fps ?? null, size: [w, h], checks,
    pass: checks.framing.pass && checks.sameWorld.every((c) => c.pass !== false) };
  writeFileSync(`${out}.reshoot.json`, JSON.stringify(result, null, 1));
  return { out, result, sidecar };
}

if (isMain(import.meta.url)) {
  const argv = process.argv.slice(2), args = {};
  for (let i = 0; i < argv.length; i += 2) {
    if (!argv[i].startsWith('--')) { console.error(`reshoot: ${argv[i]}: options only (see the top of this file)`); process.exit(2); }
    args[argv[i].slice(2)] = argv[i + 1];
  }
  let s;
  try { s = settingsOf(args); } catch (e) { console.error(`reshoot: ${e.message}`); process.exit(2); }
  const { out, result } = await reshoot(s, { root: args.root ? resolve(args.root) : undefined, out: args.out ?? null });
  console.log(JSON.stringify({ clip: out, move: result.move, fps: result.fps, gpu: result.gpu, size: result.size, framing: result.checks.framing, sameWorld: result.checks.sameWorld.map((c) => ({ against: c.against, maxM: c.maxM, pass: c.pass })), pass: result.pass }));
  process.exit(result.pass ? 0 : 1);
}
