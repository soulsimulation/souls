// Soul Runs diagnostics (SR3, #752): opt-in attachment of the passive soul-trace capture (#733, tools/soul-trace/tap.mjs,
// contract soul-trace/1) to temporary run controllers, plus correlation of the trace with the run's own records and a
// link to the local inspector (#624, tools/soul-trace/inspect.mjs). Capture, viewing and analysis are separate choices:
// the spec only turns capture on for named seats; `run.mjs inspect` opens the viewer; `run.mjs correlate` (analysis) went with #7806.
// Nothing here re-implements capture, the readout or the inspector; when they are not in this checkout the capability
// is reported unavailable and a run that asks for it is refused before anything starts.
import { existsSync, readFileSync, statSync, mkdirSync } from 'node:fs';
import { join, relative } from 'node:path';
import { pathToFileURL } from 'node:url';
import { sha256 } from '../lib/hash.mjs';
import { run } from '../lib/proc.mjs';
import { REPO_ROOT } from '../../lib/paths.mjs';

export const TRACE = Object.freeze({
  capability: 'soul-trace', contract: 'soul-trace/1',
  tap: 'tools/soul-trace/tap.mjs', readout: 'tools/soul-trace/readout.mjs', inspector: 'tools/soul-trace/inspect.mjs',
  owners: { capture: '#733 (PR #757)', inspector: '#624 (PR #758)', boundary: '#623' },
});
// The one controller path this attaches to: the scripted owner runs every CLI command itself, so the preload is added
// to exactly those processes. Live agent seats run `node eden.mjs` through their own shell; reaching those would need
// NODE_OPTIONS for every node process the agent starts, which #733 has not qualified.
export const TRACE_ADAPTERS = ['scripted-owner'];
const REF = /^[A-Za-z0-9._:-]{1,100}$/;

const file = (root, rel) => { const p = join(root, rel); return existsSync(p) ? { path: rel, sha256: sha256(readFileSync(p)).slice(0, 16) } : null; };
/** What this checkout offers: the tap (capture), readout (analysis) and inspector (viewer), each with its hash. */
export function traceCapability({ root = REPO_ROOT } = {}) {
  const tap = file(root, TRACE.tap), readout = file(root, TRACE.readout), inspector = file(root, TRACE.inspector);
  return {
    capability: TRACE.capability, contract: TRACE.contract, available: !!tap, tap, readout, inspector,
    ...(tap ? {} : { reason: `${TRACE.tap} is not in this checkout (capture is owned by ${TRACE.owners.capture})` }),
    ...(inspector ? {} : { inspectorReason: `${TRACE.inspector} is not in this checkout (owned by ${TRACE.owners.inspector})` }),
  };
}

/** spec.diagnostics = {trace: true | [seatIds]} → {errors, effective}. Off (absent) is the default and adds nothing. */
export function validateDiagnostics(diag, seats, { root = REPO_ROOT } = {}) {
  const errors = [], fail = (code, message) => errors.push({ code, message });
  if (diag == null) return { errors, effective: null };
  if (typeof diag !== 'object' || Array.isArray(diag)) return { errors: [{ code: 'diagnostics', message: 'diagnostics: {trace: true | [seat ids]}' }], effective: null };
  for (const k of Object.keys(diag)) if (k !== 'trace') fail('diagnostics.unknown-field', `diagnostics.${k} is unknown (diagnostics takes trace; viewing and analysis are separate commands)`);
  const t = diag.trace;
  if (t == null || t === false) return { errors, effective: null };
  if (t !== true && !(Array.isArray(t) && t.length && t.every((x) => typeof x === 'string'))) { fail('diagnostics.trace', 'diagnostics.trace: true (every seat) or a list of seat ids'); return { errors, effective: null }; }
  const ids = t === true ? seats.map((s) => s.id) : t;
  for (const id of ids) {
    const s = seats.find((x) => x.id === id);
    if (!s) { fail('diagnostics.seat', `diagnostics.trace: ${id} is not a seat`); continue; }
    if (!REF.test(id)) fail('diagnostics.seat-id', `diagnostics.trace: seat id ${id} is not a valid trace reference`);
    if (!TRACE_ADAPTERS.includes(s.adapter)) fail('diagnostics.unsupported-adapter', `diagnostics.trace: seat ${id} uses ${s.adapter}; trace attachment is supported for ${TRACE_ADAPTERS.join(', ')} only (a live agent's own shell cannot be given the preload without NODE_OPTIONS, which #733 has not qualified)`);
  }
  const capability = traceCapability({ root });
  if (!capability.available) fail('diagnostics.unavailable', `diagnostics.trace requested but ${capability.reason}`);
  return { errors, effective: errors.length ? null : { trace: { seats: ids, ...capability } } };
}

/** The tap must load cleanly with capture off, or every traced CLI call would fail: checked once before play. */
export async function checkTap({ root = REPO_ROOT, maxWallMs = 10000 } = {}) {
  const tap = join(root, TRACE.tap);
  const env = Object.fromEntries(Object.entries(process.env).filter(([k]) => !k.startsWith('SOUL_TRACE_')));
  const t0 = Date.now();
  const r = await run(process.execPath, ['--import', pathToFileURL(tap).href, '-e', ''], { cwd: root, env: { ...env, SOUL_TRACE_FILE: '' }, maxWallMs });
  return { ok: r.code === 0, ms: Date.now() - t0, ...(r.code === 0 ? {} : { error: (() => { const ls = (r.stderr || `exit ${r.code}`).split('\n').filter((l) => l.trim()); return (ls.find((l) => /\w*Error\b/.test(l)) ?? ls[0] ?? '').slice(0, 200); })() }) };
}

/** Attach capture to the effective scenario's traced seats (in place) and return the receipt section. */
export function attachTrace(scenario, { effective, runId, runDir, root = REPO_ROOT }) {
  if (!effective?.trace) return null;
  const dir = join(runDir, 'diagnostics'); mkdirSync(dir, { recursive: true });
  const seats = {};
  for (const s of scenario.seats ?? []) {
    if (!effective.trace.seats.includes(s.id)) continue;
    const f = join(dir, `${s.id}.trace.jsonl`);
    s.diagnostics = { trace: { tap: pathToFileURL(join(root, TRACE.tap)).href, file: f, run: runId, seat: s.id } };
    seats[s.id] = { file: relative(runDir, f), run: runId, seat: s.id };
  }
  return {
    capture: { capability: TRACE.capability, contract: TRACE.contract, tap: effective.trace.tap, seats },
    // Viewer and analysis are separate, explicit choices; neither starts with the run.
    viewer: effective.trace.inspector ? { command: 'node tools/playtest/runs/run.mjs inspect <runDir> --seat <id>', inspector: effective.trace.inspector, startedByRun: false } : { available: false, reason: effective.trace.inspectorReason },
    analysis: { command: null, readout: effective.trace.readout, startedByRun: false },
    sharing: 'none: traces are private run evidence (retention class evidence), never a publication input',
  };
}

/** Process arguments and environment for one CLI process of a traced seat; off (no trace) returns nothing to add. */
export function traceLaunch(diagnostics) {
  const t = diagnostics?.trace;
  if (!t) return { pre: [], env: undefined };
  return { pre: ['--import', t.tap], env: { SOUL_TRACE_FILE: t.file, SOUL_TRACE_RUN: t.run, SOUL_TRACE_SEAT: t.seat } };
}

/** After the run: what each trace file holds (no interpretation): bytes, hash, records, processes, losses, ids seen. */
export function summarizeTraces(runDir, section) {
  if (!section?.capture) return null;
  const out = {};
  for (const [seat, s] of Object.entries(section.capture.seats)) {
    const f = join(runDir, s.file);
    if (!existsSync(f)) { out[seat] = { ...s, present: false, note: 'no trace written (no traced CLI process ran, or every write failed)' }; continue; }
    const text = readFileSync(f, 'utf8'), lines = text.split('\n').filter(Boolean);
    const recs = lines.map((l) => { try { return JSON.parse(l); } catch { return null; } });
    const starts = recs.filter((r) => r?.kind === 'proc.start'), ends = recs.filter((r) => r?.kind === 'proc.end');
    const loss = (k) => ends.reduce((a, r) => a + (Number(r.stats?.[k]) || 0), 0);
    out[seat] = {
      ...s, present: true, bytes: statSync(f).size, sha256: sha256(text), records: lines.length, unparsed: recs.filter((r) => !r).length,
      processes: starts.length, closed: ends.length, http: recs.filter((r) => r?.kind === 'http').length,
      loss: { dropped: loss('dropped'), truncated: loss('truncated'), sinkFailures: loss('sinkFailures'), inFlightAtExit: loss('inFlightAtExit') },
      ids: { run: [...new Set(starts.map((r) => r.run ?? null))], seat: [...new Set(starts.map((r) => r.seat ?? null))] },
      commands: Object.fromEntries([...new Set(starts.map((r) => r.command))].map((c) => [c, starts.filter((r) => r.command === c).length])),
    };
  }
  return out;
}

// correlateRun (a trace against the old client's run records, read by runs/evaluate.mjs) went with #7806.
