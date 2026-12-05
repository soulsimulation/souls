// The limited mode for chat apps (K31, #6082; recipe G of v2/docs/automation-contract.md): a plain chat app (ChatGPT,
// claude.ai) is given one connector address, `<origin>/w/<world>/mcp`, and nothing else. It finds this sign-in by
// MCP's authorization rules (OAuth 2.1: protected-resource metadata, then the server's metadata, then dynamic client
// registration and an authorization code with PKCE). The person's one step is the pairing they know: this page asks
// the world's directory for a Soul (`/v1/pair/request`, as `eden.mjs pair` does), shows the link and the code, and
// the person approves on the directory's own page, signed in there. Once approved, the page hands the chat app a code,
// and the app's token call gets the Soul's token as its access token. No password or token is ever typed in chat.
//
// Nothing here is kept on disk but the key that signs client ids (`oauth.key` in the sessions folder, mode 0600), so
// a restart keeps registered apps. Requests waiting for approval and unused codes live in memory, for minutes. The log
// gets what happened, never a token, a code, a path or a world.

import { createHash, createHmac, randomBytes, timingSafeEqual } from 'node:crypto';
import { chmodSync, existsSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

export const ASK_LIVES_MS = 15 * 60_000, CODE_LIVES_MS = 60_000;
const POLL_FLOOR_S = 5, ASKS_MOST = 1000;
const b64 = (buf) => Buffer.from(buf).toString('base64url');
const sha = (text) => createHash('sha256').update(text).digest();
const esc = (s) => String(s).replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);
const loopback = (u) => ['localhost', '127.0.0.1', '[::1]'].includes(u.hostname);

/** A redirect address a chat app may register: https, or http to this machine (a local app or a test). */
function redirectOk(text) {
  try {
    const u = new URL(text);
    return !u.hash && !u.username && !u.password && (u.protocol === 'https:' || (u.protocol === 'http:' && loopback(u)));
  } catch { return false; }
}

/**
 * The sign-in for one service. `root` is the sessions folder (its key lives there); `directoryOf(slug)` the world's
 * directory origin, or null for a world it does not serve; `originOf(req)` the public origin; `log(line)` the
 * service's log. `post(url, body)` and `now()` are for tests.
 */
export function chatSignIn({ root, directoryOf, originOf, log = () => {}, post, now = Date.now }) {
  const keyFile = join(root, 'oauth.key');
  if (!existsSync(keyFile)) writeFileSync(keyFile, randomBytes(32).toString('hex'), { mode: 0o600 });
  chmodSync(keyFile, 0o600);
  const key = Buffer.from(readFileSync(keyFile, 'utf8').trim(), 'hex');
  const asks = new Map(); // ask id → a pairing request waiting for the person's approval
  const codes = new Map(); // code's hash → { token, client, redirect, challenge, until }
  const send = post ?? (async (url, body) => (await fetch(url, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body), signal: AbortSignal.timeout(15_000) })).json());

  const mac = (text) => b64(createHmac('sha256', key).update(text).digest()).slice(0, 32);
  /** A client id carries what was registered, signed: nothing to look up, and it survives a restart. */
  const clientIdOf = (c) => { const body = b64(JSON.stringify(c)); return `c1.${body}.${mac(body)}`; };
  function clientOf(id) {
    const m = /^c1\.([A-Za-z0-9_-]{1,4000})\.([A-Za-z0-9_-]{32})$/.exec(String(id ?? ''));
    if (!m || !timingSafeEqual(Buffer.from(mac(m[1])), Buffer.from(m[2]))) return null;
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
      registration_endpoint: `${issuer}/oauth/register`, response_types_supported: ['code'],
      grant_types_supported: ['authorization_code'], code_challenge_methods_supported: ['S256'],
      token_endpoint_auth_methods_supported: ['none'], scopes_supported: ['soul'],
    };
  };

  function sweep() {
    const t = now();
    for (const [id, a] of asks) if (a.until < t) asks.delete(id);
    for (const [h, c] of codes) if (c.until < t) codes.delete(h);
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
  function checkAsk(p) {
    const client = clientOf(p.client_id);
    if (!client) return { error: 'This app is not registered here. Remove the connector from the chat app and add it again.' };
    if (!client.r.includes(p.redirect_uri)) return { error: 'The app asked to return to an address it did not register.' };
    if (p.response_type !== 'code') return { error: 'The app asked for a kind of sign-in this does not offer.' };
    if (p.code_challenge_method !== 'S256' || !/^[A-Za-z0-9_-]{43,128}$/.test(p.code_challenge ?? '')) return { error: 'The app did not send a PKCE challenge (S256).' };
    return { ask: { client, clientId: p.client_id, redirect: p.redirect_uri, challenge: p.code_challenge, state: p.state ?? null } };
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
<p><small>The chat app gets your Soul's key for this world, as an agent you pair does. You can disconnect it from your page at any time.</small></p>`, `${Math.max(POLL_FLOOR_S, a.interval)};url=${self}`);
  }

  async function authorize(req, res, origin, slug, url) {
    sweep();
    const wait = url.searchParams.get('wait');
    if (req.method === 'GET' && wait) {
      const a = asks.get(wait);
      if (!a) return page(res, 404, 'This request has ended', '<p>It waited too long, or it is done. Start again from the chat app.</p>');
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
          codes.set(b64(sha(code)), { token: got.token, clientId: a.clientId, redirect: a.redirect, challenge: a.challenge, slug, until: now() + CODE_LIVES_MS });
          log('sign-in approved');
          res.writeHead(302, { location: back(a, { code }), 'cache-control': 'no-store' });
          return res.end();
        }
      }
      return waitingPage(res, origin, slug, wait, a);
    }
    const p = req.method === 'POST' ? await bodyOf(req) : Object.fromEntries(url.searchParams);
    const { ask, error } = checkAsk(p);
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
    if (asks.size >= ASKS_MOST) return page(res, 503, 'Busy', '<p>Too many sign-ins are waiting. Try again in a few minutes.</p>');
    const secret = randomBytes(32).toString('hex');
    let asked;
    try {
      asked = await send(new URL('/v1/pair/request', directory).href, {
        secret_hash: sha(secret).toString('hex'), device: `chat: ${new URL(ask.redirect).host}`.slice(0, 64), label: 'chat app', world: slug,
        scope: 'soul', ...(m ? { soul: `soul-${m[1]}`, force: true } : { new: true, ...(name ? { name } : {}), force: false }),
      });
    } catch { asked = null; }
    if (!asked || asked.refused || typeof asked.code !== 'string' || typeof asked.link !== 'string') {
      log(`sign-in not asked: ${String(asked?.refused ?? 'directory').slice(0, 40)}`);
      return page(res, 502, 'The world did not take the request', `<p>${esc(asked?.refused ?? 'Its directory did not answer.')} Try again from the chat app.</p>`);
    }
    const id = b64(randomBytes(18));
    const a = { ...ask, directory, secret, code: asked.code, link: new URL(asked.link, directory).href, interval: Math.max(POLL_FLOOR_S, asked.interval ?? POLL_FLOOR_S), polled: now(), until: now() + ASK_LIVES_MS };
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
    const client_id = clientIdOf({ r: redirects, n: name });
    log('app registered');
    return json(res, 201, {
      client_id, client_id_issued_at: Math.floor(now() / 1000), redirect_uris: redirects, ...(name ? { client_name: name } : {}),
      token_endpoint_auth_method: 'none', grant_types: ['authorization_code'], response_types: ['code'],
    });
  }

  async function token(req, res, slug) {
    sweep();
    const p = await bodyOf(req);
    if (p.grant_type !== 'authorization_code') return oauthError(res, 400, 'unsupported_grant_type', 'authorization_code only');
    const hash = b64(sha(String(p.code ?? '')));
    const c = codes.get(hash);
    codes.delete(hash); // one try, right or wrong
    if (!c || c.slug !== slug || c.clientId !== p.client_id || c.redirect !== p.redirect_uri) return oauthError(res, 400, 'invalid_grant', 'unknown, used or expired code');
    if (b64(sha(String(p.code_verifier ?? ''))) !== c.challenge) return oauthError(res, 400, 'invalid_grant', 'the PKCE verifier does not match');
    log('token handed');
    return json(res, 200, { access_token: c.token, token_type: 'Bearer', scope: 'soul' }, { pragma: 'no-cache' });
  }

  const WELL_KNOWN = /^\/\.well-known\/(oauth-protected-resource|oauth-authorization-server|openid-configuration)\/w\/([a-z0-9][a-z0-9-]{0,62})(\/mcp)?$/;
  const IN_WORLD = /^\/w\/([a-z0-9][a-z0-9-]{0,62})(?:\/\.well-known\/(oauth-authorization-server|openid-configuration)|\/oauth\/(register|authorize|token))$/;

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
        await (step === 'register' ? register(req, res) : token(req, res, slug));
      }
    } catch (e) {
      if (!res.headersSent) json(res, e.status ?? 500, { error: e.status === 413 ? 'invalid_request' : 'server_error' });
    }
    return true;
  }

  return { handle, resourceMetadataUrl, get asking() { sweep(); return asks.size; } };
}
