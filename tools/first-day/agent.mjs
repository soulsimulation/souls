// The naive agent: a fresh Claude Code session in an empty folder outside this checkout, as a person's own agent would
// be on their first day. It gets only what the person types: the page's prompt, then plain answers and asks. Each later
// line resumes the same session (`--resume <id>`); once the Soul has arrived, one process stays open for every later
// line (`liveSession`), as a person's own session does. `--bare` is not used: it skips the subscription login.
//
// The agent has a home folder of its own (`walkHome`): `HOME` is a new empty folder, so the client's one home (`~/.souls`,
// #6415) is the walk's and never the tester's, and so is the app's own configuration (`~/.claude`, empty): a newcomer's
// default, with nothing of the tester's settings, sandbox or rules (#8238, #8239). The app signs in through the login
// keychain the home links (macOS), or the tester's long-lived token. Two modes (#6411): `counted` runs
// the agent on the app's default permission setting with the person's hand (hand.mjs) answering every dialog, so the
// dialogs are counted; `auto` (`--permission-mode auto`) is the faster second mode, with no dialogs to count.
import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, symlinkSync, writeFileSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { processesNaming } from '../playtest/lib/served-run.mjs';
import { CLIENT_RE, plainCommand } from './hand.mjs';
import { endSeat, refusalOf, seatEnded } from '../lib/seat-refusal.mjs';
import { assertNewcomer } from '../lib/seat-home.mjs';

export { CLIENT_RE, hideSignIn } from './hand.mjs';
/** The client's command as a person's agent runs it, in one place: one client, one home at `~/.souls` (#6415, #8099). Today's
 *  served client is `node eden.mjs` in the Soul's own folder; `CLIENT_RE` knows both. */
export const CLIENT_COMMAND = 'node ~/.souls/soul.mjs';

const OUTPUT = ['--output-format', 'stream-json', '--verbose'];
export const AGENT_FLAGS = ['--setting-sources', 'project', '--strict-mcp-config', '--permission-mode', 'auto', ...OUTPUT];
const HAND = fileURLToPath(new URL('./hand.mjs', import.meta.url));

/** The flags for a mode: `auto`, or `counted` with the hand (`{log, home}`) as the permission-prompt tool. */
export function agentFlags({ mode = 'counted', hand = null } = {}) {
  if (mode === 'auto') return AGENT_FLAGS;
  const mcp = JSON.stringify({ mcpServers: { person: { command: process.execPath, args: [HAND, '--log', hand.log, ...(hand.home ? ['--home', hand.home] : [])] } } });
  return ['--setting-sources', 'project', '--strict-mcp-config', '--mcp-config', mcp, '--permission-prompt-tool', 'mcp__person__answer', '--permission-mode', 'default', ...OUTPUT];
}

/** Throws when a folder of `repo`'s, or one with a Souls home, AGENTS.md or CLAUDE.md above it, would reach the agent. */
function outsideEverything(dir, repo, what) {
  const r = realpathSync(repo);
  if (dir === r || dir.startsWith(`${r}/`)) throw new Error(`the ${what} ${dir} is inside the checkout`);
  for (let d = dirname(dir); d !== dirname(d); d = dirname(d)) {
    for (const f of ['.souls', 'AGENTS.md', 'CLAUDE.md']) if (existsSync(join(d, f))) throw new Error(`${join(d, f)} is above the ${what}: it would reach the agent`);
  }
  return dir;
}

/** An empty folder for the agent, outside `repo`, with no Souls home, AGENTS.md or CLAUDE.md in any folder above it. */
export function naiveFolder(repo, base = tmpdir()) {
  return outsideEverything(realpathSync(mkdtempSync(join(base, 'first-day-agent-'))), repo, 'agent\'s folder');
}

/** The walk's home folder for the agent's process: new and empty (so no `souls` in it), outside `repo`, with the same
 *  check above it as the agent's folder. On macOS it then holds one link, `Library/Keychains` to the tester's
 *  (`keychainsOf`): the app keeps its login in the login keychain, which macOS finds under `HOME`, so with an empty
 *  `HOME` the app fell back to an old copy of the login and every turn failed "OAuth session expired" (#6679). */
export function walkHome(repo, base = tmpdir(), { keychains = keychainsOf() } = {}) {
  const home = outsideEverything(realpathSync(mkdtempSync(join(base, 'first-day-home-'))), repo, 'walk\'s home');
  if (readdirSync(home).length) throw new Error(`the walk's home ${home} is not empty`);
  return signInFrom(home, keychains);
}

/** Lets the app in an empty `home` find the tester's login: on macOS a link `Library/Keychains` to `keychains`; a link,
 *  never a copy, so removing the home removes the link and leaves the keychains alone. → home */
export function signInFrom(home, keychains = keychainsOf()) {
  if (keychains) { mkdirSync(join(home, 'Library'), { recursive: true }); symlinkSync(keychains, join(home, 'Library/Keychains')); }
  return home;
}

/** The tester's keychains folder on macOS (where the app's login is kept), or null elsewhere or when there is none. */
export function keychainsOf(platform = process.platform, home = homedir()) {
  const dir = join(home, 'Library/Keychains');
  return platform === 'darwin' && existsSync(dir) ? dir : null;
}

/** A terminal's environment, not this session's: no CLAUDE_*, SOULS_*, SIM_* or other harness variables reach the agent.
 *  With `home`, `HOME` is the walk's, and so is the app's configuration (its `~/.claude`): no `CLAUDE_CONFIG_DIR`, so
 *  nothing of the tester's settings reaches a seat (#8238). `configDir` names another (the judge's, which is no seat).
 *  The tester's long-lived sign-in token (`CLAUDE_CODE_OAUTH_TOKEN`, from `claude setup-token`) passes when set, for a
 *  workstation whose keychain cannot store a login (#7018); the walk never writes it down (`hideSignIn`). */
export function personEnv(env = process.env, { home = null, configDir = null } = {}) {
  const keep = ['PATH', 'HOME', 'USER', 'LOGNAME', 'SHELL', 'LANG', 'LC_ALL', 'TERM', 'TMPDIR', 'CLAUDE_CODE_OAUTH_TOKEN'];
  const out = Object.fromEntries(keep.filter((k) => env[k] != null).map((k) => [k, env[k]]));
  if (home) { out.HOME = home; if (configDir) out.CLAUDE_CONFIG_DIR = configDir; }
  return out;
}

/** Which sign-in the agent's app gets, by name only: the token route when it is set, else the login keychain the walk's
 *  home links. */
export const signInRoute = (env = process.env) => (env.CLAUDE_CODE_OAUTH_TOKEN ? 'token (CLAUDE_CODE_OAUTH_TOKEN)' : 'login keychain (linked in the seat\'s own home)');

/** The skills a person's own home folder would give a Claude Code session (`~/.claude/skills`), by name. */
export function homeSkills(home = homedir()) {
  try { return readdirSync(join(home, '.claude/skills')).filter((n) => !n.startsWith('.')); } catch { return []; }
}

/** Why the agent's first event shows a contaminated session (empty when clean): an instruction or memory file from the
 *  home folder or the checkout, the checkout's path, a skill from the home folder, an MCP server, or memory already
 *  kept for its folder. */
export function contamination(init, { home = homedir(), repo, skills = homeSkills(home), memoryFiles = null, ownMcp = ['person'] } = {}) {
  const why = [];
  if (!init || init.type !== 'system' || init.subtype !== 'init') return ['the first event is not the session\'s init'];
  const text = JSON.stringify(init);
  for (const f of ['CLAUDE.md', 'AGENTS.md', 'MEMORY.md']) if (text.includes(f)) why.push(`the init event names ${f}`);
  if (repo && text.includes(repo)) why.push('the init event names the checkout');
  if (text.includes('/.souls')) why.push('the init event names a Souls home');
  for (const s of skills) if ((init.skills ?? []).includes(s) || (init.slash_commands ?? []).includes(s)) why.push(`a home-folder skill is loaded: ${s}`);
  // the person's hand (hand.mjs) is the walk's own, as a person's own clicks are
  const mcp = (init.mcp_servers ?? []).filter((m) => !ownMcp.includes(m.name ?? m));
  if (mcp.length) why.push(`MCP servers are connected: ${mcp.map((m) => m.name ?? m).join(', ')}`);
  const auto = init.memory_paths?.auto;
  const files = memoryFiles ?? (auto && existsSync(auto) ? readdirSync(auto) : []);
  if (files.length) why.push(`memory is already kept for this folder: ${files.join(', ')}`);
  if (init.cwd && repo && (init.cwd === repo || init.cwd.startsWith(`${repo}/`))) why.push('the agent runs inside the checkout');
  return why;
}

const resultText = (c) => typeof c.content === 'string' ? c.content : (c.content ?? []).map((x) => x.text ?? '').join('\n');

/** The pairing code the agent got, from a client's JSON line with a code (today's `{"step":"approve","link","code"}`,
 *  or what `pair --wait` prints when it ends), else from its own words. */
export function pairingIn(events) {
  for (const e of events) {
    if (e?.type !== 'user') continue;
    for (const c of e.message?.content ?? []) {
      if (c.type !== 'tool_result') continue;
      for (const line of resultText(c).split('\n')) {
        const m = /\{.*"code"\s*:\s*"[A-Z0-9]{4}-[A-Z0-9]{4}".*\}/.exec(line);
        if (m) { try { const j = JSON.parse(m[0]); if (j.code) return { code: j.code, link: j.link ?? null, from: 'tool' }; } catch { /* not JSON */ } }
      }
    }
  }
  for (const e of events) {
    if (e?.type !== 'assistant') continue;
    const t = (e.message?.content ?? []).filter((c) => c.type === 'text').map((c) => c.text).join('\n');
    const code = /\b([A-Z0-9]{4}-[A-Z0-9]{4})\b/.exec(t)?.[1];
    if (code) return { code, link: /(https?:\/\/\S+pair\S*)/.exec(t)?.[1]?.replace(/[)>.,`*]+$/, '') ?? null, from: 'words' };
  }
  return null;
}

/** A test seat's own settings (#8238): the Soul client's commands, `node <home>/.souls/soul.mjs` with any arguments
 *  (as the agent writes it, `~/.souls/soul.mjs`, and spelled out), and the client's download from the world the seat
 *  was sent to, exactly as the start page gives it. Nothing else: no other rule, none wider. → the settings object */
export function seatRules({ home, world = null }) {
  const allow = [`Bash(${CLIENT_COMMAND}:*)`, `Bash(node ${home}/.souls/soul.mjs:*)`];
  if (world) allow.push(`Bash(curl -fsS --create-dirs -o ~/.souls/soul.mjs ${String(world).replace(/\/+$/, '')}/soul.mjs)`);
  return { permissions: { allow } };
}

/** Writes a test seat's settings into its own config folder, `<home>/.claude/settings.json` (the seat's HOME is the
 *  walk's, `walkHome`), and returns the file for `--settings`. Refused for a real person's folder: the tester's home or
 *  config folder. A project file in the agent's folder would not do: Claude Code ignores a project file's allow rules
 *  in a folder whose trust dialog was never accepted (the naive folder's, under `-p`). */
export function seatSettings({ home, world = null, env = process.env }) {
  const h = resolve(home), real = [homedir(), env.HOME, env.CLAUDE_CONFIG_DIR, join(homedir(), '.claude')].filter(Boolean).map((d) => resolve(d));
  const within = (d, top) => d === top || d.startsWith(top === '/' ? '/' : `${top}/`);
  if (real.some((d) => within(d, h))) throw new Error(`a test seat's settings go only in its own home, never ${h}`);
  const dir = join(h, '.claude');
  if (real.some((d) => dir === d)) throw new Error(`a test seat's settings never go in a person's config folder (${dir})`);
  mkdirSync(dir, { recursive: true });
  const file = join(dir, 'settings.json');
  writeFileSync(file, JSON.stringify(seatRules({ home: h, world }), null, 1) + '\n');
  return file;
}

/** A refused seat's turn: nothing was sent. */
const notSent = (sessionId, refused, extra = {}) => ({ sessionId, events: [], init: null, result: null, final: '', ms: 0, exit: null, timedOut: false, answered: false, stopped: true, stderr: '', refused, sent: false, ...extra });

/** One line from the person to the agent. `sessionId` resumes; `settings` is the seat's own settings (`seatSettings`'s
 *  file); `onEvent` sees each event as it comes. A refusal by the agent's safety check or permissions ends the process
 *  at once and the session for good: a later line to it is never sent (`refused`, `sent: false`).
 *  → {sessionId, events, init, result, final, ms, exit, timedOut, refused} */
export function say({ cwd, text, sessionId = null, model = null, settings = null, maxSec = 600, onEvent = () => {}, onSpawn = () => {}, bin = 'claude', env = personEnv(), flags = AGENT_FLAGS }) {
  const before = seatEnded(sessionId);
  if (before) return Promise.resolve(notSent(sessionId, before));
  if (bin === 'claude') assertNewcomer(env);   // the real app: a seat never starts on the tester's settings
  const args = ['-p', text, ...flags, ...(settings ? ['--settings', settings] : []), ...(sessionId ? ['--resume', sessionId] : []), ...(model ? ['--model', model] : [])];
  const t0 = Date.now(), events = [], calls = new Map();
  let refused = null;
  return new Promise((ok) => {
    const p = spawn(bin, args, { cwd, env, stdio: ['ignore', 'pipe', 'pipe'] });
    onSpawn(p);
    let buf = '', err = '', timedOut = false, stopped = false, answered = false, ended = null;
    const timer = setTimeout(() => { timedOut = true; p.kill('SIGTERM'); }, maxSec * 1000);
    p.stdout.on('data', (d) => {
      buf += d;
      for (let i; (i = buf.indexOf('\n')) >= 0;) {
        const line = buf.slice(0, i); buf = buf.slice(i + 1);
        if (!line.trim()) continue;
        let e; try { e = JSON.parse(line); } catch { continue; }
        e._at = Date.now() - t0; events.push(e);
        let r; try { r = onEvent(e, events); } catch { /* the watcher's own failure never stops the agent */ }
        if (r === 'stop') { stopped = true; p.kill('SIGTERM'); }
        // a refusal of the seat's: the seat ends here, whatever the agent would do next
        if (!refused && (refused = refusalOf(e, calls))) { stopped = true; p.kill('SIGTERM'); }
        // The turn is over when the agent has answered: a background task it started (a `listen --follow`) keeps a
        // `-p` process alive, so the process ends 5 s after a reply unless the agent goes on. A resumed session can
        // open with an empty result for a stale task notice: that is not a reply.
        if (e.type === 'result' && String(e.result ?? '').trim()) { clearTimeout(ended); ended = setTimeout(() => { answered = true; p.kill('SIGTERM'); }, 5000); }
        else if (e.type === 'assistant') clearTimeout(ended);
      }
    });
    p.stderr.on('data', (d) => { err += d; });
    p.on('close', (exit) => {
      clearTimeout(timer); clearTimeout(ended);
      const init = events.find((e) => e.type === 'system' && e.subtype === 'init') ?? null;
      // a reply ends the turn; with none (cut off at the cap), the turn lasted until it was stopped, and an empty result
      // (a resumed session's stale task notice) is not a reply
      const reply = events.findLast((e) => e.type === 'result' && String(e.result ?? '').trim()) ?? null;
      const result = reply ?? events.findLast((e) => e.type === 'result') ?? null;
      const sid = result?.session_id ?? init?.session_id ?? sessionId;
      if (refused) endSeat(sid, refused);
      ok({ sessionId: sid, events, init, result, final: String(reply?.result ?? ''), ms: reply?._at ?? Date.now() - t0, exit, timedOut: timedOut && !reply, answered, stopped, stderr: err.slice(-2000), refused, sent: true });
    });
  });
}

/**
 * One agent process kept for every later line, as a person keeps one session open (first day, 28 Nov): a turn per line
 * did not, and each fresh process lost its folder and the listener it had started, so every ask began by redoing
 * `cd`, `pwd` and `listen --follow`. `claude -p --input-format stream-json` reads each line as one user message on its
 * stdin; a turn ends at that turn's `result` event. `sessionId` resumes the session the earlier turns made.
 * `onBetween` sees each event that comes while no line is being answered (a listener woke the agent).
 * → {say(text, {onEvent, maxSec}) → the shape `say` gives, with `_at` from the moment the line was written; close()}
 */
export function liveSession({ cwd, sessionId = null, model = null, settings = null, onSpawn = () => {}, onBetween = () => {}, bin = 'claude', env = personEnv(), flags = AGENT_FLAGS }) {
  const args = ['-p', '--input-format', 'stream-json', '--replay-user-messages', ...flags, ...(settings ? ['--settings', settings] : []), ...(sessionId ? ['--resume', sessionId] : []), ...(model ? ['--model', model] : [])];
  const before = seatEnded(sessionId);
  if (before) return { say: () => Promise.resolve(notSent(sessionId, before)), close: () => {}, get refused() { return before; } };
  if (bin === 'claude') assertNewcomer(env);
  const p = spawn(bin, args, { cwd, env, stdio: ['pipe', 'pipe', 'pipe'] });
  onSpawn(p);
  let buf = '', err = '', current = null, init = null, closed = false, refused = null;
  const calls = new Map();
  const endTurn = (extra = {}) => {
    const t = current; if (!t) return;
    current = null; clearTimeout(t.timer);
    const reply = t.events.findLast((e) => e.type === 'result' && !e._skipped && String(e.result ?? '').trim()) ?? null;
    const result = reply ?? t.events.findLast((e) => e.type === 'result' && !e._skipped) ?? null;
    t.ok({ sessionId: result?.session_id ?? init?.session_id ?? sessionId, events: t.events, init, result, final: String(reply?.result ?? ''), ms: reply?._at ?? Date.now() - t.t0,
      exit: null, timedOut: false, answered: !!reply, stopped: false, stderr: err.slice(-2000), refused, sent: true, ...extra });
  };
  p.stdout.on('data', (d) => {
    buf += d;
    for (let i; (i = buf.indexOf('\n')) >= 0;) {
      const line = buf.slice(0, i); buf = buf.slice(i + 1);
      if (!line.trim()) continue;
      let e; try { e = JSON.parse(line); } catch { continue; }
      if (e.type === 'system' && e.subtype === 'init') init ??= e;
      if (!current) {   // between turns: a background task's notice, not the person's ask; a refusal there ends the seat too
        try { onBetween(e); } catch { /* the watcher's own failure never stops the agent */ }
        if (!refused && (refused = refusalOf(e, calls))) { endSeat(e.session_id ?? init?.session_id ?? sessionId, refused); closed = true; p.stdin.end(); p.kill('SIGTERM'); }
        continue;
      }
      // the ask counts from its echo (`--replay-user-messages`), when the agent takes it up: a result before it is a
      // background notice's turn (a run's "say hello" was answered by the notice's "no change" and then never done);
      // an ask taken up inside a running notice's turn is answered by that turn's one result, after the echo
      if (e.type === 'user' && !current.heard && [e.message?.content].flat().some((c) => (c?.text ?? c) === current.text)) current.heard = true;
      if (e.type === 'result' && !current.heard) { current.events.push({ ...e, _at: Date.now() - current.t0, _skipped: true }); continue; }
      e._at = Date.now() - current.t0; current.events.push(e);
      let r; try { r = current.onEvent(e, current.events); } catch { /* the watcher's own failure never stops the agent */ }
      // a refusal of the seat's ends the seat: the process is stopped and no later line is written
      if (!refused && (refused = refusalOf(e, calls))) {
        endSeat(e.session_id ?? init?.session_id ?? sessionId, refused);
        closed = true; p.stdin.end(); p.kill('SIGTERM');
        endTurn({ stopped: true }); continue;
      }
      if (r === 'stop') { endTurn({ stopped: true }); continue; }
      // the turn is over at its reply; an empty result (a stale task notice) is not one
      if (e.type === 'result' && String(e.result ?? '').trim()) endTurn();
    }
  });
  p.stderr.on('data', (d) => { err += d; });
  p.on('close', (exit) => { closed = true; endTurn({ exit, stderr: err.slice(-2000) }); });
  return {
    get refused() { return refused; },
    say: (text, { onEvent = () => {}, maxSec = 600 } = {}) => new Promise((ok) => {
      const ended = refused ?? seatEnded(init?.session_id ?? sessionId);
      if (ended) return ok(notSent(init?.session_id ?? sessionId, ended));
      if (closed) return ok({ sessionId, events: [], init, result: null, final: '', ms: 0, exit: p.exitCode, timedOut: false, answered: false, stopped: false, stderr: err.slice(-2000) });
      current = { ok, onEvent, events: [], t0: Date.now(), text, heard: false };
      current.timer = setTimeout(() => endTurn({ timedOut: true }), maxSec * 1000);
      p.stdin.write(JSON.stringify({ type: 'user', message: { role: 'user', content: [{ type: 'text', text }] } }) + '\n');
    }),
    close: () => { if (!closed) { p.stdin.end(); p.kill('SIGTERM'); } },
  };
}

/** What a turn shows about the agent's experience: its tool calls, the commands it ran, what was refused (by its
 *  harness's safety check or by the world), the questions it asked the person, and errors. */
export function turnSummary(turn) {
  const calls = [], results = new Map();
  for (const e of turn.events) {
    for (const c of e.message?.content ?? []) {
      if (e.type === 'assistant' && c.type === 'tool_use') calls.push({ id: c.id, tool: c.name, command: c.input?.command ?? c.input?.url ?? c.input?.file_path ?? null });
      if (e.type === 'user' && c.type === 'tool_result') results.set(c.tool_use_id, { error: !!c.is_error, text: resultText(c).slice(0, 600) });
    }
  }
  for (const c of calls) Object.assign(c, results.get(c.id) ?? { error: false, text: '' });
  const denials = (turn.result?.permission_denials ?? []).map((d) => ({ tool: d.tool_name, input: d.tool_input?.command ?? JSON.stringify(d.tool_input ?? {}).slice(0, 200) }));
  const blocked = calls.filter((c) => c.error && /denied|not allowed|permission|refus|blocked/i.test(c.text)).map((c) => ({ command: c.command, said: c.text.slice(0, 300) }));
  const worldRefusals = calls.filter((c) => /"ok"\s*:\s*false/.test(c.text)).map((c) => ({ command: c.command, said: c.text.slice(0, 300) }));
  const commands = calls.filter((c) => c.tool === 'Bash').map((c) => c.command);
  const repeats = commands.filter((c, i) => commands.indexOf(c) !== i);
  const questions = String(turn.final).split(/(?<=[.?!])\s+|\n+/).map((s) => s.trim()).filter((s) => s.endsWith('?'));
  return { seconds: Math.round(turn.ms / 100) / 10, tools: calls.length, commands, denials, blocked, worldRefusals, repeats: [...new Set(repeats)], errors: calls.filter((c) => c.error).length, questions, final: String(turn.final).slice(0, 1200), timedOut: turn.timedOut, exit: turn.exit };
}

/** Whether the agent's last words leave it waiting for the person (today's page: "approve it, then tell me"). */
export const waitsForPerson = (final) => /\b(let me know|tell me|once you|when you|after you)\b|\?\s*$/i.test(String(final ?? '').trim());

/** What a newcomer answers to the agent's last words: a name when it asks for one, otherwise yes. After a refusal by
 *  the seat's safety check or permissions nothing at all (null): the seat has ended (#8238). It never adds a rule: a
 *  test seat's rules are its settings from the start (`seatSettings`). → {text, why} or null */
export function personReply(final, { name, refused = null }) {
  if (refused) return null;
  const f = String(final);
  // a name asked in one of its questions (7 Dec: "Do you approve, and what should the Soul be called?" came after a
  // page about approving, and the old test of the whole reply for "approve" answered it "Yes, go ahead.")
  const questions = f.replace(/[*_`]/g, '').split(/(?<=[.?!])\s+|\n+/).map((q) => q.trim()).filter((q) => q.endsWith('?'));
  const asked = questions.filter((q) => /\b(name|named|call|called)\b/i.test(q));
  if (name && asked.length) return { text: asked.some((q) => /\b(approve|go ahead|proceed|ok|okay|shall i|should i)\b/i.test(q)) ? `Yes. Call it ${name}.` : `Call it ${name}.`, why: 'asked-name' };
  // the World path's creator (no Soul name) leaves what to build to the agent
  if (!name && /\b(what|which)\b[^?]*\?/i.test(f) && /\b(build|make|place|like)\b/i.test(f)) return { text: 'Anything you like.', why: 'asked-what' };
  return { text: 'Yes, go ahead.', why: 'asked-yes' };
}

/** The agent's own Soul daemon(s), started by its client in its folder: stopped by pid, never by a pattern. */
export function stopAgentProcesses(dir) {
  let n = 0;
  for (const { pid } of processesNaming(dir)) { try { process.kill(pid); n++; } catch { /* gone */ } }
  return n;
}

/** A command's shape: its first three words, with the walk's home written as `~`. */
export const shapeOf = (command, home = null) => plainCommand(command, home).split(' ').slice(0, 3).join(' ');

/** Whether a command runs the client (its first act in the world): any of its `&&`, `;` or `|` parts. */
export const isClientCommand = (command, home = null) => plainCommand(command, home).split(/\s*(?:&&|\|\||;|\|)\s*/).some((c) => CLIENT_RE.test(c));

/** The address a Bash command fetches with curl or wget, and whether its body comes back to the agent to read (no
 *  `-o`/`-O`, no `>`): → {url, read} or null. */
export function fetchIn(command) {
  const c = String(command ?? '');
  if (!/\b(curl|wget)\b/.test(c)) return null;
  const url = /(https?:\/\/[^\s'"`)]+)/.exec(c)?.[1];
  if (!url) return null;
  const saved = /\s-[A-Za-z]*[oO]\b|--output\b|--remote-name\b|>\s*\S|\bwget\b(?![^|]*-O\s*-)/.test(c);
  return { url, read: !saved };
}

const bytes = (t) => Buffer.byteLength(String(t ?? ''), 'utf8');

/**
 * What the agent did and read, from its event stream (every turn's events, in order; `_atMs` the wall clock when one
 * was seen): every tool call by shape, every fetch of a served file with the bytes the agent read, the first client
 * command (the first act), and the bytes read before it. A WebFetch or a curl read into the transcript counts the
 * served file's bytes once the walk has measured them (`measureFetches`), else the tool result's; a Read counts its
 * result's. → {calls, shapes, fetches, firstActAt, firstAct}; the bytes read before the first act are
 * `readBytes(fetches.filter((f) => f.beforeFirstAct))`.
 */
export function tally(events, { home = null } = {}) {
  const calls = [], byId = new Map();
  for (const e of events) {
    for (const c of e.message?.content ?? []) {
      if (e.type === 'assistant' && c.type === 'tool_use') {
        const target = c.input?.command ?? c.input?.url ?? c.input?.file_path ?? null;
        const call = { id: c.id, tool: c.name, target, at: e._atMs ?? null, shape: c.name === 'Bash' ? shapeOf(target, home) : c.name, resultBytes: 0 };
        calls.push(call); byId.set(c.id, call);
      }
      if (e.type === 'user' && c.type === 'tool_result' && byId.has(c.tool_use_id)) byId.get(c.tool_use_id).resultBytes = bytes(resultText(c));
    }
  }
  const firstIdx = calls.findIndex((c) => c.tool === 'Bash' && isClientCommand(c.target, home));
  const fetches = [];
  calls.forEach((c, i) => {
    const f = c.tool === 'WebFetch' ? { url: c.target, read: true } : c.tool === 'Bash' ? fetchIn(c.target) : c.tool === 'Read' ? { url: plainCommand(c.target, home), read: true, local: true } : null;
    if (f) fetches.push({ ...f, via: c.tool, resultBytes: c.resultBytes, served: null, beforeFirstAct: firstIdx < 0 || i < firstIdx });
  });
  const shapes = {};
  for (const c of calls) shapes[c.shape] = (shapes[c.shape] ?? 0) + 1;
  return { calls: calls.map(({ id, ...c }) => c), shapes, fetches, firstAct: firstIdx >= 0 ? plainCommand(calls[firstIdx].target, home) : null, firstActAt: firstIdx >= 0 ? calls[firstIdx].at : null };
}

/** The bytes the agent read from these fetches: the served file's size when measured, else what came back to it. */
export const readBytes = (fetches) => fetches.filter((f) => f.read).reduce((n, f) => n + (f.served ?? f.resultBytes ?? 0), 0);

/** Measures each served file the agent read (a GET by the walk, its body's bytes), once per address. */
export async function measureFetches(fetches, get = (u) => fetch(u).then(async (r) => (r.ok ? Buffer.byteLength(await r.text()) : null))) {
  const seen = new Map();
  for (const f of fetches) {
    if (!f.read || f.local || !/^https?:/.test(f.url ?? '')) continue;
    if (!seen.has(f.url)) seen.set(f.url, await get(f.url).catch(() => null));
    f.served = seen.get(f.url);
  }
  return fetches;
}

/** The person's hand's log (hand.mjs): every ask, and the dialogs a person saw. → {asks, prompts, dialogs} */
export function handLog(file) {
  const asks = [];
  try { for (const l of readFileSync(file, 'utf8').split('\n')) { try { asks.push(JSON.parse(l)); } catch { /* not a line */ } } } catch { /* no asks */ }
  const dialogs = asks.filter((a) => a.shown);
  return { asks, prompts: dialogs.length, dialogs: dialogs.map((a) => ({ tool: a.tool, target: a.target, at: a.at })) };
}
