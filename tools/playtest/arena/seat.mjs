// One Soul seat: an empty folder + identity seed, one agent session for the whole run, and Claude Code's
// background-task plumbing played by the harness (the wake loop). DESIGN §4.1, §6.
// The harness writes `.eden-agent.json` ONLY before register (the identity seed) and never reads it.
import { join } from 'node:path';
import { mkdirSync, readdirSync, renameSync, writeFileSync, existsSync, readFileSync } from 'node:fs';
import { randomUUID } from 'node:crypto';
import { fileURLToPath } from 'node:url';
import { run, start } from '../lib/proc.mjs';
import { appendJsonl, writeJson, readJson, readJsonl } from '../lib/jsonl.mjs';
import { newIdentity } from '../lib/hash.mjs';
import { now, sleep } from '../lib/clock.mjs';
import * as claude from './adapters/claude-headless.mjs';
import * as codex from './adapters/codex-headless.mjs';
import * as scriptedOwner from './adapters/scripted-owner.mjs';
import { worldBudgetFor, priceDriftOf, callUsd, tokensUsd, CODEX_USD_PER_MTOK } from './world-budget.mjs';
const TOKEN_PRICED = { 'codex-headless': CODEX_USD_PER_MTOK };   // #2381: adapters that report tokens and no dollars
import { assertSeatHome } from './seat-home.mjs';
import { recordOn } from '../record/switch.mjs';

export const ADAPTERS = { 'claude-headless': claude, 'codex-headless': codex, 'scripted-owner': scriptedOwner };
export const LIVE_ADAPTERS = new Set(['claude-headless', 'codex-headless']);
export const onboardingText = (base, name) => `Make me a Soul in this world: ${base}/ . Call it ${name}. Start from ${base}/instructions.md.`;
export const wakeText = (cmdLine, stdout) => `[background task] ${cmdLine} exited with output:\n${stdout}`;

/** The Soul CLI's listen prints {messages:[...], next}; the god CLI's prints {inbox:{latest}}. → [{id, text}] */
export function listenMessages(stdout) {
  let d = null; try { d = JSON.parse(stdout); } catch { return []; }
  if (Array.isArray(d?.messages)) return d.messages;
  const l = d?.inbox?.latest; return l && l.state !== 'acknowledged' ? [l] : [];
}

/** #2498: a Soul CLI listen that ended on serve's plan wake (a stopped plan, plan-stopped or plan-finished), with no message. */
export const planWake = (stdout) => { let d = null; try { d = JSON.parse(stdout); } catch { return false; } return !!d?.plan || (d?.wakes ?? []).some((w) => ['plan-stopped', 'plan-finished'].includes(w?.kind)); };
const parseJsonStatus = (stdout, code) => { try { return { ok: code === 0, data: JSON.parse(stdout) }; } catch { return { ok: false, reason: stdout.slice(0, 300) }; } };
/** chat-as-rendered.md → [{turn, text}] split at the `<!-- turn N (...) -->` markers each turn writes. */
export function splitRendered(md) {
  const out = [], re = /\n?<!-- turn (\d+) [^>]*-->\n/g; let m, last = null;
  while ((m = re.exec(md))) { if (last) last.text = md.slice(last.start, m.index); last = { turn: Number(m[1]), start: m.index }; out.push(last); }
  if (last) last.text = md.slice(last.start);
  return out.map(({ turn, text }) => ({ turn, text }));
}

export const SOUL_CLI = { file: 'eden.mjs', listen: (after) => ['listen', ...(after ? ['--after', after] : [])], status: ['status'], parseStatus: parseJsonStatus };

export class Seat {
  constructor({ dir, seat, worldBase, rails = {}, cli = SOUL_CLI, allowedTools, kind = 'soul', budget = null, infraFile = null }) {
    this.dir = dir; this.folder = join(dir, 'folder'); this.seat = seat; this.base = worldBase; this.kind = kind; this.cli = cli;
    this.adapter = ADAPTERS[seat.adapter ?? 'claude-headless']; if (!this.adapter) throw new Error(`unknown adapter ${seat.adapter}`);
    // #1098 arm B2: a live seat never runs inside a repository checkout (seat-home.mjs); SOULS_SEAT_HOME_ANY=1 is for tests
    if (LIVE_ADAPTERS.has(seat.adapter ?? 'claude-headless') && process.env.SOULS_SEAT_HOME_ANY !== '1') assertSeatHome(this.folder);
    this.rails = { maxTurnsPerRequest: 6, maxTurnWallSec: 240, ...rails };
    // 2026-10-26 (round 2): seats sometimes call the CLI by its absolute path and write the skill under .claude/; both were
    // refused by the allowlist and the seat never paired (fix-d3d trio r1, round2 run 1). Allow them for this folder only.
    this.allowedTools = [...(allowedTools ?? claude.DEFAULT_ALLOWED), `Bash(node ${this.folder}/eden.mjs:*)`,
      `Write(${this.folder}/.claude/**)`, `Edit(${this.folder}/.claude/**)`, 'Write(./.claude/**)', 'Edit(./.claude/**)'];
    this.turnN = 0; this.chain = Promise.resolve(); this.listener = null; this.waking = false; this.stopped = false;
    this.lastListenId = null; this.wakesSinceRequest = 0; this.cumulative = null; this.listenFailures = 0;
    // H-g (#371): an adapter with authStatus (Claude) is checked before each turn, once more after authRetryMs on a failure.
    this.authCheck = undefined; this.authRetryMs = 5000; this.infraFile = infraFile; // authCheck undefined → the adapter's authStatus, read at each turn
    // #1098: live model turns reserve their worst case from the run's world budget before the call (scripted seats spend nothing)
    this.budget = LIVE_ADAPTERS.has(seat.adapter ?? 'claude-headless') ? budget : null; this.budgetRefused = null;
    this.info = readJson(join(dir, 'seat.json'), null) ?? { id: seat.id, kind, adapter: seat.adapter ?? 'claude-headless', model: seat.model ?? null, effort: seat.effort ?? null,
      soulName: seat.soulName ?? null, worldBase, folder: this.folder, createdAt: now().t, sessionId: null, soulId: null, ownerIdentity: null, assisted: false,
      wake: (seat.adapter ?? 'claude-headless') === 'codex-headless' ? seat.wake === true : seat.wake !== false };
  }
  save() { writeJson(join(this.dir, 'seat.json'), this.info); }
  /** An owner's setting the seat declares for its Souls home: `briefBytes` (0 = no pre-turn brief; #1226's baseline arm).
   *  Written once the mind has made the home, and checked again on each turn and restart; nothing else in config.json moves. */
  ownerSettings() {
    if (this.seat.briefBytes == null) return null;
    const f = join(this.folder, '.souls', 'config.json'), c = readJson(f, null);
    if (!c) return null;
    if (c.briefBytes !== this.seat.briefBytes) { const tmp = `${f}.${process.pid}.tmp`; writeFileSync(tmp, JSON.stringify({ ...c, briefBytes: this.seat.briefBytes }, null, 1) + '\n', { mode: 0o600 }); renameSync(tmp, f); }
    if (this.info.briefBytes !== this.seat.briefBytes) { this.info.briefBytes = this.seat.briefBytes; this.save(); }
    return this.seat.briefBytes;
  }
  /** A new start for this Soul's owner: its resident client restarts, and the next turn opens a new chat. What the last chat
   *  left unread goes with it, or a replay would stand in for memory. A seat with `home` moves into a Souls home first. */
  async restart() {
    await this.chain;   // a turn in flight would write its session back
    const cli = async (...args) => {
      const r = await run('node', [this.cli.file, ...args], { cwd: this.folder, maxWallMs: 20000 });
      if (r.code !== 0) throw new Error(`seat ${this.seat.id}: ${args.join(' ')} exited ${r.code}: ${r.stderr.slice(0, 300)}`);
      return JSON.parse(r.stdout);
    };
    const listening = !!this.listener;
    this.stopListen();
    try {
      if ((await cli('serve', '--status')).serving) await cli('pending');
      await cli('serve', '--stop');
      let up = true;
      for (let i = 0; i < 100 && up; i++) { up = (await cli('serve', '--status')).serving; if (up) await sleep(100); }   // a stopping serve still answers
      if (up) throw new Error(`seat ${this.seat.id}: serve did not stop`);
      if (this.seat.home && existsSync(join(this.folder, '.eden-agent.json'))) { await cli('import'); if (this.seat.record !== false) this.info.recordOn = recordOn(this.folder); }
      this.ownerSettings();
      if (!(await cli('serve')).serving) throw new Error(`seat ${this.seat.id}: serve did not come back`);
      this.info.sessionId = null; this.save();
    } finally { if (listening) this.startListen(); }
  }
  get sessionId() { return this.info.sessionId; }
  /** Number of completed turns (as recorded in turns.jsonl, so it survives a harness restart). */
  turnCount() { return readJsonl(join(this.dir, 'turns.jsonl')).length; }
  /** Markdown of chat-as-rendered.md for the turns after turnIndex (0 → everything). */
  renderedChatSince(turnIndex = 0) {
    const f = join(this.dir, 'chat-as-rendered.md'); if (!existsSync(f)) return '';
    return splitRendered(readFileSync(f, 'utf8')).filter((b) => b.turn > turnIndex).map((b) => b.text).join('');
  }

  /** Run the seat's own CLI in its folder (read-only commands only: status). Never logs credentials: these print none. */
  async cliJson(args, maxWallMs = 20000) {
    const file = existsSync(join(this.folder, this.cli.file)) ? this.cli.file : null;
    if (!file) return { ok: false, reason: `no ${this.cli.file} in folder` };
    const r = await run('node', [file, ...args], { cwd: this.folder, maxWallMs });
    return { file, ...(this.cli.parseStatus ?? parseJsonStatus)(r.stdout, r.code, r.stderr) };
  }
  status() { return this.cliJson(this.cli.status); }

  // Measurement setup uses one frozen transport in both arms; the model still receives its world's served CLI.
  async fixtureCliJson(args, maxWallMs = 20000) {
    const file = fileURLToPath(new URL('../../../tools/world-launcher/soul/eden.mjs', import.meta.url));
    const r = await run('node', [file, ...args], { cwd: this.folder, maxWallMs });
    return { file, ...parseJsonStatus(r.stdout, r.code) };
  }

  /** One agent turn through the adapter; serialized; writes turns/transcript/cost/chat files.
   *  onStart({turn, reason, startedAt, startMono}) is called when this turn actually starts (after any running turn). */
  chat(text, { reason = 'chat', onStart = null } = {}) {
    if (reason === 'chat') this.noteRequest();
    const p = this.chain.then(() => this._turn(text, reason, onStart));
    this.chain = p.catch(() => {});
    return p;
  }
  noteRequest() { this.wakesSinceRequest = 0; }

  async _turn(text, reason, onStart = null) {
    if (this.stopped && reason !== 'final') throw new Error('seat stopped');
    const check = this.authCheck !== undefined ? this.authCheck : this.adapter.authStatus;
    if (check) {
      let a = await check();
      if (!a?.ok) { await sleep(this.authRetryMs); a = await check(); }
      if (!a?.ok) {
        // Signed out twice: no model call. The turn is recorded as an infrastructure failure, never as the agent's.
        const n = ++this.turnN, t = now();
        const rec = { turn: n, reason, startedAt: t.t, endedAt: t.t, startMono: t.mono, endMono: t.mono, wallMs: 0, usage: null, finalText: null, toolCalls: [], exit: null, timedOut: false, endedAfterResult: null, authFailed: true, authExit: a?.exit ?? null };
        appendJsonl(join(this.dir, 'turns.jsonl'), rec);
        if (this.infraFile) appendJsonl(this.infraFile, { t: t.t, check: 'H-g', seat: this.seat.id, turn: n, reason: 'claude auth status failed twice before the turn; no model call', authExit: a?.exit ?? null });
        if (this.waking && !this.stopped) this.startListen(); // as a turn's end does: a skipped wake turn must not leave the seat deaf
        return rec;
      }
    }
    // Fidelity: Claude Code keeps a background `listen` alive across turns, so the harness one keeps running during a turn.
    // The agent's own `listen` supersedes it (the old one prints `listen: superseded` and exits); ours restarts at turn end.
    this.inTurn = true;
    const n = ++this.turnN, started = now();
    try { onStart?.({ turn: n, reason, startedAt: started.t, startMono: started.mono }); } catch { /* observer hook is best effort */ }
    // #1098: a live seat with no cost report can't be held to the world budget, so under one it is refused; #2381: one that
    // reports tokens (Codex) is priced from them
    const tokenPrice = TOKEN_PRICED[this.info.adapter] ?? null;
    const noCost = this.budget && this.info.adapter !== 'claude-headless' && !tokenPrice ? { ok: false, reason: `world budget: ${this.info.adapter} reports no turn cost, so it can't run under a world budget` } : null;
    const ctxBefore = this.info.sessionContextTokens ?? null;   // the session's context at its last call (null: no call yet)
    if (this.info.refusal) {   // #8238: a seat its own safety check or permissions refused has ended: nothing is typed to it again
      const ended = now(); this.inTurn = false;
      const rec = { turn: n, reason, startedAt: started.t, endedAt: ended.t, startMono: started.mono, endMono: ended.mono, wallMs: 0, usage: null, finalText: null, toolCalls: [], exit: null, timedOut: false, endedAfterResult: null, refused: 'seat-refusal', refusal: this.info.refusal };
      appendJsonl(join(this.dir, 'turns.jsonl'), rec);
      return rec;
    }
    if (this.info.seatCheck && !this.info.seatCheck.ok) {   // #1687: a seat that failed its first-call check takes no further live turn
      const ended = now(); this.inTurn = false;
      const rec = { turn: n, reason, startedAt: started.t, endedAt: ended.t, startMono: started.mono, endMono: ended.mono, wallMs: 0, usage: null, finalText: null, toolCalls: [], exit: null, timedOut: false, endedAfterResult: null, refused: 'seat-check', seatCheck: this.info.seatCheck };
      appendJsonl(join(this.dir, 'turns.jsonl'), rec);
      return rec;
    }
    const hold = noCost ?? (this.budget ? await this.budget.reserve(this.seat.id, { contextTokens: ctxBefore }) : null);
    if (hold && !hold.ok) {   // #1098: refused before any provider call; recorded as a turn with no model use
      const ended = now(); this.budgetRefused = hold.reason; this.inTurn = false;
      const rec = { turn: n, reason, startedAt: started.t, endedAt: ended.t, startMono: started.mono, endMono: ended.mono, wallMs: 0, usage: null, finalText: null, toolCalls: [], exit: null, timedOut: false, endedAfterResult: null, refused: 'world-budget', refusedReason: hold.reason };
      appendJsonl(join(this.dir, 'turns.jsonl'), rec);
      if (this.waking && !this.stopped) this.startListen();
      return rec;
    }
    this.ownerSettings();
    const first = !this.info.sessionId;
    if (first && this.info.adapter === 'claude-headless') { this.info.sessionId = randomUUID(); this.save(); }
    let r;
    try {
      r = await this.adapter.turn({ cwd: this.folder, sessionId: this.info.sessionId, resume: !first, model: this.info.model ?? undefined, effort: this.info.effort,
        text, allowedTools: this.allowedTools, maxWallSec: this.rails.maxTurnWallSec, prevCumulative: this.cumulative, script: this.seat.script, diagnostics: this.seat.diagnostics,
        ...(hold ? { maxBudgetUsd: hold.capUsd, maxOutputTokens: this.budget.maxOutputTokens } : {}) });
    } catch (e) { if (hold) this.budget.settle(hold, null); throw e; }
    const ended = now();
    // #1098: `claude -p --resume` reports total_cost_usd for the whole session so far, so this turn's cost is the difference
    // from the session's last total (a crashed turn can report zero: then its cost is unknown and the whole reservation counts).
    // A turn killed at its wall limit writes no final result, and its stream can carry an early result line repeating the last
    // total, which would read as a known $0. Its cost is unknown too. The CLI's next total for the same session holds every call
    // the killed turn completed, token for token (two live kills on #1098), so the reservation stands until then and is taken back
    // when that total arrives. The total leaves out a call in flight at the kill, which the provider may still bill, so the release
    // keeps the priced last call. The limit: an in-flight call that cost more than that reads low by the difference, at most one
    // observation plus one output ($0.073 at the defaults). A kill on a seat's last turn, or a new session, stays counted.
    const sessionCost = this.info.adapter === 'claude-headless' ? r.usage?.costUsd ?? null : null;
    let turnCost = r.usage?.costUsd ?? (tokenPrice && r.usage ? tokensUsd(r.usage, tokenPrice) : null);
    if (r.timedOut) turnCost = null;
    else if (sessionCost != null) {
      const sid = r.sessionId ?? this.info.sessionId, prev = this.info.sessionCostUsd?.[sid] ?? 0;
      turnCost = sessionCost >= prev ? sessionCost - prev : null;
      this.info.sessionCostUsd = { ...(this.info.sessionCostUsd ?? {}), [sid]: Math.max(prev, sessionCost) };
    }
    if (hold) {
      const calls = [], seen = new Set();
      for (const e of r.stream ?? []) {
        if (e?.type !== 'assistant') continue;
        const u = e.message?.usage ?? {}, key = e.message?.id ?? JSON.stringify(u); if (seen.has(key)) continue; seen.add(key);
        calls.push({ ctx: (u.input_tokens ?? 0) + (u.cache_read_input_tokens ?? 0) + (u.cache_creation_input_tokens ?? 0), out: u.output_tokens ?? 0, usd: callUsd(u) });
      }
      this.budget.settle(hold, turnCost);
      const sid = r.sessionId ?? this.info.sessionId, killed = this.info.unknownCost?.[sid] ?? null;
      if (turnCost == null) {   // no call shown: the kill landed in the turn's first call, so keep what one call at this context can cost
        const keepUsd = calls.at(-1)?.usd ?? hold.usd - hold.capUsd;
        this.info.unknownCost = { ...(this.info.unknownCost ?? {}), [sid]: { usd: (killed?.usd ?? 0) + hold.usd, keepUsd: (killed?.keepUsd ?? 0) + keepUsd } }; this.save();
      } else if (killed && sessionCost != null) {
        this.budget.release(this.seat.id, killed.usd - killed.keepUsd, 'the session total now holds the turns whose cost was unknown', { keptUsd: killed.keepUsd });
        const { [sid]: _, ...rest } = this.info.unknownCost; this.info.unknownCost = rest; this.save();
      }
      const drift = priceDriftOf((r.stream ?? []).filter((e) => e?.type === 'result').at(-1)?.modelUsage);
      if (drift) this.budget.priceDrift(this.seat.id, drift);
      // the reservation assumed: no output past maxOutputTokens in a call; context growing by at most one observation plus one
      // output between calls (from the session's last context, or from maxContextTokens on the first call); and the turn
      // costing no more than it reserved. Anything past that ends the world's turns.
      const step = this.budget.maxObservationTokens + this.budget.maxOutputTokens;
      let prev = ctxBefore, broke = null;
      for (const c of calls) {
        if (c.out > this.budget.maxOutputTokens) broke = `output ${c.out} tokens in one call`;
        else if (prev == null && c.ctx > this.budget.maxContextTokens) broke = `first-call context ${c.ctx} tokens`;
        else if (prev != null && c.ctx > prev + step) broke = `context grew ${c.ctx - prev} tokens between calls`;
        if (broke) break; prev = c.ctx + c.out;
      }
      if (!broke && turnCost != null && turnCost > hold.usd + (killed?.usd ?? 0)) broke = `turn cost $${turnCost} past its reservation $${hold.usd}`;
      if (broke) this.budget.exceeded(this.seat.id, broke);
      const last = calls.at(-1); if (last) { this.info.sessionContextTokens = last.ctx + last.out; this.save(); }
    }
    if (r.cumulative) this.cumulative = r.cumulative;
    if (r.sessionId && r.sessionId !== this.info.sessionId) { this.info.sessionId = r.sessionId; }
    if (this.info.effortApplied === undefined && r.effortApplied !== null) this.info.effortApplied = r.effortApplied;
    if (r.seatCheck) this.info.seatCheck = r.seatCheck;   // #1687: a new session's first-call context, and whether it passed
    if (r.refused) { this.info.refusal = r.refused; this.waking = false; }   // #8238: the seat ends here
    this.save();
    for (const e of r.stream) appendJsonl(join(this.dir, 'transcript.jsonl'), { turn: n, ...e });
    const rec = { turn: n, reason, startedAt: started.t, endedAt: ended.t, startMono: started.mono, endMono: ended.mono, wallMs: r.wallMs, usage: r.usage ? { ...r.usage, costUsd: turnCost, ...(sessionCost != null ? { sessionCostUsd: sessionCost } : {}) } : r.usage, finalText: r.finalText,
      toolCalls: r.toolCalls.map((c) => ({ cmd: c.cmd ?? c.name, ms: c.ms, isError: c.isError })), exit: r.exit, timedOut: r.timedOut, endedAfterResult: r.endedAfterResult ?? null, ...(r.seatCheck ? { seatCheck: r.seatCheck } : {}),
      ...(r.refused ? { refused: 'seat-refusal', refusal: r.refused } : {}) };
    appendJsonl(join(this.dir, 'turns.jsonl'), rec);
    const u = r.usage ?? {};
    appendJsonl(join(this.dir, 'cost.jsonl'), { t: ended.t, mono: ended.mono, turn: n, inputTokens: u.inputTokens ?? null, cachedTokens: u.cachedTokens ?? null,
      cacheCreationTokens: u.cacheCreationTokens ?? null, outputTokens: u.outputTokens ?? null, ...(turnCost != null ? { costUsd: turnCost } : {}), ...(sessionCost != null ? { sessionCostUsd: sessionCost } : {}),
      ...(hold ? { reservedUsd: hold.usd } : {}) });
    writeFileSync(join(this.dir, 'chat-as-rendered.md'), `\n<!-- turn ${n} (${reason}) ${started.t} -->\n\n${this.adapter.renderChat(r.stream)}`, { flag: 'a' });
    this.inTurn = false;
    if (this.waking && !this.stopped) this.startListen();
    return rec;
  }

  /** Onboarding turn (§6) + poll `status` for paired, up to timeoutSec from the turn's start. Never pairs on the agent's behalf
   *  unless assist is set (harness debugging only, recorded as assisted:true). */
  async onboard({ text, timeoutSec = 180, assist = false, maxWallSec = null } = {}) {
    const name = this.info.soulName ?? this.seat.id;
    text ??= onboardingText(this.base, name);
    const t0 = Date.now();
    if (assist) await this.assistPair(name);
    // Onboarding is one long turn (fetch, register, create, approval wait); it gets its own wall cap.
    const savedCap = this.rails.maxTurnWallSec;
    if (maxWallSec) this.rails.maxTurnWallSec = Math.max(savedCap ?? 0, maxWallSec);
    // The onboarding turn may end unpaired with time left (seen 2026-10-25: a seat found a seeded `.eden-agent.json`,
    // read "reuse that Soul", saw paired: false and stopped). Then it gets a nudge that quotes the status and asks it to
    // finish, up to two more turns inside the same timeout. Each nudge is a recorded turn (reason onboard-nudge).
    let paired = null, pairedMs = null, last = null, turn = null, attempts = 0;
    const nudge = () => `Onboarding is not finished. Run one command per call from this folder with relative paths (\`node eden.mjs …\`), no cd and no && chains. \`node eden.mjs status\` shows ${JSON.stringify(last ?? {}).slice(0, 300)}. Run the \`next\` command it prints (register, then create the Soul "${name}"), keep going until status shows paired: true, then start listening as the instructions say. Do not stop to ask me anything.`;
    while (!paired && attempts < 3 && (attempts === 0 || Date.now() - t0 < timeoutSec * 1000)) {
      attempts += 1;
      let ended = false;
      const turnP = this.chat(attempts === 1 ? text : nudge(), { reason: attempts === 1 ? 'onboard' : 'onboard-nudge' }).catch((e) => ({ error: String(e) })).finally(() => { ended = true; });
      while (Date.now() - t0 < timeoutSec * 1000) {
        const s = await this.status(); last = s.data ?? s.reason;
        if (s.ok && s.data?.paired && (this.kind === 'god' || s.data?.soul?.id)) { paired = s.data; pairedMs = Date.now() - t0; break; }
        if (ended) break;
        await sleep(3000);
      }
      turn = await turnP;
      if (!paired) { const s = await this.status(); last = s.data ?? s.reason; if (s.ok && s.data?.paired && (this.kind === 'god' || s.data?.soul?.id)) { paired = s.data; pairedMs = Date.now() - t0; } }
    }
    this.rails.maxTurnWallSec = savedCap;
    this.info.onboard = { ok: !!paired, pairedWithinSec: paired ? Math.round(pairedMs / 1000) : null, timeoutSec, onboardTurnWallMs: turn?.wallMs ?? null, attempts,
      cliFile: paired && existsSync(join(this.folder, this.cli.file)) ? this.cli.file : null, lastStatus: paired ? null : last };
    if (paired && paired.soul) { this.info.soulId = paired.soul.id; this.info.soulName = paired.soul.name ?? name; }
    this.save(); if (paired) this.ownerSettings();
    return { ok: !!paired, soulId: this.info.soulId, soulName: this.info.soulName, turn, status: paired ?? last };
  }

  /** --assist-onboard: fetch eden.mjs and run register+create in the folder (outputs discarded unread except exit codes). */
  async assistPair(name) {
    this.info.assisted = true; this.save();
    const r0 = await run('curl', ['-fsSo', 'eden.mjs', `${this.base}/eden.mjs`], { cwd: this.folder, maxWallMs: 20000 });
    const r1 = await run('node', ['eden.mjs', 'register', this.base], { cwd: this.folder, maxWallMs: 30000 });
    const r2 = await run('node', ['eden.mjs', 'create', name], { cwd: this.folder, maxWallMs: 60000 });
    this.info.assistExit = { fetch: r0.code, register: r1.code, create: r2.code }; this.save();
  }

  /** Keep `listen [--after <lastId>]` running between turns; a listen that exits with messages becomes a wake turn. */
  wakeLoop() { if (!this.info.wake) return false; this.waking = true; this.startListen(); return true; }
  startListen() {
    if (this.listener || this.stopped || !this.waking) return;
    const args = [this.cli.file, ...this.cli.listen(this.lastListenId)];
    const cmdLine = `node ${args.join(' ')}`;
    const startedAt = now();
    // Soul Runs diagnostics (#752): a traced seat's harness listen carries the same passive preload as its commands, so
    // the trace sees each owner message's delivery. Untraced seats get no extra argument or environment.
    const tr = this.seat.diagnostics?.trace;
    const h = start('node', tr ? ['--import', tr.tap, ...args] : args, { cwd: this.folder, env: tr ? { SOUL_TRACE_FILE: tr.file, SOUL_TRACE_RUN: tr.run, SOUL_TRACE_SEAT: tr.seat } : undefined, onExit: ({ code, signal, stdout, stderr }) => {
      const killed = h.killedByUs; if (this.listener === h) this.listener = null;
      const msgs = listenMessages(stdout), planWoke = !msgs.length && !!this.rails.planWakes && planWake(stdout);   // #2498: as an owner's scheduler would
      appendJsonl(join(this.dir, 'listen.jsonl'), { ...now(), startMono: startedAt.mono, cmd: cmdLine, code, signal, killedByUs: !!killed, messages: msgs.map((m) => m.id), stdout: killed ? undefined : stdout, stderr: stderr.slice(-500) || undefined });
      if (killed || this.stopped) return;
      if (/superseded/i.test(stdout)) { this.supersededAt = Date.now(); if (!this.inTurn) setTimeout(() => this.startListen(), 2000); return; }
      if (msgs.length || planWoke) {
        this.listenFailures = 0; if (msgs.length) this.lastListenId = msgs.at(-1).id;
        if (++this.wakesSinceRequest > this.rails.maxTurnsPerRequest) { this.info.wakeCapped = (this.info.wakeCapped ?? 0) + 1; this.save(); return; }
        this.chat(wakeText(cmdLine, stdout), { reason: 'wake' }).catch(() => {});
      } else {
        // Exited without messages (god listen timeout, or an error): restart, backing off on errors.
        const delay = code === 0 ? 200 : Math.min(30000, 1000 * 2 ** this.listenFailures++);
        setTimeout(() => this.startListen(), delay);
      }
    } });
    this.listener = h;
  }
  stopListen() { const h = this.listener; if (h) { h.killedByUs = true; this.listener = null; h.kill(); } }
  /** Ends listen, no more turns (waits for an in-flight turn). */
  async stop() { this.stopped = true; this.waking = false; this.stopListen(); await this.chain; }
  /** Kept worlds only: retire the Soul as its owner. */
  async retire() {
    if (!this.info.soulId || !this.info.ownerIdentity) return { ok: false };
    const r = await fetch(`${this.base}/v1/souls/${encodeURIComponent(this.info.soulId)}`, { method: 'DELETE', headers: { 'x-soul-client': 'arena/1', authorization: `Bearer dev:${this.info.ownerIdentity}` } });
    return { ok: r.ok, status: r.status };
  }
}

/** createSeat({runDir, seat, worldBase, rails}) → Seat: an empty folder holding only the identity seed. */
export function createSeat({ runDir, seat, worldBase, rails }) {
  const dir = join(runDir, 'seats', seat.id);
  const budget = worldBudgetFor(runDir, { capUsd: rails?.worldBudgetUsd, turnCapUsd: rails?.turnBudgetUsd, file: rails?.worldBudgetFile ?? null });   // one per world
  const s = new Seat({ dir, seat, worldBase, rails, budget, infraFile: join(runDir, 'infrastructure-invalid.jsonl') });
  mkdirSync(s.folder, { recursive: true });
  if (!s.info.ownerIdentity) {
    if (readdirSync(s.folder).length) throw new Error(`seat folder not empty: ${s.folder}`);
    const identity = newIdentity();
    writeFileSync(join(s.folder, '.eden-agent.json'), JSON.stringify({ identity }) + '\n', { mode: 0o600 });
    s.info.ownerIdentity = identity;
    // #1774: the client's full session record (#1773), on before the seat's first command; seat.record false turns it off
    if (seat.record !== false) s.info.recordOn = recordOn(s.folder);
  }
  s.save();
  return s;
}
