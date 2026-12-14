// Claude Code headless seat turns (`claude -p … --output-format stream-json --verbose`) and the terminal-like chat render.
// DESIGN §4.1. One session per seat: first turn --session-id, then --resume.
import { run, start } from '../../lib/proc.mjs';
import { endSeat, refusalOf, seatEnded } from '../../../lib/seat-refusal.mjs';
import { assertNewcomer } from '../../../lib/seat-home.mjs';
import { signInFrom } from '../../../first-day/agent.mjs';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

// The ordinary shell verbs a human would approve for their own agent in its own folder; a compound command is allowed
// only when every part is (so echo/mkdir/cp/chmod/head/tail/grep/wc/date/sleep/true/mv/touch/rm-free list matters).
export const DEFAULT_ALLOWED = ['Bash(node eden.mjs:*)', 'Bash(node eden-god.mjs:*)', 'Bash(node --version)', 'Bash(curl:*)', 'Bash(ls:*)', 'Bash(cat:*)', 'Bash(mkdir:*)',
  'Bash(pwd:*)', 'Bash(test:*)', 'Bash(cp:*)', 'Bash(mv:*)', 'Bash(touch:*)', 'Bash(chmod:*)', 'Bash(echo:*)', 'Bash(head:*)', 'Bash(tail:*)', 'Bash(grep:*)', 'Bash(wc:*)', 'Bash(date:*)', 'Bash(sleep:*)', 'Bash(true)', 'Bash(cd:*)',
  'Read(./**)', 'Write(./**)', 'Edit(./**)'];

let effortSupport = null;
/** Whether the installed CLI accepts --effort (checked once from `claude --help`). */
export async function supportsEffort() {
  if (effortSupport !== null) return effortSupport;
  const r = await run('claude', ['--help'], { maxWallMs: 20000 });
  effortSupport = /--effort\b/.test(r.stdout + r.stderr);
  return effortSupport;
}

export function buildArgs({ sessionId, resume, model, effort, text, allowedTools = DEFAULT_ALLOWED, effortOk = false, maxBudgetUsd = null }) {
  const args = ['-p', text, '--model', model, resume ? '--resume' : '--session-id', sessionId, '--setting-sources', 'project', '--strict-mcp-config',
    '--mcp-config', '{"mcpServers":{}}', '--output-format', 'stream-json', '--verbose'];
  if (effort && effortOk) args.push('--effort', effort);
  // #1098: the CLI stops a turn once its own spend (since this call started, not the resumed session's total) passes this
  if (maxBudgetUsd != null) args.push('--max-budget-usd', String(maxBudgetUsd));
  if (allowedTools.length) args.push('--allowedTools', ...allowedTools);
  return args;
}

/** A turn's closing result event (a resumed session can emit an early empty one: num_turns 0, stop_reason null). */
export const isFinalResult = (e) => e?.type === 'result' && (e.stop_reason != null || (e.num_turns ?? 0) > 0 || e.subtype !== 'success');

export function parseLine(line) { if (!line.trim()) return null; try { return JSON.parse(line); } catch { return { type: 'unparsed', raw: line.slice(0, 2000) }; } }

/** From a turn's stream: {usage:{inputTokens, cachedTokens, cacheCreationTokens, outputTokens, costUsd}, finalText, sessionId, toolCalls}.
 *  costUsd is the result's total_cost_usd: on a resumed session that is the session's total so far, not this turn's (#1098). */
export function summarize(stream) {
  const result = stream.findLast((e) => e?.type === 'result') ?? null;
  const u = result?.usage ?? {};
  const usage = result ? { inputTokens: u.input_tokens ?? 0, cachedTokens: u.cache_read_input_tokens ?? 0, cacheCreationTokens: u.cache_creation_input_tokens ?? 0,
    outputTokens: u.output_tokens ?? 0, costUsd: result.total_cost_usd ?? null } : null;
  const lastText = stream.filter((e) => e?.type === 'assistant').flatMap((e) => e.message?.content ?? []).filter((c) => c.type === 'text').at(-1)?.text ?? null;
  const sessionId = result?.session_id ?? stream.find((e) => e?.session_id)?.session_id ?? null;
  return { usage, finalText: result?.result ?? lastText, sessionId, toolCalls: toolCalls(stream), resultSubtype: result?.subtype ?? null, isError: result?.is_error ?? null };
}

/** [{id, name, cmd, input, result, isError, ms}] pairing tool_use with tool_result; ms from harness receive stamps (_rx) when present. */
export function toolCalls(stream) {
  const calls = new Map();
  for (const e of stream) {
    if (e?.type === 'assistant') for (const c of e.message?.content ?? []) if (c.type === 'tool_use') calls.set(c.id, { id: c.id, name: c.name, cmd: c.input?.command ?? c.input?.file_path ?? null, input: c.input, result: null, isError: null, ms: null, _t0: e._rx ?? null });
    if (e?.type === 'user') for (const c of e.message?.content ?? []) if (c.type === 'tool_result' && calls.has(c.tool_use_id)) {
      const k = calls.get(c.tool_use_id); k.result = resultText(c.content); k.isError = !!c.is_error; if (k._t0 != null && e._rx != null) k.ms = e._rx - k._t0;
    }
  }
  return [...calls.values()].map(({ _t0, ...k }) => k);
}
const resultText = (content) => typeof content === 'string' ? content : Array.isArray(content) ? content.map((c) => c.text ?? '').join('\n') : String(content ?? '');

const toolLabel = (c) => {
  const i = c.input ?? {};
  const arg = i.command ?? i.file_path ?? i.pattern ?? i.url ?? i.description ?? '';
  return `${c.name}(${String(arg).replace(/\s+/g, ' ').slice(0, 160)})`;
};
const firstLine = (s) => { const l = String(s ?? '').split('\n').find((x) => x.trim()) ?? ''; return l.length > 160 ? l.slice(0, 157) + '…' : l; };

/** renderChat(streamEvents) → markdown, as a terminal shows it. A `{type:"harness_user", text}` event marks what the human typed. */
export function renderChat(stream) {
  const out = [], results = new Map();
  for (const e of stream) if (e?.type === 'user') for (const c of e.message?.content ?? []) if (c.type === 'tool_result') results.set(c.tool_use_id, c);
  for (const e of stream) {
    if (e?.type === 'harness_user') out.push(`> ${String(e.text).split('\n').join('\n> ')}`);
    else if (e?.type === 'assistant') for (const c of e.message?.content ?? []) {
      if (c.type === 'text' && c.text.trim()) out.push(`⏺ ${c.text.trim()}`);
      else if (c.type === 'tool_use') { const r = results.get(c.id); out.push(`⏺ ${toolLabel(c)}\n  ⎿  ${r ? (r.is_error ? 'Error: ' : '') + firstLine(resultText(r.content)) : '(no result)'}`); }
    }
    else if (e?.type === 'result' && e.subtype !== 'success') out.push(`⏺ [turn ended: ${e.subtype}]`);
    else if (e?.type === 'harness_timeout') out.push(`⏺ [turn killed after ${e.maxWallSec}s]`);
    else if (e?.type === 'harness_refused') out.push(`⏺ [seat ended: refused by its ${e.by === 'safety' ? 'safety check' : 'permissions'}; nothing typed back]`);
  }
  return out.join('\n\n') + '\n';
}

// #1687: a seat starts from these variables only. Anything else in the launcher's environment (an agent session's
// CLAUDE_CODE_* host variables, ANTHROPIC_BASE_URL, ...) can turn on tools or context the seat would not have on the
// playtest machine: on #1098 it added 3 tools and ~14k tokens to every first call. More names: PLAYTEST_SEAT_ENV_PASS.
export const SEAT_ENV_KEEP = ['HOME', 'PATH', 'USER', 'LOGNAME', 'LANG', 'LC_ALL', 'TERM', 'SHELL', 'TMPDIR', 'CLAUDE_CONFIG_DIR', 'ANTHROPIC_API_KEY', 'CLAUDE_CODE_OAUTH_TOKEN'];
/** seatEnv(src) → the seat's environment: SEAT_ENV_KEEP plus the names in src.PLAYTEST_SEAT_ENV_PASS (comma or space separated). */
export function seatEnv(src = process.env) {
  const pass = String(src.PLAYTEST_SEAT_ENV_PASS ?? '').split(/[\s,]+/).filter(Boolean);
  return Object.fromEntries([...SEAT_ENV_KEEP, ...pass].filter((k) => src[k] != null).map((k) => [k, src[k]]));
}
/** A seat's own HOME for its session (#8238): a folder of its own, its `~/.claude` empty at the start, so nothing of the
 *  tester's Claude Code settings, sandbox or rules reaches the seat; on macOS it links the tester's login keychain for the
 *  sign-in (first-day's `signInFrom`). Named by the session, so a resumed turn (even from a new process) finds the
 *  session's transcript where its first turn left it. → the folder */
export function seatHomeFor(sessionId, base = tmpdir()) {
  const home = join(base, `souls-seat-${createHash('sha256').update(String(sessionId)).digest('hex').slice(0, 16)}`);
  if (!existsSync(home)) { mkdirSync(home, { recursive: true, mode: 0o700 }); signInFrom(home); }
  return home;
}

/** The first-call context limit for a new session (PLAYTEST_SEAT_CTX_MAX, tokens; 0 turns the check off). #1098 CTRL: 17.4k. */
export const seatCtxMax = (src = process.env) => { const v = Number(src.PLAYTEST_SEAT_CTX_MAX ?? 20000); return Number.isFinite(v) && v >= 0 ? v : 20000; };
const callCtx = (u) => (u?.input_tokens ?? 0) + (u?.cache_read_input_tokens ?? 0) + (u?.cache_creation_input_tokens ?? 0);

/** turn({cwd, sessionId, resume, model, effort, text, allowedTools, maxWallSec}) → {stream, usage, finalText, sessionId, exit, wallMs, timedOut, toolCalls, effortApplied, refused}
 *  A refusal by the seat's safety check or permissions (#8238) ends the process at once and the session for good: a
 *  later turn of that session sends nothing (`refused`, `sent: false`); the runner ends the seat. */
export async function turn({ cwd, sessionId, resume = false, model = 'haiku', effort = null, text, allowedTools = DEFAULT_ALLOWED, maxWallSec = 240, resultGraceMs = 3000, maxBudgetUsd = null, maxOutputTokens = null, ctxMax = seatCtxMax(), home = null }) {
  const ended = seatEnded(sessionId);
  if (ended) return { stream: [], usage: null, finalText: null, sessionId, exit: null, rawExit: null, wallMs: 0, timedOut: false, endedAfterResult: false, toolCalls: [], effortApplied: null, seatCheck: null, refused: ended, sent: false };
  const effortOk = effort ? await supportsEffort() : false;
  const args = buildArgs({ sessionId, resume, model, effort, text, allowedTools, effortOk, maxBudgetUsd });
  // CLAUDE_CODE_DISABLE_CLAUDE_MDS: a seat must not load the user's or a parent folder's CLAUDE.md (--setting-sources does not stop it).
  // #8238: the seat's own HOME and `~/.claude`, never the tester's (CLAUDE_CONFIG_DIR is dropped, whatever set it)
  const env = { ...seatEnv(), HOME: home ?? seatHomeFor(sessionId), CLAUDE_CODE_DISABLE_CLAUDE_MDS: '1' };
  delete env.CLAUDE_CONFIG_DIR;
  assertNewcomer(env);
  if (maxOutputTokens != null) env.CLAUDE_CODE_MAX_OUTPUT_TOKENS = String(maxOutputTokens);   // #1098: bounds the one call that can land past the turn's cap
  const stream = [{ type: 'harness_user', text, _rx: Date.now() }];
  // `claude -p` does not exit while the agent's own background Bash tasks (its `listen`) run: the turn is over at the final
  // result event, so after a short grace the harness ends the process group (the wake loop's listen takes over).
  let grace = null, endedAfterResult = false, seatCheck = null, refused = null;
  const calls = new Map();
  const h = startTurn('claude', args, { cwd, env, maxWallSec, onLine: (l) => {
    if (refused) return;
    const e = parseLine(l); if (!e) return; e._rx = Date.now(); stream.push(e);
    // a refusal of the seat's: the seat ends here, whatever the agent would do next
    if ((refused = refusalOf(e, calls))) { stream.push({ type: 'harness_refused', ...refused, _rx: Date.now() }); clearTimeout(grace); h.kill(); return; }
    // #1687 seat check: a new session's first call shows the seat's fixed context; above the limit the turn ends here.
    if (!resume && !seatCheck && e.type === 'assistant' && e.message?.usage) {
      const firstCallTokens = callCtx(e.message.usage);
      seatCheck = { ok: !(ctxMax > 0 && firstCallTokens > ctxMax), firstCallTokens, max: ctxMax };
      if (!seatCheck.ok) { stream.push({ type: 'harness_seat_check', ...seatCheck, _rx: Date.now() }); h.kill(); return; }
    }
    if (grace && e.type === 'assistant') { clearTimeout(grace); grace = null; }
    if (isFinalResult(e)) { clearTimeout(grace); grace = setTimeout(() => { endedAfterResult = true; h.kill(); }, resultGraceMs); }
  } });
  const r = await h.done; clearTimeout(grace);
  const timedOut = r.timedOut && !endedAfterResult;
  if (timedOut) stream.push({ type: 'harness_timeout', maxWallSec, _rx: Date.now() });
  if (endedAfterResult) stream.push({ type: 'harness_end', reason: 'final result; background tasks ended', _rx: Date.now() });
  if (r.code !== 0 && r.stderr && !endedAfterResult) stream.push({ type: 'harness_stderr', text: r.stderr.slice(-2000), _rx: Date.now() });
  const s = summarize(stream);
  if (refused) endSeat(s.sessionId ?? sessionId, refused);
  return { refused, sent: true, stream, usage: s.usage, finalText: s.finalText, sessionId: s.sessionId ?? sessionId, exit: endedAfterResult ? 0 : r.code, rawExit: r.code, wallMs: r.wallMs, timedOut, endedAfterResult,
    toolCalls: s.toolCalls, effortApplied: effort ? effortOk : null, seatCheck };
}

/** proc.run with an external kill handle: {done: Promise<{code, signal, stdout, stderr, wallMs, timedOut}>, kill()}. */
function startTurn(cmd, args, { cwd, env, maxWallSec, onLine }) {
  let killFn = () => {};
  const t0 = Date.now(); let timedOut = false;
  const done = new Promise((resolve) => {
    const p = start(cmd, args, { cwd, env, envExact: true, onLine, onExit: ({ code, signal, stdout, stderr }) => { clearTimeout(timer); resolve({ code, signal, stdout, stderr, wallMs: Date.now() - t0, timedOut }); } });
    const hardKill = () => { p.kill('SIGTERM'); setTimeout(() => p.kill('SIGKILL'), 5000); };
    killFn = hardKill;
    const timer = setTimeout(() => { timedOut = true; hardKill(); }, maxWallSec * 1000);
  });
  return { done, kill: () => killFn() };
}
/** H-g (#371): is the Claude CLI signed in? `claude auth status` exits 0 unless signed out; JSON output with
 *  `loggedIn: false` also fails. → {ok, exit}. Its output (account details) is read here and never kept. */
export async function authStatus({ runFn = run } = {}) {
  let r; try { r = await runFn('claude', ['auth', 'status'], { maxWallMs: 20000 }); } catch { return { ok: false, exit: null }; }
  let loggedIn = null; try { const j = JSON.parse(r.stdout ?? ''); if (typeof j?.loggedIn === 'boolean') loggedIn = j.loggedIn; } catch { /* plain text */ }
  return { ok: r.code === 0 && loggedIn !== false, exit: r.code ?? null };
}
export const name = 'claude-headless';
