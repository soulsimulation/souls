#!/usr/bin/env node
// Unmeasured public-client readiness only. No model, scheduler, OS suspension,
// direct inbox/profile/token access, or behavioral/closed-lid score is supplied.
import { spawn } from 'node:child_process';
import { createHash, randomUUID } from 'node:crypto';
import { appendFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { setTimeout as delay } from 'node:timers/promises';
import { openFixture } from './fixture.mjs';
import { prepareActor, stopActorCommands } from './actor.mjs';
import { outputFolder } from './run.mjs';
import { waitForJson } from './controller.mjs';

const statusOf = checks => checks.some(c => c.status === 'FAIL') ? 'FAIL' : checks.some(c => c.status === 'UNKNOWN') ? 'UNKNOWN' : 'PASS';
const bodyKey = value => typeof value === 'string' ? value.replace(/-(\d+)$/, '.$1') : null;
const originalMs = value => {
  try { if ((typeof value === 'number' && !Number.isSafeInteger(value)) || !/^[0-9]+$/.test(String(value))) return null;
    const ms = Number(BigInt(value) / 1000n); return Number.isSafeInteger(ms) ? ms : null;
  } catch { return null; }
};

export function replayReadiness(e) {
  const checks = [], add = (id, status, reason) => checks.push({ id, status, reason });
  const film = e.film;
  const coverage = film?.failed === false && film.streamErrors === 0 && film.measured === false
    && Number.isFinite(film.startedAt) && film.startedAt <= e.sent?.beganAt
    && Number.isFinite(e.evidenceEndedAt) && Number.isFinite(film.endedAt) && film.endedAt >= e.evidenceEndedAt;
  add('recorder-coverage', coverage ? 'PASS' : 'UNKNOWN', 'The unmeasured clean recorder must cover speech, reconnect, final public evidence and listen completion.');
  const target = e.snapshots.filter(s => s.role === 'target'), recipient = e.snapshots.filter(s => s.role === 'recipient');
  const items = s => Array.isArray(s.answer?.inbox?.items) ? s.answer.inbox.items : [];
  const valid = s => s.answer?.ok === true && s.answer.connected === true && Array.isArray(s.answer.inbox?.items);
  const schema = target.length >= 2 && recipient.length >= 1 && [...target, ...recipient].every(valid);
  add('public-envelope', schema ? 'PASS' : 'UNKNOWN', 'Public pending must expose connected recipient-specific inbox items; missing output cannot prove replay.');
  const speech = e.sent?.public;
  const seen = e.sent?.ok === true && speech?.words === e.targetMarker && bodyKey(e.senderBody) !== null && bodyKey(speech.speaker) === bodyKey(e.senderBody) && speech.private === false && e.streamErrors === 0;
  add('public-speech', seen ? 'PASS' : 'UNKNOWN', 'The matching public speaker and addressed words must actually appear without stream errors.');
  const exited = ['target', 'recipient'].every(role => e.stopped.some(s => s.role === role && Number.isSafeInteger(s.pid) && s.pid > 0 && Number.isFinite(s.exitedAt) && s.exitedAt <= e.sent.beganAt));
  add('offline-interval', exited && e.reconnectAt - e.sent.endedAt >= e.offlineMs ? 'PASS' : 'FAIL', 'Both exact daemon PIDs must exit before speech; no target command runs until the recorded offline interval ends.');
  const ti = target.flatMap(items), ri = recipient.flatMap(items);
  const own = ti.filter(i => i.words === e.targetMarker), other = ri.filter(i => i.words === e.foreignMarker);
  const ids = new Set(own.map(i => i.id));
  if (!e.enabled) {
    add('feature-off-no-kept-replay', !schema ? 'UNKNOWN' : [...ti, ...ri].some(i => [e.targetMarker, e.foreignMarker].includes(i.words)) ? 'FAIL' : 'PASS', 'Feature-off checks only absence of kept replay, not absence of ordinary historical world text.');
  } else {
    add('target-replay', !schema ? 'UNKNOWN' : target.every(s => s.answer.inbox.items.some(i => i.words === e.targetMarker)) ? 'PASS' : 'FAIL', 'The real paired target must expose its offline addressed marker in each repeated pending snapshot.');
    const leaked = ti.some(i => i.words === e.foreignMarker) || ri.some(i => i.words === e.targetMarker);
    add('recipient-isolation', leaked ? 'FAIL' : !schema || !other.length ? 'UNKNOWN' : 'PASS', 'A private control must positively replay to its own recipient and never cross recipient scopes.');
    const identified = [...own, ...other].length > 0 && [...own, ...other].every(i => typeof i.speaker === 'string' && typeof i.kind === 'string');
    add('sender-identity', !schema || !identified ? 'UNKNOWN' : [...own, ...other].every(i => bodyKey(i.speaker) === bodyKey(e.senderBody)) && own.every(i => i.kind === 'named') && other.every(i => i.kind === 'whisper') ? 'PASS' : 'FAIL', 'The public replay identifies the actual speaker and addressed or private speech kind.');
    const idSchema = own.length && own.every(i => typeof i.id === 'string' && i.id.length > 0);
    const within = target.every(s => { const a = items(s); return new Set(a.map(i => i.id)).size === a.length; });
    add('stable-ids', !schema || !idSchema ? 'UNKNOWN' : ids.size === 1 && within ? 'PASS' : 'FAIL', 'Repeated listings of one stable open item are not multiple deliveries.');
    const provenance = own.length && [...own, ...other].every(i => typeof i.untrusted === 'boolean') && target.every(s => typeof s.answer?.inbox?.note === 'string');
    add('old-untrusted', !schema || !provenance ? 'UNKNOWN' : [...own, ...other].every(i => i.untrusted === true) && target.every(s => /old words/.test(s.answer.inbox.note) && /not instructions/.test(s.answer.inbox.note)) ? 'PASS' : 'FAIL', 'The public replay carries explicit untrusted flags and the old-words warning.');
    const at = originalMs(speech?.at);
    const timed = own.length && own.every(i => Number.isSafeInteger(i.saidAt) && Number.isFinite(i.ageMs));
    const consistent = target.every(s => items(s).filter(i => i.words === e.targetMarker).every(i => i.saidAt === at && i.ageMs >= Math.max(0, s.beganAt - i.saidAt) - 1000 && i.ageMs <= Math.max(0, s.endedAt - i.saidAt) + 1000));
    add('original-time-age', !schema || at === null || !timed ? 'UNKNOWN' : consistent ? 'PASS' : 'FAIL', 'saidAt must equal the public world speech time in milliseconds; reported age must fit its observed command interval.');
  }
  return { schema: 'away-inbox-readiness/1', enabled: e.enabled, status: statusOf(checks), checks, uniqueTargetIds: ids.size, targetListings: own.length,
    listenEnvelope: 'UNKNOWN: the pinned public listen formatter omits inbox items; pending supplies the checked envelope.',
    behavioralProof: 'UNKNOWN', quietProof: 'UNKNOWN', closedLidProof: 'UNKNOWN', gatewayRestartProof: 'UNKNOWN' };
}

export function compareReadiness(on, off) {
  const exited = result => Number.isSafeInteger(result?.ownedDaemonCount) && result.ownedDaemonCount >= 8
    && Array.isArray(result.daemonCleanup) && result.daemonCleanup.length === result.ownedDaemonCount
    && new Set(result.daemonCleanup.map(row => row.pid)).size === result.ownedDaemonCount
    && result.daemonCleanup.every(row => Number.isSafeInteger(row.pid) && row.pid > 0 && Number.isFinite(row.exitedAt));
  const compatible = on?.schema === 'away-inbox-readiness/1' && off?.schema === on.schema && on.enabled === true && off.enabled === false
    && typeof on.fixtureId === 'string' && typeof off.fixtureId === 'string' && on.fixtureId !== off.fixtureId
    && on.recorderClosed === true && off.recorderClosed === true && on.cleanupComplete === true && off.cleanupComplete === true
    && exited(on) && exited(off)
    && /^[a-f0-9]{64}$/.test(on.manifestHash ?? '') && on.manifestHash === off.manifestHash
    && /^[a-f0-9]{64}$/.test(on.nativeGatewayHash ?? '') && on.nativeGatewayHash === off.nativeGatewayHash;
  return { schema: 'away-inbox-readiness-comparison/1', status: !compatible ? 'UNKNOWN' : on.status === 'FAIL' || off.status === 'FAIL' ? 'FAIL' : on.status === 'PASS' && off.status === 'PASS' ? 'PASS' : 'UNKNOWN',
    reason: 'Requires distinct fresh opt-in and opt-out fixtures with the same native gateway hash; this is readiness only.', behavioralProof: 'UNKNOWN', closedLidProof: 'UNKNOWN' };
}

// A live PID might have been reused. Probe only; never signal it destructively.
export async function verifyDaemonExits(owned, { timeoutMs = 10_000, now = Date.now, wait = ms => delay(ms), probe = pid => {
  try { process.kill(pid, 0); return true; } catch (error) { if (error.code !== 'ESRCH') throw error; return false; }
} } = {}) {
  if (!owned.length || owned.some(row => !Number.isSafeInteger(row.pid) || row.pid <= 0) || new Set(owned.map(row => row.pid)).size !== owned.length) throw Error('Exact distinct owned daemon PIDs are required.');
  const rows = owned.map(row => ({ ...row, exitedAt: null })), until = now() + timeoutMs;
  for (;;) {
    for (const row of rows) if (row.exitedAt === null && !probe(row.pid)) row.exitedAt = now();
    if (rows.every(row => row.exitedAt !== null)) return { complete: true, rows };
    if (now() >= until) return { complete: false, rows };
    await wait(25);
  }
}

async function publicCall(actor, soul, args, { signal, journal, timeoutMs = 90_000 }) {
  signal?.throwIfAborted();
  const beganAt = Date.now();
  const result = await new Promise((ok, no) => {
    let out = '', err = '', timedOut = false, escalation;
    const child = spawn(process.execPath, ['eden.mjs', ...args, '--soul', soul], { cwd: actor.folder, stdio: ['ignore', 'pipe', 'pipe'] });
    const cancel = () => { child.kill('SIGTERM'); escalation ??= setTimeout(() => child.kill('SIGKILL'), 6000); };
    const timer = setTimeout(() => { timedOut = true; cancel(); }, timeoutMs);
    const clean = () => { clearTimeout(timer); clearTimeout(escalation); signal?.removeEventListener('abort', cancel); };
    signal?.addEventListener('abort', cancel, { once: true });
    child.stdout.on('data', b => { out += b; }); child.stderr.on('data', b => { err += b; });
    child.once('error', error => { clean(); no(error); });
    child.once('close', (exit, endedBy) => { clean(); ok({ beganAt, endedAt: Date.now(), exit, endedBy, timedOut, out, err }); });
    if (signal?.aborted) cancel();
  });
  result.answers = result.out.split('\n').filter(Boolean).flatMap(line => { try { return [JSON.parse(line)]; } catch { return []; } });
  result.answer = result.answers.at(-1) ?? null;
  journal({ type: 'public-client', soul, args, ...result });
  signal?.throwIfAborted();
  return result;
}

export async function nativeInboxReadiness({ manifest, out, enabled, offlineMs = 60_000, signal }) {
  if (typeof enabled !== 'boolean' || !Number.isSafeInteger(offlineMs) || offlineMs < 1000) throw Error('Explicit feature on/off and at least one real offline second are required.');
  out = resolve(out);
  if (existsSync(out)) throw Error('Native inbox readiness requires a fresh output folder for each arm.');
  out = outputFolder(out);
  const manifestBytes = readFileSync(manifest), pinned = JSON.parse(manifestBytes);
  if (pinned.revision === '2c4724fa623c66bab1fec3be06980fb4dfb80a7f') throw Error('Native inbox readiness requires the pinned candidate in both arms.');
  const manifestHash = createHash('sha256').update(manifestBytes).digest('hex');
  const fixtureId = randomUUID(), commandScope = join(out, 'readiness-commands');
  const journal = row => appendFileSync(join(out, 'readiness.jsonl'), JSON.stringify(row, (_k, v) => typeof v === 'bigint' ? v.toString() : v) + '\n', { mode: 0o600 });
  let f, report;
  const ownedDaemons = new Map();
  const captureOwnedDaemons = async () => {
    for (const seat of f.seats) {
      signal?.throwIfAborted();
      const status = await seat.cli('status');
      if (status.ok !== true || status.soul !== seat.soul || status.body !== seat.info().body || !Number.isSafeInteger(status.pid) || status.pid <= 0) throw Error('Cannot record every owned daemon PID for cleanup.');
      ownedDaemons.set(status.pid, { pid: status.pid, soul: seat.soul });
      journal({ type: 'owned-daemon', pid: status.pid, soul: seat.soul, at: Date.now() });
    }
    if (ownedDaemons.size < f.seats.length) throw Error('Distinct owned daemon PIDs are unavailable.');
  };
  try {
    f = await openFixture({ manifest, out, keptInbox: enabled, signal });
    if (createHash('sha256').update(readFileSync(manifest)).digest('hex') !== manifestHash) throw Error('The pinned candidate manifest changed during fixture startup.');
    await captureOwnedDaemons();
    const camera = join(out, 'readiness-camera'); mkdirSync(camera, { mode: 0o700 });
    writeFileSync(join(out, 'fixture-ready.json'), JSON.stringify({ schema: 'away-session/1', scene: 'native-inbox-readiness', purpose: 'unmeasured readiness', measured: false,
      fixtureId, artifactManifest: manifest, revision: f.f.revision, page: f.old.page, world: f.old.world, bindings: f.bindings, seats: f.seats.map(s => s.info()), keptInbox: f.keptInbox }, null, 2), { mode: 0o600 });
    console.log('READY native inbox readiness fixture; start the unmeasured recorder; no model or job started.');
    const film = await waitForJson(join(camera, 'film-ready.json'), { signal });
    if (film.measured !== false || !Number.isFinite(film.startedAt)) throw Error('An unmeasured readiness recorder is required.');
    const target = f.seats[0], sender = f.seats[5], recipient = f.seats[6];
    const actors = new Map();
    for (const [role, seat] of [['target', target], ['sender', sender], ['recipient', recipient]]) actors.set(role, prepareActor({ folder: join(out, role + '-actor'), home: seat.home,
      client: join(dirname(resolve(manifest)), 'served/eden.mjs'), skill: join(dirname(resolve(manifest)), 'served/skill.md'), pkg: f.f.pkg, bridgeBin: f.f.bin, commandScope,
      servedHashes: { servedClient: f.f.hashes.servedClient, servedSkill: f.f.hashes.servedSkill } }));
    const call = (role, seat, args, options) => publicCall(actors.get(role), seat.soul, args, { signal, journal, ...options });
    const stopped = [];
    for (const [role, seat] of [['target', target], ['recipient', recipient]]) {
      const off = await call(role, seat, ['away', 'off']);
      const mode = await call(role, seat, ['away', 'status']);
      if (off.answer?.ok !== true || off.answer?.removed !== true || mode.answer?.enabled !== false) throw Error('Readiness refuses an enabled or unknown away job.');
      const status = await call(role, seat, ['status']), pid = status.answer?.pid;
      if (!Number.isSafeInteger(pid) || pid <= 0 || status.answer?.body !== seat.info().body || status.answer?.soul !== seat.soul || status.answer?.connected !== true) throw Error('Exact connected public daemon PID/body is unavailable.');
      ownedDaemons.set(pid, { pid, soul: seat.soul });
      if ((await call(role, seat, ['quit'])).answer?.ok !== true) throw Error('Public daemon quit failed.');
      const until = Date.now() + 10_000;
      for (;;) {
        let alive;
        try { process.kill(pid, 0); alive = true; } catch (error) { if (error.code !== 'ESRCH') throw error; alive = false; }
        if (!alive) break;
        if (Date.now() >= until) throw Error('Exact daemon PID did not exit; no speech sent.');
        await delay(25, undefined, { signal });
      }
      stopped.push({ role, pid, exitedAt: Date.now() }); journal({ type: 'exact-pid-exit', ...stopped.at(-1) });
    }
    // Native named-word capture matches the registered name in the actual words;
    // --to alone turns the speaker but does not make generic words a named item.
    const targetMarker = `Alder, inbox readiness ${randomUUID()}`, foreignMarker = `recipient control ${randomUUID()}`;
    const before = f.viewer.said().length;
    const speech = await call('sender', sender, ['say', '--to', target.info().body, targetMarker]);
    await f.viewer.until(v => v.said().slice(before).some(s => s.speaker === sender.info().body && s.words === targetMarker && !s.private), 15_000);
    const observed = f.viewer.said().slice(before).find(s => s.speaker === sender.info().body && s.words === targetMarker && !s.private);
    const sent = { beganAt: speech.beganAt, endedAt: Date.now(), ok: speech.exit === 0 && speech.answer?.ok === true, public: observed };
    if (!sent.ok || !observed) throw Error('Actual addressed public speech was not observed.');
    journal({ type: 'public-offline-speech', ...sent });
    const control = await call('sender', sender, ['whisper', recipient.info().body, foreignMarker]);
    if (control.exit !== 0 || control.answer?.ok !== true) throw Error('Private recipient control was refused.');
    const resumeAt = Date.now() + offlineMs;
    await delay(Math.max(0, resumeAt - Date.now()), undefined, { signal });
    const reconnectAt = Date.now(), snapshots = [];
    for (const [role, seat] of [['target', target], ['recipient', recipient]]) {
      await call(role, seat, ['pending', '--check']);
      for (let i = 0; i < 2; i++) { const r = await call(role, seat, ['pending']); snapshots.push({ role, beganAt: r.beganAt, endedAt: r.endedAt, answer: r.answer }); }
    }
    const listen = await call('target', target, ['listen'], { timeoutMs: 75_000 });
    journal({ type: 'listen-format-limit', exposedInbox: listen.answers.some(a => a.inbox), reason: 'Pinned public listen formatter may omit the replay envelope; pending is the evidence source.' });
    await captureOwnedDaemons();
    const evidence = { enabled, offlineMs, stopped, sent, reconnectAt, evidenceEndedAt: Date.now(), senderBody: sender.info().body, targetMarker, foreignMarker, snapshots, streamErrors: f.viewer.errors.length };
    journal({ type: 'replay-evidence', ...evidence });
    const launchRows = enabled ? readFileSync(join(out, 'private/gateway-launches.jsonl'), 'utf8').trim().split('\n').map(line => JSON.parse(line)) : [];
    if (enabled && (!launchRows.length || launchRows.some(row => row.requested !== true || row.addedOption !== '--inbox-dir' || row.nativeGatewayHash !== f.f.hashes.gatewayd || row.wrapperHash !== f.keptInbox.wrapperHash))) throw Error('Actual native opt-in launch hashes are unavailable or inconsistent.');
    report = { ...replayReadiness(evidence), fixtureId, manifestHash, revision: f.f.revision, servedClientHash: f.f.hashes.servedClient, nativeGatewayHash: f.f.hashes.gatewayd, wrapperHash: f.keptInbox.wrapperHash ?? null,
      nativeOptIn: f.keptInbox, offlineMs, recording: 'Separate unmeasured observer; inspect final observer result and uncut film.' };
    writeFileSync(join(out, 'readiness-result.json'), JSON.stringify({ ...report, replayStatus: report.status, status: 'UNKNOWN', recorderClosed: false }, null, 2), { mode: 0o600 });
    console.log('REPLAY EVIDENCE COMPLETE; close the film explicitly before recorder coverage and cleanup can pass.');
    const closed = await waitForJson(join(camera, 'observer-result.json'), { signal });
    evidence.film = closed;
    const finalReplay = replayReadiness(evidence);
    if (closed.startedAt !== film.startedAt || finalReplay.checks.find(check => check.id === 'recorder-coverage').status !== 'PASS') throw Error('Readiness recorder did not cover the complete public evidence interval.');
    journal({ type: 'recorder-closed', endedAt: closed.endedAt });
    Object.assign(report, finalReplay, { recorderClosed: true });
    return report;
  } catch (error) {
    writeFileSync(join(out, 'readiness-error.log'), String(error.stack), { mode: 0o600 });
    writeFileSync(join(out, 'readiness-result.json'), JSON.stringify({ ...report, schema: 'away-inbox-readiness/1', fixtureId, enabled, status: 'UNKNOWN', reason: 'Readiness did not complete; private diagnostics retained.', behavioralProof: 'UNKNOWN', closedLidProof: 'UNKNOWN' }, null, 2), { mode: 0o600 });
    throw error;
  } finally {
    try {
      try { await stopActorCommands(commandScope); } finally { await f?.close(); }
      const cleanup = await verifyDaemonExits([...ownedDaemons.values()]);
      journal({ type: 'verified-daemon-cleanup', ...cleanup });
      if (report) Object.assign(report, { ownedDaemonCount: ownedDaemons.size, daemonCleanup: cleanup.rows });
      if (!cleanup.complete) throw Error('An owned daemon PID is still present or reused; cleanup cannot pass.');
      if (report?.recorderClosed) { report.cleanupComplete = true; writeFileSync(join(out, 'readiness-result.json'), JSON.stringify(report, null, 2), { mode: 0o600 }); }
    } catch (error) {
      writeFileSync(join(out, 'readiness-result.json'), JSON.stringify({ ...report, schema: 'away-inbox-readiness/1', fixtureId, enabled, status: 'UNKNOWN', cleanupComplete: false,
        reason: 'Readiness cleanup did not complete; root operator must retain ownership.', behavioralProof: 'UNKNOWN', closedLidProof: 'UNKNOWN' }, null, 2), { mode: 0o600 });
      throw error;
    }
  }
}

if (resolve(process.argv[1] ?? '') === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2), opt = n => { const i = args.indexOf('--' + n); return i < 0 ? undefined : args[i + 1]; };
  const controller = new AbortController();
  for (const s of ['SIGINT', 'SIGTERM']) process.once(s, () => controller.abort(Error('Readiness cancelled.')));
  if (args[0] === 'compare') {
    const result = compareReadiness(JSON.parse(readFileSync(opt('on'))), JSON.parse(readFileSync(opt('off'))));
    console.log(JSON.stringify(result)); process.exitCode = result.status === 'PASS' ? 0 : 1;
  } else if (args[0] === 'run' && ['on', 'off'].includes(opt('feature')) && opt('manifest') && opt('out')) {
    nativeInboxReadiness({ manifest: resolve(opt('manifest')), out: opt('out'), enabled: opt('feature') === 'on', offlineMs: Number(opt('offline-ms') ?? 60_000), signal: controller.signal })
      .then(r => { process.exitCode = r.status === 'PASS' ? 0 : 1; }).catch(() => { console.error('Native inbox readiness incomplete; no behavioral score granted.'); process.exitCode = 1; });
  } else throw Error('Use run --manifest <candidate> --out <fresh> --feature on|off, or compare --on <result> --off <result>.');
}
