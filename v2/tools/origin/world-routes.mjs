// Trusted placement metadata connects a public world to its native gateway. Requests never supply an upstream.
//
// Worlds on more than one machine (#6537). A second root-owned file, the machines list (`souls/machines/1`, MACHINES,
// or SOULS_MACHINES), names each machine: a neutral name, its private IPv4 address, its memory, whether it accepts new
// worlds, and optionally the port of its own viewers' origin (7320):
//
//   { "schema": "souls/machines/1", "machines": {
//       "m1": { "address": "10.0.0.1", "memory_bytes": 68719476736, "accepts": false },
//       "m2": { "address": "10.0.0.2", "memory_bytes": 68719476736, "accepts": true, "origin_port": 7320 } } }
//
// This machine's own name is SOULS_MACHINE (the name the supervisor's alarm record already uses); with a list it must
// be a listed one. A route may name its machine (`"machine": "m2"`); one that names none is on this machine. One check,
// `gatewayOf` (tools/world-launcher/world-machines.mjs), decides what every reader of the routes may dial (this relay,
// the launcher's fence, the connector's worlds): loopback for a world here, the listed address of the machine the
// route names for a world elsewhere, and nothing else. An address is an IPv4 literal, never a name, so no resolver
// stands between the two files and a dial.
// With no machines list every reader behaves as before it existed: loopback only, and a route naming a machine refuses.
// The list must be root's alone (owned by root, writable by no one else). A list that is present and refused, for that or
// for what it holds, is named: `machines-unconfigured` on stderr at start and on the gauge (`machines`), and it fails
// safe: worlds on this machine are served as with no list, and every request for a world whose route names a machine
// answers 503 `machines-unconfigured`, never a file that happens to lie on this machine's disk.
import { existsSync, readFileSync } from 'node:fs';
import { request } from 'node:http';
import { posix } from 'node:path';

export const WORLD_ROUTES = '/var/lib/souls/routes/worlds.json';
const WORLD = /^\/(preview\/)?w\/([a-z0-9][a-z0-9-]{0,62})(\/.*)?$/;
// The machines list and the one check are one copy for every reader, kept beside today's launcher because nothing
// outside v2/ may import from v2/ (K14): in a checkout it is the launcher's file, installed it is beside this one
// (install.sh `origin`), as ops.mjs reads the launcher's overview data.
const { MACHINES, dialOf, gatewayOf, local, machinesOrProblem, readMachines } = await import(existsSync(new URL('./world-machines.mjs', import.meta.url))
  ? './world-machines.mjs' : '../../../tools/world-launcher/world-machines.mjs');
export { MACHINES, dialOf, gatewayOf, machinesOrProblem, readMachines };
/** K3 (0.133): an allowed upload a creator's kind names (gatewayd's `GET /v2/uploads/<hash>`, immutable by hash). */
const UPLOAD = /^\/v2\/uploads\/1220[0-9a-f]{64}$/;
/** #6471: the creator's list of the world's uploads (GET), beside its removal of one (DELETE on UPLOAD). */
const UPLOADS = '/v2/uploads';
const publicPath = (s) => typeof s === 'string' && /^\/s\/[A-Za-z0-9._/-]+\/$/.test(s) && !s.split('/').some(p => p === '.' || p === '..');

/**
 * Only operator/placement-owned file bytes may name native listeners. Invalid metadata refuses closed. `machines` is
 * the machines list (readMachines' value; by default read from its file): a route on another listed machine carries
 * `machine` and `elsewhere`, that machine's own viewers' origin, which serves its stream. `refused` is for a program
 * whose list was refused (worldRoutes): a route that names a machine, or whose gateway only a list could allow, is
 * then kept as `{ unconfigured: true, … }` with no gateway, so the worlds on this machine go on being served.
 */
export function readWorldRoutes(file, machines = readMachines(), { refused = false } = {}) {
  const value = JSON.parse(readFileSync(file, 'utf8'));
  if (!value || value.schema !== 'souls/world-routes/1' || !value.worlds || Array.isArray(value.worlds)) throw Error('world-routing-unconfigured');
  const worlds = Object.create(null);
  for (const [world, entry] of Object.entries(value.worlds)) {
    if (!/^[a-z0-9][a-z0-9-]{0,62}$/.test(world) || !entry || !publicPath(entry.stream) || (entry.history !== undefined && !publicPath(entry.history)) || (entry.canonical !== undefined && typeof entry.canonical !== 'boolean') || (entry.archived !== undefined && typeof entry.archived !== 'boolean')) throw Error('world-routing-unconfigured');
    const gateway = gatewayOf(entry, machines), rest = { stream: entry.stream, ...(entry.history ? { history: entry.history } : {}), canonical: entry.canonical === true, archived: entry.archived === true };
    if (!gateway && refused) { worlds[world] = { unconfigured: true, ...rest }; continue; }
    if (!gateway) throw Error('world-routing-unconfigured');
    worlds[world] = { gateway: gateway.origin, ...rest,
      ...(entry.machine !== undefined ? { machine: gateway.machine } : {}), ...(gateway.here ? {} : { elsewhere: machines.machines[gateway.machine].origin }) };
  }
  return worlds;
}

const reply = (res, status, refused, head = false) => res.writeHead(status, { 'content-type': 'application/json', 'cache-control': 'no-store', 'x-robots-tag': 'noindex, nofollow', 'x-content-type-options': 'nosniff' }).end(head ? undefined : JSON.stringify({ refused }));
const socketReply = (socket, status, refused) => socket.end(`HTTP/1.1 ${status} Refused\r\nContent-Type: application/json\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n${JSON.stringify({ refused })}`);

/** A creator's own gateway endpoints (#1960), each a POST: an upload (#3697), a bulk edit (#3695), a helper's token (#3727). */
const CREATOR_POSTS = ['/v2/creator-token', '/v2/creator-upload', '/v2/creator-edit', '/v2/creator-helper'];

/** The public bootstrap and the native gateway endpoints (the socket, the creator's posts, the entries, the kinds text, allowed uploads, the creator's list and removal of uploads), on canonical and preview world paths. */
export function worldRoutes(file = process.env.SOULS_WORLD_ROUTES || WORLD_ROUTES, machinesFile = process.env.SOULS_MACHINES || MACHINES) {
  // The machines list, read once at start. One that is present and refused is said here and on the gauge (`state`),
  // and until a restart with a good one, a world whose route names a machine answers 503 `machines-unconfigured`.
  const { machines, problem } = machinesOrProblem(machinesFile);
  if (problem) console.error(`world-routes: machines-unconfigured: the machines list is refused (${problem}): worlds on this machine are served; a world that names a machine answers 503 until the list is fixed and this program restarted`);
  const state = { machines: problem ? 'unconfigured' : machines ? 'listed' : 'none', ...(problem ? { problem } : {}) };
  const routes = () => readWorldRoutes(file, machines, { refused: Boolean(problem) });
  const selected = (req) => {
    const url = new URL(req.url, 'http://origin'), match = WORLD.exec(url.pathname);
    if (!match) return null;
    const [, preview = '', world, path = '/'] = match, base = `/${preview}w/${world}`;
    if (!['/v1/bootstrap', '/views/world.json', '/v2/ws', '/v2/entries', '/v2/kinds', UPLOADS, ...CREATOR_POSTS].includes(path) && !UPLOAD.test(path)) return null;
    let entry;
    try { entry = routes()[world]; } catch { return { status: 503, refused: 'world-routing-unconfigured' }; }
    if (!entry) return { status: 404, refused: 'world-not-routed' };
    if (entry.unconfigured) return { status: 503, refused: 'machines-unconfigured' };
    if (entry.archived) return { status: 410, refused: 'world-archived' };
    if (!preview && !entry.canonical) return { status: 404, refused: 'world-preview-only' };
    // The queries passed on: a replaced agent's sign-in that asks only if its Soul is free (gatewayd's `FREE`).
    const free = path === '/v2/ws' && url.search === '?free=1';
    // #6342: and a god's helper asked for a number of minutes (`build claim --helper --minutes <n>`); the gateway checks
    // the number's range (`helper-minutes`)
    const helper = path === '/v2/creator-helper' && /^\?minutes=\d{1,4}$/.test(url.search);
    if (url.search && !free && !helper) return { status: 400, refused: 'world-route-query' };
    const protocol = req.headers['x-forwarded-proto'] === 'https' ? 'https:' : 'http:';
    const origin = `${protocol}//${req.headers.host}`;
    if (req.headers.origin && req.headers.origin !== origin) return { status: 403, refused: 'origin-refused' };
    let host;
    try { host = new URL(origin).hostname; } catch { return { status: 400, refused: 'world-route-host' }; }
    if (/^Bearer test:/i.test(req.headers.authorization ?? '') && (protocol !== 'http:' || !local(host))) return { status: 403, refused: 'test-sign-in-public-address' };
    return { entry, world, path, base, free, ...(helper ? { search: url.search } : {}) };
  };
  const headers = (req) => {
    const out = { ...req.headers };
    // The native server receives the real browser Origin and bearer unchanged, never fabricated identity headers.
    for (const name of Object.keys(out)) if (name === 'forwarded' || name.startsWith('x-forwarded-') || name === 'proxy-authorization' || name.startsWith('x-souls-')) delete out[name];
    return out;
  };
  const handle = (req, res) => {
    const route = selected(req);
    if (!route) return false;
    if (route.refused) { reply(res, route.status, route.refused, req.method === 'HEAD'); return true; }
    const { entry, world, path, base } = route;
    if (path === '/v1/bootstrap' || path === '/views/world.json') {
      if (req.method !== 'GET' && req.method !== 'HEAD') { reply(res, 405, 'read-only'); return true; }
      const body = JSON.stringify({ world, stream: entry.stream, ...(entry.history ? { history: entry.history } : {}), directory: '/', gateway: `${base}/v2/ws`, creatorToken: `${base}/v2/creator-token` });
      res.writeHead(200, { 'content-type': 'application/json', 'content-length': Buffer.byteLength(body), 'cache-control': 'no-store', 'x-robots-tag': 'noindex, nofollow', 'x-content-type-options': 'nosniff' }).end(req.method === 'HEAD' ? undefined : body);
      return true;
    }
    // #3760: a paired client's kind entries (GET, revalidated by its tag) pass through as the gateway answers them, and
    // so does a creator's kinds text (#1960).
    const entries = (path === '/v2/entries' || path === '/v2/kinds') && req.method === 'GET';
    // K3: an allowed upload's bytes, which the page draws a creator's kind with; cached as the gateway says (immutable)
    const upload = UPLOAD.test(path) && (req.method === 'GET' || req.method === 'HEAD');
    // #6471: the creator's own list and removal, by its bearer, never cached
    const own = (path === UPLOADS && req.method === 'GET') || (UPLOAD.test(path) && req.method === 'DELETE');
    if (!entries && !upload && !own && (!CREATOR_POSTS.includes(path) || req.method !== 'POST')) { reply(res, 405, path === '/v2/ws' ? 'websocket-required' : 'method'); return true; }
    // An upload's check and a bulk edit's answer take longer than a token's (the client waits 30 s and 10 s).
    const within = path === '/v2/creator-upload' ? 35_000 : path === '/v2/creator-edit' ? 15_000 : 5000;
    const upstream = request(new URL(path + (route.search ?? ''), entry.gateway), { method: req.method, headers: headers(req), timeout: within }, answer => {
      res.writeHead(answer.statusCode, { ...answer.headers, ...(upload ? {} : { 'cache-control': entries ? 'private, no-cache' : 'no-store' }), 'x-robots-tag': 'noindex, nofollow' }); answer.pipe(res);
    });
    upstream.on('timeout', () => upstream.destroy());
    upstream.on('error', () => { if (res.destroyed) return; if (!res.headersSent) reply(res, 502, 'gateway-unreachable'); else res.destroy(); });
    req.on('aborted', () => upstream.destroy());
    res.on('close', () => { if (!res.writableEnded) upstream.destroy(); });
    req.pipe(upstream);
    return true;
  };
  const upgrade = (req, socket, head) => {
    let route;
    try { route = selected(req); } catch { return socketReply(socket, 400, 'world-route-request'); }
    if (!route) return socketReply(socket, 404, 'world-not-routed');
    if (route.refused) return socketReply(socket, route.status, route.refused);
    if (route.path !== '/v2/ws' || req.method !== 'GET') return socketReply(socket, 405, 'method');
    const upstream = request(new URL(route.free ? '/v2/ws?free=1' : '/v2/ws', route.entry.gateway), { headers: headers(req), timeout: 5000 });
    let upgraded = false;
    socket.on('close', () => upstream.destroy());
    upstream.on('upgrade', (answer, native, nativeHead) => {
      if (socket.destroyed) { native.destroy(); return; }
      upgraded = true;
      upstream.setTimeout(0);
      socket.write(`HTTP/1.1 ${answer.statusCode} ${answer.statusMessage}\r\n${answer.rawHeaders.reduce((all, item, i) => all + item + (i % 2 ? '\r\n' : ': '), '')}\r\n`);
      if (head.length) native.write(head);
      if (nativeHead.length) socket.write(nativeHead);
      native.on('error', () => socket.destroy()); socket.on('error', () => native.destroy());
      native.on('close', () => socket.destroy()); socket.on('close', () => native.destroy());
      socket.pipe(native).pipe(socket);
    });
    upstream.on('response', answer => { socketReply(socket, answer.statusCode, 'gateway-refused'); answer.resume(); });
    upstream.on('timeout', () => upstream.destroy());
    upstream.on('error', () => { if (!socket.destroyed) { if (upgraded) socket.destroy(); else socketReply(socket, 502, 'gateway-unreachable'); } });
    socket.on('error', () => upstream.destroy()); upstream.end();
  };
  // A world on another machine: its stream and history are that machine's files, served by that machine's own origin.
  // `pass` answers such a request (as the viewers' origin sees it: the front door has taken `/s` off) from there and
  // returns true; any other request is left alone (false). The answer's status, body and headers come back as they are,
  // so every cache keeps it exactly as long as the machine that wrote it says; nothing is kept here. With no machines
  // list this is one comparison a request. The prefixes are read from the routes at most once a second.
  //
  // The path is matched as the other origin will read it: decoded once and with its dot segments resolved. One that
  // lands under such a world's prefix and was not written plainly (a dot segment, `%2e`, a backslash, a control
  // character, an empty segment) is refused 400 `world-route-path`; what is sent on is that plain path, each segment
  // encoded again, so the other origin reads the same path and nothing outside the routed prefix can be asked of it.
  // A path under an archived world's prefix, or under a world's whose machine the refused list cannot name, is
  // answered here (410, 503) and never read from this machine's disk.
  const PASSED = ['accept-encoding', 'range', 'if-none-match', 'if-range'], HOP = ['connection', 'keep-alive', 'transfer-encoding', 'upgrade', 'proxy-authenticate', 'proxy-connection', 'te', 'trailer'];
  let elsewhere = [], readAt = -Infinity;
  const prefixes = () => {
    if (Date.now() - readAt < 1000) return elsewhere;
    readAt = Date.now();
    try {
      elsewhere = Object.values(routes()).filter(r => r.elsewhere || r.unconfigured)
        .flatMap(r => [r.stream, r.history].filter(Boolean).map(path => ({ prefix: path.slice(2), origin: r.elsewhere,
          refuse: r.unconfigured ? [503, 'machines-unconfigured'] : r.archived ? [410, 'world-archived'] : null })));
    } catch { /* unreadable routes: the last good prefixes stay, as the last good files stay on a disk */ }
    return elsewhere;
  };
  const pass = (req, res, stats = {}) => {
    if (state.machines === 'none' || (req.method !== 'GET' && req.method !== 'HEAD') || req.url.includes('?')) return false;
    let path;
    try { path = decodeURIComponent(req.url); } catch { return false; }
    if (!path.startsWith('/')) return false;
    const flat = posix.normalize(path.replaceAll('\\', '/')), to = prefixes().find(p => flat.startsWith(p.prefix));
    if (!to) return false;
    const head = req.method === 'HEAD';
    // eslint-disable-next-line no-control-regex
    if (flat !== path || /[\u0000-\u001f\u007f]/.test(path)) { stats.passRefused = (stats.passRefused ?? 0) + 1; reply(res, 400, 'world-route-path', head); return true; }
    if (to.refuse) { stats.passRefused = (stats.passRefused ?? 0) + 1; reply(res, to.refuse[0], to.refuse[1], head); return true; }
    stats.passed = (stats.passed ?? 0) + 1;
    const failed = () => { stats.passFailed = (stats.passFailed ?? 0) + 1; if (res.destroyed) return; if (!res.headersSent) reply(res, 502, 'machine-unreachable', head); else res.destroy(); };
    const headers = Object.fromEntries(PASSED.filter(name => req.headers[name] !== undefined).map(name => [name, req.headers[name]]));
    const upstream = request(`${to.origin}${flat.split('/').map(encodeURIComponent).join('/')}`, { method: req.method, headers, timeout: 5000 }, answer => {
      const out = { ...answer.headers };
      for (const name of HOP) delete out[name];
      res.writeHead(answer.statusCode, out); answer.pipe(res);
      answer.on('error', failed);
    });
    upstream.on('timeout', () => upstream.destroy());
    upstream.on('error', failed);
    res.on('close', () => { if (!res.writableEnded) upstream.destroy(); });
    upstream.end();
    return true;
  };
  return { handle, upgrade, pass, state };
}
