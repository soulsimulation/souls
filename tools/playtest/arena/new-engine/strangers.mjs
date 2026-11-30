#!/usr/bin/env node
// The strangers test (#5269 T1, plan section 3): independent seats, each its own process, folder, home and served
// client, all running one generic policy (strangers-policy.mjs) that knows no kind, no slot and no other seat. Each
// owner sends its Soul one message; nothing else steers them. The result is judged from the world's public stream
// only (observer/new-engine/stream.mjs): never a seat's copy, token or transcript.
//
//   node tools/playtest/arena/new-engine/strangers.mjs [--case rack-bay] [--seats 4] [--minutes 20] [--late 120] [--seed 1] [--dir <folder>] [--record <seconds>]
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
// The rack building case (E401, #5442; strangers-building.mjs): E305's empty world; its creator places the two-bay plan
// and its 26 parts, lying, and ends before any seat is paired. The verdict counts bay 1's 14 places; bay 2's 12 are
// reported only. The run starts only when the stream shows the whole layout. Not filmed (--record is refused).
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
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { isMain } from '../../../lib/is-main.mjs';
import { REPO_ROOT } from '../../../lib/paths.mjs';
import { startWorld, stopWorld } from './world.mjs';
import { pairSeat, seatEnv } from './seat.mjs';
import { mailboxSoul } from './director.mjs';
import { streamViewer, closeViewers } from '../../observer/new-engine/stream.mjs';
import { TEMPLATE, MAP, CAMERA, templateFacts } from '../../rack-bay/rack-bay.mjs';
import { FACTS, GOAL, filledPlaces, laidOut, stage } from './strangers-building.mjs';

export const POLICY = join(REPO_ROOT, 'tools/playtest/arena/new-engine/strangers-policy.mjs');
/** Each seat's think range (s), uneven, all within the plan's 2 to 90 s: quick, steady, slow, anything. */
export const THINK = [[2, 10], [5, 40], [20, 90], [2, 90], [10, 60], [2, 30]];
const NAMES = ['Ada', 'Bo', 'Cy', 'Di', 'Ed', 'Fy'];

/** The cases: what the creator stages, the owners' one message, and the goal the judge reads from the stream. */
export const CASES = {
  'rack-bay': { template: TEMPLATE, map: MAP, message: 'Please help build the rack bay.', goal: { kind: /(^|:)rack_bay(@|$)/, slots: 6 } },
  'rack-building': { facts: FACTS, stage, message: 'Please help build the rack building.', goal: GOAL },
};

/**
 * What the public stream shows of the goal, from its nodes (stream.mjs's `v.nodes`: id → {kind, parent, slot,
 * crewMembers}). → {found, filled, of, crews: [{id, members, holds}], held: members in crews, built, free, pass}, and
 * for a goal with named `places`, strangers-building.mjs's `filledPlaces`: only the first bay's count as filled.
 */
export function judgeNodes(nodes, goal) {
  const all = [...nodes.values()];
  const site = all.find((n) => goal.kind.test(String(n.kind ?? '')));
  const inside = site ? all.filter((n) => n.parent === site.id && n.slot != null) : [];
  const named = goal.places ? filledPlaces(inside, goal) : null;
  const filled = named ? named.places.length : new Set(inside.map((n) => n.slot)).size;
  const crews = all.filter((n) => Array.isArray(n.crewMembers) && n.crewMembers.length)
    .map((c) => ({ id: c.id, members: c.crewMembers.length, holds: all.filter((n) => n.parent === c.id).map((n) => n.kind) }));
  const built = !!site && filled >= goal.slots, free = crews.length === 0;
  return { found: !!site, filled, of: goal.slots, crews, held: crews.reduce((s, c) => s + c.members, 0), built, free, pass: built && free, ...(named ?? {}) };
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

async function main() {
  const args = process.argv.slice(2), opt = (k, d) => { const i = args.indexOf(`--${k}`); return i >= 0 ? args[i + 1] : d; };
  const c = CASES[opt('case', 'rack-bay')];
  if (!c) { console.error(`no case ${opt('case')}: ${Object.keys(CASES).join(', ')}`); process.exit(2); }
  const n = Number(opt('seats', 4)), minutes = Number(opt('minutes', 20)), late = Number(opt('late', 120)), seed = Number(opt('seed', 1));
  const dir = resolve(opt('dir', join(REPO_ROOT, '.local/strangers', new Date().toISOString().replace(/[:.]/g, '-'))));
  mkdirSync(dir, { recursive: true });
  const t0 = Date.now(), log = (s) => console.log(`${((Date.now() - t0) / 1000).toFixed(1)}s ${s}`);
  const out = { case: opt('case', 'rack-bay'), seats: n, minutes, late_s: late, seed, think: THINK.slice(0, n), message: c.message, timeline: [] };
  const save = () => writeFileSync(join(dir, 'strangers.json'), JSON.stringify(out, null, 2));
  const procs = [], seats = [], abort = new AbortController();
  let world = null, viewer = null, stopping = false, cleaned = null, page = null, clip = null, endClip = () => {};
  const record = Number(opt('record', 0));
  if (c.stage && record) { console.error('this case is not filmed'); process.exit(2); }
  // everything this run started ends with it, on its end or on a signal (the farm ends a job by SIGTERM)
  const cleanup = () => (cleaned ??= (async () => {
    for (const p of procs) { try { p.kill('SIGTERM'); } catch { /* gone */ } }
    if (procs.length) await new Promise((r) => setTimeout(r, 3000));
    for (const p of procs) { try { p.kill('SIGKILL'); } catch { /* gone */ } }
    for (const s of seats) await s.stop();
    out.perSeat = Object.fromEntries(seats.map((s) => [s.label, seatSummary(s.folder)]));
    save();
    closeViewers();
    endClip(); if (clip) out.clip = await clip;
    if (page) await page.stop(); else if (world) await stopWorld(world);
    save();
    log(`out ${join(dir, 'strangers.json')}`);
  })());
  const onSignal = (sig) => { if (stopping) return; stopping = true; out.stopped = sig; log(`${sig}: stopping`); abort.abort(Error(sig)); cleanup().finally(() => process.exit(1)); };
  process.on('SIGTERM', onSignal); process.on('SIGINT', onSignal); process.on('SIGHUP', onSignal);
  try {
    const facts = c.facts ? join(REPO_ROOT, c.facts) : templateFacts({ template: c.template, out: dir });
    if (record) {
      page = await (await import('./old-page.mjs')).startOldPage({ template: c.template, dir: join(dir, 'world'), facts, history: false, log });
      world = page.world;
    } else world = await startWorld({ facts, dir: join(dir, 'world'), signal: abort.signal });
    log(`world ${world.page}`);
    viewer = await streamViewer({ world });
    if (c.stage) {
      out.staged = [];
      await c.stage({ world, dir, log, note: (s) => { out.staged.push(s); save(); } });
      const shown = await viewer.until((v) => laidOut(v.nodes).ok, 30_000);
      out.layout = laidOut(viewer.nodes); save();
      if (!shown) throw new Error(`the stream does not show the layout: ${out.layout.why ?? viewer.errors[0]}`);
      log(`stream: the plan and ${out.layout.parts.length} loose parts`);
    }
    // each owner pairs its own Soul and sends it one message; the seats never meet but in the world
    for (let k = 0; k < n; k++) {
      const label = NAMES[k].toLowerCase();
      // a staged world's creator is the test person Ada: there each Soul is another test person's, as in E305
      const owner = c.stage ? `owner-${label}` : label;
      const s = await pairSeat({ world, dir: join(dir, 'seats'), label, owner, name: NAMES[k] });
      const r = await fetch(new URL('/v1/mailbox/put', world.directory), { method: 'POST', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ soul: mailboxSoul(s.soul), text: c.message, test_person: owner }) });
      if (!r.ok) throw new Error(`${label}: the owner's message answered ${r.status}`);
      seats.push(s);
      log(`${label}: paired ${s.soul}, owner's message sent`);
    }
    const startSeat = (k, delay) => {
      const s = seats[k], th = THINK[k % THINK.length];
      const p = spawn(process.execPath, [POLICY, '--folder', s.folder, '--soul', s.soul, '--think', th.join('-'), '--seed', String(seed * 100 + k), '--minutes', String(minutes)],
        { cwd: s.folder, env: seatEnv(s.home), stdio: ['ignore', 'ignore', 'pipe'] });
      p.stderr.on('data', (d) => log(`${s.label}: ${String(d).trim().slice(0, 300)}`));
      procs.push(p);
      log(`${s.label}: started${delay ? ` ${delay} s late` : ''}, thinks ${th.join('-')} s`);
    };
    if (record) {
      const { capture } = await import('../../../launch-video/capture.mjs'), { cameraShot } = await import('../../../launch-video/scene.mjs');
      const until = new Promise((r) => { endClip = r; });
      await new Promise((play) => { clip = capture({ url: page.page, out: join(dir, 'strangers.mp4'), seconds: record, size: '1280x720', hour: '12:00', shot: cameraShot({ fixed: CAMERA }, record, 16 / 9), fps: 30, mbps: 8, preset: 'veryfast', until, log, onPlay: play }).catch((e) => { log(`clip: ${e.message}`); play(); return { failed: e.message }; }); });
    }
    const start = Date.now();
    for (let k = 0; k < n - 1; k++) startSeat(k, 0);
    let lateStarted = false;
    const bound = start + (late + minutes * 60) * 1000;
    let last = '';
    while (Date.now() < bound && !stopping) {
      if (!lateStarted && Date.now() - start >= late * 1000) { startSeat(n - 1, late); lateStarted = true; }
      const j = judgeNodes(viewer.nodes, c.goal), key = JSON.stringify([j.found, j.filled, j.crews, j.places, j.rest, j.odd]);
      if (key !== last) { out.timeline.push({ s: Math.round((Date.now() - start) / 1000), ...j }); last = key; log(`stream: ${j.filled}/${j.of} filled, ${j.crews.length} crews, ${j.held} holding${j.places ? `; bay 1: ${j.places.join(' ') || 'none'}; bay 2: ${j.rest.length}/${j.restOf}; odd: ${j.odd.length}` : ''}`); save(); }
      if (j.pass) break;
      if (viewer.errors.length) { out.viewerErrors = viewer.errors.slice(0, 5); }
      await new Promise((r) => setTimeout(r, 2000));
    }
    const j = judgeNodes(viewer.nodes, c.goal);
    out.verdict = { ...j, s: Math.round((Date.now() - start) / 1000), boundS: late + minutes * 60 };
    log(`verdict: ${j.pass ? 'PASS' : 'stopped short'}: ${j.filled}/${j.of} filled, ${j.crews.length} crews holding ${j.held}`);
  } catch (e) { out.failed = e.message; log(`failed: ${e.message}`); }
  finally { await cleanup(); }
}

if (isMain(import.meta.url)) main().then(() => process.exit(0), (e) => { console.error(`strangers: ${e.stack ?? e.message}`); process.exit(1); });
