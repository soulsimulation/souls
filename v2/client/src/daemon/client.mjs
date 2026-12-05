// Talking to a Soul's daemon (Engine v2 R6, #2700), and starting it on the first command. The daemon is spawned
// detached, in its own session, with its output going to its log, so it outlives the command and the chat that ran
// it. It is given the home, the Soul's id and the library's folder; never the token, and an environment with none
// of the caller's variables but PATH.
//
//   node v2/client/src/daemon/client.mjs <op> [--soul <id>] [--verb <verb>]      prints the daemon's answer, as JSON
//     [--for <message id>] (an act serving an owner's message) [--seconds <n>] (wait's, R13: a harness's reader)
//   The home is SOULS_HOME, else the nearest .souls; the library is SOULS_REPLICA_PKG, else v2/target/wasm-load/pkg.

import { isMain } from '../../../../tools/lib/is-main.mjs';
import { spawn } from 'node:child_process';
import { openSync, readFileSync } from 'node:fs';
import { createConnection } from 'node:net';
import { homedir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { atSocket, findHome, runtimeOf, soulsWithTokens } from '../home/home.mjs';

const here = dirname(fileURLToPath(import.meta.url));
export const DEFAULT_PKG = resolve(here, '../../../target/wasm-load/pkg');

/** One request to the daemon at `socket`; its answer. Rejects if no daemon listens there. */
export function request(socket, req, ms = 5000) {
  return new Promise((ok, fail) => {
    const c = atSocket(socket, (path) => createConnection(path));
    let buf = '';
    const timer = setTimeout(() => { c.destroy(); fail(Object.assign(new Error('daemon-not-answering'), { code: 'daemon-not-answering' })); }, ms);
    c.on('connect', () => c.write(JSON.stringify(req) + '\n'));
    c.on('data', (d) => {
      buf += d;
      const k = buf.indexOf('\n');
      if (k >= 0) { clearTimeout(timer); c.end(); ok(JSON.parse(buf.slice(0, k))); }
    });
    c.on('error', (e) => { clearTimeout(timer); fail(e); });
    // K25: a daemon that ended mid-request (quit, a crash) closes the socket with no answer: said now, not at the timeout.
    c.on('close', () => { clearTimeout(timer); fail(Object.assign(new Error('daemon-closed'), { code: 'daemon-closed' })); });
  });
}

/** How long a daemon just started may take to listen: its library loaded and its state read, on a machine under load. */
export const READY_WITHIN = 60_000;

function launch(home, soul, pkg, ready) {
  const rt = runtimeOf(home, soul);
  const out = openSync(rt.log, 'a', 0o600);
  const child = spawn(process.execPath, [join(here, 'daemon.mjs'), '--home', home, '--soul', soul, '--pkg', pkg, ...(ready ? ['--ready-fd', '3'] : [])], {
    detached: true,
    cwd: rt.dir,
    stdio: ['ignore', out, out, ...(ready ? ['pipe'] : [])],
    // SOULS_REPLACED_RETRY_MS: a test's shorter wait between a replaced daemon's asks whether the Soul is free.
    env: { PATH: process.env.PATH ?? '', ...(process.env.SOULS_REPLACED_RETRY_MS ? { SOULS_REPLACED_RETRY_MS: process.env.SOULS_REPLACED_RETRY_MS } : {}) },
  });
  child.unref();
  return child;
}

/** Starts the Soul's daemon, detached; gives its pid. A daemon already running refuses this one by name. */
export function start(home, soul, pkg = DEFAULT_PKG) {
  return launch(home, soul, pkg, false).pid;
}

/**
 * Starts the Soul's daemon and waits for its word that it listens (#4700: a fixed wait of 5 s was too short for a
 * first command on a loaded machine, which then failed `connect ENOENT`): `{ready: true}`, `{exited: code}` when it
 * ended first (3: another daemon of this Soul runs, or is starting), or `{}` after `within` with no word.
 */
export function startReady(home, soul, pkg = DEFAULT_PKG, within = READY_WITHIN) {
  const child = launch(home, soul, pkg, true), pipe = child.stdio[3];
  return new Promise((ok) => {
    let said = '';
    const done = (v) => { clearTimeout(timer); child.removeListener('exit', ended); pipe?.destroy(); ok(v); };
    const ended = (code) => done({ exited: code });
    const timer = setTimeout(() => done({}), within);
    pipe.on('data', (d) => { said += d; if (said.includes('ready\n')) done({ ready: true }); });
    pipe.on('error', () => {});
    child.on('exit', ended);
    child.on('error', () => done({ exited: -1 }));
  });
}

/** The last line of the daemon's log: why it ended (it never holds the token). */
function lastLine(log) {
  try { return readFileSync(log, 'utf8').trim().split('\n').at(-1).replace(/^\S+ /, '').slice(0, 160); } catch { return 'no log'; }
}

/**
 * Sends `req` to the Soul's daemon, starting it first if none answers and waiting until it listens. The library is
 * the served client's (the loader's SOULS_REPLICA_PKG) unless named, so Away's restarts start a served daemon too.
 */
export async function call(home, soul, req, { pkg = process.env.SOULS_REPLICA_PKG ?? DEFAULT_PKG, within = READY_WITHIN, ms = 5000 } = {}) {
  const rt = runtimeOf(home, soul);
  try {
    return await request(rt.socket, req, ms);
  } catch (e) {
    if (!['ENOENT', 'ECONNREFUSED'].includes(e.code)) throw e;
  }
  const t0 = Date.now(), launched = await startReady(home, soul, pkg, within);
  // 3: another daemon of this Soul runs, or is starting; 5: one listens on the socket already. Either is asked.
  if (launched.exited !== undefined && launched.exited !== 3 && launched.exited !== 5) {
    throw Object.assign(new Error(`the daemon ended as it started (${launched.exited}): ${lastLine(rt.log)}`), { code: 'daemon-not-started' });
  }
  // Listening, or another daemon of this Soul's: its socket is asked until it answers.
  const until = launched.ready ? Date.now() + 1000 : t0 + within;
  for (;;) {
    try {
      return { ...(await request(rt.socket, req, ms)), started: true };
    } catch (e) {
      if (!['ENOENT', 'ECONNREFUSED'].includes(e.code) || Date.now() > until) throw e;
      await new Promise((r) => setTimeout(r, 25));
    }
  }
}

if (isMain(import.meta.url)) {
  const args = process.argv.slice(2);
  const opt = (n) => { const k = args.indexOf(n); return k >= 0 ? args[k + 1] : undefined; };
  const home = findHome({ cwd: process.cwd(), env: process.env, homedir: homedir() });
  const souls = soulsWithTokens(home);
  const soul = opt('--soul') ?? (souls.length === 1 ? souls[0] : undefined);
  try {
    if (!soul) throw Object.assign(new Error(`name a Soul with --soul: ${souls.join(', ') || 'none has a token'}`), { code: 'which-soul' });
    const req = { op: args[0] ?? 'status', ...(opt('--verb') ? { verb: opt('--verb') } : {}),
      ...(opt('--for') ? { for: opt('--for') } : {}), ...(opt('--seconds') ? { seconds: Number(opt('--seconds')) } : {}) };
    const ms = 5000 + (req.op === 'wait' ? 1000 * Math.min(Number(req.seconds ?? 30), 600) : 0);
    console.log(JSON.stringify(await call(home, soul, req, { pkg: process.env.SOULS_REPLICA_PKG ?? DEFAULT_PKG, ms })));
  } catch (e) {
    console.log(JSON.stringify({ ok: false, code: e.code ?? 'failed', detail: String(e.message ?? e).slice(0, 200) }));
    process.exitCode = 1;
  }
}
