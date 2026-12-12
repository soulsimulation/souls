#!/usr/bin/env node
// The camera reel's scorecard (camera tranche C03, #5343): reads per-frame camera logs (format camera-reel-log/1, the
// page's `?camera-log=1`, apps/web/src/camera/log.ts) and prints each measure and detector of catalogue.json per scene
// and in total, the variants side by side (old beside new), then the ten worst scenes per measure with time ranges.
//
//   node tools/camera-reel/score.mjs <log.json | directory> ...
//
// A Broadcast take's `<variant>.rundown.json` (#6505) is scored by `scoreRundown` and printed as the yardstick's table.
//
// A log file is the page's drain (`window.__soulsCameraLog.drain()`), optionally with `scene` (a catalogue scene id),
// `variant` (e.g. old, new) and `bodies_by_seat` ({ a: <body id>, ... }) added by the runner. Without them the scene is
// the nearest directory named like a catalogue scene (else the file name), the variant the file name up to its first
// dot, and the subject each row's first subject. Directories are searched for *.json files whose `format` is the log's.
// Formulas: catalogue.json `derived`, `measures`, `detectors`. Only the scene's window is scored: the rows whose tick lies
// from `align.startTick` for `align.lengthS` seconds of the `scene.json` the runner writes beside each take (a log also
// holds the seconds of setup before the scene starts). A log with no such scene.json is scored whole, and says so.
// Times printed are seconds from the first row scored.
import { readFileSync, readdirSync, statSync } from 'node:fs';
import { basename, dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = dirname(fileURLToPath(import.meta.url));
export const LOG_FORMAT = 'camera-reel-log/1';
const MODES = { manual: 0, follow: 1, broadcast: 2 };
const DEG = 180 / Math.PI;

// ---------------------------------------------------------------- reading

export function loadCatalogue(file = join(HERE, 'catalogue.json')) { return JSON.parse(readFileSync(file, 'utf8')); }

function listLogs(paths) {
  const out = [];
  const walk = (p) => {
    const s = statSync(p);
    if (s.isDirectory()) { for (const f of readdirSync(p).sort()) walk(join(p, f)); return; }
    if (!p.endsWith('.json')) return;
    let j; try { j = JSON.parse(readFileSync(p, 'utf8')); } catch { return; }
    if (j && j.format === LOG_FORMAT && Array.isArray(j.rows)) out.push({ file: p, log: j });
  };
  for (const p of paths) walk(resolve(p));
  return out;
}

/** Rows to frames: subjects keyed by body id. */
export function parseLog(log) {
  const F = log.frame, S = log.subject, fi = Object.fromEntries(F.map((k, i) => [k, i])), si = Object.fromEntries(S.map((k, i) => [k, i]));
  const frames = [];
  for (const r of log.rows) {
    const f = { subs: new Map(), order: [] };
    for (const k of F) f[k] = r[fi[k]];
    f.blocked = 'blocked' in fi ? r[fi.blocked] : -1;
    f.E = [f.ex, f.ey, f.ez]; f.L = [f.lx, f.ly, f.lz];
    f.shotName = log.shots?.[f.shot] ?? String(f.shot);
    for (let k = 0, at = F.length; k < f.n; k++, at += S.length) {
      const s = {}; for (const key of S) s[key] = r[at + si[key]];
      s.body = log.bodies?.[s.id] ?? String(s.id);
      f.subs.set(s.body, s); f.order.push(s.body);
    }
    frames.push(f);
  }
  return frames;
}

// ---------------------------------------------------------------- derived quantities

const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const len = (a) => Math.hypot(a[0], a[1], a[2]);
const centre = (s) => [s.px, s.py + 1.0, s.pz];
/** Shot names that are a close shot taken on purpose: Follow's, and a room's close and near views. */
const CLOSE_SHOTS = new Set(['close', 'room-close', 'room-near']);
/** Whether another logged body stands in the line from the eye to the subject's head (1.55 m) or torso (1.0 m):
 *  within 0.22 m of the line, between 0.1 and 1.7 m over its own feet, and nearer the eye than the subject. */
function coveredBySoul(d) {
  if (!d.s) return false;
  const E = d.f.E, s = d.s;
  for (const [, o] of d.f.subs) {
    if (o === s || Math.hypot(o.px - s.px, o.pz - s.pz) < 0.3) continue;
    for (const h of [1.55, 1.0]) {
      const tx = s.px - E[0], ty = s.py + h - E[1], tz = s.pz - E[2], flat = tx * tx + tz * tz;
      if (flat < 1e-6) continue;
      const u = ((o.px - E[0]) * tx + (o.pz - E[2]) * tz) / flat;
      if (u <= 0.02 || u >= 0.98) continue;
      const y = E[1] + ty * u - o.py;
      if (y >= 0.1 && y <= 1.7 && Math.hypot(E[0] + tx * u - o.px, E[2] + tz * u - o.pz) < 0.22) return true;
    }
  }
  return false;
}
const wrap = (d) => ((d + 540) % 360) - 180;

function headIn(s, f) {
  if (!(s.hd > 0)) return false;
  const r = 0.13 / (s.hd * Math.tan(f.fov / 2 / DEG));
  return Math.abs(s.hy) + r <= 1 && Math.abs(s.hx) + r / f.aspect <= 1;
}
function faceAngle(fx, fz, R) {
  const a = Math.hypot(fx, fz), b = Math.hypot(R[0], R[2]);
  if (a < 1e-6 || b < 1e-6) return 0;
  return Math.acos(Math.max(-1, Math.min(1, (fx * R[0] + fz * R[2]) / (a * b)))) * DEG;
}
const quantile = (v, p) => { if (!v.length) return NaN; const s = [...v].sort((a, b) => a - b); return s[Math.min(s.length - 1, Math.max(0, Math.ceil(p * s.length) - 1))]; };

/** cut_frame: the flag, or a jump of the eye, or a turn of the view, in one frame; cut frames less than 0.2 s apart are one cut. */
export function findCuts(frames) {
  const isCut = new Array(frames.length).fill(false), cuts = [];
  for (let i = 1; i < frames.length; i++) {
    const f = frames[i], p = frames[i - 1];
    let cut = f.cut === 1;
    const step = len(sub(f.E, p.E));
    if (!cut && step > 1.5) {
      const steps = []; for (let j = i - 1; j >= 1 && frames[j].t >= f.t - 500; j--) steps.push(len(sub(frames[j].E, frames[j - 1].E)));
      const median = steps.length ? quantile(steps, 0.5) : 0;
      if (step > 8 * median + 0.5) cut = true;
    }
    if (!cut) {
      const a = sub(f.L, f.E), b = sub(p.L, p.E), la = len(a), lb = len(b);
      if (la > 1e-6 && lb > 1e-6 && Math.acos(Math.max(-1, Math.min(1, (a[0] * b[0] + a[1] * b[1] + a[2] * b[2]) / (la * lb)))) * DEG > 20) cut = true;
    }
    if (cut) { isCut[i] = true; if (!cuts.length || f.t - frames[cuts.at(-1)].t >= 200) cuts.push(i); }
  }
  return { isCut, cuts };
}

/** The subject (and group) quantities of every frame. */
function derive(frames, pick, cuts) {
  const sinceCut = []; let lastCut = -1;
  for (let i = 0; i < frames.length; i++) { if (cuts.isCut[i]) lastCut = i; sinceCut.push(lastCut); }
  // th and sky and indoors: a -1 takes the last sampled value
  const lastTh = new Map(), lastHh = new Map(), lastIn = new Map(); let lastSky = -1;
  const out = frames.map((f, i) => {
    if (f.sky !== -1) lastSky = f.sky;
    for (const [id, s] of f.subs) {
      if (s.th !== -1) lastTh.set(id, s.th); s.thF = lastTh.get(id) ?? 0;
      if (s.hh !== -1) lastHh.set(id, s.hh); s.hhF = lastHh.get(id) ?? 0;
      if (s.indoors !== -1) lastIn.set(id, s.indoors); s.inF = lastIn.get(id) ?? -1;
    }
    const { subject, group } = pick(f);
    const s = subject ? f.subs.get(subject) : null;
    const d = { i, t: f.t, f, s, skyF: lastSky, seg: sinceCut[i] };
    if (s) {
      const C = centre(s), R = sub(f.E, C), dist = len(R);
      Object.assign(d, { C, R, dist, down: Math.asin(Math.max(-1, Math.min(1, R[1] / dist))) * DEG, bearing: Math.atan2(R[0], R[2]) * DEG,
        face: faceAngle(s.fx, s.fz, R), size: (s.hy - s.by) / 2, headIn: headIn(s, f), H: f.ey - C[1], riding: s.riding === 1 });
    }
    const members = group ? group.map((id) => f.subs.get(id)).filter(Boolean) : null;
    if (members?.length) {
      const C = [0, 1, 2].map((k) => members.reduce((a, m) => a + centre(m)[k], 0) / members.length), R = sub(f.E, C), dist = len(R);
      d.group = { members, C, R, dist, down: Math.asin(Math.max(-1, Math.min(1, R[1] / dist))) * DEG,
        size: (Math.max(...members.map((m) => m.hy)) - Math.min(...members.map((m) => m.by))) / 2,
        headInShare: members.filter((m) => headIn(m, f)).length / members.length, anyOut: members.some((m) => !headIn(m, f)),
        behindShare: members.filter((m) => faceAngle(m.fx, m.fz, sub(f.E, centre(m))) > 120).length / members.length };
    }
    return d;
  });
  // visible: hidden runs shorter than 1.5 s with a visible frame before and after count as visible
  let k = 0;
  while (k < out.length) {
    const d = out[k];
    if (!d.s) { k++; continue; }
    if (d.s.thF !== 1) { d.visible = true; k++; continue; }
    let e = k; while (e + 1 < out.length && out[e + 1].s && out[e + 1].s.thF === 1) e++;
    const before = k > 0 && out[k - 1].s && out[k - 1].s.thF !== 1, after = e + 1 < out.length && out[e + 1].s && out[e + 1].s.thF !== 1;
    const short = out[e].t - out[k].t < 1500;
    for (let j = k; j <= e; j++) out[j].visible = before && after && short;
    k = e + 1;
  }
  // v: average over the last 0.2 s, never across a cut; R in place of E while riding
  for (let i = 0; i < out.length; i++) {
    const d = out[i]; d.v = null;
    if (!d.s) continue;
    let j = i; while (j - 1 > d.seg && j - 1 >= 0 && out[j - 1].t >= d.t - 200 && out[j - 1].s) j--;
    if (j === i && i - 1 > d.seg && i - 1 >= 0 && out[i - 1].s) j = i - 1;
    if (j === i || d.t <= out[j].t) continue;
    const q = (x) => (d.riding ? sub(x.f.E, centre(x.s)) : x.f.E), span = (d.t - out[j].t) / 1000, a = q(d), b = q(out[j]);
    d.v = [(a[0] - b[0]) / span, (a[1] - b[1]) / span, (a[2] - b[2]) / span];
    const fx = d.f.lx - d.f.ex, fz = d.f.lz - d.f.ez, fl = Math.hypot(fx, fz);
    d.side = fl > 1e-6 ? (d.v[0] * -fz + d.v[2] * fx) / fl : 0;
    d.rise = d.v[1];
    if (d.dist !== undefined && out[j].s) { const rj = len(sub(out[j].f.E, centre(out[j].s))); d.ddist = (d.dist - rj) / span; }
  }
  return out;
}

// ---------------------------------------------------------------- the zigzag rule

/** Lobes of a signal over the frames `use` allows; a break (a cut, a left-out frame) ends a lobe and a segment. */
function lobes(ds, value, use, thr, travel) {
  const raw = []; let cur = null, segment = 0;
  for (let i = 0; i < ds.length; i++) {
    const d = ds[i], x = use(d) ? value(d) : null;
    if (x === null || x === undefined || (i > 0 && ds[i].seg !== ds[i - 1].seg)) { if (cur) raw.push(cur); cur = null; segment++; if (x === null || x === undefined) continue; }
    const sign = x >= thr ? 1 : x <= -thr ? -1 : 0, dt = i > 0 ? Math.max(0, (d.t - ds[i - 1].t) / 1000) : 0;
    if (sign === 0) { if (cur) cur.end = d.t; continue; }
    if (cur && cur.sign !== sign) { raw.push(cur); cur = null; }
    if (!cur) cur = { sign, start: d.t, end: d.t, travel: 0, segment };
    cur.end = d.t; cur.travel += Math.abs(x) * dt;
  }
  if (cur) raw.push(cur);
  const kept = [];
  for (const l of raw.filter((l) => l.travel >= travel)) {
    const last = kept.at(-1);
    if (last && last.sign === l.sign && last.segment === l.segment) { last.end = l.end; last.travel += l.travel; } else kept.push({ ...l });
  }
  return kept;
}
/** Reversals: a lobe followed by one of the other sign; a zigzag: two reversals less than 3 s apart, counted once. */
export function zigzags(ls) {
  const rev = [];
  for (let k = 1; k < ls.length; k++) if (ls[k].sign !== ls[k - 1].sign && ls[k].segment === ls[k - 1].segment) rev.push({ k, t: ls[k].start, segment: ls[k].segment });
  const events = [];
  for (let i = 0; i + 1 < rev.length;) {
    const a = rev[i], b = rev[i + 1];
    if (b.k === a.k + 1 && b.segment === a.segment && b.t - a.t < 3000) { events.push({ start: ls[a.k - 1].start, end: ls[b.k].end }); i += 2; } else i++;
  }
  return events;
}

// ---------------------------------------------------------------- one scene, one variant

/** Runs of consecutive frames (of `ds`) that `bad` flags, as time ranges. */
function ranges(ds, bad) {
  const out = []; let cur = null;
  for (const d of ds) {
    if (!bad(d)) { if (cur) out.push(cur); cur = null; continue; }
    if (cur) cur.end = d.t; else cur = { start: d.t, end: d.t };
  }
  if (cur) out.push(cur);
  return out;
}

const TICK_S = 0.05;
/** The scene's window from the runner's scene.json (`align`): `{ startTick, endTick }`, or null when it has none. */
export function sceneWindow(record) {
  const a = record?.align;
  return Number.isFinite(a?.startTick) && Number.isFinite(a?.lengthS) ? { startTick: a.startTick, endTick: a.startTick + a.lengthS / TICK_S } : null;
}

/** The scorecard of one log: every measure and detector, with the time ranges each one flags. With `window`, only the
 *  rows whose tick lies in it. */
export function scoreLog(log, scene = null, window = null) {
  if (window) { const k = log.frame.indexOf('tick'); log = { ...log, rows: log.rows.filter((r) => r[k] >= window.startTick && r[k] <= window.endTick) }; }
  const frames = parseLog(log);
  if (!frames.length) return null;
  const t0 = frames[0].t;
  const modeName = scene?.camera?.mode ?? (Object.entries(MODES).find(([, v]) => v === mostCommon(frames.map((f) => f.mode)))?.[0] ?? 'follow');
  // the runner names bodies as the Soul client does (`<hex>-<n>`); the page logs its own form of them (`v2_<hex>_<n>`,
  // with a letter a, b or c when the page gave the body a default look: take-bodies.ts entityWithLook)
  const known = new Map((log.bodies ?? []).map((b) => [bodyKey(b), b]));
  const mode = MODES[modeName], bySeat = Object.fromEntries(Object.entries(log.bodies_by_seat ?? {}).map(([k, b]) => [k, known.get(bodyKey(b)) ?? b]));
  const subjectId = scene?.camera?.subject ? bySeat[scene.camera.subject] ?? null : null;
  const groupIds = scene?.camera?.group ? (scene.camera.group.every((g) => bySeat[g]) ? scene.camera.group.map((g) => bySeat[g]) : 'all') : null;
  const pick = (f) => ({ subject: mode === MODES.follow && subjectId ? subjectId : f.order[0] ?? null, group: groupIds === 'all' ? f.order : groupIds });
  const cuts = findCuts(frames), ds = derive(frames, pick, cuts);
  const valid = (d) => d.f.user === 0 && d.f.n >= 1 && d.f.mode === mode && !!d.s;
  const V = ds.filter(valid), seconds = (a) => a.reduce((x, d, i) => x + (i ? Math.min(500, d.f.dt) : 0), 0) / 1000;
  const total = (frames.at(-1).t - t0) / 1000, minutes = Math.max(total, 1e-6) / 60;
  const landscape = (d) => (scene?.shape ? scene.shape === 'landscape' : d.f.aspect >= 1);
  const out = { window, frames: frames.length, seconds: total, valid: V.length, left: { user: seconds(ds.filter((d) => d.f.user !== 0)), 'wrong-mode': seconds(ds.filter((d) => d.f.user === 0 && d.f.mode !== mode)), 'no-subject': seconds(ds.filter((d) => d.f.user === 0 && d.f.mode === mode && !d.s)) }, measures: {}, ranges: {} };
  const share = (num, den) => ({ value: den ? num / den : NaN, num, den });

  // overhead: over 50 degrees down; the share over 35 is printed beside it
  const notRiding = V.filter((d) => !d.riding), over = (down, deg, d) => down > deg && d.f.high === 0;
  const overShare = (fs, down) => ({ ...share(fs.filter((d) => over(down(d), 50, d)).length, fs.length), over35: fs.length ? fs.filter((d) => over(down(d), 35, d)).length / fs.length : NaN });
  out.measures.overhead = { ...overShare(notRiding, (d) => d.down), high: V.length ? V.filter((d) => d.f.high === 1).length / V.length : NaN };
  out.measures.overhead.marked = modeName === 'follow' && out.measures.overhead.high > 0.1;
  out.ranges.overhead = ranges(V, (d) => !d.riding && over(d.down, 50, d));
  if (groupIds) out.measures['overhead-group'] = overShare(notRiding.filter((d) => d.group), (d) => d.group.down);

  // forced climbs
  const climbs = [];
  for (let i = 0; i < V.length; i++) {
    const d = V[i]; let low = null;
    for (let j = i - 1; j >= 0 && V[j].t >= d.t - 2000; j--) if (!low || V[j].H < low.H) low = V[j];
    if (!low || d.H - low.H < 2.0) continue;
    if (cuts.cuts.some((c) => frames[c].t > d.t - 2000 && frames[c].t <= d.t)) continue;
    const chosen = d.f.high === 1 && V.filter((x) => x.t >= low.t - 2000 && x.t <= low.t).every((x) => x.visible) && V[0].t <= low.t - 2000;
    if (chosen) continue;
    if (climbs.length && d.t - climbs.at(-1).end < 2000) climbs.at(-1).end = d.t; else climbs.push({ start: low.t, end: d.t });
  }
  out.measures['forced-climbs'] = { value: climbs.length, perMinute: climbs.length / minutes };
  out.ranges['forced-climbs'] = climbs;

  // zigzags
  const zs = [...zigzags(lobes(ds, (d) => d.side, valid, 0.15, 0.10)), ...zigzags(lobes(ds, (d) => d.rise, valid, 0.10, 0.10))].sort((a, b) => a.start - b.start);
  out.measures.zigzags = { value: zs.length, perMinute: zs.length / minutes };
  out.ranges.zigzags = zs;

  // head outside
  out.measures['head-outside'] = share(V.filter((d) => !d.headIn).length, V.length);
  out.ranges['head-outside'] = ranges(V, (d) => !d.headIn);
  if (groupIds) { const g = V.filter((d) => d.group); out.measures['head-outside-any'] = share(g.filter((d) => d.group.anyOut).length, g.length); }

  // good angle
  const behindSince = new Map();
  const behindRuns = (group) => {
    behindSince.clear(); let start = null, prev = null;
    for (const d of V) {
      const behind = group && d.group && groupStill(d, prev) ? d.group.behindShare > 0.5 : d.face > 120;
      if (!behind || (prev && prev.seg !== d.seg)) start = behind ? d.t : null; else start ??= d.t;
      if (behind) behindSince.set(d, start);
      prev = d;
    }
  };
  const good = (d, group) => {
    const high = d.f.high === 1, half = high ? 0.5 : 1;
    if (!d.visible) return false;
    if (group) { if (!d.group || d.group.headInShare < 0.8) return false; } else if (!d.headIn) return false;
    const down = group ? d.group.down : d.down;
    if (!high) { if (d.riding ? down < -30 || down > 45 : down < -10 || down > 25) return false; }
    const size = group ? d.group.size : d.size, [lo, hi] = d.riding ? [0.02, 0.6] : group ? [0.08, 0.8] : landscape(d) ? [0.12, 0.8] : [0.08, 0.6];
    // a close shot taken on purpose (C17) has no upper bound on size: head and shoulders is what it is for
    if (size < lo * half || (size > hi && !(allowClose && CLOSE_SHOTS.has(d.f.shotName)))) return false;
    if (!d.riding && behindSince.has(d) && d.t - behindSince.get(d) > 6000) return false;
    return true;
  };
  behindRuns(false);
  let allowClose = false; const strict = V.filter((d) => good(d, false)).length; allowClose = true;
  const goodS = V.filter((d) => good(d, false));
  out.measures['good-angle'] = { ...share(goodS.length, V.length), withoutCloseAllowance: V.length ? strict / V.length : NaN };
  // hidden by another Soul (C17): the log's hidden test casts against the world only, so a body standing in the
  // line from the eye to the followed head or torso is counted here, from the positions the log holds
  const crowd = V.filter((d) => coveredBySoul(d));
  out.measures['hidden-by-soul'] = share(crowd.length, V.length);
  out.ranges['hidden-by-soul'] = ranges(V, (d) => coveredBySoul(d));
  out.ranges['good-angle'] = ranges(V, (d) => !good(d, false));
  if (groupIds) { behindRuns(true); const g = V.filter((d) => d.group); out.measures['good-angle-group'] = share(g.filter((d) => good(d, true)).length, g.length); }

  // sky, outdoors
  const indoors = (d) => (d.s.inF !== -1 ? d.s.inF === 1 : scene?.space === 'indoors' ? true : scene?.space === 'outdoors' ? false : null);
  const outside = V.filter((d) => indoors(d) === false);
  out.measures.sky = { ...share(outside.filter((d) => d.skyF === 1).length, outside.filter((d) => d.skyF !== -1).length), unknownIndoors: V.filter((d) => indoors(d) === null).length };
  out.ranges.sky = ranges(outside, (d) => d.skyF === 0);

  // cuts: all frames
  const cutTimes = cuts.cuts.map((i) => frames[i].t), limit = modeName === 'broadcast' ? 6000 : 8000;
  const gaps = cutTimes.slice(1).map((t, k) => t - cutTimes[k]);
  const jump = cuts.cuts.filter((i) => {
    const a = ds[i - 1], b = ds[i];
    if (!a?.s || !b?.s || a.s.body !== b.s.body) return false;
    const ratio = Math.max(a.size, b.size) / Math.max(1e-6, Math.min(a.size, b.size));
    return Math.abs(wrap(b.bearing - a.bearing)) < 30 && a.size > 0 && b.size > 0 && ratio < 1.5;
  });
  out.measures.cuts = { value: cutTimes.length, perMinute: cutTimes.length / minutes, shortestGap: gaps.length ? Math.min(...gaps) / 1000 : NaN, underLimit: gaps.filter((g) => g < limit).length, jumpCuts: jump.length, limit: limit / 1000 };
  out.ranges.cuts = gaps.flatMap((g, k) => (g < limit ? [{ start: cutTimes[k], end: cutTimes[k + 1] }] : [])).concat(jump.map((i) => ({ start: frames[i].t, end: frames[i].t })));

  // cost
  const costs = frames.map((f) => f.cost);
  out.measures.cost = { value: costs.reduce((a, b) => a + b, 0) / costs.length, p95: quantile(costs, 0.95), dt: frames.slice(1).reduce((a, f) => a + f.dt, 0) / Math.max(1, frames.length - 1) };
  out.ranges.cost = [];

  // detectors
  const glides = [];
  {
    const S = ds.filter((d) => d.s && d.f.user === 0 && d.f.mode === mode);
    let i = 0;
    while (i < S.length - 1) {
      let dir = 0, acc = 0, ext = 0, extAt = i, j = i + 1;
      for (; j < S.length && S[j].seg === S[i].seg; j++) {
        acc += wrap(S[j].bearing - S[j - 1].bearing);
        if (!dir && Math.abs(acc) > 2) dir = Math.sign(acc);
        if (dir && acc * dir >= ext) { ext = acc * dir; extAt = j; }
        if (dir && ext - acc * dir > 5) break;
      }
      if (extAt > i && ext >= 60 && S[extAt].t - S[i].t >= 4000) {
        const span = S.slice(i, extAt + 1), hidden = span.filter((d) => !d.visible).length / span.length;
        let cam = 0, subj = 0; for (let k = 1; k < span.length; k++) { cam += len(sub(span[k].f.E, span[k - 1].f.E)); subj += len(sub(centre(span[k].s), centre(span[k - 1].s))); }
        if (hidden >= 0.3 || cam >= 2 * subj) glides.push({ start: S[i].t, end: S[extAt].t });
      }
      i = Math.max(i + 1, extAt);
    }
  }
  out.measures.glide = { value: glides.length }; out.ranges.glide = glides;
  const riderFrame = (d) => d.s && d.riding && d.f.user === 0, jut = zigzags(lobes(ds, (d) => d.ddist, riderFrame, 0.3, 0.5));
  // each jolt counts; a zigzag of dist counts when no jolt falls in it
  const jolts = joltsOf(ds, riderFrame), slow = jut.filter((z) => !jolts.some((j) => j.end >= z.start && j.start <= z.end));
  out.measures.jutting = { value: jolts.length + slow.length, jolts: jolts.length }; out.ranges.jutting = [...slow, ...jolts].sort((a, b) => a.start - b.start);
  const sampledBlocked = frames.some((f) => f.blocked === 0 || f.blocked === 1), passes = [];
  // `blocked` is the line from the last sampled eye to this one: a cut on any frame since that sample is the camera
  // being set down, not a pass through what lies between (C12)
  const cutSince = (i) => { for (let j = i; j >= 0; j--) { if (cuts.isCut[j]) return true; if (j < i && frames[j].blocked !== -1) return false; } return false; };
  for (let i = 0; i < frames.length; i++) if (frames[i].blocked === 1 && !cutSince(i)) { const t = frames[i].t; if (passes.length && t - passes.at(-1).end < 1000) passes.at(-1).end = t; else passes.push({ start: t, end: t }); }
  out.measures['wall-pass'] = { value: sampledBlocked ? passes.length : NaN }; out.ranges['wall-pass'] = passes;

  for (const k of Object.keys(out.ranges)) out.ranges[k] = out.ranges[k].map((r) => ({ start: (r.start - t0) / 1000, end: (r.end - t0) / 1000 }));
  out.mode = modeName;
  return out;
}
/** Jolts: dist changing by 0.5 m or more in under 0.3 s, toward or away, with no cut; jolts less than 1 s apart are one. */
export function joltsOf(ds, use) {
  const out = [];
  for (let i = 1; i < ds.length; i++) {
    const d = ds[i];
    if (!use(d) || d.dist === undefined) continue;
    let from = null;
    for (let j = i - 1; j >= 0 && d.t - ds[j].t < 300 && ds[j].seg === d.seg && use(ds[j]) && ds[j].dist !== undefined; j--) if (Math.abs(d.dist - ds[j].dist) >= 0.5) { from = ds[j]; break; }
    if (!from) continue;
    if (out.length && d.t - out.at(-1).end < 1000) out.at(-1).end = d.t; else out.push({ start: from.t, end: d.t });
  }
  return out;
}
export const bodyKey = (id) => String(id).toLowerCase().replace(/^v2_/, '').replace(/_[abc]$/, '').replace(/_/g, '-');
function groupStill(d, prev) {
  if (!prev?.group) return true;
  const span = (d.t - prev.t) / 1000; if (!(span > 0)) return true;
  return d.group.members.every((m) => { const p = prev.group.members.find((x) => x.body === m.body); return !p || Math.hypot(m.px - p.px, m.pz - p.pz) / span < 0.2; });
}
function mostCommon(xs) { const c = new Map(); for (const x of xs) c.set(x, (c.get(x) ?? 0) + 1); return [...c].sort((a, b) => b[1] - a[1])[0]?.[0]; }

// ---------------------------------------------------------------- printing

/** How each measure prints, and how bad a scene is by it (higher is worse). */
const SHOWN = [
  ['overhead', 'Overhead time, over 50°', (m) => pct(m.value) + ` (over 35° ${pct(m.over35)}` + (Number.isFinite(m.high) ? `, high ${pct(m.high)}${m.marked ? ' !' : ''}` : '') + ')', (m) => m.value],
  ['overhead-group', 'Overhead time, group', (m) => `${pct(m.value)} (over 35° ${pct(m.over35)})`, (m) => m.value],
  ['forced-climbs', 'Forced climbs', (m) => `${m.value} (${num(m.perMinute)}/min)`, (m) => m.perMinute],
  ['zigzags', 'Zigzags', (m) => `${m.value} (${num(m.perMinute)}/min)`, (m) => m.perMinute],
  ['head-outside', 'Head outside the frame', (m) => pct(m.value), (m) => m.value],
  ['head-outside-any', 'Head outside, any member', (m) => pct(m.value), (m) => m.value],
  ['good-angle', 'Good-angle time', (m) => pct(m.value) + (Number.isFinite(m.withoutCloseAllowance) && Math.abs(m.withoutCloseAllowance - m.value) > 5e-4 ? ` (${pct(m.withoutCloseAllowance)} without the close-shot allowance)` : ''), (m) => 1 - m.value],
  ['hidden-by-soul', 'Another Soul in the line', (m) => pct(m.value), (m) => m.value],
  ['good-angle-group', 'Good-angle time, group', (m) => pct(m.value), (m) => 1 - m.value],
  ['sky', 'Horizon or sky, outdoors', (m) => pct(m.value), (m) => 1 - m.value],
  ['cuts', 'Cuts', (m) => `${m.value} (${num(m.perMinute)}/min, gap ${num(m.shortestGap)} s, ${m.underLimit} under ${m.limit} s, ${m.jumpCuts} jump)`, (m) => m.underLimit + m.jumpCuts + m.perMinute / 10],
  ['cost', 'Camera cost, ms', (m) => `${num(m.value, 3)} mean, ${num(m.p95, 3)} p95 (dt ${num(m.dt, 1)})`, (m) => m.value],
  ['glide', 'Detector: glide', (m) => String(m.value), (m) => m.value],
  ['jutting', 'Detector: jutting', (m) => `${m.value}${m.jolts ? ` (${m.jolts} single jolt${m.jolts === 1 ? '' : 's'})` : ''}`, (m) => m.value],
  ['wall-pass', 'Detector: wall pass', (m) => (Number.isFinite(m.value) ? String(m.value) : 'n/a'), (m) => m.value],
];
const pct = (v) => (Number.isFinite(v) ? (100 * v).toFixed(1) + '%' : 'n/a');
const num = (v, d = 2) => (Number.isFinite(v) ? v.toFixed(d) : 'n/a');
const pad = (s, n) => (s.length >= n ? s : s + ' '.repeat(n - s.length));
const span = (r) => (r.end - r.start < 0.05 ? `${r.start.toFixed(1)}s` : `${r.start.toFixed(1)}-${r.end.toFixed(1)}s`);

/** Pooled totals over scenes for one variant. */
function totals(cards) {
  const t = {}, sum = (k, f) => cards.reduce((a, c) => a + (c.measures[k] ? f(c.measures[k], c) : 0), 0);
  const minutes = cards.reduce((a, c) => a + c.seconds / 60, 0) || 1e-6;
  for (const k of ['overhead', 'overhead-group', 'head-outside', 'head-outside-any', 'good-angle', 'good-angle-group', 'sky', 'hidden-by-soul']) {
    const den = sum(k, (m) => m.den ?? 0); if (cards.some((c) => c.measures[k])) t[k] = { value: den ? sum(k, (m) => m.num ?? 0) / den : NaN };
    if (t[k] && k.startsWith('overhead')) t[k].over35 = den ? sum(k, (m) => (m.over35 * m.den) || 0) / den : NaN;
  }
  if (t['good-angle']) { const den = sum('good-angle', (m) => m.den ?? 0); t['good-angle'].withoutCloseAllowance = den ? sum('good-angle', (m) => (m.withoutCloseAllowance * m.den) || 0) / den : NaN; }
  if (t.overhead) { const v = cards.reduce((a, c) => a + c.valid, 0); t.overhead.high = v ? sum('overhead', (m, c) => (Number.isFinite(m.high) ? m.high * c.valid : 0)) / v : NaN; }
  for (const k of ['forced-climbs', 'zigzags']) t[k] = { value: sum(k, (m) => m.value), perMinute: sum(k, (m) => m.value) / minutes };
  const cutN = sum('cuts', (m) => m.value), gaps = cards.map((c) => c.measures.cuts.shortestGap).filter(Number.isFinite);
  t.cuts = { value: cutN, perMinute: cutN / minutes, shortestGap: gaps.length ? Math.min(...gaps) : NaN, underLimit: sum('cuts', (m) => m.underLimit), jumpCuts: sum('cuts', (m) => m.jumpCuts), limit: '6/8' };
  const frames = cards.reduce((a, c) => a + c.frames, 0);
  t.cost = { value: sum('cost', (m, c) => m.value * c.frames) / frames, p95: Math.max(...cards.map((c) => c.measures.cost.p95)), dt: sum('cost', (m, c) => m.dt * c.frames) / frames };
  for (const k of ['glide', 'jutting']) t[k] = { value: sum(k, (m) => m.value), jolts: sum(k, (m) => m.jolts ?? 0) };
  const walls = cards.filter((c) => Number.isFinite(c.measures['wall-pass'].value));
  t['wall-pass'] = { value: walls.length ? walls.reduce((a, c) => a + c.measures['wall-pass'].value, 0) : NaN };
  return t;
}

function printTable(title, byVariant, variants, out) {
  out.push(`\n== ${title}`);
  const rows = SHOWN.filter(([k]) => variants.some((v) => byVariant[v]?.measures?.[k] ?? byVariant[v]?.[k]))
    .map(([k, name, show]) => [name, ...variants.map((v) => { const m = byVariant[v]?.measures?.[k] ?? byVariant[v]?.[k]; return m ? show(m) : '-'; })]);
  const widths = [0, ...variants].map((_, c) => Math.max(c ? variants[c - 1].length : 0, ...rows.map((r) => r[c].length)) + 2);
  for (const r of [['', ...variants], ...rows]) out.push(r.map((x, c) => pad(x, widths[c])).join('').trimEnd());
}

export function report(entries, cat) {
  const out = [], scenes = new Map();
  for (const e of entries) { if (!scenes.has(e.scene)) scenes.set(e.scene, {}); scenes.get(e.scene)[e.variant] = e.card; }
  const variants = [...new Set(entries.map((e) => e.variant))].sort((a, b) => (a === 'old' ? -1 : b === 'old' ? 1 : a.localeCompare(b)));
  const order = [...scenes.keys()].sort((a, b) => (cat.scenes.findIndex((s) => s.id === a) + 1 || 1e9) - (cat.scenes.findIndex((s) => s.id === b) + 1 || 1e9) || a.localeCompare(b));
  for (const id of order) {
    const by = scenes.get(id), any = Object.values(by)[0], sc = cat.scenes.find((s) => s.id === id);
    printTable(`${id}${sc ? ` (${sc.set}, ${sc.camera.mode}, ${sc.shape})` : ''}: ${num(any.seconds, 1)} s${any.window ? '' : ' (whole log: no scene.json window beside it)'}, ${variants.map((v) => by[v] ? `${v} ${by[v].valid}/${by[v].frames} valid, left out ${Object.entries(by[v].left).filter(([, s]) => s > 0.05).map(([k, s]) => `${k} ${s.toFixed(1)} s`).join(', ') || 'none'}` : `${v} missing`).join('; ')}`, by, variants, out);
  }
  const whole = entries.filter((e) => !e.card.window).length;
  if (whole) out.push(`\nNote: ${whole} log${whole === 1 ? '' : 's'} scored whole, with no scene.json window beside ${whole === 1 ? 'it' : 'them'}: setup time before the scene counts.`);
  const tot = Object.fromEntries(variants.map((v) => [v, totals(entries.filter((e) => e.variant === v).map((e) => e.card))]));
  printTable(`Total over ${scenes.size} scene${scenes.size === 1 ? '' : 's'}`, tot, variants, out);
  out.push('\n== Ten worst scenes per measure');
  for (const [k, name, show, bad] of SHOWN) {
    for (const v of variants) {
      const rows = entries.filter((e) => e.variant === v && e.card.measures[k] && Number.isFinite(bad(e.card.measures[k])) && bad(e.card.measures[k]) > 0)
        .sort((a, b) => bad(b.card.measures[k]) - bad(a.card.measures[k])).slice(0, 10);
      if (!rows.length) continue;
      out.push(`\n${name} (${v}):`);
      for (const e of rows) {
        const rs = e.card.ranges[k.replace(/-(group|any)$/, '')] ?? [], longest = [...rs].sort((a, b) => b.end - b.start - (a.end - a.start)).slice(0, 4).sort((a, b) => a.start - b.start);
        out.push(`  ${pad(e.scene, 30)} ${pad(show(e.card.measures[k]), 46)} ${longest.map(span).join(', ')}${rs.length > longest.length ? ` (+${rs.length - longest.length})` : ''}`);
      }
    }
  }
  return out.join('\n');
}

export function scoreFiles(paths, cat = loadCatalogue()) {
  const ids = new Set(cat.scenes.map((s) => s.id)), entries = [];
  for (const { file, log } of listLogs(paths)) {
    let scene = log.scene;
    if (!scene) for (let d = dirname(file); d !== dirname(d); d = dirname(d)) if (ids.has(basename(d))) { scene = basename(d); break; }
    scene ??= basename(file).replace(/\.json$/, '');
    const variant = log.variant ?? basename(file).split('.')[0];
    let record = null; try { record = JSON.parse(readFileSync(join(dirname(file), 'scene.json'), 'utf8')); } catch { /* scored whole */ }
    const card = scoreLog(log, cat.scenes.find((s) => s.id === scene) ?? null, sceneWindow(record));
    if (card) entries.push({ file, scene, variant, card });
  }
  return entries;
}

// ---------------------------------------------------------------- the Broadcast rundown (#6505)
// The live director's yardstick: what a Broadcast take showed, from the page's rundown (`window.__soulsRundown`, one
// record per framing, apps/web/src/WorldBroadcast.ts), the scene's scripted `events` and the take's scene.json (its
// start, the seats' body ids, the commands' answers). README.md "The yardstick" has the table and its targets.

/** The answer to a command says the world refused it (reel.mjs `receiptState`). */
const refused = (a) => a?.ok === false || a?.phase === 'refused' || a?.phase === 'unread' || ['refused', 'unread'].includes(a?.receipt?.answers?.at(-1)?.answer);
/** Whether each scripted event was staged in this take: the step that begins it was sent and not refused, its answer
 *  nor its last receipt (a setup step that begins it: staged, as the take was). Without the take's commands every event counts as staged. → {name: true | reason} */
export function eventsStaged(scene, record) {
  const out = {};
  for (const e of scene.events ?? []) {
    const step = (scene.steps ?? []).findIndex((x) => x.event === e.name);
    if (!record?.commands) { out[e.name] = true; continue; }
    // (a setup step that begins it, as a ride boarded before the take: setup either stages or the scene fails)
    if (step < 0 && (scene.setup ?? []).some((x) => x.event === e.name)) { out[e.name] = true; continue; }
    const sent = record.commands.filter((c) => c.step === step && c.who === scene.steps[step]?.who);
    const first = sent.find((c) => 'words' in c || 'error' in c), last = sent.findLast((c) => 'receipt' in c);
    out[e.name] = step < 0 ? 'no step begins it' : !first ? 'its step was never sent' : first.error ? `error: ${first.error}` : refused(first.answer) ? `refused: ${first.answer?.code ?? first.answer?.message ?? 'no reason'}` : last?.state === 'refused' ? `refused: ${last.answer?.code ?? 'by its receipt'}` : true;
  }
  return out;
}
const median = (v) => quantile(v, 0.5);
/** The camera's bearing round what it looks at, in 45° steps (0 to 7). */
const side = (r) => ((Math.round(Math.atan2(r.eye0[2] - r.look0[2], r.eye0[0] - r.look0[0]) / (Math.PI / 4)) % 8) + 8) % 8;
/** Runs of three alike in a row in `xs` (each run of n counts n - 2). */
const threes = (xs) => xs.reduce((n, x, i) => n + (i >= 2 && x === xs[i - 1] && x === xs[i - 2] ? 1 : 0), 0);

/** The yardstick's numbers for one Broadcast take. `rundown` is the take's `<variant>.rundown.json` ({rundown, cost}) or
 *  the records alone; `scene` the catalogue's scene (its `events`, `souls`, `length_s`); `record` its scene.json
 *  (`startMs`, `bodies_by_seat`, `commands`). Times are seconds on the scene's clock; only the scene's window counts. */
export function scoreRundown(rundown, scene, record) {
  const list = Array.isArray(rundown) ? rundown : rundown?.rundown ?? [], cost = Array.isArray(rundown) ? [] : rundown?.cost ?? [];
  const L = scene.length_s, start = (record?.startMs ?? 0) / 1000;
  const seatOf = new Map(Object.entries(record?.bodies_by_seat ?? {}).map(([seat, id]) => [bodyKey(id), seat]));
  // the records in the window, clipped to it, with their Souls as seats
  const shots = list.map((r) => ({ ...r, a: Math.max(0, r.t0 - start), b: Math.min(L, r.t1 - start), seats: [...new Set(r.souls.map((id) => seatOf.get(bodyKey(id)) ?? bodyKey(id)))] }))
    .filter((r) => r.b > r.a);
  const staged = eventsStaged(scene, record), events = (scene.events ?? []).map((e) => ({ ...e, staged: staged[e.name] === true, to: Math.min(L, e.to) }));
  const live = events.filter((e) => e.staged);
  const at = (t) => shots.find((r) => r.a <= t && t < r.b) ?? null;
  // social share: on a 0.1 s grid, of the time a social event is live, the time a shot shows a Soul of one
  let socialLive = 0, socialShown = 0;   // tenths of a second
  for (let k = 0; k < L * 10; k++) {
    const t = (k + 0.5) / 10, now = live.filter((e) => e.tier === 1 && e.from <= t && t < e.to);
    if (!now.length) continue;
    socialLive++;
    const r = at(t);
    if (r && now.some((e) => e.souls.some((s) => r.seats.includes(s)))) socialShown++;
  }
  socialLive /= 10; socialShown /= 10;
  // time to cover each staged event: to the first shot of 4 s or more with one of its Souls (0 when one is running)
  const cover = live.map((e) => {
    const r = shots.find((x) => x.b - x.a >= 4 - 1e-6 && x.b > e.from && x.a < e.to && e.souls.some((s) => x.seats.includes(s)));
    return { name: e.name, s: r ? +Math.max(0, r.a - e.from).toFixed(2) : null };
  });
  const delays = cover.map((c) => c.s ?? Infinity);
  // repeats: key, scale and side all seen in the 3 minutes before. #6977: a record that opens with no cut, of the same
  // key, at the scale and side of the record before it is that shot going on, not a return to it: its side is read at
  // its first frame (where the shot before it ended) and its scale 2 s in, before a zoom of 4 to 5 s lands. It is not a
  // shot of the repeat index, counted or counting.
  const own = shots.filter((r, i) => !(i > 0 && !r.cut && r.key === shots[i - 1].key && r.scale === shots[i - 1].scale && side(r) === side(shots[i - 1])));
  const repeats = own.filter((r, i) => own.slice(0, i).some((q) => r.a - q.a <= 180 && q.key === r.key && q.scale === r.scale && side(q) === side(r))).length;
  // early returns: the same set of Souls back within 120 s of leaving the screen, none of theirs beginning between
  let early = 0; const returns = [];
  shots.forEach((r, i) => {
    if (!r.seats.length) return;
    const set = [...r.seats].sort().join(',');
    const j = shots.findLastIndex((q, k) => k < i && [...q.seats].sort().join(',') === set);
    if (j < 0 || j === i - 1) return;
    const left = shots[j].b;
    if (r.a - left >= 120) return;
    if (events.some((e) => e.from > left && e.from <= r.a && e.souls.some((s) => r.seats.includes(s)))) return;
    early++; returns.push({ souls: set, left: +left.toFixed(1), back: +r.a.toFixed(1) });
  });
  const air = shots.reduce((n, r) => n + r.b - r.a, 0) || 1e-9, n = shots.length || 1e-9;
  const scales = shots.map((r) => r.scale), moving = shots.filter((r) => r.move !== 'still');
  const share = (f) => shots.filter(f).length / n;
  const seatAir = Object.fromEntries(scene.souls.map((s) => [s, +(shots.filter((r) => r.seats.includes(s)).reduce((t, r) => t + r.b - r.a, 0) / L).toFixed(3)]));
  const cuts = shots.filter((r) => r.cut && r.a > 0);
  const close = cuts.filter((r, i) => i > 0 && r.a - cuts[i - 1].a < 6).length;
  // the records cover the take: each closes when the next opens (A2), each with a scale and a move
  const joins = list.slice(1).map((r, i) => r.t0 - list[i].t1);
  return {
    shots: shots.length, seconds: +air.toFixed(1),
    notStaged: events.filter((e) => !e.staged).map((e) => ({ name: e.name, why: staged[e.name] })),
    socialShare: socialLive ? socialShown / socialLive : NaN, socialLiveS: +socialLive.toFixed(1),
    cover, coverMedian: median(delays), coverWithin15: delays.length ? delays.filter((d) => d <= 15).length / delays.length : NaN,
    repeatIndex: repeats / (own.length || 1e-9), repeats, goingOn: shots.length - own.length,
    earlyReturns: early, returns,
    scaleMix: { AW: share((r) => r.scale === 'A' || r.scale === 'W'), M: share((r) => r.scale === 'M'), C: share((r) => r.scale === 'C'), threes: threes(scales) },
    moving: { shots: moving.length / n, air: moving.reduce((t, r) => t + r.b - r.a, 0) / air, stillThrees: threes(shots.map((r) => (r.move === 'still' ? 's' : `m${r.a}`))) },
    cast: { shown: scene.souls.filter((s) => shots.some((r) => r.seats.includes(s))).length / scene.souls.length, air: seatAir },
    cutsUnder6: close, over30: shots.filter((r) => r.b - r.a > 30).length,
    cost: { mean: cost.length ? cost.reduce((a, b) => a + b, 0) / cost.length : NaN, p95: quantile(cost, 0.95), frames: cost.length },
    rundown: { records: list.length, gaps: joins.filter((d) => d > 1e-6).length, overlaps: joins.filter((d) => d < -1e-6).length, unscaled: list.filter((r) => !r.scale).length, unmoved: list.filter((r) => !r.move).length },
  };
}

/** The yardstick's table for one or more takes side by side (names in order). */
export function printRundown(cards, names = Object.keys(cards)) {
  const secs = (v) => (v === Infinity ? 'never' : Number.isFinite(v) ? `${v.toFixed(1)} s` : 'n/a');
  const rows = [
    ['Social share', (c) => `${pct(c.socialShare)} of ${num(c.socialLiveS, 0)} s`],
    ['Time to cover, median', (c) => secs(c.coverMedian)],
    ['Covered within 15 s', (c) => pct(c.coverWithin15)],
    ['Time to cover, each', (c) => c.cover.map((x) => `${x.name} ${x.s === null ? 'never' : x.s}`).join(', ')],
    ["Repeat index", (c) => `${pct(c.repeatIndex)} (${c.repeats} of ${c.shots - (c.goingOn ?? 0)})`],
    ['Early returns', (c) => String(c.earlyReturns)],
    ['Scale mix A+W / M / C', (c) => `${pct(c.scaleMix.AW)} / ${pct(c.scaleMix.M)} / ${pct(c.scaleMix.C)}, ${c.scaleMix.threes} three alike`],
    ['Moving shots, by shots / air', (c) => `${pct(c.moving.shots)} / ${pct(c.moving.air)}, ${c.moving.stillThrees} three still`],
    ['Cast shown', (c) => `${pct(c.cast.shown)}: ${Object.entries(c.cast.air).map(([s, v]) => `${s} ${pct(v)}`).join(' ')}`],
    ['Cuts under 6 s apart; shots over 30 s', (c) => `${c.cutsUnder6}; ${c.over30}`],
    ['Camera cost, ms', (c) => `${num(c.cost.mean, 3)} mean, ${num(c.cost.p95, 3)} p95 (${c.cost.frames} frames)`],
    ['Shots; rundown gaps, overlaps', (c) => `${c.shots}; ${c.rundown.gaps}, ${c.rundown.overlaps} (${c.rundown.records} records, ${c.rundown.unscaled} unscaled)`],
    ['Events not staged', (c) => c.notStaged.map((e) => `${e.name} (${e.why})`).join(', ') || 'none'],
  ].map(([name, show]) => [name, ...names.map((v) => (cards[v] ? show(cards[v]) : '-'))]);
  const widths = [0, ...names].map((_, c) => Math.max(c ? names[c - 1].length : 0, ...rows.map((r) => r[c].length)) + 2);
  return [['', ...names], ...rows].map((r) => r.map((x, c) => pad(x, widths[c])).join('').trimEnd()).join('\n');
}

/** Every `<variant>.rundown.json` under `paths` with the scene.json beside it, scored. → [{dir, scene, variant, card}] */
export function scoreRundownFiles(paths, cat = loadCatalogue()) {
  const out = [];
  const walk = (p) => {
    if (statSync(p).isDirectory()) { for (const f of readdirSync(p).sort()) walk(join(p, f)); return; }
    if (!p.endsWith('.rundown.json')) return;
    let record = null; try { record = JSON.parse(readFileSync(join(dirname(p), 'scene.json'), 'utf8')); } catch { /* none */ }
    const scene = cat.scenes.find((s) => s.id === (record?.id ?? basename(dirname(p))));
    if (scene) out.push({ dir: dirname(p), scene: scene.id, variant: basename(p).replace(/\.rundown\.json$/, ''), card: scoreRundown(JSON.parse(readFileSync(p, 'utf8')), scene, record) });
  };
  for (const p of paths) walk(resolve(p));
  return out;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const paths = process.argv.slice(2);
  if (!paths.length) { console.error('usage: node tools/camera-reel/score.mjs <log.json | directory> ...'); process.exit(2); }
  const cat = loadCatalogue(), entries = scoreFiles(paths, cat), rundowns = scoreRundownFiles(paths, cat);
  if (!entries.length && !rundowns.length) { console.error(`no ${LOG_FORMAT} logs or Broadcast rundowns found`); process.exit(1); }
  if (entries.length) console.log(report(entries, cat));
  // #6505: a Broadcast take's rundown, the yardstick's table per scene
  // two takes of one variant (two runs) are told apart by their run folder's name
  for (const [id, takes] of Map.groupBy(rundowns, (r) => r.scene)) {
    const name = (t) => (takes.filter((x) => x.variant === t.variant).length > 1 ? `${t.variant} ${basename(dirname(t.dir))}` : t.variant);
    console.log(`\n== ${id}: the yardstick (rundown)\n${printRundown(Object.fromEntries(takes.map((t) => [name(t), t.card])))}`);
  }
}
