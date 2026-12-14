#!/usr/bin/env node
// A stand-in for `claude -p ... --output-format stream-json` (#7213's arm, no spend): it answers each turn as a chat
// that keeps the skill would, through the real client: an owner's message is closed with one `ack`, anything else
// gets one `look`. Its events have the app's shape (init, assistant tool_use, user tool_result, result with usage).
import { spawnSync } from 'node:child_process';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname } from 'node:path';
import { join } from 'node:path';

const argv = process.argv.slice(2);
const text = argv[argv.indexOf('-p') + 1] ?? '';
const resumed = argv.includes('--resume') ? argv[argv.indexOf('--resume') + 1] : null;
const session = resumed ?? '00000000-0000-4000-8000-000000000000';
// the app's shell commands get the chat's HOME from CLAUDE_ENV_FILE when it is set
const home = (process.env.CLAUDE_ENV_FILE && /export HOME='([^']+)'/.exec(readFileSync(process.env.CLAUDE_ENV_FILE, 'utf8'))?.[1]) || process.env.HOME;
// like the app, a resumed chat's result carries the chat's running cost: the turns so far are counted beside the env file
const counter = join(process.env.CLAUDE_ENV_FILE ? dirname(process.env.CLAUDE_ENV_FILE) : tmpdir(), 'stand-in-turns');
const turn = (resumed && existsSync(counter) ? Number(readFileSync(counter, 'utf8')) : 0) + 1;
writeFileSync(counter, String(turn));
const out = (e) => process.stdout.write(JSON.stringify(e) + '\n');
out({ type: 'system', subtype: 'init', session_id: session, claude_code_version: 'stand-in', skills: ['souls'] });
const mail = text.split('\n').filter((l) => l.startsWith('{')).map((l) => JSON.parse(l)).find((l) => l.kind === 'mail');
const command = mail ? `node ~/.souls/soul.mjs ack ${mail.id} "seen" --close done` : 'node ~/.souls/soul.mjs look';
const usage = { input_tokens: 3, cache_creation_input_tokens: 500, cache_read_input_tokens: 20000, output_tokens: 40 };
out({ type: 'assistant', message: { id: `msg_${turn}_1`, content: [{ type: 'tool_use', id: 't1', name: 'Bash', input: { command } }], usage } });
const r = spawnSync(process.execPath, [join(home, '.souls/soul.mjs'), ...(mail ? ['ack', mail.id, 'seen', '--close', 'done'] : ['look'])], { encoding: 'utf8', cwd: home, env: { ...process.env, HOME: home } });
out({ type: 'user', message: { content: [{ type: 'tool_result', tool_use_id: 't1', content: String(r.stdout).slice(-300) }] } });
out({ type: 'assistant', message: { id: `msg_${turn}_2`, content: [{ type: 'text', text: 'done' }], usage } });
out({ type: 'result', subtype: 'success', session_id: session, result: 'done', num_turns: 2, total_cost_usd: 0.01 * turn, usage });
