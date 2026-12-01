#!/usr/bin/env node
// The short served check before a long run (#5658): on the two-bay world, with the ordinary client and fake minds, two
// crews raise and hold bay 1's two frames (both holders stay), then a third crew of two seats one beam and then a
// second beside it. The crew's leader runs only what its client prints: each answer's `next` (or a refusal's `try`),
// else the first command `look` lists, for a bounded number of turns. Two cases a full run met:
//   1. a blocked stop: the crew's stop beside the bay is where the frames' holders stand (b2: `goal-unreachable`, then
//      no next step, and the crew held its beam for 12 minutes);
//   2. a diagonal arrival: the crew is walked to its place turned 45 degrees before its put (b2: refused
//      `part.grip-out-of-reach` twice, the crew left holding).
// Each case passes when its beam is in its place, or its crew ended free with nothing held and the same two then
// seated it. Anything else fails, with every command and its answer's code kept in <dir>/recover-check.json.
//
//   node tools/playtest/arena/new-engine/recover-check.mjs [--dir <folder>] [--turns 14]
//
// It reads the public stream for where things are and what is seated. Loopback only; its own folder; everything it
// started is stopped when it ends. Exit 0 only when both cases pass.
import { mkdirSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { isMain } from '../../../lib/is-main.mjs';
import { REPO_ROOT } from '../../../lib/paths.mjs';
import { startWorld, stopWorld } from './world.mjs';
import { pairSeat } from './seat.mjs';
import { streamViewer, closeViewers, clientKey } from '../../observer/new-engine/stream.mjs';
import { FACTS, GOAL_26, PLACES, laidOut, stageTwoBays } from './strangers-building.mjs';
import { judgeNodes } from './strangers.mjs';
import { followUp, toJoin, wordsOf } from './strangers-policy.mjs';
import { ROW, places } from '../../rack-bay/first-build.mjs';

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const plain = (kind) => String(kind ?? '').split('@')[0];
const P = places();

async function main() {
  const args = process.argv.slice(2), opt = (k, d) => { const i = args.indexOf(`--${k}`); return i >= 0 ? args[i + 1] : d; };
  const dir = resolve(opt('dir', join(REPO_ROOT, '.local/recover-check', String(Date.now())))), turns = Number(opt('turns', 14));
  mkdirSync(dir, { recursive: true });
  const t0 = Date.now(), out = { steps: [], cases: {} }, save = () => writeFileSync(join(dir, 'recover-check.json'), JSON.stringify(out, null, 1));
  const log = (s) => console.log(`${((Date.now() - t0) / 1000).toFixed(1)}s ${s}`);
  let world = null;
  const seats = {};
  try {
    world = await startWorld({ facts: join(REPO_ROOT, FACTS), dir: join(dir, 'world') });
    const viewer = await streamViewer({ world });
    await stageTwoBays({ world, dir, log, note: () => {} });
    if (!(await viewer.until((v) => laidOut(v.nodes).ok, 30_000))) throw new Error('the stream does not show the layout');
    const all = () => [...viewer.nodes.values()];
    const plan = clientKey(all().find((n) => GOAL_26.kind.test(String(n.kind ?? ''))).id);
    // a laid part by its place's name: the one of its kind nearest where the layout lays it (strangers-building.mjs)
    const laid = laidOut(viewer.nodes).parts;
    const { MOVED_TWO_BAYS } = await import('./strangers-building.mjs'), { pileOf } = await import('../../rack-bay/first-build.mjs');
    const partFor = (name) => {
      const kind = PLACES.find((p) => p.name === name).kind, frame = /^frame_/.test(name);
      // a frame is laid by its middle beside its place; any other part at its pile, or where the two-bay layout moved it
      const at = MOVED_TWO_BAYS[name] ?? (frame ? P[name].at : pileOf(name));
      const want = [(ROW[0] + at[0]) * 1e6, (ROW[1] + at[1]) * 1e6];
      const near = laid.filter((p) => plain(p.kind) === kind).map((p) => ({ p, d: Math.hypot(p.pos[0] - want[0], p.pos[2] - want[1]) })).sort((a, b) => a.d - b.d)[0];
      return clientKey(near.p.id);
    };
    const filled = () => judgeNodes(viewer.nodes, GOAL_26).places ?? [];
    for (const label of ['ada', 'bo', 'cy', 'di', 'ed', 'fy']) {
      seats[label] = await pairSeat({ world, dir: join(dir, 'seats'), label, owner: `owner-${label}`, name: label[0].toUpperCase() + label.slice(1) });
      await seats[label].cli('act', 'life:join', '--wait');
    }
    const run = async (who, command) => {
      const words = wordsOf(command), a = await seats[who].cli(...words);
      const refused = a.ok === false || a.phase === 'refused';
      out.steps.push({ s: Math.round((Date.now() - t0) / 100) / 10, who, command, ok: !refused, code: a.code ?? a.receipt?.reason ?? null, next: followUp(a)?.command ?? null });
      const said = refused ? String(a.detail ?? a.note ?? a.receipt?.answers?.at(-1)?.detail ?? '').slice(0, 260) : '';
      if (said) out.steps.at(-1).words = said;
      log(`${who}: ${command} -> ${refused ? `REFUSED ${a.code ?? a.receipt?.reason} (${said})` : 'ok'}${followUp(a) ? ` | next: ${followUp(a).command}` : ''}`);
      save();
      // after a refused put: where the public stream shows every body and every crew, metres on the ground
      if (refused && /^part put /.test(command)) {
        const m = (n) => (Array.isArray(n.pos) ? `${(n.pos[0] / 1e6).toFixed(2)},${(n.pos[2] / 1e6).toFixed(2)}` : '?');
        log(`  bodies: ${all().filter((n) => /^souls:body/.test(String(n.kind ?? ''))).map(m).join(' | ')}`);
        log(`  crews: ${all().filter((n) => Array.isArray(n.crewMembers) && n.crewMembers.length).map((n) => `${m(n)} (${n.crewMembers.length})`).join(' | ')}`);
      }
      return a;
    };
    // The leader's turns: what its client printed and nothing else, until `done()` or its turns are used.
    // One turn: the command the last answer left, else the first one `look` lists, else a short wait. → the next one.
    const turn = async (who, pending) => {
      let command = pending;
      if (!command) {
        const look = await seats[who].cli('look');
        command = toJoin(look)[0]?.command ?? 'wait 5';
      }
      const a = await run(who, command);
      // a Soul's agent thinks before its next command: 2.5 s here, as a run's quickest seats do (2 to 10 s)
      await sleep(2500);
      return followUp(a)?.command ?? null;
    };
    const lead = async (who, first, done, most = turns) => {
      let pending = first;
      for (let k = 0; k < most && !done(); k++) pending = await turn(who, pending);
      return done();
    };
    // whether the body `body` is in any crew, as its own client lists them
    const inACrew = async (who, body) => ((await seats[who].cli('carry', 'list')).crews ?? []).some((c) => (c.with ?? []).some((m) => m.body === body));
    const frontOf = async (who, crew) => ((await seats[who].cli('carry', 'list')).crews ?? []).find((c) => c.id === crew)?.with?.find((m) => m.role === 'front')?.body ?? null;
    // A crew for one part and one place, as strangers form it: one opens, the other joins.
    const form = async (opener, joiner, name) => {
      let opened = null;
      for (let k = 0; k < 5 && !opened?.crew; k++) {
        if (k) await sleep(3000);
        opened = await run(opener, `carry open ${partFor(name)} --to ${plan} ${name}`);
      }
      if (!opened.crew) throw new Error(`${opener} could not open a crew for ${name}: ${opened.code}`);
      // the joiner's copy shows the new crew a moment later: it asks again, a few times, as a Soul's agent does
      for (let k = 0; k < 8; k++) {
        const j = await run(joiner, `join ${opened.crew}`);
        if (j.ok !== false && j.phase !== 'refused') break;
        if (k === 7) throw new Error(`${joiner} could not join the crew for ${name}: ${j.code ?? j.receipt?.reason}`);
        await sleep(2000);
      }
      return opened.crew;
    };
    // Bay 1's two frames, raised and held by both of each crew.
    for (const [a, b, name] of [['ada', 'bo', 'frame_1'], ['cy', 'di', 'frame_2']]) {
      const crew = await form(a, b, name);
      if (!(await lead(a, `part raise ${crew} ${partFor(name)} ${plan} ${name}`, () => filled().includes(name)))) throw new Error(`${name} was not raised`);
    }
    // One beam's job by Ed and Fy; `before(crew)` is run once the crew holds its beam.
    const beam = async (name, before = null) => {
      const result = { name, in: false, freed: false, second: false };
      for (const attempt of [1, 2]) {
        // first each does what its client prints about the crew it was in (lets go of one whose part is seated)
        for (const who of ['ed', 'fy']) await lead(who, null, () => false, 2);
        const crew = await form('ed', 'fy', name);
        const taken = await run('ed', `part take ${crew} ${partFor(name)}`);
        let first = followUp(taken)?.command ?? null;
        if (attempt === 1 && before) first = await before(crew) ?? first;
        const ed = await frontOf('ed', crew);
        let free = false, pending = first;
        for (let k = 0; k < turns && !filled().includes(name) && !free; k++) {
          pending = await turn('ed', pending);
          free = ed !== null && !(await inACrew('ed', ed));
        }
        if (filled().includes(name)) { result.in = true; result.second = attempt === 2; break; }
        result.freed = free;
        if (!free) break;
        // the other of the crew lets go too, as its client tells it, before the second try
        await lead('fy', null, () => false, 4);
      }
      out.cases[name] = result; save();
      log(`${name}: ${result.in ? `in${result.second ? ', by the second crew' : ''}` : result.freed ? 'not in, its crew free' : 'NOT in, its crew still holding'}`);
      return result.in;
    };
    // 1: the stop beside the bay is where frame 1's and frame 2's holders stand.
    const one = await beam('beam_1_low_r');
    // 2: walked to its place turned 45 degrees, then asked to put.
    const [sx, sz] = [ROW[0] + P.beam_1_low_l.at[0], ROW[1] + P.beam_1_low_l.at[1]];
    const two = await beam('beam_1_low_l', async (crew) => { await run('ed', `carry to ${crew} ${(sx - 0.9).toFixed(3)},${sz.toFixed(3)} 45`); return `part put ${crew} ${plan} beam_1_low_l`; });
    out.pass = one && two; save();
    log(out.pass ? 'PASS: both beams are in' : 'FAIL');
  } catch (e) { out.failed = e.message; save(); log(`failed: ${e.message}`); }
  finally {
    for (const s of Object.values(seats)) await s.stop();
    closeViewers();
    if (world) await stopWorld(world);
  }
  process.exit(out.pass ? 0 : 1);
}

if (isMain(import.meta.url)) main();
