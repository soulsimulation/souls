#!/usr/bin/env node
// #5888: Away at 5, 20 and 50 Souls in one home, under even and uneven owner load (docs/architecture/scaling.md), on a
// local fake-mind world: `worldd gateway-link` (one room of N bodies), `directoryd` with its mailbox and `gatewayd
// --mailbox`, as the client's own cli/listen.test.mjs runs them. No model and no OS job: away is switched on through the
// client's own setMode, the dispatcher is run once a tick in a process of its own (dispatch-once.mjs, as the job's
// launcher would), and the harness is stub-harness.mjs, which reads each claimed Soul's brief, confirms and acks its
// wakes, and exits.
//
//   node v2/tools/bench/away-scale/away-scale.mjs [--bin <dir>] [--pkg <replica pkg>] [--souls 5,20,50]
//        [--shapes uniform,event] [--repeats 2] [--seconds 300] [--tick 60] [--wake-sec 60] [--settle 20]
//        [--seed away-scale] [--out <dir>] [--work <dir>] [--plan]
//
//   --bin       worldd, gatewayd and directoryd (default v2/target/release)
//   --pkg       replica's wasm-bindgen package (default the client's, v2/target/wasm-load/pkg)
//   --shapes    tools/bench/capacity/profiles/shapes.json agents shapes: uniform is the even arm, event the uneven one
//               (a few owners send most messages, in runs, with crowd moments), each paced to one owner message per
//               --wake-sec seconds for the median Soul
//   --seconds   the measured window; --tick: the dispatcher's period (the OS job's is 60 s)
//   --work      the worlds' and homes' parent (sockets need a short path; default /dev/shm on Linux, else the tmp dir)
//   --plan      print the arms and each one's schedule summary, start nothing
//
// Per arm it reports each daemon's memory (RSS sampled every 5 s; peak where the OS keeps it) and CPU over the window,
// the dispatcher's start to the harness's spawn, each owner message's send to the turn that served it, the turn
// prompt's and briefs' bytes, the dispatcher's own peak memory and CPU, and the world's three programs' memory, each
// against EXPECTED, written before the first run. Writes report.json and table.md to --out.
import { spawn, execFileSync } from 'node:child_process';
import { createHash, randomBytes } from 'node:crypto';
import { chmodSync, existsSync, mkdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { SHAPES, schedule } from '../../../../tools/bench/capacity/profiles/shapes.mjs';
import { pinnedClient } from '../../../client/test/compat/pinned/source.mjs';

const repo = resolve(dirname(fileURLToPath(import.meta.url)), '../../../..');
const HERE = dirname(fileURLToPath(import.meta.url));
/** The client people are served (v2/client/release.json; #7364), fetched by hash and unpacked once, when an arm runs. */
let CLIENT;
const BODY_SCOPE = '2b'.repeat(16); // the toggles world's ids (worldd checkers/toggles.rs): root 0, room 1, body i at 2 + 2i

/** Written before the first run (#5888): what one daemon per Soul should cost, so a reader sees expected against
 *  measured. Memory and CPU are linear in Souls; the dispatcher asks every daemon in turn, so its time grows with them. */
export const EXPECTED = {
  daemonRssMb: 60, // a Node 22 process (about 45 MB) with replica's WASM and one Soul's state
  daemonCpuPct: 0.5, // of one core, each, in a still world with a few owner messages a minute
  spawnMs: (n) => 250 + 10 * n, // the dispatcher's node start and imports, then a snapshot, a resting note and a claim per Soul
  promptBytes: (souls, wakes) => 1300 + 30 * souls + 40 * wakes, // turnPrompt's text with a client path of about 80 characters, then the claimed ids as JSON
  dispatcherRssMb: 70, // one Node process, whatever the number of Souls
};

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const pct = (xs, p) => { if (!xs.length) return null; const s = [...xs].sort((a, b) => a - b); return s[Math.min(s.length - 1, Math.floor(p * s.length))]; };
const mean = (xs) => (xs.length ? xs.reduce((a, b) => a + b, 0) / xs.length : null);
const round = (x, d = 1) => (x === null || x === undefined ? null : Math.round(x * 10 ** d) / 10 ** d);

/** Owner messages for an arm: the shape's act times, paced so the median Soul sends one per `wakeSec`. Pure and seeded. */
export function ownerSchedule(shape, n, seconds, wakeSec, seed) {
  const S = structuredClone(SHAPES.agents[shape]);
  if (!S) throw new Error(`unknown shape ${shape}; known: ${Object.keys(SHAPES.agents).join(', ')}`);
  if (S.rate.kind === 'lognormal') { S.rate.medianSec = { value: wakeSec, source: '#5888: owner messages' }; S.rate.minSec = { value: Math.max(5, wakeSec / 6), source: '#5888: owner messages' }; }
  const plan = schedule({ ...S, name: shape }, n, seconds, seed, { actSec: wakeSec });
  const messages = plan.agents.flatMap((a) => a.acts.map((x) => ({ soul: a.i, at: x.at }))).sort((a, b) => a.at - b.at);
  return { messages, summary: plan.summary };
}

/** The arms, each repeat in turn, so a slow spell of the machine falls on every arm alike. */
export function arms({ souls, shapes, repeats }) {
  const out = [];
  for (let r = 1; r <= repeats; r++) for (const n of souls) for (const shape of shapes) out.push({ n, shape, repeat: r });
  return out;
}

// ---- process measures: /proc on Linux (RSS, peak and CPU in clock ticks), ps elsewhere (CPU in whole seconds) ----
const CLK = (() => { try { return Number(execFileSync('getconf', ['CLK_TCK'], { encoding: 'utf8' }).trim()) || 100; } catch { return 100; } })();
function measure(pid) {
  try {
    if (existsSync('/proc/self/stat')) {
      const status = readFileSync(`/proc/${pid}/status`, 'utf8'), kb = (k) => Number(new RegExp(`^${k}:\\s+(\\d+)`, 'm').exec(status)?.[1]);
      const stat = readFileSync(`/proc/${pid}/stat`, 'utf8').split(') ')[1].split(' ');
      // #5969: proportional (shared pages split between the processes mapping them), private anonymous, and file-backed
      const roll = readFileSync(`/proc/${pid}/smaps_rollup`, 'utf8'), rk = (k) => Number(new RegExp(`^${k}:\\s+(\\d+)`, 'm').exec(roll)?.[1]);
      return { rssKb: kb('VmRSS'), peakKb: kb('VmHWM'), cpuMs: ((Number(stat[11]) + Number(stat[12])) * 1000) / CLK, pssKb: rk('Pss'), anonKb: rk('Anonymous'), fileKb: kb('RssFile') };
    }
    const [rss, time] = execFileSync('ps', ['-o', 'rss=,time=', '-p', String(pid)], { encoding: 'utf8' }).trim().split(/\s+/);
    const parts = time.split(/[:-]/).map(Number), cpuS = parts.reduce((s, v) => s * 60 + v, 0);
    return { rssKb: Number(rss), peakKb: null, cpuMs: cpuS * 1000 };
  } catch { return null; }
}

function startProgram(procs, path, args, ready) {
  const p = spawn(path, args, { stdio: ['ignore', 'pipe', 'pipe'] });
  procs.push(p);
  return new Promise((ok, fail) => {
    let out = '';
    const seen = (d) => { out += d; const m = ready?.exec(out); if (m) ok(m); };
    p.stdout.on('data', seen); p.stderr.on('data', (d) => { out += d; });
    p.on('exit', (c) => fail(new Error(`${path} ended (${c}): ${out.slice(-400)}`)));
    p.on('error', (e) => fail(new Error(`${path} did not start: ${e.message}`)));
    if (!ready) ok(null);
  });
}
async function waitFor(f, ms, what) {
  const until = Date.now() + ms;
  for (;;) { const v = await f(); if (v) return v; if (Date.now() > until) throw new Error(`timed out: ${what}`); await sleep(100); }
}

/** One arm: a fresh world and home of `n` Souls, the window, then everything it started is stopped and its folder removed. */
async function runArm(arm, o, lib) {
  const { request, call } = lib.client, { runtimeOf } = lib.home, { setMode } = lib.dispatcher;
  const dir = join(o.work, `away-scale-${process.pid}-${arm.n}-${arm.shape}-${arm.repeat}`);
  rmSync(dir, { recursive: true, force: true }); mkdirSync(dir, { recursive: true });
  const home = join(dir, '.souls'), procs = [], daemons = new Map();
  const souls = Array.from({ length: arm.n }, (_, i) => ({ id: `s_as${i}`, grant: `soul-${BODY_SCOPE}-${2 + 2 * i}`, token: '' }));
  for (const s of souls) s.token = `${s.grant}.${randomBytes(32).toString('hex')}`;
  const { messages, summary } = ownerSchedule(arm.shape, arm.n, o.seconds, o.wakeSec, `${o.seed}|${arm.repeat}`);
  try {
    const sock = join(dir, 'w.sock'), tokens = join(dir, 'tokens.txt'), key = join(dir, 'mailbox.key');
    writeFileSync(tokens, souls.map((s) => `${s.grant} ${createHash('sha256').update(s.token).digest('hex')}\n`).join(''));
    writeFileSync(key, randomBytes(32).toString('hex'), { mode: 0o600 });
    await startProgram(procs, join(o.bin, 'worldd'), ['gateway-link', '--socket', sock, '--lineage', randomBytes(16).toString('hex'), '--epoch', '1', '--rooms', '1', '--bodies', String(arm.n)]);
    await waitFor(() => { try { return statSync(sock).isSocket(); } catch { return false; } }, 30_000, 'worldd socket');
    const [, directory] = await startProgram(procs, join(o.bin, 'directoryd'), ['--listen', '127.0.0.1:0', '--public-url', 'http://127.0.0.1:1',
      '--store', join(dir, 'accounts.db'), '--test-sign-in', '--mailbox-key', key], /listening on (\S+)\n/);
    const [, gateway] = await startProgram(procs, join(o.bin, 'gatewayd'), ['--listen', '127.0.0.1:0', '--world', sock, '--tokens', tokens,
      '--build', `1220${'ab'.repeat(32)}`, '--mailbox', directory, '--mailbox-key', key], /listening (\S+)\n/);
    mkdirSync(home, { mode: 0o700 });
    writeFileSync(join(home, 'config.json'), JSON.stringify({ worlds: { local: { url: 'http://127.0.0.1/', gateway: `ws://${gateway}/v2/ws` } } }));
    writeFileSync(join(home, 'credentials.json'), JSON.stringify({ souls: Object.fromEntries(souls.map((s) => [s.id, { local: { token: s.token } }])) }), { mode: 0o600 });
    chmodSync(join(home, 'credentials.json'), 0o600);
    // the daemons, ten at a time, each until it says it is connected
    const bootAt = Date.now();
    for (let i = 0; i < souls.length; i += 10) {
      await Promise.all(souls.slice(i, i + 10).map(async (s) => {
        const st = await call(home, s.id, { op: 'status' }, { pkg: o.pkg, ms: 15_000 });
        daemons.set(s.id, st.pid);
      }));
    }
    await waitFor(async () => (await Promise.all(souls.map((s) => request(runtimeOf(home, s.id).socket, { op: 'status' }, 10_000).then((a) => a.connected, () => false)))).every(Boolean), 180_000, 'every daemon connected');
    const bootMs = Date.now() - bootAt;
    // the stub harness, and away on as `away on` would switch it on, without the OS job
    const bin = join(dir, 'bin'), record = join(dir, 'turns.jsonl'), stub = join(bin, 'claude');
    mkdirSync(bin);
    writeFileSync(stub, `#!/bin/sh\nexec node ${JSON.stringify(join(HERE, 'stub-harness.mjs'))} --record ${JSON.stringify(record)} "$@"\n`, { mode: 0o755 });
    const mode = await setMode({ home, souls: souls.map((s) => s.id) }, true, { harness: 'claude', command: stub, path: process.env.PATH });
    if (!mode.ok) throw new Error(`away did not switch on: ${JSON.stringify(mode.failures).slice(0, 300)}`);
    await sleep(o.settle * 1000);
    const world = { worldd: procs[0].pid, directoryd: procs[1].pid, gatewayd: procs[2].pid };
    const before = new Map([...daemons].map(([s, pid]) => [s, measure(pid)]));
    const samples = new Map([...daemons.keys()].map((s) => [s, []])), worldSamples = { worldd: [], directoryd: [], gatewayd: [] };
    const sample = () => {
      for (const [s, pid] of daemons) { const m = measure(pid); if (m) samples.get(s).push(m.rssKb); }
      for (const [k, pid] of Object.entries(world)) { const m = measure(pid); if (m) worldSamples[k].push(m.rssKb); }
    };
    sample();
    const sampler = setInterval(sample, 5000);
    // the window: owner messages on the schedule, a dispatch each tick
    const t0 = Date.now(), sent = new Map(), dispatches = [], running = [];
    const timers = messages.map((m, k) => setTimeout(async () => {
      const at = Date.now();
      try {
        const r = await fetch(`http://${directory}/v1/mailbox/put`, { method: 'POST', body: JSON.stringify({ soul: souls[m.soul].grant, text: `bench message ${k}` }) }).then((x) => x.json());
        if (r.id) sent.set(r.id, { at, soul: m.soul });
      } catch { /* counted as not sent */ }
    }, m.at * 1000));
    const dispatchOnce = () => new Promise((ok) => {
      const startedAt = Date.now(), p = spawn(process.execPath, [join(HERE, 'dispatch-once.mjs'), home, CLIENT], { stdio: ['ignore', 'pipe', 'ignore'], env: { ...process.env, SOULS_HOME: home } });
      let out = ''; p.stdout.on('data', (d) => { out += d; });
      p.on('close', () => { let v = null; try { v = JSON.parse(out.trim().split('\n').at(-1)); } catch { /* none */ } dispatches.push({ startedAt, endedAt: Date.now(), ...(v ?? { result: { ok: false, code: 'no-answer' } }) }); ok(); });
    });
    for (let t = o.tick; t <= o.seconds; t += o.tick) {
      await sleep(Math.max(0, t0 + t * 1000 - Date.now()));
      running.push(dispatchOnce());
    }
    await sleep(Math.max(0, t0 + o.seconds * 1000 - Date.now()));
    for (const t of timers) clearTimeout(t);
    const windowMs = Date.now() - t0;
    const after = new Map([...daemons].map(([s, pid]) => [s, measure(pid)]));
    const heapMb = await Promise.all(souls.map((s) => request(runtimeOf(home, s.id).socket, { op: 'status' }, 10_000).then((a) => a.heapBytes / 1048576, () => NaN)));
    const bare = spawn(process.execPath, ['-e', 'setTimeout(() => {}, 10000)'], { stdio: 'ignore' }); await sleep(2000); const bareNode = measure(bare.pid); bare.kill();
    clearInterval(sampler);
    await Promise.race([Promise.all(running), sleep(300_000)]);
    // the turns, as the stub recorded them
    const turns = existsSync(record) ? readFileSync(record, 'utf8').trim().split('\n').filter(Boolean).map((l) => JSON.parse(l)) : [];
    const servedAt = new Map();
    for (const t of turns) for (const id of t.wakeIds) if (!servedAt.has(id)) servedAt.set(id, t.startedAt);
    const latency = [...sent].filter(([id]) => servedAt.has(id)).map(([id, m]) => (servedAt.get(id) - m.at) / 1000);
    const spawned = dispatches.filter((d) => d.result?.reason === 'completed' || d.result?.turnId).map((d) => {
      const turn = turns.find((t) => t.startedAt >= d.startedAt && t.startedAt <= d.endedAt);
      return turn ? turn.startedAt - d.startedAt : null;
    }).filter((x) => x !== null);
    const rss = [...samples.values()].map((xs) => mean(xs) / 1024), cpu = [...daemons.keys()].map((s) => (after.get(s) && before.get(s) ? (100 * (after.get(s).cpuMs - before.get(s).cpuMs)) / windowMs : null)).filter((x) => x !== null);
    const peaks = [...after.values()].map((m) => m?.peakKb).filter(Number.isFinite).map((k) => k / 1024);
    const worldMb = Object.fromEntries(Object.entries(worldSamples).map(([k, xs]) => [k, round(Math.max(0, ...xs) / 1024)]));
    const dispatcherMb = dispatches.map((d) => d.maxRssKb / 1024).filter(Number.isFinite);
    const wakesPerTurn = turns.map((t) => t.wakeIds.length), soulsPerTurn = turns.map((t) => t.souls);
    return {
      ...arm, seconds: o.seconds, tick: o.tick, wakeSec: o.wakeSec, bootMs, offered: summary,
      daemons: { n: daemons.size, rssMbMean: round(mean(rss)), rssMbMax: round(Math.max(...rss)), rssMbSum: round(rss.reduce((a, b) => a + b, 0)),
        peakMbSum: peaks.length ? round(peaks.reduce((a, b) => a + b, 0)) : null, cpuPctMean: round(mean(cpu), 2), cpuPctMax: round(Math.max(...cpu), 2), cpuPctSum: round(cpu.reduce((a, b) => a + b, 0), 2) },
      memory: { bareNode, ...Object.fromEntries(['pssKb', 'anonKb', 'fileKb'].map((k) => [k.replace('Kb', 'MbMean'), round(mean([...after.values()].map((m) => m?.[k] / 1024).filter(Number.isFinite)))])), heapUsedMbMean: round(mean(heapMb.filter(Number.isFinite))) },
      world: worldMb,
      dispatcher: { runs: dispatches.length, reasons: dispatches.map((d) => d.result?.reason ?? d.result?.code ?? null), msP50: pct(dispatches.map((d) => d.ms), 0.5), msMax: Math.max(...dispatches.map((d) => d.ms)),
        spawnMsP50: pct(spawned, 0.5), spawnMsMax: spawned.length ? Math.max(...spawned) : null, rssMbMax: dispatcherMb.length ? round(Math.max(...dispatcherMb)) : null,
        cpuMsP50: pct(dispatches.map((d) => d.cpuMs).filter(Number.isFinite), 0.5) },
      turns: { n: turns.length, soulsMax: soulsPerTurn.length ? Math.max(...soulsPerTurn) : 0, wakesMax: wakesPerTurn.length ? Math.max(...wakesPerTurn) : 0,
        promptBytesP50: pct(turns.map((t) => t.promptBytes), 0.5), promptBytesMax: turns.length ? Math.max(...turns.map((t) => t.promptBytes)) : null,
        briefBytesP50: pct(turns.map((t) => t.briefBytes), 0.5), briefBytesMax: turns.length ? Math.max(...turns.map((t) => t.briefBytes)) : null,
        msP50: pct(turns.map((t) => t.endedAt - t.startedAt), 0.5), msMax: turns.length ? Math.max(...turns.map((t) => t.endedAt - t.startedAt)) : null,
        refusals: turns.reduce((a, t) => a + t.failed, 0), refusalSample: turns.flatMap((t) => t.failures).slice(0, 5) },
      messages: { planned: messages.length, sent: sent.size, served: latency.length, toTurnSP50: round(pct(latency, 0.5)), toTurnSP95: round(pct(latency, 0.95)), toTurnSMax: latency.length ? round(Math.max(...latency)) : null },
    };
  } finally {
    try { await setMode({ home, souls: souls.map((s) => s.id) }, false); } catch { /* the daemons may be gone */ }
    for (const s of souls) { try { await request(runtimeOf(home, s.id).socket, { op: 'stop' }, 5000); } catch { /* not running */ } }
    await waitFor(() => [...daemons.values()].every((pid) => { try { process.kill(pid, 0); return false; } catch { return true; } }), 15_000, 'daemons ended').catch(() => {
      for (const pid of daemons.values()) try { process.kill(pid, 'SIGKILL'); } catch { /* gone */ }
    });
    await lib.stop.stopThenRemove(procs, dir, { keep: o.keep });
  }
}

/** The table: each arm's measures beside what EXPECTED said. */
export function table(results) {
  const rows = ['| Souls | load | rep | daemon RSS MB mean (exp) | daemon own MB mean, PSS/private | daemons RSS MB sum (exp) | daemons PSS MB sum | daemons CPU % of a core, sum (exp) | dispatcher MB | world MB (worldd/gatewayd/directoryd) | start to spawn ms p50/max (exp) | message to turn s p50/p95 | turns | prompt B max (exp) | briefs B max | refusals |',
    '|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|'];
  for (const r of results) {
    if (r.error) { rows.push(`| ${r.n} | ${r.shape} | ${r.repeat} | failed: ${r.error} |||||||||||||`); continue; }
    const d = r.daemons, t = r.turns;
    rows.push(`| ${r.n} | ${r.shape === 'uniform' ? 'even' : `uneven (${r.shape})`} | ${r.repeat} | ${d.rssMbMean} (${EXPECTED.daemonRssMb}) | ${r.memory?.pssMbMean ?? '-'}/${r.memory?.anonMbMean ?? '-'} | ${d.rssMbSum} (${EXPECTED.daemonRssMb * r.n}) | ${r.memory?.pssMbMean ? round(r.memory.pssMbMean * r.n) : '-'} | ${d.cpuPctSum} (${EXPECTED.daemonCpuPct * r.n}) | ${r.dispatcher.rssMbMax} (${EXPECTED.dispatcherRssMb}) | ${r.world.worldd}/${r.world.gatewayd}/${r.world.directoryd} | ${r.dispatcher.spawnMsP50}/${r.dispatcher.spawnMsMax} (${EXPECTED.spawnMs(r.n)}) | ${r.messages.toTurnSP50}/${r.messages.toTurnSP95} (${r.messages.served} of ${r.messages.sent}) | ${t.n} | ${t.promptBytesMax} (${EXPECTED.promptBytes(t.soulsMax, t.wakesMax)}) | ${t.briefBytesMax} | ${t.refusals} |`);
  }
  return rows.join('\n') + '\n';
}

async function main(argv) {
  const opt = (k, d) => { const i = argv.indexOf(`--${k}`); return i >= 0 ? argv[i + 1] : d; };
  const list = (k, d) => String(opt(k, d)).split(',').filter(Boolean);
  const o = {
    bin: resolve(opt('bin', join(repo, 'v2/target/release'))), pkg: resolve(opt('pkg', join(repo, 'v2/target/wasm-load/pkg'))),
    souls: list('souls', '5,20,50').map(Number), shapes: list('shapes', 'uniform,event'), repeats: Number(opt('repeats', 2)),
    seconds: Number(opt('seconds', 300)), tick: Number(opt('tick', 60)), wakeSec: Number(opt('wake-sec', 60)), settle: Number(opt('settle', 20)),
    seed: opt('seed', 'away-scale'), keep: argv.includes('--keep'),
    out: resolve(opt('out', join(repo, '.local/away-scale', new Date().toISOString().replace(/[:.]/g, '-')))),
    work: resolve(opt('work', existsSync('/dev/shm') ? '/dev/shm' : tmpdir())),
  };
  for (const s of o.shapes) if (!SHAPES.agents[s]) throw new Error(`--shapes: ${s} is not a shape of shapes.json`);
  const plan = arms(o);
  if (argv.includes('--plan')) {
    for (const a of plan) { const { messages, summary } = ownerSchedule(a.shape, a.n, o.seconds, o.wakeSec, `${o.seed}|${a.repeat}`); console.log(`${a.n} ${a.shape} ${a.repeat}: ${messages.length} messages, busiest tenth ${summary.topTenthShare}, largest one-second burst ${summary.maxBurst1s}`); }
    return 0;
  }
  for (const b of ['worldd', 'gatewayd', 'directoryd']) if (!existsSync(join(o.bin, b))) throw new Error(`--bin has no ${b}`);
  if (!existsSync(join(o.pkg, 'replica.js'))) throw new Error('--pkg has no replica.js');
  process.env.SOULS_REPLICA_PKG = o.pkg;
  const client = await pinnedClient();
  CLIENT = client.cli;
  const lib = {
    client: await client.module('daemon/client.mjs'), home: await client.module('home/home.mjs'),
    dispatcher: await client.module('away/dispatcher.mjs'), stop: await import('../../teardown/stop.mjs'),
  };
  mkdirSync(o.out, { recursive: true });
  const results = [];
  for (const a of plan) {
    console.log(`away-scale: ${a.n} Souls, ${a.shape}, repeat ${a.repeat}`);
    try { results.push(await runArm(a, o, lib)); }
    catch (e) { console.log(`away-scale: arm failed: ${e.message}`); results.push({ ...a, error: String(e.message).slice(0, 200) }); }
    writeFileSync(join(o.out, 'report.json'), JSON.stringify({ expected: { ...EXPECTED, spawnMs: '250 + 10 n', promptBytes: '1300 + 30 souls + 40 wakes' }, options: { ...o, bin: undefined, pkg: undefined, out: undefined, work: undefined }, results }, null, 2));
    writeFileSync(join(o.out, 'table.md'), table(results));
  }
  console.log(table(results));
  return results.some((r) => r.error) ? 1 : 0;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) process.exit(await main(process.argv.slice(2)));
