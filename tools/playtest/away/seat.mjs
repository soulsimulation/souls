#!/usr/bin/env node
// Claude director seats on the machine's existing Claude login (`claude -p`, never --bare, which skips OAuth).
// One seat = one session in one actor folder. The seat loads no user settings, hooks, MCP servers, skills, plugins,
// CLAUDE.md/AGENTS.md or auto-memory: --safe-mode, --setting-sources project, an empty strict MCP config,
// --disable-slash-commands, the built-in AGENTS.md plugin turned off, CLAUDE_CODE_DISABLE_CLAUDE_MDS / _AUTO_MEMORY, an exact environment, git discovery
// stopped above the actor folder, and a folder that holds no instruction files. The init event and the first call's
// context are checked, and a seat that shows anything loaded is stopped. Missing counts stay null, never zero.
// Ideas from tools/playtest/arena/adapters/claude-headless.mjs (#1687 environment allowlist, first-call check).
import { spawn } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { accessSync, appendFileSync, constants, existsSync, mkdirSync, readFileSync, readdirSync, renameSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { prepareActor } from './actor.mjs';

export const SEAT_MODELS = { 'claude-sonnet': 'sonnet', 'claude-opus': 'opus' };
export const SEAT_CTX_MAX = 35_000;
const UUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/;
const INSTRUCTIONS = ['CLAUDE.md', 'CLAUDE.local.md', 'AGENTS.md', '.mcp.json', '.claude'];
const ZSH_STARTUP = ['.zshenv', '.zprofile', '.zshrc', '.zlogin', '.zlogout'];
export const SEAT_SHELL = '/bin/zsh';
// Built-in plugins ship inside the CLI; only the one that reads AGENTS.md is turned off. Any other plugin is refused.
export const SEAT_SETTINGS = '{"enabledPlugins":{"cc-plugin-agents-md@builtin":false}}';

export function seatArgs({ model, sessionId, resume = false, text }) {
  if (!SEAT_MODELS[model]) throw Error('Only claude-sonnet and claude-opus seats exist.');
  if (!UUID.test(sessionId ?? '')) throw Error('A seat session id is a UUID.');
  if (typeof text !== 'string' || !text.trim()) throw Error('A seat needs its text.');
  return ['-p', text, '--model', SEAT_MODELS[model], '--effort', 'high', resume ? '--resume' : '--session-id', sessionId,
    '--safe-mode', '--setting-sources', 'project', '--settings', SEAT_SETTINGS, '--strict-mcp-config', '--mcp-config', '{"mcpServers":{}}', '--disable-slash-commands',
    '--allowedTools', 'Bash(node:*)', '--output-format', 'stream-json', '--verbose'];
}

/** Exactly these variables: the existing login (CLAUDE_CONFIG_DIR, no API key or token), isolation, and the fixture:
 * the actor's bridge shims first on PATH (a `claude` or `codex` the seat finds is the bridge, never the real CLI),
 * then this node, and SOULS_HOME set to the actor home, so a seat that skips eden.mjs still reaches only the fixture.
 * The Bash tool's shell is zsh with ZDOTDIR an empty folder in the actor, so no user rc puts the real CLI back first. */
export function seatEnv({ cwd, src = process.env, home, bridgeBin, shell = SEAT_SHELL }) {
  if (!home || !bridgeBin) throw Error('A seat needs the actor home and its bridge-bin.');
  const keep = Object.fromEntries(['HOME', 'USER', 'LOGNAME', 'LANG'].filter(k => src[k] != null).map(k => [k, src[k]]));
  return { ...keep, SHELL: shell, ZDOTDIR: join(cwd, 'shell'),
    PATH: [bridgeBin, dirname(process.execPath), src.PATH].filter(Boolean).join(':'), SOULS_HOME: home, TMPDIR: join(cwd, 'tmp'),
    CLAUDE_CONFIG_DIR: src.SEAT_CONFIG_DIR || join(src.HOME ?? '', '.claude'), CLAUDE_CODE_DISABLE_CLAUDE_MDS: '1', CLAUDE_CODE_DISABLE_AUTO_MEMORY: '1',
    GIT_CEILING_DIRECTORIES: dirname(cwd) };
}

export function cleanFolder(cwd) {
  const found = readdirSync(cwd).filter(n => INSTRUCTIONS.includes(n));
  if (found.length) throw Error(`Seat folder holds instruction or settings files: ${found.join(', ')}.`);
}

const listed = v => Array.isArray(v) ? v.length : v && typeof v === 'object' ? Object.keys(v).length : v ? 1 : 0;
/** {ok, reasons}: the seat's own init event and first call must show nothing loaded and the requested family. */
export function seatCheck({ model, init, firstCallTokens = null, firstCallKnown = null, hookEvents = 0, ctxMax = SEAT_CTX_MAX }) {
  const reasons = [], unknown = [];
  if (init && !('memory_paths' in init)) unknown.push('memory_paths');
  if (!init) reasons.push('no init event');
  else {
    if (!String(init.model ?? '').includes(SEAT_MODELS[model] ?? '\0')) reasons.push(`model ${init.model ?? 'unknown'} is not ${model}`);
    for (const k of ['mcp_servers', 'skills', 'memory_paths']) if (listed(init[k])) reasons.push(`${k} loaded`);
    for (const p of Array.isArray(init.plugins) ? init.plugins : init.plugins ? [init.plugins] : []) if (p?.path !== 'builtin' || /agents-md/.test(String(p?.source ?? p?.name))) reasons.push(`plugin ${p?.source ?? p?.name ?? '?'} loaded`);
  }
  if (hookEvents) reasons.push(`${hookEvents} hook events`);
  if (firstCallTokens != null && ctxMax > 0 && firstCallTokens > ctxMax) reasons.push(`first call ${firstCallTokens} tokens over ${ctxMax}`);
  if (firstCallTokens == null && firstCallKnown != null) {
    unknown.push('firstCallTokens');
    if (ctxMax > 0 && firstCallKnown > ctxMax) reasons.push(`first call's reported parts ${firstCallKnown} tokens over ${ctxMax}`);
  }
  return { ok: !reasons.length, reasons, unknown };
}

const count = n => Number.isSafeInteger(n) && n >= 0;
/** The final result's usage. tokensIn counts every input token the turn sent: fresh, cache read and cache written. */
export function usageOf(result) {
  const u = result?.usage;
  if (!u || ![u.input_tokens, u.cache_read_input_tokens, u.cache_creation_input_tokens, u.output_tokens].every(count)) return null;
  return { tokensIn: u.input_tokens + u.cache_read_input_tokens + u.cache_creation_input_tokens, tokensOut: u.output_tokens,
    input: u.input_tokens, cacheRead: u.cache_read_input_tokens, cacheCreation: u.cache_creation_input_tokens, output: u.output_tokens };
}
const isFinal = e => e?.type === 'result' && (e.stop_reason != null || (e.num_turns ?? 0) > 0 || e.subtype !== 'success');
const pick = (o, keys) => Object.fromEntries(keys.filter(k => o?.[k] !== undefined).map(k => [k, o[k]]));

/** The seat's own CLI from the launcher's PATH, before the bridge-bin is put first for the seat's commands. */
export function launcherCommand(executable, src = process.env) {
  if (executable.includes('/')) return executable;
  for (const d of String(src.PATH ?? '').split(':').filter(Boolean)) {
    const f = join(d, executable);
    try { accessSync(f, constants.X_OK); return f; } catch { /* next */ }
  }
  throw Error(`No ${executable} on the launcher's PATH.`);
}

export async function runSeat({ cwd, model, text, sessionId = randomUUID(), resume = false, journal, label, executable = 'claude', src = process.env,
  home, bridgeBin, maxWallSec = 900, graceMs = 3000, ctxMax = SEAT_CTX_MAX, cancelFile = null, shell = SEAT_SHELL }) {
  cwd = resolve(cwd);
  const args = seatArgs({ model, sessionId, resume, text });
  const env = seatEnv({ cwd, src, home, bridgeBin, shell }), command = launcherCommand(executable, src);
  // Without zsh the CLI picks another shell, which ignores ZDOTDIR and may read a user rc that puts the real CLI first.
  try { accessSync(env.SHELL, constants.X_OK); } catch { throw Error(`The seat shell ${env.SHELL} is missing; no seat starts without it.`); }
  if (!/^[a-z0-9][a-z0-9-]*$/.test(label ?? '')) throw Error('A seat label is lowercase words.');
  cleanFolder(cwd);
  mkdirSync(join(cwd, 'tmp'), { recursive: true, mode: 0o700 });
  mkdirSync(env.ZDOTDIR, { recursive: true, mode: 0o700 });
  // zsh writes its completion cache here; only startup files are refused.
  const rc = readdirSync(env.ZDOTDIR).filter(n => ZSH_STARTUP.includes(n));
  if (rc.length) throw Error(`The seat shell folder holds startup files (${rc.join(', ')}); no rc file is read.`);
  mkdirSync(journal, { recursive: true, mode: 0o700 });
  const streamFile = join(journal, `${label}.stream.jsonl`), summaryFile = join(journal, `${label}.seat.json`);
  writeFileSync(streamFile, '', { flag: 'wx', mode: 0o600 });
  const row = e => appendFileSync(streamFile, JSON.stringify(e) + '\n');
  row({ type: 'harness_user', text, sessionId, resume, model, _rx: Date.now() });
  let init = null, firstCallTokens = null, firstCallKnown = null, firstCallSeen = false, hookEvents = 0, result = null, stopReason = null, endedAfterResult = false, timedOut = false, grace = null;
  const startedAt = Date.now();
  const child = spawn(command, args, { cwd, env, stdio: ['ignore', 'pipe', 'pipe'] });
  let killTimer = null;
  const stop = (why) => { if (stopReason) return; stopReason = why; child.kill('SIGTERM'); killTimer = setTimeout(() => child.kill('SIGKILL'), 5000); killTimer.unref(); };
  const wall = setTimeout(() => { timedOut = true; stop('wall time'); }, maxWallSec * 1000);
  const cancelPoll = cancelFile ? setInterval(() => { if (existsSync(cancelFile)) stop('request cancelled'); }, 1000) : null;
  let buf = '', err = '';
  const first = () => resume ? {} : { firstCallTokens, firstCallKnown };
  const check = () => { const c = seatCheck({ model, init, ...first(), hookEvents, ctxMax }); if (!c.ok) stop(`seat-not-clean: ${c.reasons.join('; ')}`); };
  const onLine = line => {
    if (!line.trim()) return;
    let e; try { e = JSON.parse(line); } catch { e = { type: 'unparsed', raw: line.slice(0, 2000) }; }
    e._rx = Date.now(); row(e);
    if (e.type === 'system' && /hook/.test(String(e.subtype ?? ''))) { hookEvents++; if (init) check(); }
    if (e.type === 'system' && e.subtype === 'init' && !init) { init = e; check(); }
    if (e.type === 'assistant' && !firstCallSeen && e.message?.usage) {
      const u = e.message.usage, parts = [u.input_tokens, u.cache_read_input_tokens, u.cache_creation_input_tokens];
      firstCallSeen = true; firstCallTokens = parts.every(count) ? parts[0] + parts[1] + parts[2] : null;
      if (firstCallTokens == null) firstCallKnown = parts.filter(count).reduce((a, b) => a + b, 0);
      check();
    }
    if (grace && e.type === 'assistant') { clearTimeout(grace); grace = null; }
    if (isFinal(e)) { result = e; clearTimeout(grace); grace = setTimeout(() => { endedAfterResult = true; stop('final result; background tasks ended'); }, graceMs); }
  };
  child.stdout.on('data', b => { buf += b; let i; while ((i = buf.indexOf('\n')) >= 0) { onLine(buf.slice(0, i)); buf = buf.slice(i + 1); } });
  child.stderr.on('data', b => { err = (err + b).slice(-4000); });
  const { code, signal } = await new Promise(ok => { child.once('error', e => { err += String(e); ok({ code: null, signal: null }); }); child.once('close', (code, signal) => ok({ code, signal })); });
  if (buf) onLine(buf);
  clearTimeout(wall); clearTimeout(grace); clearTimeout(killTimer); if (cancelPoll) clearInterval(cancelPoll);
  const endedAt = Date.now();
  const final = seatCheck({ model, init, ...first(), hookEvents, ctxMax });
  const succeeded = result?.subtype === 'success' && result.is_error === false && final.ok && !timedOut && (code === 0 || endedAfterResult);
  const reason = succeeded ? null : !final.ok ? `seat-not-clean: ${final.reasons.join('; ')}` : stopReason ?? (result ? `result ${result.subtype}` : `no result (exit ${code ?? signal})`);
  if (err && !succeeded) row({ type: 'harness_stderr', text: err, _rx: Date.now() });
  const summary = { schema: 'away-seat/1', label, model, effort: 'high', sessionId: result?.session_id ?? sessionId, resume,
    modelId: typeof init?.model === 'string' ? init.model : null, claudeCodeVersion: init?.claude_code_version ?? null,
    status: stopReason === 'request cancelled' ? 'cancelled' : succeeded ? 'completed' : 'failed', reason, startedAt, endedAt, exit: code, signal, endedAfterResult, timedOut,
    firstCallTokens, usage: usageOf(result), reportedCostUsd: result?.total_cost_usd ?? null, check: final,
    init: pick(init, ['cwd', 'tools', 'mcp_servers', 'skills', 'plugins', 'slash_commands', 'agents', 'memory_paths', 'apiKeySource', 'permissionMode', 'output_style']),
    finalText: typeof result?.result === 'string' ? result.result : null };
  writeFileSync(summaryFile, JSON.stringify(summary, null, 2) + '\n', { flag: 'wx', mode: 0o600 });
  return summary;
}

const atomic = (file, data) => { writeFileSync(`${file}.tmp`, JSON.stringify(data) + '\n', { flag: 'wx', mode: 0o600 }); renameSync(`${file}.tmp`, file); };
export const TRANSPORT = '\n\nTransport for this fixture: in this folder, `node eden.mjs <command>` is the client command named above, for the same Souls. Use it, one command per call.';

/** Serve one bridge request: one fresh actor with the dispatcher's own authority, one fresh seat, one atomic response. */
export async function serveRequest({ session, request: requestFile, executable = 'claude', src = process.env, sessionId = randomUUID(), ctxMax, maxWallSec }) {
  const ready = JSON.parse(readFileSync(session, 'utf8')), request = JSON.parse(readFileSync(requestFile, 'utf8')), queue = dirname(resolve(requestFile));
  const answer = join(queue, `${request.requestId}.response.json`), cancelled = join(queue, `${request.requestId}.cancelled.json`);
  if (!/^[A-Za-z0-9-]+$/.test(request.requestId ?? '') || request.model !== ready.model || !SEAT_MODELS[request.model] || request.effort !== 'high'
    || request.home !== ready.owner?.home || resolve(ready.queue) !== queue) throw Error('The request does not belong to this session and seat model.');
  if (existsSync(answer) || existsSync(cancelled) || !(Date.now() < request.expiresAt)) throw Error('The request is answered, cancelled or expired; no seat starts.');
  const run = dirname(resolve(session)), folder = join(run, `wake-${request.requestId}`);
  if (existsSync(folder)) throw Error('A wake actor exists for this request already.');
  const actor = prepareActor({ folder, home: ready.owner.home, client: ready.client, skill: ready.skill, pkg: ready.pkg, bridgeBin: ready.bridgeBin,
    authority: request.authority, commandScope: ready.commandScope, servedHashes: ready.servedHashes });
  const seat = await runSeat({ cwd: actor.folder, model: request.model, text: request.prompt + TRANSPORT, sessionId, journal: join(run, 'seats'), label: `wake-${request.requestId}`.toLowerCase(),
    executable, src, home: ready.owner.home, bridgeBin: ready.bridgeBin, cancelFile: cancelled, ...(ctxMax != null ? { ctxMax } : {}), ...(maxWallSec != null ? { maxWallSec } : {}) });
  const response = { requestId: request.requestId, model: request.model, effort: 'high', actor: seat.sessionId, modelId: seat.modelId,
    status: seat.status === 'completed' ? 'completed' : seat.status === 'cancelled' ? 'cancelled' : 'failed', startedAt: seat.startedAt, endedAt: seat.endedAt, usage: seat.usage };
  if (!existsSync(cancelled)) atomic(answer, response);
  return { response, actor, seat, answered: !existsSync(cancelled) };
}

if (resolve(process.argv[1] ?? '') === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2), opt = n => { const i = args.indexOf('--' + n); return i < 0 ? undefined : args[i + 1]; };
  const num = n => opt(n) === undefined ? undefined : Number(opt(n));
  const done = r => { console.log(JSON.stringify(r)); process.exitCode = (r.seat ?? r).status === 'completed' ? 0 : 1; };
  const fail = e => { console.error(String(e.message ?? e)); process.exitCode = 2; };
  if (opt('serve')) serveRequest({ session: opt('serve'), request: opt('request'), ctxMax: num('ctx-max'), maxWallSec: num('max-wall-sec') })
    .then(r => done({ answered: r.answered, response: r.response, seat: { status: r.seat.status, reason: r.seat.reason, finalText: r.seat.finalText } })).catch(fail);
  else {
    const text = opt('text-file') ? readFileSync(opt('text-file'), 'utf8') : opt('text');
    const ready = opt('fixture') ? JSON.parse(readFileSync(opt('fixture'), 'utf8')) : {};
    runSeat({ cwd: opt('cwd'), model: opt('model'), text, home: ready.owner?.home, bridgeBin: ready.bridgeBin, sessionId: opt('session'), resume: args.includes('--resume'), journal: opt('journal'), label: opt('label'),
      ...(num('ctx-max') !== undefined ? { ctxMax: num('ctx-max') } : {}), ...(num('max-wall-sec') !== undefined ? { maxWallSec: num('max-wall-sec') } : {}) })
      .then(r => done({ status: r.status, reason: r.reason, sessionId: r.sessionId, modelId: r.modelId, firstCallTokens: r.firstCallTokens, usage: r.usage, finalText: r.finalText })).catch(fail);
  }
}
