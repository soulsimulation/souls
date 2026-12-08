// An explicit local browser session. It never starts a daemon, scheduler, model or remote request.
import { createServer } from 'node:http';
import { randomBytes, timingSafeEqual } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { HTML, CSS } from './dashboard-assets.mjs';
import { AUTOMATION_HTML } from './automation.mjs';
const asset = (name) => readFileSync(new URL(name, import.meta.url));
// #6084: `idleMs`, when given, closes the page that long after its last request, so one left in the background ends.
// #6110: `map(soul)`, when given, answers `/api/map?soul=<id>` (./map-read.mjs); the page's map script is always served.
// #6086 (K35): `recordings`, when given ({turn, film, picture}), answers the owner's yes or no (`POST /api/recordings`),
// a moment picked to film (`POST /api/film`) and a kept picture (`/api/recording?soul=&record=`, read by the page as a blob).
export async function startDashboard({ read, cancel, automation = null, idleMs = null, map = null, recordings = null }) {
  const token = randomBytes(32).toString('hex');
  let origin, idle = null;
  const rest = () => { if (!idleMs) return; clearTimeout(idle); idle = setTimeout(() => { server.close(); server.closeAllConnections(); }, idleMs); idle.unref(); };
  const server = createServer(async (req, res) => {
    rest();
    const send = (status, body, type = 'application/json') => { res.writeHead(status, { 'content-type': `${type}; charset=utf-8`, 'cache-control': 'no-store', 'x-content-type-options': 'nosniff', 'referrer-policy': 'no-referrer', 'content-security-policy': "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; img-src blob:; base-uri 'none'; frame-ancestors 'none'; form-action 'none'" }); res.end(type === 'application/json' ? JSON.stringify(body) : body); };
    const posted = async () => {
      // The answer already sent when refused: the caller returns.
      if (req.headers.origin !== origin || req.headers['content-type'] !== 'application/json') { send(403, { ok: false, code: 'same-origin-json-required' }); return { refused: true }; }
      let body = '';
      for await (const chunk of req) { body += chunk; if (Buffer.byteLength(body) > 4096) { send(413, { ok: false, code: 'request-too-large' }); return { refused: true }; } }
      return { input: JSON.parse(body) };
    };
    if (req.headers.host !== new URL(origin).host || (req.headers.origin && req.headers.origin !== origin) || (req.headers['sec-fetch-site'] && !['same-origin', 'none'].includes(req.headers['sec-fetch-site']))) return send(403, { ok: false, code: 'local-only' });
    const path = req.url;
    if (req.method === 'GET' && path === '/map-app.mjs') return send(200, asset('map-app.mjs'), 'text/javascript');
    // K29: the Automation page, drawn from the same reader as `automation` (./automation.mjs).
    if (automation && req.method === 'GET' && ['/automation', '/automation-page.mjs'].includes(path)) return send(200, path === '/automation' ? AUTOMATION_HTML : asset('automation-page.mjs'), path === '/automation' ? 'text/html' : 'text/javascript');
    if (req.method === 'GET' && ['/', '/app.mjs', '/inbox-review.mjs', '/soul-day-app.mjs', '/style.css'].includes(path)) return send(200, path === '/' ? HTML : path === '/style.css' ? CSS : asset(path === '/app.mjs' ? 'dashboard-app.mjs' : path.slice(1)), path === '/' ? 'text/html' : path.endsWith('.mjs') ? 'text/javascript' : 'text/css');
    const supplied = req.headers['x-souls-dashboard'];
    if (typeof supplied !== 'string' || !/^[a-f0-9]{64}$/.test(supplied) || !timingSafeEqual(Buffer.from(supplied), Buffer.from(token))) return send(403, { ok: false, code: 'dashboard-capability' });
    try {
      if (req.method === 'GET' && path === '/api/review') return send(200, await read());
      if (automation && req.method === 'GET' && path === '/api/automation') return send(200, await automation());
      if (map && req.method === 'GET' && path.startsWith('/api/map?')) return send(200, await map(new URLSearchParams(path.slice('/api/map?'.length)).get('soul')));
      if (req.method === 'POST' && path === '/api/cancel') {
        const { refused, input } = await posted();
        if (refused) return;
        return send(200, await cancel(input.soul, input.intentionId));
      }
      if (recordings && req.method === 'GET' && path.startsWith('/api/recording?')) {
        const q = new URLSearchParams(path.slice('/api/recording?'.length)), jpeg = await recordings.picture(q.get('soul'), q.get('record'));
        if (!jpeg) return send(404, { ok: false, code: 'no-recording' });
        res.writeHead(200, { 'content-type': 'image/jpeg', 'cache-control': 'no-store', 'x-content-type-options': 'nosniff', 'referrer-policy': 'no-referrer' });
        return res.end(jpeg);
      }
      if (recordings && req.method === 'POST' && ['/api/recordings', '/api/film'].includes(path)) {
        const { refused, input } = await posted();
        if (refused) return;
        if (typeof input.soul !== 'string') return send(400, { ok: false, code: 'soul-required' });
        if (path === '/api/recordings') return typeof input.on === 'boolean' ? send(200, await recordings.turn(input.soul, input.on)) : send(400, { ok: false, code: 'on-required' });
        return typeof input.record === 'string' && input.record.length <= 200 ? send(200, await recordings.film(input.soul, input.record)) : send(400, { ok: false, code: 'record-required' });
      }
      return send(404, { ok: false, code: 'not-found' });
    } catch { return send(400, { ok: false, code: 'review-unavailable', detail: 'The local request failed. Refresh or try again; cancellation is not confirmed.' }); }
  });
  server.requestTimeout = 5000; server.headersTimeout = 5000;
  await new Promise((ok, fail) => { server.once('error', fail); server.listen(0, '127.0.0.1', ok); });
  origin = `http://127.0.0.1:${server.address().port}`;
  rest();
  return { server, url: `${origin}/#${token}`, ...(automation ? { automation: `${origin}/automation#${token}` } : {}) };
}
