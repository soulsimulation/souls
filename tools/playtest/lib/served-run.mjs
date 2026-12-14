// What a served run starts, and its end (#8220). Each seat's Soul client is a background process of its own: it outlives
// the command that started it and the world it was paired with. A run that pairs served seats makes one `servedRun`,
// tells it each home before it pairs, and ends by its `stop`, on a pass, a failure or a signal.
//
//   const run = servedRun({ log });
//   const cli = run.seat(home, send);        // before `pair`: a seat that fails while it pairs is stopped too
//   run.onStop(() => world.stop());          // after the clients, the last added first
//   try { … } finally { await run.stop(); }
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
  await within(Promise.resolve().then(quit).catch(() => {}), quitMs);
  if (await gone(pids, quitMs / 6)) return false;
  for (const signal of ['SIGTERM', 'SIGKILL']) {
    for (const pid of clientsOf(home)) { try { process.kill(pid, signal); } catch { /* gone */ } }
    if (await gone(pids, 5000)) break;
  }
  return true;
}

/**
 * One served run. SIGHUP, SIGINT and SIGTERM stop it and end the process. `quitMs`: how long a client has for `quit`.
 * → {signal: aborts as the stop begins, home(dir, quit): a client home to end, seat(dir, send): a seat's home and its
 *    `cli`, starting(promise): what may still be starting a client, onStop(end), stop()}
 */
export function servedRun({ log = () => {}, quitMs = 30_000 } = {}) {
  const ending = new AbortController(), homes = new Map(), ends = [], going = new Set();
  let stopped = null;
  const end = async () => {
    ending.abort(new Error('the run is stopping'));
    await within(Promise.allSettled(going), 30_000);  // a client being started is recorded once its command has answered
    await Promise.all([...homes].map(async ([dir, quit]) => {
      if (await endHome(dir, quit, quitMs)) log(`a client did not end on quit; stopped by its pid: ${dir}`);
    }));
    for (const f of ends.splice(0).reverse()) await Promise.resolve().then(f).catch((e) => log(`stopping: ${e.message}`));
    for (const s of Object.keys(EXITS)) process.off(s, interrupted);
  };
  const stop = () => (stopped ??= end());
  const interrupted = (s) => { log(`${s}: stopping`); stop().finally(() => process.exit(EXITS[s])); };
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
