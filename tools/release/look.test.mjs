import { test } from 'node:test';
import assert from 'node:assert/strict';
import { movedSoul, table, verdictLine, exitCode, issueLine, setupMissing, mintTicket, askProvider, approveAt, onTheHolds, godWorld, LIMITS } from './look.mjs';
import { STANDING_WORLD } from './made-worlds.mjs';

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

/** A page as the look drives it, whose provider's script loads only once a sign-in is asked (#2516). `dialog`: the page
 *  shows its own dialog first, and only its Sign in asks. */
function fakePage({ dialog = false, loads = true } = {}) {
  const w = { Clerk: undefined, closed: 0, clicks: [] };
  const ask = () => { if (loads) w.Clerk = { loaded: true, closeSignIn: () => { w.closed++; } }; };
  const loc = (sel) => ({
    first: () => loc(sel),
    count: async () => (sel.includes('dialog') && dialog ? 1 : 0),
    click: async () => { w.clicks.push(sel); if (sel === '.account-sign-in' ? !dialog : dialog) ask(); },
  });
  const page = { locator: loc, evaluate: async (fn) => { const was = globalThis.window; globalThis.window = w; try { return fn(); } finally { globalThis.window = was; } } };
  return { page, w };
}

test('the ticket sign-in asks for the provider\'s script as a person does, then closes its form', async () => {
  // a visitor's page never loads the script: waiting for it alone failed the 0.160 look
  const plain = fakePage();
  assert.equal(plain.w.Clerk, undefined);
  assert.equal(await askProvider(plain.page, 2000), true);
  assert.deepEqual(plain.w.clicks, ['.account-sign-in']);
  assert.equal(plain.w.closed, 1, 'its sign-in form is closed, so the ticket signs in');
  const dialog = fakePage({ dialog: true });
  assert.equal(await askProvider(dialog.page, 2000), true, 'through the page\'s own dialog');
  assert.equal(dialog.w.clicks.length, 2);
  const never = fakePage({ loads: false });
  assert.equal(await askProvider(never.page, 600), false);
});

test('the Approve pressed is the shown one of the look\'s own pending card, never another request\'s', () => {
  const button = (code, { shown = true, disabled = false, state = 'pending' } = {}) => ({ dataset: { pairApprove: code }, disabled,
    getClientRects: () => (shown ? [{}] : []), closest: (sel) => (sel.includes(state) ? {} : null) });
  const doc = (...bs) => ({ querySelectorAll: () => bs });
  assert.deepEqual(approveAt('AAAA-BBBB', doc(button('AAAA-BBBB', { shown: false }), button('AAAA-BBBB'))), { i: 1, of: 2 });
  assert.equal(approveAt('AAAA-BBBB', doc(button('CCCC-DDDD'))), null, 'an earlier run\'s card is not the look\'s');
  assert.equal(approveAt('AAAA-BBBB', doc(button('AAAA-BBBB', { state: 'arriving' }))), null);
  assert.equal(approveAt('AAAA-BBBB', doc(button('AAAA-BBBB', { disabled: true }))), null);
});

test('#7741: an issue check is reported under its issue number, a failed one hides none of the others and fails no look', () => {
  const rows = [
    { part: 'first day', step: 'instruct it: a walk, seen on the page (a Soul moves)', result: 'pass', s: 9, note: 'walk sent' },
    { part: 'first day', step: 'a look from words, drawn on the page', result: 'fail', s: 60, note: 'did not change', issue: 7548 },
    { part: 'first day', step: 'climb Eden\'s ladder, seen on the holds', result: 'pass', s: 40, note: 'on the holds', issue: 7454 },
    { part: 'first day', step: 'God Mode opens: click to usable, timed', result: 'fail', s: 20, note: 'warm usable 6990 ms', issue: 7516 },
  ];
  assert.equal(exitCode(rows), 0);
  assert.equal(verdictLine(rows), 'passed');
  assert.equal(issueLine(rows), 'Issue checks (they do not fail the look): #7548 fail, #7454 pass, #7516 fail');
  const md = table('https://soul.game', rows);
  assert.match(md, /\| #7548 \| a look from words, drawn on the page \| \*\*FAIL\*\* \|/);
  assert.match(md, /\| #7454 \| climb Eden's ladder, seen on the holds \| pass \|/);
  assert.match(md, /\| #7516 \| God Mode opens: click to usable, timed \| \*\*FAIL\*\* \| 20 \| warm usable 6990 ms \|/);
  assert.equal(issueLine(rows.slice(0, 1)), null, 'no issue line without issue checks');
  assert.equal(exitCode([...rows, { part: 'first day', step: 'see the Soul', result: 'fail' }]), 1, 'a first-day step still fails the look');
});

test('#7454: the climb is seen when the drawn feet reach the line\'s first hold, wherever the Soul set out from', () => {
  // Eden's ladder's first hold is 0.37 m above its floor; a barn floor at 0.1 m puts it at 0.47 m
  assert.equal(onTheHolds(0.1, 0.47), false, 'at the ladder\'s foot');
  assert.equal(onTheHolds(0.43, 0.47), true, 'within a tick\'s blend of the first hold');
  assert.equal(onTheHolds(2.08, 0.47), true, 'at the top');
  assert.equal(onTheHolds(0.89, 0.47), true, 'seated on the top: drawn from a raised point');
  assert.equal(onTheHolds(null, 0.47), false, 'not drawn');
  assert.equal(onTheHolds(1, null), false, 'no line');
  assert.ok(LIMITS.climbDrawn > 0 && LIMITS.climbDrawn < LIMITS.climb, 'the drawing has its own time after the walk');
});

test('#8017: the God Mode row opens a world the test person owns, the standing one before others; owning none is unproved', () => {
  const mine = (...names) => ({ status: 200, body: { worlds: names.map((name) => ({ name })) } });
  assert.deepEqual(godWorld('eden', mine()), { unproved: 'the test person owns no world' }, 'a missing fixture, never a fail');
  assert.deepEqual(godWorld('eden', mine('walk-0152', STANDING_WORLD)), { at: STANDING_WORLD, owned: true });
  assert.deepEqual(godWorld('eden', mine('walk-0152')), { at: 'walk-0152', owned: true });
  assert.deepEqual(godWorld('eden', mine(STANDING_WORLD, 'eden')), { at: 'eden', owned: true }, 'the look\'s world when it owns it');
  assert.deepEqual(godWorld('eden', { status: 404, body: null }), { at: 'eden', owned: false }, 'a local world serves no list');
});
