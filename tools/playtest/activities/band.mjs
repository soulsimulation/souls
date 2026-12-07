#!/usr/bin/env node
// A band in Eden's music room (#6484): three policy seats sit at the piano, the drum kit and the guitar and play,
// then join the band stand as players; a fourth takes the stand as leader, calls a tune and counts in; two more sit
// down as listeners; a seventh stands in the hall as a bystander. The leader says one line (who hears it), the band
// plays, the leader ends the tune.
//
//   node tools/playtest/activities/band.mjs [--tune <name>] [--play-s <s>] [--no-page] [--hold]
//
// One local Eden with every showcase plan applied (measure.mjs `startEden`: the band plan places the stand and a drum
// kit), each seat the pinned client as an agent downloads it. Every command and its answer go to
// `<run>/commands.jsonl`; the facts the issue's acceptance reads to `<run>/band.json`. With the page (default) one
// browser holds the band view and records the run (`<run>/page.webm`, 1280x720) with stills at 20 s and 45 s of
// playing. Fake minds only, loopback only; the run folder is `.local/band/<time>/` (private: local addresses).
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { join, resolve } from 'node:path';
import { isMain } from '../../lib/is-main.mjs';
import { REPO_ROOT } from '../../lib/paths.mjs';
import { sleep } from '../lib/clock.mjs';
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
  const chromium = createRequire(resolve(REPO_ROOT, 'mars/viewer/package.json'))('@playwright/test').chromium;
  const args = ['--ignore-gpu-blocklist', '--autoplay-policy=no-user-gesture-required'];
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
  log('page: on the band view');
  const canvas = tab.locator('canvas[aria-label="Live 3D view of the world"]');
  return {
    still: (file) => canvas.screenshot({ path: file }),
    async close() { const v = tab.video(); await ctx.close(); await browser.close(); return v ? v.path() : null; },
  };
}

export async function run({ tune = 'night_train', playS = 60, withPage = true, hold = false } = {}) {
  const dir = join(REPO_ROOT, '.local/band', new Date().toISOString().replace(/[:.]/g, '-'));
  mkdirSync(join(dir, 'shots'), { recursive: true });
  const log = (s) => process.stderr.write(`band: ${s}\n`);
  const eden = await startEden({ dir, n: 7, dress: false, log });
  const out = { tune, players: [], leader: null, listeners: [], heard: {}, looks: {}, ended: null };
  let tab = null;
  try {
    const { seats } = eden;
    const band = await find(seats[LEADER], 'band stand', 'eden:band');
    if (!band) throw Error('no band stand found');
    out.band = band.id;
    if (withPage) tab = await pageOn(eden.world.page, dir, log);
    // the players: sit at (or take up) an instrument and play it, then join the band
    for (const [k, p] of PLAYERS.entries()) {
      const seat = seats[k], thing = await find(seat, p.words, p.kind);
      const row = { seat: seat.name, instrument: p.kind, id: thing?.id ?? null, acts: [] };
      for (const a of p.acts) row.acts.push({ act: a, answer: (await seat.cli('act', `${a}:${thing?.id}`, '--wait')).ok ?? null });
      row.join = await seat.cli('join', band.id, 'player');
      out.players.push(row);
      log(`${seat.name}: ${p.kind} ${JSON.stringify(row.acts)} join ${row.join.ok}`);
    }
    const lead = seats[LEADER];
    out.leader = { seat: lead.name, join: await lead.cli('join', band.id, 'leader') };
    for (const i of LISTENERS) out.listeners.push({ seat: seats[i].name, join: await seats[i].cli('join', band.id, 'listener') });
    await seats[BYSTANDER].cli('walk', 'Band stand', '--wait');
    out.call = await lead.cli('act', `call_tune:${band.id}`, `tune=${tune}`, '--wait');
    out.countIn = await lead.cli('act', `count_in:${band.id}`, '--wait');
    out.looks.leader = await lead.cli('look');
    out.looks.player = await seats[0].cli('look');
    // A4: one line from the leader, and who hears it
    const line = 'Two bars, then the chorus.';
    await lead.cli('say', line);
    await sleep(3000);
    for (const s of seats) if (s !== lead) out.heard[s.name] = JSON.stringify(await s.cli('wait', '--for', '2')).includes(line);
    const t0 = Date.now();
    for (const at of [20, 45]) { await sleep(Math.max(0, t0 + at * 1000 - Date.now())); if (tab) await tab.still(join(dir, 'shots', `band-playing-${at}.png`)); }
    await sleep(Math.max(0, t0 + playS * 1000 - Date.now()));
    out.ended = await lead.cli('act', `end_tune:${band.id}`, '--wait');
    await sleep(5000);
    if (tab) await tab.still(join(dir, 'shots', 'band-ended.png'));
    out.after = await seats[0].cli('look');
  } finally {
    if (tab) out.video = await tab.close().catch((e) => String(e));
    writeFileSync(join(dir, 'band.json'), JSON.stringify(out, null, 1));
    log(`record: ${join(dir, 'band.json')}`);
    if (hold) { log('holding: Ctrl-C to stop'); await new Promise((ok) => process.once('SIGINT', ok)); }
    await eden.stop();
  }
  return out;
}

if (isMain(import.meta.url)) {
  const args = process.argv.slice(2), flag = (k) => { const i = args.indexOf(`--${k}`); return i >= 0 ? args[i + 1] : undefined; };
  run({ tune: flag('tune') ?? 'night_train', playS: Number(flag('play-s') ?? 60), withPage: !args.includes('--no-page'), hold: args.includes('--hold') })
    .then(() => process.exit(0), (e) => { process.stderr.write(`band: ${e.stack ?? e}\n`); process.exit(1); });
}
