// recording-meta/meta.mjs — the one description written beside every clip (#5779): `<clip>.meta.json`, saying what
// the clip shows so it can be reused, credited and found again. Format and how a tool adds it:
// docs/testing/recording-metadata.md.
//
// A tool passes what it knows; the size and frame rate are read from the produced file (ffprobe), never copied from
// what was asked. Unknown fields are left out, never guessed. The whole description is checked as outgoing text
// (tools/proof/publication.mjs) before it is written: a personal path, host, private address, local URL, token or
// private name refuses it, and nothing is written.
import { spawnSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { publicationFindings } from '../proof/publication.mjs';

export const SCHEMA = 'souls-recording-meta/1';
export const KINDS = ['live', 'staged'];
const REPO = dirname(dirname(dirname(fileURLToPath(import.meta.url))));

/** The sidecar's path for a clip. */
export const metaPath = (clip) => `${clip}.meta.json`;

/** "30000/1001" or "25" → a number, or null (ffprobe writes 0/0 for an unknown rate). */
const rate = (s) => { const [n, d = 1] = String(s ?? '').split('/').map(Number); return n > 0 && d > 0 ? n / d : null; };
/** "00:00:01.040000000" → seconds (Matroska/WebM keep a stream's length only in this tag). */
const clock = (s) => (typeof s === 'string' && /^\d+:\d+:[\d.]+$/.test(s) ? s.split(':').reduce((a, x) => a * 60 + Number(x), 0) : null);

/** probeClip(file) → {width, height, fps} measured from the file's first video stream: the frames it holds over its
 *  length (a recorder's container often names a rate it did not keep: Playwright's WebM says 1000). {} without
 *  ffprobe or a readable video stream. */
export function probeClip(file, { run = spawnSync } = {}) {
  const p = run('ffprobe', ['-v', 'error', '-select_streams', 'v:0', '-count_packets',
    '-show_entries', 'stream=width,height,avg_frame_rate,nb_read_packets,duration:stream_tags=DURATION:format=duration', '-of', 'json', file], { encoding: 'utf8' });
  if (p.error || p.status !== 0) return {};
  let j; try { j = JSON.parse(p.stdout); } catch { return {}; }
  const s = j.streams?.[0];
  if (!s?.width || !s?.height) return {};
  const frames = Number(s.nb_read_packets), seconds = [Number(s.duration), clock(s.tags?.DURATION), Number(j.format?.duration)].find((x) => Number.isFinite(x) && x > 0);
  const fps = frames > 1 && seconds ? frames / seconds : rate(s.avg_frame_rate);
  return { width: s.width, height: s.height, ...(fps ? { fps: +fps.toFixed(2) } : {}) };
}

/** The repository's commit, or null outside a checkout. */
export function commitOf(cwd = REPO, run = spawnSync) {
  const r = run('git', ['rev-parse', 'HEAD'], { cwd, encoding: 'utf8' });
  return r.status === 0 && /^[\da-f]{40}$/.test(r.stdout.trim()) ? r.stdout.trim() : null;
}

/** A world's id from a page address (`…/w/<id>/…`), or undefined. The address itself is never kept. */
export function worldFromUrl(url) {
  try { const id = /^\/w\/([^/]+)/.exec(new URL(url).pathname)?.[1]; return id ? { id: decodeURIComponent(id) } : undefined; } catch { return undefined; }
}

/** A Date, epoch ms or ISO text → ISO UTC text, or undefined. */
export function utc(t) {
  if (t == null || t === '') return undefined;
  const d = t instanceof Date ? t : new Date(typeof t === 'string' && !/^\d+$/.test(t) ? t : Number(t));
  return Number.isFinite(d.getTime()) ? d.toISOString() : undefined;
}

/** Drops null, undefined, NaN and empty objects, deeply: what is not known is not written. */
export function compact(v) {
  if (Array.isArray(v)) return v.map(compact).filter((x) => x !== undefined);
  if (v && typeof v === 'object') {
    const o = Object.fromEntries(Object.entries(v).map(([k, x]) => [k, compact(x)]).filter(([, x]) => x !== undefined));
    return Object.keys(o).length ? o : undefined;
  }
  return v === null || (typeof v === 'number' && !Number.isFinite(v)) ? undefined : v;
}

/** recordingMeta(clip, fields) → the description. fields: {tool (required), recording: {id} (a staged recording a clip
 *  was filmed or re-shot from), world: {id, template}, place: {id, x, z},
 *  worldTime: {from, to, unit}, wallTime: {from, to}, kind: 'live'|'staged', camera: {mode, …settings}, change, author}.
 *  `change` and `author` fall back to RECORDING_CHANGE and RECORDING_AUTHOR when set. */
export function recordingMeta(clip, fields, { probe = probeClip, commit = commitOf, env = process.env } = {}) {
  const { tool, recording, world, place, worldTime, wallTime, kind, camera, change = env.RECORDING_CHANGE, author = env.RECORDING_AUTHOR } = fields ?? {};
  if (!tool) throw Error('recording meta: a producer tool is required');
  if (kind != null && !KINDS.includes(kind)) throw Error(`recording meta: kind is ${KINDS.join(' or ')}, not ${kind}`);
  const pr = change == null || change === '' ? undefined : Number(String(change).replace(/^#/, ''));
  if (pr !== undefined && !(Number.isInteger(pr) && pr > 0)) throw Error('recording meta: change is a pull request number');
  return compact({
    schema: SCHEMA, producer: { tool, commit: commit() }, recording,
    world, place, worldTime, wallTime: wallTime && { from: utc(wallTime.from), to: utc(wallTime.to) },
    kind, camera, ...probe(clip), change: pr, author: author || undefined,
  });
}

/** Writes `<clip>.meta.json` → its path. Throws, writing nothing, when the description fails the publication check. */
export function writeRecordingMeta(clip, fields, opts = {}) {
  const meta = recordingMeta(clip, fields, opts);
  const findings = publicationFindings(meta, opts.denylist ? { denylist: opts.denylist } : undefined);
  if (findings.length) throw Error(`recording meta refused: ${findings.join(', ')}`);
  writeFileSync(metaPath(clip), JSON.stringify(meta, null, 1) + '\n');
  return metaPath(clip);
}

/** #6515: the camera of a `souls-shot/1` file (apps/web/src/WorldShotTrack.ts) as a clip's `camera` field: the page's own
 *  camera it names, `{mode: 'follow', body}`, `{mode: 'wide', thing}` or `{mode: 'wide', at: [x, z]}`, `{mode:
 *  'broadcast', seed}` (the range's first tick), or a track's `{mode: 'shot', move}`. `shown`: what the page says it set
 *  (its canvas's `data-camera-shot`, in the capture's pacing): a Follow whose body was never drawn says it fell back to a
 *  wide of the body's first known place. */
export function shotCameraMeta(shot, shown = null) {
  const c = shot?.camera;
  if (!shot) return undefined;
  if (!c) return { mode: 'shot', move: shot.move };
  const named = c.follow ? { mode: 'follow', body: c.follow } : c.wide ? { mode: 'wide', ...(c.wide.thing ? { thing: c.wide.thing } : { at: c.wide.at }) } : { mode: 'broadcast', seed: shot.fromTick ?? 0 };
  return typeof shown === 'string' && shown.startsWith('wide:fallback:') ? { ...named, fallback: 'wide', why: 'the body was not drawn within 2 s of the start: a wide of its first known place' } : named;
}

/** Puts `camera` into a clip's written sidecar (a tool that learns after the take what its camera did), checked as when
 *  written. → its path, or null with a warning when there is none or it is refused. */
export function amendCamera(clip, camera, { warn = (s) => console.error(s), denylist } = {}) {
  try {
    const meta = JSON.parse(readFileSync(metaPath(clip), 'utf8'));
    meta.camera = compact({ ...meta.camera, ...camera });
    const findings = publicationFindings(meta, denylist ? { denylist } : undefined);
    if (findings.length) throw Error(`recording meta refused: ${findings.join(', ')}`);
    writeFileSync(metaPath(clip), JSON.stringify(meta, null, 1) + '\n');
    return metaPath(clip);
  } catch (e) { warn(`warn: ${clip.split(/[\\/]/).pop()}: ${e.message}`); return null; }
}

/** A take tick in µs of world time (apps/web/src/v2-engine/takes.ts TICK_US: 0.05 s). */
export const TICK_US = 50_000;

/** placeTimeLink(meta) → the link that opens the clip's world where and when it was filmed (#5781), or null without a
 *  world id: `<origin>/w/<world>?at=<x>,<z>#t=<world time, µs>`, `?place=<id>` when the place has no point, and no `#t=`
 *  unless the world time is in ticks (docs/testing/recording-metadata.md#a-link-to-the-moment). */
export function placeTimeLink(meta, origin = 'https://soul.game') {
  const id = meta?.world?.id;
  if (typeof id !== 'string' || !id) return null;
  const u = new URL(`/w/${encodeURIComponent(id)}`, origin), p = meta.place, t = meta.worldTime;
  const r = (v) => String(Math.round(v * 100) / 100);
  if (Number.isFinite(p?.x) && Number.isFinite(p?.z)) u.search = `at=${r(p.x)},${r(p.z)}`;
  else if (typeof p?.id === 'string' && p.id) u.searchParams.set('place', p.id);
  if (t?.unit === 'tick' && Number.isSafeInteger(t.from) && t.from >= 0) u.hash = `t=${t.from * TICK_US}`;
  return u.href;
}

/** readPlaceTimeLink(href) → the {world, place, worldTime} a link names (placeTimeLink's inverse); fields it lacks are left out. */
export function readPlaceTimeLink(href) {
  const u = new URL(href), id = /^\/w\/([^/]+)/.exec(u.pathname)?.[1], at = u.searchParams.get('at')?.split(',').map(Number);
  const t = new URLSearchParams(u.hash.replace(/^#/, '')).get('t');
  return compact({
    world: id ? { id: decodeURIComponent(id) } : undefined,
    place: at?.length === 2 && at.every(Number.isFinite) ? { x: at[0], z: at[1] } : u.searchParams.get('place') ? { id: u.searchParams.get('place') } : undefined,
    worldTime: t && /^\d+$/.test(t) ? { from: Math.floor(Number(t) / TICK_US), unit: 'tick' } : undefined,
  }) ?? {};
}

/** For a tool's capture path: writes the sidecar, or says why not on stderr and goes on (a clip is never lost to its
 *  description). → its path or null. */
export function sidecar(clip, fields, { warn = (s) => console.error(s), ...opts } = {}) {
  try { return writeRecordingMeta(clip, fields, opts); } catch (e) { warn(`warn: ${clip.split(/[\\/]/).pop()}: ${e.message}`); return null; }
}
