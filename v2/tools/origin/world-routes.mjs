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
// `gatewayOf`, decides what every reader of the routes may dial (this relay, the launcher's fence, the connector's
// worlds): loopback for a world here, the listed address of the machine the route names for a world elsewhere, and
// nothing else. An address is an IPv4 literal, never a name, so no resolver stands between the two files and a dial.
// With no machines list every reader behaves as before it existed: loopback only, and a route naming a machine refuses.
import { readFileSync } from 'node:fs';
import { request } from 'node:http';

export const WORLD_ROUTES = '/var/lib/souls/routes/worlds.json';
export const MACHINES = '/etc/souls/machines.json';
const WORLD = /^\/(preview\/)?w\/([a-z0-9][a-z0-9-]{0,62})(\/.*)?$/;
const local = (host) => host === 'localhost' || host === '[::1]' || /^127\.(?:\d{1,3}\.){2}\d{1,3}$/.test(host);
const MACHINE = /^[a-z][a-z0-9-]{0,31}$/;
const ipv4 = (s) => typeof s === 'string' && /^(?:0|[1-9]\d{0,2})(?:\.(?:0|[1-9]\d{0,2})){3}$/.test(s) && s.split('.').every(n => Number(n) <= 255);
const port = (n) => Number.isSafeInteger(n) && n >= 1 && n <= 65535;

/**
 * The machines list: `{ here, machines: { <name>: { address, origin, memory_bytes, accepts } } }` (`origin` is that
 * machine's own viewers' origin, `http://<address>:<origin_port>`), or null when there is no list (the file is
 * absent): one machine, as before. A list that is present and wrong, or that does not list this machine's own name
 * (`here`, SOULS_MACHINE), throws `machines-unconfigured`: the readers then refuse closed.
 */
export function readMachines(file = process.env.SOULS_MACHINES || MACHINES, here = process.env.SOULS_MACHINE) {
  let text;
  try { text = readFileSync(file, 'utf8'); } catch (error) { if (error.code === 'ENOENT') return null; throw Error('machines-unconfigured'); }
  let value;
  try { value = JSON.parse(text); } catch { throw Error('machines-unconfigured'); }
  if (!value || value.schema !== 'souls/machines/1' || !value.machines || typeof value.machines !== 'object' || Array.isArray(value.machines)) throw Error('machines-unconfigured');
  const machines = Object.create(null), seen = new Set();
  for (const [name, m] of Object.entries(value.machines)) {
    if (!MACHINE.test(name) || !m || typeof m !== 'object' || !ipv4(m.address) || seen.has(m.address) || !Number.isSafeInteger(m.memory_bytes) || m.memory_bytes <= 0
      || typeof m.accepts !== 'boolean' || (m.origin_port !== undefined && !port(m.origin_port))) throw Error('machines-unconfigured');
    seen.add(m.address);
    machines[name] = { address: m.address, origin: `http://${m.address}:${m.origin_port ?? 7320}`, memory_bytes: m.memory_bytes, accepts: m.accepts };
  }
  if (typeof here !== 'string' || !machines[here]) throw Error('machines-unconfigured');
  return { here, machines };
}

/**
 * The one check of a route's gateway, for every reader: `{ host, port, origin, machine, here }` when it may be dialled,
 * else null. `machine` is the route's machine (null with no list); `here` is whether that is this machine. Accepted:
 * `http://<host>[:<port>]` and nothing after it, where the host is loopback (or this machine's own listed address) for
 * a world here, and exactly the listed address of the machine the route names for a world on another. `machines` is
 * readMachines' value (null: no list, so loopback only and no route may name a machine).
 */
export function gatewayOf(entry, machines = null) {
  if (!entry || typeof entry !== 'object' || typeof entry.gateway !== 'string') return null;
  let u;
  try { u = new URL(entry.gateway); } catch { return null; }
  if (u.protocol !== 'http:' || u.username || u.password || u.search || u.hash || u.pathname !== '/' || entry.gateway !== u.origin) return null;
  let machine = null, here = true;
  if (entry.machine !== undefined) {
    if (typeof entry.machine !== 'string' || !machines || !Object.hasOwn(machines.machines, entry.machine)) return null;
    machine = entry.machine; here = machine === machines.here;
  } else if (machines) machine = machines.here;
  const listed = machine === null ? null : machines.machines[machine].address;
  if (here ? !local(u.hostname) && u.hostname !== listed : u.hostname !== listed) return null;
  return { host: u.hostname, port: u.port ? Number(u.port) : null, origin: u.origin, machine, here };
}

/** K3 (0.133): an allowed upload a creator's kind names (gatewayd's `GET /v2/uploads/<hash>`, immutable by hash). */
const UPLOAD = /^\/v2\/uploads\/1220[0-9a-f]{64}$/;
/** #6471: the creator's list of the world's uploads (GET), beside its removal of one (DELETE on UPLOAD). */
const UPLOADS = '/v2/uploads';
const publicPath = (s) => typeof s === 'string' && /^\/s\/[A-Za-z0-9._/-]+\/$/.test(s) && !s.split('/').some(p => p === '.' || p === '..');

/**
 * Only operator/placement-owned file bytes may name native listeners. Invalid metadata refuses closed. `machines` is
 * the machines list (readMachines' value; by default read from its file): a route on another listed machine carries
 * `machine` and `elsewhere`, that machine's own viewers' origin, which serves its stream.
 */
export function readWorldRoutes(file, machines = readMachines()) {
  const value = JSON.parse(readFileSync(file, 'utf8'));
  if (!value || value.schema !== 'souls/world-routes/1' || !value.worlds || Array.isArray(value.worlds)) throw Error('world-routing-unconfigured');
  const worlds = Object.create(null);
  for (const [world, entry] of Object.entries(value.worlds)) {
    if (!/^[a-z0-9][a-z0-9-]{0,62}$/.test(world) || !entry || !publicPath(entry.stream) || (entry.history !== undefined && !publicPath(entry.history)) || (entry.canonical !== undefined && typeof entry.canonical !== 'boolean') || (entry.archived !== undefined && typeof entry.archived !== 'boolean')) throw Error('world-routing-unconfigured');
    const gateway = gatewayOf(entry, machines);
    if (!gateway) throw Error('world-routing-unconfigured');
    worlds[world] = { gateway: gateway.origin, stream: entry.stream, ...(entry.history ? { history: entry.history } : {}), canonical: entry.canonical === true, archived: entry.archived === true,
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
  // The machines list, read once at start. One that is present and wrong refuses every routed request until a restart.
  let machines = null, unlisted = false;
  try { machines = readMachines(machinesFile); } catch { unlisted = true; }
  const routes = () => { if (unlisted) throw Error('machines-unconfigured'); return readWorldRoutes(file, machines); };
  const selected = (req) => {
    const url = new URL(req.url, 'http://origin'), match = WORLD.exec(url.pathname);
    if (!match) return null;
    const [, preview = '', world, path = '/'] = match, base = `/${preview}w/${world}`;
    if (!['/v1/bootstrap', '/views/world.json', '/v2/ws', '/v2/entries', '/v2/kinds', UPLOADS, ...CREATOR_POSTS].includes(path) && !UPLOAD.test(path)) return null;
    let entry;
    try { entry = routes()[world]; } catch { return { status: 503, refused: 'world-routing-unconfigured' }; }
    if (!entry) return { status: 404, refused: 'world-not-routed' };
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
  const PASSED = ['accept-encoding', 'range', 'if-none-match', 'if-range'], HOP = ['connection', 'keep-alive', 'transfer-encoding', 'upgrade', 'proxy-authenticate', 'proxy-connection', 'te', 'trailer'];
  let elsewhere = [], readAt = -Infinity;
  const prefixes = () => {
    if (Date.now() - readAt < 1000) return elsewhere;
    readAt = Date.now();
    try {
      elsewhere = Object.values(routes()).filter(r => r.elsewhere && !r.archived)
        .flatMap(r => [r.stream, r.history].filter(Boolean).map(path => ({ prefix: path.slice(2), origin: r.elsewhere })));
    } catch { /* unreadable routes: the last good prefixes stay, as the last good files stay on a disk */ }
    return elsewhere;
  };
  const pass = (req, res, stats = {}) => {
    if (!machines || unlisted || (req.method !== 'GET' && req.method !== 'HEAD') || req.url.includes('?')) return false;
    const to = prefixes().find(p => req.url.startsWith(p.prefix));
    if (!to) return false;
    stats.passed = (stats.passed ?? 0) + 1;
    const failed = () => { stats.passFailed = (stats.passFailed ?? 0) + 1; if (res.destroyed) return; if (!res.headersSent) reply(res, 502, 'machine-unreachable', req.method === 'HEAD'); else res.destroy(); };
    const headers = Object.fromEntries(PASSED.filter(name => req.headers[name] !== undefined).map(name => [name, req.headers[name]]));
    // The path is the request's own bytes after a listed machine's origin: a path can never name another host.
    const upstream = request(`${to.origin}${req.url}`, { method: req.method, headers, timeout: 5000 }, answer => {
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
  return { handle, upgrade, pass };
}
