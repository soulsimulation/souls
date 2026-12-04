import { fileURLToPath } from 'node:url';
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:net';
import { spawn } from 'node:child_process';
import { join, resolve } from 'node:path';
import { requestOf } from '../cli/souls.mjs';
import { runtimeOf, atSocket } from '../home/home.mjs';
const root = fileURLToPath(new URL('../../../../.local/5749/', import.meta.url)); mkdirSync(root, { recursive: true });
const cli = fileURLToPath(new URL('../cli/souls.mjs', import.meta.url));
function invoke(home, args, env = {}) {
  return new Promise((ok) => {
    const p = spawn(process.execPath, [cli, ...args], { env: { PATH: process.env.PATH, SOULS_HOME: home, ...env }, stdio: ['ignore', 'pipe', 'pipe'] });
    let out = '', err = ''; p.stdout.on('data', (s) => { out += s; }); p.stderr.on('data', (s) => { err += s; }); p.on('exit', (code) => ok({ code, out, err }));
  });
}
test('away and presence have thin CLI routes', () => {
  assert.deepEqual(requestOf(['away', 'status']), { local: 'away', args: ['status'] });
  assert.equal(requestOf(['presence', 'hold', '--soul', 's_cli']).req.do, 'hold');
  assert.equal(requestOf(['away', 'confirm', 'w_a', '--soul', 's_cli']).refused, 'away-ownership');
});
test('CLI tags an actual daemon write and preserves act interruption wrapper reads', async (t) => {
  const home = mkdtempSync(join(root, 'cli-')); t.after(() => rmSync(home, { recursive: true, force: true }));
  const rt = runtimeOf(home, 's_cli'), seen = [];
  const server = createServer((socket) => {
    let b = ''; socket.on('data', (d) => { b += d; if (!b.includes('\n')) return;
      const r = JSON.parse(b.split('\n')[0]); seen.push(r);
      socket.end(JSON.stringify(r.op === 'status' ? { ok: true, soul: 's_cli' } : { ok: true, sequence: 1, phases: [{ phase: 'done' }], receipt: { phase: 'done' } }) + '\n');
    });
  });
  await new Promise((ok) => atSocket(rt.socket, (path) => server.listen(path, ok))); t.after(() => new Promise((ok) => server.close(ok)));
  const result = await invoke(home, ['act', 'wave', '--soul', 's_cli'], { SOULS_AWAY_TURN_ID: 't_cli', SOULS_AWAY_GENERATION: 'g_cli' });
  assert.equal(result.code, 0, result.out + result.err);
  assert.deepEqual(seen.find((r) => r.op === 'act').away, { turnId: 't_cli', generation: 'g_cli' });
  // Away serves only Souls holding a token: this test home's own credentials give s_cli one.
  writeFileSync(join(home, 'credentials.json'), JSON.stringify({ souls: { s_cli: { w: { token: 'test-token' } } } }));
  const status = await invoke(home, ['away', 'status']); assert.equal(status.code, 0); assert.equal(JSON.parse(status.out).souls.length, 1);
});
test('#5672 message interruption still returns from a running act without consuming the owner message', async () => {
  const { actEnd } = await import('../cli/souls.mjs');
  const { taggedRequest } = await import('./runner.mjs');
  let polls = 0, clock = 0; const seen = [];
  const ask = async (req) => {
    const r = taggedRequest(req, { SOULS_AWAY_TURN_ID: 't', SOULS_AWAY_GENERATION: 'g' }); seen.push(r);
    if (r.quiet) polls++;
    return { ok: true, receipt: { answers: [{ answer: 'accepted' }] }, ...(r.quiet ? { mail: polls > 1 ? [{ id: 'm_new', text: 'come back' }] : [] } : {}) };
  };
  const result = await actEnd(ask, { ok: true, sequence: 7 }, { now: () => clock, sleep: async (ms) => { clock += ms; } });
  assert.equal(result.message.id, 'm_new'); assert.equal(result.stillRunning, true); assert.equal(polls, 2);
  assert.ok(seen.every((r) => r.op === 'receipt' && r.away.turnId === 't'));
});
test('cancellation routes to owner-only daemon operation and confirmation passes verifiable receipt evidence', () => {
  assert.deepEqual(requestOf(['away', 'cancel', 'schedule_meet', '--soul', 's_cli']), { soul: 's_cli', req: { op: 'away', do: 'cancel', intentionId: 'schedule_meet' } });
  const env = { SOULS_AWAY_TURN_ID: 't', SOULS_AWAY_GENERATION: 'g' };
  assert.deepEqual(requestOf(['away', 'confirm', 'w_a', '--receipt', '7', '--outcome', 'arrived', '--soul', 's_cli'], env).req,
    { op: 'away', do: 'confirm', turnId: 't', generation: 'g', wakeIds: ['w_a'], receipt: 7, outcome: 'arrived' });
  assert.equal(requestOf(['away', 'confirm', 'w_a', '--receipt', 'bad'], env).refused, 'away-confirm-evidence');
});
test('#5923: quit says when the away job still serves other Souls in this folder', async (t) => {
  const home = mkdtempSync(join(root, 'quit-')); t.after(() => rmSync(home, { recursive: true, force: true }));
  const server = createServer((socket) => socket.on('data', () => socket.end(JSON.stringify({ ok: true, soul: 's_cli' }) + '\n')));
  await new Promise((ok) => atSocket(runtimeOf(home, 's_cli').socket, (path) => server.listen(path, ok))); t.after(() => new Promise((ok) => server.close(ok)));
  writeFileSync(join(home, 'credentials.json'), JSON.stringify({ souls: { s_cli: { w: { token: 'test-token' } }, s_two: { w: { token: 'test-token' } } } }));
  const quit = async () => { const r = await invoke(home, ['quit', '--soul', 's_cli']); assert.equal(r.code, 0, r.out + r.err); return JSON.parse(r.out.trim().split('\n').at(-1)); };
  assert.equal((await quit()).away, undefined, 'away off: nothing to say');
  mkdirSync(join(home, 'away'), { recursive: true }); writeFileSync(join(home, 'away', 'state.json'), JSON.stringify({ enabled: true, generation: 'g', failedStarts: 0 }));
  const away = (await quit()).away;
  assert.deepEqual(away.servesOthers, ['s_two']); assert.match(away.say, /still serves s_two\. away off removes its job/);
});
