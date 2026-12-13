// front-check.mjs's sign-in and domains points (#4972) against stubbed answers: soul.game is the sign-in home, and each
// older domain redirects with the path and query kept.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { frontCheck } from './front-check.mjs';

const PUB = 'https://soul.game', ISSUER = 'https://clerk.soul.game';
const answer = (status, body, headers = {}) => new Response(body === null ? null : JSON.stringify(body), { status, headers: { 'content-type': 'application/json', ...headers } });

function site({ origin = PUB, issuer = ISSUER, configIssuer = issuer, redirect = {}, ours = [] } = {}) {
  return async (url, init = {}) => {
    const u = new URL(url), method = init.method ?? 'GET';
    if (u.origin === PUB && u.pathname === '/__sim/worlds.json') return answer(200, { worlds: [], auth: { provider: 'clerk', clerkIssuer: issuer, authenticationOrigin: origin } });
    if (u.origin === PUB && u.pathname === '/v1/auth/config') return answer(200, { authProvider: 'clerk', clerkIssuer: configIssuer });
    const status = redirect[`${method} ${u.origin}`] ?? (method === 'POST' ? 308 : 301);
    const mark = ours.includes(u.origin) ? { 'x-souls-redirect': 'old-domain' } : {};
    return status ? new Response(null, { status, headers: { location: PUB + u.pathname + u.search, ...mark } }) : answer(404, null, mark);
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

test('domains: a transport failure gets one more attempt and a permanent failure fails the check', async () => {
  const old = 'https://souls.game', url = `${old}/w/x/v1/front-check`;
  const good = site({ ours: [old] });
  for (const permanent of [false, true]) {
    let calls = 0;
    const fetchImpl = (at, init) => {
      if (at === url && (++calls === 1 || permanent)) throw new TypeError('fetch failed');
      return good(at, init);
    };
    const result = await frontCheck({ old: [old], points: ['domains'], retryMs: 1, fetchImpl });
    assert.equal(calls, 2);
    assert.equal(result.pass, !permanent);
    assert.deepEqual(result.requests.find((r) => r.url === url), {
      method: 'POST', url, attempts: 2, status: permanent ? null : 308,
    });
    if (permanent) assert.match(result.problems[0], /fetch failed after 2 attempts/);
  }
});

test('domains: a POST that is not redirected, or a 302, is a problem when the answers are our front door\'s', async () => {
  const r = await check(site({ redirect: { 'POST https://souls.game': 0, 'GET https://sim.eden.art': 302 }, ours: ['https://souls.game', 'https://sim.eden.art'] }), ['domains']);
  assert.equal(r.problems.length, 2);
  assert.match(r.problems.join('\n'), /POST https:\/\/souls\.game\/w\/x\/v1\/front-check: 404 no location, want 308/);
  assert.match(r.problems.join('\n'), /GET https:\/\/sim\.eden\.art\/w\/eden\/\?view=map&x=1: 302 .*, want 301 or 308/);
});

test('domains: a domain whose answers are not our front door\'s (0.162: souls.game GET 308, POST 404) is the warning domains.not-ours, not a problem', async () => {
  const r = await check(site({ redirect: { 'GET https://souls.game': 308, 'HEAD https://souls.game': 308, 'POST https://souls.game': 0 } }), ['domains']);
  assert.deepEqual(r.problems, []);
  assert.equal(r.warnings.length, 1);
  assert.match(r.warnings[0], /^domains: domains\.not-ours: https:\/\/souls\.game does not reach this host's front door yet .*#4972\): POST https:\/\/souls\.game\/w\/x\/v1\/front-check: 404 no location, want 308/);
  // the same answers from our front door (souls-game.caddy marks them) are a problem
  const ours = await check(site({ redirect: { 'POST https://souls.game': 0 }, ours: ['https://souls.game'] }), ['domains']);
  assert.deepEqual(ours.warnings, []);
  assert.match(ours.problems.join('\n'), /POST https:\/\/souls\.game\/w\/x\/v1\/front-check: 404 no location, want 308/);
});

test('domains: our front door\'s answers (souls-game.caddy marks them) are named so in what was seen', async () => {
  const r = await check(site({ ours: ['https://souls.game'] }), ['domains']);
  assert.deepEqual(r.problems, []);
  assert.ok(r.seen.filter((l) => l.includes('https://souls.game')).every((l) => l.endsWith('(our front door)')), r.seen.join('\n'));
});

test('domains: souls-game.caddy marks every answer as our front door\'s', () => {
  const file = readFileSync(new URL('./proxy/souls-game.caddy', import.meta.url), 'utf8');
  assert.match(/^https:\/\/souls\.game \{\n(\t[^\n]*\n)*?\theader X-Souls-Redirect /m.exec(file)?.[0] ?? '', /X-Souls-Redirect/);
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

// #6339: the points that read soul.game after a release: every listed world's agent paths, the client's files, a Soul's
// feedback and reports and the connector's card; and a run without --today is whole.
const PATHS = ['ws', 'creator-token', 'creator-upload', 'creator-edit', 'creator-helper', 'entries', 'kinds', 'uploads', `uploads/1220${'0'.repeat(64)}`];
const stamped = (status, body, sys) => answer(status, body, sys ? { 'x-souls-system': sys } : {});
function world({ worlds = ['eden', 'hamlet'], gateway = () => null, version = '0.4.2', skill = version, files = ['soul.mjs', 'skill.md'], feedback, card = 200, stamp = 'today' } = {}) {
  const asked = [];
  const fetchImpl = async (url, init = {}) => {
    const u = new URL(url), p = u.pathname;
    asked.push(`${init.method ?? 'GET'} ${p}`);
    if (p === '/__sim/worlds.json') return answer(200, { worlds: [...worlds.map((slug) => ({ slug })), { slug: 'hidden', unlisted: true }] });
    let m = /^\/w\/([^/]+)\/v2\/(.+)$/.exec(p);
    if (m) return gateway(m[1], m[2]) ?? stamped(401, { refused: 'token.refused' }, 'v2');
    if (p === '/w/eden/v1/config') return answer(200, { soulClient: { version, files: files.map((name) => ({ name, version })) } });
    if (p === '/w/eden/v1/bootstrap') return answer(200, { world: 'eden', stream: '/s/w/abc/everyone/' });
    if (p === '/w/eden/skill.md') return new Response(`---\nname: souls\nmetadata:\n  version: "${skill}"\n---\n`, { status: 200 });
    if (/^\/w\/eden\/[^/]+$/.test(p) && files.some((f) => p.endsWith(`/${f}`))) return new Response(null, { status: 200 });
    if (/^\/v1\/agent\/(feedback|reports)$/.test(p)) return feedback ? feedback(p) : stamped(405, { refused: 'method' }, 'v2');
    if (/^\/v1\/worlds\//.test(p)) return stamped(405, { refused: 'method' }, 'v2');
    if (p === '/.well-known/mcp/server.json') return stamped(card, card === 200 ? { name: 'souls' } : { code: 'mcp.not-here' }, card === 200 ? 'v2' : stamp);
    if (p.startsWith('/s/')) return stamped(200, null, 'v2');
    return stamped(404, { ok: false, code: 'not-found' }, stamp);
  };
  return { fetchImpl, asked };
}
const newEngine = () => stamped(404, { ok: false, code: 'world.new-engine', message: 'This world uses the new engine.' }, 'today');

test('agents: every listed world (not an unlisted one) and every gateway path of front-paths.json, answered by the new system, passes', async () => {
  const site = world();
  const r = await frontCheck({ v2: 'eden', points: ['agents'], fetchImpl: site.fetchImpl });
  assert.deepEqual(r.problems, []);
  for (const slug of ['eden', 'hamlet']) for (const path of PATHS) assert.ok(site.asked.includes(`GET /w/${slug}/v2/${path}`), `${slug} ${path}`);
  assert.ok(!site.asked.some((a) => a.includes('/w/hidden/')));
});

test('agents: a world whose front-door line is missing passes as relayed; world.new-engine names the world and the path', async () => {
  const relayed = world({ gateway: (slug) => (slug === 'hamlet' ? stamped(401, { refused: 'token.refused' }, 'today') : null) });
  const ok = await frontCheck({ v2: 'eden', points: ['agents'], fetchImpl: relayed.fetchImpl });
  assert.deepEqual(ok.problems, []);
  assert.ok(ok.seen.some((s) => /^agents: relayed, the front door has no line for hamlet\b/.test(s)), ok.seen.join('\n'));
  assert.ok(!ok.seen.some((s) => /no line for eden/.test(s)));
  const off = world({ gateway: (slug, path) => (slug === 'hamlet' && path === 'kinds' ? newEngine() : null) });
  const r = await frontCheck({ v2: 'eden', points: ['agents'], fetchImpl: off.fetchImpl });
  assert.equal(r.problems.length, 1);
  assert.match(r.problems[0], /^agents: \/w\/hamlet\/v2\/kinds answered 404 world\.new-engine from today/);
});

test('agents: --worlds overrides the list, a 5xx is final, and no answer uses two attempts', async () => {
  const down = world({ gateway: (slug, path) => (path === 'entries' ? stamped(502, null, 'v2') : path === 'ws' ? (() => { throw Error('socket hang up'); })() : null) });
  const r = await frontCheck({ points: ['agents'], worlds: ['eden'], retryMs: 1, fetchImpl: down.fetchImpl });
  assert.equal(r.problems.length, 2);
  assert.ok(!down.asked.includes('GET /__sim/worlds.json'));
  assert.equal(down.asked.filter((a) => a === 'GET /w/eden/v2/entries').length, 1);
  assert.equal(down.asked.filter((a) => a === 'GET /w/eden/v2/ws').length, 2);
  assert.match(r.problems.join('\n'), /\/w\/eden\/v2\/ws: no answer \(socket hang up after 2 attempts\)/);
  assert.match(r.problems.join('\n'), /\/w\/eden\/v2\/entries answered 502/);
});

test("agents: the launcher's own not-found for a path is a problem, but an unknown upload's 404 from the gateway is not", async () => {
  const site = world({ gateway: (slug, path) => (path.startsWith('uploads/') ? stamped(404, null, 'v2') : path === 'entries' ? stamped(404, { ok: false, code: 'not-found' }, 'today') : null) });
  const r = await frontCheck({ points: ['agents'], worlds: ['eden'], fetchImpl: site.fetchImpl });
  assert.equal(r.problems.length, 1);
  assert.match(r.problems[0], /\/w\/eden\/v2\/entries answered 404 not-found from today, want the world's gateway/);
});

test("agents: a missing upload-list route fails even when individual upload paths reach the gateway", async () => {
  const site = world({ gateway: (_slug, path) => path === 'uploads' ? newEngine() : path.startsWith('uploads/') ? stamped(404, null, 'v2') : null });
  const r = await frontCheck({ points: ['agents'], worlds: ['eden'], fetchImpl: site.fetchImpl });
  assert.equal(r.problems.length, 1);
  assert.match(r.problems[0], /\/w\/eden\/v2\/uploads answered 404 world.new-engine from today/);
});

test("files: every name in soulClient.files answers 200 and skill.md names the client's version", async () => {
  assert.deepEqual((await frontCheck({ v2: 'eden', points: ['files'], fetchImpl: world().fetchImpl })).problems, []);
  const base = world().fetchImpl;
  let configAttempts = 0;
  const recovered = await frontCheck({ v2: 'eden', points: ['files'], retryMs: 1, fetchImpl: (url, init) => {
    if (new URL(url).pathname.endsWith('/v1/config') && ++configAttempts === 1) throw new TypeError('fetch failed');
    return base(url, init);
  } });
  assert.equal(recovered.pass, true);
  assert.equal(recovered.requests[0].attempts, 2);
  const gone = await frontCheck({ v2: 'eden', points: ['files'], fetchImpl: (url, init) => (new URL(url).pathname === '/w/eden/soul.mjs' ? newEngine() : base(url, init)) });
  assert.match(gone.problems.join('\n'), /\/w\/eden\/soul\.mjs answered 404 from today, want 200/);
  const old = await frontCheck({ v2: 'eden', points: ['files'], fetchImpl: world({ skill: '0.3.9' }).fetchImpl });
  assert.match(old.problems.join('\n'), /skill\.md names version 0\.3\.9 \(200\), want 0\.4\.2/);
});

test("directory: feedback and reports are the directory's; a not-found is a warning while nothing is stamped, a problem after; the card is 200", async () => {
  assert.deepEqual((await frontCheck({ points: ['directory'], fetchImpl: world().fetchImpl })).problems, []);
  const launcher = (sys) => world({ feedback: () => stamped(404, { ok: false, code: 'not-found' }, sys) }).fetchImpl;
  const before = await frontCheck({ points: ['directory'], fetchImpl: launcher(null) });
  assert.deepEqual(before.problems, []);
  assert.equal(before.warnings.length, 2);
  assert.match(before.warnings.join('\n'), /\/v1\/agent\/feedback answered 404 .*never installed, #6004/);
  const after = await frontCheck({ points: ['directory'], fetchImpl: launcher('today') });
  assert.equal(after.problems.length, 2);
  assert.match(after.problems.join('\n'), /\/v1\/agent\/reports answered 404 from today/);
  const card = await frontCheck({ points: ['directory'], fetchImpl: world({ card: 404 }).fetchImpl });
  assert.match(card.problems.join('\n'), /the connector's card \/\.well-known\/mcp\/server\.json answered 404/);
});

test('without --today: worlds, headers, robots and gateway skip the old-engine half and never ask for /w/undefined/', async () => {
  const site = world();
  const r = await frontCheck({ v2: 'eden', points: ['worlds', 'headers', 'robots', 'gateway'], fetchImpl: site.fetchImpl });
  assert.ok(!site.asked.some((a) => a.includes('undefined')), site.asked.join('\n'));
  assert.ok(!r.problems.some((p) => /--today/.test(p)), r.problems.join('\n'));
  assert.ok(r.seen.includes('worlds: no --today world named, its half skipped'));
});

test("stream: read from the v2 world's bootstrap when --stream is not given; list: /v1/account/* is the directory's on production", async () => {
  const site = world();
  const s = await frontCheck({ v2: 'eden', points: ['stream'], fetchImpl: site.fetchImpl });
  assert.deepEqual(s.problems, []);
  assert.ok(site.asked.includes('GET /s/w/abc/everyone/pointer'), site.asked.join('\n'));
  const l = await frontCheck({ points: ['list'], fetchImpl: site.fetchImpl });
  assert.match(l.problems.join('\n'), /\/v1\/account\/session answered 404 from today, want the directory's \(v2\)/);
});

// #7033: the site has no public /v1/worlds (the launcher asks the directory's list on loopback); `list` and `headers`
// read the page's own list, /__sim/worlds.json, and a 404 there is a problem.
test('list and headers: the world list is /__sim/worlds.json, never /v1/worlds', async () => {
  const run = (listStatus) => {
    const asked = [];
    const fetchImpl = async (url, init = {}) => {
      const p = new URL(url).pathname;
      asked.push(p);
      const today = { 'x-souls-system': 'today', 'x-robots-tag': 'noindex, nofollow', 'x-frame-options': 'DENY' };
      if (p === '/__sim/worlds.json') return answer(listStatus, listStatus === 200 ? { worlds: [] } : { ok: false, code: 'not-found' }, today);
      if (p.startsWith('/v1/account/')) return answer(401, { refused: 'session' }, { 'x-souls-system': 'v2' });
      return answer(200, {}, today);
    };
    return frontCheck({ v2: 'eden', points: ['list', 'headers'], fetchImpl }).then((r) => ({ ...r, asked }));
  };
  const good = await run(200);
  assert.deepEqual(good.problems, []);
  assert.ok(!good.asked.includes('/v1/worlds'), good.asked.join('\n'));
  const gone = await run(404);
  assert.match(gone.problems.join('\n'), /list: \/__sim\/worlds\.json answered 404 from today/);
});
