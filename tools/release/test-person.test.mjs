import { test } from 'node:test';
import assert from 'node:assert/strict';
import { signInByTicket, retireNamed, useTicket } from './test-person.mjs';
import { namesOf, toApprove } from './approve-pairs.mjs';

test('#8027: a ticket sign-in without its settings names them and opens nothing; a refused ticket never names the key', async () => {
  const page = { goto: () => assert.fail('no page is opened without the settings') };
  assert.match(await signInByTicket(page, 'https://soul.game/', { env: {} }), /^CLERK_SECRET_KEY and SIM_FIRST_DAY_USER not set: .*GitHub/);
  const refused = async () => ({ ok: false, status: 401, json: async () => ({ errors: [{ code: 'authentication_invalid' }] }) });
  const why = await signInByTicket(page, 'https://soul.game/', { env: { CLERK_SECRET_KEY: 'sk_live_secret', SIM_FIRST_DAY_USER: 'user_1' }, request: refused });
  assert.equal(why, 'the provider refused a sign-in token (401 authentication_invalid)');
});

test('#8291: a ticket signs in on the home page as on a world page: its own Sign in, then its own account button', async () => {
  for (const [signIn, account] of [['.account-sign-in', 'summary.account-avatar'], ['.lh-signin', '.lh-avatar']]) {
    const w = { Clerk: undefined };
    const own = (sel, mine) => sel.split(',').map((s) => s.trim()).includes(mine);
    const page = {
      locator: (sel) => ({ first() { return this; }, count: async () => 0,
        click: async () => { if (!own(sel, signIn)) throw new Error('locator.click: Timeout 15000ms exceeded');
          w.Clerk = { loaded: true, closeSignIn() {}, setActive: async () => {}, client: { signIn: { create: async () => ({ status: 'complete', createdSessionId: 's' }) } } }; } }),
      evaluate: async (fn, arg) => { const was = globalThis.window; globalThis.window = w; try { return await fn(arg); } finally { globalThis.window = was; } },
      reload: async () => {},
      waitForSelector: async (sel) => { if (!own(sel, account)) throw new Error('timeout'); },
    };
    assert.equal(await useTicket(page, 'ticket'), null, `signed in where ${signIn} is the page's Sign in`);
  }
});

test('#8027: every Soul of the walk\'s name is retired, its own request declined, and the account checked after', async () => {
  let souls = [{ soul: 'a', name: 'Juniper' }, { soul: 'b', name: 'Juniper' }, { soul: 'c', name: 'Other' }];
  const asked = [];
  const account = async (path, body) => {
    asked.push(path);
    if (path === '/v1/pair/decline') return { status: 200 };
    if (path === '/v1/account/souls') return { status: 200, body: { souls } };
    if (path === '/v1/account/souls/retire') { souls = souls.filter((s) => s.soul !== body.soul); return { status: 200 }; }
    return { status: 404 };
  };
  assert.deepEqual(await retireNamed(account, 'Juniper', { code: 'ABCD-EFGH' }), { result: 'pass', note: 'retired 2; the account lists no Juniper; its unanswered request declined' });
  assert.deepEqual(souls.map((s) => s.name), ['Other']);
  assert.equal(asked[0], '/v1/pair/decline');
  // a Soul the directory will not retire is named as left
  const stuck = async (path) => (path === '/v1/account/souls' ? { status: 200, body: { souls: [{ soul: 'x', name: 'Juniper' }] } } : { status: 409 });
  assert.deepEqual(await retireNamed(stuck, 'Juniper'), { result: 'fail', note: 'retired 0; 1 left on the account' });
});

test('the pairing approver presses only the cards whose names it was given, once each', () => {
  const wanted = namesOf(' Ada, bram ,Ada,');
  assert.deepEqual(wanted, ['ada', 'bram']);
  const cards = [{ code: '1', name: 'Ada' }, { code: '2', name: 'Cleo' }, { code: '3', name: 'Bram' }];
  assert.deepEqual(toApprove(cards, wanted, new Set()).map((c) => c.code), ['1', '3']);
  assert.deepEqual(toApprove(cards, wanted, new Set(['ada'])).map((c) => c.code), ['3']);
});

test('#8027: a still is public signed out, or signed in with the account menu masked, never with the account\'s name elsewhere', async () => {
  const { accountShown } = await import('../first-day/page.mjs');
  const doc = ({ title, menu, body }) => ({
    querySelector: (s) => (s === 'summary.account-avatar' && title !== undefined ? { getAttribute: () => title } : null),
    querySelectorAll: () => (menu === undefined ? [] : [{ textContent: menu }]),
    body: { textContent: body },
  });
  assert.deepEqual(accountShown(doc({ body: 'Eden Sign in' })), { label: null, elsewhere: false });
  assert.deepEqual(accountShown(doc({ title: 'Your account', menu: '', body: 'Eden' })), { label: null, elsewhere: false });
  assert.deepEqual(accountShown(doc({ title: 'Tess Tester', menu: 'Tess Tester Sign out', body: 'Eden Tess Tester Sign out' })), { label: 'Tess Tester', elsewhere: false });
  assert.deepEqual(accountShown(doc({ title: 'Tess Tester', menu: 'Tess Tester Sign out', body: 'Eden Tess Tester Sign out. Owner: Tess Tester' })), { label: 'Tess Tester', elsewhere: true });
});
