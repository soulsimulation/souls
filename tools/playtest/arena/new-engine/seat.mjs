// A playtest seat on the new engine (0.135 P1): one Soul paired as v2/client/served/e2e/world.test.mjs pairs one (the
// new client's `pair.mjs` against the directory, approved once by a test person through the dev sign-in), then joined
// with `life:join`, and driven only by the client's thin command (`src/cli/souls.mjs`, `seatClient`). Each command and
// its JSON answer is appended to the seat's transcript (`commands.jsonl`). No model runs here: a seat is a home and a
// command line; whoever drives it (a script, a director, an agent) chooses the words.
//
//   const seat = await pairSeat({ world, dir, label, pkg });   // world: arena/new-engine/world.mjs startWorld's answer
//   await seat.join(); await seat.cli('act', '<id>', '--wait'); await seat.events(); await seat.stop();
//
// Each seat pairSeat pairs has its home told to a served run (lib/served-run.mjs, #8262): the runner's own (`run`),
// else the process's shared one. So its client ends with the run, however the run ends, though the runner never calls
// `stop`.
import { spawn } from 'node:child_process';
import { appendFileSync, mkdirSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { REPO_ROOT } from '../../../lib/paths.mjs';
import { sleep } from '../../lib/clock.mjs';
import { pinnedClient } from '../../../lib/pinned-client.mjs';
import { sharedRun } from '../../lib/served-run.mjs';

let client = null, known = null;
/** The client a seat runs (#7363): soul's source (`SOUL_CLIENT_SRC=<a soul checkout>/src`) where a run needs unreleased
 *  client code, else the release the worlds serve (v2/client/release.json), fetched by its hash and unpacked once
 *  (`pinnedClient`). Asked for when a seat first runs it, so a module that only imports this one fetches nothing.
 *  `{src, cli, pair, god}`: the client's source folder, its thin command, `pair.mjs` and the creator's command. */
export function seatClient() {
  const of = (src) => ({ src, cli: join(src, 'cli/souls.mjs'), pair: join(src, 'pair/pair.mjs'), god: join(src, 'creator/souls-god.mjs') });
  client ??= (process.env.SOUL_CLIENT_SRC ? Promise.resolve(of(resolve(process.env.SOUL_CLIENT_SRC))) : pinnedClient().then((c) => of(c.src)))
    .then((c) => (known = c));
  return client;
}
/** seatClient's answer once it has come, else null: fetches nothing. */
export const seatClientNow = () => known;
export const REPLICA_PKG = process.env.SOULS_REPLICA_PKG ?? join(REPO_ROOT, 'v2/target/wasm-load/pkg');

/** The last JSON line of a command's output, or null. */
export function lastJson(text) {
  for (const line of String(text).trim().split('\n').reverse()) { try { return JSON.parse(line); } catch { /* not JSON */ } }
  return null;
}

/** The child's environment: only what the client needs (no launcher variables, never a model key), its home named. */
export const seatEnv = (home, pkg = REPLICA_PKG) => ({ PATH: process.env.PATH, HOME: process.env.HOME, SOULS_HOME: home, SOULS_REPLICA_PKG: pkg, BRAIN_MODE: 'fake' });

/** pair.mjs's arguments for a world (as the e2e test passes them). */
export const pairArgs = (world, label) => ['--directory', world.directory, '--world', world.world, '--gateway', world.gateway,
  '--device', 'playtest machine', '--label', label, '--advert', `${world.page}views/world.json`];

function runNode(args, { env, cwd, timeoutMs = 120_000, onText } = {}) {
  return new Promise((ok) => {
    const p = spawn(process.execPath, args, { cwd, env, stdio: ['ignore', 'pipe', 'pipe'] });
    let out = '', err = '';
    const t = setTimeout(() => p.kill('SIGKILL'), timeoutMs);
    p.stdout.on('data', (d) => { out += d; onText?.(out); });
    p.stderr.on('data', (d) => { err += d; });
    p.on('close', (code) => { clearTimeout(t); ok({ code, out, err }); });
  });
}

/** Pairs one Soul: pair.mjs asks, the test person `owner` (default `label`) approves, the token comes back into the
 *  seat's home. `name`: the Soul's name, saved by its owner on the directory (`/v1/account/souls/profile`), which the
 *  world gives its body (the page's name tag, its search).
 *  `at`: the one folder that is both the seat's folder and its home, as a person's `~/.souls` is; by default the home is
 *  `<dir>/<label>/.souls`.
 *  `approve(code)`: how the owner approves instead of the directory's dev approval (the smoke clicks the page's card).
 *  `run`: the served run the seat's client ends with (default the process's shared one). */
export async function pairSeat({ world, dir, label, owner = label, name = null, pkg = REPLICA_PKG, approveMs = 60_000, approve = null, at = null, run = sharedRun() }) {
  if (!/^[a-z][a-z0-9-]{0,31}$/.test(label ?? '')) throw new Error('label: lowercase letters, digits, dashes');
  const folder = at ? resolve(at) : resolve(dir, label), home = at ? folder : join(folder, '.souls'), log = join(folder, 'commands.jsonl');
  mkdirSync(folder, { recursive: true });
  const env = seatEnv(home, pkg);
  endsWith(run, { folder, home, env });  // before pairing: a seat that fails while it pairs is ended too
  let asked = null;
  const asking = runNode([(await seatClient()).pair, ...pairArgs(world, label)], { cwd: folder, env, timeoutMs: approveMs + 30_000,
    onText: (t) => { asked ??= t.split('\n').map((l) => { try { return JSON.parse(l); } catch { return null; } }).find((j) => j?.step === 'approve') ?? null; } });
  const until = Date.now() + approveMs;
  while (!asked && Date.now() < until) await sleep(50);
  if (!asked) throw new Error(`${label}: no pairing code in ${approveMs / 1000} s`);
  if (approve) await approve(asked.code);   // the owner approves some other way (a page's card): resolves once done
  else {
    const approved = await fetch(new URL('/v1/pair/approve', world.directory), { method: 'POST', headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ code: asked.code, confirm: true, test_person: owner }) });
    if (approved.status !== 200) throw new Error(`${label}: the owner's approval answered ${approved.status}`);
  }
  const done = await asking;
  const said = lastJson(done.out);
  if (done.code !== 0 || !said?.ok) throw new Error(`${label}: pairing failed: ${done.out.slice(-300)} ${done.err.slice(-300)}`);
  if (name) {
    // the directory keys the Soul as its owner's list names it (`soul-<hex>-<n>`; the client's `s_<hex>-<n>`)
    const post = (path, body) => fetch(new URL(path, world.directory), { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ ...body, test_person: owner }) });
    const mine = (await (await post('/v1/account/souls', {})).json()).souls ?? [];
    const key = mine.find((s) => s.soul.replace(/^soul-/, '') === said.soul.replace(/^s_/, ''))?.soul ?? said.soul;
    const named = await post('/v1/account/souls/profile', { soul: key, name });
    if (named.status !== 200) throw new Error(`${label}: naming the Soul ${name} answered ${named.status} ${await named.text().catch(() => "")} (a name is the world's once)`);
  }
  return seatOf({ label, folder, home, soul: said.soul, env, log, under: run });
}

/** Tells `run` the seat's home, ended by the client's own `quit`. */
function endsWith(run, { folder, home, env }) {
  run.home(home, async () => runNode([(await seatClient()).cli, 'quit'], { cwd: folder, env, timeoutMs: 30_000 }));
}

/** A seat over an already paired home. The home may be another process's (a seat's own policy, a run over a live seat's
 *  folder): its client ends with `run` only when one is given.
 *  `under`: the run whose stop the seat's commands answer to (default `run`): once it is stopping a command is refused,
 *  since one sent to a stopped client starts it again, and the stop waits for those already sent (#8262). */
export function seatOf({ label, folder, home, soul, env, log, run = null, under = run }) {
  if (run) endsWith(run, { folder, home, env });
  let body = null;
  const seat = {
    label, soul, home, folder,
    info: () => ({ id: label, soulId: soul, body, home }),
    /** The thin command with this seat's Soul; → its JSON answer (or {ok:false, raw}) */
    async cli(...words) {
      under?.signal.throwIfAborted();
      const t = Date.now();
      const sent = seatClient().then((c) => runNode([c.cli, ...words, '--soul', soul], { cwd: folder, env, timeoutMs: 120_000 }));
      const r = await (under ? under.starting(sent) : sent);
      const answer = lastJson(r.out) ?? { ok: false, raw: (r.out + r.err).slice(-500) };
      appendFileSync(log, JSON.stringify({ at: t, ms: Date.now() - t, words, answer }) + '\n');
      return answer;
    },
    /** Joins the world (`life:join`) and learns this seat's body id from its own copy (`status`'s `body`). */
    async join({ ms = 30_000 } = {}) {
      const a = await seat.cli('act', 'life:join', '--wait');
      const until = Date.now() + ms;
      while (!body && Date.now() < until) {
        body = (await seat.cli('status')).body ?? null;
        if (!body) await sleep(250);
      }
      return { answer: a, body };
    },
    /** The daemon's events after `since` (the gateway's answers among them), without taking them from `wait`. */
    events: (since = null) => seat.cli('events', ...(since != null ? ['--since', String(since)] : [])),
    /** Ends the daemon. */
    stop: () => seat.cli('quit').catch(() => null),
  };
  return seat;
}
