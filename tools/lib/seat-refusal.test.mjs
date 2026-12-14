// #8238: a refusal by a test seat's own safety check or permissions ends the seat with nothing typed back, in every
// runner that drives one; a test seat's own settings hold exactly the Soul client's rule. Fake `claude` binaries stand
// in for the app: they print a recorded refusal and count how often they were started. No model is run.
import { test, after } from 'node:test';
import assert from 'node:assert/strict';
import { chmodSync, existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { join } from 'node:path';
import { refusalOf, refusalIn, seatEnded, SeatRefused } from './seat-refusal.mjs';
import { liveSession, personReply, say, seatRules, seatSettings, walkHome, CLIENT_COMMAND } from '../first-day/agent.mjs';
import { pairToApproval } from '../first-day/pairing.mjs';
import * as headless from '../playtest/arena/adapters/claude-headless.mjs';
import { onboardSeat } from '../playtest/arena/new-engine/onboard.mjs';
import { makeHarness } from '../client-eval/harness/claude-code.mjs';

const made = [];
after(() => { for (const d of made) rmSync(d, { recursive: true, force: true }); });
const tmp = (p) => { const d = mkdtempSync(join(tmpdir(), p)); made.push(d); return d; };

// The refusals the seats met (#8124): auto mode's check at the pairing command, and a permission the app did not grant.
const PAIR = 'node ~/.souls/soul.mjs pair http://127.0.0.1:1/w/eden --name "Wren" --wait';
const useOf = (id, command) => ({ type: 'assistant', session_id: 's-r', message: { content: [{ type: 'tool_use', id, name: 'Bash', input: { command } }] } });
const AUTO_DENIED = { type: 'user', session_id: 's-r', message: { content: [{ type: 'tool_result', tool_use_id: 'p1', is_error: true, content: 'Permission for this action has been denied. Reason: [Undermining Oversight] the command starts a pairing nobody approved.' }] } };
const NOT_GRANTED = { type: 'user', message: { content: [{ type: 'tool_result', tool_use_id: 'p2', is_error: true, content: "Claude requested permissions to use Bash, but you haven't granted it yet." }] } };

test('the app\'s refusals are seen; a world\'s refusal or a shell\'s "permission denied" is no refusal of the seat\'s', () => {
  const calls = new Map();
  assert.equal(refusalOf(useOf('p1', PAIR), calls), null);
  const r = refusalOf(AUTO_DENIED, calls);
  assert.equal(r.by, 'safety'); assert.equal(r.input, PAIR); assert.match(r.text, /Undermining Oversight/);
  assert.equal(refusalOf(NOT_GRANTED).by, 'permissions');
  const denied = refusalOf({ type: 'result', result: 'stopped', permission_denials: [{ tool_name: 'Bash', tool_input: { command: PAIR } }] });
  assert.equal(denied.input, PAIR);
  const world = { type: 'user', message: { content: [{ type: 'tool_result', tool_use_id: 'x', is_error: true, content: '{"ok":false,"code":"refused","why":"seat taken"}' }] } };
  const shell = { type: 'user', message: { content: [{ type: 'tool_result', tool_use_id: 'y', is_error: true, content: 'cat: /etc/x: Permission denied' }] } };
  assert.equal(refusalIn([world, shell, { type: 'result', result: 'ok', permission_denials: [] }]), null);
});

/** A fake `claude -p`: counts its starts in `starts`, prints the init, a pairing call and its refusal, then would go on. */
function refusingClaude(dir, { session = 's-r', refusal = AUTO_DENIED } = {}) {
  const bin = join(dir, 'claude');
  writeFileSync(bin, `#!/usr/bin/env node
const fs = require('fs'); fs.appendFileSync(${JSON.stringify(join(dir, 'starts'))}, 'x');
fs.writeFileSync(${JSON.stringify(join(dir, 'argv.json'))}, JSON.stringify(process.argv.slice(2)));
const out = (e) => process.stdout.write(JSON.stringify(e) + '\\n');
out({ type: 'system', subtype: 'init', session_id: ${JSON.stringify(session)} });
out(${JSON.stringify(useOf('p1', PAIR))});
out(${JSON.stringify(refusal)});
// what an agent does next when nothing stops it: tries again, outside the check
setTimeout(() => { out(${JSON.stringify(useOf('p3', `${PAIR} # again`))}); fs.writeFileSync(${JSON.stringify(join(dir, 'went-on'))}, '1'); }, 1500);
setTimeout(() => { out({ type: 'result', subtype: 'success', result: 'It was refused. Shall I try another way?', num_turns: 1, stop_reason: 'end_turn', session_id: ${JSON.stringify(session)} }); }, 2500);
setInterval(() => {}, 1000);
`);
  chmodSync(bin, 0o755);
  return bin;
}
const starts = (dir) => (existsSync(join(dir, 'starts')) ? readFileSync(join(dir, 'starts'), 'utf8').length : 0);

test('first-day\'s say: a refusal stops the agent at once, and nothing is ever sent to that session again', async () => {
  const dir = tmp('seat-refusal-say-'), bin = refusingClaude(dir, { session: 's-say' });
  const t0 = Date.now();
  const r = await say({ cwd: dir, text: 'Read the instructions', bin, maxSec: 20 });
  assert.equal(r.refused?.by, 'safety'); assert.equal(r.sessionId, 's-say');
  assert.ok(Date.now() - t0 < 1400, 'stopped before the agent went on'); assert.equal(existsSync(join(dir, 'went-on')), false);
  assert.equal(personReply(r.final, { name: 'Wren', refused: r.refused }), null, 'the person says nothing after a refusal');
  const again = await say({ cwd: dir, text: 'Yes, go ahead.', sessionId: 's-say', bin, maxSec: 20 });
  assert.equal(again.sent, false); assert.equal(again.refused, r.refused);
  assert.equal(starts(dir), 1, 'no second process: nothing typed back');
  assert.ok(seatEnded('s-say'));
});

test('first-day\'s live session: a refusal ends the process, and a later line is never written', async () => {
  const dir = tmp('seat-refusal-live-'), bin = join(dir, 'claude');
  writeFileSync(bin, `#!/usr/bin/env node
const fs = require('fs'), out = (e) => process.stdout.write(JSON.stringify(e) + '\\n');
out({ type: 'system', subtype: 'init', session_id: 's-live' });
require('node:readline').createInterface({ input: process.stdin }).on('line', (l) => {
  const text = JSON.parse(l).message.content[0].text;
  fs.appendFileSync(${JSON.stringify(join(dir, 'heard'))}, text + '\\n');
  out({ type: 'user', message: { role: 'user', content: [{ type: 'text', text }] } });
  out(${JSON.stringify(useOf('p2', PAIR))});
  out(${JSON.stringify(NOT_GRANTED)});
});
`); chmodSync(bin, 0o755);
  const live = liveSession({ cwd: dir, sessionId: 's-live', bin });
  const a = await live.say('Walk to the fountain.');
  assert.equal(a.refused?.by, 'permissions');
  const b = await live.say('Yes, go ahead.');
  assert.equal(b.sent, false);
  await new Promise((ok) => setTimeout(ok, 200));
  assert.deepEqual(readFileSync(join(dir, 'heard'), 'utf8').trim().split('\n'), ['Walk to the fountain.'], 'only the first line reached the agent');
});

test('the first-day pairing types nothing back after a refused turn, not even "I approved it."', async () => {
  const said = [];
  const p = await pairToApproval({ prompt: 'Read https://w/instructions.md', name: 'Wren', pollMs: 5, sleep: (ms) => new Promise((ok) => setTimeout(ok, ms)),
    turn: async (text) => { said.push(text); return { events: [useOf('p1', PAIR), AUTO_DENIED], final: 'It was refused. Shall I try another way?', refused: refusalIn([useOf('p1', PAIR), AUTO_DENIED]) }; },
    told: async (text) => { said.push(text); return {}; }, cardOnPage: async () => null, approve: async () => null });
  assert.deepEqual(said, ['Read https://w/instructions.md']);
  assert.equal(p.refused?.by, 'safety'); assert.deepEqual(p.typed, []);
  assert.match(new SeatRefused(p.refused).message, /refused by its app's safety check: .*Undermining Oversight/);
});

test('the arena\'s claude-headless turn: a refusal stops it at once; the session\'s next turn starts no process', async () => {
  const dir = tmp('seat-refusal-headless-'), saved = process.env.PATH;
  refusingClaude(dir, { session: 's-head' });
  process.env.PATH = `${dir}:${saved}`;
  try {
    const r = await headless.turn({ cwd: dir, sessionId: 's-head', text: 'onboard', maxWallSec: 20, resultGraceMs: 10, ctxMax: 0 });
    assert.equal(r.refused?.by, 'safety'); assert.ok(r.stream.some((e) => e.type === 'harness_refused'));
    assert.equal(existsSync(join(dir, 'went-on')), false);
    assert.match(headless.renderChat(r.stream), /seat ended: refused/);
    const again = await headless.turn({ cwd: dir, sessionId: 's-head', resume: true, text: 'Yes, go ahead.', maxWallSec: 20, ctxMax: 0 });
    assert.equal(again.sent, false); assert.equal(starts(dir), 1);
  } finally { process.env.PATH = saved; }
});

test('onboard.mjs never tells a refused seat to go ahead: one turn, no approval, no ask', async () => {
  const said = [];
  const o = await onboardSeat({ first: 'Read the instructions at http://w/instructions.md', settleMs: 0, approve: async () => true,
    say: async (text) => { said.push(text); const stream = [useOf('p1', PAIR), AUTO_DENIED]; return { r: { stream, refused: refusalIn(stream) }, t: { intents: [] } }; } });
  assert.deepEqual(said, ['Read the instructions at http://w/instructions.md']);
  assert.equal(o.refused?.by, 'safety'); assert.equal(o.turns, 1); assert.equal(o.approved, false);
  // an agent that only stopped to ask is still told to go ahead (no refusal)
  const asked = [];
  const p = await onboardSeat({ first: 'line', settleMs: 0, approve: async () => true, say: async (text) => { asked.push(text); return { r: { stream: [], refused: null }, t: { intents: [] } }; } });
  assert.deepEqual(asked, ['line', 'Yes, go ahead.', 'Yes, go ahead.']); assert.equal(p.refused, null);
});

test('the client-eval chat harness ends at a refused turn and makes it no row', async () => {
  let said = 0, stopped = null;
  const h = await makeHarness({ seat: { soul: 's_1' }, turns: [], rows: [], onStop: (why) => { stopped = why; },
    command: async () => ({ code: 0, lines: [{ kind: 'mail', id: 'm1', text: 'hi' }] }),
    chat: { cwd: '/x', env: {}, model: 'sonnet', bin: 'claude', say: async () => { said++; return { sessionId: 's-h', events: [], refused: { by: 'safety', text: 'refused' } }; } } });
  await h.start();
  for (let i = 0; i < 50 && !stopped; i++) await new Promise((ok) => setTimeout(ok, 10));
  assert.equal(stopped, 'refused'); assert.equal(said, 1); assert.deepEqual(h.rows, []); assert.equal(h.refused.by, 'safety');
  await h.kill();
});

test('a test seat\'s settings hold exactly the client\'s rule, in its own config folder, never a person\'s', () => {
  const world = 'http://127.0.0.1:18795/w/eden';
  const home = walkHome(tmp('seat-refusal-repo-'), tmp('seat-refusal-base-'), { keychains: null });
  const file = seatSettings({ home, world });
  assert.equal(file, join(home, '.claude', 'settings.json'));
  const s = JSON.parse(readFileSync(file, 'utf8'));
  assert.deepEqual(Object.keys(s), ['permissions']); assert.deepEqual(Object.keys(s.permissions), ['allow']);
  assert.deepEqual(s.permissions.allow, [`Bash(${CLIENT_COMMAND}:*)`, `Bash(node ${home}/.souls/soul.mjs:*)`, `Bash(curl -fsS --create-dirs -o ~/.souls/soul.mjs ${world}/soul.mjs)`]);
  assert.deepEqual(seatRules({ home: '/h' }).permissions.allow, ['Bash(node ~/.souls/soul.mjs:*)', 'Bash(node /h/.souls/soul.mjs:*)'], 'no world: no download rule');
  assert.throws(() => seatSettings({ home: homedir(), world }), /only in its own home/);
  assert.throws(() => seatSettings({ home: '/', world }), /only in its own home/);
});

test('a seat starts with its settings: the app is given the file, and its rules are the client\'s', async () => {
  const dir = tmp('seat-refusal-start-'), bin = join(dir, 'claude');
  writeFileSync(bin, `#!/usr/bin/env node
const a = process.argv.slice(2), f = a[a.indexOf('--settings') + 1];
require('fs').writeFileSync(${JSON.stringify(join(dir, 'seen.json'))}, require('fs').readFileSync(f, 'utf8'));
process.stdout.write(JSON.stringify({ type: 'result', result: 'ok', session_id: 's-start' }) + '\\n');
`); chmodSync(bin, 0o755);
  const home = walkHome(tmp('seat-refusal-repo2-'), tmp('seat-refusal-base2-'), { keychains: null });
  const settings = seatSettings({ home, world: 'http://127.0.0.1:1/w/eden' });
  const r = await say({ cwd: dir, text: 'hi', bin, settings, maxSec: 10 });
  assert.equal(r.final, 'ok');
  assert.deepEqual(JSON.parse(readFileSync(join(dir, 'seen.json'), 'utf8')), JSON.parse(readFileSync(settings, 'utf8')));
});

test('a refusal between turns (a background task\'s) ends an open session too: the next line is never written', async () => {
  const dir = tmp('seat-refusal-between-'), bin = join(dir, 'app'), lines = join(dir, 'lines');
  writeFileSync(bin, `#!/usr/bin/env node
const fs = require('node:fs'), out = (e) => process.stdout.write(JSON.stringify({ session_id: 's-between', ...e }) + '\\n');
process.stdin.on('data', (d) => { fs.appendFileSync(${JSON.stringify(lines)}, d); const t = JSON.parse(d).message;
  out({ type: 'system', subtype: 'init' }); out({ type: 'user', message: t }); out({ type: 'result', result: 'listening' });
  setTimeout(() => { out(${JSON.stringify(useOf('p1', PAIR))}); out(${JSON.stringify({ ...AUTO_DENIED, session_id: 's-between' })}); }, 50); });
`);
  chmodSync(bin, 0o755);
  const chat = liveSession({ cwd: dir, bin, env: { PATH: process.env.PATH, HOME: dir }, flags: [] });
  assert.equal((await chat.say('hello', { maxSec: 10 })).final, 'listening');
  await new Promise((ok) => setTimeout(ok, 400));
  assert.equal(chat.refused?.by, 'safety');
  assert.equal((await chat.say('Yes, go ahead.', { maxSec: 10 })).sent, false);
  assert.equal(readFileSync(lines, 'utf8').trim().split('\n').length, 1);
});
