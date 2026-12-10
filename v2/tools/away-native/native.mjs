// #5891: Away on the operating system's own scheduler, end to end: `away on` installs the real job (a systemd user
// timer, a Task Scheduler task or a launchd agent), an owner message is served by a turn the job starts, an idle stretch
// starts no turn while the job keeps firing, and `away off` removes the job and nothing fires after.
//
// The Soul's daemon is a stand-in on the Soul's own socket (no world is needed to prove the scheduler), and the harness is
// `stub-claude.mjs` (no model). Everything else is the real client: the CLI, the job, the launcher, the dispatcher.
//
// It installs a real OS job, so it runs only on a disposable CI runner (GITHUB_ACTIONS=true); anywhere else it refuses.
//   node native.mjs [--idle-minutes 60] [--work <dir>] [--out <file.json>]
import { createServer } from 'node:net';
import { execFile, spawn, spawnSync } from 'node:child_process';
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { delimiter, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { pinnedClient } from '../../client/test/compat/pinned/source.mjs';

// the real client is the one people are served (v2/client/release.json; #7364), fetched by hash (gh's sign-in or GH_TOKEN)
const client = await pinnedClient();
const { atSocket, runtimeOf } = await client.module('home/home.mjs');
const { installJob, removeJob } = await client.module('away/install.mjs');
const CLI = client.cli;
const STUB = fileURLToPath(new URL('./stub-claude.mjs', import.meta.url));
const SOUL = 's_native1';
const opt = (name, fallback) => { const k = process.argv.indexOf(`--${name}`); return k >= 0 ? process.argv[k + 1] : fallback; };
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const now = () => new Date().toISOString();

/** The stand-in daemon: away requests answered as the real daemon's contract describes, each one counted. */
function standIn() {
  const s = { pending: [], outcomes: [], claimed: null, mode: { enabled: false, generation: null }, asked: [] };
  const answer = (q) => {
    s.asked.push({ at: Date.now(), do: q.do ?? q.op });
    if (q.op !== 'away') return { ok: false, code: 'stand-in-unknown-op' };
    if (q.do === 'mode') { s.mode = { enabled: q.enabled, generation: q.generation }; return { ok: true }; }
    if (q.do === 'snapshot') return { ok: true, connected: true, ownerPresent: false, pending: s.pending, outcomes: s.outcomes, daemonClient: null };
    if (q.do === 'resting') return { ok: true };
    if (q.do === 'claim') {
      if (!s.mode.enabled || q.generation !== s.mode.generation) return { ok: false, code: 'away-generation' };
      s.claimed = { turnId: q.turnId, wakeIds: q.wakeIds };
      return { ok: true, pending: s.pending.filter((w) => q.wakeIds.includes(w.wakeId)) };
    }
    if (q.do === 'confirm') {
      if (!q.wakeIds?.length) return { ok: true };
      if (s.claimed?.turnId !== q.turnId) return { ok: false, code: 'away-not-claimed' };
      for (const id of q.wakeIds) { s.pending = s.pending.filter((w) => w.wakeId !== id); s.outcomes.push({ wakeId: id, turnId: q.turnId, event: 'completed', outcome: q.outcome }); }
      return { ok: true };
    }
    if (q.do === 'release') { s.claimed = null; return { ok: true }; }
    return { ok: false, code: 'stand-in-unknown' };
  };
  const server = createServer((c) => {
    let buf = '';
    c.on('data', (d) => { buf += d; const k = buf.indexOf('\n'); if (k < 0) return; let a; try { a = answer(JSON.parse(buf.slice(0, k))); } catch { a = { ok: false, code: 'stand-in-bad-request' }; } c.end(JSON.stringify(a) + '\n'); });
    c.on('error', () => {});
  });
  return { s, server };
}

/** The real client, as an owner runs it, in its own process while this one keeps answering as the Soul's daemon.
 * Gives its last JSON line, its exit status and its stderr. */
function cli(home, args, env) {
  return new Promise((ok) => {
    const c = spawn(process.execPath, [CLI, '--home', home, ...args], { env });
    let out = '', err = '';
    c.stdout.on('data', (d) => { out += d; }); c.stderr.on('data', (d) => { err += d; });
    c.on('close', (status) => {
      const line = out.trim().split('\n').filter((l) => l.startsWith('{')).pop();
      let json = null; try { json = JSON.parse(line); } catch { /* none */ }
      ok({ status, json, stderr: err.slice(-800) });
    });
  });
}

/** The scheduler's own word on the job: its exit status and only the lines that say whether it runs and how often
 * (no paths or process ids, so the result can be published). */
function scheduler(job) {
  const keep = { linux: /^\s*(\d+ timers? listed|Trigger:)/, win32: /^(Status|Last Run Time|Last Result|Next Run Time|Logon Mode):/, darwin: /^\s*(state|runs|last exit code|run interval) =/ }[process.platform];
  const run = (cmd, args) => { const r = spawnSync(cmd, args, { encoding: 'utf8' }); return { status: r.status, lines: `${r.stdout ?? ''}${r.stderr ?? ''}`.split(/\r?\n/).filter((l) => keep.test(l)).map((l) => l.trim()) }; };
  if (!job?.id) return null;
  if (process.platform === 'linux') return run('systemctl', ['--user', 'list-timers', '--all', `${job.id}.timer`, '--no-pager']);
  if (process.platform === 'win32') return run('schtasks.exe', ['/Query', '/TN', job.id, '/V', '/FO', 'LIST']);
  if (process.platform === 'darwin') return run('launchctl', ['print', `gui/${process.getuid()}/${job.id}`]);
  return null;
}

/** Why the scheduler refused the job, in its own words: the install again with every scheduler command's answer kept. */
async function whyRefused(home) {
  const seen = [], exec = (cmd, args) => new Promise((ok, fail) => execFile(cmd, args, (e, stdout, stderr) => {
    seen.push({ cmd, args: args.map((a) => (a.includes(home) ? '<home file>' : a)), code: e?.code ?? 0, out: `${stdout}${stderr}`.trim().slice(0, 400) });
    if (e) fail(Object.assign(e, { stderr })); else ok({ stdout, stderr });
  }));
  try { await installJob({ home, script: CLI, exec, env: process.env }); } catch { /* the refusal is the point */ }
  await removeJob({ home, exec: (c, a) => new Promise((ok) => execFile(c, a, () => ok({})) ) }).catch(() => {});
  return seen;
}

/** Waits until `f()` is truthy or `ms` passes; gives f's last value. */
async function until(f, ms, every = 2000) { const end = Date.now() + ms; for (;;) { const v = f(); if (v || Date.now() > end) return v; await sleep(every); } }

/** The result with no device paths (the client's answers name the files it removed): the run's folder, the temporary
 * folder and the user's home become placeholders, so the result can be published. */
function published(result, work) {
  const at = [[work, '<run folder>'], [tmpdir(), '<temp>'], [homedir(), '<user home>']].filter(([p]) => p);
  const clean = (v) => typeof v === 'string' ? at.reduce((t, [p, name]) => t.split(p).join(name), v)
    : Array.isArray(v) ? v.map(clean) : v && typeof v === 'object' ? Object.fromEntries(Object.entries(v).map(([k, x]) => [k, clean(x)])) : v;
  return clean(result);
}

async function main() {
  if (process.env.GITHUB_ACTIONS !== 'true') { console.error('native.mjs installs a real OS job; it runs only on a disposable CI runner (GITHUB_ACTIONS=true).'); process.exit(2); }
  const idleMin = Number(opt('idle-minutes', '60'));
  const work = opt('work', mkdtempSync(join(tmpdir(), 'away-native-'))), home = join(work, '.souls'), stubDir = join(work, 'bin');
  mkdirSync(join(home, 'souls', SOUL, 'memory'), { recursive: true }); mkdirSync(stubDir, { recursive: true });
  // The pinned client is an unpacked served client, so Away's job runs the home's installed client (`bin/eden.mjs`,
  // #5893), as on a person's machine; here that file hands each run to the pinned client's own command.
  mkdirSync(join(home, 'bin'), { recursive: true });
  writeFileSync(join(home, 'bin', 'eden.mjs'), `import { spawnSync } from 'node:child_process';\nprocess.exit(spawnSync(process.execPath, [${JSON.stringify(CLI)}, ...process.argv.slice(2)], { stdio: 'inherit' }).status ?? 1);\n`);
  writeFileSync(join(home, 'config.json'), JSON.stringify({ worlds: { local: { url: 'http://127.0.0.1:1/', gateway: 'ws://127.0.0.1:1/v2/ws' } } }));
  writeFileSync(join(home, 'credentials.json'), JSON.stringify({ souls: { [SOUL]: { local: { token: `soul-${'ab'.repeat(16)}-2.${'cd'.repeat(32)}` } } } }), { mode: 0o600 });
  // The harness on PATH the way an install leaves it: an executable `claude`, or npm's Windows shim and its JS entry.
  if (process.platform === 'win32') {
    writeFileSync(join(stubDir, 'claude.cmd'), '@echo off\r\nrem stand-in: the runner calls the JS entry directly\r\n');
    const entry = join(stubDir, 'node_modules', '@anthropic-ai', 'claude-code'); mkdirSync(entry, { recursive: true });
    writeFileSync(join(entry, 'cli.js'), `import(${JSON.stringify(pathToFileURL(STUB).href)});\n`);
  } else {
    writeFileSync(join(stubDir, 'claude'), `#!/bin/sh\nexec ${JSON.stringify(process.execPath)} ${JSON.stringify(STUB)} "$@"\n`); chmodSync(join(stubDir, 'claude'), 0o755);
  }
  const env = { ...process.env, PATH: `${stubDir}${delimiter}${process.env.PATH}` };
  delete env.CLAUDECODE; delete env.CODEX_THREAD_ID; delete env.CODEX_SANDBOX;

  const { s, server } = standIn();
  const socket = runtimeOf(home, SOUL).socket; mkdirSync(runtimeOf(home, SOUL).dir, { recursive: true });
  const listening = await new Promise((ok) => { server.once('error', (e) => ok(e)); atSocket(socket, (p) => server.listen(p, () => ok(null))); });
  if (listening) { console.log(JSON.stringify({ ok: false, platform: process.platform, failed: ['daemon-socket'], code: listening.code, say: 'The Soul socket path could not be listened on.' })); process.exit(1); }
  const turns = () => { try { return readFileSync(join(work, 'turns.jsonl'), 'utf8').trim().split('\n').filter(Boolean).map((l) => JSON.parse(l)); } catch { return []; } };
  const dispatches = (from, to = Infinity) => s.asked.filter((a) => a.do === 'resting' && a.at >= from && a.at < to).length;
  const checks = [], check = (id, pass, detail) => { checks.push({ id, pass: !!pass, detail }); console.log(`${pass ? 'PASS' : 'FAIL'} ${id}: ${JSON.stringify(detail)}`); };
  const result = { platform: process.platform, node: process.version, idleMinutes: idleMin, checks };
  let job = null;
  try {
    // 1. on: the real job is installed and the scheduler holds it.
    const on = await cli(home, ['away', 'on', '--harness', 'claude'], env);
    job = JSON.parse(readFileSync(join(home, 'away', 'state.json'), 'utf8')).job ?? null;
    check('on', on.json?.ok === true && on.json?.job?.installed === true, { status: on.status, answer: on.json, stderr: on.stderr });
    if (on.json?.code === 'away-job-refused') { result.refusedBecause = await whyRefused(home); console.log('refused because', JSON.stringify(result.refusedBecause)); }
    if (on.json?.ok !== true) throw Object.assign(new Error('away on failed: nothing else can be proved'), { code: 'away-on-failed' });
    const status = (await cli(home, ['away', 'status'], env)).json;
    check('on-loaded', status?.job?.loaded === true && status?.running === true, { job: status?.job, running: status?.running, code: status?.code });
    result.schedulerAfterOn = scheduler(job);

    // 2. turn: an owner message is served by a turn the job started (the job fires each minute).
    const t0 = Date.now();
    const fired = await until(() => dispatches(t0) > 0, 150_000);
    check('job-fires', fired, { firstDispatchAfterMs: s.asked.find((a) => a.do === 'resting' && a.at >= t0)?.at - t0 });
    const sent = Date.now(); s.pending.push({ wakeId: 'msg-native-1', kind: 'message', text: 'native proof', at: sent });
    const served = await until(() => s.outcomes.find((o) => o.wakeId === 'msg-native-1'), 180_000);
    const turn = turns().find((t) => t.claimed.some((c) => c.wakeIds.includes('msg-native-1')));
    check('turn', served && turn && turn.confirms.every((c) => c.ok), { messageToTurnEndMs: turn ? turn.at - sent : null, turn });
    await sleep(5000);
    const log = (await cli(home, ['away', 'status'], env)).json?.recent ?? [];
    check('turn-logged', log.some((r) => r.wakeId === 'msg-native-1' && r.event === 'completed'), { recent: log.slice(-4) });

    // 3. idle: no work waits, the job keeps firing, no turn starts.
    const idleFrom = Date.now(), turnsBefore = turns().length;
    console.log(`${now()} idle for ${idleMin} min`);
    await sleep(idleMin * 60_000);
    const idleTo = Date.now(), idleDispatches = dispatches(idleFrom, idleTo), idleTurns = turns().length - turnsBefore;
    check('idle-zero-turns', idleTurns === 0, { minutes: idleMin, turns: idleTurns });
    check('idle-job-kept-firing', idleDispatches >= Math.floor(idleMin * 0.8), { minutes: idleMin, dispatches: idleDispatches });
    result.schedulerAfterIdle = scheduler(job);

    // 4. off: the job is removed, the scheduler no longer holds it, and nothing fires after.
    const off = await cli(home, ['away', 'off'], env);
    check('off', off.json?.ok === true && off.json?.removed === true, { status: off.status, answer: off.json, stderr: off.stderr });
    const after = (await cli(home, ['away', 'status'], env)).json;
    check('off-unloaded', after?.enabled === false && after?.job?.loaded === false, { enabled: after?.enabled, job: after?.job });
    result.schedulerAfterOff = scheduler(job);
    const offAt = Date.now(); await sleep(150_000);
    check('off-quiet', dispatches(offAt) === 0, { dispatchesIn150s: dispatches(offAt) });
    check('files-gone', job && !existsSync(job.file) && !(job.service && existsSync(job.service)), { file: job?.file ? 'checked' : null });
  } catch (e) {
    if (e.code !== 'away-on-failed') throw e;
  } finally {
    if (job && !checks.some((c) => c.id === 'off')) await cli(home, ['away', 'off'], env);
    server.close();
    result.ok = checks.length > 0 && checks.every((c) => c.pass);
    result.turns = turns().length;
    if (opt('out')) writeFileSync(opt('out'), JSON.stringify(published(result, work), null, 2) + '\n');
    console.log(JSON.stringify({ ok: result.ok, platform: result.platform, turns: result.turns, failed: checks.filter((c) => !c.pass).map((c) => c.id) }));
  }
  process.exit(result.ok ? 0 : 1);
}
await main();
