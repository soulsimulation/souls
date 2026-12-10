// The camera reel's shared parts (camera tranche C02, #5342): the catalogue, camera variants, the scene's words,
// tick alignment of several takes of one live world (per frame from the camera log, and the older single offset), and
// the ffmpeg graphs. run.mjs, montage.mjs and sheet.mjs use them.
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { labelGraph, stillInput } from './labels.mjs';

export const HERE = dirname(fileURLToPath(import.meta.url));
/** (`CAMERA_REEL_CATALOGUE`: another catalogue file, for a scene staged outside the tree.) */
export const CATALOGUE = process.env.CAMERA_REEL_CATALOGUE || join(HERE, 'catalogue.json');
/** One world tick, seconds (the engine's fixed tick: 50 ms). */
export const TICK_S = 0.05;

export const loadCatalogue = (file = CATALOGUE) => JSON.parse(readFileSync(file, 'utf8'));

/** The scenes asked for: `--scene a,b` (ids, in that order) or `--set tuning|held-out` (catalogue order). */
export function selectScenes(cat, { scene = null, set = null } = {}) {
  if (!!scene === !!set) throw Error('give --scene <id>[,<id>…] or --set tuning|held-out');
  if (set) {
    if (!['tuning', 'held-out'].includes(set)) throw Error(`--set: tuning or held-out, not ${set}`);
    return cat.scenes.filter((s) => s.set === set);
  }
  return String(scene).split(',').map((id) => cat.scenes.find((s) => s.id === id) ?? (() => { throw Error(`no scene ${id} in the catalogue`); })());
}

/** Named camera variants: the query string each one's page is opened with. `old` is the old Follow behind its flag
 *  (`camera=old`); `new` the page as it is, whose default is the new Follow (C13). Any other variant is given inline as `name=query` (`--variants old,wide=camera=new&shot=wide`). */
export const VARIANTS = { old: 'camera=old', new: '' };
/** #5389: `--hand`, the viewer's hand at fixed times on every page of a take: `<s>:drag:<dx>,<dy>` (a left-button
 *  drag from the middle of the frame, by that many pixels) and `<s>:wheel:<dy>` (the wheel, in steps of 100), joined
 *  by `;`. → [{at, kind, by}] in time order. */
export function parseHand(text = '') {
  return String(text).split(';').map((x) => x.trim()).filter(Boolean).map((x) => {
    const m = /^(\d+(?:\.\d+)?):(drag|wheel):(-?\d+(?:\.\d+)?)(?:,(-?\d+(?:\.\d+)?))?$/.exec(x);
    if (!m || (m[2] === 'drag') !== (m[4] !== undefined)) throw Error(`--hand ${x}: <s>:drag:<dx>,<dy> or <s>:wheel:<dy>`);
    return { at: +m[1], kind: m[2], by: m[2] === 'drag' ? [+m[3], +m[4]] : +m[3] };
  }).sort((a, b) => a.at - b.at);
}

export function parseVariants(text = 'old,new') {
  const out = String(text).split(',').filter(Boolean).map((v) => {
    const i = v.indexOf('=');
    const name = i < 0 ? v : v.slice(0, i), query = i < 0 ? VARIANTS[v] : v.slice(i + 1);
    if (!/^[a-z0-9][a-z0-9-]{0,23}$/.test(name)) throw Error(`variant name ${name}: lowercase letters, digits, dashes`);
    if (query === undefined) throw Error(`no variant ${name}: known ${Object.keys(VARIANTS).join(', ')}, or give name=query`);
    return { name, query: query.replace(/^\?/, '') };
  });
  if (!out.length) throw Error('--variants: at least one');
  if (new Set(out.map((v) => v.name)).size !== out.length) throw Error('--variants: each name once');
  return out;
}

/** A variant's page: the world's page with the variant's query, `follow=1` and `#soul/<id>` when the scene follows. */
export function variantUrl(page, variant, followSoul = null) {
  const u = new URL(page);
  for (const [k, v] of new URLSearchParams(variant.query)) u.searchParams.set(k, v);
  if (followSoul) { u.searchParams.set('follow', '1'); u.hash = `soul/${followSoul}`; }
  return u.href;
}

/** A command's words with `@alias` (also inside a word), `$a`..`$f` and `{var}` replaced (catalogue `conventions.cmd`). */
export function substitute(cmd, { things = {}, bodies = {}, vars = {} }) {
  return cmd.map((w) => String(w)
    .replace(/@([a-z0-9][a-z0-9-]*)/g, (m, k) => { if (!(k in things)) throw Error(`unknown thing @${k}`); return things[k]; })
    .replace(/\$([a-f])\b/g, (m, k) => { if (!(k in bodies)) throw Error(`no seat ${k}`); return bodies[k]; })
    .replace(/\{([a-z0-9_-]+)\}/g, (m, k) => { if (!(k in vars)) throw Error(`nothing captured as {${k}}`); return vars[k]; }));
}

/** The first value under `key` anywhere in an answer (catalogue `conventions.capture`), or undefined. */
export function findKey(value, key) {
  if (!value || typeof value !== 'object') return undefined;
  if (Object.hasOwn(value, key) && value[key] != null && typeof value[key] !== 'object') return value[key];
  for (const v of Object.values(value)) { const f = findKey(v, key); if (f !== undefined) return f; }
  return undefined;
}

/** "takes off in N s" in a boarding answer → N, or null. */
export function takeoffIn(answer) {
  const m = /takes off in (\d+(?:\.\d+)?) ?s/.exec(JSON.stringify(answer ?? ''));
  return m ? Number(m[1]) : null;
}

/** A boarding refused `boarding-frame-away` names when the ride is back at its stop ("back at its stop at … us, in N s")
 *  → N, or null. */
export function backIn(answer) {
  const m = /back at its stop[^"]*?in (\d+(?:\.\d+)?) ?s/.exec(JSON.stringify(answer ?? ''));
  return m ? Number(m[1]) : null;
}

/** A receipt answer's state: done, refused or pending (the client's `receipt <sequence>` and `act --wait` answers). */
export function receiptState(reply) {
  if (reply?.ok === false) return 'refused';
  if (reply?.phase === 'done') return 'done';
  if (reply?.phase === 'refused' || reply?.phase === 'unread') return 'refused';
  const last = reply?.receipt?.answers?.at(-1);
  if (!last || last.answer === 'accepted') return 'pending';
  return ['refused', 'unread'].includes(last.answer) ? 'refused' : 'done';
}

/** The catalogue's things that match `spec` among `find` rows: the exact name, not a body, and with `in`, inside it. */
export function matchThing(rows, spec) {
  return (rows ?? []).filter((r) => r.name === spec.name && !String(r.kind ?? '').startsWith('souls:body')
    && (!spec.in || String(r.in ?? '').split(', ').includes(spec.in)) && (!spec.kind || r.kind === spec.kind));
}

// ---- Tick alignment -----------------------------------------------------------------------------------------------

/** Piecewise-linear interpolation over sorted points [[x, y]…]; clamps to the ends' slope outside them. */
function interp(points, x) {
  if (points.length < 2) return null;
  let i = points.findIndex((p) => p[0] >= x);
  if (i <= 0) i = i === 0 ? 1 : points.length - 1;
  const [x0, y0] = points[i - 1], [x1, y1] = points[i];
  return x1 === x0 ? y0 : y0 + (y1 - y0) * (x - x0) / (x1 - x0);
}

/** A take's tick log as clip time: [[clipSec, tick]…] (the log's epoch ms against the take's start). */
export const clipTicks = (ticks, startedAtMs) => ticks.map((r) => [(r.at - startedAtMs) / 1000, r.tick]).sort((a, b) => a[0] - b[0]);

/** Aligns takes of one world on its tick. `takes`: [{name, ticks: [{at, tick}], startedAtMs, durationSec}]; the scene
 *  starts at `startEpochMs` as the first take shows it and lasts `lengthS`. The first take is cut where it shows the
 *  start tick; every other take by the offset at which it shows the same ticks as the first, the median over the
 *  scene (one page's frame pacing wobbles, so a single tick would carry that wobble into the whole cut). Drift: at the
 *  same aligned time, how far apart (seconds of world time) the takes' shown ticks are, every take against the first,
 *  over every logged tick change in the span.
 *  → {startTick, lengthS, trims: [{name, startSec, durationSec}], drift: {maxS, p95S, meanS, samples}} */
export function alignTakes(takes, { startEpochMs, lengthS }) {
  const lines = takes.map((t) => clipTicks(t.ticks, t.startedAtMs));
  if (lines.some((l) => l.length < 2)) throw Error(`a take logged no ticks: ${takes.filter((_, i) => lines[i].length < 2).map((t) => t.name).join(', ')}`);
  // the scene's start as the first take shows it, or the first tick every take shows when one began a moment later
  const startTick = Math.max(interp(lines[0], (startEpochMs - takes[0].startedAtMs) / 1000), ...lines.map((l) => l[0][1]));
  const whenFirst = lines[0].map(([s, k]) => [k, s]), start0 = interp(whenFirst, startTick), endTick = interp(lines[0], start0 + lengthS);
  const starts = lines.map((l, i) => {
    if (i === 0) return start0;
    const offsets = l.filter(([, k]) => k >= startTick && k <= endTick).map(([s, k]) => s - interp(whenFirst, k)).sort((a, b) => a - b);
    return offsets.length ? start0 + offsets[Math.floor(offsets.length / 2)] : interp(l.map(([s, k]) => [k, s]), startTick);
  });
  const duration = Math.min(lengthS, ...takes.map((t, i) => t.durationSec - Math.max(0, starts[i])));
  if (starts.some((x) => x < 0)) throw Error(`a take began after the scene's start (${takes.filter((_, i) => starts[i] < 0).map((t) => t.name).join(', ')})`);
  const diffs = [];
  for (let i = 1; i < lines.length; i++) for (const [s, k] of lines[i]) {
    const tau = s - starts[i];
    if (tau < 0 || tau > duration) continue;
    diffs.push(Math.abs(k - interp(lines[0], starts[0] + tau)) * TICK_S);
  }
  diffs.sort((a, b) => a - b);
  const r3 = (x) => +x.toFixed(3);
  return {
    startTick: +startTick.toFixed(2), lengthS: r3(duration),
    trims: takes.map((t, i) => ({ name: t.name, startSec: r3(starts[i]), durationSec: r3(duration) })),
    drift: diffs.length ? { maxS: r3(diffs.at(-1)), p95S: r3(diffs[Math.floor(diffs.length * 0.95)] ?? diffs.at(-1)), meanS: r3(diffs.reduce((a, b) => a + b, 0) / diffs.length), samples: diffs.length } : null,
  };
}

// ---- Per-frame alignment (the camera log's drawn ticks) ------------------------------------------------------------

/** A page's drawn frames from its camera log (take.mjs): [[epochMs, tick]…] in drawn order. */
export function logRows(camLog) {
  const it = camLog.frame.indexOf('t'), ik = camLog.frame.indexOf('tick');
  if (it < 0 || ik < 0 || !Number.isFinite(camLog.origin_ms)) throw Error('the camera log has no t, tick or origin_ms');
  return camLog.rows.map((r) => [camLog.origin_ms + r[it], r[ik]]).filter(([, k]) => k > 0);
}

/** How fast a page drew during [fromMs, toMs) (epoch ms), from its camera log's drawn frames (`logRows`): the median
 *  frame rate and the 5th-percentile one (the rate of the slowest twentieth of frames), from the gaps between
 *  consecutive drawn frames. → {frames, medianFps, p5Fps} (rates null under 2 frames) */
export function drawnFps(rows, { fromMs = -Infinity, toMs = Infinity } = {}) {
  const at = rows.map((r) => r[0]).filter((t) => t >= fromMs && t < toMs);
  const gaps = at.slice(1).map((t, i) => t - at[i]).filter((g) => g > 0).sort((a, b) => a - b);
  if (!gaps.length) return { frames: at.length, medianFps: null, p5Fps: null };
  const q = (p) => gaps[Math.min(gaps.length - 1, Math.floor(p * gaps.length))];
  return { frames: at.length, medianFps: +(1000 / q(0.5)).toFixed(1), p5Fps: +(1000 / q(0.95)).toFixed(1) };
}

/** The tick a page showed at epoch ms `at`: the last drawn frame's at or before it (null before its first). */
function shownTick(rows, at) {
  let lo = 0, hi = rows.length - 1, k = null;
  while (lo <= hi) { const m = (lo + hi) >> 1; if (rows[m][0] <= at) { k = rows[m][1]; lo = m + 1; } else hi = m - 1; }
  return k;
}

/** Aligns takes of one world frame by frame on the tick each captured frame showed. `takes`: [{name, frames: [{f, at}]
 *  (take.mjs, capture epoch ms), rows: [[epochMs, tick]…] (logRows)}]; the scene starts at epoch `startEpochMs` and
 *  lasts `lengthS`. Each captured frame shows the page's last drawn frame, so its world time is (that frame's tick −
 *  the start tick) × 50 ms; each output frame (`fps` a second) of each take is the last captured frame whose world time
 *  is at or before it (half a frame's grace), so every take shows the same world moment and a page that stalls holds
 *  its last frame. Residual: at each output frame, how far the world time each take shows is from the first take's.
 *  `residualOneOffset` is the same measure for the same frames cut at one offset per take, for comparison.
 *  → {startTick, lengthS, takes: [{name, pick: [frame file per output frame], stallS, captured}], residual,
 *  residualOneOffset, behindWorld} */
export function alignFrames(takes, { startEpochMs, lengthS, fps = 25 }) {
  const r3 = (x) => +x.toFixed(3);
  const startTick = Math.max(shownTick(takes[0].rows, startEpochMs) ?? -Infinity, ...takes.map((t) => t.rows[0]?.[1] ?? Infinity));
  if (!Number.isFinite(startTick)) throw Error(`a take's camera log has no frames: ${takes.filter((t) => !t.rows.length).map((t) => t.name).join(', ')}`);
  const timed = takes.map((t) => {
    let top = -Infinity;   // a page never shows the world going back
    const list = t.frames.map((x) => { const k = shownTick(t.rows, x.at); if (k !== null) top = Math.max(top, (k - startTick) * TICK_S); return { ...x, w: k === null ? null : top }; }).filter((x) => x.w !== null);
    if (!list.length) throw Error(`the ${t.name} take captured no frame the camera log covers`);
    return list;
  });
  lengthS = Math.min(lengthS, ...timed.map((l) => l.at(-1).w));
  if (!(lengthS > 0)) throw Error('a take ends before the scene starts');
  const slots = Math.floor(lengthS * fps), half = 0.5 / fps;
  const out = timed.map((list, ti) => {
    const pick = [], shown = [];
    let i = 0;
    for (let k = 0; k < slots; k++) {
      while (i + 1 < list.length && list[i + 1].w <= k / fps + half) i++;
      pick.push(list[i].f); shown.push(list[i].w);
    }
    let stall = 0;
    const rows = takes[ti].rows;
    for (let r = 1; r < rows.length; r++) if (rows[r][1] >= startTick && rows[r][1] <= startTick + lengthS / TICK_S) stall = Math.max(stall, (rows[r][0] - rows[r - 1][0]) / 1000);
    return { name: takes[ti].name, pick, shown, stallS: r3(stall), captured: list.length };
  });
  // the same frames cut at one offset per take (the median of capture time less world time), for comparison
  const offsetShown = timed.map((list) => {
    const offs = list.map((x) => x.at / 1000 - x.w).sort((a, b) => a - b), off = offs[Math.floor(offs.length / 2)], shown = [];
    let i = 0;
    for (let k = 0; k < slots; k++) { while (i + 1 < list.length && list[i + 1].at / 1000 <= off + k / fps + half) i++; shown.push(list[i].w); }
    return shown;
  });
  const apart = (lines) => { const d = []; for (let i = 1; i < lines.length; i++) lines[i].forEach((w, k) => d.push(Math.abs(w - lines[0][k]))); return d.sort((a, b) => a - b); };
  const diffs = apart(out.map((t) => t.shown));
  const lag = out.flatMap((t) => t.shown.map((w, k) => Math.abs(w - k / fps))).sort((a, b) => a - b);
  const stats = (d) => (d.length ? { maxS: r3(d.at(-1)), p95S: r3(d[Math.floor(d.length * 0.95)] ?? d.at(-1)), meanS: r3(d.reduce((a, b) => a + b, 0) / d.length), samples: d.length } : null);
  return {
    startTick: +startTick.toFixed(2), lengthS: r3(slots / fps),
    takes: out.map(({ shown: _s, ...t }) => t),
    residual: stats(diffs),
    residualOneOffset: stats(apart(offsetShown)),
    behindWorld: stats(lag),
  };
}

/** An ffconcat list showing `files` (in `dir`) one output frame each, at `fps`. */
export function pickList(files, fps = 25) {
  const lines = ['ffconcat version 1.0'];
  for (const f of files) lines.push(`file '${f}'`, `duration ${(1 / fps).toFixed(6)}`);
  if (files.length) lines.push(`file '${files.at(-1)}'`);   // the demuxer reads the last duration only with a following file
  return lines.join('\n') + '\n';
}

// ---- ffmpeg -------------------------------------------------------------------------------------------------------

const ENC = ['-c:v', 'libx264', '-pix_fmt', 'yuv420p', '-preset', 'veryfast', '-crf', '20', '-movflags', '+faststart', '-an'];
const ENC_FAST = ['-c:v', 'libx264', '-pix_fmt', 'yuv420p', '-preset', 'ultrafast', '-crf', '17', '-an'];

/** One take's picked frames (an ffconcat list, pickList) as a clip at `fps` frames a second, 25 unless run.mjs `--fps`
 *  says (encoded fast: the side-by-side and the sheets are made from it). */
export const pickArgs = (list, out, fps = 25) => ['-y', '-loglevel', 'error', '-f', 'concat', '-safe', '0', '-i', list,
  '-vf', `fps=${fps},scale=trunc(iw/2)*2:trunc(ih/2)*2,setsar=1`, ...ENC_FAST, out];

/** Aligned takes of one scene side by side, in the order given (left to right), each with its variant's chip at the
 *  top left and the scene's timecode at the bottom left (labels.mjs: `chips` one image per take, `glyphs` the strip,
 *  `widths` each take's width in px). Without `glyphs`, no labels. */
export const sideArgs = (files, out, { chips = [], glyphs = null, widths = [] } = {}) => {
  const n = files.length, stack = n === 1 ? '[0:v]setsar=1' : `${files.map((_, i) => `[${i}:v]setsar=1[v${i}]`).join(';')};${files.map((_, i) => `[v${i}]`).join('')}hstack=inputs=${n}:shortest=1`;
  if (!glyphs) return ['-y', '-loglevel', 'error', ...files.flatMap((f) => ['-i', f]), '-filter_complex', `${stack}[v]`, '-map', '[v]', ...ENC, out];
  const at = (i) => widths.slice(0, i).reduce((a, b) => a + b, 0) + 12;
  const graph = [`${stack}[s]`, ...labelGraph('[s]', { chips: chips.map((_, i) => ({ input: n + i, x: at(i), y: 12 })), glyphs: n + chips.length, out: 'v' })];
  return ['-y', '-loglevel', 'error', ...files.flatMap((f) => ['-i', f]), ...chips.flatMap((f) => ['-i', f]), ...stillInput(glyphs),
    '-filter_complex', graph.join(';'), '-map', '[v]', ...ENC, out];
};

/** Side-by-side clips of several scenes joined into one file, each scaled to `height` and centred on a `width` canvas. */
export const montageArgs = (files, out, { width = 1920, height = 720 } = {}) => ['-y', '-loglevel', 'error', ...files.flatMap((f) => ['-i', f]),
  '-filter_complex', files.map((_, i) => `[${i}:v]scale=w=${width}:h=${height}:force_original_aspect_ratio=decrease,pad=${width}:${height}:(ow-iw)/2:(oh-ih)/2,setsar=1,fps=25[v${i}]`).join(';')
    + `;${files.map((_, i) => `[v${i}]`).join('')}concat=n=${files.length}:v=1:a=0[v]`, '-map', '[v]', ...ENC, out];

/** A contact sheet: `fps` frames a second from [from, to) of a take, `cols` across, each `cellW` wide; with `chip` and
 *  `glyphs` (labels.mjs) each frame carries the chip and its scene time. */
export const sheetArgs = (src, out, { fps = 1, from = 0, to = null, cols = 6, cellW = 320, frames, chip = null, glyphs = null }) => {
  const tile = `fps=${fps},scale=${cellW}:-2,tile=${cols}x${Math.max(1, Math.ceil(frames / cols))}:padding=4:margin=4`;
  const input = ['-ss', String(from), ...(to != null ? ['-t', String(+(to - from).toFixed(3))] : []), '-i', src];
  if (!glyphs) return ['-y', '-loglevel', 'error', ...input, '-vf', tile, '-frames:v', '1', '-update', '1', out];
  const graph = [...labelGraph('[0:v]', { chips: chip ? [{ input: 1, x: 12, y: 12 }] : [], glyphs: chip ? 2 : 1, offset: from, out: 'l' }), `[l]${tile}[v]`];
  return ['-y', '-loglevel', 'error', ...input, ...(chip ? ['-i', chip] : []), ...stillInput(glyphs), '-filter_complex', graph.join(';'), '-map', '[v]', '-frames:v', '1', '-update', '1', out];
};

/** One reel clip's fields for tools/recording-meta (#5779): a staged scene on a catalogue world template, the world
 *  ticks it covers (from the alignment's first tick) and the wall-clock span of the scene's clock. `variants`: the
 *  takes in the clip, left to right ({name, query}). */
export function reelClipFields(scene, { startMs, startTick = null }, variants) {
  return {
    tool: 'camera-reel/run', kind: 'staged', world: { template: scene.world },
    worldTime: startTick == null ? undefined : { from: startTick, to: startTick + Math.round(scene.length_s / TICK_S), unit: 'tick' },
    wallTime: { from: startMs, to: startMs + scene.length_s * 1000 },
    camera: { mode: scene.camera?.mode, scene: scene.id, shape: scene.shape, light: scene.light, variants: variants.map((v) => ({ name: v.name, query: v.query || undefined })) },
  };
}
