#!/usr/bin/env node
// Conference stage 5 (#5710, part of #5269): real agents. Four model seats on the existing Claude login (the
// subscription's, never a key) each get one plain message from their owner (cast.json), through the Soul's own
// mailbox, and nothing else: no role, id, command or join line. Each must find the hall and how to join from its own
// `look`. The world is stage 3's hall (../rehearse.mjs: its lecture revision, benches facing the speaker), each thing
// named for what it is. The world's own minds are fake. The verdict is the #5380 judge's, from the public stream only
// (arena/new-engine/strangers-conference.mjs): no seat's words or transcript decide it.
//
//   node tools/playtest/conference/stage5/real-agents.mjs preflight
//   node tools/playtest/conference/stage5/real-agents.mjs run --dir <fresh> --bodies <catalogue> [--minutes 15] [--film] [--model sonnet]
//
// --bodies: a built body catalogue (v2/tools/import-body/presets.ts --out <dir>). Each Soul wears the preset the cast
// names for it (`walk` to a spot clear of the benches, then `wear <preset>`, through its own client, its receipt read)
// as part of the cast's setup, before its owner speaks: no seat is told of it. The seats run in Claude Code's safe mode,
// so a session below this checkout is given none of its skills or agents; a session that is ends the run. --film: the take path's clip (tools/launch-video/capture.mjs: the GPU canvas, black frames refused), 1280x720
// at 30 fps, uncut, real speed; the page's drawn frames a second are in verdict.json's `film.pacing`.
//
// A seat is a folder holding the client the world serves (`eden.mjs`) and the served skill (`skill.md`), paired and
// approved by its own test owner. Its agent (`claude -p`, arena/adapters/claude-headless.mjs) gets a turn for each line
// its client's `listen --follow` prints (the owner's message; a wake the agent set itself), as Claude Code hands an
// agent a background task's output. A line that arrives during a turn waits for that turn's end. Nothing else wakes a
// seat. The run ends at the judge's pass, when every seat has been idle for QUIET_S, at a usage limit, or at the bound.
//
// Out, in --dir: `verdict.json` (the judge's verdict, why the run ended, what was said in public, per seat its counts),
// `conference-record.json`, per seat `seats/<Name>.turn-<n>.jsonl` (the whole transcript, beside the seat's folder, not
// in it) and `seats/<Name>.summary.json` (what it was told, what each `look` offered it, each command and how it
// ended), and with --film `take.mp4` and its sidecar `take.mp4.json`.
// The transcripts and the world's files hold local addresses: they stay private.
import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { createHash, randomUUID } from 'node:crypto';
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, renameSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { isMain } from '../../../lib/is-main.mjs';
import { REPO_ROOT } from '../../../lib/paths.mjs';
import { turn } from '../../arena/adapters/claude-headless.mjs';
import { LIVE_ALLOWED, SKILL, commandsFromStream, kickoffText, outcomeOf, useSeatLogin } from '../../arena/new-engine/live.mjs';
import { mailboxSoul } from '../../arena/new-engine/director.mjs';
import { exportFacts } from '../../arena/new-engine/world.mjs';
import { REPLICA_PKG } from '../../arena/new-engine/seat.mjs';
import { sharedRun } from '../../lib/served-run.mjs';
// the judge and the rehearsal load the world compiler (its packages): `run` imports them, so `preflight` needs none

export const CAST = join(REPO_ROOT, 'tools/playtest/conference/stage5/cast.json');
/** Each thing named for what it is: the rehearsal's "presentation-lectern" and "audience-left" would say who goes where. */
export const NAMES = { 'presentation-lectern': 'hall-lecture', 'question-stand': 'conference-question', 'audience-left': 'bench-1', 'audience-right': 'bench-2' };
/** A seat's turn may run this long (s): a talk of about two minutes and its questions fit in one. */
export const TURN_WALL_S = 900;
/** At most this many turns a seat. */
export const MAX_TURNS = 8;
/** Every seat idle this long (s), nothing waiting for any: nothing more will happen. */
export const QUIET_S = 120;
/** The camera on the hall, from behind the benches (m): the speaker's front, the listeners' backs. */
export const CAMERA = { eye: [4, 3.2, -4.5], at: [0, 1, 2.5] };

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const readJson = (f) => JSON.parse(readFileSync(f, 'utf8'));
const writeJson = (f, v) => { writeFileSync(`${f}.tmp`, JSON.stringify(v, null, 2)); renameSync(`${f}.tmp`, f); };

/** Stage 3's hall (the rehearsal's template, `rehearsalTemplate` from ../rehearse.mjs), each place named for what it
 *  is, its lecture revision kept. */
export function hallTemplate(eden, rehearsalTemplate) {
  const t = rehearsalTemplate(eden);
  const ops = t.batches.flatMap((b) => b.ops).map((o) => {
    if (o.op !== 'place') return o;
    assert(Object.hasOwn(NAMES, o.name), `the rehearsal places ${o.name}, which this run has no name for`);
    return { ...o, name: NAMES[o.name] };
  });
  return { ...t, name: 'Hall', description: 'A hall.', batches: [{ group: 'hall', ops }] };
}

/** The cast: each seat's name and its owner's one message. */
export function readCast(file = CAST) {
  const c = readJson(file);
  assert(Array.isArray(c.seats) && c.seats.length >= 3 && c.seats.length <= 4, 'three or four seats');
  for (const s of c.seats) assert(/^[A-Z][a-z]+$/.test(s.name) && typeof s.message === 'string' && s.message.length > 0, 'a seat: a name and a message');
  return c;
}

/** What a seat's agent is handed for the lines its `listen --follow` printed (the kickoff first, on its first turn). */
export const turnText = (name, lines, first) => (first ? `${kickoffText(name)}\n\n` : '')
  + lines.map((l) => `[background task] node eden.mjs listen --follow printed:\n${l}`).join('\n\n');

/** The checkout's own skills and agents (`.claude/skills`, `.claude/agents`): a seat's session must be given none. */
export function checkoutNames(root = REPO_ROOT) {
  const names = (d, f) => (existsSync(d) ? readdirSync(d).map(f).filter(Boolean) : []);
  return new Set([...names(join(root, '.claude/skills'), (n) => n), ...names(join(root, '.claude/agents'), (n) => n.endsWith('.md') && n.slice(0, -3))]);
}
/** The checkout's names a session was given (`session`: its init event's skills and agents). */
export const fromCheckout = (session, names) => [...(session?.skills ?? []), ...(session?.agents ?? [])].filter((n) => names.has(n));

/** A seat whose Soul keeps the world's own standard body: every preset is large or giant, and the lectern has no stand
 *  point for a large body (`place-no-stand-point`, run 2), so the speaker keeps it. */
export const DEFAULT_BODY = 'default';

/** Spots clear of the hall's benches (x, z m), one a seat: a body is changed where its new size fits. */
export const DRESSING = [[-3, -3], [-1, -3.5], [1, -3.5], [3, -3]];

/** A turn that ended on the subscription's usage limit (its words, or the CLI's error). */
export const usageLimited = (r) => /usage limit|rate limit|limit reached|hit your limit|out of extra usage|limit will reset|resets at/i
  .test(`${r?.finalText ?? ''}\n${(r?.stream ?? []).filter((e) => e.type === 'harness_stderr' || (e.type === 'result' && e.is_error)).map((e) => e.text ?? e.result ?? '').join('\n')}`);

/** A seat's transcript, summarised: each turn's words handed over, each client command, how it ended, and what each
 *  `look` offered to join. `turns`: [{told, toolCalls, finalText}] */
export function summaryOf(turns) {
  return turns.map((t, i) => ({
    turn: i + 1, told: t.told,
    commands: commandsFromStream(t.toolCalls ?? []).map(({ words, answer }) => ({ words, ...outcomeOf(answer),
      ...(words[0] === 'look' ? { to_join: answer?.to_join ?? null } : {}),
      ...(words[0] === 'join' || words[0] === 'leave' ? { role: answer?.role ?? null, code: answer?.code ?? null, note: answer?.note ?? null } : {}) })),
    final: String(t.finalText ?? '').slice(0, 600),
  }));
}

/** A seat's agent: a session over the seat's folder, a turn for each batch of `listen --follow` lines. */
export function agentOf({ seat, model, log, limited, tainted, names }) {
  let sessionId = randomUUID(), busy = null, idleSince = Date.now(), stopped = false;
  const queue = [], turns = [];
  const self = {
    get busy() { return !!busy; }, get waiting() { return queue.length; }, get idleSince() { return idleSince; }, turns,
    take(line) { queue.push(line); self.next(); },
    next() {
      if (busy || stopped || self.refusal || !queue.length || turns.length >= MAX_TURNS) return;
      const lines = queue.splice(0), first = turns.length === 0, n = turns.length + 1;
      const text = turnText(seat.name, lines, first);
      const rec = { told: text, started: new Date().toISOString() };
      turns.push(rec);
      log(`${seat.name}: turn ${n} (${lines.length} line${lines.length === 1 ? '' : 's'})`);
      busy = turn({ cwd: seat.folder, sessionId, resume: !first, model, text, allowedTools: LIVE_ALLOWED, maxWallSec: TURN_WALL_S, ctxMax: 0 })
        .then((r) => {
          sessionId = r.sessionId ?? sessionId;
          writeFileSync(join(seat.folder, '..', `${seat.name}.turn-${n}.jsonl`), r.stream.map((e) => JSON.stringify(e)).join('\n') + '\n');
          // what the agent's session was given beyond the client and its skill: its tools, skills and agents (a seat in
          // a folder below a checkout must see none of the checkout's own)
          const init = r.stream.find((e) => e.type === 'system' && e.subtype === 'init');
          Object.assign(rec, { wallMs: r.wallMs, exit: r.exit, timedOut: r.timedOut, toolCalls: r.toolCalls, finalText: r.finalText,
            tokensOut: r.usage?.outputTokens ?? null,
            session: init ? { tools: init.tools ?? null, skills: init.skills ?? null, agents: init.agents ?? null, mcp: (init.mcp_servers ?? []).length, model: init.model ?? null } : null });
          log(`${seat.name}: turn ${n} ended in ${Math.round((r.wallMs ?? 0) / 1000)} s, ${r.toolCalls.length} tools${r.timedOut ? ', timed out' : ''}`);
          if (usageLimited(r)) limited(seat.name);
          // #8238: refused by its own safety check or permissions: the seat ends, nothing is typed back
          if (r.refused) { self.refusal = rec.refusal = r.refused; stopped = true; queue.splice(0); log(`${seat.name}: refused; the seat ends`); }
          const foreign = fromCheckout(rec.session, names);
          if (foreign.length) tainted(`${seat.name}: ${foreign.join(', ')}`);
        }, (e) => { rec.error = String(e.message ?? e).slice(0, 300); log(`${seat.name}: turn ${n} failed`); })
        .finally(() => { busy = null; idleSince = Date.now(); self.next(); });
    },
    stop() { stopped = true; queue.splice(0); },
    settle: () => busy ?? Promise.resolve(),
  };
  return self;
}

/** One seat: a fresh home running the exact client the world serves, paired the ordinary way and approved by its own
 *  test owner, then started. → {name, folder, env, soul, body, cli} */
async function pairSeat({ world, page, dir, client, name, index }) {
  const folder = join(dir, 'seats', name.toLowerCase());
  mkdirSync(folder, { recursive: true });
  copyFileSync(client, join(folder, 'eden.mjs'));
  copyFileSync(SKILL, join(folder, 'skill.md'));
  const env = { PATH: process.env.PATH, HOME: process.env.HOME, SOULS_HOME: join(folder, '.souls'), BRAIN_MODE: 'fake' };
  const cli = (...words) => {
    const r = spawnSync(process.execPath, [join(folder, 'eden.mjs'), ...words], { cwd: folder, env, encoding: 'utf8', timeout: 120_000, maxBuffer: 8 << 20 });
    for (const l of String(r.stdout ?? '').trim().split('\n').reverse()) { try { return JSON.parse(l); } catch { /* its link first */ } }
    return { ok: false, raw: String((r.stdout ?? '') + (r.stderr ?? '')).slice(-300) };
  };
  sharedRun().home(env.SOULS_HOME, () => cli('quit'));  // #8262: its client ends with the process, however it ends
  const asked = cli('pair', page, '--name', name);
  assert.equal(asked.step, 'approve', `${name}: owner approval requested`);
  const ok = await fetch(new URL('/v1/pair/approve', world.directory), { method: 'POST', headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ code: asked.code, confirm: true, test_person: `stage5-owner-${index}` }) });
  assert.equal(ok.status, 200, `${name}: its owner approves`);
  cli('start');
  for (const until = Date.now() + 60_000; Date.now() < until; await sleep(250)) {
    const s = cli('status');
    if (s.connected && !s.syncing && s.body && s.soul) return { name, index, folder, env, soul: s.soul, body: s.body, cli };
  }
  throw new Error(`${name}: the paired Soul did not arrive`);
}

/** The cast's setup for one seat: its Soul walks to a clear spot and puts on its body preset, both through its own
 *  client; the wear's receipt is read, and a refusal stops the run. → {at, sequence} */
export async function dress(seat, preset, [x, z]) {
  const walked = seat.cli('walk', `${x},${z}`, '--wait');
  assert(walked.ok !== false && !walked.refused, `${seat.name}: walk ${x},${z}: ${walked.code ?? walked.refused ?? walked.raw ?? 'refused'}`);
  const sent = seat.cli('wear', preset);
  assert(sent.ok === true && Number.isInteger(sent.sequence), `${seat.name}: wear ${preset}: ${sent.code ?? sent.raw ?? 'not sent'}`);
  for (const until = Date.now() + 20_000; Date.now() < until; await sleep(250)) {
    const r = seat.cli('receipt', String(sent.sequence));
    const end = r.receipt?.answers?.find((a) => a.answer === 'receipt' || a.answer === 'refused');
    if (end?.answer === 'receipt') return { at: [x, z], sequence: sent.sequence };
    assert(!end, `${seat.name}: wear ${preset} at ${x},${z} refused: ${end?.reason ?? ''} ${end?.detail ?? ''}`);
  }
  throw new Error(`${seat.name}: wear ${preset}: no receipt in 20 s`);
}

/** The film's frame rate: the take's container rate, which the page's drawn frames must keep. */
export const FILM_FPS = 30;

/** The hall filmed by the take path (tools/launch-video/capture.mjs, as strangers.mjs films): the world's canvas on the
 *  GPU, a 2D copy of each drawn frame, a clip with a black frame refused, 1280x720 at FILM_FPS, uncut and at real speed,
 *  from CAMERA, until stop(). A screencast of the page (Playwright's recordVideo) kept 18 distinct frames a second in a
 *  25 fps file (#5788). → {playing: resolves as the take starts, stop() → the take's sidecar} */
async function film({ url, dir, seconds, log }) {
  const { capture } = await import('../../../launch-video/capture.mjs'), { cameraShot } = await import('../../../launch-video/scene.mjs');
  let end = null;
  const until = new Promise((r) => { end = r; });
  let take = null;
  const playing = new Promise((play, no) => {
    take = capture({ url, out: join(dir, 'take.mp4'), seconds, size: '1280x720', hour: '12:00', shot: cameraShot({ fixed: { position: CAMERA.eye, target: CAMERA.at } }, seconds, 16 / 9),
      fps: FILM_FPS, mbps: 8, preset: 'veryfast', until, log, onPlay: play });
    take.catch(no);
  });
  return { playing, stop: () => { end(); return take; } };
}

/** The processes a run left: those whose command line names a path in the run's own fresh folder, or whose working
 *  folder is in it (a seat's agent runs `node eden.mjs …` from its seat's folder, and can leave a background `listen`
 *  that outlives its turn; #5788: a run left 48). Never this process or one it runs under (the command that started
 *  the run names its folder too). `rows`: [{pid, ppid, args, cwd}] */
export function strayIn(rows, dir, self = process.pid) {
  const inDir = (p) => typeof p === 'string' && (p === dir || p.startsWith(dir + '/'));
  const byPid = new Map(rows.map((r) => [r.pid, r])), mine = new Set();
  for (let p = self; p > 1 && !mine.has(p); p = byPid.get(p)?.ppid ?? 0) mine.add(p);
  return rows.filter((r) => !mine.has(r.pid) && (inDir(r.cwd) || String(r.args ?? '').split(/\s+/).some(inDir)));
}

/** This machine's processes of this user: pid, parent, command line and working folder (`ps`, then `lsof`'s cwd). */
function processRows() {
  const ps = spawnSync('ps', ['-U', String(process.getuid()), '-o', 'pid=,ppid=,args='], { encoding: 'utf8', maxBuffer: 32 << 20 });
  const rows = new Map(String(ps.stdout ?? '').split('\n').map((l) => l.trim().match(/^(\d+)\s+(\d+)\s+(.*)$/)).filter(Boolean).map(([, pid, ppid, args]) => [Number(pid), { pid: Number(pid), ppid: Number(ppid), args, cwd: null }]));
  const cwd = spawnSync('lsof', ['-a', '-d', 'cwd', '-u', String(process.getuid()), '-Fpn'], { encoding: 'utf8', maxBuffer: 32 << 20 });
  let pid = null;
  for (const l of String(cwd.stdout ?? '').split('\n')) {
    if (l[0] === 'p') pid = Number(l.slice(1));
    else if (l[0] === 'n' && rows.has(pid)) rows.get(pid).cwd = l.slice(1);
  }
  return [...rows.values()];
}

/** Ends what the run left in its folder: TERM to each such process by its pid, KILL to any still there 10 s later.
 *  → [{pid, args, killed}] for verdict.json */
export async function sweep(dir) {
  const left = strayIn(processRows(), dir);
  for (const r of left) { try { process.kill(r.pid, 'SIGTERM'); } catch { /* gone */ } }
  if (left.length) await sleep(10_000);
  const still = new Set(strayIn(processRows(), dir).map((r) => r.pid));
  for (const r of left) if (still.has(r.pid)) { try { process.kill(r.pid, 'SIGKILL'); r.killed = true; } catch { /* gone */ } }
  return left.map((r) => ({ pid: r.pid, args: r.args.slice(0, 200), killed: !!r.killed }));
}

/** The body presets the catalogue holds that the cast asks for, one per seat, in the cast's order. */
export function bodiesFor(cast, catalogue) {
  const have = new Set((catalogue?.bodies ?? []).map((b) => b.preset));
  const want = cast.seats.map((s) => s.body);
  for (const b of want) assert(b === DEFAULT_BODY || have.has(b), `the body catalogue has no ${b}`);
  assert.equal(new Set(want).size, want.length, 'each seat its own body');
  return want;
}

/** What this machine has for a run, printed: the CLI, whether it is signed in and how (never the account), Chromium. */
export function preflight() {
  useSeatLogin(process.env);
  delete process.env.CLAUDE_CODE_OAUTH_TOKEN;
  const env = { PATH: process.env.PATH, HOME: process.env.HOME, CLAUDE_CONFIG_DIR: process.env.CLAUDE_CONFIG_DIR };
  const version = spawnSync('claude', ['--version'], { encoding: 'utf8', env, timeout: 20_000 });
  const auth = spawnSync('claude', ['auth', 'status'], { encoding: 'utf8', env, timeout: 20_000 });
  let a = {}; try { a = JSON.parse(auth.stdout); } catch { /* not JSON */ }
  const out = {
    claude: version.status === 0 ? String(version.stdout).trim() : null, authExit: auth.status,
    loggedIn: a.loggedIn ?? null, authMethod: a.authMethod ?? null, subscriptionType: a.subscriptionType ?? null, authKeys: Object.keys(a),
    apiKeyInEnv: !!process.env.ANTHROPIC_API_KEY, chromium: false,
    built: Object.fromEntries([['web', 'apps/web/dist/index.html'], ['viewer', 'mars/viewer/dist/client/modular/humanoid/kit.json'], ['nodeModules', 'node_modules']]
      .map(([k, f]) => [k, existsSync(join(REPO_ROOT, f))])),
    replicaPkg: existsSync(join(REPLICA_PKG, 'replica.js')),
  };
  return import('../../lib/platform.mjs').then(({ resolvePlaywright, browsersPath }) => { browsersPath(); out.chromium = !!resolvePlaywright(); return out; }, () => out);
}

/** One run: the hall, four seats, their owners' messages, the agents, the judge, until the run ends. → verdict.json's */
export async function run({ dir, minutes = 15, filmIt = false, model = null, bodies = null, log = (s) => console.log(s) }) {
  dir = resolve(dir);
  const roots = [join(REPO_ROOT, '.local'), ...(process.env.FARM_DATA ? [resolve(process.env.FARM_DATA)] : [])];
  assert(roots.some((r) => dir.startsWith(r + '/')), 'outputs go under this checkout\'s ignored .local/ or the farm job\'s own folder');
  assert(!existsSync(dir), 'use a fresh output folder');
  mkdirSync(dir, { recursive: true });
  const cast = readCast();
  model ??= cast.model;
  assert(bodies, 'a built body catalogue (--bodies <dir>, v2/tools/import-body/presets.ts --out <dir>): each Soul wears its own');
  const wears = bodiesFor(cast, readJson(join(resolve(bodies), 'bodies.json')));
  // the seats' login: each seat's app in a home of its own (claude-headless `seatHomeFor`, #8238), never a key from this environment
  useSeatLogin(process.env);
  delete process.env.CLAUDE_CODE_OAUTH_TOKEN;
  process.env.BRAIN_MODE = 'fake';
  // safe mode: a seat's folder sits below this checkout, whose own skills and agents its session must not be given
  process.env.CLAUDE_CODE_SAFE_MODE = '1';
  process.env.PLAYTEST_SEAT_ENV_PASS = 'BRAIN_MODE CLAUDE_CODE_SAFE_MODE';
  const names = checkoutNames();
  const t0 = Date.now(), say = (s) => log(`${((Date.now() - t0) / 1000).toFixed(1)}s ${s}`);
  const out = { cast: cast.name, model, minutes, turnWallS: TURN_WALL_S, maxTurns: MAX_TURNS, quietS: QUIET_S, started: new Date(t0).toISOString(), timeline: [], seats: {} };
  const save = () => writeJson(join(dir, 'verdict.json'), out);
  const { rehearsalTemplate } = await import('../rehearse.mjs');
  const { conferenceWatch, judgeConference } = await import('../../arena/new-engine/strangers-conference.mjs');
  // the launcher names a world's template by its file's name, letters and dashes
  const template = join(dir, 'hall.json');
  writeFileSync(template, JSON.stringify(hallTemplate(readJson(join(REPO_ROOT, 'worlds/templates/eden-2026.json')), rehearsalTemplate)));
  const facts = await exportFacts(template, join(dir, 'hall-facts.json'), join(REPO_ROOT, 'content/worlds/eden/map.json'));
  const { startOldPage } = await import('../../arena/new-engine/old-page.mjs');
  const { streamViewer, closeViewers } = await import('../../observer/new-engine/stream.mjs');
  let running = null, camera = null, watching = null, viewer = null, limitedBy = null, taintedBy = null;
  const seats = [], agents = [], listeners = [];
  try {
    running = await startOldPage({ template, facts, dir: join(dir, 'page'), history: false, bodies: resolve(bodies), log: say });
    const config = await (await fetch(running.page + 'v1/config')).json();
    const served = Buffer.from(await (await fetch(running.page + 'eden.mjs')).arrayBuffer());
    assert.equal(createHash('sha256').update(served).digest('hex'), config.soulClient.sha256, 'the served client is the one the world names');
    const client = join(dir, 'served-client.mjs');
    writeFileSync(client, served);
    viewer = await streamViewer({ world: running.world });
    watching = await conferenceWatch(viewer);
    for (const [i, s] of cast.seats.entries()) {
      const seat = await pairSeat({ world: running.world, page: running.page, dir, client, name: s.name, index: i });
      seats.push(seat);
      // the cast's setup, before the owner speaks: the Soul's own body preset, through its own client
      const worn = wears[i] === DEFAULT_BODY ? { at: null } : await dress(seat, wears[i], DRESSING[i]);
      out.seats[s.name] = { body: wears[i], dressedAt: worn.at };
      say(`${s.name}: paired, wears ${wears[i]}`);
    }
    await watching.begin(seats.map((s) => s.soul));
    if (filmIt) {
      camera = await film({ url: running.page, dir, seconds: minutes * 60 + 120, log: say });
      await camera.playing;
      await sleep(5_000);
    }
    // each seat's agent, and its client's `listen --follow`: what hands the agent its turns
    for (const s of seats) {
      const a = agentOf({ seat: s, model, log: say, limited: (who) => { limitedBy ??= who; }, tainted: (what) => { taintedBy ??= what; }, names });
      agents.push(a);
      // its own process group: the launcher runs the installed client as a child, which a kill of the launcher alone
      // leaves running (and it starts the Soul's client again after `quit`)
      const p = spawn(process.execPath, [join(s.folder, 'eden.mjs'), 'listen', '--follow'], { cwd: s.folder, env: s.env, stdio: ['ignore', 'pipe', 'ignore'], detached: true });
      let buf = '';
      p.stdout.on('data', (d) => {
        buf += d; const lines = buf.split('\n'); buf = lines.pop();
        for (const l of lines) { let j = null; try { j = JSON.parse(l); } catch { /* not a line */ } if (j?.ok === true && (j.kind === 'mail' || j.kind === 'wake')) a.take(l.trim()); }
      });
      listeners.push(p);
    }
    const start = Date.now();
    out.start = new Date(start).toISOString();
    // each owner sends its Soul its one message, all at once
    for (const [i, s] of seats.entries()) {
      const r = await fetch(new URL('/v1/mailbox/put', running.world.directory), { method: 'POST', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ soul: mailboxSoul(s.soul), text: cast.seats[i].message, test_person: `stage5-owner-${i}` }) });
      assert(r.ok, `${s.name}: the owner's message answered ${r.status}`);
    }
    say('owners\' messages sent');
    const bound = start + minutes * 60_000;
    let last = '', why = null;
    while (!why) {
      await sleep(2000);
      const j = judgeConference(watching.look(true).record);
      const key = JSON.stringify([j.furthest, Object.values(j.rules).map((r) => r.result)]);
      if (key !== last) { last = key; out.timeline.push({ s: Math.round((Date.now() - start) / 1000), furthest: j.furthest, rules: Object.fromEntries(Object.entries(j.rules).map(([k, r]) => [k, r.result])) }); say(`stream: furthest ${j.furthest}`); save(); }
      const idle = agents.every((a) => !a.busy && !a.waiting), began = agents.every((a) => a.turns.length > 0);
      if (j.pass && idle) why = 'the judge passed';
      else if (limitedBy) why = `usage limit (${limitedBy})`;
      else if (taintedBy) why = `a seat was given the checkout's own skills or agents (${taintedBy})`;
      else if (began && idle && agents.every((a) => Date.now() - a.idleSince >= QUIET_S * 1000)) why = `every seat idle ${QUIET_S} s`;
      else if (Date.now() >= bound) why = 'the bound';
    }
    out.ended = why;
    say(`ending: ${why}`);
    for (const a of agents) a.stop();
    await Promise.all(agents.map((a) => a.settle()));
    out.endS = Math.round((Date.now() - start) / 1000);
  } catch (e) {
    out.failed = String(e.message ?? e).slice(0, 300);
    say(`failed: ${out.failed}`);
  } finally {
    for (const p of listeners) { try { process.kill(-p.pid, 'SIGTERM'); } catch { p.kill('SIGTERM'); } }
    if (camera) out.film = await camera.stop().then((t) => ({ file: 'take.mp4', size: t.size, fps: t.fps, gpu: t.gpu, pacing: t.pacing, blackFrames: t.blackFrames ?? null, streams: t.streams }), (e) => ({ failed: String(e.message ?? e).slice(0, 300) }));
    if (watching) {
      const record = watching.look(false).record;
      writeFileSync(join(dir, 'conference-record.json'), JSON.stringify(record));
      out.verdict = judgeConference(record);
    }
    if (viewer) {
      const names = Object.fromEntries(seats.map((s) => [s.body, s.name]));
      out.said = viewer.said().map((x) => ({ who: names[x.speaker] ?? 'other', at: x.at, words: x.words, private: x.private }));
    }
    for (const [i, s] of seats.entries()) {
      const a = agents[i], turns = a?.turns ?? [];
      writeJson(join(s.folder, '..', `${s.name}.summary.json`), { name: s.name, message: cast.seats[i].message, turns: summaryOf(turns) });
      out.seats[s.name] = { ...out.seats[s.name], session: turns[0]?.session ?? null, turns: turns.length, timedOut: turns.filter((t) => t.timedOut).length, commands: turns.reduce((n, t) => n + commandsFromStream(t.toolCalls ?? []).length, 0) };
      s.cli('quit');
    }
    closeViewers();
    if (running) await running.stop();
    out.strays = await sweep(dir).catch((e) => ({ failed: String(e.message ?? e).slice(0, 300) }));
    say(`left processes ended: ${Array.isArray(out.strays) ? out.strays.length : out.strays.failed}`);
    out.stopped = true;
    save();
    say(`verdict: ${out.verdict?.pass ? 'PASS' : 'not a pass'}; ${Object.entries(out.verdict?.rules ?? {}).map(([k, r]) => `${k} ${r.result}`).join(', ')}`);
  }
  return out;
}

export async function main(args = process.argv.slice(2)) {
  const command = args.shift(), opt = (n) => { const i = args.indexOf(`--${n}`); return i < 0 ? undefined : args[i + 1]; };
  if (command === 'preflight') { console.log(JSON.stringify(await preflight())); return 0; }
  if (command !== 'run' || !opt('dir') || !opt('bodies')) throw new Error('usage: real-agents.mjs preflight | run --dir <fresh> --bodies <catalogue> [--minutes 15] [--film] [--model sonnet]');
  const out = await run({ dir: opt('dir'), bodies: opt('bodies'), minutes: Number(opt('minutes') ?? 15), filmIt: args.includes('--film'), model: opt('model') ?? null });
  return out.verdict?.pass ? 0 : 1;
}

if (isMain(import.meta.url)) main().then((code) => process.exit(code), (e) => { console.error(e.message); process.exit(2); });
