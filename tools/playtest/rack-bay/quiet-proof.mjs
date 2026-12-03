// Local visible-proof evidence, not a performance verdict or continuous process trace.
import { execFileSync, spawn } from 'node:child_process';
import { loadavg } from 'node:os';
import { readFileSync } from 'node:fs';
import { parseVmStat, parseMeminfo } from '../lib/platform.mjs';

const compiler = /^(cargo|rustc|rustdoc|clang(?:\+\+)?|cc|c\+\+|cc1|cc1plus|gcc|g\+\+|ld|lld|rust-lld|swiftc|ninja|make|cmake|esbuild|tsc|webpack|rollup)$/;
const wrapper = /^(node|nodejs|python(?:\d+(?:\.\d+)?)?|sh|bash|zsh|dash|pnpm|npm|yarn|vite)$/;
const world = /^(worldd|gatewayd|directoryd|testworld)$/;
const finite = n => typeof n === 'number' && Number.isFinite(n) && n >= 0;
const identity = row => `${row.pid}:${row.started}`;

/** Strict ps snapshot; failed/partial parsing must never become a zero-process result.
 * Only comm is collected; executable paths are discarded. No command arguments are read. */
export function parseProcesses(text) {
  const lines = text.trim().split('\n');
  if (!text.trim()) throw Error('empty process snapshot');
  const seen = new Set();
  return lines.map(line => {
    const m = /^\s*(\d+)\s+(\d+)\s+(\d+(?:\.\d+)?)\s+(\w{3}\s+\w{3}\s+\d+\s+\d\d:\d\d:\d\d\s+\d{4})\s+(.+)$/.exec(line);
    if (!m) throw Error('malformed process snapshot');
    const name = m[5].split('/').at(-1);
    const row = { pid: Number(m[1]), ppid: Number(m[2]), cpu: Number(m[3]), started: Date.parse(m[4]),
      name, compiler: compiler.test(name), purposeUnknown: wrapper.test(name) };
    if (!row.pid || !finite(row.cpu) || !finite(row.started) || seen.has(row.pid)) throw Error('invalid process snapshot');
    seen.add(row.pid);
    return row;
  });
}

function descendants(rows, roots) {
  const owned = new Set(roots);
  let changed;
  do { changed = false; for (const row of rows) if (!owned.has(row.pid) && owned.has(row.ppid)) { owned.add(row.pid); changed = true; } } while (changed);
  return rows.filter(row => owned.has(row.pid));
}

/** Reuse the platform parsers, but require every macOS input field: its permissive parser
 * otherwise substitutes zero for absent rows and could report plausible partial memory. */
export function reclaimableMemory({ platform = process.platform,
  vmStat = () => execFileSync('vm_stat', { encoding: 'utf8', timeout: 3000 }),
  memInfo = () => readFileSync('/proc/meminfo', 'utf8') } = {}) {
  if (platform === 'darwin') {
    const raw = vmStat();
    if (!/page size of \d+/.test(raw) || ['free', 'inactive', 'purgeable', 'speculative']
      .some(name => !new RegExp(`Pages ${name}:\\s+\\d+`).test(raw))) return null;
    return parseVmStat(raw);
  }
  return platform === 'linux' ? parseMeminfo(memInfo()) : null;
}

/** Collect executable identity only; arguments can contain credentials or private paths. */
export function readProcessSnapshot(run = execFileSync) {
  return run('ps', ['-axo', 'pid=,ppid=,%cpu=,lstart=,comm='],
    { encoding: 'utf8', timeout: 3000, env: { ...process.env, LC_ALL: 'C' } });
}

export function sampleQuietMachine({ now = Date.now, ownerPid = process.pid, readLoad = loadavg,
  readMemory = reclaimableMemory, readProcesses = readProcessSnapshot } = {}) {
  const sample = { atMs: now(), completedMs: null, load1: null, reclaimableGb: null, processes: null,
    owned: null, foreignWorlds: null, competing: null, ownedCpu: null, otherCpu: null, otherHotCount: null, errors: [] };
  try { const load = readLoad()?.[0]; if (!finite(load)) throw Error(); sample.load1 = load; } catch { sample.errors.push('load-unavailable'); }
  try { const memory = readMemory(); if (!finite(memory)) throw Error(); sample.reclaimableGb = memory; } catch { sample.errors.push('memory-unavailable'); }
  try {
    const rows = parseProcesses(readProcesses());
    if (!rows.some(row => row.pid === ownerPid)) throw Error('owner absent');
    const owned = descendants(rows, [ownerPid]), ids = new Set(owned.map(row => row.pid));
    const others = rows.filter(row => !ids.has(row.pid));
    Object.assign(sample, { processes: rows, owned, foreignWorlds: others.filter(row => world.test(row.name)),
      competing: others.filter(row => row.cpu > 0), ownedCpu: owned.reduce((n, row) => n + row.cpu, 0),
      otherCpu: others.reduce((n, row) => n + row.cpu, 0), otherHotCount: others.filter(row => row.cpu >= 50).length });
  } catch { sample.errors.push('processes-unavailable'); }
  sample.completedMs = now();
  return sample;
}

/** No result automatically claims quietness. CPU percentages are ps observations, not interval accounting.
 * maxGapMs is the caller's declared sampling coverage, not a new machine-pressure threshold. */
export function assessQuietTake({ samples, startMs, endMs, maxGapMs }) {
  const invalid = new Set(), unknown = new Set(), review = new Set(['quiet-window-confirmation-required']);
  if (!finite(startMs) || !finite(endMs) || endMs < startMs || !finite(maxGapMs) || maxGapMs === 0) unknown.add('invalid-interval');
  if (!samples.length || samples[0].completedMs > startMs || samples.at(-1).atMs < endMs) unknown.add('missing-boundary-sample');
  for (let i = 0; i < samples.length; i++) {
    const s = samples[i], previous = samples[i - 1];
    if (!finite(s.atMs) || !finite(s.completedMs) || s.completedMs < s.atMs || s.completedMs - s.atMs > maxGapMs
      || (previous && (s.atMs < previous.completedMs || s.completedMs - previous.atMs > maxGapMs))) unknown.add('measurement-gap');
    if (s.errors.length || !finite(s.load1) || !finite(s.reclaimableGb) || !s.processes?.length) unknown.add('measurement-failed');
    if (finite(s.load1) && s.load1 >= 10) invalid.add('load-gate');
    if (finite(s.reclaimableGb) && s.reclaimableGb < 6) invalid.add('memory-gate');
    if (s.processes?.some(row => row.compiler)) invalid.add('compiler-present');
    if (s.competing?.length) review.add('competing-activity');
    if (s.competing?.some(row => row.purposeUnknown)) review.add('wrapper-activity-unattributed');
  }
  return { state: invalid.size ? 'observed-invalid' : unknown.size ? 'unknown-unproved' : 'needs-review',
    invalid: [...invalid], unknown: [...unknown], review: [...review] };
}

/** One owned child and its observed descendants. Never signals foreign processes, never starts a build.
 * Call only inside a separately reserved no-build window; deadlineMs is supplied for that reservation.
 * Returned samples are local evidence. Sanitize before publication. */
export function monitorQuietTake({ command, args = [], spawnOptions = {}, deadlineMs, intervalMs = 2000,
  maxGapMs = intervalMs * 2, ownerPid = process.pid, now = Date.now,
  capture = () => sampleQuietMachine({ now, ownerPid }), launch = spawn, signalProcess = process.kill,
  signal,
  setTimer = setTimeout, clearTimer = clearTimeout }) {
  if (!finite(deadlineMs) || now() >= deadlineMs || !finite(intervalMs) || intervalMs === 0
    || !finite(maxGapMs) || maxGapMs < intervalMs) throw Error('invalid capture window or cadence');
  const samples = [], knownChildren = new Set();
  let child, childIdentity, timer, settled = false, startMs, endMs;
  function sample() {
    let s;
    try { s = capture(); } catch { s = { atMs: now(), completedMs: now(), load1: null, reclaimableGb: null,
      processes: null, errors: ['capture-failed'] }; }
    samples.push(s);
    const root = s.processes?.find(row => row.pid === child?.pid);
    // Anchor ownership to the spawned child and its actual parent, never an arbitrary PID/name.
    if (root && (!childIdentity ? root.ppid === ownerPid : identity(root) === childIdentity)) {
      childIdentity ??= identity(root);
      for (const row of descendants(s.processes, [root.pid])) knownChildren.add(identity(row));
    }
    return s;
  }
  sample(); startMs = now();
  const initial = assessQuietTake({ samples, startMs, endMs: samples[0].atMs, maxGapMs });
  if (samples[0].errors.length || initial.invalid.length || now() >= deadlineMs) {
    endMs = now(); sample();
    return Promise.resolve({ ...assessQuietTake({ samples, startMs, endMs, maxGapMs }), samples, startMs, endMs,
      stopped: 'preflight', code: null });
  }
  return new Promise(resolve => {
    function finish(stopped, code = null) {
      if (settled) return;
      settled = true; clearTimer(timer); signal?.removeEventListener('abort', abort); endMs = now();
      const last = sample();
      // Refresh identity immediately before cleanup. Missing rows mean unproved cleanup, never guess a PID.
      const cleanup = [];
      for (const row of [...(last.processes ?? [])].reverse()) {
        if (row.pid !== ownerPid && knownChildren.has(identity(row))) {
          try { signalProcess(row.pid, 'SIGTERM'); cleanup.push({ pid: row.pid, signalled: true }); }
          catch { cleanup.push({ pid: row.pid, signalled: false }); }
        }
      }
      const verdict = assessQuietTake({ samples, startMs, endMs, maxGapMs });
      if (child && (!childIdentity || !last.processes)) {
        verdict.unknown.push('cleanup-unproved');
        // The live ChildProcess handle is the only safe fallback when ps failed.
        if (child.exitCode === null && child.signalCode === null) {
          try { child.kill('SIGTERM'); } catch { verdict.unknown.push('child-signal-failed'); }
        }
        if (!verdict.invalid.length) verdict.state = 'unknown-unproved';
      }
      if (cleanup.some(row => !row.signalled)) {
        verdict.unknown.push('cleanup-signal-failed');
        if (!verdict.invalid.length) verdict.state = 'unknown-unproved';
      }
      if (stopped !== 'exit' || code !== 0) {
        verdict.unknown.push(stopped === 'deadline' ? 'reservation-expired' : 'take-incomplete');
        if (!verdict.invalid.length) verdict.state = 'unknown-unproved';
      }
      resolve({ ...verdict, samples, startMs, endMs, stopped, code, cleanup });
    }
    const abort = () => finish('cancelled');
    if (signal?.aborted) { finish('cancelled'); return; }
    signal?.addEventListener('abort', abort, { once: true });
    try { child = launch(command, args, spawnOptions); } catch { finish('launch-failed'); return; }
    child.once('error', () => finish('child-error'));
    child.once('exit', code => finish('exit', code));
    function check() {
      const verdict = assessQuietTake({ samples, startMs, endMs: samples.at(-1).atMs, maxGapMs });
      if (now() >= deadlineMs) finish('deadline');
      else if (verdict.invalid.length || verdict.unknown.length) finish('measurement-failed');
      else timer = setTimer(() => { sample(); check(); }, Math.min(intervalMs, deadlineMs - now()));
    }
    sample(); // Observe ownership immediately; do not wait one full sampling interval.
    check();
  });
}
