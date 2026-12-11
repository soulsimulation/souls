#!/usr/bin/env node
// run.mjs — the camera reel's runner (camera tranche C02, #5342). Stages catalogue scenes on a local fake-mind world and
// films each with every camera variant at once: one page per variant on the same live world, captured whole (the UI in
// the picture) at real speed as raw frames (take.mjs), then each take's frames picked by the world tick they showed and
// the takes joined side by side.
//
//   node tools/camera-reel/run.mjs (--scene <id>[,<id>…] | --set tuning|held-out) [--variants old,new]
//        [--out <folder>] [--port 7440] [--jobs N] [--software | --gpu <name>] [--past]
//
// --variants  comma-separated names: `old` (the old Follow, `?camera=old`), `new` (the page's default, the new Follow
//             since C13), or `name=query` for any other (`old,old-b=camera=old` films two pages of the old camera;
//             `new,wide=shot=wide`). `$a` to `$f` in a query are that seat's Soul id (`'new,mine=mine=$d'`: a
//             page that leans toward seat d, #6508). Left to right in the side-by-side clip in this order.
// --out       default .local/camera-reel/runs/<UTC stamp>/; one folder per scene.
// --port      the first of 20 loopback ports (default 7440): the page's front door and launcher, the engine's four,
//             and the launcher's shell worlds in the top ten.
// --jobs      how many world templates run at once (default 1), each in its own process of this runner with its own 20
//             ports (the first job's from --port, the next 20 above, …). For a machine with cores and a GPU to spare:
//             the report's frame rates say whether it had them.
// --past      (#5365) film the scene's past instead: the scene plays with no page open, then, once the world's history
//             covers it, one page per variant opens live with Follow on the subject, as a viewer goes back on the
//             time panel's bar to just before the scene, plays it at x1, and is cut on the same ticks. scene.json `past` has the range and how far
//             apart in time and space the subject's places are in the history the page plays (`samples`).
// --hand      (#5389) the viewer's hand at fixed times on the scene's clock, on every variant's page at once:
//             `<s>:drag:<dx>,<dy>;<s>:wheel:<dy>` (reel.mjs `parseHand`), e.g. `8:drag:-160,0;20:wheel:600`.
// --viewport  `desktop` (1280x720) or `phone`, in place of the scene's shape.
// --fps       the cut's frames a second (default 25); e.g. 60 keeps every frame a page drew at 60.
// --software  record with SwiftShader instead of the machine's GPU.
// --gpu       the GPU Chromium draws with: on macOS the ANGLE backend (`metal`, `gl`), on Linux an EGL device's render
//             node (`/dev/dri/renderD129`) or an ANGLE backend (`gl-egl`, `vulkan`). The take names the renderer the
//             page reports (`takes[].gl`), so a choice that did not take shows.
//
// Each seat of a scene wears a different body preset (`wear <preset>`, `BODY_PRESETS` in seat order, from the released
// body catalogue the world is started with), recorded in scene.json `body_presets_by_seat`.
//
// Per world template: the world is started once (the catalogue's template, exported to facts with its world's map; a
// world that does not start is tried once more, then its scenes are reported not staged) and its scenes run back to
// back on it, with the same seats (a–f, paired and joined when a scene first needs them). Per scene: its Souls are
// stopped and stood up, the scene's things found, `setup` run to its end (it places the Souls), then one page per
// variant opened (`?hour=` for its light, `?follow=1#soul/<id>` when it follows, `?camera-log=1`); once every page
// shows the world the steps run on the recording's clock; at `length_s` each Soul is sent `stop` and the takes end. A
// ride scene opens its pages before it boards and starts `lead_s` before the take-off the boarding answer names.
// Takes are raw frames with their capture times (no timecode). Each output frame of each take is the captured frame
// that showed that world moment (the page's camera log: the tick each drawn frame showed, and when), and the takes are
// joined left to right with the variant names and the scene's timecode.
//
// Written per scene: <variant>.frames/ (the whole take: JPEG frames and the pick list), <variant>.take.json (frames and
// their capture times), <variant>.camera-log.json (the page's camera log, for score.mjs), <variant>.ticks.json,
// aligned/<variant>.mp4, <scene>.side.mp4, scene.json (staging, every
// command and answer, the alignment and its residual). report.json and the printed table say which worlds started
// and how long they took, which scenes staged and which failed, and why. Nothing here is committed: it is all under
// .local/.
import { execFileSync, spawn } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import os from 'node:os';
import { join, resolve } from 'node:path';
import { isMain } from '../lib/is-main.mjs';
import { REPO_ROOT } from '../lib/paths.mjs';
import { startOldPage, releaseBin } from '../playtest/arena/new-engine/old-page.mjs';
import { pairSeat, REPLICA_PKG } from '../playtest/arena/new-engine/seat.mjs';
import { pairCreator } from '../playtest/rack-bay/rack-bay.mjs';
import { exportFacts } from '../playtest/arena/new-engine/world.mjs';
import { alignFrames, alignTakes, backIn, drawnFps, findKey, loadCatalogue, logRows, matchThing, parseHand, parseVariants, pickArgs, pickList, receiptState, reelClipFields, selectScenes, sideArgs, substitute, takeoffIn, TICK_S, variantUrl } from './reel.mjs';
import { sidecar } from '../recording-meta/meta.mjs';
import { openTake } from './take.mjs';
import { renderLabels } from './labels.mjs';
import { printRundown, scoreRundown } from './score.mjs';
import { historyCovering } from '../launch-video/scene.mjs';

const FACTS = join(REPO_ROOT, '.local/camera-reel/facts');
/** The escape hatch (#5342): two pages of one world further apart than this after alignment are reported first. */
export const DRIFT_LIMIT_S = 0.2;
/** A take whose page drew slower than this (median, frames a second) is flagged: not fit for judging camera motion. */
export const LOW_FPS = 20;
/** The body presets a scene's seats wear (`souls.mjs wear <preset>`), in seat order: twelve distinct ones from the
 *  released catalogue (`v2/tools/import-body/presets.ts`), so a scene of up to twelve Souls never repeats one. */
export const BODY_PRESETS = ['pip', 'monster', 'kweku', 'ghost', 'verdelis', 'ada', 'centaur', 'duck', 'dog', 'nyx', 'snail', 'kalama'];
/** The world's body catalogue, built once (a program's answer, not an import: K14). */
const BODIES = join(REPO_ROOT, '.local/camera-reel/bodies');
function bodyCatalogue() {
  if (!existsSync(join(BODIES, 'bodies.json'))) execFileSync(process.execPath, [join(REPO_ROOT, 'v2/tools/import-body/presets.ts'), '--out', BODIES], { stdio: ['ignore', 'ignore', 'inherit'] });
  return BODIES;
}
/** How long a world may take to start (the new engine's world, then the launcher's page shell), and the launcher's
 *  wait for that shell (its own default is 90 s): Eden 2026 takes minutes on a busy machine (#5342). */
const WORLD_START_MS = 600_000, SHELL_WAIT_MS = 540_000;
/** Recorded before the scene's clock starts, so every page shows its first tick. */
const PREROLL_MS = 2000;
/** --past: the pages open this long before the scene's first moment, so Follow has the subject before it starts. */
const PAST_LEAD_S = 4;
/** What an interrupted run must stop: the scene's world and its pages (SIGINT, SIGTERM). */
const running = new Set();
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const ffmpeg = (args) => execFileSync('ffmpeg', args, { stdio: ['ignore', 'ignore', 'pipe'] });

/** A clip's width, px. */
const clipWidth = (file) => Number(execFileSync('ffprobe', ['-v', 'error', '-select_streams', 'v:0', '-show_entries', 'stream=width', '-of', 'csv=p=0', file], { encoding: 'utf8' }).trim());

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
  // a ride away from its stop (`boarding-frame-away`) is asked again when its refusal says it is back (setup waits that
  // long), else every 10 s until it is back or setup runs out
  for (;;) {
    if (state !== 'refused' || !/boarding-frame-away/.test(answer?.code ?? answer?.reason ?? '')) break;
    const back = backIn(answer), wait = back === null ? 10_000 : (back + 2) * 1000;
    if (back !== null) ctx.until = Math.max(ctx.until, Date.now() + wait + 30_000);
    else if (Date.now() >= ctx.until - 10_000) break;
    await sleep(wait); ({ answer, state } = await toEnd(seat, words, { ...ctx, poll }));
  }
  const code = answer?.code ?? answer?.reason ?? '';
  if (state === 'refused' && /no-ground-there/.test(code) && words[1]?.startsWith('walk:')) {
    const m = nearestWalk(answer);
    if (m) { words = [...words]; words[1] = `walk:${m[1]},${m[2]}`; ({ answer, state } = await toEnd(seat, words, ctx)); }
  }
  // a walk that ends a step short of its point (`walk.stopped-short`) is sent once more, as its refusal says
  if (state === 'refused' && /stopped-short/.test(code)) ({ answer, state } = await toEnd(seat, words, ctx));
  if (state === 'timeout') failStage(`setup ran past setup_max_s at ${step.who}: ${step.cmd.join(' ')}`);
  if (state === 'refused') failStage(`setup refused at ${step.who}: ${step.cmd.join(' ')} → ${code || JSON.stringify(answer).slice(0, 200)}`);
  // a `wait` that captures can answer first with events already waiting (a sync, earlier answers): it is asked again,
  // up to three times, until its answer holds what it captures
  for (let n = 0; n < 3 && words[0] === 'wait' && Object.values(step.capture ?? {}).some((key) => findKey(answer, key) === undefined); n++) ({ answer, state } = await toEnd(seat, words, { ...ctx, poll }));
  for (const [v, key] of Object.entries(step.capture ?? {})) {
    const value = findKey(answer, key);
    if (value === undefined) failStage(`setup: no ${key} in the answer to ${step.who}: ${step.cmd.join(' ')}`);
    ctx.vars[v] = String(value);
  }
  return answer;
}

/** Opens one take per variant (take.mjs); `takesReady` waits until every one is capturing. `$a` to `$f` in a variant's
 *  query are that seat's Soul id (#6508: `mine=mine=$d`). */
function openTakes({ scene, variants, page, follow, dir, software, gpu, souls = {}, seek = null, shape = null }) {
  const viewport = shape ?? (scene.shape === 'portrait' ? 'phone' : 'desktop'), hour = loadCatalogue().conventions.light[scene.light] ?? '13:00';
  return variants.map((v) => {
    const query = v.query.replace(/\$([a-f])\b/g, (m, k) => { if (!souls[k]) throw new StageError(`variant ${v.name}: no seat ${k}`); return souls[k]; });
    const url = variantUrl(page, { query: [query, `hour=${hour}`, 'camera-log=1'].filter(Boolean).join('&') }, follow);
    return { variant: v, url, ...openTake({ url, name: v.name, dir, viewport, follow, software, gpu, seek }) };
  });
}

async function takesReady(takes, log) {
  const until = sleep(240_000).then(() => { throw new StageError('a page did not arrive in 240 s'); });
  try { await Promise.race([Promise.all(takes.map((t) => t.ready)), until]); }
  catch (e) { await Promise.all(takes.map((t) => t.kill())); failStage(e instanceof StageError ? e.message : `a page did not open: ${String(e?.message ?? e).slice(0, 300)}`); }
  log(`recording: ${takes.map((t) => t.variant.name).join(', ')}`);
  return takes;
}

/** Ends the takes (`startMs` the scene's start). → seconds until every take was written */
async function endTakes(takes, startMs) {
  const t0 = Date.now();
  await Promise.all(takes.map(async (t) => { t.meta = await t.stop({ startMs }).catch((e) => { t.error = String(e?.message ?? e); return null; }); }));
  return +((Date.now() - t0) / 1000).toFixed(1);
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

/** Starts one world template for a run of its scenes: tried once more when it does not start. → {name, old, seats,
 *  bodies, used, dir, startS, attempts} (old null and `reason` set when it never started) */
export async function startWorld(name, { cat, out, port = 7440, bin, say = (s) => console.error(s) }) {
  const w = { name, ...cat.worlds[name] }, dir = resolve(out, '_worlds', name), log = (s) => say(`${name}: ${s}`);
  const world = { name, old: null, seats: {}, bodies: {}, used: new Set(), dir, attempts: [], startS: null, reason: null };
  const facts = factsFor(w);
  for (let attempt = 1; attempt <= 2; attempt++) {
    const t0 = Date.now(), wdir = join(dir, `world-${attempt}`);
    rmSync(wdir, { recursive: true, force: true });
    try {
      world.pageDir = wdir;
      world.old = await startOldPage({ template: w.template, facts, bodies: bodyCatalogue(), dir: wdir, port, childRange: `${port + 10}-${port + 19}`, bin, pinnedArtifacts: true, timeoutMs: WORLD_START_MS, shellWaitMs: SHELL_WAIT_MS, log });
      world.startS = +((Date.now() - t0) / 1000).toFixed(1);
      world.attempts.push({ ok: true, s: world.startS });
      log(`started in ${world.startS} s`);
      running.add(world.stopAll = () => stopWorld(world));
      return world;
    } catch (e) {
      const s = +((Date.now() - t0) / 1000).toFixed(1);
      world.reason = `the world did not start (${s} s): ${String(e?.message ?? e).slice(0, 300)}`;
      world.attempts.push({ ok: false, s, reason: world.reason });
      log(`${world.reason}${attempt < 2 ? '; trying once more' : ''}`);
    }
  }
  return world;
}

export async function stopWorld(world) {
  for (const s of Object.values(world.seats)) await s.stop().catch(() => {});
  world.seats = {};
  await world.old?.stop();
  world.old = null;
  running.delete(world.stopAll);
}

/** Stages and films one scene on a running world. → its record (also written to <dir>/scene.json) */
export async function runScene(scene, { cat, world, variants, out, labels, software = false, gpu = null, past = false, hand = [], viewport = null, fps = 25, say = (s) => console.error(s) }) {
  const dir = resolve(out, scene.id), t0 = Date.now();
  for (const d of ['aligned']) rmSync(join(dir, d), { recursive: true, force: true });
  mkdirSync(dir, { recursive: true });
  const record = { id: scene.id, n: scene.n, world: scene.world, set: scene.set, shape: scene.shape, light: scene.light, camera: scene.camera, variants: variants.map((v) => v.name), staged: false, reason: null, fallback: false, commands: [], timings: {} };
  const save = () => writeFileSync(join(dir, 'scene.json'), JSON.stringify(record, null, 1));
  const log = (s) => say(`${scene.id}: ${s}`);
  if (!world.old) { record.reason = `not staged: ${world.reason}`; save(); return record; }
  let takes = null;
  const seats = world.seats;
  const stopTakes = async () => { if (takes) for (const t of takes) await t.kill(); };
  try {
    running.add(stopTakes);
    const ctx = { seats, things: {}, bodies: world.bodies, vars: {}, log: (c) => record.commands.push({ ms: Date.now() - t0, ...c }) };
    for (const id of scene.souls) {
      if (!seats[id]) {
        seats[id] = await pairSeat({ world: world.old.world, dir: join(world.dir, 'seats'), label: id });
        const { body } = await seats[id].join();
        if (!body) failStage(`seat ${id} joined but has no body`);
        world.bodies[id] = body;
      } else if (world.used.has(id)) {
        // left by an earlier scene: stopped and stood up (sitting, riding); a refused rise means it was standing
        ctx.log({ who: id, words: ['stop'], answer: await seats[id].cli('stop') });
        await toEnd(seats[id], ['act', 'rise', '--wait'], { until: Date.now() + 60_000, log: ctx.log });
      }
      world.used.add(id);
    }
    // #6510: a scene with creator steps (`who: "creator"`): the world's creator, paired once per world; its words are
    // the creator client's (souls-god.mjs), `{ground}` the world's open ground
    if ([...(scene.setup ?? []), ...(scene.steps ?? [])].some((x) => x.who === 'creator')) {
      if (!seats.creator) {
        const god = await pairCreator({ world: world.old.world, worldDir: join(world.pageDir, 'world'), dir: world.dir });
        let nodes = [];
        for (let i = 0; i < 240 && !nodes.length; i++) { nodes = (await god('describe')).nodes ?? []; if (!nodes.length) await sleep(500); }
        world.ground = nodes.find((n) => /ground/.test(n.kind ?? ''))?.id ?? null;
        // (a creator's answer names its edit's world time `sequence`: no Soul receipt to wait on)
        seats.creator = { label: 'creator', soul: null, stop: () => god.quit(), cli: async (...w) => { const a = await god(...w); delete a.sequence; return a; } };
      }
      if (!world.ground) failStage("the creator's copy names no open ground");
      ctx.vars.ground = world.ground;
    }
    record.bodies_by_seat = Object.fromEntries(scene.souls.map((id) => [id, world.bodies[id]]));
    // each seat of the scene its own body preset, in seat order (no catalogue scene has a speaker whose body is kept);
    // a body not worn is recorded with its state, not failed
    record.body_presets_by_seat = {};
    for (const [i, id] of scene.souls.entries()) {
      const preset = BODY_PRESETS[i % BODY_PRESETS.length];
      const { answer, state } = await toEnd(seats[id], ['wear', preset], { until: Date.now() + 60_000, log: ctx.log });
      record.body_presets_by_seat[id] = state === 'done' ? preset : { preset, state, code: answer?.code ?? answer?.reason ?? null };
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
    // the pages open (a minute or more on a busy machine) while the setup places the Souls
    const follow = scene.camera?.mode === 'follow' ? seats[scene.camera.subject].soul : null;
    const souls = Object.fromEntries(scene.souls.map((id) => [id, seats[id].soul]));
    takes = openTakes({ scene, variants: past ? [] : variants, page: world.old.page, follow, dir, software, gpu, souls, shape: viewport });
    const opened = takesReady(takes, log).then(() => Date.now());
    opened.catch(() => {});
    for (const step of before) await setupStep(step, sctx);
    const setupAt = Date.now(), takesAt = await opened;
    await sleep(PREROLL_MS);
    let startMs = Date.now();
    if (ride) {
      const board = setup.at(-1), lead = scene.record.lead_s;
      for (;;) {
        const answer = await setupStep(board, sctx, false), at = Date.now(), n = takeoffIn(answer);
        if (n === null) failStage(`boarding named no take-off ("takes off in N s"): ${JSON.stringify(answer?.aboard ?? answer).slice(0, 200)}`);
        if (n >= lead + 3) { startMs = at + (n - lead) * 1000; record.takeoff = { inS: n, leadS: lead }; break; }
        if (Date.now() > sctx.until) failStage(`setup ran past setup_max_s waiting for a take-off at least ${lead + 3} s away`);
        await toEnd(seats[board.who], ['act', 'rise', '--wait'], sctx);
        await sleep(10_000);
      }
      await sleep(Math.max(0, startMs - Date.now()));
    }
    record.timings.setupS = +((startMs - s0) / 1000).toFixed(1);
    record.timings.pagesS = +((takesAt - s0) / 1000).toFixed(1);
    record.timings.placeS = +((setupAt - s0) / 1000).toFixed(1);
    record.staged = true; record.startMs = startMs;
    log(`staged; ${scene.length_s} s on the clock`);
    const endMs = startMs + scene.length_s * 1000;
    const playing = playSteps(scene, ctx, { startMs, endMs });
    // (#5389: the viewer's hand, on every page at once, at its time on the scene's clock)
    const hands = (async () => { for (const h of hand) { await sleep(Math.max(0, startMs + h.at * 1000 - Date.now())); if (Date.now() >= endMs) return; ctx.log({ hand: h, at: +((Date.now() - startMs) / 1000).toFixed(2) }); await Promise.all(takes.map((t) => t.hand(h).catch((e) => ctx.log({ hand: h, error: String(e.message ?? e) })))); } })();
    const startTick = takes[0] ? await takes[0].tick() : null;
    await sleep(Math.max(0, endMs - Date.now()));
    for (const id of scene.souls) ctx.log({ who: id, words: ['stop'], answer: await seats[id].cli('stop') });
    // a page on a busy machine can play the world slower than it runs: each take stays open until its page has shown
    // the scene's last moment (at most another length_s), so the side-by-side covers the whole scene
    const w0 = Date.now(), endTick = startTick === null ? null : startTick + scene.length_s / TICK_S;
    while (endTick !== null && Date.now() - w0 < scene.length_s * 1000 && (await Promise.all(takes.map((t) => t.tick()))).some((k) => k === null || k < endTick)) await sleep(500);
    record.timings.catchUpS = +((Date.now() - w0) / 1000).toFixed(1);
    record.timings.closeS = await endTakes(takes, startMs);
    await Promise.race([Promise.all([playing, hands]), sleep(5000)]);
    if (past) {
      // #5365: the same range again, from the world's history: each page lands on a moment link and plays it at x1
      const fromUs = startMs * 1000, toUs = endMs * 1000, p0 = Date.now();
      // a world whose Souls stand still writes no bundle after the scene's last one, which then never covers its end: the
      // subject waves once the scene is over, so the world writes on
      ctx.log({ who: scene.camera.subject, words: ['act', 'wave', 'for=2s'], answer: await seats[scene.camera.subject].cli('act', 'wave', 'for=2s') });
      const h = await historyCovering({ history: join(world.pageDir, 'world/world/history'), fromUs, toUs, log });
      // the subject's samples (the history names its node `<hex>.0` where the client says `<hex>-0`), not the seek's own
      // place at the range's first moment
      const node = world.bodies[scene.camera.subject].replace(/-(\d+)$/, '.$1');
      record.past = { fromUs, toUs, samples: sampleGaps(h.places.filter((x) => x.id === node && x.at > fromUs)) };
      log(`history covers the scene; the subject's places in it: ${JSON.stringify(record.past.samples)}`);
      takes = openTakes({ scene, variants, page: world.old.page, follow, dir, software, gpu, souls, seek: Math.floor((fromUs - PAST_LEAD_S * 1e6) / 1000 / (TICK_S * 1000)) });
      await takesReady(takes, log);
      const endTick = toUs / 1000 / (TICK_S * 1000), w1 = Date.now();
      while (Date.now() - w1 < (scene.length_s + PAST_LEAD_S + 60) * 1000 && (await Promise.all(takes.map((t) => t.tick()))).some((k) => k === null || k < endTick)) await sleep(500);
      await endTakes(takes, startMs);
      // the cut's clock: when the first page showed the scene's first moment (it played the past from then)
      const rows = logRows(JSON.parse(readFileSync(join(dir, `${takes[0].variant.name}.camera-log.json`), 'utf8')));
      const shown = rows.find(([, k]) => k >= fromUs / 1000 / (TICK_S * 1000));
      if (!shown) failStage('the past pages never showed the scene\'s first moment');
      record.liveStartMs = startMs; record.startMs = shown[0];
      record.timings.pastS = +((Date.now() - p0) / 1000).toFixed(1);
    }
  } catch (e) {
    record.reason = e instanceof StageError ? e.message : `error: ${String(e?.message ?? e).slice(0, 400)}`;
    if (takes) await Promise.all(takes.map((t) => t.kill()));
  } finally {
    running.delete(stopTakes);
    save();
  }
  const c0 = Date.now();
  if (record.staged) cut(scene, record, takes, dir, labels, log, fps);
  record.timings.cutS = +((Date.now() - c0) / 1000).toFixed(1);
  if (record.staged && scene.camera.mode === 'broadcast') yardstick(scene, record, takes, dir, log);
  record.timings.totalS = +((Date.now() - t0) / 1000).toFixed(1);
  save();
  return record;
}

/** #6505: a Broadcast take's rundown (take.mjs `<variant>.rundown.json`) scored as the live director's yardstick
 *  (score.mjs `scoreRundown`): kept in scene.json `rundown` per variant, and its table printed. */
function yardstick(scene, record, takes, dir, log) {
  record.rundown = {};
  for (const t of takes) {
    const file = join(dir, `${t.variant.name}.rundown.json`);
    if (!existsSync(file)) { log(`the ${t.variant.name} take kept no rundown`); continue; }
    try { record.rundown[t.variant.name] = scoreRundown(JSON.parse(readFileSync(file, 'utf8')), scene, record); } catch (e) { log(`rundown of ${t.variant.name}: ${String(e?.message ?? e).slice(0, 200)}`); }
  }
  if (Object.keys(record.rundown).length) log(`the yardstick:\n${printRundown(record.rundown)}`);
}

/** Picks every take's frames by the world tick each showed (its camera log) and joins the takes left to right with
 *  their labels. The single-offset cut on the page's tick attribute (`alignTakes`) is kept beside it for comparison. */
function cut(scene, record, takes, dir, labels, log, fps = 25) {
  try {
    const got = takes.map((t) => {
      if (!t.meta?.frames.length) throw Error(`the ${t.variant.name} take captured no frames${t.error ? ` (${t.error.slice(0, 200)})` : ''}`);
      const camlog = join(dir, `${t.variant.name}.camera-log.json`);
      if (!existsSync(camlog)) throw Error(`the ${t.variant.name} page kept no camera log`);
      const camLog = { ...JSON.parse(readFileSync(camlog, 'utf8')), scene: scene.id, variant: t.variant.name, bodies_by_seat: record.bodies_by_seat };
      writeFileSync(camlog, JSON.stringify(camLog));
      const startedAtMs = t.meta.frames[0].at, ticks = JSON.parse(readFileSync(join(dir, `${t.variant.name}.ticks.json`), 'utf8'));
      return { name: t.variant.name, url: t.url, size: t.meta.size, gl: t.meta.gl.renderer, software: t.meta.gl.software, gpu: t.meta.gl.gpu, faults: t.meta.faults, frames: t.meta.frames, rows: logRows(camLog), dropped: camLog.dropped, ticks, startedAtMs, durationSec: (t.meta.frames.at(-1).at - startedAtMs) / 1000 };
    });
    const during = { fromMs: record.startMs, toMs: record.startMs + scene.length_s * 1000 };
    // the take's faults (take.mjs): its first 20 page errors with their count, every lost or restored context, white
    // and unlit frames
    const faults = ({ errors, ...f }) => ({ ...f, errorCount: errors.length, errors: errors.slice(0, 20) });
    record.takes = got.map(({ name, url, size, gl, software, gpu, faults: f, frames, rows, dropped, ticks }) => ({ name, url, size, gl, software, gpu, faults: faults(f), frames: frames.length, logRows: rows.length, dropped, tickRows: ticks.length, fps: drawnFps(rows, during) }));
    record.lowFps = record.takes.filter((t) => !(t.fps.medianFps >= LOW_FPS)).map((t) => t.name);
    log(`drawn: ${record.takes.map((t) => `${t.name} ${t.fps.medianFps} fps median, ${t.fps.p5Fps} 5th percentile, ${t.gl}`).join('; ')}${record.lowFps.length ? ` — UNDER ${LOW_FPS} FPS: ${record.lowFps.join(', ')}` : ''}`);
    const a = alignFrames(got, { startEpochMs: record.startMs, lengthS: scene.length_s, fps });
    record.align = { startTick: a.startTick, lengthS: a.lengthS, residual: a.residual, residualOneOffset: a.residualOneOffset, behindWorld: a.behindWorld, takes: a.takes.map(({ pick: _p, ...t }) => t) };
    try { record.align.oneOffset = alignTakes(got, { startEpochMs: record.startMs, lengthS: scene.length_s }).drift; } catch { /* comparison only */ }
    if (a.residual && a.residual.maxS > DRIFT_LIMIT_S) { record.driftOverLimit = true; log(`residual ${a.residual.maxS} s is over ${DRIFT_LIMIT_S} s (longest stall ${Math.max(...a.takes.map((t) => t.stallS))} s)`); }
    mkdirSync(join(dir, 'aligned'), { recursive: true });
    // each clip's shared description (#5779): <clip>.meta.json
    const variantOf = (name) => takes.find((x) => x.variant.name === name)?.variant ?? { name };
    const describe = (file, names) => sidecar(file, reelClipFields(scene, { startMs: record.startMs, startTick: a.startTick }, names.map(variantOf)), { warn: log });
    const cuts = a.takes.map((t) => {
      const list = join(dir, `${t.name}.frames`, 'aligned.ffconcat'), f = join(dir, 'aligned', `${t.name}.mp4`);
      writeFileSync(list, pickList(t.pick, fps));
      ffmpeg(pickArgs(list, f, fps));
      describe(f, [t.name]);
      return f;
    });
    const side = join(dir, `${scene.id}.side.mp4`);
    ffmpeg(sideArgs(cuts, side, labels ? { chips: labels.chips, glyphs: labels.glyphs, widths: cuts.map(clipWidth) } : {}));
    describe(side, got.map((t) => t.name));
    record.side = { file: `${scene.id}.side.mp4`, order: got.map((t) => t.name) };
    log(`side by side (${record.side.order.join(' | ')}): residual max ${a.residual?.maxS ?? '-'} s, p95 ${a.residual?.p95S ?? '-'} s`);
  } catch (e) { record.filmed = false; record.cutError = String(e?.message ?? e).slice(0, 400); log(`cut failed: ${record.cutError}`); }
}

function parse(argv) {
  const o = {};
  for (let i = 0; i < argv.length; i++) {
    const k = argv[i];
    if (k === '--software') o.software = true;
    else if (k === '--past') o.past = true;
    else if (['--scene', '--set', '--variants', '--out', '--port', '--jobs', '--part', '--gpu', '--hand', '--viewport', '--fps'].includes(k)) o[k.slice(2)] = argv[++i];
    else throw Error(`unknown argument ${k}`);
  }
  return o;
}

/** --past (#5365): how far apart a body's places are in the history the page plays ([{at µs, p}] in time order): the
 *  median and largest gap in seconds, and the largest step in metres. */
export function sampleGaps(places) {
  const l = [...places].sort((a, b) => a.at - b.at), dt = [], dm = [];
  for (let i = 1; i < l.length; i++) { dt.push((l[i].at - l[i - 1].at) / 1e6); dm.push(Math.hypot(l[i].p[0] - l[i - 1].p[0], l[i].p[2] - l[i - 1].p[2])); }
  const sorted = [...dt].sort((a, b) => a - b), r = (x) => +x.toFixed(3);
  return { places: l.length, medianS: dt.length ? r(sorted[sorted.length >> 1]) : null, maxS: dt.length ? r(sorted.at(-1)) : null, maxStepM: dm.length ? r(Math.max(...dm)) : null };
}

/** Scenes grouped by world, the worlds in order of their first scene, the scenes in the order asked. */
export const byWorld = (scenes) => [...Map.groupBy(scenes, (s) => s.world)];

if (isMain(import.meta.url)) {
  const quit = async () => { for (const f of running) await f().catch(() => {}); process.exit(130); };
  process.on('SIGINT', quit); process.on('SIGTERM', quit);
  const o = parse(process.argv.slice(2)), cat = loadCatalogue();
  const scenes = selectScenes(cat, o), variants = parseVariants(o.variants ?? 'old,new');
  const stamp = new Date().toISOString().replace(/[-:]/g, '').replace(/\..*/, '');
  const out = resolve(o.out ?? join(REPO_ROOT, '.local/camera-reel/runs', stamp)), port = Number(o.port ?? 7440);
  const jobs = Math.max(1, Number(o.jobs ?? 1) || 1), worlds = byWorld(scenes);
  v2Web();
  bodyCatalogue();  // once, before any world's job starts
  const bin = releaseBin(), t0 = Date.now(), report = { variants: variants.map((v) => v.name), jobs, load: os.loadavg().map((x) => +x.toFixed(1)), worlds: [], scenes: [] };
  // --part <world> (set by --jobs): this process is one world's job, its report and labels under _worlds/<world>/
  const reportFile = o.part ? join(out, '_worlds', o.part, 'report.json') : join(out, 'report.json');
  const writeReport = () => writeFileSync(reportFile, JSON.stringify({ ...report, wallS: +((Date.now() - t0) / 1000).toFixed(1) }, null, 1));
  if (jobs > 1 && worlds.length > 1) {
    // one process of this runner per world template, `jobs` at a time: a world's start and a scene's cut never hold up
    // another world's takes
    const parts = worlds.map(([name, list]) => ({ name, row: { name, scenes: list.length, startS: null, attempts: [] }, scenes: [] })), queue = [...worlds.entries()];
    const job = async (slot) => {
      for (let next; (next = queue.shift());) {
        const [i, [name, list]] = next;
        mkdirSync(join(out, '_worlds', name), { recursive: true });
        const child = spawn(process.execPath, [process.argv[1], '--scene', list.map((s) => s.id).join(','), '--variants', o.variants ?? 'old,new', '--out', out, '--port', String(port + 20 * slot), '--part', name, ...(o.software ? ['--software'] : []), ...(o.past ? ['--past'] : []), ...(o.gpu ? ['--gpu', o.gpu] : []), ...(o.hand ? ['--hand', o.hand] : []), ...(o.viewport ? ['--viewport', o.viewport] : []), ...(o.fps ? ['--fps', o.fps] : [])],
          { stdio: ['ignore', 'ignore', 'inherit'], env: { ...process.env, V2_BIN: bin } });
        const end = async () => { child.kill('SIGTERM'); };
        running.add(end);
        const code = await new Promise((done) => child.on('exit', done));
        running.delete(end);
        try { const r = JSON.parse(readFileSync(join(out, '_worlds', name, 'report.json'), 'utf8')); parts[i] = { name, row: r.worlds[0], scenes: r.scenes }; }
        catch { parts[i].scenes = list.map((s) => ({ id: s.id, n: s.n, world: name, staged: false, reason: `not staged: the world's job ended (${code}) without a report` })); }
        report.worlds = parts.map((p) => p.row); report.scenes = parts.flatMap((p) => p.scenes);
        writeReport();
      }
    };
    await Promise.all(Array.from({ length: Math.min(jobs, worlds.length) }, (_, slot) => job(slot)));
  } else {
    const labelsDir = o.part ? join(out, '_worlds', o.part, '_labels') : join(out, '_labels');
    mkdirSync(labelsDir, { recursive: true });
    const labels = await renderLabels(variants.map((v) => v.name), labelsDir);
    for (const [name, list] of worlds) {
      console.error(`== ${name}: ${list.length} scene(s)`);
      const w0 = Date.now(), world = await startWorld(name, { cat, out, port, bin });
      const row = { name, scenes: list.length, startS: world.startS, attempts: world.attempts, loadAtStart: os.loadavg().map((x) => +x.toFixed(1)) };
      report.worlds.push(row);
      for (const scene of list) {
        console.error(`== ${scene.n} ${scene.id} (${scene.world})`);
        let r = await runScene(scene, { cat, world, variants, out, labels, software: o.software, gpu: o.gpu, past: o.past, hand: parseHand(o.hand), viewport: o.viewport ?? null, fps: Number(o.fps ?? 25) });
        if (!r.staged && scene.fallback && world.old) {
          console.error(`${scene.id}: ${r.reason}; trying its fallback`);
          const { note: _note, ...fields } = scene.fallback;
          r = { ...(await runScene({ ...scene, ...fields }, { cat, world, variants, out, labels, software: o.software, gpu: o.gpu, past: o.past, hand: parseHand(o.hand), viewport: o.viewport ?? null, fps: Number(o.fps ?? 25) })), fallback: true, firstReason: r.reason };
          writeFileSync(join(out, scene.id, 'scene.json'), JSON.stringify(r, null, 1));
        }
        const { commands: _c, ...brief } = r;
        report.scenes.push(brief);
        writeReport();
      }
      await stopWorld(world);
      row.wallS = +((Date.now() - w0) / 1000).toFixed(1); row.perSceneS = +(row.wallS / list.length).toFixed(1); row.loadAtEnd = os.loadavg().map((x) => +x.toFixed(1));
      writeReport();
    }
  }
  writeReport();
  for (const w of report.worlds) console.log(`${w.name.padEnd(20)} start ${w.startS ?? 'FAILED'} s (${w.attempts.length} attempt(s)), ${w.scenes} scene(s) in ${w.wallS} s: ${w.perSceneS} s a scene`);
  const fps = (s) => (s.takes ?? []).map((t) => `${t.name} ${t.fps?.medianFps ?? '-'}/${t.fps?.p5Fps ?? '-'} fps${t.fps?.medianFps >= LOW_FPS ? '' : ' LOW'}${t.software && !o.software ? ' SOFTWARE GL' : ''}${t.faults?.white.count ? ` WHITE ${t.faults.white.count}` : ''}${t.faults?.unlit.count ? ` UNLIT ${t.faults.unlit.count}` : ''}`).join(', ');
  for (const s of report.scenes) console.log([String(s.n).padStart(2), s.id.padEnd(32), s.staged ? (s.side ? 'filmed' : 'staged, not cut') : 'FAILED', s.align?.residual ? `residual ${s.align.residual.maxS}s` : '', fps(s), s.reason ?? s.cutError ?? ''].join('  '));
  const low = report.scenes.filter((s) => s.lowFps?.length);
  console.log(`${report.scenes.filter((s) => s.side).length}/${report.scenes.length} filmed in ${((Date.now() - t0) / 60000).toFixed(1)} min; frame rates are median/5th percentile drawn; ${low.length} scene(s) with a take under ${LOW_FPS} fps${low.length ? ` (${low.map((s) => s.id).join(', ')})` : ''}; ${reportFile}`);
}
