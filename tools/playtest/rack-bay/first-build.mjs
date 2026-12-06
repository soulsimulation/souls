#!/usr/bin/env node
// Joined-build entrypoint and reusable creator setup geometry. All parts are
// staged before the measured run; participants only join the open build.
import {readFileSync} from 'node:fs';
import {join} from 'node:path';
import {isMain} from '../../lib/is-main.mjs';
import {REPO_ROOT} from '../../lib/paths.mjs';

export const TEMPLATE = 'worlds/templates/empty/genesis.json';
export const FACTS = 'worlds/templates/empty/facts.json';
export const PLAN = 'content/kinds/construction/deck_row_2.json';
/** The row's middle on the plain, metres (the entry point is 0,0). Runs 10 to 12 placed it: at z 10, frame 3's top raise
 *  station (z 16.6) was refused walk.no-ground-there, its nearest point 0.7 m short and out of the lifter's reach; nearer
 *  the entry, frame 1 lies by it, where the first-born Soul (which cannot walk) stands and blocks the way round its top. */
export const ROW = [4, 8.5];
/** Each place of the plan: its kind and its point, metres from the row's middle [x, z], read from the plan's entry. */
export function places(entry = JSON.parse(readFileSync(join(REPO_ROOT, PLAN), 'utf8'))) {
  return Object.fromEntries(Object.entries(entry.slots).map(([name, s]) => [name, { kind: s.kinds[0], at: [s.at_mm[0] / 1000, s.at_mm[2] / 1000] }]));
}
const P = places();
const named = (kind) => Object.keys(P).filter((n) => P[n].kind === kind);
/** Where the creator lays each loose part (E302's piles), metres from the row's middle: a low beam 2.4 m outside the row
 *  on its own side, a high one 3 m, level with its place; a 2x4 4.7 m east, level with its place; a sheet under its
 *  place; the flight 0.8 m west and 2.4 m south of its place. */
export function pileOf(name) {
  const [x, z] = P[name].at;
  if (/^beam_/.test(name)) return [Math.sign(x) * (/low/.test(name) ? 2.4 : 3), z];
  if (/^joist_/.test(name)) return [4.7, z];
  if (/^sheet_/.test(name)) return [0, z];
  if (name === 'stair') return [x - 0.8, z - 2.4];
  throw new Error(`no pile for ${name}`);
}
/** A frame lies with its foot this far off its place along the way it lies (E302's FOOT_OFF), m. */
const FOOT_OFF = 0.06;
/** A frame lying with its top toward −z (dir −1) or +z (dir 1): the creator lays a loose frame top along +x, and a turn
 *  about +y of 90000 millidegrees takes +x to −z. */
const lieYaw = (dir) => (dir < 0 ? 90000 : -90000);
/** The wide camera (both bays, the piles and the crews, from the south-east) and the closer one on bay 1 from the
 *  north-east, the stair beyond it, for stills; the old page's eye and at, metres. */
export const CAMERAS = { wide: ['12.7,4.8,15.1', '4,1.1,8.5'], close: ['10,3.6,4', '3.5,1.4,7.5'] };
const at3 = ([x, z]) => [ROW[0] + x, 0, ROW[1] + z];
const title = (name) => name.replaceAll('_', ' ');

/** The creator's first batch: the plan, the beams, the 2x4s and the flight, lying, titled as the Souls find them. */
export function partsBatch(ground) {
  const ops = [{ op: 'place', name: 1, kind: 'mars:deck_row_2', in: ground, at: at3([0, 0]), title: 'deck row' }];
  for (const n of [...named('mars:deck_beam'), ...named('mars:two_by_four'), 'stair']) ops.push({ op: 'place', name: ops.length + 1, kind: P[n].kind, in: ground, at: at3(pileOf(n)), title: title(n) });
  return ops;
}
/** A frame laid lying with its foot at its place, its top toward `dir`: the creator lays a loose frame by its middle,
 *  half its height from its foot (a first run laid its middle there: the raise was refused, its foot 1769 mm off). */
export const frameBatch = (ground, name, dir) => [{ op: 'place', name: 1, kind: P[name].kind, in: ground, at: at3([P[name].at[0], P[name].at[1] + dir * (FOOT_OFF + 3.658 / 2)]), yaw: lieYaw(dir), title: title(name) }];
export const sheetsBatch = (ground) => named('mars:plywood_sheet').map((n, k) => ({ op: 'place', name: k + 1, kind: P[n].kind, in: ground, at: at3(pileOf(n)), title: title(n) }));


export {runJoinedBuild} from './build-case.mjs';

/** Retain useful failure identity without copying messages, child output, arguments or absolute stack paths. */
export function safeBuildFailure(error, {root = REPO_ROOT} = {}) {
  const codes = new Set(['ENOENT','EACCES','EPERM','EMFILE','ENFILE','ENOMEM','EAGAIN','ENOSPC','ECONNREFUSED','ECONNRESET','ETIMEDOUT','EPIPE','ERR_MODULE_NOT_FOUND','ERR_PACKAGE_PATH_NOT_EXPORTED']);
  const out = {name: ['Error','TypeError','RangeError','SyntaxError','ReferenceError','AggregateError'].includes(error?.name) ? error.name : 'Error', code: codes.has(error?.code) ? error.code : null, source: null};
  for (const line of String(error?.stack ?? '').split('\n').slice(1)) {
    const start = line.indexOf(root + '/'); if (start < 0) continue;
    const source = line.slice(start + root.length + 1).match(/^((?:tools\/|apps\/web\/src\/|v2\/client\/src\/)[A-Za-z0-9_./-]+\.(?:mjs|js|ts):\d+:\d+)\)?$/)?.[1];
    if (source && !source.split('/').some(part => part === '..' || part === '_private')) { out.source = source; break; }
  }
  if (error?.childExit) {
    const c = error.childExit, signals = new Set(['SIGTERM','SIGKILL','SIGINT','SIGHUP','SIGABRT','SIGSEGV','SIGPIPE','SIGBUS','SIGQUIT']);
    out.childExit = {step: c.step === 'creator-pair' ? c.step : 'creator-command', operation: ['pair','describe','batch','place','turn','stop','list','query','remove'].includes(c.operation) ? c.operation : null, status: Number.isSafeInteger(c.status) ? c.status : null,
      signal: signals.has(c.signal) ? c.signal : null, stderrBytes: Number.isSafeInteger(c.stderrBytes) && c.stderrBytes >= 0 ? c.stderrBytes : 0,
      spawnCode: codes.has(c.spawnCode) ? c.spawnCode : null};
  }
  if (error?.viewerWait?.reason === 'deadline') out.viewerWait = {reason: 'deadline'};
  else if (error?.viewerWait?.reason === 'viewer-error') {
    const first = error.viewerWait.error;
    const {code, source} = safeBuildFailure({code: first?.code, stack: typeof first === 'string' ? first : first?.stack}, {root});
    out.viewerWait = {reason: 'viewer-error', diagnostic: {code, source}};
  }
  return out;
}

/** Keep the viewer's unchanged predicate and default deadline, retaining why its wait returned false. */
export async function waitForBuildViewer(viewer, predicate, message) {
  if (await viewer.until(predicate)) return;
  const error = new Error(message);
  // Raw worker stack strings stay non-enumerable and only pass through the safe parser for evidence.
  Object.defineProperty(error, 'viewerWait', {value: viewer.errors.length
    ? {reason: 'viewer-error', error: viewer.errors[0]} : {reason: 'deadline'}});
  throw error;
}

/** The run's first exception wins. Record it before cleanup, and still attempt every owned cleanup. */
export async function preserveBuildFailure(work, cleanups, recordFailure) {
  let failed = false, first, result;
  const note = (error, phase) => { try { recordFailure?.(error, phase); } catch { /* evidence I/O cannot replace the original exception */ } };
  try { result = await work(); } catch (error) { failed = true; first = error; note(error, 'run'); }
  for (const cleanup of cleanups()) {
    try { await cleanup(); } catch (error) { note(error, 'cleanup'); if (!failed) { failed = true; first = error; } }
  }
  if (failed) throw first;
  return result;
}

if (isMain(import.meta.url)) {
  import('./build-runtime.mjs').then(({main}) => main()).then(code => { process.exitCode = code; }, error => {
    console.error('first-build: local joined-build setup or observation failed', JSON.stringify(safeBuildFailure(error)));
    process.exitCode = 1;
  });
}
