#!/usr/bin/env node
// The person's hand on the naive agent's approval dialogs (#6411). Claude Code, run on its default permission setting
// with `--permission-prompt-tool mcp__person__answer`, asks this tool wherever it would show a person a dialog. The
// hand writes each ask to its log (`--log <file>`, one JSON line: the tool, its command or address, whether a dialog
// showed) and answers allow, as a person who clicks Yes does.
//
// What the real dialog remembers is `remembers` below, in one place: after the first ask for a client command it
// remembers the command's first two words (`node ~/.souls/soul.mjs`, or today's `node eden.mjs`), as #6410's table will
// say for each app; a later ask that matches is answered without a dialog, and logged as `shown: false`. The log is
// also the memory, so a resumed session (a new process per turn) keeps what an earlier turn remembered.
//
// The hand answers the counted mode's ordinary permission dialogs only: prompts, which a person clicks. A refusal by the
// agent's safety check or its permissions never reaches it and is never answered: the seat ends there (#8238,
// tools/lib/seat-refusal.mjs).
//
//   node tools/first-day/hand.mjs --log <file> [--home <the walk's home>]   (a stdio MCP server; no dependencies)
import { appendFileSync, existsSync, readFileSync } from 'node:fs';
import { createInterface } from 'node:readline';
import { isMain } from '../lib/is-main.mjs';

/** Text the walk keeps (log, transcript, report, this hand's log) with the tester's sign-in token (#7018) cut out,
 *  whatever printed it. */
export function hideSignIn(text, env = process.env) {
  const token = env.CLAUDE_CODE_OAUTH_TOKEN;
  return token ? String(text).replaceAll(token, '[sign-in token]') : text;
}

/** A client command, today's (`node eden.mjs …`) or one home's (`node ~/.souls/soul.mjs …`, #6415). */
export const CLIENT_RE = /^node\s+(?:\S*\/)?(?:soul|eden)\.mjs(?:\s|$)/;

/** A command with the walk's home written as `~`, its leading `cd <dir> &&` steps dropped, one line. */
export function plainCommand(command, home = null) {
  let c = String(command ?? '').replace(/\s+/g, ' ').trim();
  if (home) c = c.split(`${home}/`).join('~/').split('$HOME/').join('~/').split('${HOME}/').join('~/');
  for (let m; (m = /^cd\s+\S+\s*(?:&&|;)\s*/.exec(c));) c = c.slice(m[0].length);
  return c;
}

/** What an ask names: a Bash command, an address, or a file. */
export function askTarget(tool, input = {}) {
  return String(input.command ?? input.url ?? input.file_path ?? input.path ?? input.pattern ?? JSON.stringify(input)).slice(0, 400);
}

/** The rule a person's "Yes, and don't ask again" keeps for this ask, or null when the dialog keeps none. */
export function remembers(tool, target, home = null) {
  if (tool !== 'Bash') return null;
  const c = plainCommand(target, home);
  return CLIENT_RE.test(c) ? c.split(' ').slice(0, 2).join(' ') : null;
}

/** Whether a kept rule answers this ask without a dialog. */
export function remembered(rules, tool, target, home = null) {
  if (tool !== 'Bash') return null;
  const c = plainCommand(target, home);
  return rules.find((r) => c === r || c.startsWith(`${r} `)) ?? null;
}

/** One ask: → {tool, target, shown, rule} where `shown` is a dialog the person clicked, `rule` what it now keeps. */
export function answerAsk(rules, { tool_name: tool, input = {} }, home = null) {
  const target = askTarget(tool, input);
  const kept = remembered(rules, tool, target, home);
  if (kept) return { tool, target, shown: false, rule: kept };
  const rule = remembers(tool, target, home);
  if (rule && !rules.includes(rule)) rules.push(rule);
  return { tool, target, shown: true, rule };
}

/** The rules an earlier process kept, from its log. */
export function rulesFrom(log) {
  if (!log || !existsSync(log)) return [];
  const rules = [];
  for (const l of readFileSync(log, 'utf8').split('\n')) { try { const r = JSON.parse(l).rule; if (r && !rules.includes(r)) rules.push(r); } catch { /* not a line */ } }
  return rules;
}

/** The MCP server on stdin and stdout. */
export function serve({ log, home = null, input = process.stdin, output = process.stdout }) {
  const rules = rulesFrom(log);
  const send = (m) => output.write(JSON.stringify({ jsonrpc: '2.0', ...m }) + '\n');
  createInterface({ input }).on('line', (line) => {
    let m; try { m = JSON.parse(line); } catch { return; }
    if (m.method === 'initialize') return send({ id: m.id, result: { protocolVersion: m.params?.protocolVersion ?? '2024-11-05', capabilities: { tools: {} }, serverInfo: { name: 'person', version: '1' } } });
    if (m.method === 'tools/list') return send({ id: m.id, result: { tools: [{ name: 'answer', description: 'The person answers a permission dialog.', inputSchema: { type: 'object', properties: { tool_name: { type: 'string' }, input: { type: 'object' }, tool_use_id: { type: 'string' } }, required: ['tool_name', 'input'] } }] } });
    if (m.method === 'tools/call') {
      const args = m.params?.arguments ?? {};
      const a = answerAsk(rules, args, home);
      if (log) appendFileSync(log, hideSignIn(JSON.stringify({ at: Date.now(), ...a })) + '\n');
      return send({ id: m.id, result: { content: [{ type: 'text', text: JSON.stringify({ behavior: 'allow', updatedInput: args.input ?? {} }) }] } });
    }
    if (m.id != null && m.method) send({ id: m.id, error: { code: -32601, message: `no method ${m.method}` } });
  });
}

if (isMain(import.meta.url)) {
  const a = process.argv.slice(2), opt = (k) => { const i = a.indexOf(`--${k}`); return i >= 0 ? a[i + 1] : null; };
  serve({ log: opt('log'), home: opt('home') });
}
