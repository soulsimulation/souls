#!/usr/bin/env node
// Join once (#5381, after #5676): a thing with roles that Souls join with one command each and leave with one, on a
// local fake-mind world, as an agent sees it. Each seat reads its own `look`, takes the command its `to_join` line
// gives (the lead role's by name, a plain `join` otherwise), holds, sends `leave <id>`, then walks away on its own.
// Nothing here moves a body or sends a form: each command is the served client's, through the world's own checks.
//
// A case is data (cases.mjs): the entry, where its thing stands, the seats around it, who joins in which role and
// where each walks after leaving. The meal is the first; another activity adds its own case, nothing else.
//
//   node tools/playtest/join-once/join-once.mjs scene --case meal --dir .local/<fresh>      the world files only
//   node tools/playtest/join-once/join-once.mjs run --case meal --dir .local/<fresh> [--film] [--bodies <catalogue>]
//
// --bodies: a built body catalogue (v2/tools/import-body/presets.ts --out <dir>), served to the world and the page; each
// person with a `body` wears it first. --film also answers the renderer and the page's own frame rate (`frames`).
//
// `run` starts the old page on a new-engine world (arena/new-engine/old-page.mjs: needs a built apps/web, the viewer's
// character set, the replica package and the release programs, V2_BIN), pairs one served client per seat, and writes
// `report-private.json` (private: local addresses). `--film` records the page in Playwright's Chromium, uncut and at
// real speed (`page.webm`), with a picture every second (`frames/`). Fake minds only; loopback only.
import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { promisify } from 'node:util';
import { isMain } from '../../lib/is-main.mjs';
import { REPO_ROOT } from '../../lib/paths.mjs';
import { defOf } from '../../entry/look.mjs';
import { CASES } from './cases.mjs';

const exec = promisify(execFile);
const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

/** The world for a case: the core kit's furniture it names (`core/bench@1`, as Eden places it), and the case's entry
 *  drawn from its looks (`defOf`), placed as the case says. → {template, map, entry}: a genesis template and the map
 *  naming each def's entry (Eden's rows for the furniture). */
export function sceneOf(c) {
  const entry = JSON.parse(readFileSync(join(REPO_ROOT, c.entry), 'utf8'));
  const def = defOf(entry);
  assert(def, `${c.entry} has no picture (looks.shape)`);
  const ref = `core/${entry.kind.split(':')[1]}@1`;
  const template = {
    schema: 'genesis/1', name: c.title, description: c.description, constants: { extent: 50, ground: 'land' },
    batches: [{ group: `join-once-${c.name}`, ops: [{ op: 'define', def },
      { op: 'place', def: ref, name: c.thing.name, p: c.thing.p, ...(c.thing.r !== undefined ? { r: c.thing.r } : {}) },
      ...c.seats.map((s) => ({ op: 'place', def: s.def, name: s.name, p: s.p, ...(s.r !== undefined ? { r: s.r } : {}) })),
    ] }],
  };
  const eden0 = JSON.parse(readFileSync(join(REPO_ROOT, 'content/worlds/eden/map.json'), 'utf8'));
  const rows = [...eden0.rows.filter((r) => c.seats.some((s) => s.def === r.def)), { def: ref, kind: entry.kind, entry: entry.kind, forms: 'own' }];
  return { template, map: { ...eden0, rows }, entry };
}

/** Writes a case's template, map and the world's facts (v2/tools/import-eden) into `dir`. → {template, map, facts} */
export async function writeScene(c, dir) {
  mkdirSync(dir, { recursive: true });
  const scene = sceneOf(c), template = join(dir, `${c.name}.json`), map = join(dir, `${c.name}-map.json`), facts = join(dir, `${c.name}.facts.json`);
  writeFileSync(template, JSON.stringify(scene.template)); writeFileSync(map, JSON.stringify(scene.map));
  await exec(process.execPath, [join(REPO_ROOT, 'v2/tools/import-eden/export/export.ts'), '--template', template, '--map', map, '--out', facts], { cwd: REPO_ROOT, timeout: 180_000 });
  return { template, map, facts };
}

/** The `to_join` line of `look` that names thing `id`, or null. */
export const lineFor = (look, id) => (look?.to_join ?? []).find((l) => typeof l === 'string' && (l.includes(`(${id},`) || l.includes(`(${id})`))) ?? null;

/** The command a seat takes from its line: the lead role's by name when it asks for one (`join <id> cook`), otherwise
 *  the line's last command (the plain `join <id>`), as the strangers' policy does. null when the line has none. */
export function commandFrom(line, role = null) {
  const cmds = [...String(line ?? '').matchAll(/`([^`]+)`/g)].map((m) => m[1]).filter((c) => /^join /.test(c));
  return (role ? cmds.find((c) => c.split(' ')[2] === role) : cmds.at(-1)) ?? null;
}

/** How far `look` says thing `id` is, metres, from its `here` list (`<name> (<id>, <n> m)`), or null. */
export function metresTo(look, id) {
  for (const h of look?.here ?? []) {
    const m = typeof h === 'string' ? h.match(new RegExp(`\\(${id.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}, ([0-9.]+) m\\)`)) : null;
    if (m) return Number(m[1]);
  }
  return null;
}

/** One seat: a fresh home running the exact client the world serves, paired through the ordinary flow and approved
 *  by a test person. Every command and its answer goes to the report. */
async function pairSeat({ world, page, dir, client, name, index, record }) {
  const folder = join(dir, 'people', String(index));
  mkdirSync(folder, { recursive: true });
  const env = { PATH: process.env.PATH, HOME: process.env.HOME, SOULS_HOME: join(folder, '.souls'), BRAIN_MODE: 'fake' };
  const seat = { name, body: null, cli: async (...words) => {
    const at = Date.now(), r = await exec(process.execPath, [client, ...words], { cwd: folder, env, timeout: 120_000, maxBuffer: 8_000_000 });
    let answer = null;
    for (const line of r.stdout.trim().split('\n').reverse()) { try { answer = JSON.parse(line); break; } catch { /* pair prints its link first */ } }
    assert(answer, `${name} ${words[0]}: no JSON answer`);
    record({ person: name, words, ms: Date.now() - at, answer });
    return answer;
  } };
  const pairing = await seat.cli('pair', page, '--name', name);
  assert.equal(pairing.step, 'approve', `${name}: owner approval requested`);
  const res = await fetch(new URL('/v1/pair/approve', world.directory), { method: 'POST', headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ code: pairing.code, confirm: true, test_person: `join-once-owner-${index}` }) });
  assert.equal(res.status, 200, `${name}: the test owner approves`);
  await seat.cli('start');
  for (let until = Date.now() + 60_000; Date.now() < until; await sleep(250)) {
    const s = await seat.cli('status');
    if (s.connected && !s.syncing && s.body) { seat.body = s.body; return seat; }
  }
  throw new Error(`${name}: the paired Soul did not arrive`);
}

/** A person's body preset (`body`), put on by the Soul's own `wear` on open ground before anyone joins (Gene, 2 Dec:
 *  each Soul in a different body). A wear the world refuses leaves the default body (#5848), recorded. → what it wears */
async function dress(seat, preset, index, record) {
  const walked = await seat.cli('walk', `${-6 + 3 * index},-6`, '--wait');
  assert.equal(walked.phase, 'done', `${seat.name} walks to open ground to dress: ${walked.phase ?? walked.code}`);
  const answer = await seat.cli('wear', preset);
  let end = answer.ok === true ? null : { answer: 'refused', reason: answer.code ?? answer.detail };
  for (const until = Date.now() + 15_000; !end && Date.now() < until; await sleep(200)) {
    const last = (await seat.cli('receipt', String(answer.sequence))).receipt?.answers?.at(-1);
    if (last?.answer === 'receipt' || last?.answer === 'refused') end = last;
  }
  const wears = end?.answer === 'receipt' ? preset : 'default';
  record({ person: seat.name, words: ['dress', preset], wears, ...(wears === 'default' ? { refused: end?.reason ?? 'no answer' } : {}) });
  return wears;
}

/** The page filmed in Playwright's Chromium (tools/playtest/lib/platform.mjs), uncut, real speed, one picture a second;
 *  `stop` answers the pictures taken, the renderer and the page's own frame rate over the recording. */
async function film({ url, dir, size = { width: 1280, height: 720 } }) {
  const { resolvePlaywright, browsersPath, launchArgs } = await import('../lib/platform.mjs');
  browsersPath();
  const pw = resolvePlaywright();
  assert(pw, 'Playwright\'s Chromium (mars/viewer) is needed for --film');
  const browser = await pw.chromium.launch({ headless: true, args: launchArgs({}).args });
  const context = await browser.newContext({ viewport: size, recordVideo: { dir: join(dir, 'video'), size } });
  const page = await context.newPage();
  mkdirSync(join(dir, 'frames'), { recursive: true });
  await page.goto(url, { waitUntil: 'load', timeout: 120_000 });
  const renderer = await page.evaluate(() => {
    const gl = document.createElement('canvas').getContext('webgl'), info = gl?.getExtension('WEBGL_debug_renderer_info');
    return gl ? String(gl.getParameter(info ? info.UNMASKED_RENDERER_WEBGL : gl.RENDERER)) : null;
  });
  await page.evaluate(() => { const w = window; w.__frames = 0; w.__from = performance.now(); const tick = () => { w.__frames++; requestAnimationFrame(tick); }; requestAnimationFrame(tick); });
  let n = 0, shooting = true;
  const shots = (async () => { while (shooting) { await page.screenshot({ path: join(dir, 'frames', `f${String(n++).padStart(4, '0')}.png`) }).catch(() => {}); await sleep(1000); } })();
  return { page, stop: async () => {
    shooting = false; await shots;
    const fps = await page.evaluate(() => Math.round(window.__frames / ((performance.now() - window.__from) / 1000) * 10) / 10).catch(() => null);
    const video = page.video();
    await context.close();
    if (video) await video.saveAs(join(dir, 'page.webm'));
    await browser.close();
    return { pictures: n, renderer, fps };
  } };
}

/**
 * A case run end to end: the world, the seats, each seat's one join command from its own `look`, the hold, each one's
 * `leave`, then its own walk away and two reads at rest. Asserts as it goes; the report says what each step answered.
 */
export async function runCase(c, { dir, filmIt = false, bodies = null, log = () => {} }) {
  dir = resolve(dir);
  assert(!existsSync(dir), 'use a fresh output folder');
  mkdirSync(dir, { recursive: true });
  const report = { case: c.name, fakeMinds: true, rows: [], seats: {}, complete: false };
  const save = () => { const f = join(dir, 'report-private.json'); writeFileSync(f + '.tmp', JSON.stringify(report, null, 2)); renameSync(f + '.tmp', f); };
  const record = (row) => { report.rows.push({ at: Date.now(), ...row }); save(); };
  const { template, facts } = await writeScene(c, join(dir, 'scene'));
  const { startOldPage } = await import('../arena/new-engine/old-page.mjs');
  let running = null, camera = null;
  const seats = [];
  try {
    running = await startOldPage({ template, facts, dir: join(dir, 'page'), bodies, log });
    const config = await fetch(running.page + 'v1/config').then((r) => r.json());
    const served = Buffer.from(await fetch(running.page + 'eden.mjs').then((r) => r.arrayBuffer()));
    assert.equal(createHash('sha256').update(served).digest('hex'), config.soulClient.sha256, 'the served client is the one the world names');
    const client = join(dir, 'served-client.mjs'); writeFileSync(client, served);
    for (const [i, s] of c.people.entries()) seats.push(await pairSeat({ world: running.world, page: running.page, dir, client, name: s.name, index: i, record }));
    if (bodies) for (const [i, s] of c.people.entries()) if (s.body) { report.seats[s.name] = { wears: await dress(seats[i], s.body, i, record) }; save(); }
    // by name and kind, as the conference rehearsal finds its lectern: a name alone can match a place of the thing too
    const kind = JSON.parse(readFileSync(join(REPO_ROOT, c.entry), 'utf8')).kind;
    const named = (await seats[0].cli('find', c.thing.name)).found ?? [], found = named.filter((n) => n.name === c.thing.name && n.kind === kind);
    assert.equal(found.length, 1, `one ${c.thing.name} of kind ${kind} in the world; find gave ${JSON.stringify(named.map((n) => [n.name, n.kind]))}`);
    const id = found[0].id;
    report.thing = id; save();
    if (filmIt) {
      const url = new URL(running.page); url.searchParams.set('eye', c.camera.eye.join(',')); url.searchParams.set('at', c.camera.at.join(','));
      camera = await film({ url: url.href, dir });
      await sleep(c.settleMs ?? 15_000);
    }
    report.start = Date.now(); save();
    // join: one command each, taken from the Soul's own look, one after another (one form runs on a thing at a time).
    // `inTurn` (#5873): a join that is a whole turn at its own place (a dancer's) is not waited for to its end: the next
    // Soul joins `inTurn` ms after it, while the earlier ones are still dancing. Each turn holds only its own place, so
    // the world takes the next join at once; a place another took on the way is planned again by the client.
    const joining = [], ended = seats.map(() => false);
    for (const [i, seat] of seats.entries()) {
      const p = c.people[i], look = await seat.cli('look'), line = lineFor(look, id), cmd = commandFrom(line, p.role ?? null);
      assert(cmd, `${seat.name}: its look offers ${id} with a join command (${line})`);
      let settled = false;
      const joined = seat.cli(...cmd.split(' ')).then((answer) => {
        settled = true; ended[i] = true;
        assert.equal(answer.ok, true, `${seat.name} ${cmd}: ${answer.code ?? answer.note ?? 'refused'}`);
        if (p.role) assert.equal(answer.role, p.role, `${seat.name} holds the ${p.role}`);
        report.seats[seat.name] = { ...report.seats[seat.name], line, command: cmd, role: answer.role, seat: answer.seat ?? null, joinedMs: Date.now() - report.start }; save();
        log(`${seat.name}: ${cmd} -> ${answer.role}${answer.seat ? ` at ${answer.seat}` : ''}`);
      }, (error) => { settled = true; ended[i] = true; throw error; });
      joining.push(joined); joined.catch(() => {}); // its failure is thrown by Promise.all below
      if (!c.inTurn || p.role) { await joined; } else {
        for (const until = Date.now() + c.inTurn; !settled && Date.now() < until;) await sleep(250);
      }
      // its own next command while it holds its place (a dancer's `act dance`), the client's as any agent sends it
      if (p.then) {
        const then = await seat.cli(...p.then);
        assert.equal(then.ok, true, `${seat.name} ${p.then.join(' ')}: ${then.code ?? then.detail ?? 'refused'}`);
        report.seats[seat.name].then = { words: p.then, phase: then.phase ?? null }; save();
        log(`${seat.name}: ${p.then.join(' ')} -> ${then.phase ?? 'ok'}`);
      }
    }
    // `leavesEarly` (#5873 review): that Soul leaves as soon as its own join has ended, while later joins still run (the
    // others still dancing), and the world lets it go
    if (c.leavesEarly) {
      const k = seats.findIndex((s) => s.name === c.leavesEarly);
      assert(k >= 0, `leavesEarly names a person: ${c.leavesEarly}`);
      await joining[k];
      const running = ended.filter((e) => !e).length, left = await seats[k].cli('leave', id);
      assert.equal(left.ok, true, `${seats[k].name} leave while ${running} still dance: ${left.code ?? left.note ?? 'refused'}`);
      assert(running > 0, `${seats[k].name} left while others still danced`);
      report.seats[seats[k].name] = { ...report.seats[seats[k].name], left: true, leftWhileRunning: running }; save();
      log(`${seats[k].name}: leave ${id} while ${running} still dance -> left`);
    }
    await Promise.all(joining);
    await sleep(c.holdMs);
    // each one's own leave, then its own walk away, then two reads at rest that must agree
    for (const [i, seat] of seats.entries()) {
      if (report.seats[seat.name]?.left) continue;
      const left = await seat.cli('leave', id);
      assert.equal(left.ok, true, `${seat.name} leave: ${left.code ?? left.note ?? 'refused'}`);
      report.seats[seat.name].left = true; save();
    }
    for (const [i, seat] of seats.entries()) {
      const to = c.people[i].away, walked = await seat.cli('walk', to.join(','), '--wait');
      assert.equal(walked.phase, 'done', `${seat.name} walk ${to}: ${walked.phase ?? walked.code}`);
      report.seats[seat.name].walk = { to, phase: walked.phase }; save();
    }
    await sleep(2000);
    for (const [i, seat] of seats.entries()) {
      const a = await seat.cli('look'); await sleep(1500); const b = await seat.cli('look');
      const [ma, mb] = [metresTo(a, id), metresTo(b, id)], want = Math.hypot(c.people[i].away[0] - c.thing.p[0], c.people[i].away[1] - c.thing.p[2]);
      const free = !a.seat && !b.seat && !String(lineFor(b, id) ?? '').startsWith('you are the');
      report.seats[seat.name].rest = { metres: [ma, mb], target: Math.round(want * 100) / 100, free }; save();
      assert(ma !== null && ma === mb, `${seat.name}: two reads at rest agree (${ma}, ${mb})`);
      assert(Math.abs(ma - want) <= c.restToleranceM, `${seat.name}: at rest ${ma} m from the ${c.thing.name}, its walk's point is ${want.toFixed(2)} m`);
      assert(free, `${seat.name}: holds no place and no seat`);
    }
    report.end = Date.now(); report.complete = true; save();
    if (camera) await sleep(3000);
    return report;
  } catch (error) { report.failure = String(error.stack ?? error); save(); throw error; }
  finally {
    if (camera) { report.frames = await camera.stop().catch((e) => String(e)); save(); }
    await Promise.allSettled(seats.map((s) => s.cli('quit')));
    if (running) await running.stop();
    report.stopped = true; save();
  }
}

export async function main(args = process.argv.slice(2)) {
  const command = args.shift(), opt = (n) => { const i = args.indexOf(`--${n}`); return i < 0 ? undefined : args[i + 1]; };
  const c = CASES[opt('case') ?? ''];
  if (!c || !opt('dir') || !['scene', 'run'].includes(command)) throw new Error(`usage: join-once.mjs scene|run --case ${Object.keys(CASES).join('|')} --dir .local/<fresh> [--film] [--bodies <catalogue>]`);
  const dir = resolve(opt('dir'));
  assert(dir.startsWith(join(REPO_ROOT, '.local') + '/') || process.env.JOIN_ONCE_OUT === dir, 'outputs go under this checkout\'s ignored .local/ (or JOIN_ONCE_OUT)');
  if (command === 'scene') { console.log(JSON.stringify(await writeScene(c, dir))); return; }
  const bodies = opt('bodies') ? resolve(opt('bodies')) : null;
  const report = await runCase(c, { dir, filmIt: args.includes('--film'), bodies, log: (l) => console.log(l) });
  console.log(JSON.stringify({ complete: report.complete, seats: report.seats, frames: report.frames }));
}

if (isMain(import.meta.url)) main().catch((e) => { console.error(e.stack ?? e.message); process.exitCode = 1; });
