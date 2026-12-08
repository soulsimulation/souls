// front-check.mjs's sign-in and domains points (#4972) against stubbed answers: soul.game is the sign-in home, and each
// older domain redirects with the path and query kept.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { frontCheck } from './front-check.mjs';

const PUB = 'https://soul.game', ISSUER = 'https://clerk.soul.game';
const answer = (status, body, headers = {}) => new Response(body === null ? null : JSON.stringify(body), { status, headers: { 'content-type': 'application/json', ...headers } });

function site({ origin = PUB, issuer = ISSUER, configIssuer = issuer, redirect = {} } = {}) {
  return async (url, init = {}) => {
    const u = new URL(url), method = init.method ?? 'GET';
    if (u.origin === PUB && u.pathname === '/__sim/worlds.json') return answer(200, { worlds: [], auth: { provider: 'clerk', clerkIssuer: issuer, authenticationOrigin: origin } });
    if (u.origin === PUB && u.pathname === '/v1/auth/config') return answer(200, { authProvider: 'clerk', clerkIssuer: configIssuer });
    const status = redirect[`${method} ${u.origin}`] ?? (method === 'POST' ? 308 : 301);
    return status ? new Response(null, { status, headers: { location: PUB + u.pathname + u.search } }) : answer(404, null);
  };
}
const check = (fetchImpl, points) => frontCheck({ v2: 'eden', points, fetchImpl });

test('sign-in: passes when the list names the public origin and /v1/auth/config answers its issuer', async () => {
  const r = await check(site(), ['sign-in']);
  assert.deepEqual(r.problems, []);
});

test('sign-in: another sign-in home, or a different issuer, is a problem', async () => {
  const other = await check(site({ origin: 'https://sim.eden.art' }), ['sign-in']);
  assert.match(other.problems.join('\n'), /names https:\/\/sim\.eden\.art authenticationOrigin, want https:\/\/soul\.game/);
  const none = await check(site({ origin: '' }), ['sign-in']);
  assert.match(none.problems.join('\n'), /names no authenticationOrigin/);
  const issuer = await check(site({ configIssuer: 'https://clerk.eden.art' }), ['sign-in']);
  assert.match(issuer.problems.join('\n'), /issuer https:\/\/clerk\.eden\.art, want the list's \(https:\/\/clerk\.soul\.game\)/);
});

test('domains: sim.eden.art and souls.game are the old domains; GET and HEAD may be 301 or 308, POST 308', async () => {
  const r = await check(site({ redirect: { 'GET https://souls.game': 308, 'HEAD https://souls.game': 308 } }), ['domains']);
  assert.deepEqual(r.problems, []);
  assert.deepEqual(r.seen.map((s) => s.split(' ')[2].replace(/^(https:\/\/[^/]+).*/, '$1')).filter((v, i, a) => a.indexOf(v) === i), ['https://sim.eden.art', 'https://souls.game']);
});

test('domains: a POST that is not redirected, or a 302, is a problem', async () => {
  const r = await check(site({ redirect: { 'POST https://souls.game': 0, 'GET https://sim.eden.art': 302 } }), ['domains']);
  assert.equal(r.problems.length, 2);
  assert.match(r.problems.join('\n'), /POST https:\/\/souls\.game\/w\/x\/v1\/front-check: 404 no location, want 308/);
  assert.match(r.problems.join('\n'), /GET https:\/\/sim\.eden\.art\/w\/eden\/\?view=map&x=1: 302 .*, want 301 or 308/);
});

test('poster: a page gets back in a moment (503, Retry-After, no-store) and an API path JSON naming retry; a bare 502 is a problem', async () => {
  const stopped = (bare) => async (url) => {
    const u = new URL(url);
    if (bare) return new Response(null, { status: 502 });
    if (u.pathname === '/v1/worlds') return answer(502, { refused: 'upstream-unavailable', retry: 5 }, { 'retry-after': '5' });
    return new Response('<h1>Back in a moment</h1>', { status: 503, headers: { 'content-type': 'text/html', 'retry-after': '5', 'cache-control': 'no-store' } });
  };
  const ok = await frontCheck({ points: ['poster'], stopped: '/w/eden/', fetchImpl: stopped(false) });
  assert.deepEqual(ok.problems, []);
  const bare = await frontCheck({ points: ['poster'], stopped: '/w/eden/', fetchImpl: stopped(true) });
  assert.equal(bare.problems.length, 2);
  assert.match(bare.problems.join('\n'), /want 503 "back in a moment"/);
  assert.match(bare.problems.join('\n'), /want JSON naming retry/);
});
