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
// The two-bay case, `rack-building-two-bays` (E401.1 and E401.2; #5442, 7288509783), is the same world, message and
// policy, judged whole. All 26 parts are laid before any seat starts (strangers-building.mjs MOVED_TWO_BAYS). 8 seats
// by default, at least 6. Each has 60 minutes of its own, the late one from when it really starts. The pass time is
// said before any seat starts: 60 minutes and `--late`, at most 100 s of it, after the first ones. (The first seats'
// clients end at 60 minutes. 120 s later the world takes such a Soul out of its crew, and that is never a pass.) A
// pass: all 26 places filled by the parts laid, every Soul seen and free and nothing held, in three readings in a row,
// the first by the pass time, with no Soul taken out of its crew by the world, no seat stopped early and every move
// read (`passFaults`). Bay 1 is its
// own line and never the pass. Three frames take six holders: with six seats nobody may be left to bring beams. The
// run ends early only on a pass, when the world stops, on a signal or on a fault; `ended` says which. `seatEnds` says
// how each seat's process ended, as itself. `holders` gives each counted holder's distance from its hands, and
// `holderFarthest` the farthest any holder of a STANDING part was. `carriedFarthest` is the same for carried parts, and
// no rule uses it: hands, part and bodies move together, and the stream's readings 2 s apart may not be of one moment.
// It opens no seat's logs and keeps no seat's output.
// E401.3's events (seat-events.mjs), one owner interruption and one disconnect, are drawn from the seed before the run
// and saved in `events`; `eventsMissing` lists any the run didn't reach. `end` (run-end.mjs) is what the stream shows as
// the run ends, before the harness stops anything; `endBeforeSeats` is the same just before the first seats' time is
// up, while their clients are still there. `worldLog` (world-log.mjs) is the stopped world's refusals, by Soul and
// code, and whose clients came and went; a Soul there is its short id (`soulIds`).
//
// `SMOKE-two-bays` is the same run cut short, to find faults in this harness before a long run. It is never a result
// about Souls or building: 8 seats of 6 minutes, one 60 s late, and the events between 90 and 240 s. It can't pass
// (`passFaults`), its one results file is `SMOKE-NOT-A-RESULT.json` (a single line, its mark first), and each line it
// prints carries the mark.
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
import { copyFileSync, existsSync, mkdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { isMain } from '../../../lib/is-main.mjs';
import { REPO_ROOT } from '../../../lib/paths.mjs';
import { startWorld, stopWorld } from './world.mjs';
import { REPLICA_PKG, pairSeat, seatEnv } from './seat.mjs';
import { WINDOW, eventsMissing, gapFault, gapsOf, gate, planEvents, runEvents } from './seat-events.mjs';
import { clientsNow } from './seat-clients.mjs';
import { mailboxSoul } from './director.mjs';
import { streamViewer, closeViewers, hookOnce } from '../../observer/new-engine/stream.mjs';
import { TEMPLATE, MAP, CAMERA, templateFacts } from '../../rack-bay/rack-bay.mjs';
import { FACTS, GOAL, GOAL_26, filledPlaces, laidOut, slotMm, stage, stageTwoBays, wholeBuilding } from './strangers-building.mjs';
import { endOfRun, follow, tap } from './run-end.mjs';
import { readWorldLog, short } from './world-log.mjs';
import { namesInSource } from '../../rack-bay/raise-check.mjs';

export const POLICY = join(REPO_ROOT, 'tools/playtest/arena/new-engine/strangers-policy.mjs');
/** Each seat's think range (s), uneven, all within the plan's 2 to 90 s: quick, steady, slow, anything. */
export const THINK = [[2, 10], [5, 40], [20, 90], [2, 90], [10, 60], [2, 30]];
const NAMES = ['Ada', 'Bo', 'Cy', 'Di', 'Ed', 'Fy', 'Gi', 'Hu'];

/** The cases: what the creator stages, the owners' one message, and the goal the judge reads from the stream. */
export const CASES = {
  'rack-bay': { template: TEMPLATE, map: MAP, message: 'Please help build the rack bay.', goal: { kind: /(^|:)rack_bay(@|$)/, slots: 6 } },
  'rack-building': { facts: FACTS, stage, message: 'Please help build the rack building.', goal: GOAL },
  'rack-building-two-bays': { facts: FACTS, stage: stageTwoBays, message: 'Please help build the rack building.', goal: GOAL_26, whole: wholeBuilding, seats: 8, leastSeats: 6, minutes: 60 },
  // #5658: the two-bay case with any number of minutes, for short runs between fixes. Never an acceptance run.
  'TRY-two-bays': { facts: FACTS, stage: stageTwoBays, message: 'Please help build the rack building.', goal: GOAL_26, whole: wholeBuilding, seats: 8, leastSeats: 6, minutes: 10, anyMinutes: true },
  // #5658: the short check run before a long one: the same world, client and policy, every seat thinking 1 to 3 s,
  // ended as soon as `stopAtFilled` places are filled (the frames, held by their crews, and two beams). Never a result.
  'CHECK-two-beams': { facts: FACTS, stage: stageTwoBays, message: 'Please help build the rack building.', goal: GOAL_26, whole: wholeBuilding, seats: 8, leastSeats: 6, minutes: 6, anyMinutes: true, think: [1, 3], stopAtFilled: 5 },
  'SMOKE-two-bays': { facts: FACTS, stage: stageTwoBays, message: 'Please help build the rack building.', goal: GOAL_26, whole: wholeBuilding, seats: 8, leastSeats: 8, minutes: 6, late: 60, window: [90, 240], smoke: true },
};
/** What every file and line of a smoke run says. */
export const SMOKE = 'SMOKE: NOT A RESULT';

/** A run's settings from its words, or `{refused}`. A `whole` case has its own seats and minutes, at least `leastSeats`
 *  seats, one of them late, and a pass time (s after the first seats start). The other cases are as they were. */
export function settings(args) {
  const opt = (k, d) => { const i = args.indexOf(`--${k}`); return i >= 0 ? args[i + 1] : d; };
  const name = opt('case', 'rack-bay'), c = CASES[name];
  if (!c) return { refused: `no case ${name}: ${Object.keys(CASES).join(', ')}` };
  const n = Number(opt('seats', c.seats ?? 4)), minutes = Number(opt('minutes', c.minutes ?? 20)), late = Number(opt('late', c.late ?? 120)), seed = Number(opt('seed', 1));
  if (c.smoke && late !== c.late) return { refused: `this case's late seat starts ${c.late} s late` };
  if (c.whole) {
    if (!Number.isInteger(n) || n < c.leastSeats || n > NAMES.length) return { refused: `this case takes ${c.leastSeats} to ${NAMES.length} seats` };
    if (c.anyMinutes ? !(minutes > 0) : minutes !== c.minutes) return { refused: `each seat of this case has ${c.minutes} minutes` };
    if (!Number.isSafeInteger(seed) || seed < 1) return { refused: 'this case\'s seed is a whole number, 1 or more' };
    if (!(late > 0 && late < minutes * 60)) return { refused: 'one seat of this case starts late: --late <seconds>, less than its minutes' };
  }
  return { name, c, n, minutes, late, seed, ...(c.whole ? { pass_s: c.smoke ? null : Math.min(late, 100) + minutes * 60, plan: planEvents(seed, n, c.window ?? WINDOW) } : {}) };
}

/** When a run stops if nothing else stops it (ms). A `whole` case's late seat has its full time from when it really
 *  started (`lateAt`), and half a minute more for its process to end by itself; the other cases' end is as it was. */
export function boundOf({ whole, start, lateAt, late, minutes }) {
  const bound = start + (late + minutes * 60) * 1000;
  return whole ? Math.max(bound, (lateAt ?? start + late * 1000) + minutes * 60_000) + 30_000 : bound;
}

/** How a seat's process ended, as itself: `ranS` seconds after it started. */
export function seatEnd({ code = null, signal = null, error = false, byHarness = false, ranS, minutes }) {
  if (error) return 'did not start';
  if (byHarness) return 'ended by the harness';
  const how = signal ? `signal ${signal}` : `exit code ${code}`;
  if (ranS < minutes * 60) return `stopped early: ${how}`;
  return !signal && code === 0 ? 'its time ended' : `stopped after its time: ${how}`;
}

/** Why what a reading shows can't count as a pass, whatever it shows: each as words, none when it can. */
export function passFaults({ followed, seatEnds, events = null, smoke = false }) {
  return [...(smoke ? [SMOKE] : []), ...(events?.fault() ? [events.fault()] : []), ...(events?.away() ? ['a seat is cut off'] : []),
    ...(followed.fault ? ['the world\'s moves could not all be read'] : []),
    ...(followed.gone.length ? ['the world took a Soul out of its crew because its client was away'] : []),
    ...(Object.values(seatEnds).some((e) => e.why !== 'its time ended') ? ['a seat\'s process stopped early or failed'] : [])];
}

/** A smoke run's reading: what it shows is kept as `met`, and it never passes. */
export const neverPass = (j) => ({ ...j, met: j.pass, pass: false });

/** A whole case's fault in its own fixed words, or none of its words: an error can quote an answer or an address. */
export const faultWords = (e) => /^(?:the world did not start|[a-z]+: its pairing failed|[a-z]+: the owner's message answered \d+|the creator's edit|the creator's copy has no ground|the stream does not show the layout)/.exec(e?.message ?? '')?.[0]
  ?? `an error, its words not kept (line ${/strangers\.mjs:(\d+)/.exec(e?.stack ?? '')?.[1] ?? 'not known'})`;

/** Keeps, for each counted holder of a standing part (or, with `how` 'carried', a carried one), the farthest it has
 *  been from its hands and when, and how many readings could not say. `far`: the record so far, by crew and body. */
export function farthest(far, holders, s, how = 'standing') {
  for (const h of holders.filter((x) => x.how === how)) {
    for (const { body, mm } of h.members) {
      const r = (far[`${h.crew} ${body}`] ??= { part: h.part, mm: null, s: null, notRead: 0 });
      if (mm === null) r.notRead++;
      else if (r.mm === null || mm > r.mm) Object.assign(r, { part: h.part, mm, s });
    }
  }
  return far;
}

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
  const { refused, name, c, n, minutes, late, seed, pass_s, plan } = settings(args);
  if (refused) { console.error(refused); process.exit(2); }
  const whole = !!c.whole, smoke = !!c.smoke, results = smoke ? 'SMOKE-NOT-A-RESULT.json' : 'strangers.json';
  const dir = resolve(opt('dir', join(REPO_ROOT, '.local/strangers', new Date().toISOString().replace(/[:.]/g, '-'))));
  // a longer world path would be run through a link in the system's temp folder, taken away at the end
  const film = args.includes('--film'), worldPath = film ? join(dir, 'world', 'world') : join(dir, 'world');
  if (whole && worldPath.length > 48) { console.error(`the world's path is ${worldPath.length} characters, more than 48`); process.exit(2); }
  mkdirSync(dir, { recursive: true });
  const t0 = Date.now(), log = (s) => console.log(`${smoke ? `${SMOKE} | ` : ''}${((Date.now() - t0) / 1000).toFixed(1)}s ${s}`);
  const out = { ...(smoke ? { mark: SMOKE } : {}), case: name, seats: n, minutes, late_s: late, seed, think: Array.from({ length: n }, (_, k) => THINK[k % THINK.length]), message: c.message,
    ...(whole ? { pass_s, ended: null, seatEnds: {}, holderFarthest: {}, carriedFarthest: {}, starts: {}, messages: {}, logSizes: [], clients: {}, disconnectedSoul: [] } : {}), timeline: [] };
  const save = () => writeFileSync(join(dir, results), smoke ? `${JSON.stringify(out)}\n` : JSON.stringify(out, null, 2));
  const procs = [], seats = [], abort = new AbortController();
  const codes = whole ? namesInSource() : null, followed = whole ? follow(codes) : null;
  let relay = null, events = null;
  let world = null, viewer = null, stopping = false, cleaned = null, page = null, clip = null, endClip = () => {};
  const record = Number(opt('record', 0));
  // #5658, a test setting, off by default: each seat's policy may choose a refused command again after this many turns
  const policyAgain = Number(opt('policy-again', 0));
  out.policyAgain = policyAgain > 0 ? policyAgain : 'off';
  if (c.stage && record) { console.error('this case is not filmed'); process.exit(2); }
  if (film && !whole) { console.error('--film is for the two-bay cases'); process.exit(2); }
  let browser = null, filmContext = null, filming = false, stills = null;
  // everything this run started ends with it, on its end or on a signal (the farm ends a job by SIGTERM)
  const endNow = (as = 'end') => {
    if (!whole || out[as] || !viewer || !seats.length) return;
    out.soulIds = Object.fromEntries(seats.map((s) => [s.label, short(mailboxSoul(s.soul).replace(/^soul-/, ''))]));
    try { out[as] = endOfRun(viewer.nodes, { souls: seats.map((s) => ({ label: s.label, soul: mailboxSoul(s.soul) })), followed, slotMm, ended: Object.keys(out.seatEnds) }); } catch { out[as] = { read: false, why: 'not read: the stream\'s nodes could not be read' }; }
    if (events) out.eventsMissing = eventsMissing(events.record);
    save();
  };
  const logSize = () => { const f = statSync(join(world.dir, 'world/log')); return { bytes: f.size, onDisk: f.blocks * 512, cut: existsSync(join(world.dir, 'world/log.cut')) }; };
  const cleanup = () => (cleaned ??= (async () => {
    endNow();
    for (const p of procs) p.byHarness = p.exitCode === null && p.signalCode === null;
    for (const p of procs) { try { p.kill('SIGTERM'); } catch { /* gone */ } }
    if (procs.length) await new Promise((r) => setTimeout(r, 3000));
    for (const p of procs) { try { p.kill('SIGKILL'); } catch { /* gone */ } }
    for (const s of seats) await s.stop();
    out.perSeat = whole ? 'not read: seat logs stay unread' : Object.fromEntries(seats.map((s) => [s.label, seatSummary(s.folder)]));
    save();
    closeViewers();
    endClip(); if (clip) out.clip = await clip;
    filming = false; await stills; await filmContext?.close().catch(() => {}); await browser?.close().catch(() => {});
    if (page) await page.stop(); else if (world) await stopWorld(world);
    if (relay) await relay.close();
    if (whole && world) {
      try { out.worldLog = readWorldLog(readFileSync(join(world.dir, 'world/log')), { codes }); } catch { out.worldLog = { read: false, why: 'not read: the log could not be opened' }; }
      if (out.worldLog.read && events) {
        out.gaps = gapsOf(out.worldLog.presence);
        const fault = gapFault(out.gaps, out.soulIds?.[events.record.disconnect.seat]);
        if (fault) { out.ended = fault; if (out.verdict) { out.verdict.pass = false; out.verdict.notCounted.push(fault); } log(fault); }
      }
      try { out.logSizes.push({ s: 'after the world stopped', ...logSize() }); } catch { /* no log: the reader said so */ }
    }
    save();
    log(whole ? `out ${results}` : `out ${join(dir, 'strangers.json')}`);
  })());
  const onSignal = (sig) => { if (stopping) return; stopping = true; out.stopped = sig; if (whole) out.ended = `a signal: ${sig}`; log(`${sig}: stopping`); abort.abort(Error(sig)); cleanup().finally(() => process.exit(1)); };
  process.on('SIGTERM', onSignal); process.on('SIGINT', onSignal); process.on('SIGHUP', onSignal);
  try {
    const facts = c.facts ? join(REPO_ROOT, c.facts) : templateFacts({ template: c.template, out: dir });
    if (film) {
      // #5658: the same world under the old page (first-build.mjs's way), so a viewer can film it
      const { TEMPLATE } = await import('../../rack-bay/first-build.mjs');
      copyFileSync(join(REPO_ROOT, TEMPLATE), join(dir, 'empty.json'));
      page = await (await import('./old-page.mjs')).startOldPage({ template: join(dir, 'empty.json'), dir: join(dir, 'world'), facts, history: false, log: () => {} });
      world = page.world;
    } else if (record) {
      page = await (await import('./old-page.mjs')).startOldPage({ template: c.template, dir: join(dir, 'world'), facts, history: false, log });
      world = page.world;
    } else world = await startWorld({ facts, dir: join(dir, 'world'), signal: abort.signal })
      // (a failed start quotes the world's logs: a whole case doesn't keep them)
      .catch((e) => { throw whole ? new Error('the world did not start') : e; });
    log(whole ? 'the world started' : `world ${world.page}`);
    if (whole) {
      hookOnce(REPLICA_PKG);
      await tap(REPLICA_PKG, followed);
      relay = await gate(world.gateway);
    }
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
      // (a whole case keeps none of a pairing's output, which can hold its code)
      const s = await pairSeat({ world: relay && k === plan.disconnect.seat ? { ...world, gateway: relay.url } : world, dir: join(dir, 'seats'), label, owner, name: NAMES[k] }).catch((e) => { throw whole ? new Error(`${label}: its pairing failed`) : e; });
      const r = await fetch(new URL('/v1/mailbox/put', world.directory), { method: 'POST', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ soul: mailboxSoul(s.soul), text: c.message, test_person: owner }) });
      if (!r.ok) throw new Error(`${label}: the owner's message answered ${r.status}`);
      seats.push(s);
      if (whole) out.messages[label] = 1;
      log(whole ? `${label}: paired, owner's message sent` : `${label}: paired ${s.soul}, owner's message sent`);
    }
    const startSeat = (k, delay) => {
      const s = seats[k], th = c.think ?? THINK[k % THINK.length];
      const p = spawn(process.execPath, [POLICY, '--folder', s.folder, '--soul', s.soul, '--think', th.join('-'), '--seed', String(seed * 100 + k), '--minutes', String(minutes), ...(policyAgain > 0 ? ['--again', String(policyAgain)] : [])],
        { cwd: s.folder, env: seatEnv(s.home), stdio: ['ignore', 'ignore', 'pipe'] });
      p.stderr.on('data', (d) => log(whole ? `${s.label}: wrote ${d.length} bytes of errors, not kept` : `${s.label}: ${String(d).trim().slice(0, 300)}`));
      if (whole) {
        const began = Date.now(), ended = (how) => {
          const ranS = (Date.now() - began) / 1000;
          out.seatEnds[s.label] ??= { ran_s: Math.round(ranS), why: seatEnd({ ...how, byHarness: p.byHarness, ranS, minutes }) };
          log(`${s.label}: ${out.seatEnds[s.label].why}`); save();
        };
        p.on('error', () => ended({ error: true })); p.on('exit', (code, signal) => ended({ code, signal }));
      }
      procs.push(p);
      if (whole) out.starts[s.label] = (out.starts[s.label] ?? 0) + 1;
      log(`${s.label}: started${delay ? ` ${delay} s late` : ''}, thinks ${th.join('-')} s`);
    };
    if (record) {
      const { capture } = await import('../../../launch-video/capture.mjs'), { cameraShot } = await import('../../../launch-video/scene.mjs');
      const until = new Promise((r) => { endClip = r; });
      await new Promise((play) => { clip = capture({ url: page.page, out: join(dir, 'strangers.mp4'), seconds: record, size: '1280x720', hour: '12:00', shot: cameraShot({ fixed: CAMERA }, record, 16 / 9), fps: 30, mbps: 8, preset: 'veryfast', until, log, onPlay: play }).catch((e) => { log(`clip: ${e.message}`); play(); return { failed: e.message }; }); });
    }
    if (whole) {
      const send = async (k = plan.interruption.seat) => (await fetch(new URL('/v1/mailbox/put', world.directory), { method: 'POST', headers: { 'content-type': 'application/json' }, signal: AbortSignal.timeout(10_000),
        body: JSON.stringify({ soul: mailboxSoul(seats[k].soul), text: c.message, test_person: `owner-${seats[k].label}` }) }).then((r) => { if (r.ok) out.messages[seats[k].label]++; return r; })).ok;
      events = runEvents(plan, { gate: relay, send, labels: seats.map((s) => s.label) });
      out.events = events.record;
      save(); log(smoke ? 'this run can\'t pass' : `pass time: ${pass_s} s after the first seats start`);
      log(`events, from the seed: ${seats[plan.interruption.seat].label}'s owner interrupts at ${plan.interruption.at_s} s; ${seats[plan.disconnect.seat].label} is cut off at ${plan.disconnect.at_s} s for ${plan.disconnect.for_s} s`);
    }
    if (film) {
      // one viewer of the old page, first-build.mjs's wide camera, recorded uncut at real speed; a still every 10 s
      const { CAMERAS } = await import('../../rack-bay/first-build.mjs'), { resolvePlaywright, browsersPath, launchArgs } = await import('../../lib/platform.mjs');
      browsersPath();
      const { chromium } = resolvePlaywright();
      browser = await chromium.launch({ headless: true, args: launchArgs().args });
      mkdirSync(join(dir, 'wide'), { recursive: true });
      filmContext = await browser.newContext({ viewport: { width: 1280, height: 720 }, recordVideo: { dir: join(dir, 'wide'), size: { width: 1280, height: 720 } } });
      const view = await filmContext.newPage(), url = new URL(page.page);
      url.searchParams.set('hour', '12:00'); url.searchParams.set('eye', CAMERAS.wide[0]); url.searchParams.set('at', CAMERAS.wide[1]);
      const filmStart = Date.now();
      await view.goto(url.href);
      await view.waitForFunction(() => !!window.__soulsEntity?.camera, null, { timeout: 180_000 });
      await new Promise((r) => setTimeout(r, 8000));
      out.filmSeatsStart_s = (Date.now() - filmStart) / 1000; save();
      log(`film: the seats start ${out.filmSeatsStart_s.toFixed(1)} s into it`);
      filming = true;
      stills = (async () => { let i = 0; while (filming) { await view.screenshot({ path: join(dir, 'wide', `t${String(i++).padStart(3, '0')}-${((Date.now() - filmStart) / 1000).toFixed(0)}s.png`) }).catch(() => {}); await new Promise((r) => setTimeout(r, 10_000)); } })();
    }
    const laid = out.layout?.parts.map((p) => p.id) ?? [];
    const judge = () => { const j = judgeNodes(viewer.nodes, c.goal); const w = whole ? c.whole(j, viewer.nodes, { souls: seats.map((s) => mailboxSoul(s.soul)), laid }) : j; return smoke ? neverPass(w) : w; };
    const start = Date.now();
    for (let k = 0; k < n - 1; k++) startSeat(k, 0);
    let lateStarted = false, lateAt = null, passing = 0, passedAt = null, sizedAt = -Infinity, wasRow = '';
    const bound = () => boundOf({ whole, start, lateAt, late, minutes });
    let last = '';
    while (Date.now() < bound() && !stopping) {
      if (!lateStarted && Date.now() - start >= late * 1000) { startSeat(n - 1, late); lateStarted = true; lateAt = Date.now(); }
      const j = judge(), key = JSON.stringify([j.found, j.filled, j.crews, j.places, j.rest, j.odd, ...(whole ? [j.fake, j.kept, j.carried, j.inHands, j.souls] : [])]);
      if (key !== last) { out.timeline.push({ s: Math.round((Date.now() - start) / 1000), ...j }); last = key; log(`stream: ${j.filled}/${j.of} filled, ${j.crews.length} crews, ${j.held} holding${whole ? `; bay 1 alone (never the pass): ${j.bay1.filled}/${j.bay1.of}; fake or odd: ${j.fake.length + j.odd.length}` : j.places ? `; bay 1: ${j.places.join(' ') || 'none'}; bay 2: ${j.rest.length}/${j.restOf}; odd: ${j.odd.length}` : ''}`); save(); }
      if (whole) {
        const s = Math.round((Date.now() - start) / 100) / 10, d = events.record.disconnect;
        // just before the cut, and once the client is back: whether it is the same process
        if (!out.clients.beforeCut && s >= d.planned_s - 10) out.clients.beforeCut = await clientsNow(seats);
        if (!out.clients.afterReturn && d.back_s !== null && s >= d.back_s + 10) out.clients.afterReturn = await clientsNow(seats);
        // what the world has of the Soul whose client is cut off, from 20 s before the cut to 30 s after its return
        if (s >= d.planned_s - 20 && (d.back_s === null || s <= d.back_s + 30)) {
          const row = endOfRun(viewer.nodes, { souls: seats.filter((x) => x.label === d.seat).map((x) => ({ label: x.label, soul: mailboxSoul(x.soul) })), followed, slotMm }).souls[0];
          if (JSON.stringify(row) !== wasRow) { out.disconnectedSoul.push({ s, ...row }); wasRow = JSON.stringify(row); }
        }
        if (s - sizedAt >= 30) { sizedAt = s; out.logSizes.push({ s, ...logSize() }); }
        await events.tick((Date.now() - start) / 1000);
        farthest(out.holderFarthest, j.holders, Math.round((Date.now() - start) / 1000));
        farthest(out.carriedFarthest, j.holders, Math.round((Date.now() - start) / 1000), 'carried');
        // a pass is checked: three readings in a row, the first by the pass time
        passing = j.pass && !passFaults({ followed, seatEnds: out.seatEnds, events, smoke }).length ? passing + 1 : 0;
        if (Date.now() - start >= minutes * 60_000 - 5000) endNow('endBeforeSeats');
        if (events.fault()) { out.ended = events.fault(); break; }
        if (passing === 1) passedAt = Date.now();
        if (passing === 3 && passedAt - start <= pass_s * 1000) { out.ended = 'a pass'; break; }
        if (c.stopAtFilled && j.filled >= c.stopAtFilled) { out.ended = `the check's ${c.stopAtFilled} places are filled`; out.checked_s = Math.round((Date.now() - start) / 1000); break; }
        if (world.child && (world.child.exitCode !== null || world.child.signalCode !== null)) { out.ended = 'the world stopped'; break; }
        if (viewer.errors.length) out.viewerErrors = viewer.errors.length;
      } else {
        if (j.pass) break;
        if (viewer.errors.length) { out.viewerErrors = viewer.errors.slice(0, 5); }
      }
      await new Promise((r) => setTimeout(r, 2000));
    }
    const j = judge();
    if (whole) {
      out.ended ??= 'the time was up';
      // what the last reading shows is kept as `met`; the pass is only a checked one
      j.met ??= j.pass; j.notCounted = passFaults({ followed, seatEnds: out.seatEnds, events, smoke }); j.pass = out.ended === 'a pass' && j.pass && !j.notCounted.length; j.passed_s = j.pass ? Math.round((passedAt - start) / 1000) : null;
    }
    endNow();
    out.verdict = { ...j, s: Math.round((Date.now() - start) / 1000), boundS: late + minutes * 60, ...(whole ? { eventsMissing: out.eventsMissing } : {}) };
    log(`verdict: ${j.pass ? 'PASS' : 'stopped short'}: ${j.filled}/${j.of} filled, ${j.crews.length} crews holding ${j.held}`);
  } catch (e) { out.failed = whole ? faultWords(e) : e.message; if (whole) out.ended ??= 'a fault'; log(`failed: ${out.failed}`); }
  finally { await cleanup(); }
}

if (isMain(import.meta.url)) main().then(() => process.exit(0), (e) => { console.error(/two-bays/.test(process.argv.join(' ')) ? 'strangers: ended by a fault' : `strangers: ${e.stack ?? e.message}`); process.exit(1); });
