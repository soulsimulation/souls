import {waitForFilmArt} from './film-ready.mjs';
import {launchFilmBrowser, filmBrowserBackend} from './film-browser.mjs';
import {readFilmTrack, routeFilmTrack, startFilmTrack} from './film-track.mjs';
// Local joined-build runtime. Setup may create and propose; measured builders
// send one activity:join each. Everything afterward is observation.
import {existsSync, mkdirSync, readFileSync, writeFileSync, appendFileSync} from 'node:fs';
import {join} from 'node:path';
import {evidenceJson} from './evidence-json.mjs';
import {execFileSync} from 'node:child_process';
import {filmBodies, verifyFilmBody, filmVideo} from './film-contract.mjs';
import {pathToFileURL} from 'node:url';
import {REPO_ROOT} from '../../lib/paths.mjs';
import {localOutputPath, localRuntime} from './input-path.mjs';
import {runJoinedBuild, filledPlaces} from './build-case.mjs';
import {sendBuildAct} from './build-request.mjs';
import {prebuiltArtifacts} from './build-artifacts.mjs';
import {observePlayer, observePublicStream} from './public-capture.mjs';
import {readCrewStarts, positionCrew} from './crew-starts.mjs';
import {beginPhysicalMeasurement, observerExecutable, physicalVerdict, startPublicObserver, invariantFields} from './physical-observer.mjs';
import {focusedFrame} from './focused-frame.mjs';
import {focusedPin, sha256} from './focused-pin.mjs';
import {setupParts} from './build-setup.mjs';
import {fixtureReaderPin, checkPreparedFixture} from './fixture-preparation.mjs';
import {makePlan, PRESETS} from './make-plan.mjs';
import {V1_BUILD_CASES, v1BuildPlan, seedV1BuildPlan} from './v1-build-plan.mjs';
import {TEMPLATE, FACTS, ROW, CAMERAS, preserveBuildFailure, safeBuildFailure, waitForBuildViewer} from './first-build.mjs';
import {pairCreator, groundOf} from './rack-bay.mjs';
import {holdersOf} from './holders.mjs';
import {readWorldLog} from './world-log.mjs';
import {namesInSource} from './raise-check.mjs';
import {libraryKinds} from '../../entry/plan.mjs';
import {startLocalPage} from './local-page.mjs';
import {pairSeat} from '../arena/new-engine/seat.mjs';
import {streamViewer, closeViewers, clientKey, pageKey} from '../observer/new-engine/stream.mjs';
import {decode} from '../../../apps/web/src/v2-engine/source/profile.ts';

const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));
const plain = kind => String(kind).split('@')[0];
const requireOk = answer => { if (!answer?.ok || answer.phase === 'refused') throw new Error('joined-build setup refused'); return answer; };

async function carryKind(viewer, pkg) {
  const {readPointer} = await import(pathToFileURL(join(pkg, 'replica.js')).href);
  const get = async url => {
    const response = await fetch(url, {signal: AbortSignal.timeout(10_000)});
    if (!response.ok) throw new Error('public stream header unavailable');
    return new Uint8Array(await response.arrayBuffer());
  };
  const pointer = JSON.parse(readPointer(await get(new URL('pointer', viewer.stream))));
  const header = decode(await get(new URL(`../../../headers/${pointer.header}`, viewer.stream)));
  const matches = (header.get(6) ?? []).filter(kind => kind.startsWith('mars:carry_activity@'));
  if (matches.length !== 1) throw new Error('public stream must name one carry activity kind');
  return matches[0];
}

export async function main(argv = process.argv.slice(2)) {
  const preparationOnly = argv.includes('--prepare-only');
  if (preparationOnly && argv.includes('--record')) throw Error('recording and preparation-only cannot be combined');
  const opt = (name, fallback) => { const i = argv.indexOf(`--${name}`); return i < 0 ? fallback : argv[i + 1]; };
  const preset = opt('case', 'single_bay'), count = Number(opt('crew', '4'));
  const seconds = Number(opt('seconds', '900'));
  if (!Number.isFinite(seconds) || seconds <= 0) throw new Error('invalid joined-build deadline');
  if (![...Object.keys(V1_BUILD_CASES), 'one_wall', 'focused_frame'].includes(preset) || !Number.isInteger(count) || count < 1) throw new Error('invalid joined-build case');
  if(argv.includes('--crew-starts')&&!opt('crew-starts'))throw Error('crew starts file missing');
  const crewStarts=readCrewStarts(REPO_ROOT,opt('crew-starts'),count);
  // Refuse unavailable staging before artifacts, world creation or Soul commands.
  const staged = preset === 'focused_frame' ? null : setupParts(preset, null);
  const selection = Object.hasOwn(V1_BUILD_CASES, preset) ? v1BuildPlan(preset) : null;
  const recording = argv.includes('--record');
  if (opt('camera-track') && !recording) throw Error('film camera track requires recording');
  const cameraTrack = readFilmTrack(REPO_ROOT, opt('camera-track'));
  const bodiesDir = opt('bodies') ? localOutputPath(REPO_ROOT, opt('bodies')) : undefined;
  const bodies = filmBodies(opt('body-presets') ? JSON.parse(readFileSync(localOutputPath(REPO_ROOT, join(bodiesDir ?? '', 'bodies.json')))) : null, opt('body-presets'), count + 1);
  const artifacts = prebuiltArtifacts(REPO_ROOT, {bin: opt('bin'), pkg: opt('pkg')});
  const {pkg} = artifacts;
  const executable = observerExecutable(REPO_ROOT, opt('observer'));
  const output = localOutputPath(REPO_ROOT, opt('dir', ''));
  if (existsSync(output)) throw new Error('joined-build output already exists');
  const {dir, env} = localRuntime(REPO_ROOT, output);
  Object.assign(process.env, env);
  const pin = focusedPin(REPO_ROOT, opt('artifact-pin'), artifacts);
  writeFileSync(join(dir, 'artifact-pin.json'), pin.manifest);
  if (cameraTrack) writeFileSync(join(dir, 'camera-track.json'), cameraTrack.bytes);
  if (crewStarts) writeFileSync(join(dir,'crew-starts-input.json'),crewStarts.bytes);
  const fixturePin = selection ? fixtureReaderPin({root:REPO_ROOT,file:opt('fixture-pin'),executable,engineHead:JSON.parse(pin.manifest).engineHead}) : null;
  const focus = preset === 'focused_frame' ? focusedFrame({frame: pin.frame, bay: JSON.parse(readFileSync(join(pin.checkout, 'content/kinds/construction/deck_bay.json')))}) : null;
  if (focus && count !== focus.crew) throw Error('focused frame requires two join-only builders');
  const plan = focus?.plan ?? selection?.plan ?? makePlan(PRESETS.one_wall);
  const slots = Object.keys(plan.slots), kinds = libraryKinds(pin.checkout);
  if (selection) {
    seedV1BuildPlan({root: REPO_ROOT, dir, checkout: pin.checkout, selection});
    kinds.set(plan.kind, plan);
  }
  if (focus) {
    const entries = join(dir, 'world/world/seed/entries'); mkdirSync(entries, {recursive: true});
    const seeded = JSON.parse(readFileSync(join(pin.checkout, 'content/kinds/construction/rack_upright_12ft.json')));
    if (JSON.stringify(seeded) !== JSON.stringify(focus.frame)) throw Error('focused frame differs from pinned seeded entry');
    writeFileSync(join(entries, 'focused-plan.json'), JSON.stringify(focus.plan));
    kinds.set(focus.frame.kind, focus.frame); kinds.set(plan.kind, plan);
    writeFileSync(join(dir, 'derived-entries.json'), JSON.stringify({frame: sha256(JSON.stringify(focus.frame)), plan: sha256(JSON.stringify(plan))}));
  }
  const slotMm = (kind, n) => Object.values(kinds.get(kind)?.slots ?? {})[n - 1]?.at_mm ?? null;
  const seats = [], setupActors = ['setup-proposer'];
  let run, viewer, god, browser, context, capture, observer, video, measurement, filmPage, poses;
  const crewArrivals=[];
  const invariants = [];
  const samples = [], codes = namesInSource();
  return preserveBuildFailure(async () => {
    const {StreamPlayer} = await import(pathToFileURL(join(pkg, 'replica.js')).href);
    capture = observePublicStream(StreamPlayer);
    if (crewStarts) poses=observePlayer(StreamPlayer);
    run = await startLocalPage({root:REPO_ROOT,pin,artifacts,template: TEMPLATE, facts: FACTS, dir: join(dir, 'world'), history: !!focus, ...(bodiesDir ? {bodies: bodiesDir} : {})});
    viewer = await streamViewer({world: run.world, pkg});
    const born = async label => {
      const seat = await pairSeat({world: run.world, dir: join(dir, 'seats'), label, owner: `owner-${label}`, pkg});
      seats.push(seat);
      const birth = await seat.join(); requireOk(birth.answer);
      if (!birth.body) throw new Error('world birth has no public body');
      if (bodies) {
        const body = bodies[seats.length - 1];
        requireOk(await seat.cli('wear', body.preset));
        await waitForBuildViewer(viewer, () => verifyFilmBody(viewer.nodes.get(pageKey(birth.body)), body),
          'film BODY revision missing from public stream');
      }
      seat.act = req => sendBuildAct(seat, req);
      return seat;
    };
    const proposer = await born(setupActors[0]);
    requireOk(await proposer.cli('walk', '-6,-6', '--wait'));
    let ground;
    if (crewStarts) {
      god=await pairCreator({world:run.world,worldDir:run.world.dir,dir,pkg});
      ground=await groundOf(god);
      if(!ground)throw Error('setup ground unavailable');
    }
    const participants = [];
    for (let i = 0; i < count; i++) {
      const seat = await born(`builder-${i + 1}`);
      if (crewStarts) await positionCrew({seat,viewer,read:()=>decode(poses.read()),ground,row:ROW,
        station:crewStarts.stations[i],ordinal:i+1,save:arrival=>{
          crewArrivals.push(arrival);
          writeFileSync(join(dir,'crew-starts.json'),evidenceJson({sha256:crewStarts.sha256,arrivals:crewArrivals}));
        }});
      participants.push({name: seat.label, command: (verb, activity) => {
        if (verb !== 'join') throw new Error('only joining is authorized during the measured build');
        return seat.act({op: 'act', verb: 'activity:join', target: activity, params: {}});
      }});
    }
    god ??= await pairCreator({world: run.world, worldDir: run.world.dir, dir, pkg});
    ground ??= await groundOf(god);
    if (!ground) throw new Error('setup ground unavailable');
    const place = async op => {
      const before = new Set(viewer.nodes.keys());
      requireOk(await god('batch', JSON.stringify([{...op, name: 1}])));
      let created;
      await waitForBuildViewer(viewer, () => {
        const fresh = [...viewer.nodes.values()].filter(n => !before.has(n.id) && plain(n.kind) === op.kind);
        if (fresh.length === 1) created = fresh[0].id;
        return !!created;
      }, 'creator placement missing from public stream');
      return created;
    };
    const planId = await place({op: 'place', kind: plan.kind, in: ground, at: [ROW[0], 0, ROW[1]], title: 'joined build'});
    const expected = new Map();
    for (const part of focus ? [{place: 'upright_a', op: {...focus.part, in: ground}}] : staged.map(part => ({...part, op: {...part.op, in: ground}}))) expected.set(part.place, await place(part.op));
    await god.quit(); god = null;
    await proposer.act({op: 'act', verb: 'activity:propose', target: clientKey(planId), params: {1: await carryKind(viewer, pkg)}});
    let activity;
    await waitForBuildViewer(viewer, () => {
      activity = [...viewer.nodes.values()].find(n => n.parent === planId && plain(n.kind) === 'mars:carry_activity')?.id;
      return !!activity;
    }, 'proposed build missing from public stream');
    observer = startPublicObserver({root: REPO_ROOT, executable, worldDir: join(run.world.dir, 'world'), output: dir, anchorBody: proposer.info().body, env});
    if (recording) {
      browser = await launchFilmBrowser(REPO_ROOT, opt('browser-cache'));
      context = await browser.newContext({viewport: {width: 1280, height: 720}, recordVideo: {dir: join(dir, 'video'), size: {width: 1280, height: 720}}});
      const page = await context.newPage(), [eye, at] = cameraTrack
        ? [cameraTrack.shot.track.samples[0].position.join(','), cameraTrack.shot.track.samples[0].target.join(',')]
        : CAMERAS.wide;
      filmPage = page;
      await routeFilmTrack(page, cameraTrack);
      video = page.video();
      await page.goto(`${run.page}?hour=12:00&eye=${eye}&at=${at}${cameraTrack ? '&shot=1&track=/__rack/shot.json' : ''}`);
      await waitForFilmArt(page);
      writeFileSync(join(dir, 'browser-backend.json'), JSON.stringify(await filmBrowserBackend(page)));
      await sleep(8000);
    }
    const result = await runJoinedBuild({participants, preparationOnly,
      prepare: async () => {
        const setupEvents=[];
        const fixtureCapture={drain(){const events=capture.drain();setupEvents.push(...events);return events;}};
        measurement=await beginPhysicalMeasurement({observer,capture:fixtureCapture,
          retain:event=>appendFileSync(join(dir,'public-capture.jsonl'),JSON.stringify(event)+'\n'),
          saveSetup:setup=>writeFileSync(join(dir,'physical-setup.json'),evidenceJson(setup))});
        if (selection) measurement.fixture=checkPreparedFixture({root:REPO_ROOT,executable,pin:fixturePin,worldDir:join(run.world.dir,'world'),
          output:dir,events:[...setupEvents,measurement.marker],anchorBody:proposer.info().body,ground,planId,stocks:[...expected],selection,env});
        if (cameraTrack) await startFilmTrack(filmPage);
        return {activity: clientKey(activity), setupActors, places: slots};
      },
      timeoutMs: seconds * 1000,
      record: sample => samples.push(sample),
      observe: async () => {
        if (viewer.errors.length) throw new Error('public stream observation failed');
        const log = readWorldLog(readFileSync(localOutputPath(REPO_ROOT, join(run.world.dir, 'world/log'))), {codes});
        if (!log.read) throw new Error('world log observation failed');
        const events = capture.drain();
        for (const event of events) appendFileSync(join(dir, 'public-capture.jsonl'), `${JSON.stringify(event)}\n`);
        const physical = await observer.observe(events);
        invariants.push(physical);
        return {filled: filledPlaces(plan, planId, new Set(expected.values()), viewer.nodes), closeness: holdersOf(viewer.nodes, slotMm),
        waitReasons: log.refusals?.map(({code}) => code) ?? [],
        ...invariantFields(physical),landedOn:[...(log.passes?.landings??[]),...invariantFields(physical).landedOn]};
      },
    });
    if (preparationOnly) {
      writeFileSync(join(dir, 'preparation-only.json'), evidenceJson({...result, case: preset, planPin: selection?.pin ?? null, measurement}));
      return 0;
    }
    if (focus && result.pass) {
      // A real held interval stays on the same public stream; no further Soul commands.
      await sleep(10_000);
      const events = capture.drain();
      for (const event of events) appendFileSync(join(dir, 'public-capture.jsonl'), JSON.stringify(event) + '\n');
      invariants.push(await observer.observe(events));
      const held = holdersOf(viewer.nodes, slotMm).find(h => h.part === expected.get('upright_a') && h.how === 'standing');
      if (!held || held.counted !== 1) throw Error('focused frame has no public one-holder result');
      if (!existsSync(join(run.world.dir, 'world/history/header'))) throw Error('focused native history header unavailable');
      pin.check();
    }
    let film;
    if (video) {
      await context.close(); context = null;
      const path = await video.path();
      const probe = JSON.parse(execFileSync('ffprobe', ['-v', 'error', '-select_streams', 'v:0', '-show_entries', 'stream=width,height,avg_frame_rate', '-of', 'json', path], {encoding: 'utf8'}));
      film = {...filmVideo(probe.streams?.[0]), bodies};
      if (cameraTrack) film.camera = {sha256:cameraTrack.sha256,move:cameraTrack.shot.move,seconds:cameraTrack.shot.seconds,interface:'souls-shot/1'};
      writeFileSync(join(dir, 'film.json'), JSON.stringify(film, null, 2));
    }
    const physical = physicalVerdict(invariants);
    const report = {...result, pass: result.pass && physical.pass, faults:[...result.faults,...physical.faults], completion: result.pass, case: preset, planPin: selection?.pin ?? null, samples, invariants, film, measurement,
      coverage: {physical:'every complete captured public baseline and Part',continuousCarriedSupport:false,
        continuousCarriedGeometry:false,landingAbsenceProved:false},
      unproved: invariants.filter(sample => !sample.proved).map(sample => sample.unproved),
      setup: {birthBeforeMeasurement: true, proposalActor: setupActors[0], stagedParts: expected.size,
        ...(crewStarts?{crewStarts:{sha256:crewStarts.sha256,arrivals:crewArrivals}}:{})},
      publicNodes: [...viewer.nodes.values()]};
    writeFileSync(join(dir, 'joined-build.json'), evidenceJson(report));
    return report.pass ? 0 : report.faults.length ? 3 : 4;
  }, () => [
    () => observer?.close(), () => poses?.close(), () => capture?.close(),
    () => context?.close(), () => browser?.close(), () => god?.quit(),
    ...seats.map(seat => () => seat.stop()), () => closeViewers(), () => run?.stop(),
  ], (error, phase) => appendFileSync(join(dir, 'runtime-failures.jsonl'), JSON.stringify({phase, ...safeBuildFailure(error)}) + '\n'));
}
