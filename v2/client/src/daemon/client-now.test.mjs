// The ordinary read paths expose a real UTC observation, separately from replica sequence/age. A disconnected
// daemon needs no world, model, dispatcher or scheduled job; pending's existing wait proves assembly-time sampling.
import { strict as assert } from 'node:assert';
import { randomBytes } from 'node:crypto';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { after, before, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { DEFAULT_PKG, call, request } from './client.mjs';
import { runtimeOf } from '../home/home.mjs';

const repo = resolve(dirname(fileURLToPath(import.meta.url)), '../../../..');
const scratch = join(repo, '.local');
mkdirSync(scratch, { recursive: true });
const dir = mkdtempSync(join(scratch, 'client-now-'));
const home = join(dir, '.souls'), soul = 's_clientnowtest';
const pkg = process.env.SOULS_REPLICA_PKG ?? DEFAULT_PKG;
let socket;

before(async () => {
  mkdirSync(home);
  writeFileSync(join(home, 'config.json'), JSON.stringify({ worlds: { test: { gateway: 'ws://127.0.0.1:1/v2/ws' } } }));
  writeFileSync(join(home, 'credentials.json'), JSON.stringify({ souls: { [soul]: { test: {
    token: `soul-${'5c'.repeat(16)}-2.${randomBytes(32).toString('hex')}`,
  } } } }), { mode: 0o600 });
  socket = runtimeOf(home, soul).socket;
  assert.equal((await call(home, soul, { op: 'status' }, { pkg })).ok, true);
});

after(async () => {
  if (socket) await request(socket, { op: 'stop' }).catch(() => {});
  rmSync(dir, { recursive: true, force: true });
});

async function timed(req) {
  const before = Date.now(), out = await request(socket, req), after = Date.now();
  assert.equal(typeof out.clientNowUtc, 'string', 'a labelled UTC clock is available to an ordinary reader');
  assert.match(out.clientNowUtc, /^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d\.\d{3}Z$/);
  const sampled = Date.parse(out.clientNowUtc);
  assert.ok(Number.isFinite(sampled));
  assert.ok(sampled >= before && sampled <= after, 'sampled during this response, rather than at daemon start');
  return { out, sampled, before };
}

test('look and pending expose UTC without changing the replica sequence or age', async () => {
  for (const req of [{ op: 'look' }, { op: 'pending', list: true, within: 0 }]) {
    const { out } = await timed(req);
    assert.equal(out.ok, true);
    assert.equal(out.at, 0, 'the empty copy still has replica sequence zero');
    assert.equal(typeof out.age, 'number');
    assert.equal(out.stale, true, 'a current client clock does not make the disconnected copy current');
  }
});

test('pending samples UTC after its existing wait, for both the listing and nonconsuming check', async () => {
  for (const list of [false, true]) {
    const { out, sampled, before } = await timed({ op: 'pending', list, within: 200 });
    assert.ok(sampled >= before + 200, 'the clock is sampled after pending finishes waiting');
    if (list) assert.equal(out.at, 0);
    else {
      assert.equal(out.due, false);
      assert.equal('at' in out, false, 'the scheduler check gains no fabricated replica sequence');
    }
  }
});

test('unattended pending and look carry the same observation without consuming their claimed intention', async () => {
  const ask = req => request(socket, req);
  await ask({ op: 'wake', do: 'add', rule: { when: { event: 'test:appointment' }, why: 'Check the owner intention' } });
  await ask({ op: 'event', event: { name: 'test:appointment' } });
  await ask({ op: 'away', do: 'mode', enabled: true, generation: 'g-clock' });
  const wakeIds = (await ask({ op: 'away', do: 'snapshot' })).pending.map(w => w.wakeId);
  assert.equal(wakeIds.length, 1);
  await ask({ op: 'away', do: 'claim', generation: 'g-clock', turnId: 't-clock', wakeIds });
  const away = { generation: 'g-clock', turnId: 't-clock' };
  for (const op of ['pending', 'look']) {
    const { out } = await timed({ op, list: true, away });
    assert.equal(out.ok, true);
    assert.equal(out.at, 0);
    assert.deepEqual(out.wakes.map(w => w.wakeId), wakeIds);
    assert.equal(out.wakes[0].intention.words, 'Check the owner intention');
  }
  assert.deepEqual((await ask({ op: 'away', do: 'snapshot' })).pending.map(w => w.wakeId), wakeIds);
});
