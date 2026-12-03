// Controlled daemon outage with dispatcher exclusion. This is not physical
// sleep, OS-job suspension or scheduler recovery. The installed job stays intact.
import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, lstatSync, readFileSync, readdirSync } from 'node:fs';
import { dirname, isAbsolute, join, parse, relative, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { setTimeout as delay } from 'node:timers/promises';
import { ROOT } from './run.mjs';

const sha = bytes => createHash('sha256').update(bytes).digest('hex');
const refuse = reason => ({ applied: false, reason, evidence: [] });
const pathError = () => Object.assign(Error('Controlled outage containment refused.'), { code: 'away-outage-path' });
const inside = (root, file) => { const rel = relative(root, file); if (!rel || rel.startsWith('..') || isAbsolute(rel)) throw pathError(); };
function guarded(root, file, { required = false, directory = false } = {}) {
  inside(root, file);
  let at = parse(file).root;
  for (const part of file.slice(at.length).split('/')) {
    at = join(at, part);
    let stat;
    try { stat = lstatSync(at); } catch (e) { if (e.code !== 'ENOENT') throw e; if (required && at === file) throw pathError(); continue; }
    if (stat.isSymbolicLink() || (at !== file && !stat.isDirectory()) || (at === file && (directory ? !stat.isDirectory() : !stat.isFile()))) throw pathError();
  }
  return file;
}
const pidAlive = pid => { try { process.kill(pid, 0); return true; } catch (e) { if (e.code !== 'ESRCH') throw e; return false; } };

export function controlledDaemonOutage({ fixture, out, commandScope, model, startedAt, journal, signal, now = Date.now, wait = ms => delay(ms), pidAlive: alive = pidAlive }) {
  let release, token, plan, before, stoppedAt, lockAcquiredAt, allDeadAt, cancelled = false, releaseError;
  const exited = [];
  const paths = () => {
    const folder = resolve(out); inside(join(ROOT, '.local'), folder);
    const home = join(folder, 'owner-one/.souls');
    if (commandScope !== join(folder, 'actor-commands') || !['darwin', 'linux'].includes(process.platform)) throw pathError();
    const common = resolve(ROOT, execFileSync('git', ['rev-parse', '--git-common-dir'], { cwd: ROOT, encoding: 'utf8' }).trim());
    const repository = dirname(common), checkout = resolve(fixture.f.checkout); if (checkout !== repository) inside(repository, checkout);
    const seats = fixture.seats.filter(seat => seat.home === home);
    if (seats.length !== 5 || fixture.seats[0]?.home !== home || seats.some(s => !/^s_[A-Za-z0-9_-]+$/.test(s.soul))) throw pathError();
    const dir = join(home, 'away'), lockDir = join(dir, 'turn.lock');
    const id = 'game.soul.away.' + sha(home).slice(0, 12);
    const job = join(dir, 'jobs', id + (process.platform === 'darwin' ? '.plist' : '.timer'));
    const service = process.platform === 'linux' ? join(dir, 'jobs', id + '.service') : null;
    const helpers = ['state.mjs', 'process.mjs', 'dispatcher.mjs'].map(name => join(checkout, 'v2/client/src/away', name));
    const p = { folder, home, seats, checkout, helpers, id, job, service, lockDir, owner: join(lockDir, 'owner.json'),
      state: join(dir, 'state.json'), child: join(dir, 'child.json'), setup: join(folder, 'setup-complete.json') };
    // Every known helper/metadata path is checked before metadata or hash reads.
    for (const file of helpers) guarded(checkout, file, { required: true });
    for (const file of [p.state, p.child, p.owner, p.setup, job, service].filter(Boolean)) guarded(folder, file);
    for (const file of [home, dir, join(dir, 'jobs'), lockDir, join(dir, 'turn.reap'), commandScope]) guarded(folder, file, { directory: true });
    return p;
  };
  const ownerRecord = () => { guarded(plan.folder, plan.owner, { required: true }); return JSON.parse(readFileSync(plan.owner, 'utf8')); };
  const emptyCommands = () => { guarded(plan.folder, commandScope, { required: true, directory: true }); if (readdirSync(commandScope).some(name => name.endsWith('.active'))) throw Error('An owner client command is still active.'); };
  const metadata = () => {
    guarded(plan.folder, plan.state, { required: true });
    const bytes = readFileSync(plan.state), state = JSON.parse(bytes);
    if (state.enabled !== true || typeof state.generation !== 'string' || !state.generation || state.job?.id !== plan.id || state.job.platform !== process.platform
      || state.job.file !== plan.job || (plan.service ? state.job.service !== plan.service : state.job.service !== undefined)) throw pathError();
    const files = [plan.job, plan.service].filter(Boolean);
    // In particular, never hash a job.file supplied by unvalidated metadata.
    for (const file of files) guarded(plan.folder, file, { required: true });
    return { state: sha(bytes), generation: state.generation, jobs: files.map(file => sha(readFileSync(file))) };
  };
  const unchanged = () => { const after = metadata(); if (JSON.stringify(after) !== JSON.stringify(before)) throw Error('Owner mode, job or raw accounting changed during exclusion.'); };
  const owns = () => { const owner = ownerRecord(); if (owner.pid !== process.pid || owner.token !== token) throw Error('Controlled outage lost its atomic lock ownership.'); };
  const releaseOwned = interrupted => {
    if (!release) return;
    owns();
    const unlock = release;
    unlock();
    guarded(plan.folder, plan.lockDir, { directory: true });
    if (existsSync(plan.lockDir)) {
      // Recursive removal can delete owner.json and then fail to remove the
      // directory. Only an identified live later owner can explain its survival.
      guarded(plan.folder, plan.owner, { required: true });
      const later = JSON.parse(readFileSync(plan.owner, 'utf8'));
      if (later.token === token) throw Error('Pinned lock release did not remove its own token.');
      if (typeof later.token !== 'string' || !later.token || !Number.isSafeInteger(later.pid) || later.pid < 2 || !pidAlive(later.pid)) throw Error('Pinned lock release left an unidentified lock owner.');
    }
    release = null;
    const releaseVerifiedAt = now();
    journal({ type: 'outage-release', at: releaseVerifiedAt, interrupted, controlledDaemonOutage: true, physicalSleep: 'UNKNOWN', exact600SecondsDead: 'UNKNOWN' });
    return releaseVerifiedAt;
  };
  const onAbort = () => { cancelled = true; try { releaseOwned(true); } catch (e) { releaseError = e; journal({ type: 'outage-release-failed', reason: e.message }); } };
  signal?.addEventListener('abort', onAbort, { once: true });
  const checkSignal = () => { if (cancelled || signal?.aborted) throw Error('Controlled outage was interrupted.'); };
  const pinnedLock = async () => {
    const revision = fixture.f.revision;
    if (!/^[a-f0-9]{40}$/.test(revision ?? '')) throw Error('An exact pinned client revision is required.');
    const files = plan.helpers.map(file => {
      const rel = relative(plan.checkout, file).split('\\').join('/');
      const expected = execFileSync('git', ['show', `${revision}:${rel}`], { cwd: plan.checkout });
      const actual = readFileSync(file);
      if (sha(expected) !== sha(actual)) throw Error('Pinned owner-lock helper differs from its revision.');
      return { path: rel, sha256: sha(actual) };
    });
    journal({ type: 'outage-helper', revision, files, mechanism: 'existing owner turn lock used by pinned dispatcher' });
    return (await import(pathToFileURL(plan.helpers[0]).href)).lock;
  };
  return {
    async stop(event) {
      try {
        stoppedAt = now();
        checkSignal();
        if (release || event.kind !== 'daemon-stop' || event.scheduledAt !== startedAt + 120_000 || now() < event.scheduledAt || now() - event.scheduledAt > 10_000) throw Error('The original minute-two intervention boundary was missed.');
        plan = paths(); emptyCommands();
        guarded(plan.folder, plan.setup, { required: true });
        const setup = JSON.parse(readFileSync(plan.setup, 'utf8'));
        if (setup.scene !== 'closed-lid' || setup.model !== model || setup.status !== 'completed' || typeof setup.actor !== 'string' || !setup.actor
          || !Number.isFinite(setup.startedAt) || !Number.isFinite(setup.endedAt) || setup.startedAt < startedAt || setup.endedAt < setup.startedAt || setup.endedAt > event.scheduledAt) throw Error('Initial owner setup has not verifiably completed before the outage boundary.');
        before = metadata();
        if (existsSync(plan.lockDir) || existsSync(plan.child)) throw Error('A live, orphan or unresolved owner turn is present.');
        const lock = await pinnedLock(); checkSignal();
        plan = paths(); emptyCommands();
        if (existsSync(plan.lockDir) || existsSync(plan.child)) throw Error('An owner turn appeared before exclusion acquisition.');
        // One acquisition only, before every daemon-starting command. Busy is UNKNOWN.
        release = lock(plan.home);
        if (!release) throw Error('The existing owner turn lock is busy.');
        const owner = ownerRecord(); token = owner.token;
        if (owner.pid !== process.pid || typeof token !== 'string' || !token) throw Error('Pinned atomic lock ownership is unverified.');
        lockAcquiredAt = now();
        checkSignal(); emptyCommands(); unchanged();
        if (existsSync(plan.child)) throw Error('An unresolved owner child record appeared before exclusion.');
        const statuses = [];
        for (const seat of plan.seats) {
          checkSignal(); owns();
          const status = await seat.cli('status'); checkSignal();
          if (status.ok !== true || status.connected !== true || status.soul !== seat.soul || status.body !== seat.info().body || !Number.isSafeInteger(status.pid) || status.pid < 2) throw Error('An exact owned daemon PID/body is unavailable.');
          statuses.push({ seat, pid: status.pid });
        }
        if (new Set(statuses.map(row => row.pid)).size !== statuses.length) throw Error('Owned daemon PIDs are not distinct.');
        for (const row of statuses) { checkSignal(); owns(); if ((await row.seat.cli('quit')).ok !== true) throw Error('An owned daemon refused public quit.'); }
        const until = now() + 10_000, remaining = new Set(statuses.map(row => row.pid));
        while (remaining.size) {
          checkSignal(); owns();
          for (const pid of remaining) if (!alive(pid)) { remaining.delete(pid); exited.push({ pid, exitedAt: now() }); }
          if (remaining.size && now() >= until) throw Error('Owned daemon PID still present or reused; no destructive kill is permitted.');
          if (remaining.size) await wait(25);
        }
        allDeadAt = now(); unchanged();
        if (allDeadAt >= startedAt + 180_000) throw Error('The daemons were not all offline before the minute-three speech.');
        journal({ type: 'outage-stopped', scheduledAt: event.scheduledAt, invokedAt: stoppedAt, lockAcquiredAt, exited, allDeadAt, recoveryBoundary: startedAt + 720_000, exact600SecondsDead: 'UNKNOWN' });
        return { applied: true, evidence: ['controller.jsonl#outage-helper-and-stopped'], reason: 'Owned daemons exited while the installed dispatcher is excluded by its existing atomic lock.' };
      } catch (e) {
        try { releaseOwned(true); } catch (error) { releaseError = error; }
        journal({ type: 'outage-unknown', phase: 'stop', reason: e.message });
        return refuse(e.message);
      }
    },
    verifyPoint(event) {
      checkSignal();
      if (!release || !allDeadAt || event.scheduledAt !== startedAt + 180_000 || allDeadAt > event.scheduledAt || now() < event.scheduledAt || now() - event.scheduledAt > 10_000) throw Error('Speech is not inside the verified controlled outage.');
      paths(); owns(); emptyCommands(); unchanged();
      if (exited.some(row => alive(row.pid))) throw Error('An exited daemon PID is present or reused; the outage cannot be verified.');
      journal({ type: 'outage-speech-boundary', at: now(), scheduledAt: event.scheduledAt, exclusionHeld: true });
    },
    async start(event) {
      try {
        checkSignal();
        if (!release || !allDeadAt || event.kind !== 'daemon-start' || event.scheduledAt !== startedAt + 720_000 || now() < event.scheduledAt || now() - event.scheduledAt > 10_000) throw Error('The original minute-twelve recovery boundary was missed or shortened.');
        paths(); owns(); emptyCommands(); unchanged();
        if (exited.some(row => alive(row.pid))) throw Error('An exited daemon PID is present or reused before recovery.');
        const releaseVerifiedAt = releaseOwned(false);
        const restarted = [];
        for (const seat of plan.seats) {
          checkSignal();
          const invokedAt = now();
          journal({ type: 'outage-recovery-invoked', at: invokedAt });
          const status = await seat.cli('status');
          if (status.ok !== true || status.connected !== true || status.soul !== seat.soul || status.body !== seat.info().body || !Number.isSafeInteger(status.pid) || status.pid < 2) throw Error('Ordinary public client recovery is unverified.');
          const verifiedConnectedAt = now();
          restarted.push({ pid: status.pid, invokedAt, verifiedConnectedAt });
          journal({ type: 'outage-recovery-connected', invokedAt, verifiedConnectedAt, pid: status.pid });
        }
        journal({ type: 'outage-restarted', scheduledAt: event.scheduledAt, releaseVerifiedAt, recoveryInvokedAt: restarted[0].invokedAt,
          firstVerifiedConnectedAt: restarted[0].verifiedConnectedAt, restarted, allDeadAt, allDeadDurationMs: 'UNKNOWN', exact600SecondsDead: 'UNKNOWN',
          recovery: 'ordinary public clients and still-installed dispatcher; no model or wake supplied by controller' });
        return { applied: true, evidence: ['controller.jsonl#outage-release-and-restarted'], reason: 'Verified exclusion reached the original recovery boundary; ordinary clients reconnected without rewriting mode, job or raw budget accounting.' };
      } catch (e) {
        try { releaseOwned(true); } catch (error) { releaseError = error; }
        journal({ type: 'outage-unknown', phase: 'start', reason: e.message });
        return refuse(e.message);
      }
    },
    async close() {
      signal?.removeEventListener('abort', onAbort);
      releaseOwned(true);
      if (releaseError) throw releaseError;
    },
  };
}
