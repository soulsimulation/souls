// The camera reel's shared parts (camera tranche C02, #5342): the catalogue, camera variants, the scene's words,
// tick alignment of several takes of one live world, and the ffmpeg graphs. run.mjs, montage.mjs and sheet.mjs use them.
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

export const HERE = dirname(fileURLToPath(import.meta.url));
export const CATALOGUE = join(HERE, 'catalogue.json');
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

/** Named camera variants: the query string each one's page is opened with. `old` is today's page as it is; `new` the
 *  new camera behind its flag (C08). Any other variant is given inline as `name=query` (`--variants old,wide=camera=new&shot=wide`). */
export const VARIANTS = { old: '', new: 'camera=new' };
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
    && (!spec.in || String(r.in ?? '').split(', ').includes(spec.in)));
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

// ---- ffmpeg -------------------------------------------------------------------------------------------------------

const ENC = ['-c:v', 'libx264', '-pix_fmt', 'yuv420p', '-preset', 'veryfast', '-crf', '20', '-movflags', '+faststart', '-an'];

/** One take cut to its aligned span. */
export const trimArgs = (src, { startSec, durationSec }, out) => ['-y', '-loglevel', 'error', '-i', src,
  '-filter_complex', `[0:v]trim=start=${startSec}:duration=${durationSec},setpts=PTS-STARTPTS,fps=25[v]`, '-map', '[v]', ...ENC, out];

/** Aligned takes of one scene side by side, in the order given (left to right). */
export const sideArgs = (files, out) => ['-y', '-loglevel', 'error', ...files.flatMap((f) => ['-i', f]),
  '-filter_complex', `${files.map((_, i) => `[${i}:v]setsar=1[v${i}]`).join(';')};${files.map((_, i) => `[v${i}]`).join('')}hstack=inputs=${files.length}:shortest=1[v]`,
  '-map', '[v]', ...ENC, out];

/** Side-by-side clips of several scenes joined into one file, each scaled to `height` and centred on a `width` canvas. */
export const montageArgs = (files, out, { width = 1920, height = 720 } = {}) => ['-y', '-loglevel', 'error', ...files.flatMap((f) => ['-i', f]),
  '-filter_complex', files.map((_, i) => `[${i}:v]scale=w=${width}:h=${height}:force_original_aspect_ratio=decrease,pad=${width}:${height}:(ow-iw)/2:(oh-ih)/2,setsar=1,fps=25[v${i}]`).join(';')
    + `;${files.map((_, i) => `[v${i}]`).join('')}concat=n=${files.length}:v=1:a=0[v]`, '-map', '[v]', ...ENC, out];

/** A contact sheet: `fps` frames a second from [from, to) of a take, `cols` across, each `cellW` wide. */
export const sheetArgs = (src, out, { fps = 1, from = 0, to = null, cols = 6, cellW = 320, frames }) => ['-y', '-loglevel', 'error',
  '-ss', String(from), ...(to != null ? ['-t', String(+(to - from).toFixed(3))] : []), '-i', src,
  '-vf', `fps=${fps},scale=${cellW}:-2,tile=${cols}x${Math.max(1, Math.ceil(frames / cols))}:padding=4:margin=4`, '-frames:v', '1', '-update', '1', out];
