#!/usr/bin/env node
// Four humanoid Souls build one pallet-rack bay in a Mars College world and take it down again, each driven only by its
// own client commands (`src/cli/souls.mjs`: `carry …`, `part …`). Nothing reaches into the world any other way: every
// step below is one Soul's own command line, logged with its answer. The client is soul's (soulsimulation/soul, at or
// after its #136, `carry grip <frame> left|right --out`): `SOUL_CLIENT_SRC=<a soul checkout>/src`; without it the copy
// in v2/client/src runs, which predates #136 and is refused at the take-down's first hold.
//
// An unbraced frame stands only while two hold it (the frame's entry, `hold_crew` 2: `support.holders` refuses a
// leave that would leave one), so a bay takes six: two hold each frame until both low beams brace it, two seat the
// beams.
//
// The Mars College camp template (worlds/templates/mars-camp.json) holds a rack yard in the construction kinds
// (content/kinds/construction: mars:frame_stand, mars:rack_upright, mars:rack_beam, mars:rack_bay): a frame stand with
// two frames, two loose beams and one bay site on the open ground south of the campfire. The Mars map
// (content/worlds/mars/map.json) names their copies those kinds, so the template exported with it is a buildable world
// as it is; nothing is seeded.
//
//   local   the template's world served like production under the old page (arena/new-engine/old-page.mjs), six
//           test Souls paired, the steps run against the template's own yard, and with --record <seconds> one uncut
//           clip of the old page at a fixed camera on the yard. Then the creator places one more frame live with a
//           title ("spare frame"), and Ada and Bo take it and lay it down again, naming it only by that title.
//             node tools/playtest/rack-bay/rack-bay.mjs local [--template worlds/templates/mars-camp.json] [--dir <folder>] [--record 240]
//           With --stage live the yard is placed instead by the world's creator in one `souls-god.mjs batch`, as a staged
//           world on soul.game would get it, each thing titled ("rack frame 1"); its slots have their points (#4688).
//           It goes 6 m south of the template's own yard (`AT_LIVE`), which that world still holds as plain things. A
//           live-placed stand is walked over as a seeded one is (no walk box), so a frame carried back comes down into
//           it and its `part put` is not refused `part.not-held`.
//           With --crew 6 six Souls build two bays side by side in a run, from a yard the creator places live (two
//           stands of two frames, eight beams, the two bays, and a 6.1 m frame): each bay's frames by two, who hold
//           it until its low beams brace it, its four beams by the other two, each beam from the side of the bay its
//           slot is on (two lie west of each bay, two east), lined up outside and set in by its put; then all six carry
//           the 6.1 m frame together, one at each of its six grips (`buildTwoBays`); then both bays come down, the
//           second first, each beam laid back where it lay and each frame back in its stand (`takeDownTwoBays`).
//             node tools/playtest/rack-bay/rack-bay.mjs local --crew 6 [--record 1800]
//   stage   the creator's `souls-god.mjs` lines that place the same yard live in a staged world (printed, not run):
//             node tools/playtest/rack-bay/rack-bay.mjs stage
//   run     the steps against six Souls already paired and standing in a world (soul.game's staged test world):
//             node tools/playtest/rack-bay/rack-bay.mjs run --folder <home folder> --souls ada=<soul id>,bo=<id>,cy=<id>,di=<id>,ed=<id>,fy=<id>
//           The folder is where `node souls.mjs` runs for them (its `.souls/`). Ids come from Ada's own `query find`.
//   print   the steps as the shell lines a person types, one Soul each, crews and ids as names to fill in.
//
// The steps (`buildAndTakeDown`): Ada and Bo carry frame 1 from the stand into the bay's upright_a, and Ed and Fy take
// it over where it stands, either side of it and off its line (`carry grip <frame> left|right --out 0.5`, clear of the
// beam carriers); Ada and Bo carry frame 2 into upright_b, and Cy and Di take it over; Ada and Bo seat both low beams;
// everyone lets go and the bay stands unheld. Take-down: Ed and Fy hold frame 1 and Cy and Di frame 2 the same way;
// Ada and Bo lift each beam out and lay it where it lay, then carry each frame back into its stand slot as its holders
// let go. The run's transcript is
// `<dir>/rack-bay.json`.
import { spawn } from 'node:child_process';
import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { isMain } from '../../lib/is-main.mjs';
import { REPO_ROOT } from '../../lib/paths.mjs';
import { exportFacts } from '../arena/new-engine/world.mjs';
import { CLIENT_SRC, PAIR, lastJson, pairArgs, pairSeat, seatEnv, seatOf } from '../arena/new-engine/seat.mjs';

export const TEMPLATE = 'worlds/templates/mars-camp.json';
/** The Mars map: its rows name the rack yard's copies the construction kinds. */
export const MAP = 'content/worlds/mars/map.json';
/** The yard on mars-camp's open ground south of the campfire (metres): the stand, the two beams' places, the bay, and
 *  where the creator places the spare frame live. */
export const AT = { stand: [-6, 20], beams: [[-4, 20], [-3.7, 20]], bay: [6, 20], spare: [-1, 22] };
/** Where the creator places the yard live: 6 m south of the template's own, which a world started from the template
 *  alone still holds as plain things (its frames' posts would stop a crew's carry into a stand placed over them). */
export const AT_LIVE = { stand: [-6, 26], beams: [[-4, 26], [-3.7, 26]], bay: [6, 26], spare: [-1, 28] };
/** The fixed camera on the yard for the clip: the camp's halls behind it. */
export const CAMERA = { position: [0, 6, 31], target: [0, 1, 20.5], fov: 50 };
/** The title the creator gives the frame it places live; the Souls name it only by this. */
export const SPARE = 'spare frame';
const LABELS = ['ada', 'bo', 'cy', 'di', 'ed', 'fy'];
/** Six Souls' yard (--crew 6), south of the template's own: two stands of two frames, two bays beside each other in a
 *  run (the second's first frame 0.7 m from the first's last), each bay's four beams lying along z level with it, two
 *  west of it for its _l slots and two east for its _r slots (a beam goes in from its own side), and the 6.1 m frame,
 *  standing, which all six carry `tall.to`. Metres. */
export const AT6 = {
  stands: [[-6, 26], [-6, 30]],
  bays: [[6, 26], [6, 29.6]],
  beams: [26, 29.6].flatMap((z) => [[-3.6, z], [-2.8, z], [9.6, z], [10.4, z]]),
  tall: { at: [-2, 35], to: [5, 35] },
};
/** Each bay's beams in `AT6.beams`' order, by the slot each goes in. */
const BEAM_SLOTS = ['beam_low_l', 'beam_high_l', 'beam_low_r', 'beam_high_r'];
/** The camera for six: south-east of the bays and above the crews, near enough (10 to 14 m) that a seated beam can be
 *  told by eye, with the stands, both rows of beams and the 6.1 m frame's carry in view. */
export const CAMERA6 = { position: [9, 5.5, 39.5], target: [4, 0.8, 28.5], fov: 50 };
const SIX = ['ada', 'bo', 'cy', 'di', 'ed', 'fy'];
/** Where a beam's carriers stand from its middle (m): 0.35 m beyond its end grips, within `part take`'s 0.7 m of
 * their holds (#5067; 1.8 m and 2.2 m were 0.7 m and 1.1 m off and are refused `part.grip-out-of-reach`). */
const BEAM_FROM = '1.45';
/** How far off a seated beam's line its carriers stand to take it out (m): at the bay's mouth, clear of the frames'
 * columns, which stand on that line. */
const BEAM_OUT = '0.45';
/** How far off a frame's line its holders stand in the take-down (m), clear of the beam carriers (souls#6998). */
const HOLD_OUT = '0.5';
/** How far from a frame's middle its holders stand while the beams go in (m): 0.4 m past its side grips, clear of the
 *  beam carriers there and within a hand's 0.7 m of the grip. */
const HOLD_WIDE = '1.6';
const GOD = join(CLIENT_SRC, 'creator/souls-god.mjs');

/** The template's facts with its own rack yard, exported with the Mars map. Nothing is added. → the facts' path */
export function templateFacts({ template = TEMPLATE, out }) {
  return exportFacts(template, join(out, 'template.facts.json'), MAP);
}

/** The yard as one creator edit (`souls-god.mjs batch`, all or none): the stand with a frame in each slot, two beams on
 *  the ground, the bay; each with the title Souls see it by. */
export function stageBatch(ground, at = AT_LIVE) {
  const m = (v) => v; // a batch's `at` is metres (#4700)
  return [
    { op: 'place', name: 1, kind: 'mars:frame_stand', in: ground, at: [m(at.stand[0]), 0, m(at.stand[1])], title: 'frame stand' },
    { op: 'place', name: 2, kind: 'mars:rack_upright', in: 1, slot: 1, title: 'rack frame 1' },
    { op: 'place', name: 3, kind: 'mars:rack_upright', in: 1, slot: 2, title: 'rack frame 2' },
    ...at.beams.map((p, k) => ({ op: 'place', name: 4 + k, kind: 'mars:rack_beam', in: ground, at: [m(p[0]), 0, m(p[1])], title: `rack beam ${k + 1}` })),
    { op: 'place', name: 6, kind: 'mars:rack_bay', in: ground, at: [m(at.bay[0]), 0, m(at.bay[1])], title: 'rack bay' },
  ];
}

/** Six Souls' yard as one creator edit: the stands with their frames, the beams, the two bays, the 6.1 m frame. */
export function stageBatch6(ground, at = AT6) {
  const ops = [];
  let n = 0;
  at.stands.forEach((p, k) => {
    const stand = ++n;
    ops.push({ op: 'place', name: stand, kind: 'mars:frame_stand', in: ground, at: [p[0], 0, p[1]], title: `frame stand ${k + 1}` });
    for (const slot of [1, 2]) ops.push({ op: 'place', name: ++n, kind: 'mars:rack_upright', in: stand, slot, title: `rack frame ${2 * k + slot}` });
  });
  at.beams.forEach((p, k) => ops.push({ op: 'place', name: ++n, kind: 'mars:rack_beam', in: ground, at: [p[0], 0, p[1]], title: `rack beam ${k + 1}` }));
  at.bays.forEach((p, k) => ops.push({ op: 'place', name: ++n, kind: 'mars:rack_bay', in: ground, at: [p[0], 0, p[1]], title: `rack bay ${k + 1}` }));
  ops.push({ op: 'place', name: ++n, kind: 'mars:rack_upright_6m', in: ground, at: [at.tall.at[0], 0, at.tall.at[1]], title: 'tall frame' });
  return ops;
}

/** The creator's lines that place the same yard live (printed for a staged world on soul.game). */
export function stageLines(at = AT_LIVE) {
  return [
    "# as the world's creator, in the creator's folder (souls-god.mjs paired with --creator <grant>)",
    "node souls-god.mjs describe   # the ground's id (kind ground): <ground>",
    `node souls-god.mjs batch '${JSON.stringify(stageBatch('<ground>', at))}'`,
    'node souls-god.mjs describe <bay>   # its slots: upright_a, upright_b, beam_high_l/r, beam_low_l/r',
  ];
}

/** Creator child output stays in memory for the protocol; failures expose only exit metadata. */
export function runCreatorNode(args, {cwd, env, onText, step = 'creator-command', operation = null, spawnChild = spawn} = {}) {
  return new Promise((ok, no) => {
    let stdout = '', stderrBytes = 0;
    const fail = (status, signal, spawnCode = null) => {
      const error = new Error('creator subprocess failed');
      error.childExit = {step: step === 'creator-pair' ? step : 'creator-command', operation: ['pair','describe','batch','place','turn','stop','list','query','remove'].includes(operation) ? operation : null, status, signal, stderrBytes, spawnCode};
      no(error);
    };
    let p;
    try { p = spawnChild(process.execPath, args, {cwd, env, stdio: ['ignore', 'pipe', 'pipe']}); }
    catch (error) { fail(null, null, ['ENOENT','EACCES','EPERM','EMFILE','ENFILE','ENOMEM','EAGAIN'].includes(error?.code) ? error.code : null); return; }
    p.stdout.on('data', d => { stdout += d; onText?.(stdout); });
    p.stderr.on('data', d => { stderrBytes += Buffer.byteLength(d); });
    p.once('error', error => fail(null, null, ['ENOENT','EACCES','EPERM','EMFILE','ENFILE','ENOMEM','EAGAIN'].includes(error?.code) ? error.code : null));
    p.once('close', (code, signal) => code === 0 && !signal ? ok(stdout) : fail(code, signal ?? null));
  });
}

/** Pairs the world's creator (test person Ada) into its own home for `souls-god.mjs` (local worlds: the grant is the
 *  world folder's `creator`). → god(...words) → the command's JSON answer */
export async function pairCreator({ world, worldDir, dir, pkg }) {
  const folder = resolve(dir, 'creator'), home = join(folder, '.souls'), env = seatEnv(home, pkg);
  mkdirSync(folder, { recursive: true });
  const node = (args, onText, step, operation) => runCreatorNode(args, {cwd: folder, env, onText, step, operation});
  let asked = null, pairFailure;
  const going = node([PAIR, ...pairArgs(world, 'creator'), '--creator', `creator-${readFileSync(join(worldDir, 'creator'), 'utf8').trim()}`],
    (t) => { asked ??= t.split('\n').map((l) => { try { return JSON.parse(l); } catch { return null; } }).find((j) => j?.step === 'approve') ?? null; }, 'creator-pair', 'pair').catch(error => { pairFailure = error; return null; });
  for (let i = 0; i < 1200 && !asked && !pairFailure; i++) await new Promise((r) => setTimeout(r, 50));
  if (pairFailure) throw pairFailure;
  if (!asked) throw new Error('no creator pairing code');
  const a = await fetch(new URL('/v1/pair/approve', world.directory), { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ code: asked.code, confirm: true, test_person: 'Ada' }) });
  if (a.status !== 200) throw new Error(`creator approval answered ${a.status}`);
  const paired = await going; if (pairFailure) throw pairFailure;
  if (!lastJson(paired)?.ok) throw new Error('creator pairing failed');
  mkdirSync(join(home, 'kinds'), { recursive: true });
  copyFileSync(join(worldDir, 'world/world.kinds'), join(home, 'kinds', `${world.world}.kinds`));
  const god = async (...words) => lastJson(await node([GOD, ...words], undefined, 'creator-command', words[0])) ?? { ok: false };
  god.quit = () => node([GOD, 'stop'], undefined, 'creator-command', 'stop');   // the daemon's op `stop` ends it
  return god;
}

/** The yard placed live by the creator in one edit, as `stageLines` prints it. → {ok, steps, bay, stand: their describes} */
export async function stageLive(god, log = () => {}, at = AT_LIVE, batch = stageBatch) {
  const steps = [];
  const go = async (...words) => {
    const a = await god(...words);
    steps.push({ words, ok: !!a.ok, answer: a });
    log(`creator: ${words.join(' ').slice(0, 120)} -> ${a.ok ? 'ok' : `REFUSED ${a.code ?? ''} ${a.detail ?? a.error ?? ''}`}`);
    if (!a.ok) throw Object.assign(new Error(words.join(' ')), { answer: a });
    return a;
  };
  try {
    await go('batch', JSON.stringify(batch(await groundOf(god), at)));
    let nodes = [];
    for (let i = 0; i < 40 && !nodes.some((n) => n.kind === 'mars:rack_bay'); i++) { nodes = (await god('describe')).nodes ?? []; await new Promise((r) => setTimeout(r, 250)); }
    const id = (k) => nodes.find((n) => n.kind === k)?.id;
    return { ok: true, steps, bay: await god('describe', String(id('mars:rack_bay'))), stand: await god('describe', String(id('mars:frame_stand'))) };
  } catch (e) { return { ok: false, steps, failed: e.answer ?? e.message }; }
}

/** The open ground's id in the creator's copy (a daemon just started has no copy yet: its first describe is empty). */
export async function groundOf(god) {
  for (let i = 0; i < 40; i++) {
    const ground = ((await god('describe')).nodes ?? []).find((n) => /ground/.test(n.kind ?? ''))?.id;
    if (ground) return ground;
    await new Promise((r) => setTimeout(r, 500));
  }
  throw new Error("the creator's describe names no ground");
}

/** One more frame, placed live by the creator with a title, which Ada and Bo find, take and lay down again by that
 *  title alone: no id passes from the creator to them. → {placed: the creator's answer, seen: Ada's find of it} */
export async function spareFrame(god, { run, both }, seats, bodies, at = AT, log = () => {}) {
  const [x, z] = at.spare, ground = await groundOf(god);
  const placed = await god('place', 'mars:rack_upright', '--in', ground, '--at', `${x},0,${z}`, '--title', SPARE);
  log(`creator: place mars:rack_upright --title "${SPARE}" -> ${placed.ok ? 'ok' : `REFUSED ${placed.code ?? ''} ${placed.detail ?? ''}`}`);
  if (!placed.ok) throw Object.assign(new Error(`the creator's place was refused ${placed.code}`), { answer: placed });
  const seenBy = { ada: [], bo: [] };
  for (let i = 0; i < 40 && Object.values(seenBy).some((rows) => !rows.length); i++) {
    // Each carrier names the thing from its own copy: refresh and query both before either grips it.
    await both(['ada', 'look'], ['bo', 'look']);
    for (const label of ['ada', 'bo']) seenBy[label] = ((await seats[label].cli('query', JSON.stringify([{ find: 'spare' }]))).answers ?? [])
      .flatMap((a) => a.found ?? []).filter((f) => f.name === SPARE);
    if (Object.values(seenBy).some((rows) => !rows.length)) await new Promise((r) => setTimeout(r, 500));
  }
  for (const label of ['ada', 'bo']) if (!seenBy[label].length) {
    const frames = ((await seats[label].cli('query', JSON.stringify([{ find: 'rack_upright' }]))).answers ?? []).flatMap((a) => a.found ?? []);
    throw new Error(`${label}'s copy shows nothing named "${SPARE}" (its frames: ${frames.map((f) => `${f.id} "${f.name}"`).join(', ')}; placed ${JSON.stringify(placed.names ?? placed)})`);
  }
  const seen = seenBy.ada;
  await both(['ada', 'carry', 'grip', SPARE, 'back'], ['bo', 'carry', 'grip', SPARE, 'front']);
  const { crew } = await run('ada', 'carry', 'offer', bodies.bo);
  await run('bo', 'carry', 'accept', crew);
  await run('ada', 'part', 'take', crew, SPARE);
  const to = `${x + 1.5},${z}`;
  await both(['ada', 'carry', 'to', crew, to], ['bo', 'carry', 'to', crew, to]);
  await run('ada', 'part', 'put', crew, to);
  await both(['ada', 'carry', 'leave', crew], ['bo', 'carry', 'leave', crew]);
  return { placed, seen };
}

/** How long before the moment it names a carry's `--go` is said, ms: on a loaded laptop a command reaches its send 5 to
 *  12 s after it starts, and carriers that set off a second apart break their carry off (carriers-apart). */
export const GO_LEAD_MS = 12_000;

/**
 * A runner over seats: `run(who, ...words)` logs and returns the answer; a refused step throws with the refusal.
 * `both(...steps)` runs steps at once; each `carry to` among them carries the same `--go` moment (`go()`), so its
 * carriers set off together, as a leader saying "on go" has them.
 */
export function runner(seats, log = console.log, t0 = Date.now(), { go = () => String(Date.now() + GO_LEAD_MS) } = {}) {
  const lines = [];
  const run = async (who, ...words) => {
    const at = (Date.now() - t0) / 1000;
    const ans = await seats[who].cli(...words);
    lines.push({ at, who, words, ok: !!ans.ok, code: ans.code ?? null, detail: ans.detail ?? ans.reason ?? null, crew: ans.crew ?? null });
    log(`${at.toFixed(1)}s ${who}: ${words.join(' ')} -> ${ans.ok ? 'ok' : `REFUSED ${ans.code} ${ans.detail ?? ans.reason ?? ''}`}${ans.crew ? ` crew ${ans.crew}` : ''}`);
    if (!ans.ok) throw Object.assign(new Error(`${who}: ${words.join(' ')} refused ${ans.code} ${ans.detail ?? ''}`), { answer: ans });
    return ans;
  };
  const both = (...steps) => {
    const at = steps.some((s) => s[1] === 'carry' && s[2] === 'to') ? go() : null;
    return Promise.all(steps.map((s) => run(...(at && s[1] === 'carry' && s[2] === 'to' ? [...s, '--go', at] : s))));
  };
  return { run, both, lines };
}

/** The ids as Ada's own copy names them (`query find`). */
export async function findIds(seat) {
  const a = await seat.cli('query', JSON.stringify([{ find: 'rack', limit: FIND_MOST }, { find: 'stand', limit: FIND_MOST }]));
  const found = (a.answers ?? []).flatMap((x) => x.found ?? []);
  // the template's names (frame-stand, rack-frame-1) and the titles a creator stages live ("rack frame 1") alike
  const key = (n) => String(n ?? '').toLowerCase().replace(/[^a-z0-9]/g, '');
  // of the construction kinds only: a template exported without the Mars map has the yard as plain things
  const named = (want) => { const f = found.find((x) => key(x.name) === want && /^mars:/.test(x.kind ?? '')); if (!f) throw new Error(`Ada's copy finds no "${want}" (found: ${found.map((x) => x.name).join(', ')})`); return f.id; };
  return { bay: named('rackbay'), stand: named('framestand'), fa: named('rackframe1'), fb: named('rackframe2'), beams: [named('rackbeam1'), named('rackbeam2')] };
}

/** Build the bay from the stand's frames and two loose beams, and take it down to where each part was. An unbraced
 *  frame stands only while two hold it: each frame's carriers stay on it until both low beams brace it. */
export async function buildAndTakeDown({ run, both }, bodies, { bay, stand, fa, fb, beams }, homes = AT.beams.map((b) => b.join(',')), round = roundTheBay(AT.bay)) {
  const crew = async (a, b, on = null) => { const { crew: c } = await run(a, 'carry', 'offer', bodies[b], ...(on ? ['--on', on] : [])); await run(b, 'carry', 'accept', c); return c; };
  const carryTo = carryAround({ run, both });
  // Two hold each frame standing, either side of it and off its line (`--out`), clear of the beam carriers. While the
  // beams go in they also stand wider (`--from`), since a beam's carriers stand just past its ends, by the frames.
  const hold = async (f, left, right, wide = []) => {
    await both([left, 'carry', 'grip', f, 'left', ...wide, '--out', HOLD_OUT], [right, 'carry', 'grip', f, 'right', ...wide, '--out', HOLD_OUT]);
    return crew(left, right, f);
  };
  // Each frame by Ada and Bo from the stand into its upright; two take it over where it stands and they let go.
  const frameIn = async (f, slot, holders) => {
    await both(['ada', 'carry', 'grip', f, 'back'], ['bo', 'carry', 'grip', f, 'front']);
    const c = await crew('ada', 'bo');
    await run('ada', 'part', 'take', c, f);
    await carryTo(c, ['ada', 'bo'], bay, slot);
    await run('ada', 'part', 'put', c, bay, slot);
    const h = await hold(f, ...holders, ['--from', HOLD_WIDE]);
    await both(['ada', 'carry', 'leave', c], ['bo', 'carry', 'leave', c]);
    return h;
  };
  const holdA = await frameIn(fa, 'upright_a', ['ed', 'fy']);
  const holdB = await frameIn(fb, 'upright_b', ['cy', 'di']);
  // The two low beams by Ada and Bo, each joined to both frames. Both lie west of the bay; a beam is longer than the
  // gap between the frames' posts, so the east one is carried round the bay's south end to its east side first.
  const legs = (slot) => (slot === 'beam_low_r' ? round.east : []);
  const crewC = await crew('ada', 'bo');
  for (const [beam, slot] of [[beams[0], 'beam_low_l'], [beams[1], 'beam_low_r']]) {
    await both(['ada', 'carry', 'grip', beam, 'back'], ['bo', 'carry', 'grip', beam, 'front']);
    await run('ada', 'part', 'take', crewC, beam);
    for (const p of legs(slot)) await carryTo(crewC, ['ada', 'bo'], p);
    await carryTo(crewC, ['ada', 'bo'], bay, slot);
    await run('ada', 'part', 'put', crewC, bay, slot);
  }
  // Everyone lets go: the beams brace both frames and the bay stands unheld.
  await both(['ada', 'carry', 'leave', crewC], ['bo', 'carry', 'leave', crewC]);
  await both(['ed', 'carry', 'leave', holdA], ['fy', 'carry', 'leave', holdA]);
  await both(['cy', 'carry', 'leave', holdB], ['di', 'carry', 'leave', holdB]);
  const built = Date.now();

  // Take-down. Two hold each frame again; Ada and Bo lift the beams out and lay each where it lay, the east one round
  // the bay's south end.
  const downA = await hold(fa, 'ed', 'fy');
  const downB = await hold(fb, 'cy', 'di');
  const crewD = await crew('ada', 'bo');
  for (const [k, beam, slot] of [[1, beams[1], 'beam_low_r'], [0, beams[0], 'beam_low_l']]) {
    await both(['ada', 'carry', 'grip', beam, 'back', '--from', BEAM_FROM, '--out', BEAM_OUT], ['bo', 'carry', 'grip', beam, 'front', '--from', BEAM_FROM, '--out', BEAM_OUT]);
    await run('ada', 'part', 'unseat', crewD, beam);
    for (const p of [...legs(slot)].reverse()) await carryTo(crewD, ['ada', 'bo'], p);
    await carryTo(crewD, ['ada', 'bo'], homes[k]);
    await run('ada', 'part', 'put', crewD, homes[k]);
  }
  await both(['ada', 'carry', 'leave', crewD], ['bo', 'carry', 'leave', crewD]);
  // Each frame out by Ada and Bo, its holders letting go once they have it, back into its slot on the stand.
  for (const [f, h, holders, slot] of [[fb, downB, ['cy', 'di'], 'frame_2'], [fa, downA, ['ed', 'fy'], 'frame_1']]) {
    await both(['ada', 'carry', 'grip', f, 'back'], ['bo', 'carry', 'grip', f, 'front']);
    const out = await crew('ada', 'bo', f);
    for (const holder of holders) await run(holder, 'carry', 'leave', h);
    await run('ada', 'part', 'unseat', out, f);
    await carryTo(out, ['ada', 'bo'], stand, slot);
    await run('ada', 'part', 'put', out, stand, slot);
    await both(['ada', 'carry', 'leave', out], ['bo', 'carry', 'leave', out]);
  }
  return { built };
}

/** The points (`x,z`, metres) a beam is carried by from the bay's west side round its south end to its east side, clear
 *  of the frames' holders: 4 m south of the bay's middle, then 2.4 m east of it. */
export function roundTheBay([x, z]) {
  const p = (a, b) => `${+(a).toFixed(2)},${+(b).toFixed(2)}`;
  return { east: [p(x - 4.5, z - 4), p(x + 2.4, z - 4), p(x + 2.4, z)] };
}

/**
 * A crew's `carry to` (`carry to <crew> <where…>`, all its carriers at once), going round what the world says is in
 * the way, as an agent reading its refusals does. Held up (`souls:crew-held-up`: a carrier would walk into a part
 * already seated): the refusal names one or two clear points (`next: carry to <crew> x,z [or x,z], then on`), and the crew goes
 * again by the first (`--via x,z`). Blocked (`souls:carry-blocked`: the load met something and was set down): its
 * `next` says take it again (`part take <crew> <part>`, by `taker`), then go by a clear point the same way. At most
 * six tries (each goes on from where the last stopped); any other refusal stops the run.
 */
const TRIES = 6;
export const carryAround = ({ run, both }) => async (c, carriers, ...where) => {
  const go = (via) => both(...carriers.map((s) => [s, 'carry', 'to', c, ...where, ...via]));
  let via = [];
  for (let n = 0; ; n++) {
    try { return await go(via); } catch (e) {
      const code = e.answer?.code, detail = String(e.answer?.detail ?? '');
      const m = /then carry to .*? (-?[\d.]+,-?[\d.]+)(?: or |, then)|next: carry to .*? (-?[\d.]+,-?[\d.]+)(?: or |, then)/.exec(detail);
      if (n >= TRIES - 1 || !m || !['souls:crew-held-up', 'souls:carry-blocked'].includes(code)) throw e;
      await new Promise((r) => setTimeout(r, 2000));   // the other carriers' answers to the refused walk
      if (code === 'souls:carry-blocked') {
        const t = /next: part take .*?\) \S+ \((\S+)\)/.exec(detail);   // the part, by its id
        await run(carriers[0], 'part', 'take', c, ...(t ? [t[1]] : []));
      }
      via = ['--via', m[1] ?? m[2]];
    }
  }
};

/** The most a find names (the client's query `limit`, 1 to 50; without one it names 8). */
const FIND_MOST = 50;

/** Six Souls' ids by the titles the creator gave (`stageBatch6`), as Ada's copy names them. */
export async function findIds6(seat) {
  // one find for each kind of part, each naming up to FIND_MOST (without a limit a find names 8)
  const a = await seat.cli('query', JSON.stringify(['rack frame', 'rack beam', 'rack bay', 'tall frame', 'frame stand'].map((find) => ({ find, limit: FIND_MOST }))));
  const found = (a.answers ?? []).flatMap((x) => x.found ?? []);
  const named = (want) => { const f = found.find((x) => x.name === want && /^mars:/.test(x.kind ?? '')); if (!f) throw new Error(`Ada's copy finds no "${want}" (found: ${found.map((x) => x.name).join(', ')})`); return f.id; };
  return {
    bays: [1, 2].map((k) => ({ bay: named(`rack bay ${k}`), fa: named(`rack frame ${2 * k - 1}`), fb: named(`rack frame ${2 * k}`), beams: [1, 2, 3, 4].map((b) => named(`rack beam ${4 * (k - 1) + b}`)) })),
    tall: named('tall frame'),
    stands: [1, 2].map((k) => named(`frame stand ${k}`)),
  };
}

/** Where each of the six's beams lay (`AT6.beams`, by title), as `carry to` and `part put` take a point; and each
 *  frame's stand and slot. */
export function homes6(ids, at = AT6) {
  const homes = {}, stands = {};
  ids.bays.forEach(({ fa, fb, beams }, k) => {
    beams.forEach((b, j) => { homes[b] = at.beams[4 * k + j].join(','); });
    stands[fa] = [ids.stands[k], 'frame_1']; stands[fb] = [ids.stands[k], 'frame_2'];
  });
  return { homes, stands };
}

/** A crew offered by `a` to `others` (on a part, to hold it where it stands), each accepting in order: the back, then
 *  each side. → its id */
const crewOf = ({ run }, bodies) => async (a, others, on = null) => {
  const { crew: c } = await run(a, 'carry', 'offer', ...others.map((o) => bodies[o]), ...(on ? ['--on', on] : []));
  for (const o of others) await run(o, 'carry', 'accept', c);
  return c;
};
/**
 * A take or unseat (`part <verb> <crew> <part>`) once its crew has gripped it: when the world refuses it
 * `part.out-of-reach` (a carrier's walk to its grip ended short of it), the crew walks to its grips again (`grips`, run
 * at once) and takes it once more, as an agent reading that refusal does.
 */
const takeAfter = ({ run, both }) => async (who, verb, c, part, grips) => {
  try { return await run(who, 'part', verb, c, part); } catch (e) {
    if (e.answer?.code !== 'part.out-of-reach') throw e;
    await both(...grips);
    return run(who, 'part', verb, c, part);
  }
};
/** Who does what in each of the six's bays: each frame's two holders (left, right: from when it is seated until its
 *  low beams brace it, and again in the take-down), and the two who carry its frames and beams (back, front). */
const TEAMS = [
  { a: ['ed', 'fy'], b: ['cy', 'di'], beams: ['bo', 'ada'] },
  { a: ['ed', 'fy'], b: ['cy', 'di'], beams: ['bo', 'ada'] },
];

/**
 * Six Souls build two bays beside each other, each Soul by its own commands, then all six carry the 6.1 m frame. Each
 * bay: its first frame by Ada and Bo into upright_a, where two take it over (`carry grip <frame> left|right --from
 * --out`, wide of the beam carriers) and they let go; its second the same; its four beams by Ada and Bo, low before
 * high on each side, each from its own side of the bay: the crew stops it lined up outside the bay and its put sets it
 * in, so no beam is carried between the frames' posts; then the holders let go and the bay stands. The 6.1 m frame: its front,
 * its back and four sides each at a grip, offered by the front to the other five, lifted, carried `to` and set down.
 */
export async function buildTwoBays({ run, both }, bodies, { bays, tall }, to = AT6.tall.to) {
  const all = both;
  const crew = crewOf({ run }, bodies);
  const take = takeAfter({ run, both }), carryTo = carryAround({ run, both });
  const frame = async (f, [back, front], bay, slot, [left, right]) => {
    await both([back, 'carry', 'grip', f, 'back'], [front, 'carry', 'grip', f, 'front']);
    const c = await crew(front, [back]);
    await take(front, 'take', c, f, [[back, 'carry', 'grip', f, 'back'], [front, 'carry', 'grip', f, 'front']]);
    await carryTo(c, [back, front], bay, slot);
    await run(front, 'part', 'put', c, bay, slot);
    // two take it over where it stands, wide of the beam carriers, and the carriers let go
    await both([left, 'carry', 'grip', f, 'left', '--from', HOLD_WIDE, '--out', HOLD_OUT], [right, 'carry', 'grip', f, 'right', '--from', HOLD_WIDE, '--out', HOLD_OUT]);
    const h = await crew(left, [right], f);
    await both([back, 'carry', 'leave', c], [front, 'carry', 'leave', c]);
    return h;
  };
  const built = [];
  for (const [k, { bay, fa, fb, beams }] of bays.entries()) {
    const t = TEAMS[k];
    const holdA = await frame(fa, t.beams, bay, 'upright_a', t.a);
    const holdB = await frame(fb, t.beams, bay, 'upright_b', t.b);
    const [back, front] = t.beams;
    const c = await crew(front, [back]);
    for (const k of [0, 2, 1, 3]) {   // low left, low right, high left, high right
      const [beam, slot] = [beams[k], BEAM_SLOTS[k]];
      const grips = [[back, 'carry', 'grip', beam, 'back', '--from', BEAM_FROM], [front, 'carry', 'grip', beam, 'front', '--from', BEAM_FROM]];
      await all(...grips);
      await take(front, 'take', c, beam, grips);
      await carryTo(c, [back, front], bay, slot);
      await run(front, 'part', 'put', c, bay, slot);
    }
    await all([front, 'carry', 'leave', c], [back, 'carry', 'leave', c]);
    await all(...t.a.map((s) => [s, 'carry', 'leave', holdA]), ...t.b.map((s) => [s, 'carry', 'leave', holdB]));
    built.push(Date.now());
  }
  // The 6.1 m frame by all six, one at each grip: Ada in front, Bo at the back, the others beside its grips between.
  const ends = ['ada', 'bo'], sides = ['cy', 'di', 'ed', 'fy'];
  await all(['ada', 'carry', 'grip', tall, 'front', '--from', '3.1'], ['bo', 'carry', 'grip', tall, 'back', '--from', '3.1'], ...sides.map((s, k) => [s, 'carry', 'grip', tall, 'side', String(k + 1)]));
  const c = await crew('ada', ['bo', ...sides]);
  await run('ada', 'carry', 'lift', c, tall);
  const where = `${to[0]},${to[1]}`;
  await all(...[...ends, ...sides].map((s) => [s, 'carry', 'to', c, where]));
  await run('bo', 'carry', 'set-down', c);
  await all(...[...ends, ...sides].map((s) => [s, 'carry', 'leave', c]));
  return { built, tall: Date.now() };
}

/**
 * Six Souls take both bays down, the second first, each Soul by its own commands. Each bay: two hold each frame, either
 * side of it and off its line (`carry grip <frame> left|right --out`); its beams out by the other two, high before low on each side, each
 * unseated, carried out to its own side and laid where it lay (`homes`, by beam id); then each frame out by the beam carriers, its
 * two holders letting go, back into its stand's slot (`stands`: [stand id, slot] by frame id).
 */
export async function takeDownTwoBays({ run, both }, bodies, { bays }, homes, stands) {
  const all = both;
  const crew = crewOf({ run }, bodies), take = takeAfter({ run, both }), carryTo = carryAround({ run, both });
  const down = [];
  for (const k of [1, 0]) {
    const { bay, fa, fb, beams } = bays[k], t = TEAMS[k];
    // two hold each frame, either side of it and off its line, clear of the beam carriers
    const hold = async (f, [left, right]) => {
      await both([left, 'carry', 'grip', f, 'left', '--out', HOLD_OUT], [right, 'carry', 'grip', f, 'right', '--out', HOLD_OUT]);
      return crew(left, [right], f);
    };
    const holdA = await hold(fa, t.a), holdB = await hold(fb, t.b);
    const [back, front] = t.beams, c = await crew(front, [back]);
    for (const j of [1, 3, 0, 2]) {   // high left, high right, low left, low right
      const beam = beams[j], home = homes[beam];
      // at the bay's mouth, off the beam's line (as the one-bay take-down): the frames' holders stand at its ends
      const grips = [[back, 'carry', 'grip', beam, 'back', '--from', BEAM_FROM, '--out', BEAM_OUT], [front, 'carry', 'grip', beam, 'front', '--from', BEAM_FROM, '--out', BEAM_OUT]];
      await all(...grips);
      await take(front, 'unseat', c, beam, grips);
      await carryTo(c, [back, front], home);
      await run(front, 'part', 'put', c, home);
    }
    await all([front, 'carry', 'leave', c], [back, 'carry', 'leave', c]);
    // each frame out by the beam carriers, its two holders letting go once they have it
    for (const [f, h, holders] of [[fb, holdB, t.b], [fa, holdA, t.a]]) {
      const [stand, slot] = stands[f], [back2, front2] = [back, front];
      await both([back2, 'carry', 'grip', f, 'back'], [front2, 'carry', 'grip', f, 'front']);
      const out = await crew(front2, [back2], f);
      for (const holder of holders) await run(holder, 'carry', 'leave', h);
      await take(front2, 'unseat', out, f, [[back2, 'carry', 'grip', f, 'back'], [front2, 'carry', 'grip', f, 'front']]);
      await carryTo(out, [back2, front2], stand, slot);
      await run(front2, 'part', 'put', out, stand, slot);
      await both([back2, 'carry', 'leave', out], [front2, 'carry', 'leave', out]);
    }
    down.push(Date.now());
  }
  return { down };
}

/** The steps as a person types them: a recording runner that answers each command with a named placeholder. */
export async function printLines() {
  let n = 0;
  const seats = Object.fromEntries(LABELS.map((l) => [l, { cli: async (...words) => {
    console.log(`node souls.mjs ${words.join(' ')} --soul <${l}>`);
    return words[0] === 'carry' && words[1] === 'offer' ? { ok: true, crew: `<crew${++n}>` } : { ok: true };
  } }]));
  const ids = { bay: '<bay>', stand: '<stand>', fa: '<frame1>', fb: '<frame2>', beams: ['<beam1>', '<beam2>'] };
  await buildAndTakeDown(runner(seats, () => {}, Date.now(), { go: () => '<hh:mm:ss>' }), Object.fromEntries(LABELS.map((l) => [l, `<${l}-body>`])), ids);
}

/** Where each part is, in Ada's copy; once the last crew has let go (its activity ends a moment later), up to 10 s. */
async function partsWhere(seat, ids) {
  const want = new Set([ids.fa, ids.fb, ...ids.beams]);
  let parts = [];
  for (let i = 0; i < 20; i++) {
    const q = await seat.cli('query', JSON.stringify([{ find: 'rack' }, { find: 'stand' }]));
    parts = (q.answers ?? []).flatMap((x) => x.found ?? []).filter((f) => want.has(f.id)).map((f) => ({ id: f.id, name: f.name, in: f.in ?? null }));
    if (!parts.some((p) => /activity/.test(p.in ?? ''))) break;
    await new Promise((r) => setTimeout(r, 500));
  }
  return parts;
}

async function main() {
  const argv = process.argv.slice(2), opt = (k, d) => { const i = argv.indexOf(`--${k}`); return i >= 0 ? argv[i + 1] : d; };
  const mode = argv[0];
  if (mode === 'stage') { for (const l of stageLines()) console.log(l); return; }
  if (mode === 'print') return printLines();
  const stamp = new Date().toISOString().replace(/[-:]/g, '').replace(/\..*/, '');
  const dir = resolve(opt('dir', join(REPO_ROOT, '.local/rack-bay', stamp)));
  mkdirSync(dir, { recursive: true });
  const log = (s) => console.error(`rack-bay: ${s}`);
  const out = { mode, steps: [] };
  const save = () => writeFileSync(join(dir, 'rack-bay.json'), JSON.stringify(out, null, 1));
  if (mode === 'run') {
    const folder = resolve(opt('folder', '.')), souls = Object.fromEntries(String(opt('souls', '')).split(',').filter(Boolean).map((p) => p.split('=')));
    for (const l of LABELS) if (!souls[l]) throw new Error(`--souls needs ${LABELS.join(',')}`);
    const seats = Object.fromEntries(LABELS.map((l) => [l, seatOf({ label: l, folder, home: join(folder, '.souls'), soul: souls[l], env: { ...process.env, SOULS_HOME: join(folder, '.souls') }, log: join(dir, `${l}.commands.jsonl`) })]));
    const bodies = {};
    for (const l of LABELS) bodies[l] = (await seats[l].cli('status')).body;
    out.ids = await findIds(seats.ada); out.bodies = bodies; save();
    const r = runner(seats, log); out.steps = r.lines;
    try { out.result = await buildAndTakeDown(r, bodies, out.ids); out.ok = true; } catch (e) { out.ok = false; out.failed = e.message; } finally { save(); }
    log(out.ok ? `done: ${r.lines.length} commands, 0 refused` : `stopped: ${out.failed}`);
    return;
  }
  if (mode !== 'local') { console.error('usage: rack-bay.mjs local [--template t] [--dir d] [--record s] | stage | print | run --folder f --souls ada=..,bo=..,cy=..,di=..'); process.exit(2); }
  const { startOldPage } = await import('../arena/new-engine/old-page.mjs');
  const template = opt('template', TEMPLATE), record = Number(opt('record', 0));
  const six = opt('crew', '4') === '6';
  const live = six || opt('stage', 'template') === 'live', at = live ? AT_LIVE : AT;
  const world = await startOldPage({ template, dir: join(dir, 'world'), facts: live ? null : templateFacts({ template, out: dir }), history: false, marsWeb: opt('mars-web', undefined), log });
  out.page = world.page; out.template = template; out.stage = live ? 'live' : 'facts';
  const seats = {}, bodies = {};
  let god = null;
  try {
    god = await pairCreator({ world: world.world, worldDir: join(dir, 'world', 'world'), dir });
    if (live) {
      out.staged = six ? await stageLive(god, log, AT6, stageBatch6) : await stageLive(god, log, at); save();
      if (!out.staged.ok) { log(`staging stopped: ${JSON.stringify(out.staged.failed)}`); return; }
    }
    for (const l of six ? SIX : LABELS) {
      seats[l] = await pairSeat({ world: world.world, dir: join(dir, 'seats'), label: l, name: l[0].toUpperCase() + l.slice(1) });
      bodies[l] = (await seats[l].join()).body;
      log(`${l}: body ${bodies[l]}`);
    }
    out.ids = six ? await findIds6(seats.ada) : await findIds(seats.ada); out.bodies = bodies;
    if (!six) out.before = await partsWhere(seats.ada, out.ids);
    save();
    log(`page ${world.page}`);
    const play = six ? async () => {
      const t0 = Date.now(), r = runner(seats, log, t0); out.steps = r.lines;
      try {
        const v = await buildTwoBays(r, bodies, out.ids); out.builtAtS = v.built.map((b) => (b - t0) / 1000); out.tallAtS = (v.tall - t0) / 1000; save();
        const { homes, stands } = homes6(out.ids), d = await takeDownTwoBays(r, bodies, out.ids, homes, stands);
        out.downAtS = d.down.map((b) => (b - t0) / 1000); out.ok = true;
      } catch (e) { out.ok = false; out.failed = e.message; }
      out.ms = Date.now() - t0; save();
    } : async () => {
      const t0 = Date.now(), r = runner(seats, log, t0); out.steps = r.lines;
      try { const v = await buildAndTakeDown(r, bodies, out.ids, at.beams.map((b) => b.join(',')), roundTheBay(at.bay)); out.builtAtS = (v.built - t0) / 1000; out.ok = true; } catch (e) { out.ok = false; out.failed = e.message; }
      out.ms = Date.now() - t0; save();
      // a frame the creator places live, titled, which Ada and Bo name only by its title
      const n = r.lines.length;
      try { out.spare = { ...(await spareFrame(god, r, seats, bodies, at, log)), ok: true }; } catch (e) { out.spare = { ok: false, failed: e.message }; }
      out.spare.steps = r.lines.slice(n); out.steps = r.lines.slice(0, n); save();
    };
    if (record) {
      const { capture } = await import('../../launch-video/capture.mjs');
      const { cameraShot } = await import('../../launch-video/scene.mjs');
      let done = null;
      const camera = six ? CAMERA6 : CAMERA;
      out.clip = { file: join(dir, 'rack-bay.mp4'), camera };
      // a long take (six Souls run half an hour) ends when the run does, at 30 fps, and is encoded fast
      let ended = null; const end = new Promise((r) => { ended = r; });
      out.clip.sidecar = await capture({ url: world.page, out: out.clip.file, seconds: record, size: '1280x720', hour: '12:00', shot: cameraShot({ fixed: camera }, record, 16 / 9), log,
        ...(six ? { fps: 30, mbps: 8, preset: 'veryfast', until: end } : {}), onPlay: () => { done = play().finally(() => setTimeout(ended, 5000)); } });
      await done;
    } else await play();
    if (!six) out.after = await partsWhere(seats.ada, out.ids);
    save();
    const refused = out.steps.filter((x) => !x.ok).length;   // each a hold-up the crew went round (carryAround)
    log(out.ok ? `done: ${out.steps.length} commands, ${refused} refused and gone round, ${(out.ms / 1000).toFixed(0)} s` : `stopped: ${out.failed}`);
    if (!six) log(out.spare?.ok ? `spare frame: ${out.spare.steps.length} commands by its title, 0 refused` : `spare frame stopped: ${out.spare?.failed}`);
  } finally {
    // every daemon this run started ends with it, the creator's too
    for (const s of Object.values(seats)) await s.stop();
    await god?.quit();
    save(); await world.stop();
  }
}

if (isMain(import.meta.url)) main().catch((e) => { console.error(`rack-bay: ${e.stack ?? e.message}`); process.exit(1); });
