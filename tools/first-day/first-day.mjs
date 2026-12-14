#!/usr/bin/env node
// First day: a naive person comes to Souls for the first time and has their own agent bring a Soul into Eden. The
// runner is the person: a real browser (uncut real-speed video, a screenshot before and after every step), and a naive
// agent (agent.mjs: a fresh `claude -p` in an empty folder outside this checkout, given only what a person types).
// Steps are the first-day playbook's 1-8 (.claude/skills/first-day/SKILL.md), then an explore phase of plain requests
// (script.mjs). Each step is judged by eye (judge.mjs: a vision model on the screenshots against what the person
// expected to see), with the page's own state as a second signal (checks.mjs). The report (report.mjs) is a pass/fail
// table, what was confusing in the agent's transcript, and findings written as ready-to-file task text.
//
// Three paths in one report (#6411): Watch (signed out: the home page, a click on Eden), Soul (New Soul to a Soul that
// moves and acts on its own) and World (`+ New world` to the first thing the creator's agent placed; no Soul in it).
// Each path counts prompts (the approval dialogs the agent's app showed, answered by the person's hand, hand.mjs),
// clicks (every owner action: a click on the page, a click on a dialog, a typed reply), seconds (the clocks in
// script.mjs) and bytes read before the first act. Step 7's asks and the explore phase run after the clocks stop.
//
//   node tools/first-day/first-day.mjs --local [--repo <checkout>] [--template worlds/templates/eden-2026.json]
//   node tools/first-day/first-day.mjs --local --attach <world page url> --directory <directory url> [--world-home <url>]
//   node tools/first-day/first-day.mjs --site https://soul.game   (in GitHub: .github/workflows/first-day.yml)
//     [--headed] [--settle <s>] [--model <agent model>] [--judge-model <model>] [--explore all | E1,E3] [--auto] [--no-world | --world-only] [--out <dir>]
//
// --world-only (with --local only) walks the World path alone: one stack (the create stack), no Watch or Soul path, for
// a machine that runs one local world at a time.
// --auto runs the agent with `--permission-mode auto` (faster; no dialogs to count), with the test seat's own settings
// (`seatSettings`: the client's commands and its download from the world, nothing else). In every mode a refusal by the
// agent's safety check or permissions ends the walk at once with nothing typed back: the report names it (`refused`)
// and the walk's steps after it are not measured (#8238). The explore phase runs only when
// asked (`--explore`): a clean run is the three paths, step 7 and step 8, within 15 minutes.
//
// --local starts the prod-like stack (tools/playtest/arena/new-engine/old-page.mjs, from --repo's checkout, which must
// be built) and approves as the local test person (the page's dev sign-in name). Its World path runs on a second stack
// (`--create`: a home page whose New world makes worlds; it has no Eden), started beside the first. --site signs the
// marked test person in with a one-time ticket (tools/release/test-person.mjs, as the release look does: #8027), so it
// runs where CLERK_SECRET_KEY and SIM_FIRST_DAY_USER are, GitHub's production environment; it never asks a person to
// sign in and keeps no signed-in profile. At the end it retires the test person's Souls named as the walk's, and
// archives every world it made.
// Before S7b ("Say hello to whoever is near.") the walk brings its own company (company.mjs, #8225): a second Soul of the
// test person's, with no model, stands within hearing of the person's, and is retired at the end. When it cannot come,
// S7b is `not measured`, with why.
// Everything goes to .local/first-day/<UTC stamp>/ (report.md, report.json, shots/, video/, agent/).
import { spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, writeFileSync, appendFileSync, readdirSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { isMain } from '../lib/is-main.mjs';
import { REPO_ROOT } from '../lib/paths.mjs';
import { readJsonl } from '../playtest/lib/jsonl.mjs';
import { SeatRefused, refusedLine } from '../lib/seat-refusal.mjs';
import { naiveFolder, walkHome, personEnv, hideSignIn, signInRoute, agentFlags, say, liveSession, seatSettings, contamination, turnSummary, stopAgentProcesses, tally, measureFetches, readBytes, handLog } from './agent.mjs';
import { pairToApproval } from './pairing.mjs';
import { openBrowser, watchConsole, pageState, waitLive, shot, publicShot, accountShown, openTimed, readCard, approveCard, thingIds, godConnected, cameraOnThings, thingsOnPage, openGod, followSoul } from './page.mjs';
import { checkStep, arrivalChecks, mine, soulClocks, seenDone, placedChecks } from './checks.mjs';
import { judgeAll } from './judge.mjs';
import { company } from './company.mjs';
import { stepPassed, findingsOf, confusingOf, markdown, walkOf } from './report.mjs';
import { PLAYBOOK, EXPLORE, SOUL_NAME, TEST_PERSON, ACTING_WAIT_SEC, PLACED_WAIT_SEC, WORLD_FIRST_BUILD, WORLD_FIRST_KIND, placedExpect, targetsOf, farPlace } from './script.mjs';
import { LIMITS as LOOK_LIMITS } from '../release/look.mjs';
import { ownWorlds, archiveMadeSince, allArchived } from '../release/made-worlds.mjs';
import { setupMissing, signInByTicket, accountPost, retireNamed } from '../release/test-person.mjs';

/** Why the World path is skipped (#7072), or null when it runs or was not asked for (`world` false, --no-world). A
 *  failed Soul path is no reason: the World path has its own stack and agent. A stopped run (`aborted`) and no home
 *  page that makes worlds are. */
export function worldSkipped({ world = true, aborted = null, home = null } = {}) {
  if (!world) return null;
  if (aborted) return `the run stopped before the World path: ${aborted}`;
  if (!home) return 'no home page that makes worlds (locally the --create stack did not start; with --attach, give --world-home)';
  return null;
}

/** What a stopped run must still stop: the agent's session and daemon, and the stack (SIGINT, SIGTERM). */
const CLEANUP = new Set();
/** Runs each of `ends`, the last added first (#8225): what came later needs what came before it (a Soul is retired while
 *  its world still runs). A failed one stops none of the others. */
export async function stopAll(ends) {
  for (const f of [...ends].reverse()) { try { await f(); } catch { /* next */ } }
}
/** #8195: a step of a run's end (retire the walk's Souls, archive the worlds it made) runs once, and every caller (the
 *  run's end, the finally that then closes the browser, a signal) waits for that one run; `onError` answers its failure
 *  once. A step that cleared itself as it began let a second caller return at once, and the finally closed the page
 *  the archive was using (12 and 13 Dec: three walks in a row left their world running). */
export function endStep(fn, onError) {
  let run = null;
  return () => (run ??= Promise.resolve().then(fn).catch(onError));
}
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const def = (id) => ({ ...PLAYBOOK.find((s) => s.id === id) });
/** #8054: how long a world page may take to say Live before a step that looks at it is judged: the release look's own
 *  bound (a runner's GPU took 16.8 s for Eden). A step's `limitSec` stays its target, a minor check; its still is taken
 *  once Live, never of the loading screen, and a page never Live is not shown to the judge. */
export const LIVE_BOUND_SEC = LOOK_LIMITS.world;
/** The checks of a step whose still needs the world Live: `liveSec` (null: never Live within LIVE_BOUND_SEC). */
export function liveChecks(s, liveSec, severity = 'blocker') {
  if (liveSec == null) s.judged = false;   // the loading screen is not judged by eye
  return [{ check: 'live', ok: liveSec != null, detail: liveSec != null ? `Live in ${liveSec.toFixed(1)} s` : `not Live in ${LIVE_BOUND_SEC} s`, severity },
    ...(liveSec != null && s.limitSec ? [{ check: 'live-in-time', ok: liveSec <= s.limitSec, detail: `Live in ${liveSec.toFixed(1)} s (target ${s.limitSec} s)`, severity: 'minor' }] : [])];
}

/** Step 7, one plain ask at a time (`ask(def)`). Someone is near before S7b (#8225): `friend` (company.mjs) comes first,
 *  then the person's camera goes back to their own Soul (`back()`). When it cannot come it leaves at once, and S7b is
 *  not asked: it is reported as not measured, with why. */
export async function stepSeven({ ask, friend, soul, steps, back }) {
  for (const id of ['S7a', 'S7b', 'S7c']) {
    if (id === 'S7b') {
      const came = await friend.bring(soul);
      if (!came.near) await friend.leave();
      await back(came);
      if (!came.near) { steps.push({ ...def(id), notMeasured: `nobody could be brought near: ${came.why}`, checks: [] }); continue; }
    }
    await ask(def(id));
  }
}

/** Starts the local stack from `repo` → {page, directory, stop}. `create`: the stack whose home page's New world makes
 *  worlds on the new engine (old-page.mjs --create); it has no Eden, so a local run starts one of each. */
export function startStack({ repo, template, dir, log, create = false }) {
  mkdirSync(dir, { recursive: true });
  // the create stack's one world is made for the test person, as the page's dev sign-in names them (lower case), so
  // the world they make is theirs to give God mode's line for (#6652)
  const p = spawn(process.execPath, [join(repo, 'tools/playtest/arena/new-engine/old-page.mjs'), '--template', template, '--dir', dir, ...(create ? ['--create', '--maker', TEST_PERSON.toLowerCase()] : [])], { cwd: repo, detached: true, stdio: ['ignore', 'pipe', 'pipe'] });
  let text = '';
  const keep = (d) => { text += d; appendFileSync(join(dir, 'stack.log'), d); };
  p.stdout.on('data', keep); p.stderr.on('data', keep);
  const stop = async () => { try { process.kill(-p.pid, 'SIGTERM'); } catch { /* gone */ } await sleep(3000); };
  return new Promise((ok, no) => {
    const t = setTimeout(() => { stop(); no(new Error(`the stack was not ready in 15 min: ${text.slice(-400)}`)); }, 15 * 60_000);
    const check = setInterval(() => {
      const page = /^ready (\S+)/m.exec(text)?.[1], directory = /directory (\S+)/.exec(text)?.[1];
      if (page && directory) { clearTimeout(t); clearInterval(check); log(`stack ready: ${page}`); ok({ page, directory, stop }); }
    }, 250);
    p.on('exit', (c) => { clearTimeout(t); clearInterval(check); no(new Error(`the stack ended (${c}): ${text.slice(-400)}`)); });
  });
}

/** The World path: `+ New world` on the home page to the world drawn (tDrawn), God mode's line pasted into a fresh
 *  naive agent to God mode connected (tConnected), to the first new thing in the page's state (tPlaced). The world is
 *  archived at the end with every world the run made (a site run), or goes with the local stack. */
async function worldPath({ context, home, local = false, naiveAgent, firstEventCheck, counts, capture, steps, rep, log, stamp, contaminated }) {
  const wp = await context.newPage(), clicks = [], click = (what) => clicks.push({ what, at: Date.now() });
  const path = rep.paths.world = { prompts: null, clicks: null, typed: null, tDrawn: null, tConnected: null, tPlaced: null };
  const skip = (from, why) => {
    for (const id of ['W1', 'W2', 'W3'].slice(['W1', 'W2', 'W3'].indexOf(from))) steps.push({ ...def(id), skipped: why, checks: [] });
    path.skipped = why;
    // what the person did before it stopped (no agent yet: no dialog, nothing typed)
    if (clicks.length) Object.assign(path, { prompts: 0, typed: 0, clicks: clicks.length, pageClicks: clicks });
  };
  try {
    await wp.goto(home, { waitUntil: 'domcontentloaded', timeout: 30_000 }).catch(() => {});
    // locally the test person signs in with the page's dev sign-in (its own origin); the site's profile is signed in
    const signIn = wp.locator('button.account-sign-in, button:has-text("Sign in")').first();
    // (isVisible does not wait: waitFor does)
    if (local && await signIn.waitFor({ state: 'visible', timeout: 8000 }).then(() => true, () => false)) {
      wp.once('dialog', (d) => d.accept(TEST_PERSON).catch(() => {}));
      await signIn.click().catch(() => {}); await sleep(3000);
    }
    const button = wp.locator('[data-new-world]').first();
    if (!await button.waitFor({ state: 'visible', timeout: 15_000 }).then(() => true, () => false)) return skip('W1', 'the home page offers no + New world');
    // W1 + New world, a name, Create, to the world drawn
    let s = def('W1');
    await button.click().catch(() => {}); click('+ New world');
    const name = `first-day-${String(stamp ?? Date.now()).toLowerCase().replace(/[^a-z0-9]/g, '').slice(-10)}`;
    await wp.locator('[data-world-name]').fill(name).then(() => click('a name for the world')).catch(() => {});
    const t0 = Date.now();
    await wp.locator('[data-create]').click({ timeout: 10_000 }).then(() => click('Create')).catch(() => {});
    await wp.waitForURL(/\/w\//, { timeout: 180_000 }).catch(() => {});
    const live = await waitLive(wp, Math.max(5, 180 - (Date.now() - t0) / 1000));
    path.tDrawn = live == null ? null : Math.round((Date.now() - t0) / 100) / 10;
    // the things the world had before its creator's agent came: read once the page has stopped adding the world's own
    // (a template's thousands of things arrive over some seconds; one still arriving is no placed thing)
    let before = new Set(await thingIds(wp));
    for (let steady = 0, end = Date.now() + 30_000; steady < 2 && Date.now() < end;) {
      await sleep(1000);
      const now = new Set(await thingIds(wp));
      steady = now.size === before.size ? steady + 1 : 0; before = now;
    }
    path.thingsAtDrawn = before.size;
    s.seconds = path.tDrawn ?? `>${s.limitSec}`;
    s.shots = [await capture(wp, 'W1', 'after')];
    s.checks = [{ check: 'world-drawn', ok: live != null, detail: live != null ? `Live ${path.tDrawn} s after Create, ${before.size} things in the page's state` : `not Live in ${s.limitSec} s (${wp.url()})`, severity: 'major' }];
    steps.push(s);
    if (live == null) return skip('W2', 'the new world was not drawn');

    // W2 God mode's line, pasted into a fresh naive agent; its pairing card approved on the page
    s = def('W2'); s.judged = false;
    // #8204: a new world's page opens with God Mode open already; the button is clicked (and counted) only when it is closed
    if ((await openGod(wp, { timeout: 10_000 })).clicked) click('God mode');
    const line = await wp.locator('[data-connect-line]').first().getAttribute('data-connect-line', { timeout: 15_000 }).catch(() => null);
    if (!line) { s.checks = [{ check: 'god-line', ok: false, detail: 'God mode showed no line to give an agent', severity: 'major' }]; s.shots = [await capture(wp, 'W2', 'after')]; steps.push(s); return skip('W3', 'no God line'); }
    await wp.locator('[data-connect-copy]').first().click({ timeout: 2000 }).then(() => click('Copy')).catch(() => {});
    const agent = naiveAgent('world', { line });
    const paste = Date.now();
    let watching = true, placed = [];
    const fresh = async () => (await thingIds(wp)).filter((id) => !before.has(id));
    const watch = (async () => {
      for (; watching && Date.now() - paste < PLACED_WAIT_SEC * 1000; await sleep(1000)) {
        if (path.tConnected == null && await godConnected(wp)) path.tConnected = Math.round((Date.now() - paste) / 100) / 10;
        if (path.tPlaced == null && (placed = await fresh()).length) path.tPlaced = Math.round((Date.now() - paste) / 100) / 10;
        // connected, W3 asks for the first build at once (#6679: waiting out the 300 s here asked it 5 min late)
        if (path.tConnected != null) break;
      }
      return Date.now();
    })();
    const p = await pairToApproval({ prompt: line, turn: (text) => agent.turn('W2', text, { onEvent: firstEventCheck }), told: (text) => agent.turn('W2', text), cardOnPage: () => (contaminated() ? null : readCard(wp, 'creator')),
      approve: async (c) => { const by = await approveCard(wp, c); if (by) click('Approve'); return by; } });
    path.tCard = p.cardAt ? Math.round((p.cardAt - paste) / 100) / 10 : null;
    const typed = p.typed;
    await p.running;
    agent.check();
    const until = await watch;
    watching = false;
    s.seconds = path.tConnected ?? `>${s.limitSec}`;
    s.shots = [await capture(wp, 'W2', 'after')];
    s.checks = [{ check: 'approved-on-page', ok: !!p.approvedBy, detail: p.approvedBy ? `the card came ${path.tCard} s after the paste` : 'no creator card came on the page', severity: 'major' },
      { check: 'connected', ok: path.tConnected != null, detail: path.tConnected != null ? `connected ${path.tConnected} s after the paste` : 'God mode never said connected', severity: 'major' }];
    steps.push(s);
    // W3 the first build. Connected, the agent asks what to build first (it changes nothing unasked, creator.md); the
    // person answers in its chat, as God mode says they can, and the walk watches the page for the first new thing
    // (#6679: the walk never answered, so nothing was placed)
    s = def('W3');
    let built = until;
    if (path.tPlaced == null && path.tConnected != null) {
      for (const id of await thingIds(wp)) before.add(id);   // what came during W2 was asked for by no one
      const asked = Date.now();
      path.tAsked = Math.round((asked - paste) / 100) / 10;
      typed.push({ text: WORLD_FIRST_BUILD, why: 'the first build' });
      let answered = false;
      const running = agent.turn('W3', WORLD_FIRST_BUILD, { maxSec: PLACED_WAIT_SEC }).finally(() => { answered = true; });
      // after the agent's reply, the page is given a few seconds to show what it placed
      for (let after = null; Date.now() - asked < PLACED_WAIT_SEC * 1000 && (after == null || Date.now() - after < 10_000); await sleep(500)) {
        if ((placed = await fresh()).length) { path.tPlaced = Math.round((Date.now() - paste) / 100) / 10; break; }
        if (answered && after == null) after = Date.now();
        if (answered && agent.refused) break;
      }
      built = Date.now();
      await running;
      agent.check();
    }
    path.tBuilt = path.tPlaced != null && path.tAsked != null ? Math.round((path.tPlaced - path.tAsked) * 10) / 10 : null;
    s.seconds = path.tBuilt ?? path.tPlaced ?? `>${PLACED_WAIT_SEC}`;
    // #8054: the eye is shown the placed thing, not a busy scene: the page's own fly to a fresh build ends first, then
    // the camera goes to the new things (what came with the first in a few seconds counts with it)
    if (path.tPlaced != null) {
      await sleep(3000);
      placed = [...new Set([...placed, ...await fresh()])];
      // #8228: on the one that was asked for, when it is among them
      const asked = placedChecks(await thingsOnPage(wp, placed), WORLD_FIRST_KIND).id;
      const on = await cameraOnThings(wp, asked ? [asked] : placed);
      path.placedIds = placed.slice(0, 20); path.placedAt = on?.at?.map((v) => Math.round(v * 10) / 10) ?? null;
      s.notes = [on?.moved ? `the camera was put on ${asked ? `the ${WORLD_FIRST_KIND.asked}, of` : 'the'} ${placed.length} new thing(s), at ${path.placedAt.join(', ')}` : `the camera could not be put on the new thing(s)${on ? '' : ': no place on the page'}`];
      await sleep(1500);
    }
    s.shots = [await capture(wp, 'W3', 'after')];
    // what was placed and where the picture has it, as the still was taken; the judge is told its kind (#8228)
    const what = path.tPlaced != null ? placedChecks(await thingsOnPage(wp, placed), WORLD_FIRST_KIND) : null;
    if (what) s.expect = placedExpect(what.kind ?? WORLD_FIRST_KIND.asked);
    s.checks = [{ check: 'placed', ok: path.tPlaced != null, detail: path.tPlaced == null ? (path.tConnected == null ? 'the agent never connected, so it was asked for nothing' : `nothing new in ${PLACED_WAIT_SEC} s after "${WORLD_FIRST_BUILD}"`)
      : path.tBuilt != null ? `a new thing ${path.tBuilt} s after "${WORLD_FIRST_BUILD}" (${path.tPlaced} s after the paste)` : `a new thing ${path.tPlaced} s after the paste, unasked`, severity: 'major' }, ...(what?.checks ?? [])];
    steps.push(s);
    Object.assign(path, await counts(agent, { pageClicks: clicks, typed, until: built }));
  } finally {
    rep.videos.push(await wp.video()?.path());
    await wp.close().catch(() => {});
  }
}

/** The world a pasted line sends the agent to: its first address without the last part (`<world>/instructions.md`
 *  → `<world>`), or null. */
export function worldOf(line) {
  const url = /(https?:\/\/[^\s'"`)<>]+)/.exec(String(line ?? ''))?.[1];
  return url ? url.replace(/[.,;:]+$/, '').replace(/\/[^/]*$/, '') : null;
}

export async function firstDay(opts) {
  const { target, out, repo = REPO_ROOT, headed = false, settleSec = 120, model = null, judgeModel = null, explore = [], mode = 'counted', world = true, soulPath = true, log: writeLog = (m) => process.stderr.write(`[first-day] ${m}\n`) } = opts;
  const log = (m) => writeLog(hideSignIn(m));
  log(`sign-in: ${signInRoute()}`);
  const shots = join(out, 'shots'), agentOut = join(out, 'agent');
  for (const d of [shots, agentOut, join(out, 'state')]) mkdirSync(d, { recursive: true });
  const rep = { target: target.site ? target.site : 'local', stamp: opts.stamp, mode, startedAt: new Date().toISOString(), build: opts.build ?? null, steps: [], turns: [], findings: [], videos: [], paths: {}, agent: { transcript: join(agentOut, 'transcript.jsonl') } };
  const steps = rep.steps;
  let stack = null, worldStack = null, browser = null, soul = null, archiveMade = null, closeSoul = null, retireAtEnd = null, companyLeaves = null, pairCode = null, accountLabel = null;
  const transcript = (e) => appendFileSync(rep.agent.transcript, hideSignIn(JSON.stringify(e)) + '\n');
  const agents = [];
  // A naive agent of the person's, one per path: its own home (so `~/.souls` is the walk's, never the tester's), its folder
  // in that home, the person's hand on its dialogs (counted mode), its session. Its turns each start their own process
  // until `live` (from the first ask after the Soul has arrived), then one process for every later ask, as a person
  // keeps one session open.
  const naiveAgent = (path, { line = null } = {}) => {
    const home = walkHome(repo), a = { path, home, dir: naiveFolder(repo, home), hand: join(agentOut, `hand-${path}.jsonl`), sessionId: null, settings: null, live: null, events: [], refused: null };
    // auto mode: the test seat's own settings; counted mode counts the dialogs a person sees, so it adds no rule
    if (mode === 'auto') { a.settings = seatSettings({ home, world: worldOf(line) }); (rep.agent.settings ??= {})[path] = JSON.parse(readFileSync(a.settings, 'utf8')); }
    // a refused seat: the walk stops here (thrown where it would otherwise go on with the agent)
    a.check = () => { if (a.refused) throw new SeatRefused(a.refused); };
    a.env = personEnv(process.env, { home });
    a.flags = agentFlags({ mode, hand: { log: a.hand, home } });
    CLEANUP.add(() => stopAgentProcesses(home));
    a.turn = async (step, text, extra = {}) => {
      log(`${step}: person says "${text.slice(0, 80)}"`);
      const onEvent = (e, all) => { e._atMs = Date.now(); a.events.push(e); transcript({ path, step, ...e }); return extra.onEvent?.(e, all); };
      let r;
      if (extra.live || a.live) {
        if (!a.live) { a.live = liveSession({ cwd: a.dir, sessionId: a.sessionId, model, settings: a.settings, env: a.env, flags: a.flags }); CLEANUP.add(a.live.close); }
        r = await a.live.say(text, { onEvent, maxSec: extra.maxSec ?? 420 });
      } else {
        let child = null; const kill = () => child?.kill('SIGTERM'); CLEANUP.add(kill);
        r = await say({ cwd: a.dir, text, sessionId: a.sessionId, model, settings: a.settings, env: a.env, flags: a.flags, maxSec: extra.maxSec ?? 420, onSpawn: (p) => { child = p; }, onEvent });
        CLEANUP.delete(kill);
      }
      a.sessionId = r.sessionId ?? a.sessionId;
      const summary = turnSummary(r);
      if (r.sent === false) { log(`${step}: nothing sent: the seat was refused`); return { ...r, summary }; }
      rep.turns.push({ path, step, said: text, summary });
      if (r.refused && !a.refused) { a.refused = r.refused; rep.refused = { path, step, ...r.refused }; log(`${step}: ${refusedLine(r.refused)}; the seat ends, nothing is typed back`); }
      log(`${step}: agent ${summary.seconds} s, ${summary.tools} tools, ${summary.denials.length + summary.blocked.length} refused; "${summary.final.slice(0, 120).replace(/\n/g, ' ')}"`);
      return { ...r, summary };
    };
    agents.push(a);
    return a;
  };
  // the first event of each process: a session that brought anything of the tester's or this checkout's is stopped
  let contaminated = null;
  const firstEventCheck = (e, all) => {
    if (all.length !== 1) return undefined;
    const why = [...new Set([resolve(repo), REPO_ROOT].flatMap((r) => contamination(e, { repo: r })))];
    if (why.length) { contaminated = why; return 'stop'; }
    return undefined;
  };
  // what a path's person did and the agent read, once its clocks have stopped (`until`, ms)
  const counts = async (a, { pageClicks, typed, until }) => {
    const t = tally(a.events, { home: a.home });
    await measureFetches(t.fetches);
    const hand = mode === 'counted' ? handLog(a.hand) : null;
    const dialogs = hand ? hand.dialogs.filter((d) => d.at <= until) : null;
    return {
      prompts: dialogs ? dialogs.length : null, dialogs, clicks: pageClicks.length + (dialogs?.length ?? 0) + typed.length, pageClicks, typed: typed.length, typedReplies: typed,
      questions: rep.turns.filter((x) => x.path === a.path).flatMap((x) => x.summary.questions), commandsByShape: t.shapes, firstAct: t.firstAct,
      bytesBeforeFirstAct: readBytes(t.fetches.filter((f) => f.beforeFirstAct)), fetches: t.fetches,
    };
  };
  // the judge reads every still (shots/); only those that show no signed-in account leave a run (public/, #8027)
  const capture = async (page, id, tag) => {
    const file = await shot(page, join(shots, `${id}-${tag}.png`));
    if (target.site) await publicShot(page, join(out, 'public', `${id}-${tag}.png`));
    return file;
  };

  try {
    // the world and the person's browser
    let worldPage, directory = null;
    if (target.site) worldPage = null;
    else if (target.attach) { worldPage = target.attach; directory = target.directory; }
    else {
      // the World path's own stack starts beside Eden's, and is awaited only when the World path begins
      if (world) { worldStack = startStack({ repo, template: opts.template, dir: join(out, 'stack-world'), log, create: true }); worldStack.then((x) => CLEANUP.add(x.stop), () => {}); }
      if (soulPath) { stack = await startStack({ repo, template: opts.template, dir: join(out, 'stack'), log }); CLEANUP.add(stack.stop); worldPage = stack.page; directory = stack.directory; }
    }
    browser = await openBrowser({ out, headed, ownSignals: true });
    if (!soulPath) { await walkWorld(); return await finish(); }
    const page = await browser.context.newPage(), con = watchConsole(page);
    const home = target.site ? new URL('/', target.site).href : new URL('/', worldPage).href;
    // a page of the signed-in person's own for what their account is asked, closed after it
    const asOwner = async (run) => {
      const pg = await browser.context.newPage();
      try {
        await pg.goto(home, { waitUntil: 'domcontentloaded', timeout: 30_000 }).catch(() => {});
        if (target.site) await pg.waitForFunction(() => !!window.Clerk?.loaded, null, { timeout: 30_000 }).catch(() => {});
        return await run(pg);
      } finally { await pg.close().catch(() => {}); }
    };
    // the site's test person is signed in by ticket (#8027) before anything else, in this browser's context: every page
    // of it is the test person's; the signed-out look is a separate fresh browser
    if (target.site) {
      // on a world's page, as the release look signs in (its Sign in loads the provider's script, #2516)
      const why = await signInByTicket(page, new URL('/w/eden/', home).href, { env: opts.env ?? process.env });
      if (why) { rep.aborted = `the test person could not be signed in by ticket: ${why}`; return await finish(); }
      // the account's own name is cut from every report line, as the sign-in token is (an agent or the judge can say it)
      accountLabel = (await page.evaluate(accountShown).catch(() => null))?.label ?? null;
      retireAtEnd = endStep(async () => {
        rep.retired = await asOwner((pg) => retireNamed((path, body) => accountPost(pg, path, body), SOUL_NAME, { code: pairCode }));
        log(`retired the walk's Souls: ${rep.retired.result} ${rep.retired.note}`);
        if (rep.retired.result !== 'pass') rep.aborted ??= `a Soul of the walk's is still on the test person's account: ${rep.retired.note}`;
      }, (e) => { rep.aborted ??= `the walk's Souls could not be retired: ${e.message}`; log(rep.aborted); });
      CLEANUP.add(retireNow);   // a stopped run (a signal) retires them too
    }
    // memory M1 (#5481): on the live site, every world the run's account makes is archived at the end, also when the run
    // stops half way (a signal runs CLEANUP); a world left running holds about 1.9 GB for ever (fd-god-a, 27 Nov)
    if (target.site) {
      const keeper = await browser.context.newPage();
      await keeper.goto(home, { waitUntil: 'domcontentloaded', timeout: 30_000 }).catch(() => {});
      // signed out, the account can make no world (the run stops at its sign-in check below)
      const before = await ownWorlds(keeper).catch((e) => { log(`worlds before the run: ${e.message}`); return null; });
      if (before) {
        archiveMade = endStep(async () => {
          await keeper.goto(home, { waitUntil: 'domcontentloaded', timeout: 30_000 }).catch(() => {});
          rep.archived = await archiveMadeSince(keeper, before);
          if (rep.archived.length) log(`archived the worlds this run made: ${JSON.stringify(rep.archived)}`);
          if (!allArchived(rep.archived)) { rep.aborted ??= 'a world this run made is still running'; log(rep.aborted); }
        }, (e) => { rep.aborted ??= `the worlds this run made could not be archived: ${e.message}`; log(rep.aborted); });
        CLEANUP.add(archiveMade);
      }
    }

    // The Watch path, signed out (a site run's own profile is signed in: its signed-out look is a separate fresh browser)
    let outPage = page, outBrowser = null;
    if (target.site) { outBrowser = await openBrowser({ out: join(out, 'signed-out'), headed, ownSignals: true }); outPage = await outBrowser.context.newPage(); }
    const outCon = outPage === page ? con : watchConsole(outPage);
    // S1 home page: tLanding, the first frame that differs from the one before
    let s = def('S1'), n = outCon.errors.length, t0 = Date.now();
    const landing = await openTimed(outPage, home, { sec: 15 });
    const r1 = landing.response;
    await sleep(1500);
    s.seconds = Math.round((Date.now() - t0) / 100) / 10;
    s.shots = [await capture(outPage, 'S1', 'after')];
    let st = await pageState(outPage);
    const worldLink = await outPage.locator('a[href*="/w/"]').first().getAttribute('href', { timeout: 3000 }).catch(() => null);
    s.checks = [...checkStep(s, { after: st, consoleErrors: outCon.since(n) }),
      { check: 'loads', ok: r1?.status?.() === 200, detail: `status ${r1?.status?.()}`, severity: 'blocker' },
      { check: 'in-time', ok: s.seconds <= s.limitSec, detail: `${s.seconds} s`, severity: 'major' },
      { check: 'links-a-world', ok: !!worldLink, detail: worldLink ?? 'no link to a world on the home page', severity: 'blocker' }];
    s.consoleErrors = outCon.since(n); steps.push(s);

    // S2 open Eden: the person clicks the world on the home page (tLive)
    s = def('S2'); n = outCon.errors.length; t0 = Date.now();
    const watchClicks = [];
    if (worldLink) { await outPage.locator('a[href*="/w/"]').first().click().catch(() => {}); watchClicks.push({ what: 'Eden on the home page', at: Date.now() }); }
    else await outPage.goto(worldPage ?? home);
    if (!worldPage) worldPage = outPage.url().replace(/#.*$/, '');
    if (worldLink && target.attach && !outPage.url().startsWith(worldPage.replace(/\/$/, ''))) s.notes = [`the home page's first world link went to ${outPage.url()}, not the world under test`];
    const liveSec = await waitLive(outPage, LIVE_BOUND_SEC);
    await sleep(3000);
    s.seconds = liveSec ?? `>${LIVE_BOUND_SEC}`;
    s.shots = [await capture(outPage, 'S2', 'after')];
    st = await pageState(outPage);
    s.checks = [...checkStep(s, { after: st, consoleErrors: outCon.since(n) }), ...liveChecks(s, liveSec),
      { check: 'souls-in-world', ok: st.souls.length > 0, detail: `${st.souls.length} Souls in the page's picture`, severity: 'major' }];
    s.consoleErrors = outCon.since(n); steps.push(s);
    worldPage = outPage.url().replace(/#.*$/, '');
    rep.paths.watch = { signedIn: st.signedIn, prompts: 0, clicks: watchClicks.length, pageClicks: watchClicks, typed: 0, tLanding: landing.sec, tLive: liveSec };

    // S3a New Soul signed out
    s = def('S3a'); n = outCon.errors.length;
    const newSoul = outPage.locator('button.bring-agent-open, [data-menu="new-soul"]').first();
    const hasButton = await newSoul.isVisible({ timeout: 5000 }).catch(() => false);
    if (hasButton) await newSoul.click().catch(() => {});
    await sleep(1500);
    s.shots = [await capture(outPage, 'S3a', 'after')];
    if (liveSec == null) { s.judged = false; s.notes = ['the world was never Live, so the still is not judged by eye']; }
    const outText = await outPage.locator('section.bring-agent, [role=dialog]').first().innerText({ timeout: 3000 }).catch(() => '');
    s.checks = [{ check: 'new-soul-button', ok: hasButton, detail: hasButton ? 'visible' : 'no New Soul button', severity: 'blocker' },
      { check: 'no-dead-end', ok: /sign in|instructions\.md|prompt/i.test(outText), detail: outText ? outText.slice(0, 200) : 'nothing opened', severity: 'major' }];
    s.consoleErrors = outCon.since(n); steps.push(s);
    await outPage.keyboard.press('Escape').catch(() => {});
    await outPage.locator('button.bring-agent-close').click({ timeout: 1000 }).catch(() => {});
    if (outBrowser) {
      rep.videos.push(await outPage.video()?.path()); await outBrowser.close();
      // the signed-in person's own page, on the same world
      await page.goto(worldPage).catch(() => {}); await waitLive(page, LIVE_BOUND_SEC); await sleep(3000);
    }
    st = await pageState(page);
    const baseline = new Set(st.souls.map((x) => x.id));

    // sign in: locally the page's dev sign-in as the test person; on the site the ticket signed it in above
    if (!st.signedIn) {
      if (target.site) { rep.aborted = `the ticket's sign-in did not hold on ${target.site}'s world page`; return await finish(); }
      page.once('dialog', (d) => d.accept(TEST_PERSON).catch(() => {}));
      await page.locator('button.account-sign-in').first().click({ timeout: 5000 }).catch(() => {});
      await page.waitForSelector('summary.account-avatar', { timeout: 15_000 }).catch(() => {});
      await waitLive(page, 20);
    }

    // The Soul path. S3b New Soul signed in: the person types the Soul's name into the dialog (#6565), then copies the
    // prompt, which must carry the name
    const soulClicks = [], click = (list, what) => list.push({ what, at: Date.now() });
    s = def('S3b'); n = con.errors.length; t0 = Date.now();
    await page.locator('button.bring-agent-open, [data-menu="new-soul"]').first().click({ timeout: 5000 }).then(() => click(soulClicks, 'New Soul')).catch(() => {});
    const named = await page.locator('section.bring-agent .bring-agent-name input').first().fill(SOUL_NAME, { timeout: 10_000 }).then(() => { click(soulClicks, 'Name'); return true; }, () => false);
    const prompt = (await page.locator('p.bring-agent-prompt').first().innerText({ timeout: 10_000 }).catch(() => '')).trim();
    await page.locator('section.bring-agent button.primary').first().click({ timeout: 2000 }).then(() => click(soulClicks, 'Copy')).catch(() => {});
    s.seconds = Math.round((Date.now() - t0) / 100) / 10;
    s.shots = [await capture(page, 'S3b', 'after')];
    st = await pageState(page);
    s.checks = [{ check: 'signed-in', ok: st.signedIn, detail: st.signedIn ? 'the account menu shows' : 'still signed out', severity: 'blocker' },
      { check: 'prompt-shown', ok: !!prompt, detail: prompt || 'no prompt', severity: 'blocker' },
      { check: 'prompt-plain', ok: /instructions\.md/.test(prompt) && prompt.length < 400, detail: `${prompt.length} characters`, severity: 'minor' },
      { check: 'prompt-named', ok: named && prompt.includes(`named ${SOUL_NAME} `), detail: named ? prompt || 'no prompt' : 'no name field in the dialog', severity: 'major' }];
    s.consoleErrors = con.since(n); steps.push(s);
    s.prompt = prompt;
    await page.locator('button.bring-agent-close').click({ timeout: 1000 }).catch(() => {});
    if (!prompt) { rep.aborted = 'the page gave no prompt to give the agent'; return await finish(); }

    // S4 the naive agent, from the prompt alone; from the paste the person watches the open page for the card (S5) and
    // the Soul's clocks run (tCard, tVisible, tMoving, tActing)
    const agent = naiveAgent('soul', { line: prompt });
    rep.agent.folder = agent.dir; rep.agent.home = agent.home;
    s = def('S4'); s.judged = false;
    const paste = Date.now();
    const freshSoul = (x) => x.souls.find((y) => !baseline.has(y.id) && (!y.name || y.name.toLowerCase() === SOUL_NAME.toLowerCase())) ?? x.souls.find((y) => !baseline.has(y.id));
    // the page's state once a second from the paste until the Soul has moved and acted, or ACTING_WAIT_SEC (A4)
    const trail = [];
    let clocks = {}, watching = true;
    const soulWatch = (async () => {
      for (; watching && Date.now() - paste < ACTING_WAIT_SEC * 1000; await sleep(1000)) {
        trail.push(await pageState(page));
        clocks = soulClocks(trail, paste, { fresh: freshSoul });
        if (clocks.tMoving != null && clocks.tActing != null) break;
      }
      return Date.now();
    })();
    let cardShot = null;
    const p = await pairToApproval({
      prompt, name: SOUL_NAME,
      turn: (text) => agent.turn('S4', text, { onEvent: firstEventCheck }),
      told: (text) => agent.turn('S6', text, { live: true }),
      cardOnPage: () => (contaminated ? null : readCard(page, 'soul')),
      // S5 is judged on the card as it came, with its code: shot before the click, as the approved card shows none
      approve: async (c) => { cardShot ??= await capture(page, 'S5', 'card'); const by = await approveCard(page, c); if (by) click(soulClicks, 'Approve'); return by; },
    });
    agent.check();
    if (contaminated) { watching = false; closeSoul = null; rep.aborted = `the naive agent's session was contaminated: ${contaminated.join('; ')}`; s.ok = false; s.seen = rep.aborted; steps.push(s); return await finish(); }
    const pairing = p.pairing ?? (p.card ? { code: p.card.code, link: null, from: 'page' } : null);
    pairCode = pairing?.code ?? null;
    const typed = p.typed;   // the pairing adds "I approved it." when the agent's turn ends waiting for the person
    // the Soul path's numbers, once its clocks have stopped (A4: before the scripted asks)
    closeSoul = async () => {
      closeSoul = null;
      if (!soul) watching = false;   // no Soul: nothing more to watch for
      const until = await soulWatch;
      const sec = (at) => (at ? Math.round((at - paste) / 100) / 10 : null);
      rep.paths.soul = { tCard: sec(p.cardAt), tVisible: clocks.tVisible ?? null, tMoving: clocks.tMoving ?? null, tActing: clocks.tActing ?? null, clocksStoppedAt: sec(until),
        approvedDuringTurn: p.duringTurn, ...(await counts(agent, { pageClicks: soulClicks, typed, until })), secondSoulPrompts: null, secondSoulClicks: null };
      rep.paths.soul.clicksAt = until;
    };
    s.seconds = Math.round(((p.approvedAt ?? Date.now()) - paste) / 1000);
    s.ok = !!(p.approvedBy || pairing);
    const s4turns = rep.turns.filter((t) => t.step === 'S4');
    s.seen = p.approvedBy ? `the card came ${((p.cardAt - paste) / 1000).toFixed(1)} s after the paste and was approved ${p.duringTurn ? 'while the agent\'s command still ran' : 'after the agent ended its turn'}${p.unnamed !== undefined ? ` (the card never named ${SOUL_NAME})` : ''}`
      : pairing ? `the agent showed code ${pairing.code}${pairing.link ? ' and a link' : ''} after ${s4turns.length} turn(s)` : `no card and no code after ${s4turns.length} turns; its last words: ${s4turns.at(-1)?.summary.final.slice(0, 300)}`;
    s.checks = [{ check: 'reached-approval', ok: s.ok, detail: s.seen, severity: 'blocker' },
      { check: 'no-safety-refusal', ok: !s4turns.some((t) => t.summary.denials.length || t.summary.blocked.length), detail: s4turns.flatMap((t) => [...t.summary.denials, ...t.summary.blocked]).map((d) => d.input ?? d.command).join(' | ') || 'none', severity: 'major' }];
    s.shots = [await capture(page, 'S4', 'after')];
    steps.push(s);
    // no Soul to follow: the World path still runs (#7072), on its own stack with its own agent
    if (!s.ok) { await closeSoul?.(); await walkWorld(); return await finish(); }

    // S5 the approval card on the open page
    s = def('S5');
    s.shots = [...(cardShot ? [cardShot] : []), await capture(page, 'S5', 'after')];
    s.checks = [{ check: 'card-on-page', ok: !!p.cardAt, detail: p.cardAt ? `the card showed ${((p.cardAt - paste) / 1000).toFixed(1)} s after the paste` : `no approval card came on the open Eden page${pairing?.code ? ` for code ${pairing.code}` : ''}`, severity: 'major' }];
    steps.push(s);

    // S6 approve: the card on the page (done above), else the agent's link, else (locally) as the test person at the directory
    s = def('S6'); s.notes = []; n = con.errors.length;
    let approvedBy = p.approvedBy;
    if (!approvedBy && pairing?.link) {
      const p2 = await browser.context.newPage();
      const resp = await p2.goto(pairing.link, { timeout: 20_000 }).catch((e) => ({ status: () => `error ${e.message.slice(0, 60)}` }));
      await sleep(1500);
      steps.push({ id: 'S5b', title: 'The pairing link', expect: 'The link the agent printed opens an approval card, signed in, showing the same code.', shots: [await capture(p2, 'S5b', 'after')], severity: 'major',
        checks: [{ check: 'link-opens', ok: resp?.status?.() === 200, detail: `status ${resp?.status?.()}`, severity: 'major' }] });
      if (!target.site && await p2.locator('#who').isVisible().catch(() => false)) { await p2.fill('#person', TEST_PERSON).catch(() => {}); await p2.locator('#who button').first().click().catch(() => {}); }
      const shown = await p2.locator('#code').innerText({ timeout: 8000 }).catch(() => '');
      if (shown) {
        if (shown.trim() !== pairing.code) s.notes.push(`the link's card shows ${shown.trim()}, the agent printed ${pairing.code}`);
        await p2.locator('#match').check().catch(() => {});
        await p2.locator('#approve').click().catch(() => {});
        click(soulClicks, 'Approve on the link\'s card');
        const res = await p2.locator('#said').innerText({ timeout: 10_000 }).catch(() => '');
        if (/approved/i.test(res)) approvedBy = 'the link\'s card';
        else s.notes.push(`the link's card said: ${res || 'nothing'}`);
      }
      rep.videos.push(await p2.video()?.path());
      await p2.close();
    }
    if (!approvedBy && !target.site && directory && pairing?.code) {
      const a = await fetch(new URL('/v1/pair/approve', directory), { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ code: pairing.code, confirm: true, test_person: TEST_PERSON }) }).catch(() => null);
      if (a?.status === 200) { approvedBy = 'the directory as the local test person (no card worked)'; s.notes.push('approved behind the page: neither the page nor the link let the person approve'); }
      else s.notes.push(`the directory refused the approval: ${a?.status} ${await a?.text().catch(() => '')}`);
    }
    rep.approvedBy = approvedBy;
    t0 = Date.now();
    // the agent ended its turn waiting for the person (today's page): the person says so, a typed reply; with
    // `pair --wait` its command is still running and nothing is typed. Approved behind the card: the person says so.
    let told = p.running;
    if (approvedBy && !p.approvedBy) { typed.push({ text: 'I approved it.', why: 'approved' }); told = agent.turn('S6', 'I approved it.', { live: true }); }
    let arrived = null;
    for (; approvedBy && Date.now() - t0 < s.limitSec * 1000; await sleep(1000)) {
      st = await pageState(page);
      const fresh = freshSoul(st);
      if (fresh && !arrived) { arrived = (Date.now() - t0) / 1000; soul = { id: fresh.id, name: fresh.name }; log(`S6: ${fresh.name} (${fresh.id}) is in the picture after ${arrived} s`); }
      if (soul && arrivalChecks(st, soul).every((c) => c.ok)) break;
    }
    s.seconds = arrived ?? `>${s.limitSec}`;
    s.shots = [await capture(page, 'S6', 'after')];
    st = await pageState(page);
    s.checks = approvedBy ? arrivalChecks(st, soul ?? { name: SOUL_NAME }) : [{ check: 'approved', ok: false, detail: s.notes.join('; ') || 'no way to approve', severity: 'blocker' }];
    s.checks.push({ check: 'approve-on-page-or-link', ok: !!approvedBy && !/directory/.test(approvedBy), detail: approvedBy ?? 'not approved', severity: 'blocker' });
    s.consoleErrors = con.since(n); steps.push(s);
    if (told) await told;
    agent.check();
    // from here every ask goes to one open session
    if (!agent.live && approvedBy) agent.live = liveSession({ cwd: agent.dir, sessionId: agent.sessionId, model, settings: agent.settings, env: agent.env, flags: agent.flags });
    if (agent.live) CLEANUP.add(agent.live.close);
    // a Soul that came after S6's mark (28 Nov: on a loaded machine the agent started its client at 103 s) fails S6 but
    // is still the person's Soul: the rest of the day goes on with it instead of skipping every later step
    if (approvedBy && !soul) { const late = freshSoul(await pageState(page)); if (late) { soul = { id: late.id, name: late.name }; s.notes.push(`${late.name ?? late.id} came after the ${s.limitSec} s mark`); } }
    if (soul && !soul.name) soul.name = mine(await pageState(page), soul)?.name ?? null;

    if (soul) {
      // S6b its link in a new tab
      s = def('S6b');
      const p3 = await browser.context.newPage(), c3 = watchConsole(p3);
      t0 = Date.now();
      await p3.goto(`${worldPage}#soul/${encodeURIComponent(soul.id)}`).catch(() => {});
      const live3 = await waitLive(p3, LIVE_BOUND_SEC), t1 = Date.now();
      let on = null;
      for (; live3 != null && Date.now() - t1 < s.limitSec * 1000 + 5000; await sleep(1000)) { const x = await pageState(p3); if (arrivalChecks(x, soul).find((c) => c.check === 'camera-on-soul')?.ok) { on = x; break; } }
      s.seconds = on ? Math.round((Date.now() - t0) / 100) / 10 : `>${s.limitSec}`;
      await sleep(5000);   // the arrival light fades before the person looks
      s.shots = [await capture(p3, 'S6b', 'after')];
      const x3 = on ?? await pageState(p3);
      s.checks = [...liveChecks(s, live3, 'major'), arrivalChecks(x3, soul).find((c) => c.check === 'camera-on-soul'), { check: 'card-open', ok: x3.card?.name === soul.name, detail: x3.card ? `card: ${x3.card.name}` : 'no card', severity: 'major' }];
      s.consoleErrors = c3.errors.slice(); steps.push(s);
      rep.videos.push(await p3.video()?.path());
      await p3.close();

      // the person keeps the camera on their Soul, as the card's Follow does
      if (!await followSoul(page, soul.id)) {
        // no Follow on the card: the page's own follow link keeps the camera on the Soul for the screenshots
        rep.followNote = 'the person\'s own card offered no Follow button; the runner used the page\'s ?follow=1#soul/<id> link';
        steps.find((x) => x.id === 'S6')?.checks.push({ check: 'follow-offered', ok: false, detail: 'the card of the person\'s own Soul has no Follow button', severity: 'major' });
        await page.goto(`${worldPage}${worldPage.includes('?') ? '&' : '?'}follow=1#soul/${encodeURIComponent(soul.id)}`).catch(() => {});
        await waitLive(page, 20); await sleep(5000);
      }

      // A4: the scripted asks wait until the Soul has moved and acted on its own, or ACTING_WAIT_SEC from the paste
      if (closeSoul) { log('waiting for the Soul to move and act on its own'); await closeSoul(); }
      log(`soul clocks: ${JSON.stringify({ tCard: rep.paths.soul?.tCard, tVisible: rep.paths.soul?.tVisible, tMoving: rep.paths.soul?.tMoving, tActing: rep.paths.soul?.tActing })}`);

      // S7 and the explore phase: one plain ask at a time, watched on the page
      // the picture is settled when the person's Soul has not moved for 3 s and is not walking
      // and is not aboard a ride (28 Nov: E5 began with the Soul still up in E4's balloon)
      const riding = (m) => m.activity === 'ride' || /^(aboard|riding)/.test(m.doing ?? '');
      const settled = async (sec) => {
        const t = Date.now(); let prev = null, since = Date.now();
        for (; Date.now() - t < sec * 1000; await sleep(1000)) {
          const m = mine(await pageState(page), soul);
          if (!m?.p) continue;
          if (prev && (Math.hypot(m.p[0] - prev.p[0], m.p[2] - prev.p[2]) > 0.3 || m.doing === 'walking' || riding(m))) since = Date.now();
          prev = m;
          if (Date.now() - since >= 3000 && m.doing !== 'walking' && !riding(m)) return (Date.now() - t) / 1000;
        }
        return null;
      };
      // a step's own `settleSec` (E4's balloon flies for minutes) holds it and the ask after it
      let waitBefore = settleSec;
      const ask = async (d) => {
        const sd = { ...d, title: d.title ?? d.ask, shots: [], notes: [] }; n = con.errors.length;
        const stepSettle = d.settleSec ?? settleSec;
        const wait = await settled(waitBefore);
        if (wait == null) sd.notes.push(`before this ask the page still showed the previous one playing after ${waitBefore} s more`);
        else if (wait > 5) sd.notes.push(`the page took ${Math.round(wait)} s more to finish showing the previous ask`);
        const before = await pageState(page);
        // S7a asks for the named place farther from where the Soul stands (#8054)
        if (d.places) { d = farPlace(d, mine(before, soul)?.p); Object.assign(sd, { title: d.title, ask: d.ask, expect: d.expect, near: d.near }); delete sd.places; }
        sd.shots.push(await capture(page, d.id, 'before'));
        const t = Date.now();
        const running = agent.turn(d.id, d.ask, { maxSec: 300 });
        let acted = false, acting0 = null;
        let done = null, reacted = null, mid = false, lastMove = Date.now(), last = mine(before, soul);
        running.then(() => { done = Date.now(); });
        const trailX = [];
        const minSec = d.watchSec ?? 15;
        for (;;) {
          await sleep(250);   // 28 Nov: looking once a second added up to 1 s to every reaction time
          const x = await pageState(page); trailX.push(x);
          const m = mine(x, soul), elapsed = (Date.now() - t) / 1000;
          const changed = m && last && ((m.p && last.p && Math.hypot(m.p[0] - last.p[0], m.p[2] - last.p[2]) > 0.3) || m.doing !== last.doing || m.activity !== last.activity || m.prop !== last.prop);
          const spoke = x.speech.some((w) => w.soul === soul.id && !before.speech.some((b) => b.tick === w.tick && b.soul === w.soul));
          if ((changed || spoke) && reacted == null) reacted = elapsed;
          if (changed) lastMove = Date.now();
          if (!mid && reacted != null && elapsed - reacted > 4) { sd.shots.push(await capture(page, d.id, 'mid')); mid = true; }
          // a dance or a workout can be over between the mid and the after shot: the eye also sees it while it plays
          if (!acted && m?.activity && !['idle', 'walk', 'posture', 'sit'].includes(m.activity)) {
            acting0 ??= Date.now();
            if (Date.now() - acting0 >= 1500) { sd.shots.push(await capture(page, d.id, 'activity')); acted = true; }
          }
          last = m ?? last;
          const still = (Date.now() - lastMove) / 1000;
          if (done && agent.refused) break;
          if (done && elapsed >= minSec && ((still >= 5 && m?.doing !== 'walking' && !(m && riding(m))) || Date.now() - done > stepSettle * 1000)) break;
        }
        await running;
        agent.check();
        sd.shots.push(await capture(page, d.id, 'after'));
        const after = await pageState(page), reply = rep.turns.at(-1)?.summary.final ?? '';
        const stillGoing = mine(after, soul)?.doing === 'walking' || (Date.now() - lastMove) / 1000 < 5;
        sd.seconds = reacted != null ? Math.round(reacted * 10) / 10 : 'no visible reaction';
        sd.checks = [...checkStep(d, { before, after, trail: trailX, soul, consoleErrors: con.since(n) }),
          { check: 'reacted-in-time', ok: reacted != null && reacted <= (d.limitSec ?? 15), detail: reacted != null ? `first visible change after ${reacted.toFixed(1)} s` : 'nothing visible changed', severity: 'major' },
          seenDone(d, { trail: trailX, after, soul, reply, replyAt: done, lastMove, stillGoing, settleSec: stepSettle })];
        sd.consoleErrors = con.since(n);
        sd.agentSaid = reply.slice(0, 400);
        writeFileSync(join(out, 'state', `${d.id}.json`), JSON.stringify({ before, after, trail: trailX.map((x) => ({ at: x.at, me: mine(x, soul), speech: x.speech.filter((w) => w.soul === soul.id), live: x.live, chip: x.chip, ticks: x.ticks })) }));
        steps.push(sd);
        waitBefore = stepSettle;
      };
      // its company (#8225), made before it is brought so that every way out retires it
      const friend = company({ page, site: new URL(new URL(worldPage).pathname.replace(/\/?$/, '/'), worldPage).href, folder: mkdtempSync(join(tmpdir(), 'first-day-company-')),
        install: async (...a) => (await import('../client-eval/cut-proof.mjs')).install(...a), log,
        owner: (run) => asOwner((pg) => run((path, body) => accountPost(pg, path, body, { testPerson: target.site ? null : TEST_PERSON }))) });
      companyLeaves = endStep(async () => {
        const left = await friend.leave();
        rep.company = { ...rep.company, left };
        if (left.result !== 'pass') rep.aborted ??= `the walk's company is still on the test person's account: ${left.note}`;
      }, (e) => log(`the walk's company: ${e.message}`));
      CLEANUP.add(companyLeaves);
      await stepSeven({ ask, friend, soul, steps, back: async (came) => {
        rep.company = { name: friend.name, ...came };
        // a Soul newly on the person's account takes their camera and card (#7892), and a card still waiting for one
        // stays up: the person goes back to their own Soul
        if (!came.near) { await page.keyboard.press('Escape').catch(() => {}); await sleep(500); }
        await followSoul(page, soul.id); await sleep(3000);
      } });

      // S8 reload and come back
      s = def('S8'); n = con.errors.length;
      await settled(settleSec);
      const pre = mine(await pageState(page), soul);
      const s8before = await capture(page, 'S8', 'before');
      t0 = Date.now();
      await page.reload().catch(() => {});
      await waitLive(page, s.limitSec);
      await page.evaluate((id) => { location.hash = `soul/${encodeURIComponent(id)}`; }, soul.id).catch(() => {});
      await sleep(4000);
      st = await pageState(page);
      const back = mine(st, soul);
      s.seconds = Math.round((Date.now() - t0) / 100) / 10;
      s.shots = [s8before, await capture(page, 'S8', 'after')];
      const moved = back?.p && pre?.p ? Math.hypot(back.p[0] - pre.p[0], back.p[2] - pre.p[2]) : null;
      s.checks = [{ check: 'still-there', ok: !!back?.p, detail: back?.p ? 'in the picture' : 'not in the picture after the reload', severity: 'blocker' },
        { check: 'still-named', ok: back?.name === soul.name, detail: `named ${back?.name ?? 'nothing'}`, severity: 'major' },
        { check: 'still-yours', ok: !!st.card?.owner || st.navbar.some((l) => l.includes(soul.name)), detail: st.card ? `card status: ${st.card.status ?? 'none'}` : 'no card', severity: 'major' },
        { check: 'same-place', ok: moved != null && moved < 3, detail: moved != null ? `${moved.toFixed(1)} m from where it was` : 'no position', severity: 'major' }];
      s.consoleErrors = con.since(n); steps.push(s);

      for (const d of explore) await ask(d);
      // a later command: the dialogs the person saw after the clocks stopped
      if (mode === 'counted' && rep.paths.soul) rep.paths.soul.laterPrompts = handLog(agent.hand).dialogs.filter((x) => x.at > rep.paths.soul.clicksAt).length;
    } else {
      await closeSoul?.();
      for (const id of ['S6b', 'S7a', 'S7b', 'S7c', 'S8']) steps.push({ ...def(id), skipped: 'no Soul of the person\'s arrived in the world', checks: [] });
      for (const d of explore) steps.push({ ...d, skipped: 'no Soul of the person\'s arrived in the world', checks: [] });
    }
    rep.videos.push(await page.video()?.path());

    await walkWorld();
    return await finish();

    async function walkWorld() {
      const worldHome = target.site ? home : target.worldHome ?? (worldStack ? await worldStack.then((x) => x.page, (e) => { log(`the World path's stack: ${e.message.slice(0, 300)}`); return null; }) : null);
      const skipped = worldSkipped({ world, aborted: rep.aborted, home: worldHome });
      if (skipped) { rep.paths.world = { skipped }; for (const id of ['W1', 'W2', 'W3']) steps.push({ ...def(id), skipped, checks: [] }); }
      else if (world) await worldPath({ context: browser.context, home: worldHome, local: !target.site, naiveAgent, firstEventCheck, counts, capture, steps, rep, log, stamp: opts.stamp, contaminated: () => contaminated });
    }
  } catch (e) {
    // a refused seat ends the walk: reported with the refusal's text, its later steps left out
    if (!(e instanceof SeatRefused)) throw e;
    rep.aborted = e.message;
    return await finish();
  } finally {
    for (const a of agents) {
      a.live?.close();
      log(`stopped ${stopAgentProcesses(a.home)} agent process(es) of the ${a.path} path`);
      // the walk's home and the `~/.souls` its client made go with it; the transcripts and the hand's logs are in `out`
      try { rmSync(a.home, { recursive: true, force: true, maxRetries: 10, retryDelay: 300 }); } catch (e) { log(`the walk's home stays: ${e.message}`); }
    }
    await companyLeaves?.();
    await retireNow();
    await archiveNow();
    await browser?.close().catch(() => {});
    await stack?.stop();
    await (await worldStack?.catch(() => null))?.stop();
  }

  // the test person's Souls of the walk are retired once its agents have stopped (as the release look retires its own)
  async function retireNow() { await retireAtEnd?.(); }

  async function archiveNow() { await archiveMade?.(); }

  async function finish() {
    await closeSoul?.().catch((e) => log(`the Soul path's numbers: ${e.message}`));
    for (const a of agents) stopAgentProcesses(a.home);   // a Soul is retired only once its client has stopped
    await companyLeaves?.();
    await retireNow();
    await archiveNow();
    // a run that stopped before the World path names it skipped, with why (#7072), never a bare "-"
    if (world && !rep.paths.world) rep.paths.world = { skipped: worldSkipped({ world, aborted: rep.aborted ?? 'the run ended early' }) };
    rep.targets = targetsOf(rep.paths);
    rep.endedAt = new Date().toISOString();
    rep.soul = soul;
    const toJudge = steps.filter((x) => x.judged !== false && !x.skipped && !x.notMeasured && x.shots?.length);
    log(`judging ${toJudge.length} steps by eye`);
    const verdicts = await judgeAll(toJudge.map((x) => ({ title: x.title, ask: x.ask, expect: x.expect, images: x.shots })), { cwd: shots, model: judgeModel });
    toJudge.forEach((x, i) => Object.assign(x, verdicts[i]));
    for (const x of steps) x.pass = x.notMeasured ? null : stepPassed(x);
    rep.passed = steps.filter((x) => x.pass).length;
    const repro = (x) => `${x.ask ? `Pair a fresh agent from Eden's New Soul prompt, then tell it "${x.ask}" and watch the Soul on the page.` : `Walk the first day to step ${x.id} (${x.title}) on a fresh Eden.`} Rerun: node tools/first-day/first-day.mjs --local${x.id.startsWith('E') ? ` --explore ${x.id}` : ''}`;
    rep.findings = findingsOf(steps, { repro });
    rep.confusing = confusingOf(rep.turns);
    rep.walk = walkOf(readJsonl(rep.agent.transcript));
    try { rep.videos = readdirSync(join(out, 'video')).map((f) => join(out, 'video', f)); } catch { rep.videos = []; }
    const cut = (text) => (accountLabel && accountLabel.length >= 3 ? hideSignIn(text).split(accountLabel).join('[the test person]') : hideSignIn(text));
    writeFileSync(join(out, 'report.json'), cut(JSON.stringify(rep, null, 1)));
    writeFileSync(join(out, 'report.md'), cut(markdown(rep, { root: out })));
    log(`report: ${join(out, 'report.md')}`);
    return rep;
  }
}

if (isMain(import.meta.url)) {
  const a = process.argv.slice(2), opt = (k, d = null) => { const i = a.indexOf(`--${k}`); return i >= 0 ? a[i + 1] : d; }, has = (k) => a.includes(`--${k}`);
  if (!has('local') && !has('site')) { console.error('first-day: --local or --site <url>'); process.exit(2); }
  const stamp = new Date().toISOString().replace(/[-:]/g, '').replace(/\..*/, '');
  const out = resolve(opt('out', join(REPO_ROOT, '.local/first-day', stamp)));
  const pick = opt('explore');
  const explore = has('no-explore') || !pick ? [] : pick === 'all' ? EXPLORE : EXPLORE.filter((e) => pick.split(',').includes(e.id));
  const repo = resolve(opt('repo', REPO_ROOT));
  const target = has('site') ? { site: opt('site') } : { attach: opt('attach'), directory: opt('directory'), worldHome: opt('world-home') };
  if (has('world-only') && !has('local')) { console.error('first-day: --world-only is for --local (one local world instead of two)'); process.exit(2); }
  if (target.site && setupMissing().length) { console.error(`first-day: --site signs the test person in by ticket and needs ${setupMissing().join(' and ')}: it runs in GitHub (gh workflow run first-day.yml --ref main), where the key is`); process.exit(2); }
  if (target.attach && !target.directory) { console.error('first-day: --attach needs --directory <url> (to approve as the local test person)'); process.exit(2); }
  let build = null;
  try { build = (await import('node:child_process')).execFileSync('git', ['-C', repo, 'rev-parse', '--short', 'HEAD'], { encoding: 'utf8' }).trim(); } catch { /* not a checkout */ }
  for (const sig of ['SIGINT', 'SIGTERM']) process.on(sig, async () => { await stopAll(CLEANUP); process.exit(130); });
  const rep = await firstDay({ target, out, repo, stamp, build, settleSec: Number(opt('settle', 120)), headed: has('headed'), mode: has('auto') ? 'auto' : 'counted', world: !has('no-world'), soulPath: !has('world-only'), model: opt('model'), judgeModel: opt('judge-model'), explore, template: opt('template', 'worlds/templates/eden-2026.json') });
  console.log(JSON.stringify({ report: join(out, 'report.md'), passed: rep.passed, steps: rep.steps.length, findings: rep.findings.length, aborted: rep.aborted ?? null }));
  process.exit(rep.aborted ? 1 : 0);
}
