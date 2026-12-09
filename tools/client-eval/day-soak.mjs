#!/usr/bin/env node
// The day soak (#7158): one Soul run by an agent for a day, and what goes wrong counted. A local new-engine world
// (v2/tools/dev/run.sh, no mind), one Soul paired through the client the worlds serve (the pinned release,
// `v2/client/pin.mjs served`), `listening yes` and a held `stream`, and two scripts:
//
//   - the agent, a stand-in with no model: it holds `stream` (started again at once whenever it ends, as `help awake`
//     says), and answers each owner message it prints after a fixed think time with real commands (look, find, act,
//     plan, schedule), then closes it (`ack <id> "<reply>" --close done`) unless its act already did;
//   - the owner: writes through the page's mailbox (the directory's `/v1/mailbox/put`) at random intervals (--min to
//     --max, default 5 to 60 minutes), asking for a look, a find, a walk, a wave, a plan, or a reminder later.
//
//   node tools/client-eval/day-soak.mjs run --out .local/day-soak/<name> [--hours 24] [--min 5m] [--max 60m]
//     [--think 5s] [--remind 10m] [--sample 5m] [--seed <n>] [--template worlds/templates/eden-district.json]
//     [--chaos 10m]   # a pilot only: kills the stream and the daemon in turn, to prove the replay and restart counts
//   node tools/client-eval/day-soak.mjs count <out>     # counts.json and counts.md again from events.jsonl
//
// Everything is written to <out>/events.jsonl as it happens (one JSON line each: owner message, seen on the stream,
// answer, closed, every client command, stream start and end, every 5-minute sample of memory and disk), and counted
// into <out>/counts.json and <out>/counts.md every sample and at the end, so a stopped run still has its counts.
// What is counted (the issue's list): stalls (an owner message not closed within 60 s), hangs (a command that did not
// return within its limit), stream ends and whether the replay after one lost anything, daemon restarts, memory and
// disk growth of the client's daemon and of the world's programs, wakes over the budget (4 an hour, 24 a day).
// Fake minds, loopback only; the run folder holds local addresses and stays local.
import { spawn, execFile } from 'node:child_process';
import { createServer, request } from 'node:http';
import { connect } from 'node:net';
import { pathToFileURL } from 'node:url';
import { appendFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { promisify } from 'node:util';
import { isMain } from '../lib/is-main.mjs';
import { REPO_ROOT } from '../lib/paths.mjs';

const exec = promisify(execFile);
const sleep = (ms) => new Promise((ok) => setTimeout(ok, ms));
export const STALL_MS = 60_000;
/** A client command that has not returned in this long is a hang (killed, counted). `--wait` acts get longer. */
export const HANG_MS = 120_000;
export const BUDGET = { hour: 4, day: 24 };

/** `90s`, `5m`, `1h` → ms */
export function duration(s) {
  const m = /^(\d+(?:\.\d+)?)(ms|s|m|h)$/.exec(String(s ?? ''));
  if (!m) throw new Error(`a duration: 90s, 5m, 1h (got ${s})`);
  return Number(m[1]) * { ms: 1, s: 1000, m: 60_000, h: 3_600_000 }[m[2]];
}

/** A small seeded generator (mulberry32): the owner's intervals and asks are the same for the same seed. */
export function rng(seed) {
  let a = seed >>> 0;
  return () => { a = (a + 0x6d2b79f5) >>> 0; let t = a; t = Math.imul(t ^ (t >>> 15), t | 1); t ^= t + Math.imul(t ^ (t >>> 7), t | 61); return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
}

/** What the owner asks, in turn picked at random: each names the commands the agent answers it with. */
export const ASKS = [
  { kind: 'look', text: 'What is around you right now?' },
  { kind: 'find', text: 'Is there a bench anywhere near you?', words: 'bench' },
  { kind: 'walk', text: 'Please walk over to a tree.', words: 'tree' },
  { kind: 'wave', text: 'Give everyone a wave.' },
  { kind: 'plan', text: 'Walk to a bench, then wave from there.', words: 'bench' },
  { kind: 'remind', text: 'Remind me later to check on the garden.' },
];

/**
 * The counts, from the run's events alone (so `count` gives the same numbers again). `now`: the run's end (ms).
 * → { messages, seen, closed, stalls, lost, latency, hangs, streams, replay, daemon, memory, disk, wakes, commands }
 */
export function count(events, now = events.at(-1)?.at ?? 0) {
  const by = (ev) => events.filter((e) => e.ev === ev);
  const owner = by('owner'), seen = by('seen'), closed = by('closed'), answers = by('answer');
  const firstSeen = new Map(), closedAt = new Map(), seenRuns = new Map();
  for (const s of seen) {
    if (!firstSeen.has(s.id)) firstSeen.set(s.id, s.at);
    const k = `${s.id}@${s.run}`; seenRuns.set(k, (seenRuns.get(k) ?? 0) + 1);
  }
  for (const c of closed) if (!closedAt.has(c.id)) closedAt.set(c.id, c);
  const q = (xs, p) => { if (!xs.length) return null; const s = [...xs].sort((a, b) => a - b); return s[Math.min(s.length - 1, Math.floor(p * s.length))]; };
  const secs = (ms) => (ms == null ? null : Math.round(ms / 100) / 10);
  const seenMs = owner.filter((m) => firstSeen.has(m.id)).map((m) => firstSeen.get(m.id) - m.at);
  const closeMs = owner.filter((m) => closedAt.has(m.id)).map((m) => closedAt.get(m.id).at - m.at);
  // a message still open when the run ended, sent less than STALL_MS before it, is not counted either way
  const judged = owner.filter((m) => closedAt.has(m.id) || now - m.at >= STALL_MS);
  // answered: closed, or an act for it accepted and under way (`act --for <id>` closes it at the act's end, which a long
  // walk reaches after the minute)
  const answeredAt = new Map();
  for (const a of answers) if (a.ok !== false && a.phase === 'running' && !answeredAt.has(a.id)) answeredAt.set(a.id, a.at);
  for (const [id, c] of closedAt) if (!answeredAt.has(id) || c.at < answeredAt.get(id)) answeredAt.set(id, c.at);
  const stalls = judged.filter((m) => !answeredAt.has(m.id) || answeredAt.get(m.id) - m.at > STALL_MS);
  // the stream's runs: each end, why, and what was sent while no stream ran (the replay's work)
  const starts = by('stream-start'), ends = by('stream-end');
  const down = ends.map((e) => ({ from: e.at, to: starts.find((s) => s.run > e.run)?.at ?? now }));
  const whileDown = owner.filter((m) => down.some((d) => m.at >= d.from && m.at < d.to));
  const endKinds = {};
  for (const e of ends) { const k = e.why ?? `exit ${e.code ?? e.signal}`; endKinds[k] = (endKinds[k] ?? 0) + 1; }
  // the daemon: every pid it was seen with, in order; each change is a restart
  const pids = by('sample').map((s) => s.daemon?.pid).filter(Boolean);
  const restarts = pids.filter((p, i) => i > 0 && p !== pids[i - 1]).length;
  const samples = by('sample');
  const growth = (pick) => {
    const xs = samples.map((s) => ({ at: s.at, v: pick(s) })).filter((x) => Number.isFinite(x.v));
    if (xs.length < 2) return xs.length ? { first: xs[0].v, last: xs[0].v, max: xs[0].v, perHour: null } : null;
    const h = (xs.at(-1).at - xs[0].at) / 3_600_000;
    return { first: xs[0].v, last: xs.at(-1).v, max: Math.max(...xs.map((x) => x.v)), perHour: h > 0 ? Math.round((xs.at(-1).v - xs[0].v) / h) : null };
  };
  const programs = [...new Set(samples.flatMap((s) => Object.keys(s.world ?? {})))];
  const memory = { daemonKb: growth((s) => s.daemon?.rssKb) };
  for (const p of programs) memory[`${p}Kb`] = growth((s) => s.world?.[p]);
  // wakes: the turns the client started on its own (a `wake` line, or any line with a `wakeId`: a plan's end, say); over
  // budget when more than 4 in an hour or 24 in a day reached the agent (the client's budget charges them; this counts
  // what arrived)
  // A wake printed again (the same wakeId) is counted apart: it is a repeat, not a turn the budget allowed.
  const wakeLines = by('line').filter((l) => l.kind === 'wake' || /"wakeId":/.test(l.raw ?? ''));
  const wakeIds = new Set(), wakes = [];
  for (const l of wakeLines) { const id = /"wakeId":"([^"]+)"/.exec(l.raw ?? '')?.[1]; if (id && wakeIds.has(id)) continue; if (id) wakeIds.add(id); wakes.push(l); }
  const overHour = wakes.filter((w) => wakes.filter((x) => x.at <= w.at && x.at > w.at - 3_600_000).length > BUDGET.hour).length;
  const overDay = wakes.filter((w) => wakes.filter((x) => x.at <= w.at && x.at > w.at - 86_400_000).length > BUDGET.day).length;
  const cmds = by('cmd');
  const refused = answers.filter((a) => a.ok === false);
  return {
    hours: secs(now - (events[0]?.at ?? now)) / 3600,
    messages: owner.length,
    seen: firstSeen.size,
    closed: owner.filter((m) => closedAt.has(m.id)).length,
    stalls: stalls.length,
    stalled: stalls.map((m) => ({ id: m.id, kind: m.kind, seenS: firstSeen.has(m.id) ? secs(firstSeen.get(m.id) - m.at) : null, answeredS: answeredAt.has(m.id) ? secs(answeredAt.get(m.id) - m.at) : null })),
    answeredS: (() => { const xs = owner.filter((m) => answeredAt.has(m.id)).map((m) => answeredAt.get(m.id) - m.at); return { p50: secs(q(xs, 0.5)), p95: secs(q(xs, 0.95)), max: secs(q(xs, 1)) }; })(),
    lost: judged.filter((m) => !firstSeen.has(m.id)).length,
    seenTwiceInOneStream: [...seenRuns.values()].filter((k) => k > 1).length,
    latency: { seenS: { p50: secs(q(seenMs, 0.5)), p95: secs(q(seenMs, 0.95)), max: secs(q(seenMs, 1)) }, closedS: { p50: secs(q(closeMs, 0.5)), p95: secs(q(closeMs, 0.95)), max: secs(q(closeMs, 1)) } },
    acts: { asked: answers.filter((a) => a.act).length, accepted: answers.filter((a) => a.act && a.ok !== false).length, refused: refused.map((a) => `${a.cmd}: ${a.code}`) },
    hangs: cmds.filter((c) => c.hung).length,
    hung: cmds.filter((c) => c.hung).map((c) => c.words.join(' ')),
    commands: { n: cmds.length, failed: cmds.filter((c) => !c.hung && c.code !== 0).length, p95Ms: q(cmds.map((c) => c.ms), 0.95), maxMs: q(cmds.map((c) => c.ms), 1) },
    streams: { started: starts.length, ended: ends.length, why: endKinds },
    replay: { sentWhileDown: whileDown.length, seenAfter: whileDown.filter((m) => firstSeen.has(m.id)).length, lost: whileDown.filter((m) => !firstSeen.has(m.id) && now - m.at >= STALL_MS).length },
    daemon: { restarts, forced: by('chaos').filter((x) => x.what === 'daemon').length, pids: [...new Set(pids)].length, lines: by('line').filter((l) => l.kind === 'daemon').length },
    memory,
    disk: { homeKb: growth((s) => s.disk?.homeKb), worldKb: growth((s) => s.disk?.worldKb) },
    wakes: { n: wakes.length, overHour, overDay, printedAgain: wakeLines.length - wakes.length },
    errors: by('line').filter((l) => l.kind === 'error').length,
  };
}

/** The counts as a short Markdown table (what goes on the issue). */
export function table(c) {
  const g = (x) => (x ? `${x.first} → ${x.last} (max ${x.max}${x.perHour != null ? `, ${x.perHour >= 0 ? '+' : ''}${x.perHour}/h` : ''})` : 'n/a');
  const rows = [
    ['hours', c.hours.toFixed(2)],
    ['owner messages', `${c.messages} sent, ${c.seen} seen on the stream, ${c.closed} closed`],
    ['stalls (no answer in 60 s)', `${c.stalls}${c.stalled.length ? `: ${c.stalled.map((s) => `${s.kind} seen ${s.seenS ?? '-'} s, answered ${s.answeredS ?? 'never'}`).join('; ')}` : ''}`],
    ['lost (never seen)', c.lost], ['printed twice by one stream', c.seenTwiceInOneStream],
    ['seen on stream, s (p50 / p95 / max)', `${c.latency.seenS.p50} / ${c.latency.seenS.p95} / ${c.latency.seenS.max}`],
    ['answered, s (p50 / p95 / max)', `${c.answeredS.p50} / ${c.answeredS.p95} / ${c.answeredS.max}`],
    ['closed, s (p50 / p95 / max)', `${c.latency.closedS.p50} / ${c.latency.closedS.p95} / ${c.latency.closedS.max}`],
    ['acts accepted', `${c.acts.accepted} of ${c.acts.asked}${c.acts.refused.length ? ` (refused: ${c.acts.refused.join(', ')})` : ''}`],
    ['hangs (no return in limit)', `${c.hangs}${c.hung.length ? `: ${c.hung.join('; ')}` : ''}`],
    ['client commands', `${c.commands.n}, ${c.commands.failed} exited non-zero, p95 ${c.commands.p95Ms} ms, max ${c.commands.maxMs} ms`],
    ['stream runs / ends', `${c.streams.started} / ${c.streams.ended} ${JSON.stringify(c.streams.why)}`],
    ['replay: sent while no stream ran / seen after / lost', `${c.replay.sentWhileDown} / ${c.replay.seenAfter} / ${c.replay.lost}`],
    ['daemon restarts', `${c.daemon.restarts}${c.daemon.forced ? ` (${c.daemon.forced} forced)` : ''} (${c.daemon.pids} pids, ${c.daemon.lines} daemon lines)`],
    ...Object.entries(c.memory).map(([k, v]) => [`memory ${k.replace(/Kb$/, '')}, KB`, g(v)]),
    ['disk client home, KB', g(c.disk.homeKb)], ['disk world folder, KB', g(c.disk.worldKb)],
    ['wakes (over 4/h, over 24/day; printed again)', `${c.wakes.n} (${c.wakes.overHour}, ${c.wakes.overDay}; ${c.wakes.printedAgain})`],
    ['error lines on the stream', c.errors],
  ];
  return ['| measure | count |', '|---|---|', ...rows.map(([k, v]) => `| ${k} | ${String(v).replace(/\|/g, '/')} |`)].join('\n');
}

const readEvents = (out) => readFileSync(join(out, 'events.jsonl'), 'utf8').split('\n').filter(Boolean).flatMap((l) => { try { return [JSON.parse(l)]; } catch { return []; } });
export function writeCounts(out, now) {
  const c = count(readEvents(out), now);
  writeFileSync(join(out, 'counts.json'), JSON.stringify(c, null, 2) + '\n');
  writeFileSync(join(out, 'counts.md'), table(c) + '\n');
  return c;
}

/** Resident memory (KB) of each program under `rootPid` (run.sh's group), by name (a node program by its script's);
 *  `ps` on Linux and macOS alike. */
async function treeRss(rootPid) {
  const { stdout } = await exec('ps', ['-A', '-o', 'pid=,ppid=,rss=,args='], { maxBuffer: 16_000_000 });
  const procs = stdout.trim().split('\n').map((l) => l.trim().split(/\s+/)).map(([pid, ppid, rss, ...args]) => {
    let name = (args[0] ?? '').split('/').pop();
    if (name === 'node') name = `node:${(args.slice(1).find((a) => /\.(m?js|ts)$/.test(a)) ?? '?').split('/').pop()}`;
    return { pid: +pid, ppid: +ppid, rss: +rss, name };
  });
  const kids = new Set([rootPid]);
  for (let grew = true; grew;) { grew = false; for (const p of procs) if (kids.has(p.ppid) && !kids.has(p.pid)) { kids.add(p.pid); grew = true; } }
  const out = {};
  for (const p of procs) if (kids.has(p.pid) && p.pid !== rootPid && !/^(bash|sh|sleep|tail|cat|\(.*\))$/.test(p.name)) out[p.name] = (out[p.name] ?? 0) + p.rss;
  return out;
}
const rssOf = async (pid) => { try { const { stdout } = await exec('ps', ['-o', 'rss=', '-p', String(pid)]); return Number(stdout.trim()) || null; } catch { return null; } };
const duKb = async (dir) => { try { const { stdout } = await exec('du', ['-sk', dir]); return Number(stdout.split(/\s/)[0]); } catch { return null; } };

/** A front on loopback: the served set's addresses from `served`, everything else (HTTP and WebSocket) passed to `upstream`. */
export async function frontFor(served, upstream) {
  const { answer } = await import(pathToFileURL(join(REPO_ROOT, 'v2/client/served/serve.mjs')).href);
  const up = new URL(upstream);
  const server = createServer((req, res) => {
    const a = req.method === 'GET' || req.method === 'HEAD' ? answer(served, new URL(req.url, 'http://x').pathname) : null;
    if (a) { res.writeHead(a.status, { 'content-type': a.type, 'content-length': a.body.length, 'cache-control': 'no-cache' }); return res.end(req.method === 'HEAD' ? undefined : a.body); }
    const p = request({ host: up.hostname, port: up.port, method: req.method, path: req.url, headers: { ...req.headers, host: up.host } }, (r) => { res.writeHead(r.statusCode, r.headers); r.pipe(res); });
    p.on('error', () => { if (!res.headersSent) res.writeHead(502); res.end(); });
    req.pipe(p);
  });
  server.on('upgrade', (req, socket, head) => {
    const s = connect(Number(up.port), up.hostname, () => {
      const lines = [`${req.method} ${req.url} HTTP/1.1`, ...Object.entries({ ...req.headers, host: up.host }).map(([k, v]) => `${k}: ${v}`), '', ''];
      s.write(lines.join('\r\n')); if (head?.length) s.write(head);
      s.pipe(socket); socket.pipe(s);
    });
    const end = () => { s.destroy(); socket.destroy(); };
    s.on('error', end); socket.on('error', end); s.on('close', end); socket.on('close', end);
  });
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
  return { url: `http://127.0.0.1:${server.address().port}`, close: () => { server.closeAllConnections?.(); server.close(); } };
}

export async function run(o) {
  const out = resolve(o.out);
  mkdirSync(out, { recursive: true });
  if (existsSync(join(out, 'events.jsonl'))) throw new Error(`${out} already holds a run`);
  const t0 = Date.now();
  let end = t0 + duration(o.hours ? `${o.hours}h` : '24h');
  // SIGTERM or Ctrl-C ends the run as its hour does: the world stopped, the counts written
  for (const sig of ['SIGTERM', 'SIGINT']) process.once(sig, () => { end = Date.now(); });
  const minMs = duration(o.min ?? '5m'), maxMs = duration(o.max ?? '60m'), thinkMs = duration(o.think ?? '5s');
  const remind = o.remind ?? '10m', sampleMs = duration(o.sample ?? '5m'), seed = Number(o.seed ?? (t0 % 1e9)), random = rng(seed);
  const log = (s) => console.log(`${new Date().toISOString()} ${s}`);
  const ev = (e) => appendFileSync(join(out, 'events.jsonl'), JSON.stringify({ at: Date.now(), ...e }) + '\n');
  ev({ ev: 'run', hours: (end - t0) / 3_600_000, min: minMs, max: maxMs, think: thinkMs, remind, seed, template: o.template ?? TEMPLATE });

  // the client the worlds serve, and the world
  const served = join(out, 'served');
  await exec(process.execPath, [join(REPO_ROOT, 'v2/client/pin.mjs'), 'served', '--out', served], { cwd: REPO_ROOT, maxBuffer: 16_000_000 });
  const release = JSON.parse(readFileSync(join(served, 'soul-client.json'), 'utf8'));
  const { startWorld, stopWorld } = await import('../playtest/arena/new-engine/world.mjs');
  const world = await startWorld({ template: o.template ?? TEMPLATE, dir: join(out, 'world'), port: o.port ? Number(o.port) : null });
  // run.sh's world does not answer the client's addresses (`/v1/config`, the served files): a front answers them from
  // the served set as a world's front door does (v2/client/served/serve.mjs `answer`) and passes the rest to run.sh's
  const front = await frontFor(served, world.base);
  const page = `${front.url}/w/${world.world}/`;
  ev({ ev: 'world', bootMs: world.bootMs, client: release.version });
  log(`world up in ${Math.round(world.bootMs / 1000)} s; client ${release.version}`);

  const folder = join(out, 'agent'), home = join(folder, '.souls'), owner = 'soak-owner';
  mkdirSync(folder, { recursive: true });
  const env = { PATH: process.env.PATH, HOME: process.env.HOME, SOULS_HOME: home, BRAIN_MODE: 'fake' };
  const client = join(served, 'soul.mjs');
  let streamChild = null, stopping = false, holdStream = 0, daemonPid = null;
  const children = new Set();
  /** One client command; every one is an event. A command past its limit is killed and counted a hang. */
  const cli = (words, { limitMs = HANG_MS, why = null } = {}) => new Promise((ok) => {
    const at = Date.now();
    const child = spawn(process.execPath, [client, ...words.map(String)], { cwd: folder, env, stdio: ['ignore', 'pipe', 'pipe'] });
    children.add(child);
    let so = '', se = '', hung = false;
    const t = setTimeout(() => { hung = true; child.kill('SIGKILL'); }, limitMs);
    child.stdout.on('data', (d) => { so += d; });
    child.stderr.on('data', (d) => { se += d; });
    child.on('close', (code, signal) => {
      clearTimeout(t); children.delete(child);
      let answer = null;
      for (const l of so.trim().split('\n').reverse()) { try { answer = JSON.parse(l); break; } catch { /* not JSON */ } }
      ev({ ev: 'cmd', words: words.map(String), ms: Date.now() - at, code, signal, hung, why, ok: answer?.ok ?? null, codeName: answer?.ok === false ? (answer.code ?? null) : null, ...(answer ? {} : { raw: (so + se).slice(-300) }) });
      ok(answer ?? { ok: false, code: hung ? 'hung' : 'no-json', raw: (so + se).slice(-300) });
    });
  });

  const directory = (path, body) => fetch(new URL(path, world.directory), { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ ...body, test_person: owner }), signal: AbortSignal.timeout(30_000) }).then((r) => r.json());
  try {
    // pair as a person does: the agent asks, the owner approves on the page, the client starts
    const asked = await cli(['pair', page, '--name', 'Wren']);
    if (asked.step !== 'approve') throw new Error(`pair answered ${JSON.stringify(asked).slice(0, 300)}`);
    const approved = await directory('/v1/pair/approve', { code: asked.code, confirm: true });
    if (approved?.ok === false) throw new Error(`approval refused: ${JSON.stringify(approved).slice(0, 200)}`);
    await cli(['start']);
    let status = null;
    for (const until = Date.now() + 120_000; Date.now() < until; await sleep(1000)) {
      status = await cli(['status']);
      if (status.connected && !status.syncing && status.body) break;
    }
    if (!status?.body) throw new Error(`the Soul did not arrive: ${JSON.stringify(status).slice(0, 300)}`);
    const soul = status.soul ?? status.soulId;
    const mailSoul = String(soul).replace(/^s_/, 'soul-');
    ev({ ev: 'paired', soul, body: status.body });
    log(`Wren paired and in the world (${status.body})`);
    await cli(['listening', 'yes']);

    // the agent: holds `stream`, answers what it prints
    const open = new Map(); // owner message id → { at, kind, ask }
    let run = 0;
    const queue = [];
    let busy = false;
    const serveNext = async () => {
      if (busy) return; busy = true;
      try {
        while (queue.length) {
          const line = queue.shift();
          await sleep(thinkMs);
          await answer(line).catch((e) => ev({ ev: 'answer-error', id: line.id, error: String(e?.message ?? e) }));
        }
      } finally { busy = false; }
    };
    const answered = new Set();
    async function answer(line) {
      if (line.kind !== 'mail') {
        // a wake, an act's end, an invitation: one ordinary command, as a turn would take it; a wake is closed by its id
        const r = await cli(['look'], { why: line.kind });
        if (line.kind === 'wake' && line.id) await cli(['ack', line.id, 'seen the reminder', '--close', 'done'], { why: 'wake' });
        return r;
      }
      if (answered.has(line.id)) return; // printed again by a replay after it was served: served once
      answered.add(line.id);
      const m = open.get(line.id), kind = m?.kind ?? 'look', at = Date.now();
      let reply = 'done', act = false, closedByAct = false, r = null;
      const firstId = async (words) => ((await cli(['find', words])).found ?? []).find((x) => x.id)?.id ?? null;
      if (kind === 'look') { r = await cli(['look']); reply = `looked: ${Object.keys(r ?? {}).slice(0, 6).join(', ')}`; }
      else if (kind === 'find') { const id = await firstId(m.ask.words); reply = id ? `yes: ${id}` : 'none found'; r = { ok: true }; }
      else if (kind === 'walk' || kind === 'wave') {
        const target = kind === 'walk' ? await firstId(m.ask.words) : null;
        act = true;
        r = await cli(['act', kind === 'walk' ? (target ? `walk:${target}` : `walk:${m.ask.words}`) : 'wave', '--for', line.id, '--wait'], { limitMs: HANG_MS * 2 });
        // `--for`: the act's end closes the message (done, or running: it closes when the walk ends)
        closedByAct = r?.ok !== false && ['done', 'running'].includes(r?.phase);
        reply = r?.ok === false ? `could not: ${r.code}` : `sent (${r?.phase ?? 'no phase'})`;
      } else if (kind === 'plan') {
        const target = await firstId(m.ask.words);
        act = true;
        r = await cli(['plan', `act walk:${target ?? m.ask.words}`, 'act wave']);
        reply = r?.ok === false ? `could not plan: ${r.code}` : 'queued: walking there, then a wave';
      } else if (kind === 'remind') {
        act = true;
        r = await cli(['schedule', 'add', `in ${remind}`, 'wake', 'check on the garden']);
        reply = r?.ok === false ? `could not schedule: ${r.code}` : `queued for ${remind} from now`;
      }
      ev({ ev: 'answer', id: line.id, cmd: kind, act, ok: r?.ok ?? null, code: r?.ok === false ? (r.code ?? null) : null, phase: r?.phase ?? null, ms: Date.now() - at });
      if (!closedByAct) {
        const a = await cli(['ack', line.id, reply, '--close', r?.ok === false ? 'failed' : 'done']);
        if (a?.ok === false) ev({ ev: 'ack-refused', id: line.id, code: a.code ?? null });
      }
    }
    const startStream = () => {
      if (stopping) return;
      const n = ++run, at = Date.now();
      ev({ ev: 'stream-start', run: n });
      const child = spawn(process.execPath, [client, 'stream'], { cwd: folder, env, stdio: ['ignore', 'pipe', 'pipe'] });
      streamChild = child;
      let buf = '', err = '', last = null;
      child.stdout.on('data', (d) => {
        buf += d;
        let k;
        while ((k = buf.indexOf('\n')) >= 0) {
          const s = buf.slice(0, k); buf = buf.slice(k + 1);
          let l; try { l = JSON.parse(s); } catch { continue; }
          last = l;
          ev({ ev: 'line', run: n, kind: l.kind ?? null, id: l.id ?? null, replay: l.replay ?? null, ...(l.kind === 'mail' ? {} : { raw: s.slice(0, 400) }) });
          if (l.kind === 'mail' && l.id) { ev({ ev: 'seen', run: n, id: l.id, replay: l.replay ?? null }); queue.push(l); serveNext(); }
          else if (['wake', 'invite', 'called', 'act-end'].includes(l.kind)) { queue.push(l); serveNext(); }
        }
      });
      child.stderr.on('data', (d) => { err = (err + d).slice(-500); });
      child.on('close', (code, signal) => {
        if (streamChild === child) streamChild = null;
        const ranMs = Date.now() - at;
        ev({ ev: 'stream-end', run: n, code, signal, ranMs, why: stopping ? 'run-end' : holdStream ? 'chaos' : (last?.kind === 'expired' || /expir/.test(JSON.stringify(last ?? '')) ? 'expired' : `exit ${code ?? signal}`), last: last ? JSON.stringify(last).slice(0, 300) : null, err: err.slice(-300) });
        if (stopping) return;
        log(`stream ${n} ended (${code ?? signal}) after ${Math.round(ranMs / 1000)} s; started again`);
        // at once, as the skill says; a stream that ends at once again waits a little, so a broken one is not a spin
        setTimeout(startStream, holdStream || (ranMs < 5000 ? 5000 : 0));
        holdStream = 0;
      });
    };
    startStream();

    // the owner, and the samples; until the run's end
    let nextMsg = Date.now() + Math.min(minMs, 60_000), nextSample = Date.now();
    // --chaos <every>: the pilot's proof of the counters, never a day's run. Each time, in turn: the stream killed and
    // kept down 30 s while the owner writes (the replay must print it), or the client's daemon killed and the owner writing
    // 10 s later (a restart, and what the held stream does meanwhile)
    const chaosMs = o.chaos ? duration(o.chaos) : null;
    let nextChaos = chaosMs ? Date.now() + chaosMs : Infinity, chaosTurn = 0;
    const poll = setInterval(async () => {
      for (const [id, m] of open) {
        if (m.polling) continue;
        m.polling = true;
        try {
          const s = await directory('/v1/mailbox/read', { id });
          if (['done', 'failed'].includes(s?.state)) { open.delete(id); ev({ ev: 'closed', id, state: s.state, ms: Date.now() - m.at }); }
        } catch { /* the next poll */ } finally { m.polling = false; }
      }
    }, 1000);
    try {
      while (Date.now() < end) {
        if (Date.now() >= nextMsg) {
          const ask = ASKS[Math.floor(random() * ASKS.length)];
          try {
            const r = await directory('/v1/mailbox/put', { soul: mailSoul, text: ask.text });
            if (!r?.id) ev({ ev: 'owner-refused', kind: ask.kind, answer: JSON.stringify(r).slice(0, 200) });
            else { const at = Date.now(); open.set(r.id, { at, kind: ask.kind, ask }); ev({ ev: 'owner', id: r.id, kind: ask.kind, text: ask.text }); log(`owner: ${ask.kind}`); }
          } catch (e) { ev({ ev: 'owner-error', error: String(e?.message ?? e) }); }
          nextMsg = Date.now() + minMs + random() * (maxMs - minMs);
        }
        if (Date.now() >= nextChaos) {
          nextChaos += chaosMs;
          const what = chaosTurn++ % 2 === 0 ? 'stream' : 'daemon';
          if (what === 'stream' && streamChild) { holdStream = 30_000; ev({ ev: 'chaos', what }); streamChild.kill('SIGKILL'); nextMsg = Date.now() + 10_000; }
          else if (what === 'daemon' && daemonPid) { ev({ ev: 'chaos', what, pid: daemonPid }); try { process.kill(daemonPid, 'SIGKILL'); } catch { /* gone */ } nextMsg = Date.now() + 10_000; }
          log(`chaos: ${what}`);
        }
        if (Date.now() >= nextSample) {
          nextSample += sampleMs;
          const st = await cli(['status'], { why: 'sample' });
          const daemons = await cli(['daemons'], { why: 'sample' });
          const pid = st?.daemon?.pid ?? st?.pid ?? (daemons?.daemons ?? []).find((d) => d.pid)?.pid ?? null;
          daemonPid = pid;
          ev({ ev: 'sample', daemon: { pid, rssKb: pid ? await rssOf(pid) : null }, world: await treeRss(world.pid).catch(() => ({})),
            disk: { homeKb: await duKb(home), worldKb: await duKb(join(out, 'world')) }, connected: st?.connected ?? null, listener: st?.listener ?? null });
          const c = writeCounts(out, Date.now());
          log(`sample: ${c.messages} sent, ${c.closed} closed, ${c.stalls} stalls, ${c.hangs} hangs, ${c.streams.ended} stream ends, ${c.daemon.restarts} daemon restarts`);
        }
        await sleep(1000);
      }
      // the last messages get their minute
      for (const until = Date.now() + STALL_MS + 5000; open.size && Date.now() < until;) await sleep(1000);
    } finally { clearInterval(poll); }
  } finally {
    stopping = true;
    streamChild?.kill('SIGTERM');
    for (const c of children) c.kill('SIGKILL');
    await cli(['quit'], { limitMs: 30_000 }).catch(() => null);
    await stopWorld(world);
    front.close();
    ev({ ev: 'end' });
    const c = writeCounts(out, Date.now());
    console.log(table(c));
  }
}

export const TEMPLATE = 'worlds/templates/eden-district.json';

if (isMain(import.meta.url)) {
  const [verb, ...argv] = process.argv.slice(2);
  const opt = Object.fromEntries(argv.flatMap((a, i) => (a.startsWith('--') ? [[a.slice(2), argv[i + 1]]] : [])));
  if (verb === 'run' && opt.out) await run(opt).catch((e) => { console.error(e); process.exitCode = 1; });
  else if (verb === 'count' && argv[0]) console.log(table(writeCounts(resolve(argv[0]))));
  else { console.error('usage: day-soak.mjs run --out <dir> [--hours 24] [--min 5m] [--max 60m] [--think 5s] [--remind 10m] [--sample 5m] [--seed n] | count <dir>'); process.exitCode = 2; }
}
