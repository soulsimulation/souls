#!/usr/bin/env node
// Stage 3 of the conference (#5269): where the world put each body through a rehearsal, read back from the world's own
// history after the run (the old page's history worker, as tools/launch-video/v2-history.mjs plays it), never from a
// client's answer or the drawn page. It judges what the stage asks:
// - both speakers' feet on the floor through their walk onto the lectern and off it (no platform, no drop);
// - no step of a speaker's body over 150 mm in one tick in those windows, and the largest turn in one tick;
// - each seated listener facing the speaker's standing place within 20 degrees.
// A missing reading is NO RESULT, never a pass. Rows are the history's own: how often a body has one is printed.
//
//   node tools/playtest/conference/poses.mjs --dir <a rehearse.mjs run folder>   → <dir>/poses.json (labels only)
import { readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { REPO_ROOT } from '../../lib/paths.mjs';

export const TICK_US = 50_000, STEP_MOST_M = 0.15, FACING_MOST_DEG = 20, FLOOR_MOST_M = 0.01;
const Q = 2 ** 30;

/** A rotation `[w, x, y, z]` (units of 2^30, the stream's) applied to `v`. */
function rotate(q, v) {
  const [w, x, y, z] = q.map((c) => c / Q), [vx, vy, vz] = v;
  const tx = 2 * (y * vz - z * vy), ty = 2 * (z * vx - x * vz), tz = 2 * (x * vy - y * vx);
  return [vx + w * tx + (y * tz - z * ty), vy + w * ty + (z * tx - x * tz), vz + w * tz + (x * ty - y * tx)];
}
const mul = (a, b) => { const [aw, ax, ay, az] = a.map((c) => c / Q), [bw, bx, by, bz] = b.map((c) => c / Q);
  return [aw * bw - ax * bx - ay * by - az * bz, aw * bx + ax * bw + ay * bz - az * by, aw * by - ax * bz + ay * bw + az * bx, aw * bz + ax * by - ay * bx + az * bw].map((c) => c * Q); };
const ONE = [Q, 0, 0, 0];

/** `id`'s frame in the world (`pos` µm, `rot`), composed up its parents in `nodes` (a Map by id). */
export function frameOf(nodes, id, depth = 0) {
  const n = nodes.get(id);
  if (!n || depth > 64) return { pos: [0, 0, 0], rot: ONE };
  const p = n.parent ? frameOf(nodes, n.parent, depth + 1) : { pos: [0, 0, 0], rot: ONE };
  const r = rotate(p.rot, n.pos);
  return { pos: [p.pos[0] + r[0], p.pos[1] + r[1], p.pos[2] + r[2]], rot: mul(p.rot, n.rot ?? ONE) };
}

/** Yaw (radians) of a rotation about +y: the way its +z points is (sin yaw, cos yaw) on x and z. */
export const yawOf = (rot) => { const f = rotate(rot, [0, 0, 1]); return Math.atan2(f[0], f[2]); };
const turn = (a, b) => { let d = Math.abs(a - b) % (2 * Math.PI); if (d > Math.PI) d = 2 * Math.PI - d; return d * 180 / Math.PI; };

/** A body sample (`[body, frame, slot, at µs, x, y, z µm, rot]`) in the world frame: metres and yaw. */
export function placed(sample, nodes) {
  const [body, frame, slot, at, x, y, z, rot] = sample, f = frameOf(nodes, frame), r = rotate(f.rot, [x, y, z]);
  return { body, frame, slot, at, p: [(f.pos[0] + r[0]) / 1e6, (f.pos[1] + r[1]) / 1e6, (f.pos[2] + r[2]) / 1e6], yaw: yawOf(mul(f.rot, rot ?? ONE)) };
}

/** Every body row in the history between `fromUs` and `toUs`, in order, with the lecture's frame at each one. */
export async function rowsIn({ history, fromUs, toUs, pkg }) {
  const { hookOnce } = await import('../observer/new-engine/stream.mjs');
  hookOnce(pkg);
  const base = pathToFileURL(resolve(history) + '/').href, self = { onmessage: null, postMessage: (m) => waiting?.(m) };
  let waiting = null;
  globalThis.self = self;
  await import(pathToFileURL(join(REPO_ROOT, 'apps/web/src/v2-engine/history-worker.ts')).href);
  const now = Math.max(toUs, Date.now() * 1000);
  const seek = (at, seq) => new Promise((ok, no) => { waiting = (m) => (m.t === 'seeked' ? ok(m.s) : no(Error(m.message))); self.onmessage({ data: { base, seq, at, now } }); });
  const rows = [], nodesAt = new Map(), refused = [];
  let at = fromUs, seq = 0, bundles = 0;
  for (; bundles < 10_000; bundles++) {
    // A bundle the replica refuses is kept as a refused span, read past a second at a time; nothing in it is a row.
    let s;
    try { s = await seek(at, ++seq); } catch (err) {
      const last = refused.at(-1), why = String(err?.message ?? err);
      if (last && last.why === why && last.toUs === at - 1e6) last.toUs = at; else refused.push({ fromUs: at, toUs: at, why });
      if ((at += 1e6) > toUs) break;
      continue;
    }
    const nodes = new Map(s.nodes.map((n) => [n.id, n]));
    for (const t of s.timeline?.transitions ?? []) {
      for (const n of t.nodes) nodes.set(n.id, n);
      for (const id of t.removed) nodes.delete(id);
      if (t.at < fromUs || t.at > toUs) continue;
      for (const smp of t.samples) if (nodes.get(smp[0])?.kind?.startsWith('souls:body')) rows.push({ ...placed(smp, nodes), parentKind: nodes.get(smp[1])?.kind ?? null });
      nodesAt.set(t.at, nodes);
    }
    if (s.next === null || s.next > toUs || s.next <= at) break;
    at = s.next;
  }
  return { rows, bundles: bundles + 1, nodesAt, refused };
}

/** The judgement, from rows and the run's own marks: `cast` = {seats: [{label, body}], lecture, benches, speakers,
 *  windows: [{label, form, startMs, endMs}]}, `floorY` and `speakerAt` (the lectern slot's world point, metres). */
export function judge({ rows, cast, floorY, speakerAt, refused = [] }) {
  const label = new Map(cast.seats.map((s) => [s.body, s.label])), byBody = new Map();
  for (const r of rows) if (label.has(r.body)) { if (!byBody.has(r.body)) byBody.set(r.body, []); byBody.get(r.body).push(r); }
  const out = { walks: [], listeners: [], verdict: 'pass', why: [] };
  const fail = (why) => { out.verdict = out.verdict === 'no-result' ? 'no-result' : 'fail'; out.why.push(why); };
  const none = (why) => { out.verdict = 'no-result'; out.why.push(why); };
  for (const w of cast.windows) {
    const body = cast.seats.find((s) => s.label === w.label)?.body, all = byBody.get(body) ?? [];
    // the window runs to 1 s after the form's done, so a last tick of the walk is not missed
    const own = all.filter((r) => r.at >= w.startMs * 1000 && r.at <= w.endMs * 1000 + 1e6);
    const res = { label: w.label, form: w.form, rows: own.length, oneTickPairs: 0, longerGaps: 0, maxStepOneTickM: 0, maxStepPerTickM: 0, maxTurnOneTickDeg: 0,
      feetY: own.length ? [Math.min(...own.map((r) => r.p[1] - floorY)), Math.max(...own.map((r) => r.p[1] - floorY))] : null, inSeat: own.filter((r) => r.slot !== null && r.frame !== cast.lecture).length };
    for (let i = 1; i < own.length; i++) {
      const a = own[i - 1], b = own[i], ticks = Math.max(1, Math.round((b.at - a.at) / TICK_US)), d = Math.hypot(...b.p.map((n, k) => n - a.p[k]));
      if (ticks === 1) { res.oneTickPairs++; res.maxStepOneTickM = Math.max(res.maxStepOneTickM, d); res.maxTurnOneTickDeg = Math.max(res.maxTurnOneTickDeg, turn(a.yaw, b.yaw)); }
      else res.longerGaps++;
      res.maxStepPerTickM = Math.max(res.maxStepPerTickM, d / ticks);
    }
    out.walks.push(res);
    if (own.length < 2) none(`${w.label} ${w.form}: ${own.length} rows in its window`);
    // a refused span reaches 1 s past its last refused seek: the next seek read a later bundle
    if (refused.some((x) => x.fromUs <= w.endMs * 1000 + 1e6 && x.toUs + 1e6 >= w.startMs * 1000)) none(`${w.label} ${w.form}: its window meets a history span the replica refused`);
    if (res.inSeat) fail(`${w.label} ${w.form}: ${res.inSeat} rows in a seat while walking`);
    if (res.feetY && Math.max(...res.feetY.map(Math.abs)) > FLOOR_MOST_M) fail(`${w.label} ${w.form}: feet ${res.feetY.map((n) => (n * 1000).toFixed(1)).join(' to ')} mm from the floor`);
    if (res.maxStepPerTickM > STEP_MOST_M) fail(`${w.label} ${w.form}: a step of ${(res.maxStepPerTickM * 1000).toFixed(0)} mm in a tick`);
  }
  for (const s of cast.seats) {
    const seated = (byBody.get(s.body) ?? []).filter((r) => r.slot !== null && cast.benches.includes(r.frame));
    if (!seated.length) continue;
    const worst = Math.max(...seated.map((r) => turn(r.yaw, Math.atan2(speakerAt[0] - r.p[0], speakerAt[2] - r.p[2]))));
    out.listeners.push({ label: s.label, seatedRows: seated.length, worstOffSpeakerDeg: Math.round(worst * 10) / 10 });
    if (worst > FACING_MOST_DEG) fail(`${s.label}: seated ${worst.toFixed(1)} degrees off the speaker`);
  }
  if (!out.listeners.length) none('no seated listener rows');
  return out;
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const args = process.argv.slice(2), dir = resolve(args[args.indexOf('--dir') + 1]);
  if (!args.includes('--dir')) throw new Error('usage: poses.mjs --dir <rehearse.mjs run folder>');
  const cast = JSON.parse(readFileSync(join(dir, 'cast.json'), 'utf8'));
  const { REPLICA_PKG } = await import('../arena/new-engine/seat.mjs');
  const fromUs = cast.startMs * 1000, toUs = cast.endMs * 1000;
  const { rows, bundles, nodesAt, refused } = await rowsIn({ history: join(dir, 'page/world/world/history'), fromUs, toUs, pkg: REPLICA_PKG });
  const last = [...nodesAt.values()].at(-1) ?? new Map(), lecture = frameOf(last, cast.lecture);
  const slot = rotate(lecture.rot, cast.slotMm.map((n) => n * 1000)), speakerAt = lecture.pos.map((n, i) => (n + slot[i]) / 1e6);
  // times from the run's start, in seconds: the windows and any refused span on one clock
  const since = (us) => Math.round((us - fromUs) / 1e5) / 10;
  const result = { rowsRead: rows.length, bundles, lecturePresent: last.has(cast.lecture), floorY: lecture.pos[1] / 1e6,
    runSeconds: since(toUs), windowsSeconds: cast.windows.map((w) => ({ label: w.label, form: w.form, from: since(w.startMs * 1000), to: since(w.endMs * 1000) })),
    refusedSeconds: refused.map((x) => ({ from: since(x.fromUs), to: since(x.toUs), why: x.why })),
    ...judge({ rows, cast, floorY: lecture.pos[1] / 1e6, speakerAt, refused }) };
  if (!result.lecturePresent) { result.verdict = 'no-result'; result.why.push('the lecture is not in the history'); }
  writeFileSync(join(dir, 'poses.json'), JSON.stringify(result, null, 2));
  console.log(JSON.stringify(result));
  process.exitCode = result.verdict === 'pass' ? 0 : 1;
}
