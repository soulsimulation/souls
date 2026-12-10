// souls-host (#6538): each verb's good case on a temporary folder, through the HTTP server, and its refusals: a wrong
// key, no key, an unknown verb, a made-up world, a well-formed world with no folder, a body over the bound and a source
// that is not listed, each refused by name with nothing written.
//   node --test v2/tools/ops/host-agent/host.test.mjs
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { connect, createServer } from 'node:net';
import { execFileSync } from 'node:child_process';
import { chmod, mkdir, mkdtemp, readdir, readFile, rm, utimes, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { privateAddress, server, sliceNumbers, verbs } from './host.mjs';

const KEY = 'c'.repeat(64), WORLD = `${'1'.repeat(32)}-${'e'.repeat(32)}-0`, LINEAGE = '1'.repeat(32);
const NOW = 1_800_000_000_000;

async function fixture(options = {}) {
  const scratch = resolve('.local'); await mkdir(scratch, { recursive: true });
  const dir = await mkdtemp(join(scratch, 'host-'));
  const config = { format: 'souls/placement/1', build: `1220${'3'.repeat(64)}`, worldsRoot: join(dir, 'worlds'), templates: join(dir, 'templates'),
    library: join(dir, 'library'), placement: join(dir, 'placement'), backup: join(dir, 'backup'), worldRoutes: join(dir, 'routes/worlds.json'),
    routesOut: join(dir, 'slugs'), portFirst: 7500, portLast: 7502, directory: 'http://localhost:7310', originUpstream: 'http://localhost:7320' };
  await mkdir(join(config.placement, 'status'), { recursive: true });
  await mkdir(join(config.worldsRoot, 'worlds', WORLD), { recursive: true });
  const placed = [], logs = [], f = {};
  const agent = verbs(config, { now: () => NOW, log: line => logs.push(line),
    archive: async (c, request) => { await f.gate; placed.push(['archive', request]); return request.startsWith('f'); },
    place: async (c, request) => { placed.push(['place', request]); },
    facts: async () => 'machine-facts/1 cores=8 mem_gb=31.3\n', slice: join(dir, 'slice'), ...options });
  // A caller's address comes from a header only in this test, so one loopback server can stand for any source.
  const http = server(agent, { key: KEY, directory: '10.0.0.1', source: req => req.headers['x-test-source'] ?? req.socket.remoteAddress, log: line => logs.push(line), sendMs: 500 }); // scrub-guard: allow (made-up private address)
  await new Promise(yes => http.listen(0, '127.0.0.1', yes));
  const url = `http://127.0.0.1:${http.address().port}`;
  const call = async (verb, body = {}, { key = KEY, from, raw } = {}) => {
    const headers = { 'content-type': 'application/json', ...(key ? { authorization: `Bearer ${key}` } : {}), ...(from ? { 'x-test-source': from } : {}) };
    const res = await fetch(`${url}/v1/${verb}`, { method: 'POST', headers, body: raw ?? JSON.stringify(body) });
    return { status: res.status, body: await res.json() };
  };
  const close = async () => { http.close(); await rm(dir, { recursive: true, force: true }); };
  // One raw exchange: the bytes sent, the server's whole answer (it ends the connection).
  const raw = (bytes, wait) => new Promise((yes, no) => {
    const socket = connect(http.address().port, '127.0.0.1'), got = [], started = Date.now();
    socket.on('data', d => got.push(d)).on('error', no).on('close', () => yes({ text: Buffer.concat(got).toString('utf8'), ms: Date.now() - started }));
    socket.write(bytes); if (!wait) socket.end();
  });
  return Object.assign(f, { dir, config, agent, call, raw, placed, logs, close, folder: join(config.worldsRoot, 'worlds', WORLD) });
}

test('A1 request: a placement or an archive request is run, once at a time, and a repeat while waiting is the same one', async () => {
  const f = await fixture();
  try {
    const one = 'a'.repeat(64), archived = 'f'.repeat(64);
    let open; f.gate = new Promise(yes => { open = yes; });
    assert.deepEqual(await f.call('request', { request: one }), { status: 202, body: { request: one, accepted: true } });
    await f.call('request', { request: one });
    await f.call('request', { request: archived });
    open(); await f.agent.idle();
    assert.deepEqual(f.placed, [['archive', one], ['place', one], ['archive', archived]]);
  } finally { await f.close(); }
});

test('#7507 request: a request whose step throws is answered with that step\'s name on the next ask, until a run succeeds', async () => {
  const fails = [Error('archive-stop-pending'), Error('placement-command-failed: systemctl stop worldd@x | a private tail'),
    Object.assign(Error('ENOENT: no such file or directory, open \'/a/private/path\''), { code: 'ENOENT' }), null];
  const f = await fixture({ archive: async () => { const error = fails.shift(); if (error) throw error; return true; } });
  try {
    const one = 'a'.repeat(64), ask = async () => { const { body } = await f.call('request', { request: one }); await f.agent.idle(); return body; };
    assert.deepEqual(await ask(), { request: one, accepted: true }, 'the first ask has no run behind it yet');
    assert.deepEqual(await ask(), { request: one, accepted: true, last_refused: 'archive-stop-pending' }, 'the step that stopped the first run');
    assert.deepEqual(await ask(), { request: one, accepted: true, last_refused: 'placement-command-failed' }, 'a name, never a command\'s output');
    assert.deepEqual(await ask(), { request: one, accepted: true, last_refused: 'request-failed-enoent' }, 'a code, never a path');
    assert.deepEqual(await ask(), { request: one, accepted: true }, 'the run that succeeded cleared it');
    assert.deepEqual((await f.call('request', { request: 'b'.repeat(64) })).body, { request: 'b'.repeat(64), accepted: true }, 'another request has its own');
  } finally { await f.close(); }
});

test('A1 status: by name and lineage, as directoryd reads it: placed, still placing, or none', async () => {
  const f = await fixture();
  try {
    const status = join(f.config.placement, 'status');
    assert.deepEqual((await f.call('status', { name: 'new-world', lineage: LINEAGE })).body, { state: 'none' });
    const phase = { request: 'a'.repeat(64), name: 'new-world', lineage: LINEAGE, creator: `${'2'.repeat(32)}:0`, instance: WORLD, port: 7500, ready: false };
    await writeFile(join(status, phase.request), JSON.stringify(phase));
    await utimes(join(status, phase.request), NOW / 1000 - 60, NOW / 1000 - 60);
    assert.deepEqual((await f.call('status', { name: 'new-world', lineage: LINEAGE })).body, { state: 'unknown', why: 'placing' });
    await utimes(join(status, phase.request), NOW / 1000 - 3600, NOW / 1000 - 3600);
    assert.deepEqual((await f.call('status', { name: 'new-world', lineage: LINEAGE })).body, { state: 'none' });
    await writeFile(join(status, phase.request), JSON.stringify({ ...phase, ready: true }));
    assert.deepEqual((await f.call('status', { name: 'new-world', lineage: LINEAGE })).body,
      { state: 'placed', request: phase.request, instance: WORLD, creator: phase.creator, port: 7500, route: null });
    // #6540: with its own route here, the paths the front's route on another machine names.
    const own = { stream: `/s/w/${WORLD}/views/v1/`, history: `/s/w/${WORLD}/history/` };
    await mkdir(join(f.dir, 'routes'), { recursive: true });
    await writeFile(f.config.worldRoutes, JSON.stringify({ schema: 'souls/world-routes/1', worlds: { 'new-world': { canonical: true, gateway: 'http://127.0.0.1:7500', ...own } } }));
    assert.deepEqual((await f.call('status', { name: 'new-world', lineage: LINEAGE })).body.route, own);
    assert.deepEqual((await f.call('status', { name: 'other', lineage: LINEAGE })).body, { state: 'none' });
    // A status that cannot be parsed makes it not known, as directoryd's `placed` says.
    await writeFile(join(status, 'b'.repeat(64)), 'null');
    assert.deepEqual((await f.call('status', { name: 'other', lineage: LINEAGE })).body, { state: 'unknown', why: 'unreadable' });
  } finally { await f.close(); }
});

test('#6540 route: the front\'s route of a world on another listed machine, its gateway at that machine\'s listed address', async () => {
  const machine = (address) => ({ address, origin: `http://${address}:7320`, memory_bytes: 1, accepts: true });
  const list = { here: 'm1', machines: { m1: machine('10.0.0.1'), m2: machine('10.0.0.2') } }; // scrub-guard: allow (made-up private addresses)
  const f = await fixture({ machines: () => list });
  try {
    const route = { name: 'far-world', machine: 'm2', port: 7501, stream: `/s/w/${WORLD}/views/v1/`, history: `/s/w/${WORLD}/history/` };
    assert.deepEqual(await f.call('route', route), { status: 200, body: { name: 'far-world', machine: 'm2', written: true } });
    const routes = JSON.parse(await readFile(f.config.worldRoutes, 'utf8'));
    assert.deepEqual(routes.worlds['far-world'], { canonical: true, machine: 'm2', gateway: 'http://10.0.0.2:7501', stream: route.stream, history: route.history }); // scrub-guard: allow (made-up private address)
    for (const [bad, why] of [[{ machine: 'm9' }, 'host-machine-unlisted'], [{ machine: 'm1' }, 'host-machine-unlisted'], [{ port: 0 }, 'host-body-invalid'],
      [{ stream: '/s/w/../x/' }, 'host-body-invalid'], [{ gateway: 'http://evil' , port: 'x' }, 'host-body-invalid']]) {
      assert.equal((await f.call('route', { ...route, name: 'other-world', ...bad })).body.refused, why, JSON.stringify(bad));
    }
    assert.equal(JSON.parse(await readFile(f.config.worldRoutes, 'utf8')).worlds['other-world'], undefined, 'a refused route writes nothing');
  } finally { await f.close(); }
});

test('A1 tokens: both files whole, renamed into place, no temporary left', async () => {
  const f = await fixture();
  try {
    await writeFile(join(f.folder, 'tokens'), 'the old line\n');
    const tokens = `# World-bound pairing authority\n${`soul-${'0'.repeat(32)}-1 ${'ab'.repeat(32)}\n`.repeat(5000)}`;
    const res = await f.call('tokens', { world: WORLD, tokens, souls: 'retired soul-x\n' });
    assert.deepEqual(res, { status: 200, body: { world: WORLD, written: ['tokens', 'tokens.souls'] } });
    assert.equal(await readFile(join(f.folder, 'tokens'), 'utf8'), tokens);
    assert.equal(await readFile(join(f.folder, 'tokens.souls'), 'utf8'), 'retired soul-x\n');
    assert.deepEqual((await f.call('tokens', { world: WORLD, tokens: 'one\n' })).body.written, ['tokens']);
    assert.deepEqual((await readdir(f.folder)).sort(), ['tokens', 'tokens.souls']);
  } finally { await f.close(); }
});

test('A1 presence: the one line of the gateway control socket, and its answer passed back', async () => {
  const f = await fixture({ ask: undefined });
  const lines = [];
  // A gateway's control socket: one line in, one word out. Its path is made short from the folder, as the child does.
  const gateway = createServer(socket => {
    let line = ''; socket.on('data', c => { line += c; });
    socket.on('end', () => { lines.push(line); socket.end(line === `presence/1 soul-${'0'.repeat(32)}-1\n` ? 'connected\n' : 'disconnected\n'); });
  });
  const back = process.cwd();
  try {
    process.chdir(f.folder);
    await new Promise(yes => gateway.listen('ctl.sock', yes));
    await chmod('ctl.sock', 0o600);
    process.chdir(back);
    assert.deepEqual((await f.call('presence', { world: WORLD, grant: `soul-${'0'.repeat(32)}-1` })).body, { world: WORLD, presence: 'connected' });
    assert.deepEqual((await f.call('presence', { world: WORLD, grant: `soul-${'9'.repeat(32)}-1` })).body, { world: WORLD, presence: 'disconnected' });
    assert.deepEqual(lines, [`presence/1 soul-${'0'.repeat(32)}-1\n`, `presence/1 soul-${'9'.repeat(32)}-1\n`]);
    gateway.close();
    assert.deepEqual((await f.call('presence', { world: WORLD, grant: `soul-${'0'.repeat(32)}-1` })).body.presence, 'unavailable');
    assert.equal((await f.call('presence', { world: WORLD, grant: 'operator x' })).body.refused, 'host-body-invalid');
  } finally { process.chdir(back); gateway.close(); await f.close(); }
});

test('A1 souls: what health.json counts, with its age; none when there is no file', async () => {
  const f = await fixture();
  try {
    assert.deepEqual((await f.call('souls', { world: WORLD })).body, { world: WORLD, souls: null, activities: null, at_unix_ms: null, age_ms: null });
    await writeFile(join(f.folder, 'health.json'), JSON.stringify({ at_unix_ms: NOW - 4000, souls: 3, activities: 1, ticks: { count: 9 } }));
    assert.deepEqual((await f.call('souls', { world: WORLD })).body, { world: WORLD, souls: 3, activities: 1, at_unix_ms: NOW - 4000, age_ms: 4000 });
    // A FIFO in the file's place is never opened (it would hold the read).
    await rm(join(f.folder, 'health.json')); execFileSync('mkfifo', [join(f.folder, 'health.json')]);
    assert.equal((await f.call('souls', { world: WORLD })).body.souls, null);
  } finally { await f.close(); }
});

test('A1 facts: the facts line and the slice\'s four numbers, as directoryd\'s fit reads them', async () => {
  const f = await fixture();
  try {
    assert.deepEqual((await f.call('facts')).body, { facts: 'machine-facts/1 cores=8 mem_gb=31.3', slice: null });
    const slice = join(f.dir, 'slice'); await mkdir(slice);
    await writeFile(join(slice, 'memory.stat'), 'file 9\nanon 1048576\n');
    await writeFile(join(slice, 'memory.max'), 'max\n');
    await writeFile(join(slice, 'pids.current'), '120\n');
    await writeFile(join(slice, 'pids.max'), '4096\n');
    assert.deepEqual((await f.call('facts')).body.slice, { anon: 1048576, cap: null, tasks: 120, tasks_max: 4096 });
    await writeFile(join(slice, 'memory.max'), '8589934592\n');
    assert.deepEqual(await sliceNumbers(slice), { anon: 1048576, cap: 8589934592, tasks: 120, tasks_max: 4096 });
  } finally { await f.close(); }
});

test('A2 refusals by name, and nothing written: key, verb, world, size, source', async () => {
  const f = await fixture();
  try {
    const good = { world: WORLD, tokens: 'x\n' };
    const cases = [
      ['a wrong key', 'tokens', good, { key: 'd'.repeat(64) }, 401, 'host-key-refused'],
      ['no key', 'tokens', good, { key: null }, 401, 'host-key-refused'],
      ['an unknown verb', 'shell', { command: 'id' }, {}, 404, 'host-verb-unknown'],
      ['a made-up world name', 'tokens', { ...good, world: '../../etc' }, {}, 400, 'host-world-invalid'],
      ['a well-formed world with no folder', 'tokens', { ...good, world: `${'2'.repeat(32)}-${'e'.repeat(32)}-0` }, {}, 404, 'host-world-unknown'],
      ['a body over the bound', 'tokens', { ...good, tokens: 'x'.repeat((1 << 20) + 1) }, {}, 413, 'host-body-too-large'],
      ['a body over the bound for another verb', 'souls', { world: WORLD, pad: 'x'.repeat(64 << 10) }, {}, 413, 'host-body-too-large'],
      ['a source that is not listed', 'tokens', good, { from: '10.0.0.9' }, 403, 'host-source-unlisted'],
      ['a request that is not a request', 'request', { request: 'a' }, {}, 400, 'host-request-invalid'],
      ['a body that is not JSON', 'tokens', null, { raw: '{' }, 400, 'host-body-invalid'],
    ];
    for (const [what, verb, body, options, status, name] of cases) {
      assert.deepEqual(await f.call(verb, body, options), { status, body: { refused: name } }, what);
    }
    assert.deepEqual(await readdir(f.folder), [], 'nothing written');
    assert.deepEqual(f.placed, [], 'nothing placed');
    // the directory's listed address is let in
    assert.equal((await f.call('tokens', good, { from: '10.0.0.1' })).status, 200);
    const log = f.logs.join('\n');
    assert.ok(!log.includes(KEY) && !log.includes('d'.repeat(64)) && !log.includes('xxxx'), 'no key and no body in the log');
    assert.match(log, /host: refused host-source-unlisted \(tokens from 10\.0\.0\.9\)/);
  } finally { await f.close(); }
});

test('it listens only on a private address, and needs a key of the right form', () => {
  for (const a of ['127.0.0.1', '10.1.2.3', '172.16.0.1', '192.168.1.2', '100.64.0.1']) assert.ok(privateAddress(a), a); // scrub-guard: allow (made-up private-range fixtures)
  for (const a of ['198.51.100.7', '172.32.0.1', '100.128.0.1', '0.0.0.0']) assert.ok(!privateAddress(a), a); // scrub-guard: allow (documentation-range fixtures)
  assert.throws(() => server({}, { key: 'short' }), /host-key-invalid/);
});

test('a malformed request line is refused and the agent keeps answering; a stalled body ends at the time to send', async () => {
  const f = await fixture();
  try {
    assert.match((await f.raw('POST //[ HTTP/1.1\r\nHost: x\r\nContent-Length: 0\r\n\r\n')).text, /^HTTP\/1\.1 (400|401|404) /);
    assert.equal((await f.call('facts')).status, 200, 'still answering');
    // Headers and part of a body, then nothing: the server ends it after the time to send (500 ms here), not 30 s.
    const stalled = await f.raw(`POST /v1/souls HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer ${KEY}\r\nContent-Length: 100\r\n\r\n{"wor`, true);
    assert.match(stalled.text, /^HTTP\/1\.1 408 /);
    assert.ok(stalled.ms < 2500, `ended after ${stalled.ms} ms`);
  } finally { await f.close(); }
});
