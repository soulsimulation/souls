#!/usr/bin/env node
// Prepare only: no model starts, no measured interval starts, and no permission
// is inferred from elapsed time. The coordinator starts directors separately.
import { appendFileSync, existsSync, watch, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { openFixture } from './fixture.mjs';
import { catalog, outputFolder } from './run.mjs';
import { installBridge, prepareActor, stopActorCommands } from './actor.mjs';
import { runTimeline, timelinePlan, waitForJson } from './controller.mjs';
import { postTalk, publicStimuli } from './stimuli.mjs';
import { ownerReturn } from './owner.mjs';
import { lidAdapter } from './offline.mjs';
import { controlledDaemonOutage } from './outage.mjs';
import { fixtureCast } from './capacity.mjs';
import { multiPolicy, prepareMultiDirectors, closeMultiDirectors } from './multi.mjs';

export function sessionScene(sceneId, model, controlled = false) {
  const scene = catalog.scenes.find(s => s.id === sceneId);
  if (!scene || (!controlled && scene.timeline.some(event => event.kind !== 'owner-away'))) throw Error('Timed interventions require --controller.');
  if (!['gpt-6.1-terra', 'gpt-6.1-sol', 'gpt-6-astra'].includes(model)) throw Error('An explicit supported director model is required.');
  return scene;
}

export function calendarMinutes(scene) {
  if (scene.id === 'dinner-talk' || scene.id === 'cancelled-talk') return 15;
  return scene.id === 'direct-versus-review' ? 5 : null;
}

export async function prepareSession({ manifest, out, repeat = 1, scene: sceneId = 'long-wake', model = 'gpt-6.1-terra', controller = false, sceneArm = 'default', keptInbox = false, controlledOutage = false, multiDirectors = false, souls = 8, signal }) {
  fixtureCast(souls);
  const scene = sessionScene(sceneId, model, controller);
  timelinePlan(scene, 0, sceneArm);
  if (multiDirectors) multiPolicy({ scene: sceneId, souls, model, controller, sceneArm, controlledOutage });
  if (controlledOutage && (scene.id !== 'closed-lid' || !keptInbox)) throw Error('Controlled daemon outage requires the closed-lid catalog scene and explicit candidate kept inbox.');
  if (scene.id === 'closed-lid' && !controlledOutage) lidAdapter();
  out = outputFolder(out);
  if (existsSync(join(out, 'fixture-ready.json')) || existsSync(join(out, 'scene-start.json'))) throw Object.assign(Error('A new scene requires a fresh output folder.'), { code: 'away-output-exists' });
  const commandScope = join(out, 'actor-commands');
  const stopped = new AbortController(), stop = join(out, 'stop');
  const stopWatcher = watch(out, () => { if (existsSync(stop)) stopped.abort(Error('Session stopped.')); });
  const controlSignal = signal ? AbortSignal.any([signal, stopped.signal]) : stopped.signal;
  const journal = row => appendFileSync(join(out, 'controller.jsonl'), JSON.stringify({ at: Date.now(), ...row }) + '\n', { mode: 0o600 });
  let f, returningOwner, outage, multi;
  try {
    const talkInMinutes = calendarMinutes(scene);
    f = await openFixture({ manifest, out, signal: controlSignal, calendar: talkInMinutes !== null, keptInbox, souls });
    if (talkInMinutes !== null) f.bindings.talk = await postTalk({ fixture: f, journal, inMinutes: talkInMinutes });
    const queue = join(out, 'queue'), home = f.seats[0].home;
    const historical = f.f.revision === '2c4724fa623c66bab1fec3be06980fb4dfb80a7f';
    const bridgeBin = multiDirectors ? null : installBridge({ folder: join(out, 'bridge-bin'), home, queue, model,
      source: historical ? 'historical-schedule-headless' : 'integrated-dispatcher', revision: f.f.revision });
    const client = join(resolve(manifest, '..'), 'served/eden.mjs'), skill = join(resolve(manifest, '..'), 'served/skill.md');
    const servedHashes = { servedClient: f.f.hashes.servedClient, servedSkill: f.f.hashes.servedSkill };
    if (multiDirectors) multi = prepareMultiDirectors({ fixture: f, out, client, skill, scene, model });
    const actor = multiDirectors ? null : prepareActor({ folder: join(out, 'setup-actor'), home, client, skill, pkg: f.f.pkg, bridgeBin, commandScope, servedHashes });
    const ownerAsk = scene.ownerAsks?.[sceneArm] ?? scene.ownerAsk;
    if (actor) {
      const prompt = `Working directory: ${actor.folder}\nYour Souls are already paired and joined. Your guide is skill.md in this folder; read it. Client commands: node eden.mjs <command>, one per call, from this folder. Stay within this folder and those client commands; never read credentials.\n\nOwner: ${ownerAsk}`;
      writeFileSync(join(out, 'setup-prompt.txt'), prompt, { mode: 0o600 });
    }
    writeFileSync(join(out, 'fixture-ready.json'), JSON.stringify({ schema: 'away-session/1', scene: scene.id, repeat, model, effort: 'high', measured: false,
      revision: f.f.revision, arm: historical ? 'historical-baseline' : 'candidate', sceneArm, artifactManifest: manifest, capacity: f.capacity, keptInbox: f.keptInbox,
      simulation: controlledOutage ? 'controlled daemon outage with dispatcher exclusion; physical sleep and OS scheduler recovery UNKNOWN' : null,
      page: f.old.page, world: f.old.world, bindings: f.bindings, seats: f.seats.map(s => ({ ...s.info(), name: s.label })),
      owner: multi ? null : { home, target: f.seats[0].soul }, queue: multi ? null : queue, client, skill, pkg: f.f.pkg, bridgeBin, actor, ownerAsk, commandScope: multi ? null : commandScope, servedHashes, ...(multi ? { multi } : {}),
      scoring: { initialOwnerAskAt: null, dueOffsetSeconds: scene.appointments[0]?.due ?? null, appointmentToleranceSeconds: 30, configuredScheduleDueAt: null, appointments: scene.appointments,
        policy: 'Each deadline is initialOwnerAskAt plus its scene due seconds; configured schedule times never move it. Controller records actual initial ask before any model starts.' },
      controller: controller ? { startFile: join(out, 'scene-start.json'), timeline: scene.timeline, status: 'waiting for actual initial owner ask time',
        ...(controlledOutage ? { setupResultFile: join(out, 'setup-complete.json'), simulation: 'controlled daemon outage with dispatcher exclusion; physical sleep and OS scheduler recovery UNKNOWN' } : {}) } : null,
      required: { realWallSeconds: scene.durationSeconds, appointmentToleranceSeconds: 30, film: 'uncut real speed', tokens: 'unknown until observed', quietWindow: 'must be explicitly confirmed' } }, (k, v) => k === 'child' ? undefined : v, 2), { mode: 0o600 });
    console.log(`READY ${f.capacity.publicSouls} public Souls; ${f.capacity.ownerHomes} owner homes; dinner/hall bound; no model started.`);
    if (controller) {
      const start = await waitForJson(join(out, 'scene-start.json'), { signal: controlSignal });
      if (start.scene !== scene.id || start.sceneArm !== sceneArm || !Number.isFinite(start.initialOwnerAskAt) || start.initialOwnerAskAt > Date.now()) throw Error('Actual initial owner ask time and exact scene identity are required.');
      const ownerActor = prepareActor({ folder: join(out, 'returning-owner'), home, client, skill, pkg: f.f.pkg, bridgeBin, commandScope, servedHashes });
      returningOwner = ownerReturn({ actor: ownerActor, target: f.seats[0].soul, model, out, journal, signal: controlSignal });
      if (controlledOutage) outage = controlledDaemonOutage({ fixture: f, out, commandScope, model, startedAt: start.initialOwnerAskAt, journal, signal: controlSignal });
      const result = await runTimeline({ scene, startedAt: start.initialOwnerAskAt, arm: sceneArm,
        handle: publicStimuli(f, journal, { ownerPresent: returningOwner.present, offline: outage }), journal, signal: controlSignal });
      if (controlledOutage) Object.assign(result, { simulation: 'controlled daemon outage with dispatcher exclusion', physicalSleep: 'UNKNOWN', schedulerRecovery: 'UNKNOWN', exact600SecondsDead: 'UNKNOWN' });
      writeFileSync(join(out, 'controller-result.json'), JSON.stringify(result, null, 2), { mode: 0o600 });
      console.log('SCENE TIMELINE COMPLETE; behavioral scores require independent evidence review.');
    }
    const deadline = Date.now() + 3 * 3600_000;
    while (!existsSync(stop) && Date.now() < deadline) { controlSignal.throwIfAborted(); await new Promise(ok => setTimeout(ok, 1000)); }
  } catch (error) { if (!existsSync(stop)) throw error; }
  finally {
    stopWatcher.close();
    try { await returningOwner?.close(); }
    finally {
      // No daemon-starting cleanup may run under an unverified outage lock.
      try { await outage?.close(); } catch (error) { await stopActorCommands(commandScope); throw error; }
      try { if (multi) await closeMultiDirectors(multi); else await stopActorCommands(commandScope); } finally { await f?.close(); }
    }
  }
}

if (resolve(process.argv[1] ?? '') === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2), opt = (n, fallback) => { const i = args.indexOf('--' + n); return i < 0 ? fallback : args[i + 1]; };
  if (!args.includes('--manifest') || !args.includes('--out')) throw Error('--manifest and --out are required.');
  const controller = new AbortController();
  for (const s of ['SIGINT', 'SIGTERM']) process.once(s, () => controller.abort(Error('Fixture cancelled.')));
  prepareSession({ manifest: resolve(opt('manifest')), out: opt('out'), repeat: Number(opt('repeat', '1')), scene: opt('scene', 'long-wake'), model: opt('model', 'gpt-6.1-terra'), controller: args.includes('--controller'), sceneArm: opt('arm', 'default'), keptInbox: args.includes('--kept-inbox'), controlledOutage: args.includes('--controlled-daemon-outage'), multiDirectors: args.includes('--multi-directors'), souls: Number(opt('souls', '8')), signal: controller.signal }).catch(e => { if (!['away-offline-unsupported', 'away-output-exists', 'away-soul-count'].includes(e.code)) writeFileSync(join(outputFolder(opt('out')), 'error.log'), String(e.stack)); console.error('Fixture failed; private diagnostics retained.'); process.exitCode = 1; });
}
