import { test } from 'node:test';
import assert from 'node:assert/strict';
import { movedSoul, table, verdictLine, exitCode, setupMissing, mintTicket } from './look.mjs';

test('a Soul moves: a step on the ground, or a walk begun; a turn on the spot or a new Soul is not one', () => {
  const a = [{ id: 's1', name: 'Ada', p: [0, 0, 0], doing: 'standing' }];
  assert.equal(movedSoul(a, [{ ...a[0], p: [0.5, 0, 0] }]), 'Ada');
  assert.equal(movedSoul(a, [{ ...a[0], p: [0.1, 2, 0.1] }]), null);   // up (a seat), not along the ground
  assert.equal(movedSoul(a, [{ ...a[0], doing: 'walking to the fountain' }]), 'Ada');
  assert.equal(movedSoul(a, [{ id: 's2', name: 'Bo', p: [9, 0, 9], doing: 'walking' }]), null);
  assert.equal(movedSoul(a, [{ ...a[0], p: [0.5, 0, 0] }], 1), null);
});

test('the table names each step with its seconds, and the verdict names the failed steps', () => {
  const rows = [
    { part: 'look', step: 'the home page draws', result: 'pass', s: 3.5, note: 'hero | 7 worlds' },
    { part: 'look', step: 'a world draws (/w/eden/)', result: 'fail', s: 0, note: 'net::ERR_NAME_NOT_RESOLVED' },
    { part: 'look', step: 'a Soul moves', result: 'unproved', s: 30, note: 'none moved' },
    { part: 'first day', step: 'all', result: 'not set up', s: null, note: 'CLERK_SECRET_KEY not set' },
  ];
  const md = table('https://wrong.invalid', rows);
  assert.match(md, /FAILED at look: a world draws \(\/w\/eden\/\)/);
  assert.match(md, /\| look \| the home page draws \| pass \| 3.5 \| hero \/ 7 worlds \|/);
  assert.match(md, /\| look \| a world draws \(\/w\/eden\/\) \| \*\*FAIL\*\* \| 0 \|/);
  assert.equal(exitCode(rows), 1);
  assert.equal(exitCode(rows.filter((r) => r.result !== 'fail')), 0, 'unproved and not set up do not fail the look');
  assert.equal(verdictLine(rows.filter((r) => r.result !== 'fail')), 'passed');
});

test('the ticket sign-in names what is not set up, never the values', () => {
  assert.deepEqual(setupMissing({}), ['CLERK_SECRET_KEY', 'SIM_FIRST_DAY_USER']);
  assert.deepEqual(setupMissing({ CLERK_SECRET_KEY: 'x' }), ['SIM_FIRST_DAY_USER']);
  assert.deepEqual(setupMissing({ CLERK_SECRET_KEY: 'x', SIM_FIRST_DAY_USER: 'u' }), []);
});

test('a sign-in token is asked of the provider for the test person; a refusal never carries the key', async () => {
  const asked = [];
  const ok = async (url, init) => { asked.push({ url, init }); return { ok: true, status: 200, json: async () => ({ token: 't-1' }) }; };
  assert.equal(await mintTicket({ secret: 'sk_test_secret', user: 'user_1', request: ok }), 't-1');
  assert.equal(asked[0].url, 'https://api.clerk.com/v1/sign_in_tokens');
  assert.equal(asked[0].init.headers.authorization, 'Bearer sk_test_secret');
  assert.deepEqual(JSON.parse(asked[0].init.body), { user_id: 'user_1', expires_in_seconds: 600 });
  const no = async () => ({ ok: false, status: 422, json: async () => ({ errors: [{ code: 'resource_not_found' }] }) });
  await assert.rejects(mintTicket({ secret: 'sk_test_secret', user: 'nobody', request: no }), (e) => /422 resource_not_found/.test(e.message) && !e.message.includes('sk_test'));
});
