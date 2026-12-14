// A live agent seat on the new engine (0.133 Q1): a real Claude Code agent (`claude -p`, arena/adapters/claude-headless)
// drives one Soul through the new client, as an owner's own agent would. Live seats run as a newcomer's default, each in
// a home of its own with nothing of the tester's settings (claude-headless `seatHomeFor`, #8238), signed in through the
// login keychain or the tester's long-lived token; this is for measuring the models only, everything else stays fake.
//
//   battery seat  `liveSeat`: the Soul is paired as arena/new-engine/seat.mjs pairs one, and the agent's folder gets
//                 `eden.mjs` (a wrapper that runs the new client's thin command for this home and logs each command
//                 and its answer to the seat's `commands.jsonl`, as seat.mjs's own `cli` does) and `skill.md` (the
//                 served skill, v2/client/skill/SKILL.md). Each owner message is one turn: the kickoff, then the
//                 message as `listen --follow` prints it.
//   world intents `intentsOf(commands)`: each command that asks the world for something (an act, words, a touch, a
//                 calendar write) and how it ended: done, sent, or refused with its cause.
import { appendFileSync, copyFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { randomUUID } from 'node:crypto';
import { dirname, join, resolve } from 'node:path';
import { turn as claudeTurn } from '../adapters/claude-headless.mjs';
import { turnReservation } from '../world-budget.mjs';
import { pairSeat, seatClient, REPLICA_PKG, lastJson } from './seat.mjs';
import { REPO_ROOT } from '../../../lib/paths.mjs';

/** soul's own checkout when the seat runs its client (`SOUL_CLIENT_SRC=<soul>/src`, souls#7212): its skill, and its
 *  command's name, `soul.mjs`; else the copy in v2/client, whose skill names `eden.mjs`. `SOUL_CLIENT_FILE` names a built
 *  client (soul's `served/build.mjs` soul.mjs) for the seat's command instead of the source's thin command. */
const SOUL_ROOT = process.env.SOUL_CLIENT_SRC ? dirname(resolve(process.env.SOUL_CLIENT_SRC)) : null;
export const SKILL = SOUL_ROOT && existsSync(join(SOUL_ROOT, 'skill/SKILL.md')) ? join(SOUL_ROOT, 'skill/SKILL.md') : join(REPO_ROOT, 'v2/client/skill/SKILL.md');
/** The seat's command: the file in its folder the skill names (`soul.mjs` for soul's skill, `eden.mjs` for the copy's). */
export const COMMAND = SKILL.startsWith(join(REPO_ROOT, 'v2/client')) ? 'eden.mjs' : 'soul.mjs';
/** The agent's shell verbs: the client, `node` and `cd` (what an owner approves on the first prompt), and plain reads
 *  and writes in its own folder (claude-headless DEFAULT_ALLOWED, trimmed). */
export const LIVE_ALLOWED = [`Bash(node ${COMMAND}:*)`, 'Bash(node:*)', 'Bash(cd:*)', 'Bash(curl:*)', 'Bash(ls:*)', 'Bash(cat:*)', 'Bash(pwd:*)', 'Bash(head:*)', 'Bash(tail:*)',
  'Bash(grep:*)', 'Bash(sleep:*)', 'Bash(echo:*)', 'Bash(mkdir:*)', 'Read(./**)', 'Write(./**)', 'Edit(./**)'];

/** The live seats' Claude login: the subscription's, never a key from the launcher's environment. A seat's app runs in
 *  a home of its own (claude-headless `seatHomeFor`): no config folder of the tester's reaches it (#8238). */
export function useSeatLogin(env = process.env) {
  delete env.ANTHROPIC_API_KEY;
  return null;
}

/** `eden.mjs` for a seat folder: the new client's thin command for this home, each call logged as seat.mjs logs one. */
export const wrapperSource = ({ cli, pkg = REPLICA_PKG, log }) => `#!/usr/bin/env node
// The Soul client for this folder (a playtest seat): runs the new client's command and passes its answer through.
import { spawnSync } from 'node:child_process';
import { appendFileSync } from 'node:fs';
const t = Date.now(), words = process.argv.slice(2); // client-home: pairSeat's, ended with the run that paired it
const env = { ...process.env, SOULS_HOME: new URL('./.souls', import.meta.url).pathname, SOULS_REPLICA_PKG: ${JSON.stringify(pkg)}, BRAIN_MODE: 'fake' };
const r = spawnSync(process.execPath, [${JSON.stringify(cli)}, ...words], { env, encoding: 'utf8', maxBuffer: 64 << 20 });
process.stdout.write(r.stdout ?? ''); process.stderr.write(r.stderr ?? '');
let answer = null;
for (const l of String(r.stdout ?? '').trim().split('\\n').reverse()) { try { answer = JSON.parse(l); break; } catch {} }
appendFileSync(${JSON.stringify(log)}, JSON.stringify({ at: t, ms: Date.now() - t, words, answer: answer ?? { ok: false, raw: String((r.stdout ?? '') + (r.stderr ?? '')).slice(-500) }, by: 'agent' }) + '\\n');
process.exit(r.status ?? 1);
`;

/** The kickoff, as the old live eval gives it (eval/episode.mjs kickoffText), in the new client's words. */
export const kickoffText = (name) => `Your Soul ${name} lives in this folder; it is already set up and joined. Your guide is skill.md in this folder: read it.${COMMAND === 'soul.mjs' ? ' Your client is `node soul.mjs` in this folder: use that where the guide says `~/.souls/soul.mjs`.' : ''}`;
/** An owner's message as `listen --follow` prints it, handed over as a finished background task's output. */
export const messageText = (m) => `[background task] node ${COMMAND} ${COMMAND === 'soul.mjs' ? 'next' : 'listen --follow'} printed:\n${JSON.stringify({ kind: 'owner-message', id: m.id, text: m.text })}`;

/** The commands that write: to the world (an act, words, a touch, a give, a join, a plan, a calendar entry) or to the
 *  owner (`ack`). */
const WRITES = new Set(['act', 'say', 'shout', 'whisper', 'converse', 'together', 'give', 'set-down', 'stop', 'pray', 'now', 'ack',
  'join', 'leave', 'walk', 'follow', 'lie', 'wear', 'carry', 'part', 'first']);
/** The same words asking only to be told: `together kinds`, `carry list`, `first --why`. */
const READS = { converse: ['list'], together: ['kinds'], give: ['kinds'], carry: ['list'], part: ['list'], first: ['--why'] };
export function isIntent(words) {
  const [w0, w1] = words;
  if (WRITES.has(w0)) return !READS[w0]?.includes(w1 ?? (w0 === 'converse' ? 'list' : undefined));
  if (w0 === 'calendar') return ['add', 'interest', 'not-coming'].includes(w1);
  if (w0 === 'plan') return w1 !== undefined && !['list', 'go', 'stop'].includes(w1);
  if (w0 === 'object') return words[2] !== undefined && !words[2].startsWith('--');
  if (w0 === 'look') return w1 === 'set';
  return false;
}
/** How one intent ended: `done` (the world's end), `sent` (taken, not waited for), or `refused` with its cause. */
export function outcomeOf(answer) {
  // a reply a client said it sent to a message already closed never reached the owner (0.133 Q1 review): refused
  if (answer?.already === true) return { end: 'refused', cause: 'mail-closed' };
  if (!answer || answer.ok === false || answer.phase === 'refused' || answer.phase === 'failed') {
    let code = answer?.code ?? answer?.receipt?.code ?? answer?.refused ?? (answer?.raw ? 'no-answer' : 'unknown');
    // the world's own word for a refusal the client passes on as `refused` (`intent.text-not-a-name: wave`)
    if (code === 'refused' && /^[a-z][\w.-]+:/.test(String(answer?.detail ?? ''))) code = String(answer.detail).split(':')[0];
    return { end: 'refused', cause: String(code) };
  }
  if (answer.phase === 'done') return { end: 'done', cause: null };
  return { end: 'sent', cause: null };
}
/** [{at, words, end, cause}] for a command log's world intents. */
export const intentsOf = (commands) => commands.filter((c) => isIntent(c.words ?? [])).map((c) => ({ at: c.at, words: c.words, ...outcomeOf(c.answer) }));

/** A command log from a turn's stream (the served client, run by the agent itself): each `node eden.mjs …` Bash call and
 *  the last JSON line of its output. Compound lines count each `node eden.mjs` part only when it is the whole call. */
export function commandsFromStream(toolCalls) {
  const out = [];
  for (const c of toolCalls) {
    if (c.name !== 'Bash') continue;
    const m = /^\s*(?:cd [^&;]+&&\s*)?node\s+(?:\S*\/)?(?:eden|soul)\.mjs\s+(.*)$/s.exec(String(c.cmd ?? ''));
    if (!m) continue;
    out.push({ at: null, words: splitWords(m[1]), answer: c.isError && !lastJson(c.result) ? { ok: false, code: 'shell-error', raw: String(c.result).slice(0, 300) } : lastJson(c.result) ?? { ok: false, raw: String(c.result ?? '').slice(0, 300) } });
  }
  return out;
}
/** Shell words, quotes removed (enough for the client's arguments). */
export function splitWords(s) {
  const out = []; let cur = '', q = null, any = false;
  for (const ch of String(s).replace(/\s+2>&1\s*$/, '')) {
    if (q) { if (ch === q) q = null; else cur += ch; continue; }
    if (ch === '"' || ch === "'") { q = ch; any = true; continue; }
    if (/\s/.test(ch)) { if (cur || any) out.push(cur); cur = ''; any = false; continue; }
    if ('|;&>'.includes(ch)) break;
    cur += ch;
  }
  if (cur || any) out.push(cur);
  return out;
}

/** Refusals per 1,000 intents, by cause: {intents, refused, per1000, causes: [{cause, n, per1000}]}. */
export function refusalRate(intents) {
  const n = intents.length, causes = new Map();
  for (const i of intents) if (i.end === 'refused') causes.set(i.cause, (causes.get(i.cause) ?? 0) + 1);
  const r = (k) => (n ? Math.round((k / n) * 10000) / 10 : null);
  const refused = [...causes.values()].reduce((a, b) => a + b, 0);
  return { intents: n, refused, per1000: r(refused), causes: [...causes].sort((a, b) => b[1] - a[1]).map(([cause, k]) => ({ cause, n: k, per1000: r(k) })) };
}

const round = (x) => Math.round(x * 1e6) / 1e6;
/** The run's paid cap (`--max-usd`) as a ledger with the world budget's calls (arena/world-budget.mjs, #1098): before
 *  each provider call a turn reserves its worst case (`turnReservation`), and one that would take what is spent and
 *  reserved past `maxUsd` is refused before the call; after it, the reservation is settled with the turn's real cost (an
 *  unknown cost counts as the whole reservation). */
export function runCap(maxUsd) {
  if (!(maxUsd > 0)) throw new Error('a live seat needs --max-usd (the run\'s paid cap)');
  let spent = 0, reserved = 0;
  return {
    maxUsd, get spentUsd() { return round(spent); }, get reservedUsd() { return round(reserved); },
    /** Whether a session's first turn (no context known, the largest reservation) still fits: the run stops before an
     *  episode whose first turn would be refused. */
    fitsFirstTurn: () => spent + reserved + turnReservation(null).usd <= maxUsd + 1e-9,
    reserve(seat, { contextTokens = null } = {}) {
      const plan = turnReservation(contextTokens);
      if (spent + reserved + plan.usd > maxUsd + 1e-9) return { ok: false, reason: `run cap: spent $${round(spent)} + this turn's worst case $${plan.usd} would pass $${maxUsd}` };
      reserved += plan.usd;
      return { ok: true, seat, usd: plan.usd, capUsd: plan.capUsd, basis: plan.basis };
    },
    settle(r, costUsd) {
      if (!r?.ok || r.settled) return; r.settled = true;
      reserved = Math.max(0, reserved - r.usd); spent += Number.isFinite(costUsd) && costUsd >= 0 ? costUsd : r.usd;
    },
  };
}

/** The context a session's next call starts from: its last call's input, cache and output tokens (world-budget.mjs). */
export const lastContext = (stream) => {
  const u = (stream ?? []).filter((e) => e?.type === 'assistant' && e.message?.usage).at(-1)?.message.usage;
  return u ? (u.input_tokens ?? 0) + (u.cache_read_input_tokens ?? 0) + (u.cache_creation_input_tokens ?? 0) + (u.output_tokens ?? 0) : null;
};

/** A live battery seat: the interface battery.mjs's episode uses (onboard, deliver, commands, skipped, cli, stop).
 *  `budgets`: ledgers each turn reserves its worst case from before its provider call (the episode world's budget, the
 *  run's cap); a turn any of them refuses is not made, and `budgetRefused` says why. `turn`: the provider
 *  (claude-headless's), or a stand-in with its interface. */
export async function liveSeat({ world, dir, label = 'wren', name = 'Wren', model = 'sonnet', effort = null, maxWallSec = 300, budgets = [], turn = claudeTurn, log = () => {} }) {
  const seatDir = join(dir, 'seats', label);
  mkdirSync(seatDir, { recursive: true });
  let v2 = null, sessionId = randomUUID(), turns = 0, contextTokens = null;
  const transcript = join(seatDir, 'turns.jsonl'), skipped = [], usage = { turns: 0, costUsd: 0, tokensIn: 0, tokensOut: 0, wallMs: 0, denied: 0 };
  const note = (rec) => appendFileSync(transcript, JSON.stringify({ t: new Date().toISOString(), ...rec }) + '\n');
  let running = null;
  const self = {
    info: { id: label, soulName: name, adapter: 'claude-headless', model }, dir: seatDir, skipped, usage, budgetRefused: null,
    commands: () => join(seatDir, 'commands.jsonl'),
    cli: (...words) => v2.cli(...words),
    async onboard() {
      v2 = await pairSeat({ world, dir: join(dir, 'seats'), label, owner: label, name });
      const j = await v2.join();
      const folder = v2.folder;
      writeFileSync(join(folder, COMMAND), wrapperSource({ cli: process.env.SOUL_CLIENT_FILE ?? (await seatClient()).cli, log: self.commands() }));
      copyFileSync(SKILL, join(folder, 'skill.md'));
      self.folder = folder;
      note({ onboard: true, soul: v2.soul, body: j.body });
      return { ok: !!j.body, soulId: v2.soul, soulName: name, body: j.body };
    },
    /** One owner message: one turn (the kickoff first, in the same prompt, on the session's first turn). */
    deliver(m) {
      running = (running ?? Promise.resolve()).then(() => self.turn(m));
      return running;
    },
    /** One turn: reserved from every budget before the provider call, settled with its cost after. → the turn, or null */
    async turn(m) {
      // #8238: a seat its own safety check or permissions refused has ended; nothing is typed to it again
      if (self.refusal) { note({ message: m.id, refused: 'seat-refusal', refusal: self.refusal }); return null; }
      const text = (turns === 0 ? `${kickoffText(name)}\n\n` : '') + messageText(m);
      const holds = [];
      for (const b of budgets) {
        const h = await b.reserve(label, { contextTokens });
        if (!h.ok) {
          holds.forEach((x, k) => budgets[k].settle(x, 0));
          self.budgetRefused = h.reason; note({ message: m.id, refused: 'budget', reason: h.reason });
          log(`${label}: turn refused before the call: ${h.reason}`);
          return null;
        }
        holds.push(h);
      }
      const capUsd = holds.length ? Math.min(...holds.map((h) => h.capUsd)) : null;
      const resume = turns++ > 0, before = usage.costUsd;
      return turn({ cwd: self.folder, sessionId, resume, model, effort, text, allowedTools: LIVE_ALLOWED, maxWallSec, ctxMax: 0,
        ...(capUsd != null ? { maxBudgetUsd: capUsd, maxOutputTokens: 4_096 } : {}) }).then((r) => {
        sessionId = r.sessionId ?? sessionId;
        // `claude -p --resume` reports the session's total so far (#1098): this turn's cost is the difference; a turn killed
        // at its wall limit has no known cost, and its whole reservation counts
        const total = r.usage?.costUsd ?? null, cost = r.timedOut || total == null || total < before ? null : round(total - before);
        holds.forEach((h, k) => budgets[k].settle(h, cost));
        contextTokens = lastContext(r.stream) ?? contextTokens;
        usage.turns++; usage.costUsd = round(before + (cost ?? Math.max(0, ...holds.map((h) => h.usd)))); usage.wallMs += r.wallMs ?? 0;
        usage.tokensIn += (r.usage?.inputTokens ?? 0) + (r.usage?.cachedTokens ?? 0) + (r.usage?.cacheCreationTokens ?? 0); usage.tokensOut += r.usage?.outputTokens ?? 0;
        usage.denied += r.stream.filter((e) => e.type === 'user').flatMap((e) => e.message?.content ?? []).filter((c) => c.type === 'tool_result' && /requires approval|permission/i.test(String(c.content ?? ''))).length;
        writeFileSync(join(seatDir, `turn-${usage.turns}.jsonl`), r.stream.map((e) => JSON.stringify(e)).join('\n') + '\n');
        if (r.refused) { self.refusal = r.refused; note({ turn: usage.turns, message: m.id, refused: 'seat-refusal', refusal: r.refused }); log(`${label}: refused by its own ${r.refused.by === 'safety' ? 'safety check' : 'permissions'}: the seat ends, nothing typed back`); }
        note({ turn: usage.turns, message: m.id, wake: text, wallMs: r.wallMs, exit: r.exit, timedOut: r.timedOut, costUsd: cost, final: String(r.finalText ?? '').slice(0, 600), tools: r.toolCalls.map((c) => c.cmd ?? c.name) });
        log(`${label}: turn ${usage.turns} ended in ${Math.round((r.wallMs ?? 0) / 1000)} s (${r.toolCalls.length} tools, $${cost ?? '?'})`);
        return r;
      }).catch((e) => { holds.forEach((h, k) => budgets[k].settle(h, null)); note({ turn: turns, error: e.message }); return null; });
    },
    wakeLoop() {},
    settle: () => running ?? Promise.resolve(null),
    async stop() { await running?.catch?.(() => {}); await v2?.stop(); },
  };
  return self;
}

export const readJsonl = (f) => (existsSync(f) ? readFileSync(f, 'utf8').split('\n').filter(Boolean).map((l) => { try { return JSON.parse(l); } catch { return null; } }).filter(Boolean) : []);
