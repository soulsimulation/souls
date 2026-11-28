#!/usr/bin/env node
// run.mjs — the camera reel's runner (camera tranche C02, #5342). Stages catalogue scenes on a local fake-mind world and
// films each with every camera variant at once: one page per variant on the same live world, recorded whole (the UI in
// the picture) at real speed by the proof recorder, then cut to the same world ticks and joined side by side.
//
//   node tools/camera-reel/run.mjs (--scene <id>[,<id>…] | --set tuning|held-out) [--variants old,new]
//        [--out <folder>] [--port 7440] [--software]
//
// --variants  comma-separated names: `old` (today's page), `new` (`?camera=new`), or `name=query` for any other
//             (`old,old-b=` films two pages of the old camera; `new,wide=camera=new&shot=wide`). Left to right in the
//             side-by-side clip in this order.
// --out       default .local/camera-reel/runs/<UTC stamp>/; one folder per scene.
// --port      the first of 20 loopback ports (default 7440): the page's front door and launcher, the engine's four,
//             and the launcher's shell worlds in the top ten.
// --software  record with SwiftShader instead of the machine's GPU.
//
// Per scene: the world (the catalogue's template, exported to facts with its world's map), its Souls paired and joined
// (seats a–f), the scene's things found, `setup` run to its end, then one page per variant opened (`?hour=` for its
// light, `?follow=1#soul/<id>` when it follows); once every page shows the world the steps run on the recording's
// clock; at `length_s` each Soul is sent `stop`, the takes end and the world stops. A ride scene opens its pages before
// it boards and starts `lead_s` before the take-off the boarding answer names. Then every take is cut to start on the
// same world tick (each page logs which tick it shows, and when) and the cuts are joined left to right.
//
// Written per scene: <variant>.mp4 (the whole take) and its .json, <variant>.ticks.json, aligned/<variant>.mp4,
// <scene>.side.mp4, scene.json (staging, every command and answer, the alignment and drift). report.json and the
// printed table say which scenes staged and which failed, and why. Nothing here is committed: it is all under .local/.
import { spawn, execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { isMain } from '../lib/is-main.mjs';
import { REPO_ROOT } from '../lib/paths.mjs';
import { startOldPage, releaseBin } from '../playtest/arena/new-engine/old-page.mjs';
import { pairSeat, REPLICA_PKG } from '../playtest/arena/new-engine/seat.mjs';
import { exportFacts } from '../playtest/arena/new-engine/world.mjs';
import { alignTakes, findKey, loadCatalogue, matchThing, parseVariants, receiptState, selectScenes, sideArgs, substitute, takeoffIn, trimArgs, variantUrl } from './reel.mjs';

const RECORD = join(REPO_ROOT, '.claude/skills/proof/record.mjs');
const STEPS = join(REPO_ROOT, 'tools/camera-reel/page-steps.mjs');
const FACTS = join(REPO_ROOT, '.local/camera-reel/facts');
/** The escape hatch (#5342): two pages of one world further apart than this after alignment are reported first. */
export const DRIFT_LIMIT_S = 0.2;
/** Recorded before the scene's clock starts, so every page shows its first tick. */
const PREROLL_MS = 2000;
/** What an interrupted run must stop: the scene's world and its pages (SIGINT, SIGTERM). */
const running = new Set();
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const ffmpeg = (args) => execFileSync('ffmpeg', args, { stdio: ['ignore', 'ignore', 'pipe'] });

/** A clip's length, s, as ffprobe reads it (the recorder's own figure counts its closing too). */
const clipSeconds = (file) => Number(execFileSync('ffprobe', ['-v', 'error', '-show_entries', 'format=duration', '-of', 'csv=p=0', file], { encoding: 'utf8' }).trim());

class StageError extends Error {}
const failStage = (why) => { throw new StageError(why); };

/** The page the new engine serves (v2/web), built once: run.sh would rebuild it for every world otherwise. */
function v2Web() {
  const dist = join(REPO_ROOT, 'v2/web/dist');
  if (!existsSync(join(dist, 'index.html'))) {
    if (!existsSync(join(REPO_ROOT, 'v2/web/node_modules'))) execFileSync('npm', ['ci', '--prefix', join(REPO_ROOT, 'v2/web'), '--no-audit', '--no-fund'], { stdio: 'inherit' });
    execFileSync('npx', ['vite', 'build', '--logLevel', 'warn'], { cwd: join(REPO_ROOT, 'v2/web'), stdio: 'inherit', env: { ...process.env, V2_REPLICA_PKG: REPLICA_PKG } });
  }
  return dist;
}

/** A world's facts with its map, exported once per run folder's machine (same template, same bytes). */
function factsFor(world) {
  const out = join(FACTS, `${world.name}.facts.json`);
  if (!existsSync(out)) exportFacts(world.template, out, world.map, { timeoutMs: 1_800_000 });  // Eden 2026 takes minutes on a busy machine
  return out;
}

/** Sends one command and waits for its end: a sequence still running is polled with `receipt` until done or refused. */
async function toEnd(seat, words, { until, log, poll = true }) {
  let answer = await seat.cli(...words);
  log({ who: seat.label, words, answer });
  const seq = answer?.sequence;
  while (poll && answer?.ok !== false && Number.isSafeInteger(seq) && receiptState(answer) === 'pending') {
    if (Date.now() > until) return { answer, state: 'timeout' };
    await sleep(1000);
    answer = await seat.cli('receipt', String(seq));
  }
  if (Number.isSafeInteger(seq)) log({ who: seat.label, receipt: seq, answer });
  const state = answer?.ok === false ? 'refused' : Number.isSafeInteger(seq) ? receiptState(answer) : 'done';
  return { answer, state: !poll && state === 'pending' ? 'done' : state };
}

/** A refused setup walk `walk.no-ground-there` names the nearest point it could go: `walk:<x>,<z>` in its answer. */
const nearestWalk = (answer) => /walk:(-?\d+(?:\.\d+)?),\s?(-?\d+(?:\.\d+)?)/.exec(JSON.stringify(answer?.try ?? answer?.detail ?? answer ?? ''));

/** One setup step to its end; `poll: false` (boarding a ride) takes its first answer, which names the take-off. */
async function setupStep(step, ctx, poll = true) {
  const seat = ctx.seats[step.who];
  let words = substitute(step.cmd, ctx);
  let { answer, state } = await toEnd(seat, words, { ...ctx, poll });
  const code = answer?.code ?? answer?.reason ?? '';
  if (state === 'refused' && /no-ground-there/.test(code) && words[1]?.startsWith('walk:')) {
    const m = nearestWalk(answer);
    if (m) { words = [...words]; words[1] = `walk:${m[1]},${m[2]}`; ({ answer, state } = await toEnd(seat, words, ctx)); }
  }
  if (state === 'timeout') failStage(`setup ran past setup_max_s at ${step.who}: ${step.cmd.join(' ')}`);
  if (state === 'refused') failStage(`setup refused at ${step.who}: ${step.cmd.join(' ')} → ${code || JSON.stringify(answer).slice(0, 200)}`);
  for (const [v, key] of Object.entries(step.capture ?? {})) {
    const value = findKey(answer, key);
    if (value === undefined) failStage(`setup: no ${key} in the answer to ${step.who}: ${step.cmd.join(' ')}`);
    ctx.vars[v] = String(value);
  }
  return answer;
}

/** Opens one page per variant (the proof recorder with page-steps.mjs) and waits until every one is recording. */
async function openTakes({ scene, variants, page, follow, dir, software, log }) {
  const shape = scene.shape === 'portrait' ? 'phone' : 'desktop', hour = loadCatalogue().conventions.light[scene.light] ?? '13:00';
  const takes = variants.map((v) => {
    const f = (ext) => join(dir, `${v.name}${ext}`);
    for (const e of ['.ready', '.stop', '.ticks.json']) rmSync(f(e), { force: true });
    const url = variantUrl(page, v, follow);
    const child = spawn(process.execPath, [RECORD, '--url', url, '--out', f('.mp4'), '--viewport', shape, '--time-of-day', hour, '--steps', STEPS,
      '--max-seconds', String(scene.length_s + 900), '--arrival-seconds', '180'], {
      cwd: REPO_ROOT, stdio: ['ignore', 'pipe', 'pipe'],
      env: { ...process.env, REEL_TICKS: f('.ticks.json'), REEL_READY: f('.ready'), REEL_STOP: f('.stop'), ...(follow ? { REEL_FOLLOW: follow } : {}), ...(software ? {} : { SIM_PROOF_GPU: 'hardware' }) },
    });
    let text = '';
    child.stdout.on('data', (d) => { text += d; }); child.stderr.on('data', (d) => { text += d; });
    const done = new Promise((ok) => child.on('close', (code) => { writeFileSync(f('.record.log'), text); ok(code); }));
    return { variant: v, url, child, done, exit: null, file: f('.mp4'), ready: f('.ready'), stop: f('.stop'), ticks: f('.ticks.json') };
  });
  for (const t of takes) t.done.then((c) => { t.exit = c; });
  const until = Date.now() + 240_000;
  while (!takes.every((t) => existsSync(t.ready))) {
    const gone = takes.find((t) => t.exit !== null);
    if (gone || Date.now() > until) {
      for (const t of takes) { writeFileSync(t.stop, ''); t.child.kill('SIGTERM'); }
      failStage(gone ? `the ${gone.variant.name} page ended before it recorded (exit ${gone.exit}; ${gone.variant.name}.record.log)` : 'a page did not arrive in 240 s');
    }
    await sleep(200);
  }
  log(`recording: ${takes.map((t) => t.variant.name).join(', ')}`);
  return takes;
}

async function endTakes(takes) {
  for (const t of takes) writeFileSync(t.stop, '');
  // the recorder burns in its timecode once the take ends: minutes on a busy machine
  await Promise.all(takes.map((t) => Promise.race([t.done, sleep(1_200_000).then(() => t.child.kill('SIGKILL'))])));
}

/** The scene's steps on the recording's clock: `t` from `startMs`, `after: "prev"` once that Soul's previous step is
 *  done (plus `delay_s`). Nothing waits on an answer to keep time; everything ends at `endMs`. */
function playSteps(scene, ctx, { startMs, endMs }) {
  const last = {}, sent = [];
  const over = () => Date.now() >= endMs;
  for (const [i, step] of (scene.steps ?? []).entries()) {
    const prev = last[step.who] ?? Promise.resolve();
    const fire = (async () => {
      if (step.after === 'prev') { await prev; await sleep((step.delay_s ?? 0) * 1000); }
      else await sleep(Math.max(0, startMs + (step.t ?? 0) * 1000 - Date.now()));
      if (over()) return;
      const seat = ctx.seats[step.who], words = substitute(step.cmd, ctx), at = +((Date.now() - startMs) / 1000).toFixed(2);
      let answer = await seat.cli(...words);
      ctx.log({ step: i, at, who: step.who, words, answer });
      const seq = answer?.sequence;
      while (Number.isSafeInteger(seq) && answer?.ok !== false && receiptState(answer) === 'pending' && !over()) { await sleep(500); answer = await seat.cli('receipt', String(seq)); }
      if (Number.isSafeInteger(seq)) ctx.log({ step: i, who: step.who, receipt: seq, state: receiptState(answer), at: +((Date.now() - startMs) / 1000).toFixed(2), answer });
    })().catch((e) => ctx.log({ step: i, who: step.who, error: String(e.message ?? e) }));
    last[step.who] = fire;
    sent.push(fire);
  }
  return Promise.all(sent);
}

/** Stages and films one scene. → its record (also written to <dir>/scene.json) */
export async function runScene(scene, { cat, variants, out, port = 7440, software = false, bin, say = (s) => console.error(s) }) {
  const dir = resolve(out, scene.id), t0 = Date.now();
  for (const d of ['world', 'seats', 'aligned']) rmSync(join(dir, d), { recursive: true, force: true });
  mkdirSync(dir, { recursive: true });
  const record = { id: scene.id, n: scene.n, world: scene.world, set: scene.set, shape: scene.shape, light: scene.light, camera: scene.camera, variants: variants.map((v) => v.name), staged: false, reason: null, fallback: false, commands: [], timings: {} };
  const save = () => writeFileSync(join(dir, 'scene.json'), JSON.stringify(record, null, 1));
  const log = (s) => say(`${scene.id}: ${s}`);
  const w = { name: scene.world, ...cat.worlds[scene.world] };
  let old = null, takes = null;
  const seats = {};
  const stopAll = async () => { if (takes) for (const t of takes) t.child.kill('SIGTERM'); await old?.stop(); };
  try {
    running.add(stopAll);
    old = await startOldPage({ template: w.template, facts: factsFor(w), dir: join(dir, 'world'), port, childRange: `${port + 10}-${port + 19}`, bin, pinnedArtifacts: true, timeoutMs: 600_000, log: (s) => log(s) });
    record.timings.worldS = +((Date.now() - t0) / 1000).toFixed(1);
    const ctx = { seats, things: {}, bodies: {}, vars: {}, log: (c) => record.commands.push({ ms: Date.now() - t0, ...c }) };
    for (const id of scene.souls) {
      seats[id] = await pairSeat({ world: old.world, dir: join(dir, 'seats'), label: id });
      const { body } = await seats[id].join();
      if (!body) failStage(`seat ${id} joined but has no body`);
      ctx.bodies[id] = body;
    }
    for (const [alias, spec] of Object.entries(scene.things ?? {})) {
      const found = await seats[scene.souls[0]].cli('find', spec.name, '--limit', '50');
      const m = matchThing(found.found, spec);
      ctx.log({ find: alias, spec, matches: m });
      if (m.length !== 1) failStage(`thing @${alias} (${spec.name}${spec.in ? ` in ${spec.in}` : ''}): ${m.length} matches`);
      ctx.things[alias] = m[0].id;
    }
    const until = Date.now() + cat.conventions.setup_max_s * 1000, sctx = { ...ctx, until, log: ctx.log };
    const ride = scene.record?.start === 'takeoff', setup = scene.setup ?? [];
    const before = ride ? setup.slice(0, -1) : setup;
    const s0 = Date.now();
    for (const step of before) await setupStep(step, sctx);
    const follow = scene.camera?.mode === 'follow' ? seats[scene.camera.subject].soul : null;
    takes = await openTakes({ scene, variants, page: old.page, follow, dir, software, log });
    await sleep(PREROLL_MS);
    let startMs = Date.now();
    if (ride) {
      const board = setup.at(-1), lead = scene.record.lead_s;
      for (;;) {
        const answer = await setupStep(board, sctx, false), at = Date.now(), n = takeoffIn(answer);
        if (n === null) failStage(`boarding named no take-off ("takes off in N s"): ${JSON.stringify(answer?.aboard ?? answer).slice(0, 200)}`);
        if (n >= lead + 3) { startMs = at + (n - lead) * 1000; record.takeoff = { inS: n, leadS: lead }; break; }
        if (Date.now() > until) failStage(`setup ran past setup_max_s waiting for a take-off at least ${lead + 3} s away`);
        await toEnd(seats[board.who], ['act', 'rise', '--wait'], sctx);
        await sleep(10_000);
      }
      await sleep(Math.max(0, startMs - Date.now()));
    }
    record.timings.setupS = +((startMs - s0) / 1000).toFixed(1);
    record.staged = true; record.startMs = startMs;
    log(`staged; ${scene.length_s} s on the clock`);
    const endMs = startMs + scene.length_s * 1000;
    const playing = playSteps(scene, ctx, { startMs, endMs });
    await sleep(Math.max(0, endMs - Date.now()));
    for (const id of scene.souls) ctx.log({ who: id, words: ['stop'], answer: await seats[id].cli('stop') });
    await endTakes(takes);
    await Promise.race([playing, sleep(5000)]);
  } catch (e) {
    record.reason = e instanceof StageError ? e.message : `error: ${String(e?.message ?? e).slice(0, 400)}`;
    if (takes) await endTakes(takes).catch(() => {});
  } finally {
    for (const s of Object.values(seats)) await s.stop();
    if (old) await old.stop();
    running.delete(stopAll);
    save();
  }
  if (record.staged) cut(scene, record, takes, dir, log);
  record.timings.totalS = +((Date.now() - t0) / 1000).toFixed(1);
  save();
  return record;
}

/** Aligns the takes on the world tick, cuts each and joins them left to right. */
function cut(scene, record, takes, dir, log) {
  try {
    const got = takes.map((t) => {
      const meta = JSON.parse(readFileSync(`${t.file}.json`, 'utf8'));
      return { name: t.variant.name, url: t.url, exit: t.exit, file: join(dir, meta.file), ticks: JSON.parse(readFileSync(t.ticks, 'utf8')), startedAtMs: Date.parse(meta.startedAt), durationSec: clipSeconds(join(dir, meta.file)), gl: meta.gl?.renderer ?? null, software: meta.gl?.software ?? null };
    });
    record.takes = got.map(({ ticks, ...t }) => ({ ...t, file: t.file.slice(dir.length + 1), tickRows: ticks.length }));
    const a = alignTakes(got, { startEpochMs: record.startMs, lengthS: scene.length_s });
    record.align = a;
    if (a.drift && a.drift.maxS > DRIFT_LIMIT_S) { record.driftOverLimit = true; log(`drift ${a.drift.maxS} s is over ${DRIFT_LIMIT_S} s`); }
    mkdirSync(join(dir, 'aligned'), { recursive: true });
    const cuts = got.map((t, i) => { const f = join(dir, 'aligned', `${t.name}.mp4`); ffmpeg(trimArgs(t.file, a.trims[i], f)); return f; });
    const side = join(dir, `${scene.id}.side.mp4`);
    ffmpeg(sideArgs(cuts, side));
    record.side = { file: `${scene.id}.side.mp4`, order: got.map((t) => t.name) };
    log(`side by side (${record.side.order.join(' | ')}): drift max ${a.drift?.maxS ?? '-'} s`);
  } catch (e) { record.filmed = false; record.cutError = String(e?.message ?? e).slice(0, 400); log(`cut failed: ${record.cutError}`); }
}

function parse(argv) {
  const o = {};
  for (let i = 0; i < argv.length; i++) {
    const k = argv[i];
    if (k === '--software') o.software = true;
    else if (['--scene', '--set', '--variants', '--out', '--port'].includes(k)) o[k.slice(2)] = argv[++i];
    else throw Error(`unknown argument ${k}`);
  }
  return o;
}

if (isMain(import.meta.url)) {
  const quit = async () => { for (const f of running) await f().catch(() => {}); process.exit(130); };
  process.on('SIGINT', quit); process.on('SIGTERM', quit);
  const o = parse(process.argv.slice(2)), cat = loadCatalogue();
  const scenes = selectScenes(cat, o), variants = parseVariants(o.variants ?? 'old,new');
  const stamp = new Date().toISOString().replace(/[-:]/g, '').replace(/\..*/, '');
  const out = resolve(o.out ?? join(REPO_ROOT, '.local/camera-reel/runs', stamp)), port = Number(o.port ?? 7440);
  mkdirSync(out, { recursive: true });
  v2Web();
  const bin = releaseBin(), t0 = Date.now(), report = { variants: variants.map((v) => v.name), scenes: [] };
  const writeReport = () => writeFileSync(join(out, 'report.json'), JSON.stringify({ ...report, wallS: +((Date.now() - t0) / 1000).toFixed(1) }, null, 1));
  for (const scene of scenes) {
    console.error(`== ${scene.n} ${scene.id} (${scene.world})`);
    let r = await runScene(scene, { cat, variants, out, port, software: o.software, bin });
    if (!r.staged && scene.fallback) {
      console.error(`${scene.id}: ${r.reason}; trying its fallback`);
      const { note: _note, ...fields } = scene.fallback;
      r = { ...(await runScene({ ...scene, ...fields }, { cat, variants, out, port, software: o.software, bin })), fallback: true, firstReason: r.reason };
      writeFileSync(join(out, scene.id, 'scene.json'), JSON.stringify(r, null, 1));
    }
    const { commands: _c, ...brief } = r;
    report.scenes.push(brief);
    writeReport();
  }
  writeReport();
  for (const s of report.scenes) console.log([String(s.n).padStart(2), s.id.padEnd(32), s.staged ? (s.side ? 'filmed' : 'staged, not cut') : 'FAILED', s.align?.drift ? `drift ${s.align.drift.maxS}s` : '', s.reason ?? s.cutError ?? ''].join('  '));
  console.log(`${report.scenes.filter((s) => s.side).length}/${report.scenes.length} filmed in ${((Date.now() - t0) / 60000).toFixed(1)} min; ${join(out, 'report.json')}`);
}
