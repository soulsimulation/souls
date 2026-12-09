// Worlds on more than one machine (#6537): the machines list, the one check of a route's gateway (`gatewayOf`) as the
// relay and the connector's worlds use it, and the viewers' origin passing the stream of a world on another listed
// machine to that machine's own origin. The launcher's fence uses the same check (tools/world-launcher/cutover.test.mjs).
// The stand-in with real worlds: v2/tools/ops/tests/two-machines.sh.
import assert from 'node:assert/strict';
import { chmodSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { spawnSync } from 'node:child_process';
import { createServer, request } from 'node:http';
import { networkInterfaces } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { after, before, test } from 'node:test';
import { createAgents } from './agents.mjs';
import { createOrigin, IMMUTABLE, POINTER } from './origin.mjs';
import { dialOf, gatewayOf, readMachines, readWorldRoutes } from './world-routes.mjs';
import { connectorWorlds } from '../ops/proxy/mcp-worlds.mjs';

const GB = 2 ** 30;
// The list must be root's alone; these tests do not run as root, so the owner they expect is this user (the hook a
// stand-in uses too), and each list is written 0644 whatever the umask.
const ME = process.getuid();
process.env.SOULS_MACHINES_OWNER = String(ME);
const writeList = (file, value, mode = 0o644) => { writeFileSync(file, typeof value === 'string' ? value : JSON.stringify(value)); chmodSync(file, mode); };
const list = (machines) => ({ schema: 'souls/machines/1', machines });
const two = { here: 'm1', machines: { m1: { address: '10.0.0.1', origin: 'http://10.0.0.1:7320', memory_bytes: 64 * GB, accepts: false }, m2: { address: '10.0.0.2', origin: 'http://10.0.0.2:7320', memory_bytes: 64 * GB, accepts: true } } };
const route = (gateway, machine) => ({ gateway, stream: '/s/w/x/', canonical: true, ...(machine === undefined ? {} : { machine }) });
/** The relay's reading and the connector's of one route under `machines`: [accepted by the relay, the connector's address]. */
const readers = (dir, entry, machines) => {
  const file = join(dir, `routes-${Math.random().toString(36).slice(2)}.json`), table = { schema: 'souls/world-routes/1', worlds: { x: entry } };
  writeFileSync(file, JSON.stringify(table));
  let relay = null;
  try { relay = readWorldRoutes(file, machines).x; } catch (error) { assert.equal(error.message, 'world-routing-unconfigured'); }
  return { relay, connector: connectorWorlds(table, machines).x ?? null };
};

let dir, off = '127.0.0.1';
before(async () => {
  const scratch = fileURLToPath(new URL('../../../.local/', import.meta.url));
  mkdirSync(scratch, { recursive: true });
  dir = mkdtempSync(join(scratch, 'v2-machines-'));
  for (const a of Object.values(networkInterfaces()).flat()) if (a && a.family === 'IPv4' && !a.internal && await reaches(a.address)) { off = a.address; break; }
});
after(() => rmSync(dir, { recursive: true, force: true }));

test('the machines list: absent is one machine; present, it names each machine and must list this one', () => {
  const file = join(dir, 'machines.json');
  assert.equal(readMachines(join(dir, 'none.json'), 'm1'), null, 'no list: every reader behaves as before');
  writeList(file, list({ m1: { address: '10.0.0.1', memory_bytes: 64 * GB, accepts: false }, m2: { address: '10.0.0.2', memory_bytes: 64 * GB, accepts: true, origin_port: 7421 } }));
  const read = readMachines(file, 'm1');
  assert.equal(read.here, 'm1');
  assert.deepEqual({ ...read.machines.m2 }, { address: '10.0.0.2', origin: 'http://10.0.0.2:7421', memory_bytes: 64 * GB, accepts: true });
  assert.equal(read.machines.m1.origin, 'http://10.0.0.1:7320');
  for (const here of [undefined, 'm3', 'local']) assert.throws(() => readMachines(file, here), /machines-unconfigured/, `this machine is ${here}`);
  const ok = { address: '10.0.0.1', memory_bytes: GB, accepts: true };
  for (const bad of [null, [], { schema: 'souls/machines/2', machines: { m1: ok } }, list([]), list({ M1: ok }), list({ m1: { ...ok, address: 'm1.internal' } }),
    list({ m1: { ...ok, address: '10.0.0.256' } }), list({ m1: { ...ok, address: '10.0.0.1:80' } }), list({ m1: { ...ok, address: 'fd00::1' } }), list({ m1: { ...ok, memory_bytes: 0 } }),
    list({ m1: { ...ok, accepts: 'yes' } }), list({ m1: { ...ok, origin_port: 0 } }), list({ m1: ok, m2: ok })]) {
    writeList(file, bad);
    assert.throws(() => readMachines(file, 'm1'), /machines-unconfigured/, JSON.stringify(bad));
  }
  writeList(file, '{');
  assert.throws(() => readMachines(file, 'm1'), (e) => e.message === 'machines-unconfigured' && e.why === 'not JSON');
});

test('the machines list is root\'s alone: one another user owns, or one its group or others may write, is refused', () => {
  const file = join(dir, 'trust.json'), good = list({ m1: { address: '10.0.0.1', memory_bytes: GB, accepts: true } });
  const why = (...args) => { try { readMachines(...args); return null; } catch (e) { assert.equal(e.message, 'machines-unconfigured'); return e.why; } };
  writeList(file, good);
  assert.equal(why(file, 'm1', { owner: ME }), null, 'owned by the expected user, 0644: read');
  // production's rule, with no hook: the owner must be root (this test's user is not)
  if (ME !== 0) assert.equal(why(file, 'm1', { owner: 0 }), 'not owned by root');
  assert.equal(why(file, 'm1', { owner: ME + 1 }), `not owned by uid ${ME + 1}`);
  for (const mode of [0o664, 0o646, 0o666, 0o620, 0o602]) { chmodSync(file, mode | 0o400); assert.equal(why(file, 'm1', { owner: ME }), 'writable by its group or by others', mode.toString(8)); }
  for (const mode of [0o644, 0o600, 0o640, 0o444]) { chmodSync(file, mode); assert.equal(why(file, 'm1', { owner: ME }), null, mode.toString(8)); }
  assert.equal(why(dir, 'm1', { owner: ME }), 'not a file');
  // the default owner is root unless the hook names another: SOULS_MACHINES_OWNER
  const hook = process.env.SOULS_MACHINES_OWNER;
  try { delete process.env.SOULS_MACHINES_OWNER; if (ME !== 0) assert.equal(why(file, 'm1'), 'not owned by root'); process.env.SOULS_MACHINES_OWNER = 'me'; assert.match(why(file, 'm1'), /^not owned by/); }
  finally { process.env.SOULS_MACHINES_OWNER = hook; }
});

test('no machines list: the launcher and the connector dial exactly what they dialled before it existed, 127.0.0.1 and nothing else', () => {
  // the rule both had before #6537: http, host 127.0.0.1 or localhost, a port, nothing after it; dialled at 127.0.0.1
  const before = (s) => { let u; try { u = new URL(s); } catch { return null; } return u.protocol === 'http:' && (u.hostname === '127.0.0.1' || u.hostname === 'localhost') && u.port && !u.username && !u.password && u.pathname === '/' && !u.search && !u.hash && s === u.origin ? { host: '127.0.0.1', port: Number(u.port) } : null; };
  const gateways = ['http://127.0.0.1:7501', 'http://localhost:7501', 'http://127.0.0.2:7501', 'http://127.1.2.3:7501', 'http://127.0.0.1', 'http://localhost', 'http://[::1]:7501', 'http://0.0.0.0:7501',
    'http://10.0.0.2:7501', 'https://127.0.0.1:7501', 'ws://127.0.0.1:7501', 'http://127.0.0.1:7501/', 'http://127.0.0.1:7501/x', 'http://LOCALHOST:7501', 'http://127.0.0.1:07501', 'http://2130706433:7501', 'not a url'];
  for (const gateway of gateways) {
    assert.deepEqual(dialOf(route(gateway), null), before(gateway), gateway);
    assert.equal(connectorWorlds({ schema: 'souls/world-routes/1', worlds: { x: route(gateway) } }, null).x ?? null, before(gateway) ? `ws://127.0.0.1:${before(gateway).port}/v2/ws` : null, gateway);
  }
  assert.deepEqual(dialOf(route('http://127.0.0.1:7501'), null), { host: '127.0.0.1', port: 7501 });
  assert.equal(dialOf(route('http://127.0.0.2:7501'), null), null, 'another loopback address was never dialled, and is not now');
  // with a list: still 127.0.0.1 alone on loopback; and the listed addresses
  assert.equal(dialOf(route('http://127.0.0.2:7501'), two), null);
  assert.deepEqual(dialOf(route('http://localhost:7501', 'm1'), two), { host: '127.0.0.1', port: 7501 });
  assert.deepEqual(dialOf(route('http://10.0.0.1:7501'), two), { host: '10.0.0.1', port: 7501 });
  assert.deepEqual(dialOf(route('http://10.0.0.2:7501', 'm2'), two), { host: '10.0.0.2', port: 7501 });
  assert.equal(dialOf(route('http://10.0.0.2', 'm2'), two), null, 'no port: nowhere');
});

test('A1: a gateway on a listed machine is accepted by the relay and the connector; on an unlisted address, by neither', () => {
  // a world here: loopback, as today, named or not; and this machine's own listed address
  assert.deepEqual(gatewayOf(route('http://127.0.0.1:7501'), two), { host: '127.0.0.1', port: 7501, origin: 'http://127.0.0.1:7501', machine: 'm1', here: true });
  assert.equal(readers(dir, route('http://127.0.0.1:7501', 'm1'), two).connector, 'ws://127.0.0.1:7501/v2/ws');
  assert.equal(readers(dir, route('http://10.0.0.1:7501', 'm1'), two).connector, 'ws://10.0.0.1:7501/v2/ws');
  // a world on another listed machine, at that machine's address
  const far = readers(dir, route('http://10.0.0.2:7501', 'm2'), two);
  assert.deepEqual({ ...far.relay }, { gateway: 'http://10.0.0.2:7501', stream: '/s/w/x/', canonical: true, archived: false, machine: 'm2', elsewhere: 'http://10.0.0.2:7320' });
  assert.equal(far.connector, 'ws://10.0.0.2:7501/v2/ws');
  assert.equal(gatewayOf(route('http://10.0.0.2:7501', 'm2'), two).here, false);
  const refused = [
    [route('http://10.0.0.9:7501', 'm2'), 'a listed machine named by a route that points at an unlisted address'],
    [route('http://10.0.0.1:7501', 'm2'), 'a listed machine named by a route that points at another listed machine'],
    [route('http://127.0.0.1:7501', 'm2'), 'another machine named by a route that points at loopback: it would be dialled here'],
    [route('http://10.0.0.2:7501'), 'a listed address, but the route names no machine'],
    [route('http://10.0.0.9:7501'), 'an unlisted address'],
    [route('http://10.0.0.9:7501', 'm9'), 'an unlisted machine'],
    [route('http://127.0.0.1:7501', 'm9'), 'an unlisted machine, even on loopback'],
    [route('http://10.0.0.2:7501', ['m2']), 'a machine that is not a name'],
    [route('http://10.0.0.2:7501', '__proto__'), 'a machine named after an object\'s own parts'],
    [route('https://10.0.0.2:7501', 'm2'), 'https'], [route('ws://10.0.0.2:7501', 'm2'), 'a socket scheme'], [route('file:///etc/passwd', 'm2'), 'a file'],
    [route('http://10.0.0.2:7501/x', 'm2'), 'a path'], [route('http://m2.internal:7501', 'm2'), 'a name for the address'],
    [route(`http://${['u', 'p'].join(':')}@10.0.0.2:7501`, 'm2'), 'a user'],
  ];
  for (const [entry, why] of refused) {
    assert.equal(gatewayOf(entry, two), null, why);
    assert.deepEqual(readers(dir, entry, two), { relay: null, connector: null }, why);
  }
});

test('A3: with no machines list, loopback is accepted and everything else refused, a named machine too', () => {
  assert.deepEqual(gatewayOf(route('http://127.0.0.1:7501'), null), { host: '127.0.0.1', port: 7501, origin: 'http://127.0.0.1:7501', machine: null, here: true });
  assert.deepEqual({ ...readers(dir, route('http://localhost:7501'), null).relay }, { gateway: 'http://localhost:7501', stream: '/s/w/x/', canonical: true, archived: false });
  assert.equal(readers(dir, route('http://localhost:7501'), null).connector, 'ws://127.0.0.1:7501/v2/ws');
  for (const entry of [route('http://10.0.0.2:7501'), route('http://10.0.0.2:7501', 'm2'), route('http://127.0.0.1:7501', 'm1'), route('https://127.0.0.1:7501')])
    assert.deepEqual(readers(dir, entry, null), { relay: null, connector: null }, JSON.stringify(entry));
});

// ---------------------------------------------------------------- real sockets: a second "machine" at another address
// The other machine's address: this host's own first IPv4 address off loopback that answers a connection from this
// host (a route there is one today's loopback rule refuses; CI's Linux has one), else loopback (a laptop whose
// firewall resets a connection to its own address: the checks above still cover an address off loopback).
function reaches(address) { return new Promise((ok) => {
  const server = createServer((req, res) => res.end()), done = (yes) => { server.close(); server.closeAllConnections?.(); ok(yes); };
  server.on('error', () => ok(false));
  server.listen(0, address, () => {
    const probe = request({ host: address, port: server.address().port, timeout: 1000, agent: false }, (res) => { res.resume(); done(true); });
    probe.on('error', () => done(false)); probe.on('timeout', () => probe.destroy()); probe.end();
  });
}); }
const shut = (...servers) => { for (const s of servers) { s.close(); s.closeAllConnections(); } };
const listen = (server, host) => new Promise((ok) => server.listen(0, host, () => ok(server.address().port)));
const ask = (port, path, { method = 'GET', headers = {}, host = '127.0.0.1' } = {}) => new Promise((ok, fail) => {
  const req = request({ host, port, path, method, headers, agent: false }, (res) => { const parts = []; res.on('data', (d) => parts.push(d)); res.on('end', () => ok({ status: res.statusCode, headers: res.headers, body: Buffer.concat(parts).toString() })); });
  req.on('error', fail); req.end();
});

test('A4: the relay reaches a listed machine\'s gateway, and no made-up host or forwarding header changes the upstream', async (t) => {
  const asked = [], decoyAsked = [];
  const gateway = createServer((req, res) => { asked.push({ url: req.url, headers: req.headers }); res.writeHead(200, { 'content-type': 'text/plain' }).end('kinds of m2'); });
  const decoy = createServer((req, res) => { decoyAsked.push(req.url); res.writeHead(200).end('decoy'); });
  const gatewayPort = await listen(gateway, off), decoyPort = await listen(decoy, '127.0.0.1');
  const machines = join(dir, 'a4-machines.json'), routes = join(dir, 'a4-routes.json');
  writeList(machines, list({ m1: { address: '10.255.255.1', memory_bytes: GB, accepts: false }, m2: { address: off, memory_bytes: GB, accepts: true } }));
  writeFileSync(routes, JSON.stringify({ schema: 'souls/world-routes/1', worlds: { far: { gateway: `http://${off}:${gatewayPort}`, stream: '/s/w/far/', canonical: true, machine: 'm2' } } }));
  process.env.SOULS_MACHINE = 'm1';
  const { server } = createAgents(routes, machines), port = await listen(server, '127.0.0.1');
  t.after(() => { shut(server, gateway, decoy); delete process.env.SOULS_MACHINE; });
  const there = `127.0.0.1:${decoyPort}`;
  const plain = await ask(port, '/w/far/v2/kinds', { headers: { authorization: 'Bearer soul-token' } });
  assert.deepEqual([plain.status, plain.body], [200, 'kinds of m2']);
  assert.equal(asked[0].headers.authorization, 'Bearer soul-token', 'the bearer reaches the gateway as sent');
  for (const headers of [{ host: there }, { 'x-forwarded-host': there }, { 'x-forwarded-for': there, 'x-forwarded-server': there }, { forwarded: `for=${there};host=${there};proto=http` },
    { 'x-souls-upstream': `http://${there}`, 'x-souls-machine': 'm9' }, { 'x-original-url': `http://${there}/v2/kinds`, 'x-rewrite-url': `http://${there}/v2/kinds` }]) {
    const got = await ask(port, '/w/far/v2/kinds', { headers });
    assert.deepEqual([got.status, got.body], [200, 'kinds of m2'], JSON.stringify(headers));
  }
  // a request whose target is a whole address, or names a host in its path: the route's own gateway answers or nothing does
  for (const path of [`http://${there}/w/far/v2/kinds`, `//${there}/w/far/v2/kinds`, `/w/far/v2/kinds@${there}`]) {
    const got = await ask(port, path);
    assert.ok(got.status === 404 || got.body === 'kinds of m2', `${path}: ${got.status} ${got.body}`);
  }
  assert.deepEqual(decoyAsked, [], 'the address a request made up was never asked');
  assert.ok(asked.length >= 7);
  for (const a of asked) for (const name of Object.keys(a.headers)) assert.ok(!name.startsWith('x-forwarded-') && name !== 'forwarded' && !name.startsWith('x-souls-'), `${name} never reaches the gateway`);
});

test('the origin passes the stream and history of a world on another machine to that machine\'s origin, headers unchanged; a world here is read from disk', async (t) => {
  // machine 2: its own origin over its own disk
  const disk2 = join(dir, 'disk2'), disk1 = join(dir, 'disk1');
  mkdirSync(join(disk2, 'w/far/views/g1'), { recursive: true }); mkdirSync(join(disk2, 'w/far/history/bundles/0'), { recursive: true }); mkdirSync(join(disk1, 'w/near/views/g1'), { recursive: true });
  writeFileSync(join(disk2, 'w/far/views/g1/pointer'), 'pointer of far');
  writeFileSync(join(disk2, 'w/far/views/g1/7'), 'part seven of far');
  writeFileSync(join(disk2, 'w/far/history/bundles/0/index'), 'history of far');
  writeFileSync(join(disk1, 'w/near/views/g1/pointer'), 'pointer of near');
  // machine 2 holds more than the routed world: another world's files, and an older generation of far's
  mkdirSync(join(disk2, 'w/secret/views/g1'), { recursive: true }); writeFileSync(join(disk2, 'w/secret/views/g1/pointer'), 'another world of machine 2');
  mkdirSync(join(disk2, 'w/far/views/g0'), { recursive: true }); writeFileSync(join(disk2, 'w/far/views/g0/pointer'), 'an old generation of far');
  // the front machine's disk holds a file at the far world's path: it must never be what a viewer of far is given
  mkdirSync(join(disk1, 'w/far/views/g1'), { recursive: true }); writeFileSync(join(disk1, 'w/far/views/g1/pointer'), 'a stale copy on machine 1');
  const second = createOrigin(disk2, { worldRoutes: join(dir, 'none.json'), machines: join(dir, 'none.json') }), secondPort = await listen(second.server, off);
  const machines = join(dir, 'pass-machines.json'), routes = join(dir, 'pass-routes.json');
  writeList(machines, list({ m1: { address: '10.255.255.1', memory_bytes: GB, accepts: false }, m2: { address: off, memory_bytes: GB, accepts: true, origin_port: secondPort } }));
  writeFileSync(routes, JSON.stringify({ schema: 'souls/world-routes/1', worlds: {
    far: { gateway: `http://${off}:1`, stream: '/s/w/far/views/g1/', history: '/s/w/far/history/', canonical: true, machine: 'm2' },
    near: { gateway: 'http://127.0.0.1:1', stream: '/s/w/near/views/g1/', canonical: true } } }));
  process.env.SOULS_MACHINE = 'm1';
  const front = createOrigin(disk1, { worldRoutes: routes, machines }), port = await listen(front.server, '127.0.0.1');
  t.after(() => { shut(front.server, second.server); delete process.env.SOULS_MACHINE; });

  const pointer = await ask(port, '/w/far/views/g1/pointer'), direct = await ask(secondPort, '/w/far/views/g1/pointer', { host: off });
  assert.deepEqual([pointer.status, pointer.body, pointer.headers['cache-control']], [200, 'pointer of far', POINTER]);
  const part = await ask(port, '/w/far/views/g1/7');
  assert.deepEqual([part.status, part.body, part.headers['cache-control']], [200, 'part seven of far', IMMUTABLE]);
  assert.match(part.headers.etag, /^"[0-9a-f]{64}"$/);
  assert.deepEqual([pointer.headers.etag, pointer.headers['content-length'], pointer.headers['content-type']], [direct.headers.etag, direct.headers['content-length'], direct.headers['content-type']], 'the other machine\'s own validator and length');
  const history = await ask(port, '/w/far/history/bundles/0/index');
  assert.deepEqual([history.status, history.body, history.headers['cache-control']], [200, 'history of far', 'public, no-cache, no-transform']);
  const again = await ask(port, '/w/far/history/bundles/0/index', { headers: { 'if-none-match': history.headers.etag } });
  assert.deepEqual([again.status, again.body], [304, ''], 'a reader\'s validator reaches the other machine');
  const ranged = await ask(port, '/w/far/views/g1/7', { headers: { range: 'bytes=0-3' } });
  assert.deepEqual([ranged.status, ranged.body, ranged.headers['content-range']], [206, 'part', 'bytes 0-3/17']);
  const head = await ask(port, '/w/far/views/g1/7', { method: 'HEAD' });
  assert.deepEqual([head.status, head.body, head.headers['content-length']], [200, '', '17']);
  const missing = await ask(port, '/w/far/views/g1/8');
  assert.deepEqual([missing.status, missing.headers['cache-control']], [404, 'no-store'], 'the other machine\'s miss, kept by no one');
  // a made-up host or forwarding header changes nothing
  const forged = await ask(port, '/w/far/views/g1/pointer', { headers: { host: 'evil.example', 'x-forwarded-host': 'evil.example', forwarded: 'host=evil.example' } });
  assert.equal(forged.body, 'pointer of far');
  // a world here is read from this machine's disk and counted as before
  const near = await ask(port, '/w/near/views/g1/pointer');
  assert.deepEqual([near.status, near.body], [200, 'pointer of near']);
  assert.equal(front.stats.passed, 8); assert.equal(front.stats.passFailed, 0); assert.equal(front.stats.pointer, 1);

  // A path reaches machine 2 only under the routed prefix, as machine 2 will read it. Each of these would, sent on as
  // written, have been resolved there to a file outside the prefix.
  const up = '../../../secret/views/g1/pointer';
  for (const path of [`/w/far/views/g1/${up}`, `/w/far/views/g1/${up.replaceAll('..', '%2e%2e')}`, `/w/far/views/g1/${up.replaceAll('..', '%2E.')}`, `/w/far/views/g1/${up.replaceAll('/', '%2f')}`,
    `/w/far/views/g1/${up.replaceAll('/', '\\')}`, `/w/far/views/g1/${up.replaceAll('/', '%5c')}`, '/w/far/views/g1/../g0/pointer', '/w/far/views/g1/%2e%2e/g0/pointer', '/w/far/views/g0/pointer']) {
    const got = await ask(port, path);
    assert.equal(got.status, 404, `${path}: ${got.status} ${got.body}`);
    assert.ok(!/machine 2|old generation/.test(got.body), path);
  }
  // twice encoded: sent on encoded again, so machine 2 reads a file named `%2e%2e`, which it has not
  const twice = await ask(port, `/w/far/views/g1/${up.replaceAll('..', '%252e%252e')}`);
  assert.deepEqual([twice.status, twice.body], [404, '']);
  // under the prefix, but not written plainly: refused here, by name, and never sent
  const passedBefore = front.stats.passed;
  for (const path of ['/w/far/views/g1/./pointer', '/w/far/views/g1//pointer', '/w/far/views/g1/x/../pointer', '/w/far/views/g1/%2e/pointer', '/w/near/../far/views/g1/pointer', '/w/near/%2e%2e/far/views/g1/pointer',
    '/w/far/views/g1/x/..%2fpointer', '/w/far/views/g1\\pointer', '/w/far/views/g1/poin%00ter', '//w/far/views/g1/pointer', '/./w/far/views/g1/pointer', '/w/far/history/../views/g1/pointer']) {
    const got = await ask(port, path);
    assert.deepEqual([got.status, got.headers['cache-control'], got.body], [400, 'no-store', '{"refused":"world-route-path"}'], path);
  }
  assert.equal(front.stats.passed, passedBefore, 'none of them was sent on');
  assert.equal(front.stats.passRefused, 12);
  // a plain path written with an encoded letter is the same path
  assert.equal((await ask(port, '/w/far/views/g1/%37')).body, 'part seven of far');
  assert.equal((await ask(port, '/w/far/views/g1/pointer?x=1')).status, 404, 'a query is a miss here, as for any stream path');
  assert.equal((await ask(port, '/w/far/views/g1/pointer', { method: 'POST' })).status, 404, 'only reads pass');

  // the other machine's origin is down: 502 that no one keeps, and the worlds here still answer
  await new Promise((ok) => { second.server.close(ok); second.server.closeAllConnections(); });
  const down = await ask(port, '/w/far/views/g1/pointer');
  assert.deepEqual([down.status, down.headers['cache-control'], JSON.parse(down.body)], [502, 'no-store', { refused: 'machine-unreachable' }]);
  assert.equal(front.stats.passFailed, 1);
  assert.equal((await ask(port, '/w/near/views/g1/pointer')).body, 'pointer of near');
});

test('a machines list that is present and refused fails safe and by name: worlds here are served, a world that names a machine answers 503, never a file on this disk', async (t) => {
  const disk = join(dir, 'disk-refused'), routes = join(dir, 'refused-routes.json'), out = join(dir, 'refused-mcp.json');
  mkdirSync(join(disk, 'w/near/views/g1'), { recursive: true }); writeFileSync(join(disk, 'w/near/views/g1/pointer'), 'pointer of near');
  mkdirSync(join(disk, 'w/far/views/g1'), { recursive: true }); writeFileSync(join(disk, 'w/far/views/g1/pointer'), 'a stale copy on machine 1');
  mkdirSync(join(disk, 'w/far/history'), { recursive: true }); writeFileSync(join(disk, 'w/far/history/live'), 'a stale history on machine 1');
  const gateway = createServer((req, res) => res.writeHead(200, { 'content-type': 'text/plain' }).end('kinds of near')), gatewayPort = await listen(gateway, '127.0.0.1');
  writeFileSync(routes, JSON.stringify({ schema: 'souls/world-routes/1', worlds: {
    far: { gateway: 'http://10.0.0.2:7501', stream: '/s/w/far/views/g1/', history: '/s/w/far/history/', canonical: true, machine: 'm2' },
    near: { gateway: `http://127.0.0.1:${gatewayPort}`, stream: '/s/w/near/views/g1/', canonical: true } } }));
  const good = list({ m1: { address: '10.0.0.1', memory_bytes: GB, accepts: false }, m2: { address: '10.0.0.2', memory_bytes: GB, accepts: true } });
  process.env.SOULS_MACHINE = 'm1';
  t.after(() => { shut(gateway); delete process.env.SOULS_MACHINE; });
  const cases = [['not JSON', (file) => writeList(file, '{')], ['writable by its group or by others', (file) => writeList(file, good, 0o664)],
    ['this machine (SOULS_MACHINE) is not in the list', (file) => writeList(file, list({ m2: good.machines.m2 }))]];
  for (const [why, write] of cases) {
    const machines = join(dir, `refused-${cases.findIndex((c) => c[0] === why)}.json`);
    write(machines);
    const said = [], error = console.error;
    console.error = (line) => said.push(String(line));
    let front, relay;
    try { front = createOrigin(disk, { worldRoutes: routes, machines }); relay = createAgents(routes, machines); } finally { console.error = error; }
    const port = await listen(front.server, '127.0.0.1'), relayPort = await listen(relay.server, '127.0.0.1');
    try {
      // named: in the log, once for each program, and on each gauge
      assert.equal(said.length, 2, why);
      for (const line of said) assert.ok(line.includes('machines-unconfigured') && line.includes(why), line);
      assert.deepEqual([front.stats.machines, relay.stats.machines], ['unconfigured', 'unconfigured']);
      // the world that names a machine: 503 by name, kept by no one, and never this disk's file at its path
      for (const path of ['/w/far/views/g1/pointer', '/w/far/history/live']) {
        const far = await ask(port, path);
        assert.deepEqual([far.status, far.headers['cache-control'], far.body], [503, 'no-store', '{"refused":"machines-unconfigured"}'], `${why}: ${path}`);
      }
      for (const [at, path] of [[port, '/w/far/v1/bootstrap'], [relayPort, '/w/far/v2/kinds']]) {
        const far = await ask(at, path);
        assert.deepEqual([far.status, far.body], [503, '{"refused":"machines-unconfigured"}'], `${why}: ${path}`);
      }
      // the worlds on this machine: served as with no list
      assert.equal((await ask(port, '/w/near/views/g1/pointer')).body, 'pointer of near');
      assert.equal(JSON.parse((await ask(port, '/w/near/v1/bootstrap')).body).world, 'near');
      assert.equal((await ask(relayPort, '/w/near/v2/kinds')).body, 'kinds of near');
      assert.equal(front.stats.passRefused, 2); assert.equal(front.stats.passed, 0);
    } finally { shut(front.server, relay.server); }
    // the connector's worlds: the script names the list, writes the worlds here and ends 0, so the connector starts
    const wrote = spawnSync(process.execPath, [fileURLToPath(new URL('../ops/proxy/mcp-worlds.mjs', import.meta.url)), routes, out], { encoding: 'utf8', env: { ...process.env, SOULS_MACHINES: machines } });
    assert.equal(wrote.status, 0, wrote.stderr);
    assert.ok(wrote.stderr.includes('mcp-worlds: machines-unconfigured') && wrote.stderr.includes(why), wrote.stderr);
    assert.deepEqual(JSON.parse(readFileSync(out, 'utf8')), { near: `ws://127.0.0.1:${gatewayPort}/v2/ws` });
  }
  // a good list: nothing is said, and the gauge says listed; no list: none
  const machines = join(dir, 'refused-good.json'), said = [], error = console.error;
  writeList(machines, good);
  console.error = (line) => said.push(String(line));
  try {
    assert.equal(createOrigin(disk, { worldRoutes: routes, machines }).stats.machines, 'listed');
    assert.equal(createAgents(routes, join(dir, 'none.json')).stats.machines, 'none');
  } finally { console.error = error; }
  assert.deepEqual(said, []);
});

test('with no machines list the origin passes nothing: a path is this machine\'s file or a miss', async (t) => {
  const disk = join(dir, 'disk-alone');
  mkdirSync(join(disk, 'w/near/views/g1'), { recursive: true }); writeFileSync(join(disk, 'w/near/views/g1/pointer'), 'pointer of near');
  const routes = join(dir, 'alone-routes.json');
  writeFileSync(routes, JSON.stringify({ schema: 'souls/world-routes/1', worlds: { near: { gateway: 'http://127.0.0.1:1', stream: '/s/w/near/views/g1/', canonical: true } } }));
  const alone = createOrigin(disk, { worldRoutes: routes, machines: join(dir, 'none.json') }), port = await listen(alone.server, '127.0.0.1');
  t.after(() => shut(alone.server));
  assert.equal((await ask(port, '/w/near/views/g1/pointer')).body, 'pointer of near');
  assert.equal((await ask(port, '/w/far/views/g1/pointer')).status, 404);
  assert.equal(alone.stats.passed, 0);
});
