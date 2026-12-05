// #5853: the public process sends one exact act and only reads that intent afterward.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createServer } from 'node:net';
import { spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { atSocket, runtimeOf } from '../home/home.mjs';

const cli = fileURLToPath(new URL('./souls.mjs', import.meta.url));
const root = fileURLToPath(new URL('../../../../../.local/exact-act-process/', import.meta.url));
mkdirSync(root, { recursive: true });
const request = { op: 'act', verb: 'activity:propose', target: 'ab-2', params: { 1: 'test:crew@hash', 2: [0, -42, 'unchanged'], 9: { nested: true } } };

async function fixture(t, respond) {
  const home = mkdtempSync(join(root, 'case-'));
  const seen = [], rt = runtimeOf(home, 's_exact');
  const server = createServer(socket => {
    let buffer = '';
    socket.on('data', bytes => {
      buffer += bytes;
      if (!buffer.includes('\n')) return;
      const req = JSON.parse(buffer.split('\n')[0]);
      seen.push(req);
      socket.end(JSON.stringify(req.op === 'status' ? { ok: true, soul: 's_exact' } : respond(req)) + '\n');
    });
  });
  await new Promise(resolve => atSocket(rt.socket, path => server.listen(path, resolve)));
  t.after(async () => { await new Promise(resolve => server.close(resolve)); rmSync(home, { recursive: true, force: true }); });
  return { seen, run: (args, extra = {}) => new Promise((resolve, reject) => {
    const child = spawn(process.execPath, [cli, ...args, '--soul', 's_exact'], {
      cwd: home, env: { PATH: process.env.PATH, BRAIN_MODE: 'fake', SOULS_HOME: home, DATA_DIR: join(home, 'data'), TMPDIR: home, ...extra },
      stdio: ['ignore', 'pipe', 'pipe'],
    });
    let out = '', err = '';
    child.stdout.on('data', bytes => { out += bytes; }); child.stderr.on('data', bytes => { err += bytes; });
    child.on('error', reject);
    child.on('exit', code => {
      try { resolve({ code, answer: JSON.parse(out.trim().split('\n').at(-1)), err }); }
      catch { reject(new Error(`CLI returned no JSON: ${err}`)); }
    });
  }) };
}
const args = req => ['act', '--request-json', JSON.stringify(req)];
const receipt = answers => ({ ok: true, receipt: { sequence: 17, answers }, at: 'v_done' });

function oneAct(seen, expected) {
  assert.deepEqual(seen.filter(r => r.op === 'act'), [expected]);
  assert.ok(seen.filter(r => r.op !== 'status' && r.op !== 'act').every(r => r.op === 'receipt' && r.sequence === 17));
}

test('structured proposal preserves numbered values and waits through accepted and new mail for the real receipt', async t => {
  let polls = 0;
  const f = await fixture(t, r => r.op === 'act' ? { ok: true, sent: true, sequence: 17 }
    : { ...receipt(++polls < 3 ? [{ answer: 'accepted' }] : [{ answer: 'accepted' }, { answer: 'receipt', entries: ['actual-result'] }]),
      mail: polls > 1 ? [{ id: 'new-mail', text: 'owner message', since_act: true }] : [] });
  const { answer } = await f.run(args(request));
  assert.equal(answer.phase, 'done');
  assert.deepEqual(answer.receipt.answers.at(-1), { answer: 'receipt', entries: ['actual-result'] });
  assert.equal(answer.at, 'v_done');
  oneAct(f.seen, request);
});

test('structured join preserves empty params and existing Away authority without join choreography', async t => {
  const f = await fixture(t, r => r.op === 'act' ? { ok: true, sequence: 17 } : receipt([{ answer: 'receipt' }]));
  const req = { op: 'act', verb: 'activity:join', target: 'ab-3', params: {} };
  const { answer } = await f.run(args(req), { SOULS_AWAY_TURN_ID: 'turn-test', SOULS_AWAY_GENERATION: 'generation-test' });
  assert.equal(answer.phase, 'done');
  oneAct(f.seen, { ...req, away: { turnId: 'turn-test', generation: 'generation-test' } });
  assert.ok(f.seen.filter(r => r.op === 'receipt').every(r => r.away?.turnId === 'turn-test'));
});

test('structured join without Away preserves empty params through the public process', async t => {
  const f = await fixture(t, r => r.op === 'act' ? { ok: true, sequence: 17 } : receipt([{ answer: 'receipt' }]));
  const req = { op: 'act', verb: 'activity:join', target: 'ab-3', params: {} };
  const { answer } = await f.run(args(req));
  assert.equal(answer.phase, 'done');
  oneAct(f.seen, req);
});

test('equivalent decimal and exponent spellings preserve their numeric values', async t => {
  const f = await fixture(t, r => r.op === 'act' ? { ok: true, sequence: 17 } : receipt([{ answer: 'receipt' }]));
  const raw = '{"op":"act","verb":"activity:propose","target":null,"params":{"1":[100.00,1e3,0.0012300,-42.500,0e400,1e-7,0.1]}}';
  const { answer } = await f.run(['act', '--request-json', raw]);
  assert.equal(answer.phase, 'done'); oneAct(f.seen, JSON.parse(raw));
});

test('a refused receipt with a rise hint sends no rise or retry', async t => {
  const f = await fixture(t, r => r.op === 'act' ? { ok: true, sequence: 17 }
    : { ...receipt([{ answer: 'refused', reason: 'resource-held', detail: 'stay seated' }]), try: { act: 'test:rise', then: 'activity:propose', from: 'ab-4' } });
  const { answer } = await f.run(args(request));
  assert.equal(answer.ok, false); assert.equal(answer.code, 'resource-held');
  assert.equal(answer.phase, 'refused'); oneAct(f.seen, request);
});

test('an immediate refusal sends no extra act or receipt request', async t => {
  const f = await fixture(t, () => ({ ok: false, sent: false, code: 'request-refused', try: { act: 'test:rise' } }));
  const { answer } = await f.run(args(request));
  assert.equal(answer.code, 'request-refused'); oneAct(f.seen, request);
  assert.equal(f.seen.filter(r => r.op === 'receipt').length, 0);
});

test('malformed or mixed structured actions send nothing', async t => {
  const f = await fixture(t, () => ({ ok: false, code: 'unexpected-send' }));
  const invalid = ['{', 'null', '[]', '{}',
    '{"op":"act","verb":"activity:propose","target":"ab-2","params":{"1":9007199254740993}}',
    '{"op":"act","verb":"activity:propose","target":"ab-2","params":{"1":[1e400]}}',
    ...['1e-400', '9007199254740991.1', '1.0000000000000001', '-0'].map(n => `{"op":"act","verb":"activity:propose","target":"ab-2","params":{"1":${n}}}`), JSON.stringify({ ...request, op: 'stop' }),
    JSON.stringify({ ...request, extra: true }), JSON.stringify({ ...request, params: [] }),
    JSON.stringify({ ...request, params: { named: 1 } }), JSON.stringify({ ...request, verb: 3 }),
    JSON.stringify({ ...request, target: {} })];
  for (const json of invalid) {
    const { answer } = await f.run(['act', '--request-json', json]);
    assert.equal(answer.code, 'act-request-json');
  }
  for (const extra of [['wave'], ['--now', 'moving'], ['--for', 'mail-id'], ['--request-json', JSON.stringify(request)]]) {
    const { answer } = await f.run([...args(request), ...extra]);
    assert.equal(answer.code, 'act-request-json');
  }
  assert.deepEqual(f.seen, []);
});

test('an accepted act at the wait deadline stays visibly unfinished', { timeout: 75_000 }, async t => {
  const f = await fixture(t, r => r.op === 'act' ? { ok: true, sequence: 17 } : receipt([{ answer: 'accepted' }]));
  const { answer } = await f.run(args(request));
  assert.equal(answer.stillRunning, true); assert.equal(answer.phase, 'running');
  assert.match(answer.detail, /still running.*receipt 17/);
  oneAct(f.seen, request);
});
