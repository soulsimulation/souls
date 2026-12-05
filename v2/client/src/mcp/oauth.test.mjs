// K31 (#6082): the chat sign-in alone (`oauth.mjs`), with a stand-in directory and a clock of its own: the connector's
// own token (bound to the world and the endpoint, expiring, refreshed, revocable, never the Soul's token), a refresh token
// presented twice, the bounds on waiting sign-ins per source (an IPv6 /64 is one) and for the service, whose forwarded
// address is believed, and PKCE's S256 only. The end-to-end run is chat.test.mjs.

import { strict as assert } from 'node:assert';
import { createHash, randomBytes } from 'node:crypto';
import { mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { createServer } from 'node:http';
import { dirname, join, resolve } from 'node:path';
import { after, before, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { ACCESS_S, ASKS_PER_SOURCE, chatSignIn, sourceOf, trustSet } from './oauth.mjs';

const scratch = resolve(dirname(fileURLToPath(import.meta.url)), '../../../../.local/k31');
mkdirSync(scratch, { recursive: true });
const root = mkdtempSync(join(scratch, 'oauth-'));
const SOUL_TOKEN = `soul-${'ab'.repeat(16)}-0.${'cd'.repeat(32)}`;
const b64 = (b) => Buffer.from(b).toString('base64url');
const ORIGIN = 'http://o.test', RESOURCE = `${ORIGIN}/w/eden/mcp`, REDIRECT = 'https://app.example/cb';

let clock = Date.now(), approve = false, asked = 0, late = 0;
const directoryCalls = [], logged = [];
const make = (extra = {}) => chatSignIn({
  root, directoryOf: (slug) => (slug === 'eden' ? 'http://dir.invalid' : null), originOf: () => ORIGIN, now: () => clock,
  log: (line) => logged.push(line), ...extra,
  post: async (url) => {
    directoryCalls.push(new URL(url).pathname);
    if (late) await new Promise((ok) => setTimeout(ok, late));
    if (url.endsWith('/request')) { asked++; return { code: `ABCD-EFG${asked % 10}`, link: `/pair?code=${asked}`, interval: 1 }; }
    return approve ? { token: SOUL_TOKEN, grant: 'soul-x' } : { pending: 'authorization_pending' };
  },
});
let signIn = make(), base, server;
const serve = () => new Promise((ok) => {
  server = createServer((req, res) => signIn.handle(req, res, new URL(req.url, 'http://x').pathname).then((done) => { if (!done) { res.writeHead(404); res.end(); } }));
  server.listen(0, '127.0.0.1', () => { base = `http://127.0.0.1:${server.address().port}`; ok(); });
});
before(serve);
after(() => { server.close(); rmSync(root, { recursive: true, force: true }); });

const form = (fields) => ({ method: 'POST', redirect: 'manual', headers: { 'content-type': 'application/x-www-form-urlencoded' }, body: new URLSearchParams(fields).toString() });
async function register() {
  const r = await fetch(`${base}/w/eden/oauth/register`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ client_name: 'App', redirect_uris: [REDIRECT] }) });
  return (await r.json()).client_id;
}
const askFields = (client, verifier, extra = {}) => ({ response_type: 'code', client_id: client, redirect_uri: REDIRECT,
  code_challenge: b64(createHash('sha256').update(verifier).digest()), code_challenge_method: 'S256', state: 's', resource: RESOURCE, name: 'Ada', ...extra });
/** The sign-in's POST from one source: the address a front door on loopback puts in X-Forwarded-For. */
const ask = (client, verifier, source, extra) => fetch(`${base}/w/eden/oauth/authorize`, { ...form(askFields(client, verifier, extra)), headers: { 'content-type': 'application/x-www-form-urlencoded', 'x-forwarded-for': source } });

/** A whole sign-in from `source`, approved: the token answer. */
async function signInFrom(source, { client, verifier = b64(randomBytes(32)) } = {}) {
  client ??= await register();
  const posted = await ask(client, verifier, source);
  assert.equal(posted.status, 303, await posted.text());
  approve = true;
  clock += 6000;
  const wait = new URL(posted.headers.get('location')); // on the public origin; asked here
  const back = await fetch(`${base}${wait.pathname}${wait.search}`, { redirect: 'manual' });
  approve = false;
  assert.equal(back.status, 302);
  const code = new URL(back.headers.get('location')).searchParams.get('code');
  const r = await fetch(`${base}/w/eden/oauth/token`, form({ grant_type: 'authorization_code', code, redirect_uri: REDIRECT, client_id: client, code_verifier: verifier, resource: RESOURCE }));
  assert.equal(r.status, 200);
  return { ...(await r.json()), client };
}
const refresh = (rt, extra = {}) => fetch(`${base}/w/eden/oauth/token`, form({ grant_type: 'refresh_token', refresh_token: rt, ...extra }));

test('PKCE is S256 only: plain and an empty or missing method are refused', async () => {
  const client = await register(), verifier = b64(randomBytes(32));
  for (const method of ['plain', '', undefined]) {
    const fields = askFields(client, verifier, { code_challenge_method: method });
    if (method === undefined) delete fields.code_challenge_method;
    const r = await fetch(`${base}/w/eden/oauth/authorize?${new URLSearchParams(fields)}`);
    assert.equal(r.status, 400, `method ${JSON.stringify(method)}`);
    assert.match(await r.text(), /PKCE challenge \(S256\)/);
  }
  assert.deepEqual((await (await fetch(`${base}/.well-known/oauth-authorization-server/w/eden`)).json()).code_challenge_methods_supported, ['S256']);
});

test('one source with many asks never locks a real person out: it only displaces its own', async () => {
  const before = asked;
  for (let i = 0; i < 300; i++) {
    const r = await ask(await register(), b64(randomBytes(32)), '198.51.100.7');
    assert.equal(r.status, 303);
  }
  assert.equal(asked - before, 300);
  assert.ok(signIn.asking <= ASKS_PER_SOURCE, `waiting: ${signIn.asking}`);
  // A real person elsewhere signs in at once, and so does the flooding source itself, its oldest giving way.
  const real = await signInFrom('192.0.2.10');
  assert.match(real.access_token, /^sc1\./);
  assert.match((await signInFrom('198.51.100.7')).access_token, /^sc1\./);
});

test('an IPv6 source is its /64: rotating addresses in one network fills only that network\'s share', async () => {
  clock += 16 * 60_000; // the asks above have lapsed
  for (let i = 1; i <= 50; i++) assert.equal((await ask(await register(), b64(randomBytes(32)), `2001:db8:7:7::${i.toString(16)}`)).status, 303);
  assert.equal(signIn.asking, ASKS_PER_SOURCE, 'fifty addresses of one /64 hold five places');
  assert.match((await signInFrom('2001:db8:7:8::1')).access_token, /^sc1\./, 'the next /64 signs in');
  assert.match((await signInFrom('192.0.2.60')).access_token, /^sc1\./, 'and so does IPv4');
});

test('the service\'s bound refuses before anything is let go; one app id shared by everyone is not a bound', async () => {
  clock += 16 * 60_000;
  signIn = make({ asksMost: ASKS_PER_SOURCE + 1 });
  const shared = await register(); // every ask below uses one app id, as one vendor's users might
  for (let i = 0; i < ASKS_PER_SOURCE; i++) assert.equal((await ask(shared, b64(randomBytes(32)), '198.51.100.20')).status, 303);
  assert.equal((await ask(shared, b64(randomBytes(32)), '198.51.100.21')).status, 303);
  assert.equal(signIn.asking, ASKS_PER_SOURCE + 1);
  assert.equal((await ask(shared, b64(randomBytes(32)), '198.51.100.22')).status, 429, 'a new source past the service\'s bound');
  assert.equal((await ask(shared, b64(randomBytes(32)), '198.51.100.21')).status, 429, 'a source below its own bound');
  assert.equal(signIn.asking, ASKS_PER_SOURCE + 1, 'a refusal lets nothing go');
  assert.equal((await ask(shared, b64(randomBytes(32)), '198.51.100.20')).status, 303, 'a source at its bound displaces its own');
  assert.equal(signIn.asking, ASKS_PER_SOURCE + 1);
  assert.ok(logged.includes('sign-in refused: service busy'));
  clock += 16 * 60_000;
  signIn = make();
});

test('asks in flight at once hold their places before the directory answers: a late directory lets no one past the bounds', async () => {
  clock += 16 * 60_000;
  late = 200;
  signIn = make({ asksMost: 10 });
  try {
    const client = await register();
    const one = await Promise.all(Array.from({ length: 30 }, () => ask(client, b64(randomBytes(32)), '198.51.100.9').then((r) => r.status)));
    assert.equal(one.filter((s) => s === 303).length, ASKS_PER_SOURCE, one.join(','));
    assert.equal(one.filter((s) => s === 429).length, 30 - ASKS_PER_SOURCE);
    assert.equal(signIn.asking, ASKS_PER_SOURCE);
    assert.equal((await ask(client, b64(randomBytes(32)), '192.0.2.1')).status, 303, 'another source still gets in');
    // Twenty sources at once against the service's bound of 10 (6 places left): 6 get in.
    const many = await Promise.all(Array.from({ length: 20 }, (_, i) => ask(client, b64(randomBytes(32)), `203.0.113.${i + 1}`).then((r) => r.status)));
    assert.equal(many.filter((s) => s === 303).length, 10 - ASKS_PER_SOURCE - 1, many.join(','));
    assert.equal(signIn.asking, 10);
  } finally {
    late = 0;
    clock += 16 * 60_000;
    signIn = make();
  }
});

test('a directory that fails gives the place back', async () => {
  clock += 16 * 60_000;
  const failing = chatSignIn({ root, directoryOf: () => 'http://dir.invalid', originOf: () => ORIGIN, now: () => clock, post: async () => { throw new Error('down'); } });
  const was = signIn;
  signIn = failing;
  try {
    const client = await register();
    for (let i = 0; i < 2 * ASKS_PER_SOURCE; i++) assert.equal((await ask(client, b64(randomBytes(32)), '198.51.100.30')).status, 502);
    assert.equal(signIn.asking, 0);
  } finally { signIn = was; }
});

test('a forwarded address is believed only from loopback or a configured proxy', () => {
  const req = (peer, forwarded) => ({ socket: { remoteAddress: peer }, headers: forwarded ? { 'x-forwarded-for': forwarded } : {} });
  assert.equal(sourceOf(req('198.51.100.1', '192.0.2.9')), '198.51.100.1', 'a stranger cannot name its source');
  assert.equal(sourceOf(req('198.51.100.1', '192.0.2.9'), new Set(['198.51.100.1'])), '192.0.2.9', 'a configured proxy can');
  assert.equal(sourceOf(req('127.0.0.1', '192.0.2.9')), '192.0.2.9');
  assert.equal(sourceOf(req('::ffff:127.0.0.1', '2001:db8:1:2:3:4:5:6')), '2001:db8:1:2::/64');
  assert.equal(sourceOf(req('::1', 'not an address')), '0:0:0:0::/64', 'junk from the front door is not believed');
  assert.equal(sourceOf(req('2001:db8:9:9::42')), '2001:db8:9:9::/64');
});

test('a proxy given as IPv4 is the same proxy when the socket reports it IPv4-mapped; its network is not trusted', () => {
  const req = (peer) => ({ socket: { remoteAddress: peer }, headers: { 'x-forwarded-for': '192.0.2.9' } });
  const trusted = trustSet(['198.51.100.5', ' 2001:DB8::5']); // as --trust-proxy gives them
  assert.equal(sourceOf(req('::ffff:198.51.100.5'), trusted), '192.0.2.9');
  assert.equal(sourceOf(req('2001:db8::5'), trusted), '192.0.2.9');
  assert.equal(sourceOf(req('2001:db8::6'), trusted), '2001:db8:0:0::/64', 'a neighbour in its /64 is not the proxy');
});

test('the chat app gets the connector\'s own token, bound to this world and endpoint, never the Soul\'s', async () => {
  const got = await signInFrom('192.0.2.30');
  assert.deepEqual([got.token_type, got.expires_in, got.scope], ['Bearer', ACCESS_S, 'soul']);
  for (const t of [got.access_token, got.refresh_token]) {
    assert.ok(!t.includes(SOUL_TOKEN) && !t.includes(SOUL_TOKEN.split('.')[1]), 'no Soul token in what the app holds');
  }
  assert.ok(!readFileSync(join(root, 'connectors.json'), 'utf8').includes(SOUL_TOKEN.split('.')[1]), 'sealed at rest');
  assert.deepEqual(signIn.soulTokenFor('eden', got.access_token), { token: SOUL_TOKEN }, 'the endpoint finds the Soul token here');
  assert.equal(signIn.soulTokenFor('other', got.access_token).error, 'invalid_token', 'bound to its world');
  assert.equal(signIn.soulTokenFor('eden', got.access_token.replace(/.$/, (c) => (c === 'A' ? 'B' : 'A'))).error, 'invalid_token', 'signed');
  // `resource` (RFC 8707): another endpoint is refused at the sign-in and at the token call.
  const wrong = await fetch(`${base}/w/eden/oauth/authorize?${new URLSearchParams(askFields(await register(), 'v'.repeat(43), { resource: 'https://elsewhere.example/mcp' }))}`);
  assert.equal(wrong.status, 400);
  assert.equal((await (await refresh(got.refresh_token, { resource: 'https://elsewhere.example/mcp' })).json()).error, 'invalid_target');
  // A restart keeps the connector: its key and its sealed Soul token are in the sessions folder.
  signIn = make();
  assert.deepEqual(signIn.soulTokenFor('eden', got.access_token), { token: SOUL_TOKEN });
});

test('the access token expires; the refresh token renews it once and is replaced', async () => {
  const got = await signInFrom('192.0.2.40');
  clock += (ACCESS_S + 1) * 1000;
  assert.deepEqual(signIn.soulTokenFor('eden', got.access_token), { error: 'invalid_token', expired: true });
  assert.equal((await (await refresh(got.refresh_token)).json()).error, 'invalid_grant', 'a public client names itself (OAuth 2.1)');
  const r = await refresh(got.refresh_token, { client_id: got.client });
  assert.equal(r.status, 200);
  const next = await r.json();
  assert.deepEqual(signIn.soulTokenFor('eden', next.access_token), { token: SOUL_TOKEN });
  assert.notEqual(next.refresh_token, got.refresh_token);
  assert.equal((await refresh(next.refresh_token, { client_id: 'c1.someone.else' })).status, 400, 'held to its app');
  const again = await refresh(next.refresh_token, { client_id: got.client });
  assert.equal(again.status, 200, 'and renews again');
  assert.deepEqual(signIn.soulTokenFor('eden', (await again.json()).access_token), { token: SOUL_TOKEN });
});

test('a refresh token presented after it was replaced was copied: the connector goes, for the thief and the app', async () => {
  const app = await signInFrom('192.0.2.70'), other = await signInFrom('192.0.2.71');
  const stolen = app.refresh_token;
  const thief = await (await refresh(stolen, { client_id: app.client })).json(); // the thief is first (app ids are not secret)
  assert.match(thief.access_token, /^sc1\./);
  assert.deepEqual(signIn.soulTokenFor('eden', thief.access_token), { token: SOUL_TOKEN });
  const count = signIn.connectors, calls = directoryCalls.length;
  const late = await refresh(stolen, { client_id: app.client }); // then the real app presents the same one
  assert.equal(late.status, 400);
  assert.equal((await late.json()).error, 'invalid_grant');
  assert.ok(logged.includes('connector refresh reused'));
  assert.equal(signIn.connectors, count - 1);
  assert.equal(signIn.soulTokenFor('eden', thief.access_token).error, 'invalid_token', 'the thief\'s access is gone');
  assert.equal(signIn.soulTokenFor('eden', app.access_token).error, 'invalid_token', 'and the app\'s');
  assert.equal((await (await refresh(thief.refresh_token, { client_id: app.client })).json()).error, 'invalid_grant', 'the thief cannot renew');
  assert.deepEqual(signIn.soulTokenFor('eden', other.access_token), { token: SOUL_TOKEN }, 'another connector is untouched');
  assert.equal(directoryCalls.length, calls, 'the Soul and its agents are not retired');
});

test('revoking the connector forgets it and its Soul token alone: nothing is sent to the directory', async () => {
  const got = await signInFrom('192.0.2.50'), keep = await signInFrom('192.0.2.51');
  const calls = directoryCalls.length, count = signIn.connectors;
  const r = await fetch(`${base}/w/eden/oauth/revoke`, form({ token: got.access_token }));
  assert.equal(r.status, 200);
  assert.equal(signIn.connectors, count - 1);
  assert.equal(signIn.soulTokenFor('eden', got.access_token).error, 'invalid_token');
  assert.equal((await (await refresh(got.refresh_token)).json()).error, 'invalid_grant');
  assert.deepEqual(signIn.soulTokenFor('eden', keep.access_token), { token: SOUL_TOKEN }, 'another connector is untouched');
  assert.equal(directoryCalls.length, calls, 'the Soul and its agents are not retired or revoked');
  // By the refresh token too; an unknown token is answered 200 and changes nothing (RFC 7009).
  assert.equal((await fetch(`${base}/w/eden/oauth/revoke`, form({ token: keep.refresh_token }))).status, 200);
  assert.equal(signIn.soulTokenFor('eden', keep.access_token).error, 'invalid_token');
  assert.equal((await fetch(`${base}/w/eden/oauth/revoke`, form({ token: 'nothing' }))).status, 200);
});
