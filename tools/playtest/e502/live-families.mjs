#!/usr/bin/env node
// E502 (#5451): one live measured run of a family (a conference, a meal, a party, a dance) with Claude seats on the
// existing login. The world is the family's join-once case (../join-once/cases.mjs: its thing and seats, nothing
// staged), on a local new-engine world under the old page; the world's own minds are fake. Each seat is a folder with
// the client the world serves (`eden.mjs`, a wrapper that logs each command and its answer, ../arena/new-engine/live.mjs)
// and the served skill (`skill.md`), its Soul paired by its own test owner and dressed in its own body preset by the
// cast. Then each owner sends its Soul one line (cast.json) and nothing else steers it. A seat's agent gets a turn for
// each line its client's `listen --follow` prints, as in the conference's stage 5 (../conference/stage5/real-agents.mjs,
// whose agent, dressing and sweep this reuses).
//
//   node tools/playtest/e502/live-families.mjs run --family conference|meal|party|dance --dir .local/<fresh> --bodies <catalogue> [--minutes 12] [--film] [--model sonnet]
//
// Measured, from the seats' own command logs (each answer is the world's): who joined and in which role, whether the
// family started (its lead role held while a member held a place), whether it finished by its own end (every Soul that
// joined left by its how-to's last step, `leave`), minutes from the owners' messages to the last command, turns, and
// refusals by command and code. The run ends when every Soul that joined has left and every seat is idle, at a usage
// limit, when every seat has been idle QUIET_S, or at the bound. --film: the case's fixed camera by the take path
// (tools/launch-video/capture.mjs), 1280x720 at 30 fps, uncut and real speed.
//
// Out, in --dir: `measure.json` (the measures, why the run ended, the film's pacing), per seat `seats/<Name>.turn-<n>.jsonl`
// (the transcript), `seats/<Name>.summary.json` and `seats/<name>/commands.jsonl`. Transcripts and world files hold
// local addresses: they stay private.
import assert from 'node:assert/strict';
import { spawn, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { copyFileSync, existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { isMain } from '../../lib/is-main.mjs';
import { REPO_ROOT } from '../../lib/paths.mjs';
import { SKILL, wrapperSource, outcomeOf, readJsonl, useSeatLogin } from '../arena/new-engine/live.mjs';
import { mailboxSoul } from '../arena/new-engine/director.mjs';
import { DEFAULT_BODY, QUIET_S, agentOf, checkoutNames, dress, summaryOf, sweep } from '../conference/stage5/real-agents.mjs';
import { CASES } from '../join-once/cases.mjs';
import { sharedRun } from '../lib/served-run.mjs';

export const CAST = join(REPO_ROOT, 'tools/playtest/e502/cast.json');
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));
const readJson = (f) => JSON.parse(readFileSync(f, 'utf8'));
const writeJson = (f, v) => { writeFileSync(`${f}.tmp`, JSON.stringify(v, null, 2)); renameSync(`${f}.tmp`, f); };

/** A family's cast and its join-once case: three to five seats, each a name, a body and one line. */
export function familyOf(name, file = CAST) {
  const cast = readJson(file), fam = cast.families?.[name];
  assert(fam, `no family ${name} in the cast (${Object.keys(cast.families ?? {}).join(', ')})`);
  const c = CASES[fam.case];
  assert(c, `the cast names case ${fam.case}, which join-once has not`);
  assert(fam.seats.length >= 3 && fam.seats.length <= 5, 'three to five seats');
  for (const s of fam.seats) assert(/^[A-Z][a-z]+$/.test(s.name) && typeof s.message === 'string' && !s.message.includes('\n'), 'a seat: a name and one line');
  assert.equal(new Set(fam.seats.map((s) => s.body)).size, fam.seats.length, 'each seat its own body');
  return { model: cast.model, case: c, seats: fam.seats, lead: c.people.find((p) => p.role)?.role ?? null };
}

/** Commands that only read: they are counted, but never as an attempt on the world. */
const READS = new Set(['look', 'status', 'find', 'listen', 'help', 'receipt', 'inspect', 'memory', 'whoami', 'mail', 'here', 'calendar', 'people', 'what', 'map', 'skill']);

/** A `help` page the client printed as prose: the logging wrapper finds no JSON in it and logs `{ok: false, raw}`, but
 *  it is a page read, not a refusal. */
const pageOf = (c) => c.words?.[0] === 'help' && c.answer?.ok === false && typeof c.answer.raw === 'string' && !c.answer.code;

/** How a seat first learned of the activity, from the commands it ran before it was a member: `whatson`, a `to_join`
 *  line in `look`, something said to it (a heard or called line in an answer), else only its owner's line. */
export function learnedOf(cmds, until) {
  for (const c of cmds) {
    if (until !== null && c.at > until) break;
    const verb = c.words?.[0] ?? '', a = c.answer ?? {};
    if (a.ok === false) continue;
    if (verb === 'whatson') return 'whatson';
    if ((verb === 'look' || verb === 'here') && Array.isArray(a.to_join) && a.to_join.length) return 'look';
    if ((Array.isArray(a.heard) && a.heard.length) || /"kind":"(heard|called)"/.test(JSON.stringify(a))) return 'heard';
  }
  return 'owner';
}

/** Conversations of a run from every seat's log: started (`converse start` answered), accepted (`converse accept`
 *  answered) and run for two lines or more (the start's own words and each `converse say`, by conversation id). */
export function conversationsOf(logs) {
  let started = 0, accepted = 0;
  const lines = new Map(), add = (id, n = 1) => { if (id) lines.set(id, (lines.get(id) ?? 0) + n); };
  for (const cmds of Object.values(logs)) for (const c of cmds) {
    const [verb, sub, arg, ...rest] = c.words ?? [];
    if (verb !== 'converse' && verb !== 'conversations') continue;
    if (outcomeOf(c.answer).end === 'refused' || c.answer?.ok === false) continue;
    if (sub === 'start') { started++; add(c.answer?.conversation ?? c.answer?.id ?? null, rest.length ? 1 : 0); }
    else if (sub === 'accept') accepted++;
    else if (sub === 'say') add(arg);
  }
  return { started, accepted, twoOrMore: [...lines.values()].filter((n) => n >= 2).length };
}

/** The measures of one run from each seat's command log. `logs`: {name: [{at, words, answer}]}; `lead`: the family's
 *  lead role; `start`: when the owners spoke (ms); `turns`: {name: [{started, tokensOut}]}, each seat's model turns.
 *  Per seat, from its owner's line to being a member (its `join` answered with a role): how it learned of the
 *  activity, its commands, the model turns begun and their output tokens (a turn counts whole). */
export function measure(logs, { lead, start, turns = {} }) {
  const seats = {}, refusals = {};
  let last = start;
  for (const [name, cmds] of Object.entries(logs)) {
    const s = { commands: cmds.length, joined: null, left: null, role: null, refused: 0 };
    for (const c of cmds) {
      last = Math.max(last, (c.at ?? 0) + (c.ms ?? 0));
      const verb = c.words?.[0] ?? '', o = pageOf(c) ? { end: 'done' } : outcomeOf(c.answer);
      if (o.end === 'refused') {
        s.refused++;
        const k = `${verb}:${o.cause}`;
        refusals[k] = (refusals[k] ?? 0) + 1;
        continue;
      }
      if (verb === 'join' && c.answer?.ok === true && s.joined === null) { s.joined = c.at; s.role = c.answer.role ?? null; }
      if (verb === 'leave' && c.answer?.ok === true && s.joined !== null && c.at > s.joined) s.left = c.at;
    }
    s.reads = cmds.filter((c) => READS.has(c.words?.[0])).length;
    s.learned = learnedOf(cmds, s.joined);
    const before = (s.joined ?? Infinity), began = (turns[name] ?? []).filter((t) => Date.parse(t.started) <= before);
    s.toMember = s.joined === null ? null : {
      commands: cmds.filter((c) => c.at <= s.joined).length, turns: began.length,
      tokensOut: began.reduce((n, t) => n + (t.tokensOut ?? 0), 0),
    };
    seats[name] = s;
  }
  const all = Object.values(seats), joined = all.filter((s) => s.joined !== null);
  const leads = joined.filter((s) => s.role === lead);
  // started: the lead role was held while a member held its place
  const held = (s, t) => s.joined <= t && (s.left === null || s.left > t);
  const started = leads.some((l) => joined.some((m) => m !== l && m.role !== lead && (held(l, m.joined) || held(m, l.joined))));
  return {
    seats: all.length, joined: joined.length, lead: leads.length > 0, started,
    finished: joined.length > 0 && joined.every((s) => s.left !== null),
    minutes: Math.round(((last - start) / 60_000) * 10) / 10,
    refusals, conversations: conversationsOf(logs), perSeat: seats,
  };
}

/** One seat: a fresh home, paired the ordinary way and approved by its own test owner, then started. Its agent's
 *  `eden.mjs` is the served client behind a wrapper that logs each command (live.mjs); the cast's own calls use the
 *  served client directly and are not logged, as is the `listen --follow` that hands the agent its turns (the wrapper
 *  passes output on only when a command ends). → {name, index, folder, env, soul, body, cli, log, client} */
async function pairSeat({ world, page, dir, client, name, index }) {
  const folder = join(dir, 'seats', name.toLowerCase()), log = join(folder, 'commands.jsonl');
  mkdirSync(folder, { recursive: true });
  writeFileSync(join(folder, 'eden.mjs'), seatWrapper({ cli: client, log }));
  copyFileSync(SKILL, join(folder, 'skill.md'));
  const env = { PATH: process.env.PATH, HOME: process.env.HOME, SOULS_HOME: join(folder, '.souls'), BRAIN_MODE: 'fake' };
  const cli = (...words) => {
    const r = spawnSync(process.execPath, [client, ...words], { cwd: folder, env, encoding: 'utf8', timeout: 120_000, maxBuffer: 8 << 20 });
    for (const l of String(r.stdout ?? '').trim().split('\n').reverse()) { try { return JSON.parse(l); } catch { /* its link first */ } }
    return { ok: false, raw: String((r.stdout ?? '') + (r.stderr ?? '')).slice(-300) };
  };
  sharedRun().home(env.SOULS_HOME, () => cli('quit'));  // #8262: its client ends with the process, however it ends
  const asked = cli('pair', page, '--name', name);
  assert.equal(asked.step, 'approve', `${name}: owner approval requested`);
  const ok = await fetch(new URL('/v1/pair/approve', world.directory), { method: 'POST', headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ code: asked.code, confirm: true, test_person: `e502-owner-${index}` }) });
  assert.equal(ok.status, 200, `${name}: its owner approves`);
  cli('start');
  for (const until = Date.now() + 60_000; Date.now() < until; await sleep(250)) {
    const s = cli('status');
    if (s.connected && !s.syncing && s.body && s.soul) return { name, index, folder, env, soul: s.soul, body: s.body, cli, log, client };
  }
  throw new Error(`${name}: the paired Soul did not arrive`);
}

/** live.mjs's logging wrapper, except that `listen` streams its lines as the served client prints them (the wrapper
 *  passes output on only when a command ends, and `listen --follow` does not end); its start is logged. */
export const seatWrapper = ({ cli, log }) => wrapperSource({ cli, log }).replace(
  'const r = spawnSync(',
  `if (words[0] === 'listen') { appendFileSync(${JSON.stringify(log)}, JSON.stringify({ at: t, ms: 0, words, answer: { ok: true, streamed: true }, by: 'agent' }) + '\\n'); const l = spawnSync(process.execPath, [${JSON.stringify(cli)}, ...words], { env: { ...process.env, SOULS_HOME: new URL('./.souls', import.meta.url).pathname, BRAIN_MODE: 'fake' }, stdio: 'inherit' }); process.exit(l.status ?? 1); }\nconst r = spawnSync(`);

/** The case's fixed camera by the take path, 1280x720 at 30 fps, until stop(). */
async function film({ url, dir, seconds, camera, log }) {
  const { capture } = await import('../../launch-video/capture.mjs'), { cameraShot } = await import('../../launch-video/scene.mjs');
  let end = null, take = null;
  const until = new Promise((r) => { end = r; });
  const playing = new Promise((play, no) => {
    take = capture({ url, out: join(dir, 'take.mp4'), seconds, size: '1280x720', hour: '12:00', shot: cameraShot({ fixed: { position: camera.eye, target: camera.at, fov: 50 } }, seconds, 16 / 9),
      fps: 30, mbps: 8, preset: 'veryfast', until, log, onPlay: play });
    take.catch(no);
  });
  return { playing, stop: () => { end(); return take; } };
}

/** One run of one family. → measure.json's */
export async function run({ family, dir, minutes = 12, filmIt = false, model = null, bodies, log = (s) => console.log(s) }) {
  dir = resolve(dir);
  assert(dir.startsWith(join(REPO_ROOT, '.local') + '/'), 'outputs go under this checkout\'s ignored .local/');
  assert(!existsSync(dir), 'use a fresh output folder');
  assert(bodies, 'a built body catalogue (--bodies <dir>)');
  mkdirSync(dir, { recursive: true });
  const fam = familyOf(family), c = fam.case;
  model ??= fam.model;
  const have = new Set(readJson(join(resolve(bodies), 'bodies.json')).bodies.map((b) => b.preset));
  for (const s of fam.seats) assert(s.body === DEFAULT_BODY || have.has(s.body), `the body catalogue has no ${s.body}`);
  useSeatLogin(process.env);
  delete process.env.CLAUDE_CODE_OAUTH_TOKEN;
  process.env.BRAIN_MODE = 'fake';
  process.env.CLAUDE_CODE_SAFE_MODE = '1';
  process.env.PLAYTEST_SEAT_ENV_PASS = 'BRAIN_MODE CLAUDE_CODE_SAFE_MODE';
  const names = checkoutNames();
  // the login must answer before a world starts: `claude auth status` can say signed in while a turn is refused
  const probe = spawnSync('claude', ['-p', 'Reply with the single word ok.', '--model', model], { cwd: dir, encoding: 'utf8', timeout: 120_000, input: '' });
  assert(probe.status === 0 && !/Failed to authenticate|not logged in|login/i.test(String(probe.stdout)), `the seats' login does not answer a turn: ${String(probe.stdout ?? '').trim().slice(-200)}`);
  const t0 = Date.now(), say = (s) => log(`${((Date.now() - t0) / 1000).toFixed(1)}s ${s}`);
  const out = { family, case: c.name, model, minutes, quietS: QUIET_S, started: new Date(t0).toISOString(), seats: {} };
  const save = () => writeJson(join(dir, 'measure.json'), out);
  const { writeScene } = await import('../join-once/join-once.mjs');
  const { template, facts } = await writeScene(c, join(dir, 'scene'));
  const { startOldPage } = await import('../arena/new-engine/old-page.mjs');
  let running = null, camera = null, limitedBy = null, taintedBy = null, start = null;
  const seats = [], agents = [], listeners = [];
  try {
    running = await startOldPage({ template, facts, dir: join(dir, 'page'), history: false, bodies: resolve(bodies), log: say });
    const config = await (await fetch(running.page + 'v1/config')).json();
    const served = Buffer.from(await (await fetch(running.page + 'eden.mjs')).arrayBuffer());
    assert.equal(createHash('sha256').update(served).digest('hex'), config.soulClient.sha256, 'the served client is the one the world names');
    const client = join(dir, 'served-client.mjs');
    writeFileSync(client, served);
    for (const [i, s] of fam.seats.entries()) {
      const seat = await pairSeat({ world: running.world, page: running.page, dir, client, name: s.name, index: i });
      seats.push(seat);
      const worn = s.body === DEFAULT_BODY ? { at: null } : await dress(seat, s.body, c.people[i]?.away ?? [-6 + 3 * i, -4]);
      out.seats[s.name] = { body: s.body, message: s.message, dressedAt: worn.at };
      say(`${s.name}: paired, wears ${s.body}`);
    }
    const kind = readJson(join(REPO_ROOT, c.entry)).kind;
    out.thing = ((seats[0].cli('find', c.thing.name).found) ?? []).filter((n) => n.name === c.thing.name && n.kind === kind).map((n) => n.id);
    save();
    if (filmIt) {
      camera = await film({ url: running.page, dir, seconds: minutes * 60 + 120, camera: c.camera, log: say });
      await camera.playing;
      await sleep(5_000);
    }
    for (const s of seats) {
      const a = agentOf({ seat: s, model, log: say, limited: (who) => { limitedBy ??= who; }, tainted: (what) => { taintedBy ??= what; }, names });
      agents.push(a);
      const p = spawn(process.execPath, [s.client, 'listen', '--follow'], { cwd: s.folder, env: s.env, stdio: ['ignore', 'pipe', 'ignore'], detached: true });
      let buf = '';
      p.stdout.on('data', (d) => {
        buf += d; const lines = buf.split('\n'); buf = lines.pop();
        for (const l of lines) { let j = null; try { j = JSON.parse(l); } catch { /* not a line */ } if (j?.ok === true && (j.kind === 'mail' || j.kind === 'wake')) a.take(l.trim()); }
      });
      listeners.push(p);
    }
    start = Date.now();
    out.start = new Date(start).toISOString();
    for (const [i, s] of seats.entries()) {
      const r = await fetch(new URL('/v1/mailbox/put', running.world.directory), { method: 'POST', headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ soul: mailboxSoul(s.soul), text: fam.seats[i].message, test_person: `e502-owner-${i}` }) });
      assert(r.ok, `${s.name}: the owner's message answered ${r.status}`);
    }
    say('owners\' messages sent');
    const bound = start + minutes * 60_000;
    let why = null, lastKey = '';
    while (!why) {
      await sleep(3000);
      const m = measure(Object.fromEntries(seats.map((s) => [s.name, readJsonl(s.log)])), { lead: fam.lead, start, turns: Object.fromEntries(seats.map((s, i) => [s.name, agents[i]?.turns ?? []])) });
      const key = JSON.stringify([m.joined, m.started, m.finished]);
      if (key !== lastKey) { lastKey = key; say(`joined ${m.joined}, started ${m.started}, finished ${m.finished}`); }
      const idle = agents.every((a) => !a.busy && !a.waiting), began = agents.every((a) => a.turns.length > 0);
      if (m.finished && idle) why = 'every Soul that joined left';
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
    if (camera) out.film = await camera.stop().then((t) => ({ file: 'take.mp4', size: t.size, fps: t.fps, gpu: t.gpu, pacing: t.pacing, blackFrames: t.blackFrames ?? null }), (e) => ({ failed: String(e.message ?? e).slice(0, 300) }));
    if (start) out.measure = measure(Object.fromEntries(seats.map((s) => [s.name, readJsonl(s.log)])), { lead: fam.lead, start, turns: Object.fromEntries(seats.map((s, i) => [s.name, agents[i]?.turns ?? []])) });
    for (const [i, s] of seats.entries()) {
      const turns = agents[i]?.turns ?? [];
      writeJson(join(s.folder, '..', `${s.name}.summary.json`), { name: s.name, message: fam.seats[i].message, turns: summaryOf(turns) });
      out.seats[s.name] = { ...out.seats[s.name], turns: turns.length, timedOut: turns.filter((t) => t.timedOut).length, tokensOut: turns.reduce((n, t) => n + (t.tokensOut ?? 0), 0) };
      s.cli('quit');
    }
    if (running) await running.stop();
    out.strays = await sweep(dir).catch((e) => ({ failed: String(e.message ?? e).slice(0, 300) }));
    out.stopped = true;
    save();
    say(`measure: ${JSON.stringify(out.measure ? { joined: out.measure.joined, started: out.measure.started, finished: out.measure.finished, minutes: out.measure.minutes, refusals: out.measure.refusals } : null)}`);
  }
  return out;
}

export async function main(args = process.argv.slice(2)) {
  const command = args.shift(), opt = (n) => { const i = args.indexOf(`--${n}`); return i < 0 ? undefined : args[i + 1]; };
  if (command !== 'run' || !opt('family') || !opt('dir') || !opt('bodies')) throw new Error('usage: live-families.mjs run --family conference|meal|party|dance --dir .local/<fresh> --bodies <catalogue> [--minutes 12] [--film] [--model sonnet]');
  const out = await run({ family: opt('family'), dir: opt('dir'), bodies: opt('bodies'), minutes: Number(opt('minutes') ?? 12), filmIt: args.includes('--film'), model: opt('model') ?? null });
  return out.failed ? 1 : 0;
}

if (isMain(import.meta.url)) main().then((code) => process.exit(code), (e) => { console.error(e.message); process.exit(2); });
