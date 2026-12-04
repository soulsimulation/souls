// The away bell (#5864) at the edge: one command registers, one removes, status words for each gateway result.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { awayCommand } from './away.mjs';
import { bellUrl, bellView } from './bell.mjs';

const soul = 's_bell-test';
const run = (args, ask) => awayCommand(['bell', ...args], { home: '/nonexistent-home', souls: [soul, 's_other'], ask });

test('register: one command, the key shown once, the gateway result in plain words', async () => {
  const asked = [];
  const r = await run(['https://agent.example/bell', '--soul', soul], async (s, req) => {
    asked.push([s, req]);
    return { ok: true, key: 'k'.repeat(64), bell: { url: req.url, state: 'registered', at: 1, sent: { hour: 0, day: 0 } } };
  });
  assert.deepEqual(asked, [[soul, { op: 'bell', url: 'https://agent.example/bell' }]]);
  assert.equal(r.ok, true);
  assert.equal(r.key, 'k'.repeat(64));
  assert.equal(r.bell.reason, null);
  assert.match(r.bell.say, /Registered/);
  assert.match(r.how, /X-Souls-Bell: sha256=/);
});

test('remove: away bell off sends null and says the words wait as before', async () => {
  let req;
  const r = await run(['off', '--soul', soul], async (_, q) => { req = q; return { ok: true, bell: null }; });
  assert.deepEqual(req, { op: 'bell', url: null });
  assert.equal(r.ok, true);
  assert.equal(r.bell, null);
  assert.equal(r.key, undefined);
});

test('nothing is sent for a bad address, a missing Soul, or two Souls unnamed; refusals pass through', async () => {
  const never = async () => assert.fail('no daemon request');
  assert.equal((await run(['ftp://x', '--soul', soul], never)).code, 'bell-url-invalid');
  assert.equal((await run(['https://agent.example/bell'], never)).code, 'away-bell-usage');
  assert.equal((await run(['https://agent.example/bell', '--soul', 's_nobody'], never)).code, 'away-bell-usage');
  const refused = await run(['https://10.0.0.2/x', '--soul', soul], async () => ({ ok: false, code: 'bell-url-private', say: 'refused' }));
  assert.deepEqual([refused.ok, refused.code], [false, 'bell-url-private']);
  const silent = await run(['https://agent.example/bell', '--soul', soul], async () => ({ ok: false, code: 'bell-unconfirmed' }));
  assert.equal(silent.code, 'bell-unconfirmed');
});

test('status words: failures are a plain reason, the words always wait', () => {
  const at = Date.UTC(2026, 11, 4, 1, 2, 3);
  const of = (state) => bellView({ url: 'https://agent.example/bell', state, at, sent: { hour: 1, day: 2 } });
  assert.equal(bellView(null), null);
  assert.equal(of('ok').reason, null);
  for (const [state, reason] of [['unreachable', 'bell-unreachable'], ['refused 404', 'bell-refused'], ['wake-budget-exhausted', 'bell-budget-exhausted']]) {
    const v = of(state);
    assert.equal(v.reason, reason, state);
    assert.match(v.say, /wait in the kept inbox/);
  }
  assert.match(of('refused 404').say, /404 at 2026-12-04T01:02:03/);
  assert.deepEqual(of('ok').sent, { hour: 1, day: 2 });
  assert.equal(bellView({ refused: 'bell-url-private' }), null, 'a refusal is not a registration');
  assert.equal(bellUrl('https://u:p@agent.example/'), null);
  assert.equal(bellUrl('https://agent.example/a b'), null);
});
