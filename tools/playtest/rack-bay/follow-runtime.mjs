#!/usr/bin/env node
import {waitForFilmArt} from './film-ready.mjs';
import {launchFilmBrowser, filmBrowserBackend} from './film-browser.mjs';
// A pinned ordinary-world follower scene. It never builds artifacts or repairs the world.
import {existsSync, readFileSync, writeFileSync, appendFileSync} from 'node:fs';
import {join} from 'node:path';
import {evidenceJson} from './evidence-json.mjs';
import {pathToFileURL} from 'node:url';
import {execFileSync} from 'node:child_process';
import {REPO_ROOT} from '../../lib/paths.mjs';
import {isMain} from '../../lib/is-main.mjs';
import {localOutputPath, localRuntime} from './input-path.mjs';
import {prebuiltArtifacts} from './build-artifacts.mjs';
import {focusedPin} from './focused-pin.mjs';
import {filmBodies, verifyFilmBody, filmVideo} from './film-contract.mjs';
import {runFollowScene} from './follow-case.mjs';
import {observePublicStream} from './public-capture.mjs';
import {beginPhysicalMeasurement, observerExecutable, startPublicObserver} from './physical-observer.mjs';
import {startLocalPage} from './local-page.mjs';
import {pairSeat} from '../arena/new-engine/seat.mjs';
import {streamViewer, closeViewers, pageKey} from '../observer/new-engine/stream.mjs';

export async function main(argv = process.argv.slice(2)) {
  const opt = name => {const i = argv.indexOf('--' + name); return i < 0 ? undefined : argv[i + 1];};
  const artifacts = prebuiltArtifacts(REPO_ROOT, {bin: opt('bin'), pkg: opt('pkg')});
  const pin = focusedPin(REPO_ROOT, opt('artifact-pin'), artifacts);
  const executable = observerExecutable(REPO_ROOT, opt('observer'));
  const bodiesDir = localOutputPath(REPO_ROOT, opt('bodies'));
  const bodies = filmBodies(JSON.parse(readFileSync(localOutputPath(REPO_ROOT, join(bodiesDir, 'bodies.json')))), opt('body-presets'), 3);
  const output = localOutputPath(REPO_ROOT, opt('dir'));
  if (existsSync(output)) throw Error('focused follow output already exists');
  const {dir, env} = localRuntime(REPO_ROOT, output); Object.assign(process.env, env);
  writeFileSync(join(dir, 'artifact-pin.json'), pin.manifest);
  let run, viewer, capture, observer, browser, context, video, measurement;
  const seats = {}, observations = [], pageErrors = [];
  try {
    const {StreamPlayer} = await import(pathToFileURL(join(artifacts.pkg, 'replica.js')).href);
    capture = observePublicStream(StreamPlayer);
    run = await startLocalPage({root:REPO_ROOT,pin,artifacts,template: 'worlds/templates/empty/genesis.json', facts: 'worlds/templates/empty/facts.json', dir: join(dir, 'world'), history: true, bodies: bodiesDir});
    viewer = await streamViewer({world: run.world, pkg: artifacts.pkg});
    for (const [i, label] of ['leader', 'follower', 'stranger'].entries()) {
      const seat = await pairSeat({world: run.world, dir: join(dir, 'seats'), label, owner: 'owner-' + label, pkg: artifacts.pkg});
      seats[label] = seat;
      const born = await seat.join();
      if (!born.answer?.ok || born.answer.phase === 'refused' || !born.body) throw Error('focused follow birth refused');
      const worn = await seat.cli('wear', bodies[i].preset);
      if (!worn?.ok || worn.phase === 'refused' || !await viewer.until(() => verifyFilmBody(viewer.nodes.get(pageKey(born.body)), bodies[i]))) throw Error('focused follow BODY revision unavailable');
    }
    observer = startPublicObserver({root: REPO_ROOT, executable, worldDir: join(run.world.dir, 'world'), output: dir, anchorBody: seats.leader.info().body, env});
    const positions = () => Object.fromEntries(Object.entries(seats).map(([name, seat]) => [name, viewer.nodes.get(pageKey(seat.info().body))?.pos]));
    const result = await runFollowScene({seats,
      begin: async () => {
        browser = await launchFilmBrowser(REPO_ROOT, opt('browser-cache'));
        context = await browser.newContext({viewport: {width: 1280, height: 720}, ...(argv.includes('--record') ? {recordVideo: {dir: join(dir, 'video'), size: {width: 1280, height: 720}}} : {})});
        const page = await context.newPage(); video = page.video();
        page.on('pageerror', error => {pageErrors.push(error.message); writeFileSync(join(dir, 'page-errors.json'), evidenceJson(pageErrors));});
        await page.goto(`${run.page}?hour=12:00&eye=10,6,10&at=2,1,2`);
        await waitForFilmArt(page);
        writeFileSync(join(dir, 'browser-backend.json'), JSON.stringify(await filmBrowserBackend(page)));
        measurement=await beginPhysicalMeasurement({observer,capture,
          retain:event=>appendFileSync(join(dir,'public-capture.jsonl'),JSON.stringify(event)+'\n'),
          saveSetup:setup=>writeFileSync(join(dir,'physical-setup.json'),evidenceJson(setup))});
      },
      observe: async () => {
        if (viewer.errors.length || pageErrors.length) throw Error('focused follow public page or stream failed');
        const events = capture.drain();
        for (const event of events) appendFileSync(join(dir, 'public-capture.jsonl'), JSON.stringify(event) + '\n');
        const sample = {physical: await observer.observe(events), positions: positions()}; observations.push(sample); return sample;
      },
    });
    pin.check();
    let film;
    if (video) {
      await context.close(); context = null;
      const probe = JSON.parse(execFileSync('ffprobe', ['-v', 'error', '-select_streams', 'v:0', '-show_entries', 'stream=width,height,avg_frame_rate', '-of', 'json', await video.path()], {encoding: 'utf8'}));
      film = {...filmVideo(probe.streams?.[0]), bodies};
    }
    const first = observations[0]?.positions, last = observations.at(-1)?.positions;
    const present = observations.every(s => Object.values(s.positions).every(p => Array.isArray(p) && p.length === 3));
    const moved = present && JSON.stringify(first.follower) !== JSON.stringify(last.follower);
    const strangerStayed = present && observations.every(s => JSON.stringify(s.positions.stranger) === JSON.stringify(first.stranger));
    const pass = moved && strangerStayed && observations.every(s => s.physical.proved && s.physical.faults.length === 0);
    writeFileSync(join(dir, 'focused-follow.json'), evidenceJson({...result, pass, moved, strangerStayed, bodies, film, measurement, pageChecked: true}));
    return pass ? 0 : 4;
  } finally {
    await observer?.close(); capture?.close(); await context?.close(); await browser?.close();
    for (const seat of Object.values(seats)) await seat.stop();
    closeViewers(); await run?.stop();
  }
}
if (isMain(import.meta.url)) main().then(code => {process.exitCode = code;}).catch(() => {console.error('focused follow failed; inspect ignored local evidence'); process.exitCode = 1;});
