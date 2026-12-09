#!/usr/bin/env node
// Stage 3 of the conference (#5269): where the world put each body through a rehearsal, read back from the world's own
// history after the run (the old page's history worker, as tools/launch-video/v2-history.mjs plays it), never from a
// client's answer or the drawn page. It judges what the stage asks:
// - both speakers' feet on the floor through their walk onto the lectern and off it (no platform, no drop);
// - no step of a speaker's body over 150 mm in one tick in those windows, and the largest turn in one tick;
// - each seated listener facing the speaker's standing place within 20 degrees.
// A missing reading is NO RESULT, never a pass. Rows are the history's own: how often a body has one is printed.
//
//   node tools/playtest/conference/poses.mjs --dir <a rehearse.mjs run folder> [--out <file>]   → <dir>/poses.json (labels only)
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

/** The world's state at each time in `times` (µs, ascending), read from its history folder by the replica's own
 *  point-in-time seek (`historyAt`, V4's `state_at`): every body there as a row, stamped with the time of its own last
 *  motion record (so thinned samples are never read as one tick), once per record. The seek reads the state at each
 *  time asked, which is what these rows need; each bundle read is also handed to the page's validated timeline
 *  (`historyTimeline`), below, which accepts the rehearsal's bundles since #5730 (a form's entry is never written
 *  before the tick's earlier entries, so the history no longer runs back a tick) and refuses any whose records are out
 *  of time order or past its window: `timelineRefused` names one. A time whose seek fails is kept as a refused span. Also each bundle read. */
export async function rowsAt({ history, times, pkg, slotAt = () => null, marks = new Set() }) {
  const { hookOnce } = await import('../observer/new-engine/stream.mjs');
  hookOnce(pkg);
  const replica = await import('replica');
  await replica.default();
  const web = (f) => import(pathToFileURL(join(REPO_ROOT, 'apps/web/src/v2-engine', f)).href);
  const [{ walk, dayIndexKey, headerKey }, { decode }, { nativeId }] = await Promise.all([web('history-keys.ts'), web('source/profile.ts'), web('source/carry-fields.ts')]);
  const { inflateRawSync } = await import('node:zlib');
  const { existsSync } = await import('node:fs');
  const base = pathToFileURL(resolve(history) + '/'), file = (k) => { const u = new URL(k, base); return existsSync(u) ? readFileSync(u) : null; };
  const header = file(headerKey()), text = new TextDecoder(), num = (v) => (typeof v === 'bigint' ? Number(v) : v);
  if (!header) throw new Error(`no history header in ${history}`);
  const dayIndex = async (day) => { const b = file(dayIndexKey(day)); return b ? decode(b).get(3).map((r) => [num(r[0]), text.decode(r[1]), r[2]]) : null; };
  const node = (v) => { const pose = v.get(7), moved = v.get(8);
    return { id: nativeId(v.get(1)), kind: v.get(2), parent: v.has(3) ? nativeId(v.get(3)) : null, slot: v.has(4) ? num(v.get(4)) : null,
      pos: (pose?.get(2) ?? [0, 0, 0]).map(num), rot: (pose?.get(3) ?? [Q, 0, 0, 0]).map(num), at: moved ? num(moved.get(1)) : null,
      course: Boolean(v.get(6)?.has?.(80)) }; };
  const now = Math.max(...times, Date.now() * 1000), inflated = new Map(), bundles = new Map(), rows = [], lastRow = new Map(), refused = [];
  let nodes = new Map(), prevAsked = -Infinity, lastChange = -Infinity, lastKey = null, newBundle = false;
  for (const at of times) {
    try {
      const f = await walk(at, now, undefined, dayIndex);
      if (!f) throw new Error(`no history at ${at}`);
      if (!inflated.has(f.key)) inflated.set(f.key, inflateRawSync(file(f.key)));
      const out = decode(replica.historyAt(header, inflated.get(f.key), f.sha, BigInt(at), false));
      if (!bundles.has(f.key)) bundles.set(f.key, { start: num(out.get(4)), length: num(out.get(5)), seeks: 0 });
      bundles.get(f.key).seeks++;
      newBundle = lastKey !== null && f.key !== lastKey; lastKey = f.key;
      nodes = new Map(out.get(2).map((v) => [node(v).id, node(v)]));
    } catch (err) {
      const last = refused.at(-1), why = String(err?.message ?? err);
      if (last && last.why === why) last.toUs = at; else refused.push({ fromUs: at, toUs: at, why });
      continue;
    }
    for (const n of nodes.values()) {
      if (!n.kind?.startsWith('souls:body') || !n.parent) continue;
      // A body in a slot is stored at its parent's origin: its place is the slot's point, from the parent's entry.
      const parentKind = nodes.get(n.parent)?.kind ?? null, off = n.slot === null ? null : slotAt(parentKind, n.slot);
      const row = { ...placed([n.id, n.parent, n.slot, at, ...n.pos, n.rot], nodes), parentKind, askedAt: at };
      if (off) { const r = rotate(frameOf(nodes, n.parent).rot, off); row.p = row.p.map((v, i) => v + r[i]); } // metres
      row.course = n.course;
      // The history keeps a walking body's place about once a second (its course runs between): a motion record
      // written since the last time asked is a row at its own time. Any other change (a frame, a slot, a place with no
      // new record) is a row at the time asked, after a copy of the body as it was at the time asked before, so a jump
      // shows as one. A body that has not changed gives no row.
      const fresh = n.at !== null && n.at > prevAsked && n.at <= at, last = lastRow.get(n.id);
      const changed = !last || last.frame !== row.frame || last.slot !== row.slot || Math.hypot(...row.p.map((v, i) => v - last.p[i])) > 0.001 || turn(row.yaw, last.yaw) > 0.5;
      if (!fresh && !changed && !marks.has(at)) continue; // at a mark (a window's start or end) every body is a row
      // a body walks on between two motion records, so the last place of a record is not held up to the time asked
      // before (a jump from one record is read as the distance over the ticks between them)
      // the first time asked in a new bundle reads its snapshot, whose place of a walking body can lag its next record:
      // that row is kept (and counted) but not judged as a step
      if (!fresh && newBundle) row.snapshot = true;
      if (fresh) row.at = n.at, row.fresh = true;
      else if (last && !last.fresh && prevAsked > last.at) rows.push({ ...last, at: prevAsked, held: true });
      if (fresh || changed) lastChange = Math.max(lastChange, row.at);
      rows.push(row);
      lastRow.set(n.id, row);
    }
    prevAsked = at;
  }
  // each bundle's records as the page's validated timeline reads them: how many changes and the last one's time
  for (const [key, b] of bundles) {
    try {
      const sha = (await walk(b.start, now, undefined, dayIndex))?.sha;
      const t = decode(replica.historyTimeline(header, inflated.get(key), sha, BigInt(b.start), BigInt(b.start + b.length)));
      const ats = t.get(3).map((x) => num(x.get(1)));
      Object.assign(b, { timelineChanges: ats.length, timelineLast: ats.length ? Math.max(...ats) : null });
    } catch (err) { b.timelineRefused = String(err?.message ?? err); }
  }
  return { rows, nodes, refused, bundles: [...bundles.values()], lastChange };
}

/** The judgement, from rows and the run's own marks: `cast` = {seats: [{label, body}], lecture, benches, speakers,
 *  windows: [{label, form, startMs, endMs}]}, `floorY` and `speakerAt` (the lectern slot's world point, metres). */
export function judge({ rows, cast, floorY, speakerAt, refused = [], lastChange = Infinity }) {
  const label = new Map(cast.seats.map((s) => [s.body, s.label])), byBody = new Map();
  for (const r of rows) if (label.has(r.body)) { if (!byBody.has(r.body)) byBody.set(r.body, []); byBody.get(r.body).push(r); }
  const out = { walks: [], listeners: [], verdict: 'pass', why: [] };
  const fail = (why) => { out.verdict = out.verdict === 'no-result' ? 'no-result' : 'fail'; out.why.push(why); };
  const none = (why) => { out.verdict = 'no-result'; out.why.push(why); };
  for (const w of cast.windows) {
    const body = cast.seats.find((s) => s.label === w.label)?.body, all = byBody.get(body) ?? [];
    // the window runs to 1 s after the form's done, so a last tick of the walk is not missed
    // rows seated on a bench (before the speaker rises, or after it sits again) are counted, not walked
    const inWindow = all.filter((r) => r.at >= w.startMs * 1000 && r.at <= w.endMs * 1000 + 1e6), onBench = (r) => r.slot !== null && cast.benches.includes(r.frame);
    const own = inWindow.filter((r) => !onBench(r) && !r.snapshot).sort((a, b) => a.at - b.at);
    const res = { label: w.label, form: w.form, rows: own.length, benchRows: inWindow.filter(onBench).length, snapshotRows: inWindow.filter((r) => r.snapshot && !onBench(r)).length, oneTickPairs: 0, longerGaps: 0, maxStepOneTickM: 0, maxStepPerTickM: 0, maxTurnOneTickDeg: 0,
      feetY: own.length ? [Math.min(...own.map((r) => r.p[1] - floorY)), Math.max(...own.map((r) => r.p[1] - floorY))] : null, inSeat: own.filter((r) => r.slot !== null && r.frame !== cast.lecture).length };
    for (let i = 1; i < own.length; i++) {
      const a = own[i - 1], b = own[i], ticks = Math.max(1, Math.round((b.at - a.at) / TICK_US)), d = Math.hypot(...b.p.map((n, k) => n - a.p[k]));
      if (ticks === 1) { res.oneTickPairs++; res.maxStepOneTickM = Math.max(res.maxStepOneTickM, d); res.maxTurnOneTickDeg = Math.max(res.maxTurnOneTickDeg, turn(a.yaw, b.yaw)); }
      else res.longerGaps++;
      res.maxStepPerTickM = Math.max(res.maxStepPerTickM, d / ticks);
    }
    // where it was each time it moved, turned or changed frame: [s from the run's start, x, y, z m, yaw deg, frame, slot]
    const r3 = (n) => Math.round(n * 1000) / 1000;
    res.trace = own.filter((r, i) => !i || i === own.length - 1 || r.frame !== own[i - 1].frame || r.slot !== own[i - 1].slot || Math.hypot(...r.p.map((n, k) => n - own[i - 1].p[k])) > 0.001 || turn(r.yaw, own[i - 1].yaw) > 0.5)
      .slice(0, 60).map((r) => [Math.round((r.at / 1000 - (cast.startMs ?? 0)) / 10) / 100, ...r.p.map(r3), Math.round(r.yaw * 1800 / Math.PI) / 10, r.frame === cast.lecture ? 'lecture' : (r.parentKind ?? '?'), r.slot]);
    out.walks.push(res);
    if (own.length < 2) none(`${w.label} ${w.form}: ${own.length} rows in its window`);
    // a refused span reaches 1 s past its last refused seek: the next seek read a later bundle
    if (refused.some((x) => x.fromUs <= w.endMs * 1000 + 1e6 && x.toUs + 1e6 >= w.startMs * 1000)) none(`${w.label} ${w.form}: its window meets a history span the replica refused`);
    if (res.inSeat) fail(`${w.label} ${w.form}: ${res.inSeat} rows in a seat while walking`);
    // where the walk ends: on the lectern after taking it, off it after stepping down. A step down still in the lectern
    // is a failure only when the history records some body changing after the window opened; else it is no result.
    const end = own.at(-1);
    if (end && w.form === 'take_the_lectern' && end.frame !== cast.lecture) fail(`${w.label} ${w.form}: not in the lectern at the window's end`);
    if (end && w.form === 'step_down' && end.frame === cast.lecture) {
      if (lastChange > w.startMs * 1000) fail(`${w.label} ${w.form}: still in the lectern at the window's end`);
      else none(`${w.label} ${w.form}: the history records no body changing after ${Math.round((lastChange / 1000 - (cast.startMs ?? 0)) / 100) / 10} s`);
    }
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
  const raw = JSON.parse(readFileSync(join(dir, 'cast.json'), 'utf8'));
  // the served client's ids, in the history's own spelling (`<hex>.<n>`)
  const native = (id) => (typeof id === 'string' ? id.replace(/^([0-9a-f]{32})[-:](\d+)$/, '$1.$2') : id);
  const cast = { ...raw, seats: raw.seats.map((s) => ({ ...s, body: native(s.body) })), lecture: native(raw.lecture), benches: raw.benches.map(native) };
  const { REPLICA_PKG } = await import('../arena/new-engine/seat.mjs');
  const fromUs = cast.startMs * 1000, toUs = cast.endMs * 1000;
  // every tick of each walk window and the second after it; listeners each second between a speaker's two walks
  const times = new Set();
  for (const w of cast.windows) for (let t = w.startMs * 1000; t <= w.endMs * 1000 + 1e6; t += TICK_US) times.add(t);
  for (const s of new Set(cast.windows.map((w) => w.label))) {
    const on = cast.windows.find((w) => w.label === s && w.form === 'take_the_lectern'), off = cast.windows.find((w) => w.label === s && w.form === 'step_down');
    if (on && off) for (let t = on.endMs * 1000 + 2e6; t < off.startMs * 1000; t += 1e6) times.add(t);
    // and every tick from its step down to the run's end, to see where it went
    if (off) for (let t = off.endMs * 1000 + 1e6; t <= toUs; t += TICK_US) times.add(t);
  }
  // each slot's point (m) by its number, 1 for the first declared, from the entries the rehearsal places
  const entrySlots = (file) => Object.values(JSON.parse(readFileSync(join(REPO_ROOT, file), 'utf8')).slots).map((s) => s.at_mm.map((v) => v / 1000));
  const slotPoints = { 'eden:hall_lecture': entrySlots('content/kinds/hall/lecture.json'), 'eden:bench': entrySlots('content/kinds/seating/bench.json') };
  const slotAt = (kind, slot) => slotPoints[kind?.split('@')[0]]?.[slot - 1] ?? null;
  const marks = new Set(cast.windows.flatMap((w) => [w.startMs * 1000, w.startMs * 1000 + Math.floor((w.endMs - w.startMs) * 1000 / TICK_US + 20) * TICK_US]));
  const { rows, bundles, nodes, refused, lastChange } = await rowsAt({ history: join(dir, 'page/world/world/history'), times: [...times].sort((a, b) => a - b), pkg: REPLICA_PKG, slotAt, marks });
  // where each speaker went after its step down: the same trace, from that window's end to the run's end; and how
  // many changes each person has in the history after the last step down's window (none means none recorded)
  const r3 = (n) => Math.round(n * 1000) / 1000, after = [], lastOff = Math.max(...cast.windows.filter((w) => w.form === 'step_down').map((w) => w.endMs * 1000 + 1e6));
  const changesAfterLastStepDown = Object.fromEntries(cast.seats.map((s) => [s.label, rows.filter((r) => r.body === s.body && r.at > lastOff && !r.held).length]));
  for (const w of cast.windows.filter((x) => x.form === 'step_down')) {
    const body = cast.seats.find((s) => s.label === w.label)?.body;
    after.push({ label: w.label, trace: rows.filter((r) => r.body === body && r.at > w.endMs * 1000 + 1e6).slice(0, 40)
      .map((r) => [Math.round((r.at / 1000 - cast.startMs) / 10) / 100, ...r.p.map(r3), Math.round(r.yaw * 1800 / Math.PI) / 10, r.frame === cast.lecture ? 'lecture' : (r.parentKind ?? '?').split('@')[0], r.slot]) });
  }
  const lecture = frameOf(nodes, cast.lecture);
  const slot = rotate(lecture.rot, cast.slotMm.map((n) => n * 1000)), speakerAt = lecture.pos.map((n, i) => (n + slot[i]) / 1e6);
  // times from the run's start, in seconds: the windows, the bundles and any refused span on one clock
  const since = (us) => Math.round((us - fromUs) / 1e5) / 10;
  const result = { rowsRead: rows.length, seeks: times.size, lecturePresent: nodes.has(cast.lecture),
    castFound: { bodies: cast.seats.filter((s) => nodes.has(s.body)).length, benches: cast.benches.filter((b) => nodes.has(b)).length },
    floorY: lecture.pos[1] / 1e6, speakerAt: speakerAt.map((n) => Math.round(n * 1000) / 1000),
    runSeconds: since(toUs), windowsSeconds: cast.windows.map((w) => ({ label: w.label, form: w.form, from: since(w.startMs * 1000), to: since(w.endMs * 1000), phase: w.phase, inLecternAfter: w.inLecternAfter })),
    bundlesSeconds: bundles.map((b) => ({ from: since(b.start), length: b.length / 1e6, seeks: b.seeks, timelineChanges: b.timelineChanges,
      timelineLast: b.timelineLast == null ? null : since(b.timelineLast), timelineRefused: b.timelineRefused })),
    refusedSeconds: refused.map((x) => ({ from: since(x.fromUs), to: since(x.toUs), why: x.why })), afterStepDown: after, lastChangeSeconds: since(lastChange), changesAfterLastStepDown,
    ...judge({ rows, cast, floorY: lecture.pos[1] / 1e6, speakerAt, refused, lastChange }) };
  if (!result.lecturePresent) { result.verdict = 'no-result'; result.why.push('the lecture is not in the history'); }
  writeFileSync(args.includes('--out') ? resolve(args[args.indexOf('--out') + 1]) : join(dir, 'poses.json'), JSON.stringify(result, null, 2));
  console.log(JSON.stringify(result));
  process.exitCode = result.verdict === 'pass' ? 0 : 1;
}
