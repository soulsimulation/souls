// What a served run starts, and its end (#8220). Each seat's Soul client is a background process of its own: it outlives
// the command that started it and the world it was paired with. A run that pairs served seats makes one `servedRun`,
// tells it each home before it pairs, and ends by its `stop`, on a pass, a failure or a signal.
//
//   const run = servedRun({ log });
//   const cli = run.seat(home, send);        // before `pair`: a seat that fails while it pairs is stopped too
//   run.onStop(() => world.stop());          // after the clients, the last added first
//   try { … } finally { await run.stop(); }
//
// A runner that pairs its seats through arena/new-engine/seat.mjs (`pairSeat`, `seatOf`) gets this for nothing: each
// seat's home is told to the process's one shared run (`sharedRun`, #8262). Whatever happens, a client a run's home
// records is not left running once the process has gone: on its exit, one still running is stopped by its pid.
// lib/client-starts.test.mjs fails a runner under tools/playtest that names a client's home (`SOULS_HOME`) and uses
// neither.
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { sleep } from './clock.mjs';

const EXITS = { SIGHUP: 129, SIGINT: 130, SIGTERM: 143 };

/** The processes whose command line names `text` (a run's folder, a home), this one left out: [{pid, command}]. */
export function processesNaming(text) {
  return execFileSync('ps', ['-axww', '-o', 'pid=,command='], { encoding: 'utf8', maxBuffer: 64_000_000 }).split('\n')
    .filter((l) => l.includes(text)).map((l) => ({ pid: Number.parseInt(l, 10), command: l.trim().replace(/^\d+\s+/, '') }))
    .filter((p) => p.pid !== process.pid);
}

/** The clients a home records (`souls/<id>/runtime/daemon.lock`) that still run, as pids. One counts only while its
 *  command line names the home: a recorded pid can be another program's by now. */
export function clientsOf(home) {
  const souls = join(home, 'souls');
  if (!existsSync(souls)) return [];
  const recorded = readdirSync(souls).map((id) => { try { return JSON.parse(readFileSync(join(souls, id, 'runtime/daemon.lock'), 'utf8')).pid; } catch { return null; } }).filter(Number.isSafeInteger);
  if (!recorded.length) return [];
  const running = new Set(processesNaming(home).map((p) => p.pid));
  return recorded.filter((pid) => running.has(pid));
}

const alive = (pid) => { try { process.kill(pid, 0); return true; } catch { return false; } };
async function gone(pids, ms) {
  for (const until = Date.now() + ms; pids.some(alive) && Date.now() < until;) await sleep(50);
  return !pids.some(alive);
}
/** `promise`, or `ms` at most. */
function within(promise, ms) {
  let timer = null;
  return Promise.race([promise, new Promise((ok) => { timer = setTimeout(ok, ms); })]).finally(() => clearTimeout(timer));
}

/** Ends a home's client by its own `quit` (its `stop` ends an act, never the client), then by the pid the home records
 *  when `quit` did not. `quit` goes only to a running client: the command starts one to answer it.
 *  → whether the pid was needed */
async function endHome(home, quit, quitMs) {
  const pids = clientsOf(home);
  if (!pids.length) return false;
  const sent = Promise.resolve().then(quit).catch(() => {});
  await within(sent, quitMs);
  if (await gone(pids, quitMs / 6)) return false;
  const kill = async () => {
    for (const signal of ['SIGTERM', 'SIGKILL']) {
      const now = clientsOf(home);
      for (const pid of now) { try { process.kill(pid, signal); } catch { /* gone */ } }
      if (await gone(now, 5000)) break;
    }
  };
  await kill();
  // a command still answering when the clients were stopped starts one again to answer (#8262): once it has, end that too
  await within(sent, 10_000);
  if (clientsOf(home).length) await kill();
  return true;
}

/** A client command (`souls.mjs`, `souls-god.mjs`, `soul.mjs`) this process started, still being answered. */
const COMMAND = /\/(?:souls|souls-god|soul)\.mjs(?:\s|$)/;
/** What a process can still do as it exits, synchronously: end each client command it started that is still being
 *  answered (one would start its client again to answer, after the process has gone), then end each client of the
 *  homes, recorded or still starting (its command line names the home), as `endHome` does: SIGTERM, up to 5 s to end
 *  (its save), then SIGKILL. The process ends only after them, so whoever waits on its exit finds none (#8619). */
function endAtExit(homes) {
  let rows = [];
  try { rows = execFileSync('ps', ['-axww', '-o', 'pid=,ppid=,command='], { encoding: 'utf8', maxBuffer: 64_000_000 }).split('\n'); } catch { /* none to read */ }
  for (const row of rows) {
    const [pid, ppid] = row.trim().split(/\s+/, 2).map(Number);
    if (ppid === process.pid && COMMAND.test(row)) { try { process.kill(pid, 'SIGKILL'); } catch { /* gone */ } }
  }
  const ending = new Map();  // pid → its home
  for (const dir of homes) {
    const starting = processesNaming(`--home ${dir} `).filter((p) => p.command.includes('daemon.mjs')).map((p) => p.pid);
    for (const pid of new Set([...clientsOf(dir), ...starting])) { try { process.kill(pid, 'SIGTERM'); ending.set(pid, dir); } catch { /* gone */ } }
  }
  // Still running: alive, and its command line still names its home (a pid can be another program's by now).
  const left = () => {
    const pids = [...ending.keys()].filter(alive);
    if (!pids.length) return [];
    let running = [];
    try { running = processesNaming('daemon.mjs'); } catch { return []; }
    return pids.filter((pid) => running.some((p) => p.pid === pid && p.command.includes(`--home ${ending.get(pid)} `)));
  };
  const nap = new Int32Array(new SharedArrayBuffer(4));
  for (const then of ['SIGKILL', null]) {
    for (const until = Date.now() + 5000; left().length && Date.now() < until;) Atomics.wait(nap, 0, 0, 50);
    if (!then) break;
    for (const pid of left()) { try { process.kill(pid, then); } catch { /* gone */ } }
  }
}

/**
 * One served run. SIGHUP, SIGINT and SIGTERM stop it and end the process; with `shared`, only when no other handler
 * listens for the signal (a runner's own handler ends the process, and the exit stops the clients). On the process's
 * exit before the stop has ended (a throw with no `finally`, a `process.exit`), each client still running is stopped by
 * its pid. `quitMs`: how long a client has for `quit`.
 * → {signal: aborts as the stop begins, home(dir, quit): a client home to end, seat(dir, send): a seat's home and its
 *    `cli`, starting(promise): what may still be starting a client, onStop(end), stop()}
 */
export function servedRun({ log = () => {}, quitMs = 30_000, shared = false } = {}) {
  const ending = new AbortController(), homes = new Map(), ends = [], going = new Set();
  let stopped = null;
  const atExit = () => endAtExit(homes.keys());
  process.on('exit', atExit);
  const end = async () => {
    ending.abort(new Error('the run is stopping'));
    await within(Promise.allSettled(going), 30_000);  // a client being started is recorded once its command has answered
    await Promise.all([...homes].map(async ([dir, quit]) => {
      if (await endHome(dir, quit, quitMs)) log(`a client did not end on quit; stopped by its pid: ${dir}`);
    }));
    for (const f of ends.splice(0).reverse()) await Promise.resolve().then(f).catch((e) => log(`stopping: ${e.message}`));
    for (const s of Object.keys(EXITS)) process.off(s, interrupted);
    process.off('exit', atExit);
  };
  const stop = () => (stopped ??= end());
  const interrupted = (s) => {
    if (shared && process.listenerCount(s) > 1) return;  // the runner's own handler ends the process; its exit ends the clients
    log(`${s}: stopping`); stop().then(stopInterrupted).finally(() => process.exit(EXITS[s]));
  };
  for (const s of Object.keys(EXITS)) process.on(s, interrupted);
  const home = (dir, quit) => { homes.set(dir, quit); };
  const starting = (promise) => { const done = () => going.delete(promise); going.add(promise); promise.then(done, done); return promise; };
  return {
    signal: ending.signal, home, starting, stop, onStop: (f) => { ends.push(f); },
    seat(dir, send) {
      home(dir, () => send('quit'));
      return async (...words) => {
        ending.signal.throwIfAborted();  // a command sent to a stopped client would start it again
        const sent = send(...words);
        return ['pair', 'start'].includes(words[0]) ? starting(sent) : sent;
      };
    },
  };
}

const onInterrupt = new Set();
/** Something a runner started that outlives its process unless stopped, as a world's process group does (#8262): when
 *  a served run ends the process on a signal, the runner's own `finally` never runs, so `stop` is run then, after the
 *  run's clients have ended. A run that ends any other way leaves it to the runner (which may keep it).
 *  → off(): once the runner has stopped it itself */
export function stopsOnInterrupt(stop) {
  const entry = { stop };
  onInterrupt.add(entry);
  return () => { onInterrupt.delete(entry); };
}
async function stopInterrupted() {
  const all = [...onInterrupt].reverse();
  onInterrupt.clear();
  await within(Promise.allSettled(all.map(({ stop }) => Promise.resolve().then(stop))), 30_000);
}

let theShared = null;
/** The process's one shared run (#8262): what `pairSeat` and `seatOf` tell each seat's home to, and a runner that starts
 *  a client by hand may too (`sharedRun().home(home, quit)`). Stopped by a signal, or at the process's exit. */
export function sharedRun() {
  return (theShared ??= servedRun({ log: (l) => console.error(`served-run: ${l}`), shared: true }));
}
