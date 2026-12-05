// #5890: Away with any harness. `away on --harness custom "<command template>"` runs the owner's own agent program for an
// away turn, under the same limits as Claude and Codex: the dispatcher's wake budget, the turn time limit, the cleaned
// environment, and one allowed way to reach the Souls: the template must pass the harness either `{cli}` (the only
// command it may run, as Claude's --allowedTools names it) or `{mcp}` (the Souls MCP server, `eden.mjs mcp`, as an
// mcpServers JSON). The template is split on spaces and never run through a shell, and a shell as its program is
// refused, so the prompt is one argument and is never read as commands.
//
//   {prompt}  the turn's prompt, as one argument (required)
//   {cli}     node "<client>", the one command the turn may run
//   {mcp}     {"mcpServers":{"souls":{"command":<node>,"args":[<client>,"mcp"],"env":{SOULS_HOME, the turn's ids}}}}
import { accessSync, constants } from 'node:fs';
import { basename, delimiter, isAbsolute, resolve } from 'node:path';

const PLACEHOLDER = /\{([a-z]+)\}/g;
const KNOWN = new Set(['prompt', 'cli', 'mcp']);
const SHELLS = new Set(['sh', 'bash', 'zsh', 'dash', 'ksh', 'fish', 'csh', 'tcsh', 'env', 'cmd', 'powershell', 'pwsh']);
const refused = (code, say) => Object.assign(new Error(say), { code });

/** The template as `{program, args}`, or a refusal by name. */
export function parseTemplate(text) {
  const tokens = String(text ?? '').trim().split(/\s+/).filter(Boolean);
  const usage = 'away on --harness custom "<program> <arguments with {prompt}, and {cli} or {mcp}>"';
  if (tokens.length < 2) throw refused('away-template', `A custom harness is ${usage}.`);
  const [program, ...args] = tokens;
  const named = new Set(args.flatMap((a) => [...a.matchAll(PLACEHOLDER)].map((m) => m[1])));
  const unknown = [...named].filter((n) => !KNOWN.has(n));
  if (unknown.length) throw refused('away-template', `Unknown placeholder {${unknown[0]}}: the template takes {prompt}, {cli} and {mcp}.`);
  if (/\{[a-z]+\}/.test(program)) throw refused('away-template', 'The program is the first word and takes no placeholder.');
  if (!named.has('prompt')) throw refused('away-template-prompt', 'The template must pass the turn its prompt: {prompt}.');
  if (!named.has('cli') && !named.has('mcp')) throw refused('away-template-allowed', 'The template must give the harness its one allowed way to the Souls: {cli} for its command allowlist, or {mcp} for its MCP servers.');
  if (SHELLS.has(basename(program).toLowerCase().replace(/\.exe$/, ''))) throw refused('away-template-shell', 'A shell cannot be the program: name the agent program itself.');
  return { program, args };
}

/** The program's file: an absolute path that runs, or a name found on PATH. A relative path is refused. */
export function resolveProgram(program, env = process.env) {
  const runs = (file) => { try { accessSync(file, constants.X_OK); return true; } catch { return false; } };
  if (isAbsolute(program)) { if (runs(program)) return program; }
  else if (!/[\\/]/.test(program)) {
    const exts = process.platform === 'win32' ? ['.exe', ''] : [''];
    for (const dir of (env.PATH ?? '').split(delimiter)) for (const ext of exts) if (dir && isAbsolute(dir) && runs(resolve(dir, program + ext))) return resolve(dir, program + ext);
  }
  throw refused('away-harness-missing', 'The custom harness program was not found (a name on PATH, or an absolute path). Install it, then run away on again.');
}

/** The Souls MCP server for this turn, as the mcpServers JSON most harnesses read. */
export const mcpConfig = ({ script, home, turn }) => JSON.stringify({ mcpServers: { souls: { command: process.execPath, args: [script, 'mcp'],
  env: { SOULS_HOME: home, SOULS_AWAY_TURN_ID: turn.turnId, SOULS_AWAY_GENERATION: turn.generation } } } });

/** The template's arguments with this turn's values; each placeholder stays inside its own argument. */
export const fillTemplate = (args, values) => args.map((a) => a.replace(PLACEHOLDER, (_, k) => values[k]));
