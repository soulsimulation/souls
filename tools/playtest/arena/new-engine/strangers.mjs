#!/usr/bin/env node
// The strangers test (#5269 T1, plan section 3): independent seats, each its own process, folder, home and served
// client, all running one generic policy (strangers-policy.mjs) that knows no kind, no slot and no other seat. Each
// owner sends its Soul one message; nothing else steers them. The result is judged from the world's public stream
// only (observer/new-engine/stream.mjs): never a seat's copy, token or transcript.
//
//   node tools/playtest/arena/new-engine/strangers.mjs [--case rack-bay] [--seats 4] [--minutes 20] [--late 120] [--seed 1] [--dir <folder>] [--record <seconds>]
//   node tools/playtest/arena/new-engine/strangers.mjs --case full-hall --minutes 7 [--disconnect <s>] [--record <seconds>] [--dir <folder>]
//        [--camera fixed|path] [--bodies <dir>] [--size 1280x720] [--fps 30]
//
// --record (#5377): the same world under the old page (old-page.mjs) and one uncut clip of the yard from rack-bay's
// fixed camera, `<dir>/strangers.mp4`, from the seats' start to the run's end or <seconds>. The verdict is still the
// stream's; the clip is for looking.
//
// The rack bay case: the Mars College camp template (rack-bay/rack-bay.mjs's TEMPLATE) exported with the Mars map, so
// its own rack yard is the construction kinds as it stands: a frame stand holding two frames, four loose beams and one
// empty bay of six slots (content/kinds/construction/rack_bay.json). Nothing is staged or seeded. Each owner's message
// is the same line ("Please help build the rack bay."). Pass, from the stream: the bay holds a part in each of its
// slots and no crew holds a member or a load, within the time bound. The run stops at the pass or the bound.
//
// The conference case (#5380, strangers-conference.mjs, which states its world, its rules and what it keeps): a hall
// lecture, two benches and a question stand, the message "Please help hold the hall lecture.", three seats or more.
// It keeps the public stream's record beside the verdict (`conference-record.json`) and, of each seat, only its
// refusals. It has no `--record`. Each case brings its own judge: a name with no case, or a case with no judge, is
// refused before anything starts. Its verdict is in no file until everything it started has been stopped: the last
// save (`final`) holds it, and what is printed is what that save holds. Any error, signal or failed save, at any point,
// makes it no pass, with a fixed reason, and the exit code is not 0.
//
// The full hall (#5709, strangers-hall.mjs): the conference case's world with six benches, judged the same, and a cast
// of sixteen seats, each with its own part, message and times (strangers-hall-seat.mjs): two talks one after the
// other, late arrivals, and everyone leaving on their own. `--disconnect <s>` stops one seated listener's seat then.
// `--record <s>` films it from the hall's fixed camera, as the rack bay's, or with `--camera path` the hall's moving one
// (HALL_PATH). `--bodies <dir>` (a built body catalogue, v2/tools/import-body/presets.ts) puts each seat in its own body
// (HALL_BODIES). `--size WxH` (default 1280x720) and `--fps` (default 30) are the clip's. `--late` does not apply.
//
// Uneven think times: each seat draws each pause from its own range inside 2 to 90 s (THINK), from its own seed. The
// last seat starts `--late` seconds (default 120) after the others: its process is started then, and it joins then.
//
// Out: `<dir>/strangers.json`: the verdict, the stream's timeline (slots filled, crews and what they held, when each
// changed), and per seat its commands and refusals by code, from the seat's own folder (`policy.jsonl`, the policy's
// turns, and `commands.jsonl`): those say where a run stopped, never whether it passed. Each seat's `ready` lists the
// crews its client said were ready (#5412: the world's `souls:activity-ready`), as its `wait` showed them.
// Fake minds only; loopback; its own folder under .local/. Everything it started is stopped when it ends.
import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import { basename, join, resolve } from 'node:path';
import { isMain } from '../../../lib/is-main.mjs';
import { REPO_ROOT } from '../../../lib/paths.mjs';
import { startWorld, stopWorld } from './world.mjs';
import { pairSeat, seatEnv } from './seat.mjs';
import { mailboxSoul } from './director.mjs';
import { streamViewer, closeViewers } from '../../observer/new-engine/stream.mjs';
import { TEMPLATE, MAP, CAMERA, templateFacts } from '../../rack-bay/rack-bay.mjs';
import { conferenceFacts, conferenceSeat, conferenceWatch, judgeConference } from './strangers-conference.mjs';
import { CAST, DISCONNECTS, HALL_BODIES, HALL_CAMERA, HALL_NAMES, HALL_PATH, HALL_SEAT, castArgs, hallFacts, hallSeat, hallTemplateFile } from './strangers-hall.mjs';

export const POLICY = join(REPO_ROOT, 'tools/playtest/arena/new-engine/strangers-policy.mjs');
/** Each seat's think range (s), uneven, all within the plan's 2 to 90 s: quick, steady, slow, anything. */
export const THINK = [[2, 10], [5, 40], [20, 90], [2, 90], [10, 60], [2, 30]];
const NAMES = ['Ada', 'Bo', 'Cy', 'Di', 'Ed', 'Fy'];

/** The cases: what the creator stages, the owners' one message, and the goal the judge reads from the stream. A
 *  case's `judge(look)` is its own (`look`: the viewer's nodes, and what its `watch` keeps); `key`, `line` and
 *  `says` are what the run compares and prints of its answer. `quiet`: no text but the harness's own is kept. */
export const CASES = {
  'rack-bay': {
    template: TEMPLATE, map: MAP, message: 'Please help build the rack bay.', goal: { kind: /(^|:)rack_bay(@|$)/, slots: 6 },
    judge: (look) => judgeNodes(look.nodes, CASES['rack-bay'].goal), key: (j) => [j.found, j.filled, j.crews],
    line: (j) => `${j.filled}/${j.of} filled, ${j.crews.length} crews, ${j.held} holding`, says: (j) => `${j.filled}/${j.of} filled, ${j.crews.length} crews holding ${j.held}`,
  },
  conference: {
    message: 'Please help hold the hall lecture.', atLeast: 3, quiet: true, facts: conferenceFacts, watch: conferenceWatch, seat: conferenceSeat,
    judge: (look) => judgeConference(look.record), key: (j) => [j.furthest, Object.values(j.rules).map((r) => r.result === 'met'), j.speakers, j.moves.counts],
    line: (j) => `furthest: ${j.furthest}`, says: (j) => `furthest: ${j.furthest}; ${Object.entries(j.rules).map(([k, r]) => `${k} ${r.result}`).join(', ')}`,
  },
};
// #5709: the full hall, the conference case with six benches and a cast of sixteen (strangers-hall.mjs), judged the same
CASES['full-hall'] = {
  ...CASES.conference, facts: hallFacts, seat: hallSeat, atLeast: CAST.length, most: CAST.length, names: HALL_NAMES,
  cast: CAST, castArgs, policy: HALL_SEAT, disconnects: DISCONNECTS, camera: HALL_CAMERA, path: HALL_PATH, bodies: HALL_BODIES, template: hallTemplateFile,
};

/** The case of that name, with its own judge; throws when there is none (never another case's, nor a name every object
 *  has), so nothing starts. */
export function caseOf(name, cases = CASES) {
  if (typeof name !== 'string' || !Object.hasOwn(cases, name)) throw new Error(`no such case: ${Object.keys(cases).join(', ')}`);
  const c = cases[name];
  for (const f of ['judge', 'key', 'line', 'says']) if (typeof c?.[f] !== 'function') throw new Error(`the case has no ${f}`);
  return c;
}

/** The case the options name (`opt(name, default)`), or a throw before anything starts: no such case, fewer seats than
 *  it takes, or a clip of a case that has none. */
export function chosen(opt, cases = CASES) {
  const c = caseOf(opt('case', 'rack-bay'), cases);
  if (c.quiet && !c.camera && opt('record', undefined) !== undefined) throw new Error('this case has no --record');
  if (c.atLeast && !(Number(opt('seats', c.most ?? 4)) >= c.atLeast)) throw new Error(`this case takes ${c.atLeast} seats or more`);
  if (c.most && !(Number(opt('seats', c.most)) <= c.most)) throw new Error(`this case takes ${c.most} seats at most`);
  if (!c.disconnects && opt('disconnect', undefined) !== undefined) throw new Error('this case has no --disconnect');
  if (!c.bodies && opt('bodies', undefined) !== undefined) throw new Error('this case has no --bodies');
  if (!['fixed', ...(c.path ? ['path'] : [])].includes(opt('camera', 'fixed'))) throw new Error(`--camera: fixed${c.path ? ' or path' : ''}`);
  return c;
}

/**
 * The run's watch, the same for every case: its judge, whole, each time, until it passes, `bound`, or `stopping()`.
 * `look(fresh)`: what the judge reads, with a fresh reading when asked. → its answer at the end
 */
export async function watchCase({ c, look, bound, stopping = () => false, before = () => {}, changed = () => {}, after = () => {}, now = Date.now, nap = (ms) => new Promise((r) => setTimeout(r, ms)) }) {
  let last = '';
  while (now() < bound && !stopping()) {
    before();
    const j = c.judge(look(true)), key = JSON.stringify(c.key(j));
    if (key !== last) { last = key; changed(j); }
    if (j.pass) break;
    after();
    await nap(2000);
  }
  return c.judge(look(false));
}

/**
 * What the public stream shows of the goal, from its nodes (stream.mjs's `v.nodes`: id → {kind, parent, slot,
 * crewMembers}). → {found, filled, of, crews: [{id, members, holds}], held: members in crews, built, free, pass}
 */
export function judgeNodes(nodes, goal) {
  const all = [...nodes.values()];
  const site = all.find((n) => goal.kind.test(String(n.kind ?? '')));
  const filled = site ? new Set(all.filter((n) => n.parent === site.id && n.slot != null).map((n) => n.slot)).size : 0;
  const crews = all.filter((n) => Array.isArray(n.crewMembers) && n.crewMembers.length)
    .map((c) => ({ id: c.id, members: c.crewMembers.length, holds: all.filter((n) => n.parent === c.id).map((n) => n.kind) }));
  const built = !!site && filled >= goal.slots, free = crews.length === 0;
  return { found: !!site, filled, of: goal.slots, crews, held: crews.reduce((s, c) => s + c.members, 0), built, free, pass: built && free };
}

/** Where each seat stopped, from its own folder: turns, commands by verb, refusals by code, its last choices. */
export function seatSummary(folder) {
  const rows = (f) => (existsSync(f) ? readFileSync(f, 'utf8').split('\n').filter(Boolean).map((l) => { try { return JSON.parse(l); } catch { return null; } }).filter(Boolean) : []);
  const turns = rows(join(folder, 'policy.jsonl')).filter((r) => r.turn > 0);
  const commands = rows(join(folder, 'commands.jsonl'));
  const count = (xs) => xs.reduce((m, k) => ((m[k] = (m[k] ?? 0) + 1), m), {});
  const refusedOf = (a) => a?.ok === false || a?.phase === 'refused';
  return {
    turns: turns.length,
    why: count(turns.map((t) => t.why)),
    commands: count(commands.map((c) => c.words?.[0])),
    refused: count(commands.filter((c) => refusedOf(c.answer)).map((c) => c.answer.code ?? c.answer.receipt?.reason ?? 'unnamed')),
    sawToJoin: turns.some((t) => Array.isArray(t.to_join) && t.to_join.length),
    sawWork: turns.filter((t) => Array.isArray(t.work) && t.work.length).map((t) => t.work).at(-1) ?? null,
    // #5412: each crew's `ready` its seat was told (its client's event: the crew, its load, the step it is ready for)
    ready: commands.flatMap((c) => (Array.isArray(c.answer?.events) ? c.answer.events : []))
      .filter((e) => e?.what === 'ready').map((e) => ({ activity: e.activity ?? null, load: e.load_id ?? e.load ?? null, step: e.step ?? null })),
    message: rows(join(folder, 'policy.jsonl')).find((r) => r.message !== undefined)?.message ?? null,
    last: turns.slice(-3).map((t) => ({ why: t.why, command: t.command, ok: t.ok, code: t.code })),
  };
}

/** What an error that ends the run prints: a quiet case's, one fixed line, as an error's words and its stack hold paths
 *  and may hold a pairing's answer. */
export const faultLine = (c, e) => (c?.quiet ? 'strangers: the run ended on an error, which is not printed' : `strangers: ${e.stack ?? e.message}`);

/** What a run uses outside this file: the tests give their own, so no test starts a world. */
const REAL = {
  write: writeFileSync, rename: renameSync, read: (f) => readFileSync(f, 'utf8'),
  cases: CASES, startWorld, stopWorld, streamViewer, closeViewers, pairSeat, spawn, templateFacts, fetch: (...a) => fetch(...a),
  print: (s) => console.log(s), printError: (s) => console.error(s), exit: (n) => process.exit(n), on: (name, f) => process.on(name, f),
  nap: (ms) => new Promise((r) => setTimeout(r, ms)), now: () => Date.now(),
};

/** What a quiet case prints when its last save fails: whatever its file says then is no result. */
export const NOT_SAVED = 'NO RESULT: the result wasn\'t saved';
/** What it prints when something fails after its result was printed: what was printed no longer holds. */
export const FAILED_AFTER = 'NO RESULT: the run failed after its result was printed';

/** Runs a case, and says nothing of an error that the case may not print. → the exit code */
export async function run(args, use = REAL) {
  const running = { c: null };
  try { return await main(args, use, running); } catch (e) {
    try { use.printError(faultLine(running.c, e)); } catch (e2) { if (!running.c?.quiet) throw e2; }
    return 1;
  }
}

async function main(args, use, running) {
  const { startWorld, stopWorld, streamViewer, closeViewers, pairSeat, spawn, templateFacts, fetch } = use;
  const opt = (k, d) => { const i = args.indexOf(`--${k}`); return i >= 0 ? args[i + 1] : d; };
  let c;
  try { c = chosen(opt, use.cases); } catch (e) { use.printError(e.message); return 2; }
  running.c = c;
  const n = Number(opt('seats', c.most ?? 4)), minutes = Number(opt('minutes', 20)), late = Number(opt('late', c.cast ? 0 : 120)), seed = Number(opt('seed', 1));
  const names = c.names ?? NAMES, disconnect = opt('disconnect', undefined) === undefined ? null : Number(opt('disconnect'));
  const dir = resolve(opt('dir', join(REPO_ROOT, '.local/strangers', new Date().toISOString().replace(/[:.]/g, '-'))));
  mkdirSync(dir, { recursive: true });
  const t0 = use.now(), log = (s) => use.print(`${((use.now() - t0) / 1000).toFixed(1)}s ${s}`);
  const out = { case: opt('case', 'rack-bay'), seats: n, minutes, late_s: late, seed, think: THINK.slice(0, n), message: c.message, timeline: [],
    ...(c.cast ? { cast: c.cast.slice(0, n).map(({ part, start_s, join_s, leave_s }) => ({ part, start_s, join_s, leave_s })), disconnect_s: disconnect } : {}) };
  const file = join(dir, 'strangers.json'), save = () => use.write(file, JSON.stringify(out, null, 2));
  const procs = [], seats = [], abort = new AbortController();
  let stage = 'making the world', watching = null;
  let world = null, viewer = null, stopping = false, cleaned = null, page = null, clip = null, endClip = () => {};
  const record = Number(opt('record', 0)), bodies = opt('bodies', null), size = opt('size', '1280x720'), fps = Number(opt('fps', 30));
  // a quiet case's verdict (`judged`) is kept out of its file until everything has stopped. `spoilt`: something failed
  let judged = null, spoilt = false, settled = false, leaving = null, finishing = null;
  /** The last save, whole or not at all: its file is replaced in one step, and read back. → the verdict it holds */
  const keep = () => {
    if (judged) out.verdict = { ...judged, ...(spoilt ? { pass: false } : {}) };
    out.final = true;
    const text = JSON.stringify(out, null, 2);
    use.write(`${file}.new`, text);
    use.rename(`${file}.new`, file);
    if (use.read(file) !== text) throw new Error('the saved result is not what was written');
    return JSON.parse(text).verdict ?? null;
  };
  /** Prints, and goes on if it cannot: what ends a run must end it all the same. */
  const tell = (f) => { try { f(); } catch { /* nothing can be printed */ } };
  /** A last save failed: it may still have left a file that says pass, so it is saved once more, as none. If that fails
   *  too, only this line and the exit code say so: whoever reads the file must ask for exit code 0. */
  const lost = () => {
    spoilt = true;
    out.failed ??= 'while saving the result';
    try { keep(); } catch { /* the line and the exit code say it */ }
    tell(() => use.print(NOT_SAVED));
  };
  /** Something failed, at any point (`how`: its fixed reason, the first of each kind kept): the run is no pass, and a
   *  result already saved is saved again as none. */
  const spoil = (how) => {
    spoilt = true;
    for (const [k, v] of Object.entries(how)) out[k] ??= v;
    if (!settled) return;
    tell(() => use.print(FAILED_AFTER));
    try { keep(); } catch { lost(); }
  };
  /** A quiet case's clean-up goes on past a step that fails, so what comes after it is stopped too; any other's stops. */
  const step = async (f) => {
    if (!c.quiet) return f();
    try { await f(); } catch (e) { spoil({ failed: 'while cleaning up' }); tell(() => use.printError(faultLine(c, e))); }
  };
  /** A stop can fail by what it answers: a quiet case takes only one that says it stopped. */
  const sure = (stopped) => { if (c.quiet && !stopped) throw new Error('not stopped'); };
  // everything this run started ends with it, on its end or on a signal (the farm ends a job by SIGTERM)
  const cleanup = () => (cleaned ??= (async () => {
    for (const p of procs) { try { p.kill('SIGTERM'); } catch { /* gone */ } }
    if (procs.length) await step(() => use.nap(3000));
    for (const p of procs) { try { p.kill('SIGKILL'); } catch { /* gone */ } }
    // a seat `--disconnect` stopped has no client left to stop
    for (const s of seats) await step(async () => { if (!s.gone) sure((await s.stop())?.ok === true); });
    await step(() => { out.perSeat = Object.fromEntries(seats.map((s) => [s.label, (c.seat ?? seatSummary)(s.folder)])); });
    await step(save);
    await step(closeViewers);
    endClip(); if (clip) out.clip = await clip;
    await step(async () => { if (page) await page.stop(); else if (world) sure((await stopWorld(world))?.stopped === true); });
    if (c.quiet) return;
    save();
    log(`out ${file}`);
  })());
  /** A quiet case's end: everything stopped, then its record and its result saved, then what was saved printed. It
   *  never throws. */
  const finish = () => (finishing ??= (async () => {
    await null; // `finishing` is set before anything is stopped, so a fault on the way does not start this again
    await cleanup();
    try {
      // a run that failed or was stopped before its verdict says how far it got
      if (watching && !judged) judged = c.judge(watching.look(false));
      let says = '';
      try { if (judged) says = c.says(judged); } catch { spoil({ failed: 'while printing the result' }); }
      if (watching) use.write(join(dir, 'conference-record.json'), JSON.stringify(watching.look(false).record));
      const kept = keep();
      settled = true;
      log(kept ? `verdict: ${kept.pass ? 'PASS' : 'stopped short'}: ${says}` : 'verdict: none');
      log(`out ${basename(file)}`);
    } catch { if (settled) spoil({ failed: 'while printing the result' }); else lost(); }
  })());
  const leave = () => (leaving ??= finish().finally(() => use.exit(1)));
  const onSignal = (sig) => {
    if (c.quiet) {
      spoil({ stopped: sig });
      stopping = true; abort.abort(Error(sig)); leave();
      tell(() => log(`${sig}: stopping`));
      return;
    }
    if (stopping) return; stopping = true; out.stopped = sig; log(`${sig}: stopping`); abort.abort(Error(sig)); cleanup().finally(() => use.exit(1));
  };
  use.on('SIGTERM', onSignal); use.on('SIGINT', onSignal); use.on('SIGHUP', onSignal);
  // an error nothing caught (the stream's own polling, a child's event) prints its stack and ends the run where it is;
  // a quiet case's says one fixed line, and what the run started is stopped first
  const onFault = (e) => {
    spoil({ failed: `while ${stage}` });
    stopping = true; abort.abort(Error('fault')); leave();
    tell(() => use.printError(faultLine(c, e)));
  };
  if (c.quiet) { use.on('uncaughtException', onFault); use.on('unhandledRejection', onFault); }
  try {
    const facts = c.facts ? await c.facts(dir) : templateFacts({ template: c.template, out: dir });
    if (record) {
      page = await (await import('./old-page.mjs')).startOldPage({ template: typeof c.template === 'function' ? c.template(dir) : c.template, dir: join(dir, 'world'), facts, history: false, bodies, log });
      world = page.world;
    } else world = await startWorld({ facts, dir: join(dir, 'world'), bodies, signal: abort.signal });
    log(c.quiet ? 'world ready' : `world ${world.page}`);
    stage = 'reading the stream';
    viewer = await streamViewer({ world });
    if (c.watch) watching = await c.watch(viewer);
    stage = 'pairing the seats';
    // each owner pairs its own Soul and sends it one message; the seats never meet but in the world
    for (let k = 0; k < n; k++) {
      const label = names[k].toLowerCase();
      const s = await pairSeat({ world, dir: join(dir, 'seats'), label, name: names[k] });
      const r = await fetch(new URL('/v1/mailbox/put', world.directory), { method: 'POST', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ soul: mailboxSoul(s.soul), text: c.cast?.[k]?.message ?? c.message, test_person: label }) });
      if (!r.ok) throw new Error(`${label}: the owner's message answered ${r.status}`);
      seats.push(s);
      log(c.quiet ? `${label}: paired, owner's message sent` : `${label}: paired ${s.soul}, owner's message sent`);
    }
    if (watching) { stage = 'reading the lecture'; await watching.begin(seats.map((s) => s.soul)); }
    stage = 'running the seats';
    const startSeat = (k, delay) => {
      const s = seats[k], th = THINK[k % THINK.length];
      // a cast's seat runs its case's program with its part and times; any other, the one policy
      const args = c.cast ? [c.policy, '--folder', s.folder, '--soul', s.soul, '--seed', String(seed * 100 + k), ...c.castArgs(k, c.cast, bodies ? c.bodies : null)]
        : [POLICY, '--folder', s.folder, '--soul', s.soul, '--think', th.join('-'), '--seed', String(seed * 100 + k), '--minutes', String(minutes)];
      const p = spawn(process.execPath, args,  // client-home: s.home, pairSeat's, ended with this process's served run
        { cwd: s.folder, env: seatEnv(s.home), stdio: ['ignore', 'ignore', 'pipe'] });
      p.stderr.on('data', (d) => log(c.quiet ? `${s.label}: wrote ${d.length} bytes of errors` : `${s.label}: ${String(d).trim().slice(0, 300)}`));
      procs.push(p); s.proc = p;
      log(`${s.label}: started${delay ? ` ${delay} s late` : ''}${c.cast ? `, ${c.cast[k].part}` : `, thinks ${th.join('-')} s`}`);
    };
    if (record) {
      const { capture } = await import('../../../launch-video/capture.mjs'), { cameraShot } = await import('../../../launch-video/scene.mjs');
      const [w, h] = size.split('x').map(Number), camera = opt('camera', 'fixed') === 'path' ? { path: c.path } : { fixed: c.camera ?? CAMERA };
      const until = new Promise((r) => { endClip = r; });
      await new Promise((play) => { clip = capture({ url: page.page, out: join(dir, 'strangers.mp4'), seconds: record, size, hour: '12:00', shot: cameraShot(camera, record, w / h), fps, mbps: Math.max(8, Math.round((w * h * fps) / 5e6)), preset: 'veryfast', until, log, onPlay: play }).catch((e) => { log(`clip: ${e.message}`); play(); return { failed: e.message }; }); });
    }
    const start = use.now();
    // a cast's seats start at their own times (`before`); any other's all at once, but the last
    const started = new Set(), at = () => (use.now() - start) / 1000;
    if (!c.cast) for (let k = 0; k < n - 1; k++) startSeat(k, 0);
    let lateStarted = !!c.cast;
    /** A cast's seats due now, and `--disconnect`: its seat's program is stopped, which stops its served client. */
    const due = () => {
      for (let k = 0; c.cast && k < n; k++) if (!started.has(k) && at() >= c.cast[k].start_s) { started.add(k); startSeat(k, c.cast[k].start_s); }
      const gone = seats[c.disconnects];
      if (disconnect !== null && !out.disconnected && gone?.proc && at() >= disconnect) {
        gone.proc.kill('SIGTERM'); gone.gone = true;
        out.disconnected = { seat: gone.label, s: Math.round(at()) };
        log(`${gone.label}: disconnected`);
      }
    };
    const bound = start + (late + minutes * 60) * 1000;
    const j = await watchCase({
      c, bound, now: use.now, nap: use.nap, stopping: () => stopping, look: (fresh) => (watching ? watching.look(fresh) : { nodes: viewer.nodes }),
      before: () => { due(); if (!lateStarted && use.now() - start >= late * 1000) { startSeat(n - 1, late); lateStarted = true; } },
      changed: (j) => { const { pass, ...seen } = j; out.timeline.push({ s: Math.round((use.now() - start) / 1000), ...(c.quiet ? seen : j) }); log(`stream: ${c.line(j)}`); save(); },
      after: () => { if (viewer.errors.length) { out.viewerErrors = c.quiet ? viewer.errors.length : viewer.errors.slice(0, 5); } },
    });
    const verdict = { ...j, s: Math.round((use.now() - start) / 1000), boundS: late + minutes * 60 };
    if (c.quiet) { judged ??= verdict; stage = 'cleaning up'; } else {
      out.verdict = verdict;
      log(`verdict: ${j.pass ? 'PASS' : 'stopped short'}: ${c.says(j)}`);
    }
  } catch (e) {
    // a quiet case keeps where it failed, never the error's words: a pairing's hold the pairing's own answer
    if (c.quiet) {
      spoil({ failed: `while ${stage}` });
      tell(() => log(`failed: ${out.failed}`));
    } else {
      out.failed = e.message;
      log(`failed: ${out.failed}`);
    }
  } finally { if (c.quiet) await finish(); else await cleanup(); }
  return spoilt ? 1 : 0;
}

if (isMain(import.meta.url)) run(process.argv.slice(2)).then((code) => process.exit(code));
