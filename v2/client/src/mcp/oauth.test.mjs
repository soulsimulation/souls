// K31 (#6082): the chat sign-in alone (`oauth.mjs`), with a stand-in directory and a clock of its own: the connector's
// own token (bound to the world and the endpoint, expiring, refreshed, revocable, never the Soul's token), the bounds on
// waiting sign-ins per source and per app, and PKCE's S256 only. The end-to-end run is chat.test.mjs.

import { strict as assert } from 'node:assert';
import { createHash, randomBytes } from 'node:crypto';
import { mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { createServer } from 'node:http';
import { dirname, join, resolve } from 'node:path';
import { after, before, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { ACCESS_S, ASKS_PER_CLIENT, ASKS_PER_SOURCE, chatSignIn } from './oauth.mjs';

const scratch = resolve(dirname(fileURLToPath(import.meta.url)), '../../../../.local/k31');
mkdirSync(scratch, { recursive: true });
const root = mkdtempSync(join(scratch, 'oauth-'));
const SOUL_TOKEN = `soul-${'ab'.repeat(16)}-0.${'cd'.repeat(32)}`;
const b64 = (b) => Buffer.from(b).toString('base64url');
const ORIGIN = 'http://o.test', RESOURCE = `${ORIGIN}/w/eden/mcp`, REDIRECT = 'https://app.example/cb';

let clock = Date.now(), approve = false, asked = 0;
const directoryCalls = [];
const make = () => chatSignIn({
  root, directoryOf: (slug) => (slug === 'eden' ? 'http://dir.invalid' : null), originOf: () => ORIGIN, now: () => clock,
  post: async (url) => {
    directoryCalls.push(new URL(url).pathname);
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
/** The sign-in's POST from one source (the front door's forwarded address). */
const ask = (client, verifier, source, extra) => fetch(`${base}/w/eden/oauth/authorize`, { ...form(askFields(client, verifier, extra)), headers: { 'content-type': 'application/x-www-form-urlencoded', 'x-forwarded-for': `203.0.113.250, ${source}` } });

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

test('one app is held to its bound of waiting sign-ins; another app is not held by it', async () => {
  clock += 16 * 60_000; // the asks above have lapsed
  const client = await register();
  for (let i = 0; i < ASKS_PER_CLIENT; i++) assert.equal((await ask(client, b64(randomBytes(32)), `192.0.2.${100 + i}`)).status, 303);
  const over = await ask(client, b64(randomBytes(32)), '192.0.2.200');
  assert.equal(over.status, 429);
  assert.match((await signInFrom('192.0.2.201')).access_token, /^sc1\./, 'another app still signs in');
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
  const r = await refresh(got.refresh_token, { client_id: got.client });
  assert.equal(r.status, 200);
  const next = await r.json();
  assert.deepEqual(signIn.soulTokenFor('eden', next.access_token), { token: SOUL_TOKEN });
  assert.notEqual(next.refresh_token, got.refresh_token);
  assert.equal((await (await refresh(got.refresh_token)).json()).error, 'invalid_grant', 'a used refresh token is refused');
  assert.equal((await refresh(next.refresh_token, { client_id: 'c1.someone.else' })).status, 400, 'held to its app');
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
