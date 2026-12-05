// The limited mode for chat apps (K31, #6082; recipe G of v2/docs/automation-contract.md): a plain chat app (ChatGPT,
// claude.ai) is given one connector address, `<origin>/w/<world>/mcp`, and nothing else. It finds this sign-in by
// MCP's authorization rules (OAuth 2.1: protected-resource metadata, then the server's metadata, then dynamic client
// registration and an authorization code with PKCE). The person's one step is the pairing they know: this page asks
// the world's directory for a Soul (`/v1/pair/request`, as `eden.mjs pair` does), shows the link and the code, and
// the person approves on the directory's own page, signed in there. No password or token is ever typed in chat.
//
// The chat app never holds the Soul's token. The approval's Soul token stays here, sealed (AES-256-GCM) in
// `connectors.json`; the app gets a token made for this endpoint: an access token bound to the world and this MCP
// resource that expires after ACCESS_S, and a refresh token that is replaced at each use and lapses after REFRESH_MS
// unused. Revoking it (RFC 7009 at `/oauth/revoke`) forgets the connector and its sealed Soul token; the Soul and any
// other agent of it are untouched.
//
// Waiting sign-ins are bounded per source, so one source cannot fill them: a new one from a source at its bound
// replaces that source's oldest. A source is the address that asks, an IPv6 address counted by its /64 (#2543's
// addressKey); the address a proxy forwards is believed only from loopback or a configured proxy. A refresh token
// presented again after it was replaced means it was copied: the connector is forgotten for whoever holds it. The key
// (`oauth.key`) and the connectors file live in the sessions folder, mode 0600. The log gets what happened, never a
// token, a code, a path or a world.

import { createCipheriv, createDecipheriv, createHash, createHmac, randomBytes, timingSafeEqual } from 'node:crypto';
import { chmodSync, existsSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import { isIP } from 'node:net';
import { join } from 'node:path';
import { addressKey } from '../../../../tools/world-launcher/address-key.mjs';

export const ASK_LIVES_MS = 15 * 60_000, CODE_LIVES_MS = 60_000;
export const ACCESS_S = 3600, REFRESH_MS = 30 * 24 * 3_600_000;
export const ASKS_PER_SOURCE = 5, ASKS_MOST = 100_000;
const REFRESH_KEPT = 16; // replaced refresh tokens remembered per connector, to see one presented again
const POLL_FLOOR_S = 5;
const b64 = (buf) => Buffer.from(buf).toString('base64url');
const sha = (text) => createHash('sha256').update(text).digest();
const esc = (s) => String(s).replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const loopback = (u) => ['localhost', '127.0.0.1', '[::1]'].includes(u.hostname);
const same = (a, b) => a.length === b.length && timingSafeEqual(Buffer.from(a), Buffer.from(b));

/** A redirect address a chat app may register: https, or http to this machine (a local app or a test). */
function redirectOk(text) {
  try {
    const u = new URL(text);
    return !u.hash && !u.username && !u.password && (u.protocol === 'https:' || (u.protocol === 'http:' && loopback(u)));
  } catch { return false; }
}

const isLoopback = (a) => /^(?:127\.|::ffff:127\.)/.test(a) || a === '::1';
/** A peer or proxy address in one spelling: an IPv4-mapped IPv6 address as its IPv4 (addressKey), any other address
 *  lowercased. Not by /64: trusting a proxy must not trust its whole network. */
const peerKey = (a) => { const k = addressKey(a); return k && !k.endsWith('/64') ? k : String(a).trim().toLowerCase(); };
/** The proxies `sourceOf` believes, as given to `--trust-proxy`, in the spelling it compares. */
export const trustSet = (list) => new Set(list.map(peerKey));

/**
 * Who asks, as the key a limit counts under: the connection's address, or, when the connection is from loopback or a
 * proxy in `trusted`, the address in `X-Forwarded-For` (the front door replaces it with the client's). An IPv6
 * address counts by its /64.
 */
export function sourceOf(req, trusted = new Set()) {
  const peer = String(req.socket?.remoteAddress ?? '');
  const forwarded = String(req.headers['x-forwarded-for'] ?? '').split(',')[0].trim();
  const from = (isLoopback(peer) || trusted.has(peerKey(peer))) && isIP(forwarded) ? forwarded : peer;
  return (addressKey(from) ?? 'unknown').slice(0, 64);
}

/**
 * The sign-in for one service. `root` is the sessions folder (its key and connectors live there); `directoryOf(slug)`
 * the world's directory origin, or null for a world it does not serve; `originOf(req)` the public origin; `log(line)`
 * the service's log; `trustedProxies` the front doors not on loopback whose `X-Forwarded-For` is believed.
 * `post(url, body)`, `now()` and `asksMost` are for tests.
 */
export function chatSignIn({ root, directoryOf, originOf, trustedProxies = [], log = () => {}, post, now = Date.now, asksMost = ASKS_MOST }) {
  const trusted = trustSet(trustedProxies);
  const keyFile = join(root, 'oauth.key'), storeFile = join(root, 'connectors.json');
  if (!existsSync(keyFile)) writeFileSync(keyFile, randomBytes(32).toString('hex'), { mode: 0o600 });
  chmodSync(keyFile, 0o600);
  const key = Buffer.from(readFileSync(keyFile, 'utf8').trim(), 'hex');
  const macKey = createHmac('sha256', key).update('mac').digest(), sealKey = createHmac('sha256', key).update('seal').digest();
  const asks = new Map(); // ask id → a pairing request waiting for the person's approval
  const codes = new Map(); // code's hash → { token, clientId, redirect, challenge, slug, resource, until }
  const send = post ?? (async (url, body) => (await fetch(url, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body), signal: AbortSignal.timeout(15_000) })).json());

  // --- The connectors: one per approval, its Soul token sealed, never handed out ---------------------------------
  let store = {};
  try { store = JSON.parse(readFileSync(storeFile, 'utf8')); } catch { store = {}; }
  function save() {
    const temp = `${storeFile}.${process.pid}.tmp`;
    writeFileSync(temp, JSON.stringify(store), { mode: 0o600 });
    renameSync(temp, storeFile);
  }
  function seal(text, id) {
    const iv = randomBytes(12), c = createCipheriv('aes-256-gcm', sealKey, iv);
    c.setAAD(Buffer.from(id));
    const body = Buffer.concat([c.update(text, 'utf8'), c.final()]);
    return b64(Buffer.concat([iv, c.getAuthTag(), body]));
  }
  function unseal(sealed, id) {
    const raw = Buffer.from(sealed, 'base64url'), d = createDecipheriv('aes-256-gcm', sealKey, raw.subarray(0, 12), { authTagLength: 16 });
    d.setAAD(Buffer.from(id));
    d.setAuthTag(raw.subarray(12, 28));
    return Buffer.concat([d.update(raw.subarray(28)), d.final()]).toString('utf8');
  }
  const mac = (text) => b64(createHmac('sha256', macKey).update(text).digest()).slice(0, 32);

  /** A token pair for this connector: the access token is signed (id, world, expiry); the refresh token's hash is kept. */
  function grant(id) {
    const c = store[id], exp = Math.floor(now() / 1000) + ACCESS_S;
    const refresh = `sr1.${id}.${b64(randomBytes(32))}`;
    // The one replaced is remembered: presented again, it was copied (RFC 9700 §4.14.2).
    if (c.refresh) c.used = [c.refresh, ...(c.used ?? [])].slice(0, REFRESH_KEPT);
    c.refresh = b64(sha(refresh));
    c.refreshUntil = now() + REFRESH_MS;
    save();
    return { access_token: `sc1.${id}.${exp}.${mac(`${id}.${exp}.${c.slug}`)}`, token_type: 'Bearer', expires_in: ACCESS_S, refresh_token: refresh, scope: 'soul' };
  }
  function forget(id, why) {
    if (!store[id]) return;
    delete store[id];
    save();
    log(`connector ${why}`);
  }

  /**
   * The Soul token behind an access token for this world: `{ token }`, or `{ error }` (`invalid_token`: unknown,
   * expired, revoked or for another world). Only the endpoint calls this; the Soul token never leaves the service.
   */
  function soulTokenFor(slug, accessToken) {
    const signed = accessOf(slug, accessToken), c = signed && store[signed.id];
    if (!c || c.slug !== slug) return { error: 'invalid_token' };
    if (signed.exp * 1000 <= now()) return { error: 'invalid_token', expired: true };
    try { return { token: unseal(c.sealed, signed.id) }; } catch { return { error: 'invalid_token' }; }
  }
  /** An access token's connector and expiry, when it is ours and signed for this world (expired or not). */
  function accessOf(slug, accessToken) {
    const m = /^sc1\.([A-Za-z0-9_-]{22})\.(\d{1,12})\.([A-Za-z0-9_-]{32})$/.exec(String(accessToken));
    return m && same(m[3], mac(`${m[1]}.${m[2]}.${slug}`)) ? { id: m[1], exp: Number(m[2]) } : null;
  }
  const isConnectorToken = (t) => /^sc1\./.test(t);

  // --- Registered apps: a client id carries what was registered, signed; nothing to look up --------------------
  const clientIdOf = (c) => { const body = b64(JSON.stringify(c)); return `c1.${body}.${mac(body)}`; };
  function clientOf(id) {
    const m = /^c1\.([A-Za-z0-9_-]{1,4000})\.([A-Za-z0-9_-]{32})$/.exec(String(id ?? ''));
    if (!m || !same(mac(m[1]), m[2])) return null;
    try { return JSON.parse(Buffer.from(m[1], 'base64url').toString('utf8')); } catch { return null; }
  }

  const issuerOf = (origin, slug) => `${origin}/w/${slug}`;
  const resourceOf = (origin, slug) => `${origin}/w/${slug}/mcp`;

  /** RFC 9728: what an unauthorized call's `WWW-Authenticate` points to. */
  const resourceMetadataUrl = (origin, slug) => `${origin}/.well-known/oauth-protected-resource/w/${slug}/mcp`;
  const protectedResource = (origin, slug) => ({
    resource: resourceOf(origin, slug), authorization_servers: [issuerOf(origin, slug)],
    bearer_methods_supported: ['header'], scopes_supported: ['soul'], resource_name: 'Souls',
    resource_documentation: `${origin}/docs/mcp`,
  });
  /** RFC 8414: one issuer per world, so the world the person pairs in is the one in the address. */
  const serverMetadata = (origin, slug) => {
    const issuer = issuerOf(origin, slug);
    return {
      issuer, authorization_endpoint: `${issuer}/oauth/authorize`, token_endpoint: `${issuer}/oauth/token`,
      registration_endpoint: `${issuer}/oauth/register`, revocation_endpoint: `${issuer}/oauth/revoke`,
      response_types_supported: ['code'], grant_types_supported: ['authorization_code', 'refresh_token'],
      code_challenge_methods_supported: ['S256'], token_endpoint_auth_methods_supported: ['none'],
      revocation_endpoint_auth_methods_supported: ['none'], scopes_supported: ['soul'],
    };
  };
  /** RFC 8707: a `resource` the app names must be this world's endpoint. */
  const resourceOk = (origin, slug, r) => r === undefined || r === '' || r === resourceOf(origin, slug);

  function sweep() {
    const t = now();
    for (const [id, a] of asks) if (a.until < t) asks.delete(id);
    for (const [h, c] of codes) if (c.until < t) codes.delete(h);
    let lapsed = false;
    for (const [id, c] of Object.entries(store)) if (c.refreshUntil < t) { delete store[id]; lapsed = true; }
    if (lapsed) save();
  }

  // --- HTTP ------------------------------------------------------------------------------------------------------
  const json = (res, status, body, headers = {}) => {
    res.writeHead(status, { 'content-type': 'application/json', 'cache-control': 'no-store', ...headers });
    res.end(JSON.stringify(body));
  };
  const oauthError = (res, status, error, description) => json(res, status, { error, error_description: description });
  function page(res, status, title, body, refresh) {
    res.writeHead(status, {
      'content-type': 'text/html; charset=utf-8', 'cache-control': 'no-store', 'referrer-policy': 'no-referrer',
      'x-frame-options': 'DENY', 'content-security-policy': "default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; frame-ancestors 'none'",
      ...(refresh ? { refresh } : {}),
    });
    res.end(`<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>${esc(title)}</title>
<style>body{font:16px/1.5 system-ui,sans-serif;max-width:34rem;margin:3rem auto;padding:0 1rem;color:#222}code,.code{font:600 1.6rem ui-monospace,monospace;letter-spacing:.1em}input{font:inherit;padding:.3rem;width:100%;box-sizing:border-box}button,.button{font:inherit;padding:.5rem 1rem;margin-top:1rem;display:inline-block}small{color:#666}</style></head>
<body><h1>${esc(title)}</h1>${body}</body></html>`);
  }
  async function bodyOf(req) {
    const chunks = [];
    let size = 0;
    for await (const c of req) { size += c.length; if (size > 16 * 1024) throw Object.assign(new Error('too big'), { status: 413 }); chunks.push(c); }
    const text = Buffer.concat(chunks).toString('utf8');
    if (/^application\/json/i.test(req.headers['content-type'] ?? '')) { try { return JSON.parse(text) ?? {}; } catch { return {}; } }
    return Object.fromEntries(new URLSearchParams(text));
  }

  /** The authorization request as the chat app sent it, checked; `{ask}` or `{error}` (shown on the page). */
  function checkAsk(p, origin, slug) {
    const client = clientOf(p.client_id);
    if (!client) return { error: 'This app is not registered here. Remove the connector from the chat app and add it again.' };
    if (!client.r.includes(p.redirect_uri)) return { error: 'The app asked to return to an address it did not register.' };
    if (p.response_type !== 'code') return { error: 'The app asked for a kind of sign-in this does not offer.' };
    if (p.code_challenge_method !== 'S256' || !/^[A-Za-z0-9_-]{43,128}$/.test(p.code_challenge ?? '')) return { error: 'The app did not send a PKCE challenge (S256).' };
    if (!resourceOk(origin, slug, p.resource)) return { error: 'The app asked for another resource than this world\'s.' };
    return { ask: { client, clientId: p.client_id, redirect: p.redirect_uri, challenge: p.code_challenge, state: p.state ?? null, resource: resourceOf(origin, slug) } };
  }
  const back = (a, params) => {
    const u = new URL(a.redirect);
    for (const [k, v] of Object.entries(params)) u.searchParams.set(k, v);
    if (a.state !== null) u.searchParams.set('state', a.state);
    return u.href;
  };
  const appName = (a) => `${a.client.n || 'A chat app'} (${new URL(a.redirect).host})`;

  function waitingPage(res, origin, slug, id, a) {
    const self = `${issuerOf(origin, slug)}/oauth/authorize?wait=${id}`;
    page(res, 200, 'Approve your Soul', `<p>${esc(appName(a))} asks to run a Soul in <b>${esc(slug)}</b>.</p>
<p>Open this link while signed in, check that the code matches, and approve:</p>
<p><a class="button" href="${esc(a.link)}" target="_blank" rel="noopener noreferrer">Approve on ${esc(new URL(a.link).host)}</a></p>
<p class="code">${esc(a.code)}</p>
<p>This page goes on by itself once you have approved. <a href="${esc(self)}">Check now</a></p>
<p><small>The chat app gets a key for this world's connector alone. You can disconnect it from the chat app at any time.</small></p>`, `${Math.max(POLL_FLOOR_S, a.interval)};url=${self}`);
  }

  /** Room for one more waiting sign-in from this source. At the service's bound it is refused, and nothing is let go,
   *  unless the source is at its own bound; only then does the source's own oldest answered ask give way. One still
   *  waiting for the directory holds its place, so asks in flight at once count as they are made. App ids are free and
   *  may be shared by every user of one vendor, so they are not counted. */
  function roomFor(source) {
    const mine = [...asks.entries()].filter(([, a]) => a.source === source);
    if (asks.size >= asksMost && mine.length < ASKS_PER_SOURCE) return 'service';
    while (mine.length >= ASKS_PER_SOURCE) {
      const k = mine.findIndex(([, a]) => !a.pending);
      if (k < 0) return 'source';
      asks.delete(mine.splice(k, 1)[0][0]);
    }
    return null;
  }

  async function authorize(req, res, origin, slug, url) {
    sweep();
    const wait = url.searchParams.get('wait');
    if (req.method === 'GET' && wait) {
      const a = asks.get(wait);
      if (!a || a.pending) return page(res, 404, 'This request has ended', '<p>It waited too long, or it is done. Start again from the chat app.</p>');
      if (now() - a.polled >= a.interval * 1000) {
        a.polled = now();
        let got;
        try { got = await send(new URL('/v1/pair/poll', a.directory).href, { secret: a.secret }); } catch { got = { pending: true }; }
        if (got?.pending === 'slow_down') a.interval = Math.max(got.interval ?? 0, a.interval + 5);
        else if (got?.refused) {
          asks.delete(wait);
          log(`sign-in refused: ${String(got.refused).slice(0, 40)}`);
          res.writeHead(302, { location: back(a, { error: 'access_denied', error_description: String(got.refused).slice(0, 80) }), 'cache-control': 'no-store' });
          return res.end();
        } else if (!got?.pending && typeof got?.token === 'string') {
          asks.delete(wait);
          const code = b64(randomBytes(32));
          codes.set(b64(sha(code)), { token: got.token, clientId: a.clientId, redirect: a.redirect, challenge: a.challenge, slug, resource: a.resource, until: now() + CODE_LIVES_MS });
          log('sign-in approved');
          res.writeHead(302, { location: back(a, { code }), 'cache-control': 'no-store' });
          return res.end();
        }
      }
      return waitingPage(res, origin, slug, wait, a);
    }
    const p = req.method === 'POST' ? await bodyOf(req) : Object.fromEntries(url.searchParams);
    const { ask, error } = checkAsk(p, origin, slug);
    if (error) return page(res, 400, 'This sign-in cannot go on', `<p>${esc(error)}</p>`);
    const directory = directoryOf(slug);
    if (!directory) return page(res, 404, 'No such world', '<p>This address serves no world by that name.</p>');
    if (req.method === 'GET') {
      // The person names the Soul first; asking the directory is a POST, so opening the address asks for nothing.
      const hidden = ['response_type', 'client_id', 'redirect_uri', 'code_challenge', 'code_challenge_method', 'state', 'scope', 'resource']
        .filter((k) => p[k] !== undefined).map((k) => `<input type="hidden" name="${k}" value="${esc(p[k])}">`).join('');
      return page(res, 200, 'Run a Soul from your chat', `<p>${esc(appName(ask))} asks to run a Soul in <b>${esc(slug)}</b>.</p>
<form method="post">${hidden}
<p><label>A name for a new Soul<br><input name="name" maxlength="40" autocomplete="off"></label></p>
<p><label>Or the id of a Soul you have (s_...); it leaves the agent it is with now<br><input name="soul" maxlength="90" autocomplete="off"></label></p>
<button type="submit">Ask for my Soul</button></form>
<p><small>Next you approve it on your Souls page, signed in, as when you pair an agent. Nothing happens between your turns in the chat.</small></p>`);
    }
    const name = String(p.name ?? '').replace(/\s+/g, ' ').trim().slice(0, 40);
    const soulId = String(p.soul ?? '').trim();
    const m = /^s_([0-9a-f]{32}-\d+)$/.exec(soulId);
    if (soulId && !m) return page(res, 400, 'That is not a Soul id', '<p>A Soul id looks like s_ followed by its number, as your page shows it. Go back and try again.</p>');
    const source = sourceOf(req, trusted), full = roomFor(source);
    if (full) {
      log(`sign-in refused: ${full} busy`);
      return page(res, 429, 'Busy', '<p>Too many sign-ins are waiting. Try again in a few minutes.</p>');
    }
    // The place is taken before the directory is asked, so asks in flight at once cannot all pass the check above.
    const id = b64(randomBytes(18));
    asks.set(id, { source, pending: true, until: now() + ASK_LIVES_MS });
    const secret = randomBytes(32).toString('hex');
    let asked;
    try {
      asked = await send(new URL('/v1/pair/request', directory).href, {
        secret_hash: sha(secret).toString('hex'), device: `chat: ${new URL(ask.redirect).host}`.slice(0, 64), label: 'chat app', world: slug,
        scope: 'soul', ...(m ? { soul: `soul-${m[1]}`, force: true } : { new: true, ...(name ? { name } : {}), force: false }),
      });
    } catch { asked = null; }
    if (!asked || asked.refused || typeof asked.code !== 'string' || typeof asked.link !== 'string') {
      asks.delete(id);
      log(`sign-in not asked: ${String(asked?.refused ?? 'directory').slice(0, 40)}`);
      return page(res, 502, 'The world did not take the request', `<p>${esc(asked?.refused ?? 'Its directory did not answer.')} Try again from the chat app.</p>`);
    }
    const a ={ ...ask, source, directory, secret, code: asked.code, link: new URL(asked.link, directory).href, interval: Math.max(POLL_FLOOR_S, asked.interval ?? POLL_FLOOR_S), polled: now(), until: now() + ASK_LIVES_MS };
    asks.set(id, a);
    log('sign-in asked');
    res.writeHead(303, { location: `${issuerOf(origin, slug)}/oauth/authorize?wait=${id}`, 'cache-control': 'no-store' });
    res.end();
  }

  async function register(req, res) {
    const p = await bodyOf(req);
    const redirects = Array.isArray(p.redirect_uris) ? p.redirect_uris : [];
    if (!redirects.length || redirects.length > 5 || !redirects.every((r) => typeof r === 'string' && r.length <= 500 && redirectOk(r))) {
      return oauthError(res, 400, 'invalid_redirect_uri', 'one to five redirect addresses, https (or http to this machine)');
    }
    if (p.token_endpoint_auth_method !== undefined && p.token_endpoint_auth_method !== 'none') return oauthError(res, 400, 'invalid_client_metadata', 'public clients only: token_endpoint_auth_method none');
    const name = typeof p.client_name === 'string' ? p.client_name.replace(/[^\p{L}\p{N} .,'()-]/gu, '').trim().slice(0, 60) : '';
    // A nonce makes each registration its own id: two apps that register the same address (every user of one chat
    // app) never share an id.
    const client_id = clientIdOf({ r: redirects, n: name, k: b64(randomBytes(9)) });
    log('app registered');
    return json(res, 201, {
      client_id, client_id_issued_at: Math.floor(now() / 1000), redirect_uris: redirects, ...(name ? { client_name: name } : {}),
      token_endpoint_auth_method: 'none', grant_types: ['authorization_code', 'refresh_token'], response_types: ['code'],
    });
  }

  async function token(req, res, origin, slug) {
    sweep();
    const p = await bodyOf(req);
    if (!resourceOk(origin, slug, p.resource)) return oauthError(res, 400, 'invalid_target', 'the resource is this world\'s MCP endpoint');
    if (p.grant_type === 'refresh_token') {
      const m = /^sr1\.([A-Za-z0-9_-]{22})\.[A-Za-z0-9_-]{43}$/.exec(String(p.refresh_token ?? ''));
      const c = m && store[m[1]], hash = b64(sha(String(p.refresh_token)));
      // An old refresh token presented again was copied: whoever holds the newer one may be the thief, so the
      // connector goes for both (RFC 9700 §4.14.2). The Soul's own token and agent stay.
      if (c && c.slug === slug && (c.used ?? []).some((h) => same(h, hash))) {
        forget(m[1], 'refresh reused');
        return oauthError(res, 400, 'invalid_grant', 'this refresh token was already used; sign in again');
      }
      // A public client names itself on a refresh (OAuth 2.1 §4.3.1), and only its own app may renew.
      if (!c || c.slug !== slug || !same(c.refresh, hash) || p.client_id !== c.clientId) {
        return oauthError(res, 400, 'invalid_grant', 'unknown, used, revoked or lapsed refresh token');
      }
      log('token refreshed');
      return json(res, 200, grant(m[1]), { pragma: 'no-cache' });
    }
    if (p.grant_type !== 'authorization_code') return oauthError(res, 400, 'unsupported_grant_type', 'authorization_code or refresh_token');
    const hash = b64(sha(String(p.code ?? '')));
    const c = codes.get(hash);
    codes.delete(hash); // one try, right or wrong
    if (!c || c.slug !== slug || c.clientId !== p.client_id || c.redirect !== p.redirect_uri) return oauthError(res, 400, 'invalid_grant', 'unknown, used or expired code');
    if (b64(sha(String(p.code_verifier ?? ''))) !== c.challenge) return oauthError(res, 400, 'invalid_grant', 'the PKCE verifier does not match');
    const id = b64(randomBytes(16));
    store[id] = { slug, resource: c.resource, clientId: c.clientId, sealed: seal(c.token, id), at: now() };
    log('connector made');
    return json(res, 200, grant(id), { pragma: 'no-cache' });
  }

  /** RFC 7009: the connector named by either of its tokens is forgotten, with its sealed Soul token. Always 200. */
  async function revoke(req, res, slug) {
    const p = await bodyOf(req);
    const t = String(p.token ?? '');
    const m = /^s[cr]1\.([A-Za-z0-9_-]{22})\./.exec(t);
    const c = m && store[m[1]];
    if (c && c.slug === slug) {
      const ok = t.startsWith('sr1.') ? same(c.refresh, b64(sha(t))) : accessOf(slug, t)?.id === m[1];
      if (ok) forget(m[1], 'revoked');
    }
    res.writeHead(200, { 'cache-control': 'no-store' });
    res.end();
  }

  const WELL_KNOWN = /^\/\.well-known\/(oauth-protected-resource|oauth-authorization-server|openid-configuration)\/w\/([a-z0-9][a-z0-9-]{0,62})(\/mcp)?$/;
  const IN_WORLD = /^\/w\/([a-z0-9][a-z0-9-]{0,62})(?:\/\.well-known\/(oauth-authorization-server|openid-configuration)|\/oauth\/(register|authorize|token|revoke))$/;

  /** Answers a sign-in request and returns true, or returns false for a path that is not one. */
  async function handle(req, res, path) {
    const origin = originOf(req);
    let m = WELL_KNOWN.exec(path);
    if (m) {
      const [, what, slug, mcp] = m;
      if (req.method !== 'GET' && req.method !== 'HEAD') { res.writeHead(405, { allow: 'GET' }); res.end(); return true; }
      if (!directoryOf(slug)) { json(res, 404, { error: 'not_found' }); return true; }
      if (what === 'oauth-protected-resource') { if (mcp) json(res, 200, protectedResource(origin, slug)); else json(res, 404, { error: 'not_found' }); return true; }
      if (mcp) { json(res, 404, { error: 'not_found' }); return true; }
      json(res, 200, serverMetadata(origin, slug));
      return true;
    }
    m = IN_WORLD.exec(path);
    if (!m) return false;
    const [, slug, meta, step] = m;
    if (!directoryOf(slug)) { json(res, 404, { error: 'not_found' }); return true; }
    try {
      if (meta) {
        if (req.method !== 'GET' && req.method !== 'HEAD') { res.writeHead(405, { allow: 'GET' }); res.end(); return true; }
        json(res, 200, serverMetadata(origin, slug));
      } else if (step === 'authorize') {
        if (req.method !== 'GET' && req.method !== 'POST') { res.writeHead(405, { allow: 'GET, POST' }); res.end(); return true; }
        await authorize(req, res, origin, slug, new URL(req.url, 'http://x'));
      } else {
        if (req.method !== 'POST') { res.writeHead(405, { allow: 'POST' }); res.end(); return true; }
        if (step === 'register') await register(req, res);
        else if (step === 'token') await token(req, res, origin, slug);
        else await revoke(req, res, slug);
      }
    } catch (e) {
      if (!res.headersSent) json(res, e.status ?? 500, { error: e.status === 413 ? 'invalid_request' : 'server_error' });
    }
    return true;
  }

  /** The world refused the Soul token behind this access token (the owner revoked it): the connector is forgotten, so
   *  the app stops renewing a key that can do nothing and signs in again. */
  function soulRefused(slug, accessToken) {
    const signed = accessOf(slug, accessToken);
    if (signed && store[signed.id]?.slug === slug) forget(signed.id, 'soul refused');
  }

  return {
    handle, resourceMetadataUrl, soulTokenFor, soulRefused, isConnectorToken,
    get asking() { sweep(); return asks.size; },
    get connectors() { return Object.keys(store).length; },
  };
}
