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
//     [--faults default|<list>] [--routine 15m]   # #7217: an owner's laptop, below
//   node tools/client-eval/day-soak.mjs count <out>     # counts.json and counts.md again from events.jsonl
//
// Everything is written to <out>/events.jsonl as it happens (one JSON line each: owner message, seen on the stream,
// answer, closed, every client command, stream start and end, every 5-minute sample of memory and disk), and counted
// into <out>/counts.json and <out>/counts.md every sample and at the end, so a stopped run still has its counts.
// What is counted (the issue's list): stalls (an owner message not closed within 60 s), hangs (a command that did not
// return within its limit), stream ends and whether the replay after one lost anything, daemon restarts, memory and
// disk growth of the client's daemon and of the world's programs, wakes over the budget (4 an hour, 24 a day).
//
// #7217, an owner's laptop is not steady. `--faults` schedules, each at its hour of the run and counted apart:
// `sleep@<at>/<len>` (every client process stopped, SIGSTOP, and the agent with it, then continued), `drop@<at>/<len>`
// (the network between the client and the world goes silent, then its connections are cut: fault-proxy.mjs
// `startDropGate`), `restart@<at>` (the world stopped and started again on its folder) and `listener~<every>` (the held
// `stream` ended as an agent app ends it, SIGTERM to its process group, and what is left of that group 2 s later).
// `default` is DEFAULT_FAULTS. Around each the owner writes once while it lasts and once as it is lifted; the counts
// per fault: seconds from the lift until that message is answered, what was said and never printed, what was printed
// again after it was served. `--routine <every>` keeps a routine (`act wave` at each multiple, one-off entries with the
// default `missed tell`); `schedule list` is read every sample, and each repeat due in a fault is counted ran, missed
// and listed (told in an answer or a stream line), or missed and not listed.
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
import { startDropGate } from './fault-proxy.mjs';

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

/** #7217's schedule for a day's run: two sleeps, two drops, one world restart, the listener ended every 30 minutes. */
export const DEFAULT_FAULTS = 'sleep@2h/10m,drop@4h/30s,drop@6h/5m,sleep@8h/2h,restart@12h,listener~30m';
const FAULT_KINDS = ['sleep', 'drop', 'restart', 'listener'];

/** `sleep@2h/10m,drop@4h/30s,restart@12h,listener~30m` → [{ id, kind, at, len }] (ms from the run's start), in time
 *  order. A listener end due while another fault (or the 2 minutes after it) lasts, or past the run's end, is left out. */
export function parseFaults(spec, runMs) {
  const once = [], every = [];
  for (const part of String(spec).split(',').map((x) => x.trim()).filter(Boolean)) {
    const m = /^([a-z]+)(?:@([^/~]+)(?:\/(.+))?|~(.+))$/.exec(part);
    if (!m || !FAULT_KINDS.includes(m[1])) throw new Error(`a fault: sleep@2h/10m, drop@4h/30s, restart@12h, listener~30m (got ${part})`);
    if (m[4]) every.push({ kind: m[1], every: duration(m[4]) });
    else once.push({ kind: m[1], at: duration(m[2]), len: m[3] ? duration(m[3]) : 0 });
  }
  const busy = (at) => once.some((f) => at >= f.at - 60_000 && at <= f.at + f.len + 120_000);
  const all = [...once];
  for (const e of every) for (let at = e.every; at < runMs; at += e.every) if (!busy(at)) all.push({ kind: e.kind, at, len: 0 });
  const n = {};
  return all.filter((f) => f.at < runMs).sort((a, b) => a.at - b.at).map((f) => ({ id: `${f.kind}-${(n[f.kind] = (n[f.kind] ?? 0) + 1)}`, ...f }));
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

const MISSED_IDS = /"(?:id|intentionId|intention)":"(s\d+)"/g;

/** When each owner message was answered: closed, or an act for it accepted and under way. id → ms */
function answeredOf(events) {
  const answeredAt = new Map(), closedAt = new Map();
  for (const c of events) if (c.ev === 'closed' && !closedAt.has(c.id)) closedAt.set(c.id, c);
  for (const a of events) if (a.ev === 'answer' && a.ok !== false && a.phase === 'running' && !answeredAt.has(a.id)) answeredAt.set(a.id, a.at);
  for (const [id, c] of closedAt) if (!answeredAt.has(id) || c.at < answeredAt.get(id)) answeredAt.set(id, c.at);
  return answeredAt;
}

/**
 * #7217: each fault apart. → [{ id, kind, atH, lenS, answeredS, said, lost, servedTwice, routine, left }]
 *   answeredS: from the fault's lift (`end`) to the answer of the owner message sent as it was lifted (null: never);
 *   said / lost / servedTwice: owner messages sent while it lasted, as it was lifted, or in the minute after; lost never
 *     printed; servedTwice printed again after the agent served it, or twice by one stream;
 *   routine: the routine's repeats due from its start to a minute after its lift, by the last `schedule list` read:
 *     ran (sent), listed (missed and told in an answer or on the stream), notListed (missed, or still waiting past due,
 *     and never told: their ids);
 *   left: for a listener end, the processes of its group still running 2 s later.
 */
export function faultCounts(events, now = events.at(-1)?.at ?? 0) {
  const t0 = events[0]?.at ?? 0;
  const ends = new Map(events.filter((e) => e.ev === 'fault' && e.phase === 'end').map((e) => [e.id, e]));
  const left = new Map(events.filter((e) => e.ev === 'fault-left').map((e) => [e.id, e.procs]));
  const owner = events.filter((e) => e.ev === 'owner'), answeredAt = answeredOf(events);
  const servedAt = new Map(), seen = new Map();
  for (const e of events) {
    if (e.ev === 'answer' && !servedAt.has(e.id)) servedAt.set(e.id, e.at);
    if (e.ev === 'seen') (seen.get(e.id) ?? seen.set(e.id, []).get(e.id)).push(e);
  }
  const twice = (id) => { const xs = seen.get(id) ?? []; const runs = xs.map((x) => x.run); return xs.some((x) => servedAt.has(id) && x.at > servedAt.get(id)) || new Set(runs).size < runs.length; };
  // told: in an answer's `missed`, or on the stream (a wake for a missed entry names it as its `intention`)
  const told = new Set(events.filter((e) => e.ev === 'missed-told').flatMap((e) => e.ids ?? []));
  for (const l of events) if (l.ev === 'line' && /missed/.test(l.raw ?? '')) for (const m of (l.raw ?? '').matchAll(MISSED_IDS)) told.add(m[1]);
  const routine = events.filter((e) => e.ev === 'routine').at(-1)?.entries ?? [];
  const secs = (ms) => (ms == null ? null : Math.round(ms / 100) / 10);
  return events.filter((e) => e.ev === 'fault' && e.phase === 'start').map((s) => {
    const e = ends.get(s.id), lift = e?.at ?? now;
    const win = owner.filter((m) => m.fault === s.id || (m.at >= s.at && m.at <= lift + STALL_MS));
    const probe = win.find((m) => m.fault === s.id && m.role === 'after');
    const judged = win.filter((m) => now - m.at >= STALL_MS);
    const due = routine.filter((r) => { const at = Date.parse(r.at); return at >= s.at && at <= lift + STALL_MS && at <= now; });
    // ran: sent, or tried at its time and failed or stopped by the local check; the rest were missed
    const missed = due.filter((r) => !['sent', 'failed', 'stopped'].includes(r.status));
    return {
      id: s.id, kind: s.kind, atH: Math.round(((s.at - t0) / 3_600_000) * 100) / 100, lenS: secs(lift - s.at),
      answeredS: probe && answeredAt.has(probe.id) ? secs(answeredAt.get(probe.id) - lift) : null,
      said: win.length, lost: judged.filter((m) => !seen.has(m.id)).length, servedTwice: win.filter((m) => twice(m.id)).length,
      routine: { due: due.length, ran: due.length - missed.length, listed: missed.filter((r) => told.has(r.id)).length, notListed: missed.filter((r) => !told.has(r.id)).map((r) => `${r.id}:${r.status}`) },
      ...(left.has(s.id) ? { left: left.get(s.id) } : {}),
      ...(e?.note ? { note: e.note } : {}),
    };
  });
}

/** The per-fault counts as a Markdown table; listener ends summed into one row. */
export function faultTable(fs) {
  if (!fs.length) return '';
  const row = (name, xs) => {
    const ans = xs.map((f) => f.answeredS);
    const r = xs.reduce((a, f) => ({ due: a.due + f.routine.due, ran: a.ran + f.routine.ran, listed: a.listed + f.routine.listed, notListed: [...a.notListed, ...f.routine.notListed] }), { due: 0, ran: 0, listed: 0, notListed: [] });
    const sum = (k) => xs.reduce((a, f) => a + f[k], 0);
    const lefts = xs.filter((f) => f.left).map((f) => f.left.length);
    return `| ${name} | ${xs.length > 1 ? `${xs.length}×` : `${xs[0].atH} h, ${xs[0].lenS} s`} | ${ans.length > 1 ? `max ${ans.includes(null) ? 'never' : Math.max(...ans)}` : (ans[0] ?? 'never')} | ${sum('said')} / ${sum('lost')} / ${sum('servedTwice')} | ${r.due} / ${r.ran} / ${r.listed} / ${r.notListed.length}${r.notListed.length ? ` (${r.notListed.slice(0, 6).join(' ')})` : ''} | ${lefts.length ? Math.max(...lefts) : '-'} |`;
  };
  const listener = fs.filter((f) => f.kind === 'listener');
  return ['| fault | when, length | answered after lift, s | said / lost / served twice | routine due / ran / missed listed / missed not listed | left running |', '|---|---|---|---|---|---|',
    ...fs.filter((f) => f.kind !== 'listener').map((f) => row(f.id, [f])), ...(listener.length ? [row('listener ended', listener)] : [])].join('\n');
}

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
  const answeredAt = answeredOf(events);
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
  const events = readEvents(out);
  const c = { ...count(events, now), faults: faultCounts(events, now) };
  writeFileSync(join(out, 'counts.json'), JSON.stringify(c, null, 2) + '\n');
  writeFileSync(join(out, 'counts.md'), table(c) + (c.faults.length ? `\n\n${faultTable(c.faults)}` : '') + '\n');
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

/** Route notifications without hiding repeat deliveries from the response queue or counters. */
export function routeStreamItem(line, run, ev, enqueue) {
  if (line.kind === 'mail' && line.id) {
    ev({ ev: 'seen', run, id: line.id, replay: line.replay ?? null });
    enqueue(line);
  } else if (['wake', 'invite', 'called', 'act-end', 'plan'].includes(line.kind)) enqueue(line);
}

/** An ordinary command confirms a hand-back; only a reminder's message id is explicitly closed. */
export async function answerNotification(line, cli) {
  const r = await cli(['look'], { why: line.kind });
  if (line.kind === 'wake' && line.id) await cli(['ack', line.id, 'seen the reminder', '--close', 'done'], { why: 'wake' });
  return r;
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
  const faults = o.faults ? parseFaults(o.faults === 'default' ? DEFAULT_FAULTS : o.faults, end - t0) : [];
  const routineMs = o.routine ? duration(o.routine) : null;
  ev({ ev: 'run', hours: (end - t0) / 3_600_000, min: minMs, max: maxMs, think: thinkMs, remind, seed, template: o.template ?? TEMPLATE,
    ...(faults.length ? { faults: o.faults === 'default' ? DEFAULT_FAULTS : o.faults } : {}), ...(routineMs ? { routine: o.routine } : {}) });

  // the client the worlds serve, and the world
  const served = join(out, 'served');
  await exec(process.execPath, [join(REPO_ROOT, 'v2/client/pin.mjs'), 'served', '--out', served], { cwd: REPO_ROOT, maxBuffer: 16_000_000 });
  const release = JSON.parse(readFileSync(join(served, 'soul-client.json'), 'utf8'));
  const { startWorld, stopWorld } = await import('../playtest/arena/new-engine/world.mjs');
  let world = await startWorld({ template: o.template ?? TEMPLATE, dir: join(out, 'world'), port: o.port ? Number(o.port) : null });
  // run.sh's world does not answer the client's addresses (`/v1/config`, the served files): a front answers them from
  // the served set as a world's front door does (v2/client/served/serve.mjs `answer`) and passes the rest to run.sh's
  const front = await frontFor(served, world.base);
  // the client reaches the front through a gate a network drop can silence (#7217)
  const gate = await startDropGate({ target: front.url });
  const page = `${gate.origin}/w/${world.world}/`;
  ev({ ev: 'world', bootMs: world.bootMs, client: release.version });
  log(`world up in ${Math.round(world.bootMs / 1000)} s; client ${release.version}`);

  const folder = join(out, 'agent'), home = join(folder, '.souls'), owner = 'soak-owner';
  mkdirSync(folder, { recursive: true });
  const env = { PATH: process.env.PATH, HOME: process.env.HOME, SOULS_HOME: home, BRAIN_MODE: 'fake' };
  const client = join(served, 'soul.mjs');
  let streamChild = null, stopping = false, holdStream = 0, daemonPid = null, listenerEnded = false, worldDown = false;
  const children = new Set();
  // #7217's sleep: the agent sleeps with its machine. Time asleep is not counted against a command's limit.
  let asleep = false, sleptMs = 0, sleepFrom = 0;
  const slept = () => sleptMs + (asleep ? Date.now() - sleepFrom : 0);
  const awake = async () => { while (asleep) await sleep(500); };
  /** One client command; every one is an event. A command past its limit is killed and counted a hang. */
  // once the run is ending only `quit` goes out: a late answer's command would start the daemon `quit` just stopped
  const cli = async (words, opts) => { await awake(); return stopping && words[0] !== 'quit' ? { ok: false, code: 'run-ended' } : cli1(words, opts); };
  const cli1 = (words, { limitMs = HANG_MS, why = null } = {}) => new Promise((ok) => {
    const at = Date.now(), s0 = slept();
    const child = spawn(process.execPath, [client, ...words.map(String)], { cwd: folder, env, stdio: ['ignore', 'pipe', 'pipe'] });
    children.add(child);
    let so = '', se = '', hung = false;
    const t = setInterval(() => { if (Date.now() - at - (slept() - s0) > limitMs) { hung = true; clearInterval(t); child.kill('SIGKILL'); } }, 1000);
    child.stdout.on('data', (d) => { so += d; });
    child.stderr.on('data', (d) => { se += d; });
    child.on('close', (code, signal) => {
      clearInterval(t); children.delete(child);
      let answer = null;
      for (const l of so.trim().split('\n').reverse()) { try { answer = JSON.parse(l); break; } catch { /* not JSON */ } }
      const asleepMs = slept() - s0;
      if (answer?.missed?.entries?.length) ev({ ev: 'missed-told', via: why ?? words[0], ids: answer.missed.entries.map((e) => e.id).filter(Boolean) });
      ev({ ev: 'cmd', words: words.map(String), ms: Date.now() - at - asleepMs, ...(asleepMs ? { asleepMs } : {}), code, signal, hung, why, ok: answer?.ok ?? null, codeName: answer?.ok === false ? (answer.code ?? null) : null, ...(answer ? {} : { raw: (so + se).slice(-300) }) });
      ok(answer ?? { ok: false, code: hung ? 'hung' : 'no-json', raw: (so + se).slice(-300) });
    });
  });

  // #7217's faults. Every process of the client: its home or its served copy on the command line.
  const clientPids = async () => {
    const { stdout } = await exec('ps', ['-A', '-ww', '-o', 'pid=,pgid=,args='], { maxBuffer: 16_000_000 });
    return stdout.trim().split('\n').map((l) => /^\s*(\d+)\s+(\d+)\s+(.*)$/.exec(l)).filter(Boolean)
      .map(([, pid, pgid, args]) => ({ pid: +pid, pgid: +pgid, args })).filter((p) => p.pid !== process.pid);
  };
  const ofClient = (ps) => ps.filter((p) => p.args.includes(served) || p.args.includes(home));
  const signal = (pids, sig) => { for (const pid of pids) { try { process.kill(pid, sig); } catch { /* gone */ } } };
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
          await awake();
          await answer(line).catch((e) => ev({ ev: 'answer-error', id: line.id, error: String(e?.message ?? e) }));
        }
      } finally { busy = false; }
    };
    const answered = new Set();
    async function answer(line) {
      if (line.kind !== 'mail') return answerNotification(line, cli);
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
      if (asleep) { setTimeout(startStream, 1000); return; }
      const n = ++run, at = Date.now();
      ev({ ev: 'stream-start', run: n });
      // its own process group, as an agent app's background shell starts it (#6434), so the app's end reaches it all
      const child = spawn(process.execPath, [client, 'stream'], { cwd: folder, env, stdio: ['ignore', 'pipe', 'pipe'], detached: true });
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
          if (/"missed"/.test(s)) { const ids = [...s.matchAll(MISSED_IDS)].map((x) => x[1]); if (ids.length) ev({ ev: 'missed-told', via: 'stream', ids: [...new Set(ids)] }); }
          routeStreamItem(l, n, ev, (line) => { queue.push(line); serveNext(); });
        }
      });
      child.stderr.on('data', (d) => { err = (err + d).slice(-500); });
      child.on('close', (code, signal) => {
        if (streamChild === child) streamChild = null;
        const ranMs = Date.now() - at;
        ev({ ev: 'stream-end', run: n, code, signal, ranMs, why: stopping ? 'run-end' : listenerEnded ? 'listener-ended' : holdStream ? 'chaos' : (last?.kind === 'expired' || /expir/.test(JSON.stringify(last ?? '')) ? 'expired' : `exit ${code ?? signal}`), last: last ? JSON.stringify(last).slice(0, 300) : null, err: err.slice(-300) });
        listenerEnded = false;
        if (stopping) return;
        log(`stream ${n} ended (${code ?? signal}) after ${Math.round(ranMs / 1000)} s; started again`);
        // at once, as the skill says; a stream that ends at once again waits a little, so a broken one is not a spin
        setTimeout(startStream, holdStream || (ranMs < 5000 ? 5000 : 0));
        holdStream = 0;
      });
    };
    startStream();

    // #7217: the routine, every --routine from now to the run's end, one-off entries with the default `missed tell`
    const readRoutine = async () => {
      const r = await cli(['schedule', 'list'], { why: 'routine' });
      const entries = r?.entries ?? r?.schedule?.entries ?? [];
      ev({ ev: 'routine', entries: entries.filter((e) => e.acts).map((e) => ({ id: e.id, at: e.at, status: e.status })) });
    };
    if (routineMs) {
      const from = Date.now();
      for (let at = from + routineMs; at < end; at += routineMs) await cli(['schedule', 'add', new Date(at).toISOString(), 'act', 'wave'], { why: 'routine' });
      await readRoutine();
      log(`routine: ${Math.floor((end - from) / routineMs)} repeats of a wave, every ${o.routine}`);
    }

    // the owner, and the samples; until the run's end
    let nextMsg = Date.now() + Math.min(minMs, 60_000), nextSample = Date.now();
    // --chaos <every>: the pilot's proof of the counters, never a day's run. Each time, in turn: the stream killed and
    // kept down 30 s while the owner writes (the replay must print it), or the client's daemon killed and the owner writing
    // 10 s later (a restart, and what the held stream does meanwhile)
    const chaosMs = o.chaos ? duration(o.chaos) : null;
    let nextChaos = chaosMs ? Date.now() + chaosMs : Infinity, chaosTurn = 0;
    const say = async (ask, extra = {}) => {
      if (worldDown) { ev({ ev: 'owner-skipped', kind: ask.kind, why: 'world down', ...extra }); return; }
      try {
        const r = await directory('/v1/mailbox/put', { soul: mailSoul, text: ask.text });
        if (!r?.id) ev({ ev: 'owner-refused', kind: ask.kind, answer: JSON.stringify(r).slice(0, 200), ...extra });
        else { const at = Date.now(); open.set(r.id, { at, kind: ask.kind, ask }); ev({ ev: 'owner', id: r.id, kind: ask.kind, text: ask.text, ...extra }); log(`owner: ${ask.kind}${extra.fault ? ` (${extra.fault}, ${extra.role})` : ''}`); }
      } catch (e) { ev({ ev: 'owner-error', error: String(e?.message ?? e), ...extra }); }
    };
    const askOf = (kind) => ASKS.find((a) => a.kind === kind);
    const faultStart = async (f) => {
      if (f.kind === 'sleep') {
        const pids = ofClient(await clientPids()).map((p) => p.pid);
        asleep = true; sleepFrom = Date.now();
        signal(pids, 'SIGSTOP');
        f.pids = pids;
        ev({ ev: 'fault', phase: 'start', id: f.id, kind: f.kind, procs: pids.length });
      } else if (f.kind === 'drop') {
        gate.drop(true);
        ev({ ev: 'fault', phase: 'start', id: f.id, kind: f.kind, gate: gate.stats() });
      } else if (f.kind === 'restart') {
        ev({ ev: 'fault', phase: 'start', id: f.id, kind: f.kind });
        worldDown = true;
        const port = Number(new URL(world.base).port), bootAt = Date.now();
        await stopWorld(world);
        world = await startWorld({ template: o.template ?? TEMPLATE, dir: join(out, 'world'), port });
        worldDown = false;
        f.ended = true;
        ev({ ev: 'fault', phase: 'end', id: f.id, kind: f.kind, downMs: Date.now() - bootAt });
        await say(askOf('look'), { fault: f.id, role: 'after' });
      } else if (f.kind === 'listener') {
        f.ended = true;
        if (!streamChild || asleep || worldDown) { ev({ ev: 'fault-skipped', id: f.id, why: !streamChild ? 'no stream' : 'busy' }); return; }
        const pgid = streamChild.pid;
        listenerEnded = true;
        ev({ ev: 'fault', phase: 'start', id: f.id, kind: f.kind });
        try { process.kill(-pgid, 'SIGTERM'); } catch { /* gone */ }
        ev({ ev: 'fault', phase: 'end', id: f.id, kind: f.kind });
        setTimeout(async () => { const ps = await clientPids().catch(() => []); ev({ ev: 'fault-left', id: f.id, procs: ps.filter((p) => p.pgid === pgid).map((p) => p.args.replace(out, '<run>').slice(0, 160)) }); }, 2000);
        await sleep(1000);
        await say(askOf('look'), { fault: f.id, role: 'after' });
      }
    };
    const faultEnd = async (f) => {
      if (f.kind === 'sleep') {
        const again = ofClient(await clientPids()).map((p) => p.pid);
        signal([...new Set([...f.pids, ...again])], 'SIGCONT');
        sleptMs += Date.now() - sleepFrom; asleep = false;
        ev({ ev: 'fault', phase: 'end', id: f.id, kind: f.kind });
      } else if (f.kind === 'drop') {
        gate.drop(false);
        ev({ ev: 'fault', phase: 'end', id: f.id, kind: f.kind, gate: gate.stats() });
      }
      await sleep(1000);
      await say(askOf('look'), { fault: f.id, role: 'after' });
      serveNext();
    };
    const poll = setInterval(async () => {
      if (worldDown) return;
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
          await say(ASKS[Math.floor(random() * ASKS.length)]);
          nextMsg = Date.now() + minMs + random() * (maxMs - minMs);
        }
        for (const f of faults) {
          const at = t0 + f.at;
          if (!f.started && Date.now() >= at) { f.started = true; log(`fault: ${f.id}`); await faultStart(f); }
          // the owner writes once while it lasts (half-way, at most a minute in), from another device
          if (f.started && !f.ended && !f.said && f.len && Date.now() >= at + Math.min(f.len / 2, 60_000)) { f.said = true; await say(askOf('look'), { fault: f.id, role: 'during' }); }
          if (f.started && !f.ended && Date.now() >= at + f.len) { f.ended = true; log(`fault over: ${f.id}`); await faultEnd(f); }
        }
        if (Date.now() >= nextChaos) {
          nextChaos += chaosMs;
          const what = chaosTurn++ % 2 === 0 ? 'stream' : 'daemon';
          if (what === 'stream' && streamChild) { holdStream = 30_000; ev({ ev: 'chaos', what }); streamChild.kill('SIGKILL'); nextMsg = Date.now() + 10_000; }
          else if (what === 'daemon' && daemonPid) { ev({ ev: 'chaos', what, pid: daemonPid }); try { process.kill(daemonPid, 'SIGKILL'); } catch { /* gone */ } nextMsg = Date.now() + 10_000; }
          log(`chaos: ${what}`);
        }
        if (Date.now() >= nextSample && !asleep && !worldDown) {
          nextSample = Math.max(nextSample + sampleMs, Date.now());
          if (routineMs) await readRoutine();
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
      if (routineMs) await readRoutine();
    } finally { clearInterval(poll); }
  } finally {
    stopping = true;
    if (asleep) { signal(ofClient(await clientPids().catch(() => [])).map((p) => p.pid), 'SIGCONT'); asleep = false; }
    gate.drop(false);
    if (streamChild) { try { process.kill(-streamChild.pid, 'SIGTERM'); } catch { streamChild.kill('SIGTERM'); } }
    for (const c of children) c.kill('SIGKILL');
    await cli(['quit'], { limitMs: 30_000 }).catch(() => null);
    await stopWorld(world);
    front.close();
    await gate.close();
    ev({ ev: 'end' });
    const c = writeCounts(out, Date.now());
    console.log(table(c) + (c.faults.length ? `\n\n${faultTable(c.faults)}` : ''));
  }
}

export const TEMPLATE = 'worlds/templates/eden-district.json';

if (isMain(import.meta.url)) {
  const [verb, ...argv] = process.argv.slice(2);
  const opt = Object.fromEntries(argv.flatMap((a, i) => (a.startsWith('--') ? [[a.slice(2), argv[i + 1]]] : [])));
  if (verb === 'run' && opt.out) await run(opt).catch((e) => { console.error(e); process.exitCode = 1; });
  else if (verb === 'count' && argv[0]) { const c = writeCounts(resolve(argv[0])); console.log(table(c) + (c.faults.length ? `\n\n${faultTable(c.faults)}` : '')); }
  else { console.error('usage: day-soak.mjs run --out <dir> [--hours 24] [--min 5m] [--max 60m] [--think 5s] [--remind 10m] [--sample 5m] [--seed n] [--faults default|<list>] [--routine 15m] | count <dir>'); process.exitCode = 2; }
}
