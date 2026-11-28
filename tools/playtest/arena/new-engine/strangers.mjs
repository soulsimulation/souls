#!/usr/bin/env node
// The strangers test (#5269 T1, plan section 3): independent seats, each its own process, folder, home and served
// client, all running one generic policy (strangers-policy.mjs) that knows no kind, no slot and no other seat. Each
// owner sends its Soul one message; nothing else steers them. The result is judged from the world's public stream
// only (observer/new-engine/stream.mjs): never a seat's copy, token or transcript.
//
//   node tools/playtest/arena/new-engine/strangers.mjs [--case rack-bay] [--seats 4] [--minutes 20] [--late 120] [--seed 1] [--dir <folder>]
//
// The rack bay case: the Mars College camp template (rack-bay/rack-bay.mjs's TEMPLATE, exported with the Mars map),
// with its creator placing one yard live in one edit: a frame stand holding two frames, four loose beams (two each
// side of the bay, as the six-Soul yard lays bay 1's) and one empty bay of six slots. Each owner's message is the same
// line ("Please help build the rack bay."). Pass, from the stream: the bay holds a part in each of its slots, no crew
// holds a member or a load, within the time bound. The run stops at the pass or the bound.
//
// Uneven think times: each seat draws each pause from its own range inside 2 to 90 s (THINK), from its own seed. The
// last seat starts `--late` seconds (default 120) after the others: its process is started then, and it joins then.
//
// Out: `<dir>/strangers.json`: the verdict, the stream's timeline (slots filled, crews and what they held, when each
// changed), and per seat its commands and refusals by code, from the seat's own folder (`policy.jsonl`, the policy's
// turns, and `commands.jsonl`): those say where a run stopped, never whether it passed.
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
import { TEMPLATE, MAP, templateFacts, pairCreator, stageLive } from '../../rack-bay/rack-bay.mjs';

export const POLICY = join(REPO_ROOT, 'tools/playtest/arena/new-engine/strangers-policy.mjs');
/** Each seat's think range (s), uneven, all within the plan's 2 to 90 s: quick, steady, slow, anything. */
export const THINK = [[2, 10], [5, 40], [20, 90], [2, 90], [10, 60], [2, 30]];
const NAMES = ['Ada', 'Bo', 'Cy', 'Di', 'Ed', 'Fy'];

/** One yard for one bay, placed by the creator in one edit (`souls-god.mjs batch`): metres on mars-camp's open ground. */
export const YARD = { stand: [-6, 26], beams: [[-3.6, 26], [-2.8, 26], [9.6, 26], [10.4, 26]], bay: [6, 26] };
export function yardBatch(ground, at = YARD) {
  return [
    { op: 'place', name: 1, kind: 'mars:frame_stand', in: ground, at: [at.stand[0], 0, at.stand[1]], title: 'frame stand' },
    { op: 'place', name: 2, kind: 'mars:rack_upright', in: 1, slot: 1, title: 'rack frame 1' },
    { op: 'place', name: 3, kind: 'mars:rack_upright', in: 1, slot: 2, title: 'rack frame 2' },
    ...at.beams.map((p, k) => ({ op: 'place', name: 4 + k, kind: 'mars:rack_beam', in: ground, at: [p[0], 0, p[1]], title: `rack beam ${k + 1}` })),
    { op: 'place', name: 8, kind: 'mars:rack_bay', in: ground, at: [at.bay[0], 0, at.bay[1]], title: 'rack bay' },
  ];
}

/** The cases: what the creator stages, the owners' one message, and the goal the judge reads from the stream. */
export const CASES = {
  'rack-bay': { template: TEMPLATE, map: MAP, batch: yardBatch, message: 'Please help build the rack bay.', goal: { kind: /(^|:)rack_bay(@|$)/, slots: 6 } },
};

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
  const world = await startWorld({ facts: templateFacts({ template: c.template, out: dir }), dir: join(dir, 'world') });
  log(`world ${world.page}`);
  const procs = [], seats = [];
  let god = null, viewer = null;
  try {
    god = await pairCreator({ world, worldDir: world.dir, dir });
    const staged = await stageLive(god, log, undefined, (ground) => c.batch(ground));
    out.staged = { ok: staged.ok, failed: staged.failed ?? null }; save();
    if (!staged.ok) throw new Error(`staging failed: ${JSON.stringify(staged.failed)}`);
    viewer = await streamViewer({ world });
    // each owner pairs its own Soul and sends it one message; the seats never meet but in the world
    for (let k = 0; k < n; k++) {
      const label = NAMES[k].toLowerCase();
      const s = await pairSeat({ world, dir: join(dir, 'seats'), label, name: NAMES[k] });
      const r = await fetch(new URL('/v1/mailbox/put', world.directory), { method: 'POST', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ soul: mailboxSoul(s.soul), text: c.message, test_person: label }) });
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
    const start = Date.now();
    for (let k = 0; k < n - 1; k++) startSeat(k, 0);
    let lateStarted = false;
    const bound = start + (late + minutes * 60) * 1000;
    let last = '';
    while (Date.now() < bound) {
      if (!lateStarted && Date.now() - start >= late * 1000) { startSeat(n - 1, late); lateStarted = true; }
      const j = judgeNodes(viewer.nodes, c.goal), key = JSON.stringify([j.found, j.filled, j.crews]);
      if (key !== last) { out.timeline.push({ s: Math.round((Date.now() - start) / 1000), ...j }); last = key; log(`stream: ${j.filled}/${j.of} filled, ${j.crews.length} crews, ${j.held} holding`); save(); }
      if (j.pass) break;
      if (viewer.errors.length) { out.viewerErrors = viewer.errors.slice(0, 5); }
      await new Promise((r) => setTimeout(r, 2000));
    }
    const j = judgeNodes(viewer.nodes, c.goal);
    out.verdict = { ...j, s: Math.round((Date.now() - start) / 1000), boundS: late + minutes * 60 };
    log(`verdict: ${j.pass ? 'PASS' : 'stopped short'}: ${j.filled}/${j.of} filled, ${j.crews.length} crews holding ${j.held}`);
  } catch (e) { out.failed = e.message; log(`failed: ${e.message}`); }
  finally {
    for (const p of procs) { try { p.kill('SIGTERM'); } catch { /* gone */ } }
    await new Promise((r) => setTimeout(r, 3000));
    for (const p of procs) { try { p.kill('SIGKILL'); } catch { /* gone */ } }
    for (const s of seats) await s.stop();
    out.perSeat = Object.fromEntries(seats.map((s) => [s.label, seatSummary(s.folder)]));
    save();
    closeViewers();
    await god?.quit();
    await stopWorld(world);
    log(`out ${join(dir, 'strangers.json')}`);
  }
}

if (isMain(import.meta.url)) main().then(() => process.exit(0), (e) => { console.error(`strangers: ${e.stack ?? e.message}`); process.exit(1); });
