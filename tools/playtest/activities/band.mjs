#!/usr/bin/env node
// A band in Eden's music room (#6484): three policy seats sit at the piano, the drum kit and the guitar and play,
// then join the band stand as players; a fourth takes the stand as leader, calls a tune and counts in; two more sit
// down as listeners; a seventh is the bystander. Each seat first walks to the hall's door, and each act is followed to
// its end before the next. The leader says one line the bystander hears (the check works), the bystander goes 30 m
// away, the leader says the measured line (who hears it), the band plays, the leader ends the tune.
//
//   node tools/playtest/activities/band.mjs [--tune <name>] [--play-s <s>] [--no-page] [--hold]
//
// One local Eden with every showcase plan applied (measure.mjs `startEden`: the band plan places the stand and a drum
// kit), each seat the pinned client as an agent downloads it. Every command and its answer go to
// `<run>/commands.jsonl`; the facts the issue's acceptance reads to `<run>/band.json`. With the page (default) one
// browser holds the band view and records the run (`<run>/page.webm`, 1280x720) with stills at 20 s and 45 s of
// playing. Fake minds only, loopback only; the run folder is `.local/band/<time>/` (private: local addresses).
import { appendFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { join, resolve } from 'node:path';
import { isMain } from '../../lib/is-main.mjs';
import { REPO_ROOT } from '../../lib/paths.mjs';
import { sleep } from '../lib/clock.mjs';
import { browsersPath, launchArgs } from '../lib/platform.mjs';
import { worldArrived } from '../lib/arrival.mjs';
import { cameraShot } from '../../launch-video/scene.mjs';
import { takeUrl } from '../../launch-video/capture.mjs';
import { SIZE } from '../eden-showcase/showcase.mjs';
import { startEden } from './measure.mjs';

const PLAN = join(REPO_ROOT, 'worlds/patches/eden-2026-showcase-music-band-20261207/batch.json');
/** Who does what, in seat order: the instrument each player plays (find words, kind, and the acts that make it play). */
export const PLAYERS = [
  { words: 'piano', kind: 'eden:piano', acts: ['play'] },
  { words: 'drum kit', kind: 'eden:drum_kit', acts: ['play'] },
  { words: 'guitar', kind: 'eden:guitar', acts: ['pick_up', 'play'] },
];
const LEADER = 3, LISTENERS = [4, 5], BYSTANDER = 6;

/** The first thing a seat's own `find` answers for `words` of `kind` in the music room. */
async function find(seat, words, kind) {
  const found = (await seat.cli('find', ...words.split(' '))).found ?? [];
  return found.find((f) => f.kind === kind && String(f.in ?? '').includes('music')) ?? found.find((f) => f.kind === kind) ?? null;
}

/** The page on the band view, recording; stills on request. */
async function pageOn(page, dir, log) {
  const chromium = createRequire(resolve(REPO_ROOT, 'apps/web/package.json'))('@playwright/test').chromium;
  browsersPath();
  const args = [...launchArgs().args, '--autoplay-policy=no-user-gesture-required'];
  const browser = await chromium.launch({ channel: 'chromium', args }).catch(() => chromium.launch({ args }));
  const ctx = await browser.newContext({ viewport: { width: SIZE[0], height: SIZE[1] }, deviceScaleFactor: 1, serviceWorkers: 'block', recordVideo: { dir, size: { width: SIZE[0], height: SIZE[1] } } });
  const tab = await ctx.newPage();
  const view = JSON.parse(readFileSync(PLAN, 'utf8')).views[0];
  const shot = cameraShot({ fixed: { position: view.from, target: view.at, fov: view.fov } }, 1800, SIZE[0] / SIZE[1]);
  await tab.route((u) => u.pathname === '/__lv/shot.json', (r) => r.fulfill({ contentType: 'application/json', body: JSON.stringify(shot) }));
  await tab.goto(takeUrl(page, { hour: '12:00', shot: true }) + '&sound=1', { waitUntil: 'domcontentloaded' });
  await tab.waitForFunction(worldArrived, null, { timeout: 240_000 });
  await tab.waitForFunction(() => !!window.__soulsShot, null, { timeout: 30_000 });
  await tab.evaluate(() => window.__soulsShot.play());
  // a real gesture loads the page's sound (#6854): a key, not a click, which would select whatever stands there
  await tab.keyboard.press('Shift');
  await tab.waitForFunction(() => !!window.__edenSound, null, { timeout: 30_000 });
  log('page: on the band view');
  const canvas = tab.locator('canvas[aria-label="Live 3D view of the world"]');
  // #6832: the clip with the page's own sound: the world's canvas and the soundscape's output (`__edenSound.tap()`) in
  // one in-page recorder, its chunks posted here (Playwright's video has no sound)
  let clip = null;
  await tab.route((u) => u.pathname === '/__band/chunk', async (r) => { if (clip) appendFileSync(clip, r.request().postDataBuffer() ?? Buffer.alloc(0)); await r.fulfill({ status: 204 }); });
  return {
    still: (file) => canvas.screenshot({ path: file }),
    /** A2 (#6484): the tune rows the page hears now (thing, row, piece, link ends, gain) and the notes it scheduled. */
    sound: () => tab.evaluate(() => { const s = window.__edenSound; s?.unlock?.(); const st = s?.state?.(); return { ctx: st?.ctx ?? null, rows: st?.tunes?.rows ?? [], notes: s?.tuneLog?.() ?? [] }; }),
    /** Frames the page drew per second over 2 s: a reading under 55 is a page too slow to measure timing on. */
    fps: () => tab.evaluate(() => new Promise((ok) => { let n = 0; const t0 = performance.now(); const f = () => { n++; if (performance.now() - t0 < 2000) requestAnimationFrame(f); else ok(Math.round((n * 1000) / (performance.now() - t0))); }; requestAnimationFrame(f); })),
    /** Starts the clip with sound (`file`, webm); `stop` ends it once every chunk is written. */
    async record(file) {
      clip = file; writeFileSync(file, '');
      await tab.evaluate(() => {
        const c = document.querySelector('canvas[aria-label="Live 3D view of the world"]'), stream = c.captureStream(60);
        for (const t of window.__edenSound.tap()?.getAudioTracks() ?? []) stream.addTrack(t);
        const rec = new MediaRecorder(stream, { mimeType: 'video/webm;codecs=vp8,opus', videoBitsPerSecond: 8e6, audioBitsPerSecond: 192_000 });
        let chain = Promise.resolve();
        rec.ondataavailable = (e) => { if (e.data.size) { const d = e.data; chain = chain.then(() => fetch('/__band/chunk', { method: 'POST', body: d })); } };
        rec.start(500);
        window.__bandStop = () => new Promise((ok) => { rec.onstop = () => chain.then(ok); rec.stop(); });
      });
    },
    stop: () => tab.evaluate(() => window.__bandStop?.()),
    async close() { const v = tab.video(); await ctx.close(); await browser.close(); return v ? v.path() : null; },
  };
}

/** An act's answer once it has ended: an `act --wait` still `running` after the client's minute (a long walk) is followed
 *  by `receipt <sequence>` until the world answers it (done or refused), so the next act is not sent before it. */
async function ended(seat, answer, limitS = 300) {
  const seq = answer?.receipt?.sequence ?? answer?.sequence;
  for (let t0 = Date.now(); answer?.phase === 'running' && Date.now() - t0 < limitS * 1000;) {
    await sleep(3000);
    const r = (await seat.cli('receipt', String(seq))).receipt;
    const last = r?.answers?.at(-1);
    if (r && !r.going && last?.answer === 'receipt') answer = { ...answer, phase: 'done', receipt: r };
    else if (last?.answer === 'refused') answer = { ...answer, phase: 'refused', code: last.reason, receipt: r };
  }
  return { phase: answer?.phase ?? (answer?.ok ? 'done' : 'refused'), code: answer?.code ?? null };
}

/** Whether a seat heard `line` since its last read (its `heard` events). */
const heard = async (seat, line) => ((await seat.cli('wait', '--for', '3')).events ?? []).some((e) => e.kind === 'heard' && e.words === line);

/** Outside the music room's front door (world metres), where each seat first walks: the hall is ~110 m from the start. */
const DOOR = [97.3, 58.2];
/** Where the bystander goes for the measured line: 30 m north of the door, out of a say's 20 m. */
const AWAY = [97.3, 28.0];

export async function run({ tune = 'night_train', playS = 60, withPage = true, hold = false } = {}) {
  const dir = join(REPO_ROOT, '.local/band', new Date().toISOString().replace(/[:.]/g, '-'));
  mkdirSync(join(dir, 'shots'), { recursive: true });
  const log = (s) => process.stderr.write(`band: ${s}\n`);
  const eden = await startEden({ dir, n: 7, dress: false, log });
  const out = { tune, players: [], leader: null, listeners: [], hearing: null, looks: {}, ended: null };
  let tab = null;
  try {
    const { seats } = eden;
    const band = await find(seats[LEADER], 'band stand', 'eden:band');
    if (!band) throw Error('no band stand found');
    out.band = band.id;
    if (withPage) tab = await pageOn(eden.world.page, dir, log);
    // everyone walks to the hall's door first, together, each to its end
    await Promise.all(seats.map(async (s, k) => ended(s, await s.cli('walk', `${DOOR[0] - 0.5 * (k % 3)},${DOOR[1] - 0.6 * Math.floor(k / 3)}`, '--wait'))));
    log('all at the door');
    // A4's check is shown to work first: at the door, before anyone has joined, the bystander hears a line the
    // leader-to-be says (its `heard` event is found)
    await Promise.all(seats.map((s) => s.cli('wait', '--for', '1')));
    const probe = 'Can everyone hear me at the back?';
    await seats[LEADER].cli('say', probe);
    await sleep(3000);
    const control = { line: probe, bystanderHeard: await heard(seats[BYSTANDER], probe) };
    log(`check: the bystander heard the leader's first line at the door: ${control.bystanderHeard}`);
    // the players: sit at (or take up) an instrument and play it, each act to its end
    await Promise.all(PLAYERS.map(async (p, k) => {
      const seat = seats[k], thing = await find(seat, p.words, p.kind);
      const row = { seat: seat.name, instrument: p.kind, id: thing?.id ?? null, acts: [] };
      for (const a of p.acts) row.acts.push({ act: a, ...(await ended(seat, await seat.cli('act', `${a}:${thing?.id}`, '--wait'))) });
      out.players[k] = row;
    }));
    // #6832: before anyone joins, each instrument played alone is heard playing its own tune rows (`solo-with-sound.webm`)
    if (tab) {
      await tab.sound(); await tab.record(join(dir, 'solo-with-sound.webm')); await sleep(10_000);
      out.solo = await tab.sound(); await tab.stop(); log(`sound, played alone: ${JSON.stringify(out.solo.rows)}`);
    }
    // then each joins the band
    await Promise.all(PLAYERS.map(async (p, k) => {
      const seat = seats[k], row = out.players[k];
      row.join = await seat.cli('join', band.id, 'player');
      log(`${seat.name}: ${p.kind} ${JSON.stringify(row.acts)} join ${row.join.ok}`);
    }));
    const lead = seats[LEADER];
    out.leader = { seat: lead.name, join: await lead.cli('join', band.id, 'leader') };
    for (const i of LISTENERS) out.listeners.push({ seat: seats[i].name, join: await seats[i].cli('join', band.id, 'listener') });
    log(`leader ${out.leader.join.ok}, listeners ${out.listeners.map((l) => `${l.join.ok}${l.join.seat ? ' ' + l.join.seat.split('/').pop() : ' ' + (l.join.code ?? '')}`).join(', ')}`);
    out.call = await lead.cli('act', `call_tune:${band.id}`, `tune=${tune}`, '--wait');
    out.countIn = await lead.cli('act', `count_in:${band.id}`, '--wait');
    out.looks.leader = await lead.cli('look');
    out.looks.player = await seats[0].cli('look');
    // A4: the bystander goes 30 m away; the leader's measured line is looked for in every seat's events
    const bystander = seats[BYSTANDER], others = seats.filter((s) => s !== lead);
    await Promise.all(others.filter((s) => s !== bystander).map((s) => s.cli('wait', '--for', '1')));
    control.walk = await ended(bystander, await bystander.cli('walk', AWAY.join(','), '--wait'));
    const line = 'Two bars, then the chorus.';
    await lead.cli('say', line);
    await sleep(3000);
    const rows = {};
    for (const s of others) rows[s.name] = { heard: await heard(s, line), metres: (await find(s, 'band stand', 'eden:band'))?.metres ?? null, member: s !== bystander };
    out.hearing = { control, line, seats: rows };
    log(`hearing: control ${JSON.stringify(control)}; ${JSON.stringify(rows)}`);
    const t0 = Date.now();
    if (tab) await tab.sound(); // the audio clock starts on the page's first gesture
    if (tab) await tab.record(join(dir, 'band-with-sound.webm')); // from the band playing to a few seconds after its end
    for (const at of [20, 45].filter((s) => s < playS)) { await sleep(Math.max(0, t0 + at * 1000 - Date.now())); if (tab) await tab.still(join(dir, 'shots', `band-playing-${at}.png`)); }
    if (tab) out.sound = { playing: await tab.sound(), fps: await tab.fps() };
    await sleep(Math.max(0, t0 + playS * 1000 - Date.now()));
    out.ended = await lead.cli('act', `end_tune:${band.id}`, '--wait');
    // #6832: how long after the end's answer the page still hears the band's row (polled every 100 ms, up to 5 s)
    if (tab) { const t1 = Date.now(), key = (r) => r.ends !== null; while (Date.now() - t1 < 5000 && (await tab.sound()).rows.some(key)) await sleep(100); out.sound.silentAfterMs = Date.now() - t1; log(`the band's row went silent ${out.sound.silentAfterMs} ms after end_tune answered`); }
    if (tab) { await sleep(1000); out.sound.ended = await tab.sound(); log(`fps ${out.sound.fps}; sound: playing ${JSON.stringify(out.sound.playing.rows)}; a second after the end ${JSON.stringify(out.sound.ended.rows)}`); }
    await sleep(5000);
    if (tab) { await tab.still(join(dir, 'shots', 'band-ended.png')); await tab.stop(); }
    out.after = await seats[0].cli('look');
  } finally {
    if (tab) out.video = await tab.close().catch((e) => String(e));
    writeFileSync(join(dir, 'band.json'), JSON.stringify(out, null, 1));
    log(`record: ${join(dir, 'band.json')}`);
    if (hold) { log('holding: Ctrl-C to stop'); await new Promise(() => setInterval(() => {}, 1 << 30)); }
    await eden.stop();
  }
  return out;
}

if (isMain(import.meta.url)) {
  const args = process.argv.slice(2), flag = (k) => { const i = args.indexOf(`--${k}`); return i >= 0 ? args[i + 1] : undefined; };
  run({ tune: flag('tune') ?? 'night_train', playS: Number(flag('play-s') ?? 60), withPage: !args.includes('--no-page'), hold: args.includes('--hold') })
    .then(() => process.exit(0), (e) => { process.stderr.write(`band: ${e.stack ?? e}\n`); process.exit(1); });
}
