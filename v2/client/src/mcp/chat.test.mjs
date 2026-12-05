// K31 (#6082): the limited mode for plain chat apps, end to end, with a stand-in chat app that speaks what a chat
// app's connector speaks (MCP over Streamable HTTP, and MCP's OAuth: protected-resource metadata, server metadata,
// dynamic registration, an authorization code with PKCE). Against the real directory (`directoryd`: pairing and the
// owner's mailbox), the real gateway (`gatewayd`) and the world's end of it (`worldd gateway-link`), with the service
// run as its own process. The person's approval is the directory's test sign-in, standing in for the click on the
// approval page. Run from v2/ after cargo build -p directoryd -p gatewayd -p worldd --locked, and replica's
// wasm-bindgen package in target/wasm-load/pkg. K31_REPORT=1 prints the stand-in's transcript, for the PR.

import { strict as assert } from 'node:assert';
import { spawn } from 'node:child_process';
import { createHash, randomBytes } from 'node:crypto';
import { chmodSync, mkdirSync, mkdtempSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { dirname, join, resolve } from 'node:path';
import { after, before, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { call, DEFAULT_PKG, request } from '../daemon/client.mjs';
import { runtimeOf } from '../home/home.mjs';
import { stopThenRemove } from '../../../tools/teardown/stop.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const v2 = resolve(here, '../../..');
const bin = (n) => process.env[n.toUpperCase()] ?? join(v2, 'target/debug', n);
const PKG = process.env.SOULS_REPLICA_PKG ?? DEFAULT_PKG;
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const scratch = resolve(v2, '../.local/k31');
mkdirSync(scratch, { recursive: true });
const dir = mkdtempSync(join(scratch, 'chat-'));
const root = join(dir, 'm');
const procs = [], output = [], transcript = [];
const servers = [];
let base, directory, gateway, tokensFile;
/** The grant the directory minted last, from the gateway's tokens file (`<grant> <sha-256>` lines). */
const lastGrant = () => readFileSync(tokensFile, 'utf8').trim().split('\n').at(-1).split(' ')[0];

function run(path, args, ready, sink) {
  const p = spawn(path, args, { stdio: ['ignore', 'pipe', 'pipe'] });
  procs.push(p);
  return new Promise((ok, fail) => {
    let out = '';
    const take = (d) => { out += d; sink?.push(String(d)); const m = ready.exec(out); if (m) ok(m); };
    p.stdout.on('data', take);
    p.stderr.on('data', take);
    p.on('exit', (c) => fail(new Error(`${path} ended (${c}): ${out}`)));
  });
}

async function waitFor(f, ms = 30_000) {
  const until = Date.now() + ms;
  for (;;) {
    const v = await f();
    if (v) return v;
    if (Date.now() > until) throw new Error('timed out');
    await sleep(50);
  }
}

const unescape = (s) => s.replace(/&#(\d+);/g, (_, n) => String.fromCharCode(Number(n)));
const b64 = (buf) => Buffer.from(buf).toString('base64url');
const mailbox = (path, body) => fetch(`${directory}/v1/mailbox/${path}`, { method: 'POST', body: JSON.stringify(body) }).then((r) => r.json());

/**
 * The stand-in chat app: what a chat app's connector does with one address. `approve(link, code)` is the person.
 * Gives the access token, or throws where a step is refused.
 */
async function chatApp(address, approve, { name = 'Ada', redirect = 'http://127.0.0.1:9/callback', verifier = b64(randomBytes(32)), tokenVerifier = verifier } = {}) {
  const say = (step, got) => { transcript.push({ step, got }); return got; };
  // 1. Without a token, the endpoint answers 401 and names where the sign-in is described (RFC 9728).
  const first = await fetch(address, { method: 'POST', headers: { 'content-type': 'application/json', accept: 'application/json, text/event-stream' },
    body: JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'initialize', params: { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'stand-in', version: '1' } } }) });
  assert.equal(first.status, 401);
  const metaUrl = /resource_metadata="([^"]+)"/.exec(first.headers.get('www-authenticate') ?? '')?.[1];
  say('401', { 'www-authenticate': first.headers.get('www-authenticate') });
  const resource = say('protected resource', await (await fetch(metaUrl)).json());
  assert.equal(resource.resource, address);
  // 2. The server's metadata, by RFC 8414's path insertion.
  const issuer = new URL(resource.authorization_servers[0]);
  const meta = say('server metadata', await (await fetch(`${issuer.origin}/.well-known/oauth-authorization-server${issuer.pathname}`)).json());
  assert.equal(meta.issuer, issuer.href);
  assert.deepEqual(meta.code_challenge_methods_supported, ['S256']);
  // 3. Dynamic registration, as a public client.
  const reg = await fetch(meta.registration_endpoint, { method: 'POST', headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ client_name: 'Stand-in chat', redirect_uris: [redirect], token_endpoint_auth_method: 'none', grant_types: ['authorization_code'] }) });
  assert.equal(reg.status, 201);
  const client = say('registered', await reg.json());
  // 4. The browser: the authorization page, its form, then the approval page with the link and the code.
  const state = b64(randomBytes(8));
  const ask = new URL(meta.authorization_endpoint);
  for (const [k, v] of Object.entries({ response_type: 'code', client_id: client.client_id, redirect_uri: redirect, code_challenge: b64(createHash('sha256').update(verifier).digest()),
    code_challenge_method: 'S256', state, scope: 'soul', resource: address })) ask.searchParams.set(k, v);
  const form = await fetch(ask);
  assert.equal(form.status, 200);
  const html = await form.text();
  const fields = Object.fromEntries([...html.matchAll(/<input type="hidden" name="([^"]+)" value="([^"]*)">/g)].map(([, k, v]) => [k, unescape(v)]));
  const posted = await fetch(ask.origin + ask.pathname, { method: 'POST', redirect: 'manual', headers: { 'content-type': 'application/x-www-form-urlencoded' },
    body: new URLSearchParams({ ...fields, name, soul: '' }).toString() });
  assert.equal(posted.status, 303, await posted.text());
  const waitUrl = new URL(posted.headers.get('location'), ask);
  const shown = await (await fetch(waitUrl)).text();
  const link = unescape(/<a class="button" href="([^"]+)"/.exec(shown)[1]);
  const code = unescape(/<p class="code">([^<]+)<\/p>/.exec(shown)[1]);
  say('approval page', { link, code, refresh: /\d+;url=/.test(shown) || 'header' });
  await approve(link, code);
  // 5. The page goes on by itself (its refresh): back to the chat app with a code.
  const back = await waitFor(async () => {
    const r = await fetch(waitUrl, { redirect: 'manual' });
    return r.status === 302 ? new URL(r.headers.get('location')) : null;
  }, 30_000);
  assert.equal(back.origin + back.pathname, redirect);
  assert.equal(back.searchParams.get('state'), state);
  say('redirected', { error: back.searchParams.get('error'), hasCode: back.searchParams.has('code') });
  if (back.searchParams.get('error')) throw Object.assign(new Error(back.searchParams.get('error_description')), { code: back.searchParams.get('error') });
  // 6. The token call, form-encoded, with the PKCE verifier.
  const tokenAnswer = await fetch(meta.token_endpoint, { method: 'POST', headers: { 'content-type': 'application/x-www-form-urlencoded' },
    body: new URLSearchParams({ grant_type: 'authorization_code', code: back.searchParams.get('code'), redirect_uri: redirect, client_id: client.client_id, code_verifier: tokenVerifier }).toString() });
  const got = await tokenAnswer.json();
  if (tokenAnswer.status !== 200) throw Object.assign(new Error(got.error_description), { code: got.error, status: tokenAnswer.status });
  say('token', { token_type: got.token_type, scope: got.scope, expires_in: got.expires_in, refresh: typeof got.refresh_token === 'string' });
  return { token: got.access_token, refresh: got.refresh_token, answered: JSON.stringify(got), client, redirect, code: back.searchParams.get('code'), verifier, meta };
}

/** The person: signed in (the directory's test sign-in), approves the code the page shows. */
const approveAs = (person) => async (link, code) => {
  assert.equal(new URL(link).searchParams.get('code'), code, 'the link carries the code the page shows');
  const r = await fetch(`${directory}/v1/pair/approve`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ code, confirm: true, test_person: person }) });
  assert.equal(r.status, 200, await r.text());
};

let rpcId = 0;
/** One MCP call with the chat app's token; the JSON-RPC result. */
async function rpc(token, method, params) {
  const msg = { jsonrpc: '2.0', id: ++rpcId, method, ...(params ? { params } : {}) };
  const r = await fetch(`${base}/w/local/mcp`, { method: 'POST', headers: { 'content-type': 'application/json', accept: 'application/json, text/event-stream', authorization: `Bearer ${token}` }, body: JSON.stringify(msg) });
  const body = await r.json();
  assert.equal(r.status, 200, JSON.stringify(body));
  assert.ok(!body.error, JSON.stringify(body));
  return body.result;
}
/** A tool call: the answer, and what waits (the answer's second part). */
async function tool(token, name, args = {}) {
  const result = await rpc(token, 'tools/call', { name, arguments: args });
  const answer = JSON.parse(result.content[0].text);
  const waiting = result.content[1] ? JSON.parse(result.content[1].text).waiting : undefined;
  transcript.push({ tool: name, args, ok: answer.ok, waiting });
  return { answer, waiting };
}

before(async () => {
  const world = join(dir, 'w.sock'), tokens = tokensFile = join(dir, 'tokens.txt'), key = join(dir, 'mailbox.key');
  writeFileSync(tokens, '');
  writeFileSync(key, randomBytes(32).toString('hex'), { mode: 0o600 });
  procs.push(spawn(bin('worldd'), ['gateway-link', '--socket', world, '--lineage', randomBytes(16).toString('hex'), '--epoch', '1', '--rooms', '1', '--bodies', '1', '--testworld'], { stdio: 'ignore' }));
  await waitFor(() => { try { return statSync(world).isSocket(); } catch { return false; } });
  const [, d] = await run(bin('directoryd'), ['--listen', '127.0.0.1:0', '--public-url', 'http://127.0.0.1:1', '--store', join(dir, 'accounts.sqlite'),
    '--test-sign-in', '--pairing', join(dir, 'pairing.sqlite'), '--gateway-tokens', tokens, '--mailbox-key', key], /listening on (\S+)\n/);
  directory = `http://${d}`;
  const [, gw] = await run(bin('gatewayd'), ['--listen', '127.0.0.1:0', '--world', world, '--tokens', tokens, '--build', `1220${'ab'.repeat(32)}`,
    '--mailbox', d, '--mailbox-key', key], /listening (\S+)\n/);
  // The site's news feed (O23's `GET /v1/feed`), two items.
  const feed = createServer((req, res) => {
    res.writeHead(req.url.startsWith('/v1/feed') ? 200 : 404, { 'content-type': 'application/json' });
    res.end(JSON.stringify({ items: [
      { id: 'f1', at: '2026-12-04T10:00:00Z', kind: 'note', title: 'A new world opens' },
      { id: 'f2', at: '2026-12-05T10:00:00Z', kind: 'version', title: 'Client 2.40 is out' },
    ], next: 'f2' }));
  });
  servers.push(feed);
  await new Promise((ok) => feed.listen(0, '127.0.0.1', ok));
  const worlds = join(dir, 'worlds.json');
  gateway = `ws://${gw}/v2/ws`;
  writeFileSync(worlds, JSON.stringify({ local: { gateway, directory, site: `http://127.0.0.1:${feed.address().port}` } }));
  const [, addr] = await run(process.execPath, [join(here, 'server.mjs'), '--listen', '127.0.0.1:0', '--worlds', worlds, '--root', root, '--pkg', PKG], /listening (\S+)\n/, output);
  base = `http://${addr}`;
});

after(async () => {
  for (const s of servers) s.close();
  await stopThenRemove(procs.reverse(), dir);
});

let chat; // the stand-in's sign-in, for the later tests
test('K31-1: one address and one approval in the browser: the chat app looks, finds, acts, reads messages and news', async () => {
  chat = await chatApp(`${base}/w/local/mcp`, approveAs('owner'));
  assert.match(chat.token, /^sc1\./, 'the connector\'s own token');
  chat.grant = lastGrant();
  assert.match(chat.grant, /^soul-[0-9a-f]{32}-\d+$/);
  assert.ok(!chat.answered.includes(chat.grant) && !/soul-[0-9a-f]{32}-\d+\.[0-9a-f]{64}/.test(chat.answered), 'no Soul token reached the chat app');
  const init = await rpc(chat.token, 'initialize', { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'stand-in', version: '1' } });
  assert.match(init.instructions, /Nothing happens between your owner's turns/);
  const { tools } = await rpc(chat.token, 'tools/list');
  for (const n of ['eden_look', 'eden_find', 'eden_act', 'eden_messages', 'eden_reply', 'eden_news']) assert.ok(tools.some((t) => t.name === n), n);

  const look = await tool(chat.token, 'eden_look');
  assert.equal(look.answer.ok, true, JSON.stringify(look.answer));
  assert.deepEqual(look.waiting, { messages: 0 }, 'every answer says what waits');
  const words = String(look.answer.room?.name ?? 'room').split(' ')[0];
  const found = await tool(chat.token, 'eden_find', { words });
  assert.equal(found.answer.ok, true, JSON.stringify(found.answer));
  assert.ok(found.answer.found.length > 0, JSON.stringify(found.answer));
  const acted = await tool(chat.token, 'eden_act', { verbs: ['local:wave'] });
  assert.equal(acted.answer.ok, true, JSON.stringify(acted.answer));
  const news = await tool(chat.token, 'eden_news');
  assert.deepEqual(news.answer.items.map((i) => i.title), ['A new world opens', 'Client 2.40 is out']);
  assert.equal((await tool(chat.token, 'eden_news')).answer.items.length, 0, 'read once in the session');

  // An owner's message: the next answer, whatever it was for, says it waits; eden_messages lists it.
  const { id } = await mailbox('put', { soul: chat.grant, text: 'wave to me' });
  const after = await waitFor(async () => { const r = await tool(chat.token, 'eden_look'); return r.waiting?.messages === 1 ? r : null; });
  assert.match(after.waiting.then, /^eden_messages/);
  const messages = await tool(chat.token, 'eden_messages');
  assert.deepEqual(messages.answer.open.map((m) => [m.id, m.text]), [[id, 'wave to me']]);
  // Served by an act for it: the act's end closes it by id.
  const served = await tool(chat.token, 'eden_act', { verbs: ['local:wave'], for: id });
  assert.equal(served.answer.ok, true, JSON.stringify(served.answer));
  await waitFor(async () => (await tool(chat.token, 'eden_look')).waiting?.messages === 0, 30_000);
  if (process.env.K31_REPORT) console.log(JSON.stringify(transcript, null, 1));
});

test('K31-2: the copy stays current server-side for the session: one session, answers fast after the first', async () => {
  const s1 = (await tool(chat.token, 'eden_status')).answer;
  const t0 = performance.now();
  const look = (await tool(chat.token, 'eden_look')).answer;
  const ms = performance.now() - t0;
  const s2 = (await tool(chat.token, 'eden_status')).answer;
  assert.equal(s2.pid, s1.pid, 'the same session answers each call');
  assert.equal(s2.connected, true);
  assert.ok(look.age < 5000, `the copy is current: ${look.age} ms`);
  assert.ok(ms < 2000, `a look in an open session took ${Math.round(ms)} ms`);
  console.log(`K31-2: look in an open session ${Math.round(ms)} ms, copy age ${look.age} ms`);
});

test('K31-3: a message answered through the connector is closed by id: a local agent also listening does not answer it again; the connector whose Soul token that pairing retired is forgotten', async () => {
  const { grant } = chat, soul = `s_${grant.slice('soul-'.length)}`;
  const { id } = await mailbox('put', { soul: grant, text: 'are you there?' });
  await waitFor(async () => (await tool(chat.token, 'eden_messages')).answer.open?.some((m) => m.id === id));
  const replied = await tool(chat.token, 'eden_reply', { id, reply: 'Yes, here.', close: 'done' });
  assert.equal(replied.answer.ok, true, JSON.stringify(replied.answer));
  const { id: other } = await mailbox('put', { soul: grant, text: 'and this one?' }); // left unanswered
  // A local agent of the same Soul (its own home, paired to it on the directory as an agent is) starts after: the
  // message is not open, and its own answer to it is refused, not sent.
  const secret = randomBytes(32).toString('hex');
  const asked = await (await fetch(`${directory}/v1/pair/request`, { method: 'POST', headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ secret_hash: createHash('sha256').update(secret).digest('hex'), device: 'laptop', label: 'agent', world: 'local', scope: 'soul', soul: grant, force: true }) })).json();
  await approveAs('owner')(new URL(`/pair?code=${asked.code}`, 'http://127.0.0.1:1').href, asked.code);
  const paired = await waitFor(async () => { await sleep(asked.interval * 1000); const p = await (await fetch(`${directory}/v1/pair/poll`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ secret }) })).json(); return p.token ? p : null; }, 60_000);
  assert.equal(paired.grant, grant, 'the same Soul');
  const home = join(dir, 'local', '.souls');
  mkdirSync(home, { recursive: true });
  writeFileSync(join(home, 'config.json'), JSON.stringify({ worlds: { local: { gateway } } }));
  writeFileSync(join(home, 'credentials.json'), JSON.stringify({ souls: { [soul]: { local: { token: paired.token } } } }), { mode: 0o600 });
  chmodSync(join(home, 'credentials.json'), 0o600);
  const rt = runtimeOf(home, soul);
  try {
    await call(home, soul, { op: 'status' }, { pkg: PKG });
    await waitFor(async () => (await request(rt.socket, { op: 'status' })).connected);
    const open = await waitFor(async () => { const p = await request(rt.socket, { op: 'pending', list: true }); return p.open?.some((m) => m.id === other) ? p : null; });
    assert.ok(!open.open.some((m) => m.id === id), `closed for every reader: ${JSON.stringify(open.open)}`);
    const again = await request(rt.socket, { op: 'ack', id, reply: 'Me too.', close: 'done' });
    assert.equal(again.ok, false);
    assert.ok(['mail-not-found', 'mail-closed'].includes(again.code), again.code);
  } finally {
    await request(rt.socket, { op: 'stop' }).catch(() => {});
  }
  // The forced pairing retired the Soul token the connector stood for. The open session was signed in before; once it
  // ends, the next call opens one the world refuses: 401 invalid_token, and the connector is forgotten, so its refresh
  // token no longer renews a key that can do nothing.
  await tool(chat.token, 'eden_stop');
  const ping =() => fetch(`${base}/w/local/mcp`, { method: 'POST', headers: { 'content-type': 'application/json', authorization: `Bearer ${chat.token}` }, body: JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'ping' }) });
  const r = await waitFor(async () => { const x = await ping(); return x.status === 401 ? x : null; });
  assert.match(r.headers.get('www-authenticate'), /error="invalid_token"/);
  const renew = await fetch(chat.meta.token_endpoint, { method: 'POST', headers: { 'content-type': 'application/x-www-form-urlencoded' },
    body: new URLSearchParams({ grant_type: 'refresh_token', refresh_token: chat.refresh, client_id: chat.client.client_id, resource: `${base}/w/local/mcp` }).toString() });
  assert.equal((await renew.json()).error, 'invalid_grant');
});

test('K31-4: the sign-in refuses what it must: a wrong verifier, a used code, an unregistered return address, a declined approval', async () => {
  const { meta, client, redirect } = chat;
  const tokenCall = (fields) => fetch(meta.token_endpoint, { method: 'POST', headers: { 'content-type': 'application/x-www-form-urlencoded' }, body: new URLSearchParams(fields).toString() });
  // The code was used: refused, whatever the verifier.
  const used = await tokenCall({ grant_type: 'authorization_code', code: chat.code, redirect_uri: redirect, client_id: client.client_id, code_verifier: chat.verifier });
  assert.equal(used.status, 400);
  assert.equal((await used.json()).error, 'invalid_grant');
  // An address the app did not register is never redirected to.
  const ask = new URL(meta.authorization_endpoint);
  for (const [k, v] of Object.entries({ response_type: 'code', client_id: client.client_id, redirect_uri: 'https://elsewhere.invalid/cb', code_challenge: 'a'.repeat(43), code_challenge_method: 'S256' })) ask.searchParams.set(k, v);
  const page = await fetch(ask, { redirect: 'manual' });
  assert.equal(page.status, 400);
  // A forged client id.
  ask.searchParams.set('client_id', client.client_id.replace(/.$/, (c) => (c === 'A' ? 'B' : 'A')));
  ask.searchParams.set('redirect_uri', redirect);
  assert.equal((await fetch(ask, { redirect: 'manual' })).status, 400);
  // A fresh code with the wrong verifier (one who saw the code but not the app's secret): refused.
  await assert.rejects(chatApp(`${base}/w/local/mcp`, approveAs('owner'), { name: 'Bo', tokenVerifier: b64(randomBytes(32)) }),
    (e) => e.code === 'invalid_grant' && e.status === 400);
  // The person declines: the chat app is sent back with access_denied, and no token.
  const decline = async (link, code) => {
    const r = await fetch(`${directory}/v1/pair/decline`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ code, test_person: 'owner' }) });
    assert.equal(r.status, 200, await r.text());
  };
  await assert.rejects(chatApp(`${base}/w/local/mcp`, decline), (e) => e.code === 'access_denied');
});

test('K31-6: the chat app\'s connector, revoked on its own, stops at once; a refresh renews it until then', async () => {
  const c = await chatApp(`${base}/w/local/mcp`, approveAs('owner'), { name: 'Cy' });
  assert.equal((await tool(c.token, 'eden_look')).answer.ok, true);
  const renewed = await (await fetch(c.meta.token_endpoint, { method: 'POST', headers: { 'content-type': 'application/x-www-form-urlencoded' },
    body: new URLSearchParams({ grant_type: 'refresh_token', refresh_token: c.refresh, client_id: c.client.client_id, resource: `${base}/w/local/mcp` }).toString() })).json();
  assert.match(renewed.access_token, /^sc1\./);
  assert.equal((await tool(renewed.access_token, 'eden_look')).answer.ok, true, 'the renewed token reaches the same Soul');
  const revoked = await fetch(c.meta.revocation_endpoint, { method: 'POST', headers: { 'content-type': 'application/x-www-form-urlencoded' }, body: new URLSearchParams({ token: renewed.refresh_token }).toString() });
  assert.equal(revoked.status, 200);
  const r = await fetch(`${base}/w/local/mcp`, { method: 'POST', headers: { 'content-type': 'application/json', authorization: `Bearer ${renewed.access_token}` }, body: JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'ping' }) });
  assert.equal(r.status, 401);
  assert.match(r.headers.get('www-authenticate'), /error="invalid_token"/);
});

test('K31-5: no token, code or path reaches the service\'s log', () => {
  const said = output.join('');
  assert.match(said, /sign-in approved/);
  assert.match(said, /connector made/);
  assert.match(said, /connector revoked/);
  assert.match(said, /connector soul refused/);
  for (const secret of [chat.token, chat.refresh, chat.code]) assert.ok(!said.includes(secret), 'a secret in the log');
  assert.ok(!/\/w\/|\/mcp|\/oauth/.test(said), 'a path in the log');
});
