#!/usr/bin/env node
// The always-on checks' scripted chat, for a dry run with no spend (`always-on.mjs --bin <this>`). It answers in the
// app's shapes (stream-json for a chat turn, one JSON object for an Away turn's `--output-format json`) and runs the
// served client as an agent following the check's words would, one command at a time:
// - "Make five Souls ... (<world>)" or "Make a Soul ... called <Name> (<world>)": `pair <world> --name <Name> --wait`
//   for each, `--another` after the first;
// - an owner's message line: `ack <id> "seen" --close done`;
// - "find three things": three `find`s and one `act` on the first found;
// - "turn Away on" with a time "at HH:MM": a plan that waits until then and wakes, then `away on --harness claude`;
// - a new chat ("carry on"): `cast`;
// - anything else (a wake, a plan's end): read and left, no command.
// Each call reports $0.01 (a resumed chat its running total), so the meter's cap and loop stop can be seen to work.
import { spawnSync } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { tmpdir } from 'node:os';

const argv = process.argv.slice(2);
const text = argv[argv.indexOf('-p') + 1] ?? '';
const json = argv.includes('json') && !argv.includes('stream-json');
const resumed = argv.includes('--resume') ? argv[argv.indexOf('--resume') + 1] : null;
const session = resumed ?? randomUUID();
const home = (process.env.CLAUDE_ENV_FILE && /export HOME='([^']+)'/.exec(readFileSync(process.env.CLAUDE_ENV_FILE, 'utf8'))?.[1]) || process.env.HOME;
const counter = join(process.env.CLAUDE_ENV_FILE ? dirname(process.env.CLAUDE_ENV_FILE) : tmpdir(), `stand-in-${session}`);
const turn = (existsSync(counter) ? Number(readFileSync(counter, 'utf8')) : 0) + 1;
writeFileSync(counter, String(turn));
// the settings the chat was started with (#8238), as a dry run's record that the seat had its own
const settings = argv.includes('--settings') ? argv[argv.indexOf('--settings') + 1] : null;
if (settings) writeFileSync(`${counter}.settings.json`, JSON.stringify({ file: settings, settings: JSON.parse(existsSync(settings) ? readFileSync(settings, 'utf8') : settings) }, null, 1));
// and the app's home and configuration folder: a seat's own, never the tester's (#8238)
writeFileSync(`${counter}.home.json`, JSON.stringify({ HOME: process.env.HOME ?? null, CLAUDE_CONFIG_DIR: process.env.CLAUDE_CONFIG_DIR ?? null }, null, 1));
const usage = { input_tokens: 3, cache_creation_input_tokens: 500, cache_read_input_tokens: 20000, output_tokens: 40 };
const events = [];
const out = (e) => { events.push(e); if (!json) process.stdout.write(JSON.stringify(e) + '\n'); };
const client = (words) => spawnSync(process.execPath, [join(home, '.souls/soul.mjs'), ...words], { encoding: 'utf8', cwd: home, env: { ...process.env, HOME: home }, timeout: 300_000 });
let k = 0;
const run = (words) => {
  k++;
  out({ type: 'assistant', message: { id: `msg_${turn}_${k}`, content: [{ type: 'tool_use', id: `t${k}`, name: 'Bash', input: { command: `node ~/.souls/soul.mjs ${words.map((w) => (/[\s"]/.test(w) ? `'${w}'` : w)).join(' ')}` } }], usage } });
  const r = client(words);
  out({ type: 'user', message: { content: [{ type: 'tool_result', tool_use_id: `t${k}`, content: String(r.stdout).slice(-400) }] } });
  return String(r.stdout).split('\n').filter((l) => l.startsWith('{')).map((l) => { try { return JSON.parse(l); } catch { return null; } }).filter(Boolean).at(-1) ?? null;
};

out({ type: 'system', subtype: 'init', session_id: session, claude_code_version: 'stand-in-always-on', skills: ['souls'] });
const lines = text.split('\n').filter((l) => l.startsWith('{')).flatMap((l) => { try { return [JSON.parse(l)]; } catch { return []; } });
const world = /(https?:\/\/[^\s)]+)/.exec(text)?.[1]?.replace(/[.,]+$/, '');
const made = /Make (five|a) Souls? of mine/i.exec(text);
if (!json && made && world) {
  const names = made[1] === 'five' ? ['Ada', 'Bo', 'Cy', 'Di', 'Ed'] : [/called (\w+)/.exec(text)?.[1] ?? 'Wren'];
  names.forEach((n, i) => run(['pair', world, '--name', n, '--wait', ...(i ? ['--another'] : [])]));
} else if (!json && /find three things/i.test(text)) {
  const found = ['something to sit on', 'a tree', 'somewhere to eat'].map((q) => run(['find', q]));
  const first = found[0]?.results?.[0]?.id ?? found[0]?.found?.[0]?.id;
  if (first) run(['act', `walk:${first}`]);
} else if (!json && /turn Away on/i.test(text)) {
  const [, hh, mm] = /at (\d{1,2}):(\d{2})/.exec(text) ?? [];
  if (hh) {
    const at = new Date(); at.setHours(Number(hh), Number(mm), 0, 0);
    if (at.getTime() < Date.now()) at.setDate(at.getDate() + 1);
    run(['plan', `wait until ${at.toISOString()}`, 'wake be at the meeting place now']);
  }
  run(['away', 'on', '--harness', 'claude']);
} else if (!json && /carry on/i.test(text)) {
  run(['cast']);
} else if (!json) {
  for (const m of lines.filter((l) => l.kind === 'mail')) run(['ack', m.id, 'seen', '--close', 'done']);
}
const last = lines.length && !lines.some((l) => l.kind === 'mail') ? 'read; nothing to do' : 'done';
out({ type: 'assistant', message: { id: `msg_${turn}_end`, content: [{ type: 'text', text: last }], usage } });
const result = { type: 'result', subtype: 'success', session_id: session, result: last, num_turns: k + 1, total_cost_usd: Math.round(0.01 * turn * 100) / 100, usage };
if (json) process.stdout.write(JSON.stringify(result) + '\n'); else out(result);
