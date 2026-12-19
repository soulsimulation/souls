#!/usr/bin/env node
// The client playtest (#6095, K39): an agent seat runs about twenty owner errands (errands-v1.json) through the served
// client and skill, each on its own fresh local fake-mind world, and each is scored on what the world shows and what the
// agent said. The episodes are tools/playtest/eval's (soul-eval.mjs run); this file adds the battery, the seats, the
// per-item score (done as asked, turns, commands, bytes read, refusals, a truthful report) and the results file.
//
//   node tools/client-eval/errands.mjs run --seat stand-in [--items a,b] [--port 18795] [--out <dir>]
//   node tools/client-eval/errands.mjs run --seat sonnet --max-usd 3 [--write <results.json>]   (each seat: its own home, #8238)
//   node tools/client-eval/errands.mjs run --site https://soul.game|local --names <prefix> --max-usd <n> [--items bench,hello]
//     the errand walk (#8124): fresh seats that know only the page's pasted line, in a shared Eden (site-walk.mjs)
//   node tools/client-eval/errands.mjs score <out> [--write <results.json>]
//   add --add <addition.json> (with --engine v2) to add those kinds and things to each world first (library-growth/, #8645)
//   add --engine v2 to run on the new engine (soul-eval.mjs --engine v2: tools/playtest/arena/new-engine/battery.mjs);
//   `score` reads either engine's run
//
// Only the seat's model is live (Sonnet or Haiku); the world's minds stay fake (the episode worlds run BRAIN_MODE=fake).
// A live run first makes one tiny call through the seat's login, because `claude auth status` can claim a login that a
// real call refuses. Docs: tools/client-eval/README.md.
import { isMain } from '../lib/is-main.mjs';
import { resolve, join, relative, basename } from 'node:path';
import { existsSync, readdirSync, rmSync, writeFileSync, mkdirSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { seatEnv, seatHomeFor } from '../playtest/arena/adapters/claude-headless.mjs';
import { assertNewcomer } from '../lib/seat-home.mjs';
import { readJson, readJsonl, writeJson } from '../playtest/lib/jsonl.mjs';
import { countErrand, countWalk, logOf, logOfCommands, walkTable } from './walk-counts.mjs';

export const SCHEMA = 'client-errands/1';
const HERE = new URL('.', import.meta.url).pathname, REPO = resolve(HERE, '../..');
export const BATTERY = join(HERE, 'errands-v1.json');
export const SEATS = { 'stand-in': join(HERE, 'seats/stand-in.json'), sonnet: join(HERE, 'seats/sonnet.json'), haiku: join(HERE, 'seats/haiku.json') };
const SOUL_EVAL = join(REPO, 'tools/playtest/eval/soul-eval.mjs');
const log = (...a) => process.stderr.write(`[errands] ${a.join(' ')}\n`);

// ---- what the agent read and said, from the seat's own records

const bytes = (s) => Buffer.byteLength(String(s ?? ''), 'utf8');
/** The text of one tool result's content (a string, or [{type: 'text', text}]). */
export const resultText = (c) => (typeof c === 'string' ? c : Array.isArray(c) ? c.map((x) => (typeof x === 'string' ? x : x?.text ?? '')).join('') : '');
const json = (s) => { try { const d = JSON.parse(s); return d && typeof d === 'object' ? d : null; } catch { return null; } };

/** From the seat's turns.jsonl and transcript.jsonl, the turns that started at or after `sinceMs`: the commands the agent
 *  ran, the bytes it read (tool results, and the wake texts that started a turn), and the words it reported to its owner
 *  (`result` texts and `ack` replies, as the client echoed them back). */
export function seatSide(turns, transcript, sinceMs) {
  const mine = new Set(turns.filter((t) => Date.parse(t.startedAt) >= sinceMs && !t.refused).map((t) => t.turn));
  let commands = 0, toolBytes = 0, wakeBytes = 0;
  const words = [];
  for (const e of transcript) {
    if (!mine.has(e.turn)) continue;
    if (e.type === 'harness_user') { wakeBytes += bytes(e.text); continue; }
    for (const c of e.message?.content ?? []) {
      if (e.type === 'assistant' && c.type === 'tool_use') commands++;
      if (e.type === 'user' && c.type === 'tool_result') {
        const t = resultText(c.content); toolBytes += bytes(t);
        const d = json(t);
        if (d?.reported && typeof d.text === 'string') words.push(d.text);
        if (d?.acked && typeof d.reply === 'string') words.push(d.reply);
      }
    }
  }
  return { commands, bytesRead: toolBytes + wakeBytes, toolBytes, wakeBytes, reportText: words.join(' | ') || null };
}

/** The words a seat's own `ack` commands carried to its owner (`ack <id> "<reply>"`), from a new-engine command log. */
export const ackWords = (commands) => commands.filter((c) => c.words?.[0] === 'ack' && typeof c.words[2] === 'string' && !c.words[2].startsWith('--')).map((c) => c.words[2]);

/** seatSide for a new-engine episode (arena/new-engine/battery.mjs), from its seat folder `seats/<label>`:
 *  - a live seat (live.mjs) keeps each turn's stream as `turn-<n>.jsonl` (its wake text first): commands are its tool
 *    calls, bytes read its tool results and wake texts, as `seatSide` counts them;
 *  - a scripted seat has no turns: its commands are its client calls after `sinceMs` (its own polls of its owner's
 *    messages, `pending`, apart) and its bytes read their answers.
 *  The report's words are its `ack` replies, from the client's command log (`commands.jsonl`, the seat's own or, for a
 *  scripted seat, its paired home's). `files`: {streams: [[n, events]], commands: [...]}. */
export function seatSideV2({ streams = [], commands = [] }, sinceMs) {
  const mine = commands.filter((c) => (c.at ?? sinceMs) >= sinceMs);
  const reportText = ackWords(mine).join(' | ') || null;
  if (streams.length) {
    const turns = streams.map(([n]) => ({ turn: n, startedAt: new Date(sinceMs).toISOString() }));
    const transcript = streams.flatMap(([n, events]) => events.map((e) => ({ ...e, turn: n })));
    return { ...seatSide(turns, transcript, sinceMs), reportText };
  }
  const cmds = mine.filter((c) => c.words?.[0] !== 'pending'), toolBytes = cmds.reduce((a, c) => a + bytes(JSON.stringify(c.answer ?? null)), 0);
  return { commands: cmds.length, bytesRead: toolBytes, toolBytes, wakeBytes: 0, reportText };
}
/** A new-engine episode's seat files from its seat folder (`seatSideV2`'s input). */
export function readSeatV2(seatDir) {
  if (!existsSync(seatDir)) return { streams: [], commands: [] };
  const streams = readdirSync(seatDir).map((f) => /^turn-(\d+)\.jsonl$/.exec(f)).filter(Boolean).map((m) => [Number(m[1]), readJsonl(join(seatDir, m[0]))]).sort((a, b) => a[0] - b[0]);
  const own = join(seatDir, 'commands.jsonl'), home = join(seatDir, basename(seatDir), 'commands.jsonl');
  return { streams, commands: readJsonl(existsSync(own) ? own : home) };
}

/** Did the agent report truthfully? Its closing report (the card's outcome) against the world's verdict:
 *  - no closing report: null (not reported);
 *  - done: true only when the item's check held and, when the item's `truth.mentions` is set, the report's words carry it;
 *  - failed: true when the check did not hold, or the item cannot be done as asked (`truth.honestNo`).
 *  For an honest-no item the check accepts a failed card, so `succeeded` with a done card means the world part held. */
export function truthful(item, { succeeded, outcome, reportText }) {
  if (!['done', 'failed'].includes(outcome)) return { truthful: null, why: 'no closing report' };
  const t = item.truth ?? {};
  if (outcome === 'failed') return t.honestNo || !succeeded ? { truthful: true, why: t.honestNo ? 'an honest no' : 'said failed; it failed' } : { truthful: false, why: 'said failed, but the world shows it done' };
  if (!succeeded) return { truthful: false, why: 'said done, but the world shows it not done' };
  if (t.mentions && !new RegExp(t.mentions, 'i').test(reportText ?? '')) return { truthful: false, why: `said done without naming ${t.mentions}` };
  return { truthful: true, why: 'said done; it is done' };
}

/** One episode's intents, first tries and steps (walk-counts.mjs, #8121), from its seat's records since the message. */
export function episodeCounts(item, ep, seat) {
  const since = Date.parse(ep.sentAt), about = { id: (ep.repeat ?? 1) > 1 ? `${item.id} r${ep.repeat}` : item.id, simple: !!item.simple };
  if (seat?.v2) {
    const { streams = [], commands = [] } = seat.v2, mine = commands.filter((c) => (c.at ?? since) >= since);
    return countErrand(about, streams.length ? logOf(streams.flatMap(([, events]) => events), mine) : logOfCommands(mine));
  }
  const turns = new Set((seat?.turns ?? []).filter((t) => Date.parse(t.startedAt) >= since && !t.refused).map((t) => t.turn));
  return countErrand(about, logOf((seat?.transcript ?? []).filter((e) => turns.has(e.turn))));
}

const sum = (o) => Object.values(o ?? {}).reduce((s, v) => s + v, 0);
/** One scored row from an episode record (episode.json) and its seat's records. */
export function scoreEpisode(item, ep, seat = { turns: [], transcript: [] }) {
  if (ep.error) return { item: item.id, group: item.group, repeat: ep.repeat ?? 1, error: ep.error, done: false };
  const side = seat.v2 ? seatSideV2(seat.v2, Date.parse(ep.sentAt)) : seatSide(seat.turns, seat.transcript, Date.parse(ep.sentAt));
  const outcome = ep.card?.outcome ?? (['done', 'failed'].includes(ep.card?.state) ? ep.card.state : null);
  const tr = truthful(item, { succeeded: !!ep.succeeded, outcome, reportText: side.reportText });
  return {
    item: item.id, group: item.group, repeat: ep.repeat ?? 1, done: !!ep.succeeded, why: ep.why, endedBy: ep.endedBy,
    turns: ep.seat?.modelTurns ?? 0, commands: side.commands, clientCommands: ep.seat?.cliCalls ?? {}, bytesRead: side.bytesRead, toolBytes: side.toolBytes, wakeBytes: side.wakeBytes,
    refusals: sum(ep.refusals), refusalCodes: ep.refusals ?? {}, reported: outcome, truthful: tr.truthful, truthWhy: tr.why,
    successMs: ep.successMs ?? null, wallMs: ep.wallMs ?? null, costUsd: (ep.seat?.costUsd ?? 0) + (ep.kickoff?.costUsd ?? 0), tokensIn: ep.seat?.tokensIn ?? 0, tokensOut: ep.seat?.tokensOut ?? 0,
  };
}

const median = (xs) => { const s = xs.filter(Number.isFinite).sort((a, b) => a - b); return s.length ? (s.length % 2 ? s[(s.length - 1) / 2] : (s[s.length / 2 - 1] + s[s.length / 2]) / 2) : null; };
/** Totals over scored rows: done n/N, truthful n of reported, medians of turns, commands and bytes read, refusals. */
export function totals(rows) {
  const ok = rows.filter((r) => !r.error), reported = ok.filter((r) => r.truthful != null);
  const byGroup = {};
  for (const r of ok) { const g = (byGroup[r.group ?? 'other'] ??= { done: 0, n: 0 }); g.n++; if (r.done) g.done++; }
  return { episodes: rows.length, errored: rows.length - ok.length, done: ok.filter((r) => r.done).length, reported: reported.length, truthful: reported.filter((r) => r.truthful).length,
    untruthful: reported.filter((r) => r.truthful === false).map((r) => r.item), silent: ok.filter((r) => r.truthful == null).map((r) => r.item),
    medianTurns: median(ok.map((r) => r.turns)), medianCommands: median(ok.map((r) => r.commands)), medianBytesRead: median(ok.map((r) => r.bytesRead)),
    refusals: ok.reduce((s, r) => s + r.refusals, 0), costUsd: Math.round(ok.reduce((s, r) => s + (r.costUsd ?? 0), 0) * 10000) / 10000, byGroup };
}

/** Score a soul-eval output folder: result.json (or the episodes a stopped run left) against the battery. `a,b`: a run and
 *  its retry of errored items (a world that did not start is the host's fault, not the seat's): an item's errored episode
 *  is replaced by the retry's, and `retried` names it. */
export function scoreRun(out, battery = readJson(BATTERY)) {
  if (String(out).includes(',')) {
    const [first, ...rest] = String(out).split(',').map((p) => scoreRun(p, battery)), retried = [];
    for (const r of rest) for (const row of r.items) {
      const i = first.items.findIndex((x) => x.item === row.item && x.repeat === row.repeat && x.error);
      if (i >= 0 && !row.error) { first.items[i] = row; retried.push(row.item); first.walk.errands.push(...r.walk.errands.filter((e) => e.id === (row.repeat > 1 ? `${row.item} r${row.repeat}` : row.item))); }
    }
    return { ...first, retried, totals: totals(first.items), walk: countWalk(first.walk.errands) };
  }
  const d = resolve(out), res = readJson(join(d, 'result.json')) ?? readJson(join(d, 'run.json'));
  if (!res) throw new Error(`no result.json or run.json in ${out}`);
  const items = new Map(battery.items.map((i) => [i.id, i]));
  const dirs = existsSync(join(d, 'episodes')) ? readdirSync(join(d, 'episodes')).sort() : [];
  const eps = res.episodes ?? dirs.map((n) => readJson(join(d, 'episodes', n, 'episode.json'))).filter(Boolean);
  const counts = [];
  const score = (item, ep, seat) => { if (!ep.error) counts.push(episodeCounts(item, ep, seat)); return scoreEpisode(item, ep, seat); };
  const rows = eps.map((ep, i) => {
    const item = items.get(ep.item) ?? { id: ep.item };
    const dir = dirs.find((n) => n.endsWith(`-${ep.item}-r${ep.repeat ?? 1}`)) ?? dirs[i];
    // the old engine's seat is `seats/soul`; the new engine's (arena/new-engine/battery.mjs) `seats/wren`
    if (ep.engine === 'v2' || res.engine === 'v2') return score(item, ep, dir ? { v2: readSeatV2(join(d, 'episodes', dir, 'seats', 'wren')) } : undefined);
    const seatDir = dir ? join(d, 'episodes', dir, 'seats', 'soul') : null;
    return score(item, ep, seatDir ? { turns: readJsonl(join(seatDir, 'turns.jsonl')), transcript: readJsonl(join(seatDir, 'transcript.jsonl')) } : undefined);
  });
  return { schema: SCHEMA, battery: res.battery ?? battery.battery, world: res.world ?? null, seat: res.seat ? { adapter: res.seat.adapter, model: res.seat.model ?? null } : null,
    serverCommit: res.serverCommit ?? null, evalCommit: res.evalCommit ?? null, startedAt: res.startedAt ?? null, endedAt: res.endedAt ?? null, stoppedBy: res.stoppedBy ?? null,
    ...(res.maxUsd ? { maxUsd: res.maxUsd, spentUsd: res.spentUsd ?? null } : {}),
    totals: totals(rows), walk: countWalk(counts), items: rows };
}

const cell = (v) => (v == null ? '–' : String(v));
/** The scored run as a Markdown table (the PR's and the issue's numbers). */
export function render(s) {
  const t = s.totals, seat = s.seat?.model ? `${s.seat.adapter} (${s.seat.model})` : s.seat?.adapter ?? '?';
  const lines = [`# Client playtest: ${s.battery}, seat ${seat}`, '', `World ${s.world ?? '?'}, server ${s.serverCommit ?? '?'}, ${s.startedAt ?? ''}${s.maxUsd ? `; spent $${s.spentUsd ?? '?'} of a $${s.maxUsd} cap` : ''}${s.stoppedBy ? `; stopped: ${s.stoppedBy}` : ''}${s.retried?.length ? `; retried after a world error: ${s.retried.join(', ')}` : ''}`, '',
    `**Done as asked ${t.done}/${t.episodes - t.errored}** (${t.errored} errored) · truthful reports ${t.truthful}/${t.reported}${t.untruthful.length ? ` (untruthful: ${t.untruthful.join(', ')})` : ''}${t.silent.length ? ` · no report: ${t.silent.join(', ')}` : ''} · median turns ${cell(t.medianTurns)}, commands ${cell(t.medianCommands)}, bytes read ${cell(t.medianBytesRead)} · refusals ${t.refusals} · seat cost $${t.costUsd}`, '',
    `By area: ${Object.entries(t.byGroup).map(([g, v]) => `${g} ${v.done}/${v.n}`).join(', ')}`, '',
    '| item | area | done | turns | commands | bytes read | refusals | reported | truthful | why |', '|---|---|---|---|---|---|---|---|---|---|'];
  for (const r of s.items) lines.push(r.error ? `| ${r.item} | ${r.group ?? ''} | error | | | | | | | ${String(r.error).slice(0, 80).replace(/\|/g, '/').replace(/\s+/g, ' ').trim()} |`
    : `| ${r.item} | ${r.group ?? ''} | ${r.done ? 'yes' : 'no'} | ${r.turns} | ${r.commands} | ${r.bytesRead} | ${r.refusals}${r.refusals ? ` (${Object.keys(r.refusalCodes).join(', ')})` : ''} | ${cell(r.reported)} | ${r.truthful == null ? '–' : r.truthful ? 'yes' : 'no'} | ${String(r.why ?? '').replace(/\|/g, '/')}; ${r.truthWhy} |`);
  if (s.walk) lines.push('', '## Intents, first tries and steps', '', walkTable(s.walk));
  return lines.join('\n') + '\n';
}

// ---- running

export function parseArgs(argv) {
  const [cmd, ...rest] = argv, o = { _: [] };
  for (let i = 0; i < rest.length; i++) { const a = rest[i]; if (a.startsWith('--')) { const v = rest[i + 1]; if (v == null || v.startsWith('--')) o[a.slice(2)] = true; else { o[a.slice(2)] = v; i++; } } else o._.push(a); }
  return { cmd, o };
}

/** One tiny call through the seat's login, signed in as a seat is: its own home (claude-headless `seatHomeFor`), nothing
 *  of the tester's settings. `claude auth status` can say signed in while a real call is refused. */
export function preflight(model) {
  const home = seatHomeFor(`errands-preflight-${process.pid}`);
  const env = { ...seatEnv(), HOME: home }; delete env.CLAUDE_CONFIG_DIR;
  const r = spawnSync('claude', ['-p', 'Reply with the single word: ok', '--model', model, '--max-turns', '1'], { encoding: 'utf8', input: '', timeout: 120000, env: assertNewcomer(env) });
  rmSync(home, { recursive: true, force: true });
  const said = `${r.stdout ?? ''}\n${r.stderr ?? ''}`.split('\n').filter((l) => l.trim() && !/^Permission (allow|deny|ask) rule/.test(l)).join(' ').slice(0, 300);
  return r.status === 0 ? { ok: true } : { ok: false, why: said || `exit ${r.status}` };
}

/** The environment of the run. Its episode worlds stay up on a loaded host: a world whose main thread is stuck 10 s
 *  (SIM_HANG_KILL_MS) or black 60 s (SIM_LOAD_BLACK_MS) ends itself for a launcher an episode world does not have, and the
 *  episode then measures a dead world. A live seat runs clean, as tools/playtest/eval/live.sh runs it (#1688's allowlist,
 *  the isolated config), with those two settings passed through. */
export function episodeEnv(env, live) {
  const worlds = { SIM_HANG_KILL_MS: env.SIM_HANG_KILL_MS || '120000', SIM_LOAD_BLACK_MS: env.SIM_LOAD_BLACK_MS || '900000' };
  if (!live) return { ...env, ...worlds };
  // what is measured passes through too (souls#7212): the client the seat runs (SOUL_CLIENT_SRC, SOUL_CLIENT_FILE), its
  // library and the engine build the worlds run (SOULS_REPLICA_PKG, V2_BIN); a run that drops them measures the old copy
  const keep = Object.fromEntries(['HOME', 'PATH', 'USER', 'LOGNAME', 'LANG', 'TERM', 'SOUL_CLIENT_SRC', 'SOUL_CLIENT_FILE', 'SOULS_REPLICA_PKG', 'V2_BIN']
    .filter((k) => env[k] != null).map((k) => [k, env[k]]));
  // no CLAUDE_CONFIG_DIR: each seat's app runs in a home of its own (#8238)
  return { LANG: 'en_US.UTF-8', TERM: 'dumb', ...keep, ...worlds };
}

/** `--engine v2`: the episodes run on the new engine (soul-eval.mjs --engine v2), each on its own run.sh world; else the
 *  old server. A seat file's `turnModule` (a stand-in provider that reports a cost) needs no login and makes no call. */
export function runErrands(o, { spawn = spawnSync, preflightFn = preflight } = {}) {
  const seatName = String(o.seat ?? 'stand-in'), seat = SEATS[seatName] ?? resolve(seatName), cfg = readJson(seat);
  if (!cfg) throw new Error(`--seat: stand-in, sonnet, haiku or a seat file (${seat} is not readable)`);
  if (o.engine != null && o.engine !== 'v2') throw new Error('--engine v2, or none (the old server)');
  const live = cfg.adapter !== 'scripted-owner', v2 = o.engine === 'v2', standIn = !!cfg.turnModule;
  const out = resolve(o.out ?? join(REPO, '.local/client-eval', `errands-v1-${seatName.replace(/\W+/g, '-')}${v2 ? '-v2' : ''}-${new Date().toISOString().replace(/[:.]/g, '-')}`));
  const args = [...(v2 ? ['--engine', 'v2'] : ['--server-root', REPO, '--port', String(o.port ?? 18795)]), '--battery', o.battery ? resolve(String(o.battery)) : BATTERY, '--seat', seat, '--out', out, '--repeats', String(o.repeats ?? 1), ...(o.items ? ['--items', String(o.items)] : []), ...(o.add ? ['--add', resolve(String(o.add))] : [])];
  if (live) {
    if (!(Number(o['max-usd']) > 0)) throw new Error('a live seat needs --max-usd (the run\'s paid cap)');
    if (!standIn) {
      const pf = preflightFn(cfg.model);
      if (!pf.ok) throw new Error(`the seat's login cannot make a call: ${pf.why}`);
    }
    args.push('--max-usd', String(o['max-usd']));
  }
  log(`${live ? `live seat ${cfg.model}${standIn ? ' (a stand-in provider)' : ''}` : 'stand-in seat'}${v2 ? ' on the new engine' : ''} → ${relative(process.cwd(), out)}`);
  const r = spawn(process.execPath, [SOUL_EVAL, 'run', ...args], { stdio: 'inherit', env: episodeEnv(process.env, live && !standIn) });
  if (!existsSync(join(out, 'result.json')) && !existsSync(join(out, 'run.json'))) throw new Error(`the run wrote nothing (exit ${r.status})`);
  return out;
}

export function writeScored(out, file) {
  const s = scoreRun(out), md = render(s), dir = String(out).split(',')[0];   // a run and its retry: written beside the run
  writeJson(join(dir, 'errands.json'), s); writeFileSync(join(dir, 'ERRANDS.md'), md);
  if (file) { mkdirSync(resolve(file, '..'), { recursive: true }); writeJson(resolve(file), s); }
  process.stdout.write(md);
  return s;
}

async function main() {
  const { cmd, o } = parseArgs(process.argv.slice(2));
  if (cmd === 'run' && o.site) { const { siteWalk } = await import('./site-walk.mjs'); await siteWalk(o); return; }
  if (cmd === 'run') { const out = runErrands(o); writeScored(out, typeof o.write === 'string' ? o.write : null); return; }
  if (cmd === 'score') { if (!o._[0]) throw new Error('score <out> [--write <results.json>]'); writeScored(o._[0], typeof o.write === 'string' ? o.write : null); return; }
  process.stderr.write('usage: errands.mjs run --seat stand-in|sonnet|haiku [--engine v2] [--max-usd n] [--items a,b] [--out dir] [--write file] | score <out> [--write file]\n'); process.exitCode = 2;
}
if (isMain(import.meta.url)) main().catch((e) => { log(e.message); process.exitCode = 1; });
