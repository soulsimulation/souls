// #5890: parity of the local MCP server's tools with the thin commands. Each tool call and the command it names are run
// for real (`node souls.mjs ...`) in one home, with an away turn's ids in the environment, against a stand-in daemon
// that answers every request with the request itself: the same request, and the same answer, or the parity fails.
// `schedule` and `away status` are answered in the home itself, with no daemon asked to do more than its snapshot.
import assert from 'node:assert/strict';
import { createServer } from 'node:net';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { PassThrough } from 'node:stream';
import { join } from 'node:path';
import { after, before, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { atSocket, runtimeOf } from '../home/home.mjs';
import { LOCAL_TOOLS, answer, argvFor, runCommand, serveLocal } from './local.mjs';

const CLI = fileURLToPath(new URL('../cli/souls.mjs', import.meta.url));
const root = fileURLToPath(new URL('../../../../.local/5890/', import.meta.url)); mkdirSync(root, { recursive: true });
const SOUL = 's_mcp1';
const dir = mkdtempSync(join(root, 'mcp-')), home = join(dir, '.souls');
const env = { PATH: process.env.PATH, SOULS_HOME: home, SOULS_AWAY_TURN_ID: 'turn-1', SOULS_AWAY_GENERATION: 'gen-1' };
let server, asked = [];

before(async () => {
  mkdirSync(home);
  writeFileSync(join(home, 'config.json'), JSON.stringify({ worlds: { local: { url: 'http://127.0.0.1:1/', gateway: 'ws://127.0.0.1:1/v2/ws' } } }));
  writeFileSync(join(home, 'credentials.json'), JSON.stringify({ souls: { [SOUL]: { local: { token: `soul-${'ab'.repeat(16)}-2.${'cd'.repeat(32)}` } } } }), { mode: 0o600 });
  mkdirSync(join(home, 'souls', SOUL, 'memory'), { recursive: true });
  writeFileSync(join(home, 'souls', SOUL, 'memory', 'schedule.md'), '# Schedule\n\n- s1 · 2099-01-01T00:00:00Z · wake check the garden · set 2026-01-01T00:00:00Z\n');
  // the stand-in daemon: each request, answered with itself (a snapshot as an empty one, so away status reads it)
  server = createServer((c) => {
    let buf = '';
    c.on('data', (d) => {
      buf += d; const k = buf.indexOf('\n'); if (k < 0) return;
      const req = JSON.parse(buf.slice(0, k)); asked.push(req);
      c.end(JSON.stringify(req.do === 'snapshot' ? { ok: true, ownerPresent: false, pending: [] } : { ok: true, got: req }) + '\n');
    });
  });
  await new Promise((ok) => atSocket(runtimeOf(home, SOUL).socket, (p) => server.listen(p, ok)));
});
after(() => { server?.close(); rmSync(dir, { recursive: true, force: true }); });

/** The answer and the daemon requests of one run. */
async function ran(argv) { asked = []; const a = await runCommand(CLI, argv, env); return { a, asked }; }
async function viaTool(name, args) {
  const r = await answer({ jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name, arguments: args } }, (argv) => ran(argv));
  assert.equal(r.error, undefined, JSON.stringify(r.error));
  return r;
}

const CASES = [
  ['eden_pending', {}, ['pending']],
  ['eden_away', { do: 'confirm', id: 'w-1', outcome: 'checked the garden', receipt: 7 }, ['away', 'confirm', 'w-1', '--outcome', 'checked the garden', '--receipt', '7']],
  ['eden_away', { do: 'cancel', id: 's1', soul: SOUL }, ['away', 'cancel', 's1', '--soul', SOUL]],
  ['eden_away', { do: 'status' }, ['away', 'status']],
  ['eden_presence', { do: 'claim', sessionId: 'chat-1' }, ['presence', 'claim', 'chat-1']],
  ['eden_schedule', { do: 'list' }, ['schedule', 'list']],
  ['eden_wake', { words: ['add', 'idle', '30'] }, ['wake', 'add', 'idle', '30']],
  ['eden_wake', { words: ['budget', '12', '--day', '60'] }, ['wake', 'budget', '12', '--day', '60']],
  ['eden_act', { verbs: ['wave'] }, ['act', 'wave']],
];

test('each tool is its thin command: the same words, the same daemon requests (with the turn\'s ids), the same answer', async () => {
  for (const [name, args, words] of CASES) {
    assert.deepEqual(argvFor(name, args).argv, words, name);
    const thin = await ran(words);
    assert.notEqual(thin.a.code, 'command-no-answer', `${name}: the command answered`);
    if (name !== 'eden_schedule') assert.ok(thin.asked.length > 0, `${name}: the daemon was asked`);
    const r = await viaTool(name, args), tool = JSON.parse(r.result.content[0].text);
    const strip = (v) => JSON.parse(JSON.stringify(v, (k, x) => (k === 'news' ? undefined : x)));
    assert.deepEqual(strip(tool.a), strip(thin.a), `${name}: the same answer`);
    assert.deepEqual(tool.asked, thin.asked, `${name}: the same requests`);
  }
  // the turn's ids reach the daemon on a confirm, as the thin command sends them
  const confirm = (await ran(CASES[1][2])).asked.find((q) => q.do === 'confirm');
  assert.deepEqual([confirm.turnId, confirm.generation, confirm.wakeIds, confirm.outcome, confirm.receipt], ['turn-1', 'gen-1', ['w-1'], 'checked the garden', 7]);
  const list = (await ran(['schedule', 'list'])).a;
  assert.equal(list.entries[0].wake, 'check the garden');
});

test('the five Away tools are listed; arguments that could become options or other Souls are refused', async () => {
  const listed = (await answer({ jsonrpc: '2.0', id: 2, method: 'tools/list' }, null)).result.tools.map((t) => t.name);
  for (const n of ['eden_pending', 'eden_away', 'eden_presence', 'eden_schedule', 'eden_wake', 'eden_look', 'eden_act']) assert.ok(listed.includes(n), n);
  assert.ok(!listed.includes('eden_stop'), 'stop quits a daemon: not a turn\'s tool');
  assert.equal(LOCAL_TOOLS.every((t) => 'soul' in t.input), true);
  for (const [name, args] of [['eden_wake', { words: ['list', '--soul', 's_other'] }], ['eden_away', { do: 'on' }], ['eden_presence', { do: 'hold', sessionId: 'x' }],
    ['eden_pending', { soul: 'not a soul' }], ['eden_schedule', { do: 'add', when: '--home', wake: 'x' }], ['eden_pending', { extra: 1 }], ['eden_nope', {}]]) {
    assert.ok(argvFor(name, args).refused, `${name} ${JSON.stringify(args)}`);
  }
  const bad = await answer({ jsonrpc: '2.0', id: 3, method: 'tools/call', params: { name: 'eden_away', arguments: { do: 'on' } } }, null);
  assert.equal(bad.error.code, -32602);
  assert.equal(await answer({ jsonrpc: '2.0', method: 'notifications/initialized' }, null), null);
});

test('stdio: one JSON-RPC message per line in, one answer per line out', async () => {
  const input = new PassThrough(), output = new PassThrough(); let out = '';
  output.on('data', (d) => { out += d; });
  const done = serveLocal({ script: CLI, input, output, run: async (argv) => ({ ok: true, argv }) });
  input.end([JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'initialize', params: { protocolVersion: '2025-06-18' } }),
    JSON.stringify({ jsonrpc: '2.0', method: 'notifications/initialized' }), 'not json',
    JSON.stringify({ jsonrpc: '2.0', id: 2, method: 'tools/call', params: { name: 'eden_schedule', arguments: { do: 'remove', id: 's1' } } })].join('\n') + '\n');
  await done;
  const lines = out.trim().split('\n').map((l) => JSON.parse(l));
  assert.deepEqual(lines.map((l) => l.id), [1, null, 2]);
  assert.equal(lines[0].result.serverInfo.name, 'souls');
  assert.equal(lines[1].error.code, -32700);
  assert.deepEqual(JSON.parse(lines[2].result.content[0].text).argv, ['schedule', 'remove', 's1']);
});
