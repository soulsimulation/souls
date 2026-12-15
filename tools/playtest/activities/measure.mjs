#!/usr/bin/env node
// Measure first (#6476): the seven kinds of group activity on a local Eden, counted from an agent's side and on the page.
//
//   node tools/playtest/activities/measure.mjs [--kind <scenario>] [--no-shots] [--plain] [--hold]
//
// One local Eden with every showcase plan applied (eden-showcase/showcase.mjs: its template, map, plans, views and body
// presets; showcase.mjs runs as a program, so its pieces are started here as it starts them), the rack yard placed live
// by the world's creator (rack-bay.mjs `stageLive`), and test bodies each paired and dressed through the client the
// worlds serve: the pinned release (`v2/client/pin.mjs served`), as an agent downloads it. Then the scenarios
// (SCENARIOS) one after another, or one with --kind.
//
// Every seat is a policy seat. To find: `look` (a `to_join` line naming the place is taken as it is: join-once.mjs
// `lineFor`, `commandFrom`), `whatson`, and `find <words>` when look does not list it. To join: the line's command, or
// `join <id> [<role>]`; a refusal with a `try` gets that command once; an act-shaped thing (`act <form>:<id>`) after its
// join is refused. Taking part: PART_S seconds of `wait`, each `next` command an answer or event names run once. To leave: the
// join's own `to_go`, or the kind's leave act. Every command, its answer and the bytes it printed go to
// `<run>/commands.jsonl`; the counts per scenario to `<run>/run.json` and `<run>/table.md`; the reads that confirm
// the issue's four facts (`probe` rows) are not counted as an agent's. With shots (default) one browser holds a fixed
// camera on each scenario and saves two stills while it runs (`<run>/shots/<kind>-<scenario>-<n>.png`), with the audio
// the page fetched. `--plain`: the bodies keep the default body (no preset, and the world no body catalogue). `--hold`
// keeps the world up after the run.
// Fake minds only, loopback only; the run folder is `.local/activities/<time>/` (private: local addresses). Needs what
// showcase.mjs needs, and `gh` for the pinned client.
import { execFile } from 'node:child_process';
import { appendFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { join, resolve } from 'node:path';
import { promisify } from 'node:util';
import { isMain } from '../../lib/is-main.mjs';
import { REPO_ROOT } from '../../lib/paths.mjs';
import { sleep } from '../lib/clock.mjs';
import { presetMedia } from '../lib/preset-media.mjs';
import { servedRun } from '../lib/served-run.mjs';
import { worldArrived } from '../lib/arrival.mjs';
import { browsersPath, launchArgs } from '../lib/platform.mjs';
import { TEMPLATE, MAP, DRESS_AT, SIZE, applyPlan, plansIn, presetsFor, viewsOf } from '../eden-showcase/showcase.mjs';
import { lineFor, commandFrom } from '../join-once/join-once.mjs';
import { exportFacts } from '../arena/new-engine/world.mjs';
import { wear } from '../arena/new-engine/strangers-hall-seat.mjs';
import { pairCreator, stageLive } from '../rack-bay/rack-bay.mjs';
import { cameraShot } from '../../launch-video/scene.mjs';
import { takeUrl } from '../../launch-video/capture.mjs';

const exec = promisify(execFile);
/** World time each scenario takes part for (s): the issue's 60 s, so eleven fit one sitting. */
export const PART_S = 60;
/** When in the taking part the two stills are taken (s after the last join answered). */
export const STILLS_AT_S = [20, 45];
const NAMES = ['Ama', 'Bea', 'Cai', 'Dov', 'Eli', 'Fen', 'Gus', 'Hal'];
/** Open ground by the world's entry (x, z): the offers and the rack yard. */
const OPEN = [6, 3];
/** The rack yard, 9 m south of the open ground (rack-bay.mjs AT_LIVE's shape). */
const YARD = { stand: [-6, 12], beams: [[-4, 12], [-3.7, 12]], bay: [6, 12], spare: [-1, 14] };
const view = (area, name) => ({ view: [area, name] });
const fixed = (from, at, fov = 55) => ({ camera: { from, at, fov } });

/**
 * The eleven scenarios. `kind`: the issue's kind (a still pair each); `thing`: how a seat finds it (`find` words, the
 * entry's kind, its name); `people`: in order, each a role (`join <id> <role>`), or `act` (a form when join is
 * refused), with what it sends once while taking part (`then`); `leaveAct`: the act that leaves an act-shaped thing.
 */
export const SCENARIOS = [
  { name: 'lecture', kind: 'conference', thing: { words: 'lecture with slides', kind: 'eden:screen_lecture' }, ...view('gatherings', 'lecture-with-slides'),
    people: [{ role: 'speaker', then: ['say', 'Welcome: the first slide is up.'] }, {}, {}, {}] },
  { name: 'dance-hall', kind: 'dance', thing: { words: 'dance floor', kind: 'eden:dance_hall' }, ...view('dance-hall', 'floor-from-south-door'),
    people: [{ role: 'dj' }, { probe: 'joined' }, { then: ['act', 'dance'], probe: 'act dance' }, { then: ['act', 'dance'] }, { then: ['act', 'dance'] }, {}] },
  { name: 'dance-offer', kind: 'dance', offer: 'dance-together', ...fixed([OPEN[0], 3.2, OPEN[1] + 9], [OPEN[0], 0.9, OPEN[1]]), people: [{}, {}, {}] },
  { name: 'party', kind: 'gathering', thing: { words: 'party table', kind: 'eden:party' }, ...view('gatherings', 'party'), people: [{ role: 'host' }, {}, {}, {}] },
  { name: 'meal', kind: 'gathering', thing: { words: 'shared meal table', kind: 'eden:shared_meal' }, ...view('gatherings', 'shared-meal'), people: [{ role: 'cook' }, {}, {}, {}] },
  { name: 'instruments', kind: 'music', ...view('music', 'hall'),
    people: [{ thing: { words: 'piano', kind: 'eden:piano', in: 'int-music-room' }, act: 'play', leaveAct: 'stop' },
      { thing: { words: 'guitar', kind: 'eden:guitar', in: 'int-music-room' }, act: 'play', leaveAct: 'stop' }] },
  { name: 'chorus', kind: 'music', offer: 'group-chorus', ...fixed([OPEN[0], 3.2, OPEN[1] + 9], [OPEN[0], 0.9, OPEN[1]]), people: [{}, {}, {}, {}] },
  { name: 'chess', kind: 'games', thing: { words: 'chess table', kind: 'eden:chess_table', name: 'Chess table' }, ...view('games', 'hex-pavilion'),
    people: [{ act: 'play_white', leaveAct: 'leave_white', then: ['act', 'begin:{id}'] }, { act: 'play_black', leaveAct: 'leave_black' }] },
  { name: 'cards', kind: 'games', thing: { words: 'card table', kind: 'eden:card_table' }, ...view('games', 'card-table'),
    people: [{ act: 'sit_in', leaveAct: 'leave' }, { act: 'sit_in', leaveAct: 'leave' }, { act: 'sit_in', leaveAct: 'leave' }, { act: 'sit_in', leaveAct: 'leave' }] },
  { name: 'rack', kind: 'rack-bay', carry: true, ...fixed([0, 5.5, YARD.stand[1] + 9], [0, 0.8, YARD.stand[1]]), people: [{}, {}] },
  { name: 'see-saw', kind: 'operated', thing: { words: 'see saw', kind: 'eden:see_saw' }, ...fixed([21, 3, 112], [15, 0.5, 106]),
    people: [{ act: 'ride', leaveAct: 'get_off', then: ['act', 'push_off_end_1:{id}'] }, { act: 'ride', leaveAct: 'get_off', then: ['act', 'push_off_end_2:{id}'] }] },
];
/** Fact 4's things: a plain `join` at each is answered `activity-missing` (they are not talk-shaped). */
export const NOT_JOINABLE = [['chess table', 'eden:chess_table'], ['card table', 'eden:card_table'], ['pool table', 'eden:pool_table'],
  ['see saw', 'eden:see_saw'], ['petanque', 'eden:petanque_piste'], ['tennis court', 'eden:tennis_court'], ['frisbee', null]];

/** The backticked commands in a line. */
const commandsIn = (s) => [...String(s ?? '').matchAll(/`([^`]+)`/g)].map((m) => m[1]);
/** A command line as words: quoted words kept whole. */
const wordsOf = (cmd) => [...cmd.matchAll(/"([^"]*)"|(\S+)/g)].map((m) => m[1] ?? m[2]);
const codeOf = (a) => (a?.ok === false ? (a.code ?? a.reason ?? 'refused') : (a?.receipt?.answers ?? []).find((x) => x.answer === 'refused')?.reason ?? null);

/** A served-client seat: a fresh home, the pinned `eden.mjs`, each command logged with the bytes it printed. */
function seatAt({ served, client, dir, name, index, record }) {
  const folder = join(dir, 'seats', name.toLowerCase());
  mkdirSync(folder, { recursive: true });
  const env = { PATH: process.env.PATH, HOME: process.env.HOME, SOULS_HOME: join(folder, '.souls'), BRAIN_MODE: 'fake' };
  const seat = { name, index, folder, home: env.SOULS_HOME, body: null, scenario: null, phase: null,
    cli: served.seat(env.SOULS_HOME, (...words) => run(words, seat.phase)),
    /** A read that confirms a fact, logged as `probe`: not counted as the agent's. */
    probe: served.seat(env.SOULS_HOME, (...words) => run(words, 'probe')) };
  async function run(words, phase) {
      const at = Date.now();
      let out = '', err = '';
      try { ({ stdout: out, stderr: err } = await exec(process.execPath, [client, ...words.map(String)], { cwd: folder, env, timeout: 240_000, maxBuffer: 32_000_000 })); }
      catch (e) { out = e.stdout ?? ''; err = e.stderr ?? String(e.message); }
      let answer = null;
      for (const line of out.trim().split('\n').reverse()) { try { answer = JSON.parse(line); break; } catch { /* pair prints its link first */ } }
      answer ??= { ok: false, code: 'no-json', raw: (out + err).slice(-400) };
      record({ at, ms: Date.now() - at, seat: name, scenario: seat.scenario, phase, words: words.map(String), bytes: Buffer.byteLength(out), code: codeOf(answer), answer });
      return answer;
  }
  return seat;
}

async function pair(seat, { world, page }) {
  seat.phase = 'pair';
  const asked = await seat.cli('pair', page, '--name', seat.name);
  if (asked.step !== 'approve') throw Error(`${seat.name}: pair answered ${JSON.stringify(asked).slice(0, 300)}`);
  const res = await fetch(new URL('/v1/pair/approve', world.directory), { method: 'POST', headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ code: asked.code, confirm: true, test_person: `activities-owner-${seat.index}` }) });
  if (res.status !== 200) throw Error(`${seat.name}: approval answered ${res.status}`);
  await seat.cli('start');
  for (let until = Date.now() + 90_000; Date.now() < until; await sleep(500)) {
    const s = await seat.cli('status');
    if (s.connected && !s.syncing && s.body) { seat.body = s.body; return seat; }
  }
  throw Error(`${seat.name}: the paired Soul did not arrive`);
}

/** The world, its plans, the rack yard, the creator and n dressed seats (`named`: their presets, in order). → {world, god, seats, served, stop} */
export async function startEden({ dir, n = 8, dress = true, named = null, log }) {
  const record = (row) => appendFileSync(join(dir, 'commands.jsonl'), JSON.stringify(row) + '\n');
  const served = join(dir, 'served');
  await exec(process.execPath, [join(REPO_ROOT, 'v2/client/pin.mjs'), 'served', '--out', served], { cwd: REPO_ROOT, maxBuffer: 16_000_000 });
  const release = JSON.parse(readFileSync(join(served, 'soul-client.json'), 'utf8'));
  log(`client: the pinned release ${release.version ?? JSON.stringify(release).slice(0, 80)}`);
  // Undressed seats wear the default body, so the world gets no body catalogue: each body class a catalogue brings is
  // one more walk check per creator edit, and on Eden with the presets' three classes a plan's edit took up to 20 s,
  // past the edit's 8 s, so its ops ended `act.timed-out` (#7058)
  const bodies = dress ? join(dir, 'bodies') : null;
  if (dress) await presetMedia(log);
  if (dress) await exec(process.execPath, [join(REPO_ROOT, 'v2/tools/import-body/presets.ts'), '--out', bodies], { cwd: REPO_ROOT, maxBuffer: 64_000_000 });
  const presets = dress ? presetsFor(n, JSON.parse(readFileSync(join(bodies, 'bodies.json'), 'utf8')), named) : [];
  const facts = exportFacts(TEMPLATE, join(dir, 'eden.facts.json'), MAP);
  const { startOldPage, releaseBin } = await import('../arena/new-engine/old-page.mjs');
  const run = servedRun({ log }), seats = [];  // #8220: every client and the world end with the run, however it ends
  let god = null;
  try {
    const starting = startOldPage({ template: TEMPLATE, facts, dir: join(dir, 'world'), history: false, bodies, bin: releaseBin(), log, signal: run.signal });
    run.onStop(() => starting.then((w) => w.stop(), () => {}));  // a start that fails has stopped what it started
    const world = await starting;
    // the old page serves a build of this checkout's client tree (0.0.0), and a client follows the version its world
    // serves: the world serves the pinned release instead, as production does
    await exec(process.execPath, [join(REPO_ROOT, 'v2/client/pin.mjs'), 'served', '--out', join(dir, 'world', 'client')], { cwd: REPO_ROOT, maxBuffer: 16_000_000 });
    const config = await fetch(new URL('v1/config', world.page)).then((r) => r.json());
    if (config.soulClient?.version !== release.version) throw Error(`the world serves client ${config.soulClient?.version}, not the pinned ${release.version}`);
    run.home(join(dir, 'creator/.souls'), () => god?.quit());
    god = await run.starting(pairCreator({ world: world.world, worldDir: join(dir, 'world', 'world'), dir }));
    for (let i = 0; i < 240 && !((await god('describe')).nodes ?? []).length; i++) await sleep(500);
    for (const p of plansIn()) {
      const a = await applyPlan(god, p.file);
      log(`plan ${p.folder}: ${a.ok ? 'applied' : `NOT ALL APPLIED ${a.code ?? ''}`} ${JSON.stringify(a.each)}`);
    }
    const yard = await stageLive(god, () => {}, YARD);
    log(`rack yard: ${yard.ok ? 'placed' : `NOT PLACED ${JSON.stringify(yard.failed).slice(0, 200)}`}`);
    for (let k = 0; k < n; k++) {
      const seat = seatAt({ served: run, client: join(served, 'eden.mjs'), dir, name: NAMES[k], index: k, record });
      await pair(seat, world);
      seats.push(seat);
      seat.phase = 'dress';
      const away = [DRESS_AT[0] + 2 * k, DRESS_AT[1]];
      if (!dress) { await seat.cli('walk', away.join(','), '--wait'); seat.phase = null; continue; }
      const end = await wear({ cli: (...w) => seat.cli(...w), body: presets[k], away, record: () => {} });
      log(`${seat.name} wears ${presets[k]} (${end})`);
      seat.phase = null;
    }
    return { world, god, seats, served, release, yard, stop: run.stop };
  } catch (e) { await run.stop(); throw e; }
}

/** One browser on the product page; per scenario a page with a fixed camera, loaded while the seats find and join. */
export async function browserFor(page, log) {
  const chromium = createRequire(resolve(REPO_ROOT, 'apps/web/package.json'))('@playwright/test').chromium;
  browsersPath();  // finds this machine's Playwright browsers
  const args = [...launchArgs().args, '--autoplay-policy=no-user-gesture-required'];
  const browser = await chromium.launch({ channel: 'chromium', args }).catch(() => chromium.launch({ args }));
  const open = (camera) => {
    const sounds = [];
    let tab = null, canvas = null, failed = null;
    const ready = (async () => {
      tab = await (await browser.newContext({ viewport: { width: SIZE[0], height: SIZE[1] }, deviceScaleFactor: 1, serviceWorkers: 'block' })).newPage();
      tab.on('request', (r) => { if (r.resourceType() === 'media' || /\.(mp3|ogg|wav|m4a|opus|flac)(\?|$)/i.test(r.url())) sounds.push(new URL(r.url()).pathname.split('/').pop()); });
      const shot = cameraShot({ fixed: { position: camera.from, target: camera.at, fov: camera.fov } }, 1800, SIZE[0] / SIZE[1]);
      await tab.route((u) => u.pathname === '/__lv/shot.json', (r) => r.fulfill({ contentType: 'application/json', body: JSON.stringify(shot) }));
      await tab.goto(takeUrl(page, { hour: '12:00', shot: true }), { waitUntil: 'domcontentloaded' });
      await tab.waitForFunction(worldArrived, null, { timeout: 240_000 });
      canvas = tab.locator('canvas[aria-label="Live 3D view of the world"]');
      const drawn = await canvas.evaluate((c) => [c.clientWidth, c.clientHeight]);
      if (drawn[0] !== SIZE[0] || drawn[1] !== SIZE[1]) await tab.setViewportSize({ width: 2 * SIZE[0] - drawn[0], height: 2 * SIZE[1] - drawn[1] });
      await tab.waitForFunction(() => !!window.__soulsShot, null, { timeout: 30_000 });
      await tab.evaluate(() => window.__soulsShot.play());
    })().catch((e) => { failed = String(e.message ?? e).split('\n')[0]; log(`page: ${failed}`); });
    return {
      ready,
      async still(file) {
        await ready;
        if (failed || !canvas) return { file, failed };
        const audio = await tab.evaluate(() => [...document.querySelectorAll('audio,video')].filter((m) => !m.paused).map((m) => (m.currentSrc || m.src).split('/').pop())).catch(() => []);
        await canvas.screenshot({ path: file });
        return { file, audioPlaying: audio };
      },
      async close() { await ready; await tab?.context().close().catch(() => {}); return { sounds: [...new Set(sounds)], failed }; },
    };
  };
  return { open, close: () => browser.close() };
}

/** The thing a seat finds: its own `find <words>`, the first of the entry's kind (and name, and room, when given). */
async function findThing(seat, thing) {
  const found = (await seat.cli('find', ...thing.words.split(' '))).found ?? [];
  return found.find((f) => f.kind === thing.kind && (!thing.name || f.name === thing.name) && (!thing.in || String(f.in).includes(thing.in))) ?? null;
}

/** Runs a scenario's taking part: each seat `wait`s for PART_S seconds, sends its `then` once, and runs each `next`
 *  command its events name once (not a leave, not a wait). */
async function takePart(sc, members, until) {
  await Promise.all(members.map(async ({ seat, p, id }) => {
    seat.phase = 'part';
    const ran = new Set();
    // each `next` command an answer or an event names, once
    const follow = async (nexts) => {
      for (const cmd of nexts.flatMap(commandsIn)) {
        if (/^(wait|look|leave|together leave|carry leave)\b/.test(cmd) || ran.has(cmd) || Date.now() >= until) continue;
        ran.add(cmd);
        const a = await seat.cli(...wordsOf(cmd));
        await follow([a.next]);
      }
    };
    if (p.then) { const w = p.then.map((x) => String(x).replaceAll('{id}', id)); ran.add(w.join(' ')); await follow([(await seat.cli(...w)).next]); }
    while (Date.now() < until) await follow(((await seat.cli('wait')).events ?? []).map((e) => e.next));
  }));
}

/** One scenario end to end. → its row: counts per phase, bytes, refusals, look and whatson. */
async function runScenario(sc, { seats, page, browser, shotsDir, probes, log }) {
  const people = sc.people.map((p, k) => ({ seat: seats[k], p }));
  for (const { seat } of people) { seat.scenario = sc.name; seat.phase = 'find'; }
  const row = { scenario: sc.name, kind: sc.kind, people: people.length, members: [] };
  const tab = browser && sc.camera ? browser.open(sc.camera) : null;
  // offers and the carry start on the open ground, where each Soul stands 2 m apart
  if (sc.offer || sc.carry) for (const [k, { seat }] of people.entries()) { seat.phase = 'setup'; await seat.cli('walk', `${OPEN[0] - 3 + 2 * k},${OPEN[1]}`, '--wait'); seat.phase = 'find'; }
  const members = [];
  const joinOne = async ({ seat, p }, k) => {
    const m = { seat, p, name: seat.name, id: null, line: null, look: false, here: false, whatson: false, joinedBy: null, leave: null };
    const look = await seat.cli('look'), on = await seat.cli('whatson');
    if (sc.carry) {
      if (k === 0) {
        const frame = (await seat.cli('find', 'rack', 'frame', '1')).found?.find((f) => f.kind === 'mars:rack_upright');
        const bay = (await seat.cli('find', 'rack', 'bay')).found?.find((f) => f.kind === 'mars:rack_bay');
        m.id = frame?.id; seat.phase = 'join';
        const opened = await seat.cli('carry', 'open', frame?.id, '--to', bay?.id, 'upright_a');
        m.crew = opened.crew; m.joinedBy = 'carry open'; m.leave = opened.crew ? ['carry', 'leave', opened.crew] : null;
      } else {
        // the crew the first opened: its line in this seat's own look (read again until it is there, 20 s at most)
        let line = null;
        for (let t = Date.now() + 20_000; !line && Date.now() < t; await sleep(1000)) line = ((await seat.cli('look')).to_join ?? []).find((l) => /carry crew/.test(l)) ?? null;
        m.line = line; m.look = !!line;
        const cmd = commandsIn(line).find((c) => /^join /.test(c));
        seat.phase = 'join';
        if (cmd) { const a = await seat.cli(...wordsOf(cmd)); m.joinedBy = cmd.replace(/\S{20,}/g, '<crew>'); m.id = wordsOf(cmd)[1]; m.leave = a.to_go ? wordsOf(a.to_go) : ['carry', 'leave', m.id]; }
      }
      return m;
    }
    if (sc.offer) {
      if (k === 0) {
        seat.phase = 'join';
        const a = await seat.cli('together', 'offer', sc.offer, ...people.slice(1).map((x) => x.seat.name));
        m.joinedBy = `together offer ${sc.offer} <names>`; m.leave = ['together', 'leave', sc.offer];
        m.offered = a.ok !== false;
      } else {
        // the offer reaches it in `wait` (an `offered` event, its id), then `together accept <id>`
        let offer = null;
        for (let t = Date.now() + 40_000; !offer && Date.now() < t;) offer = ((await seat.cli('wait')).events ?? []).find((e) => e.what === 'offered') ?? null;
        seat.phase = 'join';
        if (offer) { await seat.cli('together', 'accept', offer.offer); m.joinedBy = 'together accept <id>'; m.id = offer.offer; }
        m.leave = ['together', 'leave', sc.offer];
      }
      return m;
    }
    const thing = p.thing ?? sc.thing;
    // a to_join line naming the thing is taken as it is; otherwise the seat finds it by its words
    let found = null;
    for (const l of look.to_join ?? []) { const id = /\(([0-9a-f]{32}-\d+)[,)]/.exec(l)?.[1]; if (id && l.toLowerCase().includes(thing.words)) { found = { id }; break; } }
    found ??= await findThing(seat, thing);
    m.id = found?.id ?? null;
    if (!m.id) { m.joinedBy = 'not found'; return m; }
    m.line = lineFor(look, m.id); m.look = !!m.line;
    m.here = (look.here ?? []).some((h) => String(h).includes(m.id));
    m.whatson = JSON.stringify(on.on ?? []).includes(m.id) || JSON.stringify(on.on ?? []).toLowerCase().includes(thing.words);
    seat.phase = 'join';
    const tryOnce = async (words) => {
      let a = await seat.cli(...words);
      // a refusal's `try`: a command in backticks, or `{act: "<form> <id>"}` (the client's `act <form>:<id>`)
      const tried = a.try?.act ? `act ${a.try.act.split(' ').join(':')}` : null;
      const fix = codeOf(a) && (tried ?? commandsIn(a.try ?? a.detail).find((c) => !/^(look|find|help|join )/.test(c)));
      if (fix) { await seat.cli(...wordsOf(fix)); a = await seat.cli(...words); }
      return a;
    };
    if (p.act) {
      // the issue's trap: a plain join at a game is refused today; the seat then takes the game's own act
      if (!p.thing) { const j = await seat.cli('join', m.id); m.joinRefused = codeOf(j); }
      const a = await tryOnce(['act', `${p.act}:${m.id}`, '--wait']);
      m.joinedBy = `act ${p.act}:<id>`; m.joinCode = codeOf(a);
      m.leave = ['act', `${p.leaveAct}:${m.id}`, '--wait'];
      return m;
    }
    const cmd = m.line ? commandFrom(m.line, p.role ?? null) : null;
    const words = cmd ? wordsOf(cmd) : ['join', m.id, ...(p.role ? [p.role] : [])];
    const a = await tryOnce(words);
    m.joinedBy = (cmd ? 'its look line: ' : 'find, then: ') + words.join(' ').replace(m.id, '<id>');
    m.joinCode = codeOf(a); m.role = a.role ?? null;
    m.leave = a.to_go ? wordsOf(a.to_go) : ['leave', m.id];
    return m;
  };
  // the lead first (its role, the crew, the offer), then the others together
  members.push(await joinOne(people[0], 0));
  members.push(...await Promise.all(people.slice(1).map((x, k) => joinOne(x, k + 1))));
  if (sc.onJoined) await sc.onJoined(members[0].id);
  const start = Date.now(), until = start + PART_S * 1000;
  log(`${sc.name}: joined (${members.map((m) => `${m.name} ${m.joinCode ?? m.joinRefused ?? 'ok'}`).join(', ')}); taking part ${PART_S} s`);
  // the probes (fact 1): a dancer's own `doing` every 3 s, not counted as the agent's
  const probing = members.filter((m) => m.p.probe).map(async (m) => {
    const rows = [];
    while (Date.now() < until) {
      const d = await m.seat.probe('look');
      rows.push({ s: Math.round((Date.now() - start) / 1000), doing: d.doing ?? d.code ?? null });
      await sleep(3000);
    }
    probes.push({ fact: 1, scenario: sc.name, seat: m.name, after: m.p.probe, doing: rows });
  });
  // at each still, what the world says each member is doing and where (the line under the picture is checked by these)
  const stills = STILLS_AT_S.map(async (s, i) => {
    await sleep(Math.max(0, start + s * 1000 - Date.now()));
    const [shot, said] = await Promise.all([tab?.still(join(shotsDir, `${sc.kind}-${sc.name}-${i + 1}.png`)) ?? null,
      Promise.all(members.map(async (m) => { const l = await m.seat.probe('look'); return { seat: m.name, doing: l.doing ?? l.code ?? null, place: l.place?.name ?? null, seat_: l.seat?.id ?? null, line: m.id ? lineFor(l, m.id) : null }; }))]);
    return { at_s: s, ...(shot ?? {}), world: said };
  });
  await takePart(sc, members.map((m) => ({ ...m, p: m.p })), until);
  await Promise.all(probing);
  row.stills = await Promise.all(stills);
  // still a member? its own look after the taking part
  for (const m of members) {
    m.seat.phase = 'leave';
    if (m.leave) { const a = await m.seat.cli(...m.leave); m.leaveCode = codeOf(a); }
  }
  if (tab) Object.assign(row, { page: await tab.close() });
  for (const m of members) row.members.push({ seat: m.name, joinedBy: m.joinedBy, role: m.role ?? null, look: m.look, here: m.here, whatson: m.whatson,
    joinRefused: m.joinRefused ?? null, joinCode: m.joinCode ?? null, leave: m.leave?.join(' ').replace(/[0-9a-f]{32}-\d+/g, '<id>') ?? null, leaveCode: m.leaveCode ?? null });
  for (const { seat } of people) { seat.phase = null; seat.scenario = null; }
  return row;
}

/** The table from the command log: per scenario and phase, commands and bytes (the dressing and the probes left out). */
export function tableOf(rows, scenarios) {
  return scenarios.map((sc) => {
    const mine = rows.filter((r) => r.scenario === sc.scenario && r.phase !== 'probe');
    const of = (phase) => mine.filter((r) => r.phase === phase);
    const sum = (rs) => ({ commands: rs.length, bytes: rs.reduce((n, r) => n + r.bytes, 0) });
    const refusals = {};
    for (const r of mine) if (r.code) refusals[r.code] = (refusals[r.code] ?? 0) + 1;
    return { scenario: sc.scenario, kind: sc.kind, people: sc.people, find: sum(of('find')), join: sum(of('join')), part: sum(of('part')), leave: sum(of('leave')),
      setup: sum(of('setup')), refusals, look: sc.members.filter((m) => m.look).length, here: sc.members.filter((m) => m.here).length,
      whatson: sc.members.filter((m) => m.whatson).length, joinedBy: [...new Set(sc.members.map((m) => m.joinedBy))] };
  });
}

export function markdownOf(table) {
  const head = '| scenario | kind | Souls | find: cmds / bytes | join: cmds / bytes | 60 s part: cmds / bytes | leave: cmds / bytes | refusals by code | look lists it | whatson lists it |\n|---|---|---|---|---|---|---|---|---|---|';
  const cell = (x) => `${x.commands} / ${x.bytes.toLocaleString('en')}`;
  return [head, ...table.map((t) => `| ${t.scenario} | ${t.kind} | ${t.people} | ${cell(t.find)} | ${cell(t.join)} | ${cell(t.part)} | ${cell(t.leave)} | ${Object.entries(t.refusals).map(([c, n]) => `${c} ×${n}`).join(', ') || '-'} | ${t.look}/${t.people} | ${t.whatson}/${t.people} |`)].join('\n');
}

async function main() {
  const argv = process.argv.slice(2), opt = (k) => { const i = argv.indexOf(`--${k}`); return i >= 0 ? argv[i + 1] : undefined; };
  const only = opt('kind');
  const scenarios = only ? SCENARIOS.filter((s) => s.name === only || s.kind === only) : SCENARIOS;
  if (!scenarios.length) throw Error(`--kind: one of ${SCENARIOS.map((s) => s.name).join(', ')} (or a kind: ${[...new Set(SCENARIOS.map((s) => s.kind))].join(', ')})`);
  const stamp = new Date().toISOString().replace(/[-:]/g, '').replace(/\..*/, '');
  const dir = resolve(opt('dir') ?? join(REPO_ROOT, '.local/activities', stamp));
  if (!dir.startsWith(join(REPO_ROOT, '.local') + '/')) throw Error('--dir: under this checkout\'s .local/');
  mkdirSync(join(dir, 'shots'), { recursive: true });
  const t0 = Date.now(), log = (s) => console.error(`activities: [${Math.round((Date.now() - t0) / 1000)} s] ${s}`);
  log(`run folder ${dir}`);
  const views = Object.fromEntries(viewsOf(plansIn()).map((v) => [`${v.area}/${v.name}`, v]));
  for (const sc of scenarios) if (sc.view) { const v = views[sc.view.join('/')]; sc.camera = { from: v.from, at: v.at, fov: v.fov }; }
  const n = only ? Math.max(...scenarios.map((s) => s.people.length)) + 1 : 8;
  const eden = await startEden({ dir, n, dress: !argv.includes('--plain'), log });
  const browser = argv.includes('--no-shots') ? null : await browserFor(eden.world.page, log);
  const run = { startedAt: new Date(t0).toISOString(), client: eden.release.version ?? null, partS: PART_S, rows: [], probes: [], facts: {} };
  const save = () => writeFileSync(join(dir, 'run.json'), JSON.stringify(run, null, 1));
  try {
    const [a] = eden.seats;
    a.scenario = 'reading'; a.phase = 'probe';  // its reads here are the facts', not a scenario's
    // (the reading and fact 4 once per full run: --kind keeps one scenario under five minutes)
    if (!only) {
    // what an agent reads before any activity: the skill it is given, `help together`
    run.reading = { skill: Buffer.byteLength(readFileSync(join(eden.served, 'skill.md'))), helpTogether: null };
    await a.cli('help', 'together'); run.reading.helpTogether = JSON.parse(readFileSync(join(dir, 'commands.jsonl'), 'utf8').trim().split('\n').at(-1)).bytes;
    // fact 4: a plain join at each thing that is not talk-shaped
    run.facts.notJoinable = [];
    for (const [words, kind] of NOT_JOINABLE) {
      const f = ((await a.cli('find', ...words.split(' '))).found ?? []).find((x) => !kind || x.kind === kind) ?? null;
      const j = f ? await a.cli('join', f.id) : null;
      run.facts.notJoinable.push({ words, kind: f?.kind ?? null, name: f?.name ?? null, join: j ? (codeOf(j) ?? 'joined') : 'not found' });
      if (j && !codeOf(j)) await a.cli(...(j.to_go ? wordsOf(j.to_go) : ['leave', f.id]));
    }
    }
    a.scenario = null; a.phase = null; save();
    for (const sc of scenarios) {
      // fact 3: a Soul far off reads the lecture neither in `look` nor in `whatson` once its speaker holds the lectern
      if (sc.name === 'lecture') sc.onJoined = async (lecture) => {
        const far = eden.seats.at(-1);
        far.scenario = 'lecture';
        const [look, on] = [await far.probe('look'), await far.probe('whatson')];
        run.facts.lectureFar = { seat: far.name, lookLine: lineFor(look, lecture), here: (look.here ?? []).some((h) => String(h).includes(lecture)), whatsonLists: JSON.stringify(on.on ?? []).includes(lecture), on: on.on ?? [] };
        // and near it (within 40 m: the camera's foot is about 13 m off): look lists it, whatson still does not
        await far.probe('walk', `${sc.camera.from[0]},${sc.camera.from[2]}`, '--wait');
        const [near, onNear] = [await far.probe('look'), await far.probe('whatson')];
        run.facts.lectureNear = { seat: far.name, lookLine: lineFor(near, lecture), whatsonLists: JSON.stringify(onNear.on ?? []).includes(lecture) };
        far.scenario = null;
      };
      try { run.rows.push(await runScenario(sc, { seats: eden.seats, page: eden.world.page, browser, shotsDir: join(dir, 'shots'), probes: run.probes, log })); }
      catch (e) { run.rows.push({ scenario: sc.name, kind: sc.kind, error: String(e.stack ?? e) }); log(`${sc.name}: ${e.message}`); }
      save();
    }
    const commands = readFileSync(join(dir, 'commands.jsonl'), 'utf8').trim().split('\n').map((l) => JSON.parse(l));
    run.table = tableOf(commands, run.rows.filter((r) => !r.error).map((r) => ({ ...r, people: r.people })));
    save();
    writeFileSync(join(dir, 'table.md'), markdownOf(run.table) + '\n');
    console.log(markdownOf(run.table));
    console.log(`run ${dir} (${Math.round((Date.now() - t0) / 1000)} s)`);
    if (argv.includes('--hold')) await new Promise(() => setInterval(() => {}, 1 << 30));
  } finally { await browser?.close().catch(() => {}); await eden.stop(); }
}

if (isMain(import.meta.url)) main().then(() => process.exit(0), (e) => { console.error(`activities: ${e.stack ?? e.message}`); process.exit(1); });
