#!/usr/bin/env node
// The front door while only some worlds have moved (soul-game-moved.caddy, moved-install.sh), proven on this machine.
// A scratch Caddy in the production layout (a Caddyfile importing the blobs snippet and sites/*.caddy) starts with a
// soul.game file shaped as the live one: /s/* to the viewers' origin, everything else to today's launcher. In front of:
//   - two new-engine worlds, `eden` and `hamlet`: N2's test world (`testworld`), each with its own `worldd seed` and
//     `serve` and its own `gatewayd` (with its own receipts folder), one `directoryd` with test sign-in, and the
//     viewers' origin (v2/tools/origin) on a routes file naming both gateways, as production's worlds.json does;
//   - today's launcher, a stand-in: it answers every request with its own name, and serves a moved world's client
//     files and /v1/config from the pinned release's served set (v2/client/pin.mjs `served`) as the real launcher does.
// Then: (0) a fresh `node eden.mjs pair <front>/w/eden/` fails `pair-world-routing` (production's fault at 07:15),
// and the file #4520 installed answers /w/eden/v2/ws 404 from Eden's gatewayd (production's fault at 08:34);
// (1) moved-install.sh refuses a line that names another world's gateway port; (2) moved-install.sh install, run as
// written with this machine's paths, swaps in the new file; (3) for each world, a fresh `eden.mjs pair` is approved
// through the front door, its /w/<slug>/v2/ws opens (101) and `act life:join` gets its receipt from THAT world's
// gatewayd, never the other's; (4) an old world's page, its pairing, its bootstrap and its v2 paths, and Eden's own
// page and client config, still reach today's launcher; (5) moved-install.sh undo puts the live file back.
// #6198: the chat-app connector runs beside them (mcp-worlds.mjs on the routes file, the pinned client's mcp/server.mjs); the
// install checks it, its card, discovery, registration and sign-in paths come from it through the front door, and each
// paired Soul answers eden_find through it from its own world's gatewayd.
// (6) frontdoor-install.sh, the one command, on the live-shaped file again, the repository's file as it is (no world
// named in it, its lines made from the routes table), through each of its endings: not root; the connector down; Caddy's
// global options without the CDN's trusted_proxies; a file whose /v2/kinds check fails after the write (put back); OK,
// after which each world's /v2/kinds is gatewayd's, /, a world's page and /pair refuse framing by another site and /ops
// keeps its own DENY; a second run `unchanged`, with no reload; a third world added to the routes table, reached through
// the front door after the next install with no file edited; and `undo`, which puts back the file the last install replaced.
// (7) #6558: a release's front door (release.sh front-door plan, and its move's last step, front-door move) on the
// live-shaped file, from a proxy.tar staged by hash: the plan names the families the live file lacks and prints no line
// of either file; a move with front_door=compare changes nothing and gives the one root command; with install the new
// routes are live; a second move reloads nothing; a release whose file fails its check is put back with the warning.
//   node v2/tools/ops/proxy/moved-standin.mjs     (BRAIN_MODE=fake is set for every process; nothing leaves loopback)
// Needs caddy on the path, and directoryd, gatewayd, worldd and testworld (v2/target/debug, or DIRECTORYD=... and so
// on) and replica's wasm-bindgen package (v2/target/wasm-load/pkg, or SOULS_REPLICA_PKG). Exit 0 when all of it holds.
import { execFile, execFileSync, spawn } from 'node:child_process';
import { createHash, randomBytes } from 'node:crypto';
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { connect as netConnect, createServer as netServer } from 'node:net';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createOrigin } from '../../origin/origin.mjs';
import { served as fetchServed } from '../../../client/pin.mjs';
import { answer } from '../../../client/served/serve.mjs';
import { pinnedClient } from '../../../client/test/compat/pinned/source.mjs';

const here = dirname(fileURLToPath(import.meta.url)), v2 = resolve(here, '../../..'), repo = resolve(v2, '..');
// #7361: the connector, its pairing and the daemon's requests are the pinned client release's (v2/client/release.json),
// as souls-mcp.service runs it, never the old copy of the client
const pinned = await pinnedClient();
const { request } = await pinned.module('daemon/client.mjs');
const { runtimeOf } = await pinned.module('home/home.mjs');
const bin = (n) => process.env[n.toUpperCase()] ?? join(v2, 'target/debug', n);
const PKG = process.env.SOULS_REPLICA_PKG ?? join(v2, 'target/wasm-load/pkg');
for (const f of [bin('directoryd'), bin('gatewayd'), bin('worldd'), bin('testworld'), join(PKG, 'replica.js')]) if (!existsSync(f)) throw Error(`missing ${f}`);
// the OS temp folder: worldd's sockets need a short path
const dir = realpathSync(mkdtempSync(join(tmpdir(), 'souls-moved-')));
const procs = [], log = (s) => console.log(`standin: ${s}`);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const freePort = () => new Promise((ok) => { const s = netServer().listen(0, '127.0.0.1', () => { const { port } = s.address(); s.close(() => ok(port)); }); });
const failures = [];
const check = (ok, what) => { console.log(`${ok ? 'PASS' : 'FAIL'} ${what}`); if (!ok) failures.push(what); };
async function waitFor(what, f, ms = 30_000) {
  for (const until = Date.now() + ms; ;) { const v = await f(); if (v) return v; if (Date.now() > until) throw Error(`timed out: ${what}`); await sleep(50); }
}
function run(path, args, ready, opts = {}) {
  const p = spawn(path, args, { stdio: ['ignore', 'pipe', 'pipe'], ...opts, env: { PATH: process.env.PATH, BRAIN_MODE: 'fake', ...opts.env } });
  procs.push(p);
  let out = '';
  const done = new Promise((ok, fail) => {
    let up = false;
    const take = (d) => { out += d; const m = !up && ready?.exec(out); if (m) { up = true; ok({ p, m }); } };
    p.stdout.on('data', take); p.stderr.on('data', take);
    p.on('exit', (c) => (up ? stopping || log(`${path} ended (${c}): ${out.slice(-600)}`) : ready ? fail(Error(`${path} ended (${c}) before it was ready: ${out.slice(-1500)}`)) : ok({ code: c, out })));
  });
  done.text = () => out;
  return done;
}
let stopping = false;
const stopAll = () => { stopping = true; for (const p of procs) try { p.kill('SIGKILL'); } catch { /* gone */ } if (!process.env.KEEP) rmSync(dir, { recursive: true, force: true }); };
process.on('exit', stopAll);

// ---- two new-engine worlds, `eden` and `hamlet`, each with its own gatewayd ----------------------------------------
const made = await run(bin('testworld'), ['--seed', '1', '--things', '0', '--out', dir]);
if (made.code !== 0) throw Error(made.out);
const front = await freePort(), tls = await freePort(), admin = await freePort();
const FRONT = `http://127.0.0.1:${front}`;
// One directory for both, as production has. Production's directory keeps a tokens file per world (its world-authority
// map, which needs the world store); this one keeps one, in Eden's folder, and hamlet's gatewayd reads it through a
// link, so a token alone would open either world. Which world a join reached is told by each gateway's receipts.
const W = {};
async function startWorld(slug) {
  const world = join(dir, slug);
  const seeded = await run(bin('worldd'), ['seed', '--facts', join(dir, 'testworld-s1-t0.facts.json'), '--dir', world, '--souls', '0', '--at', '0,0']);
  if (seeded.code !== 0) throw Error(seeded.out);
  await run(bin('worldd'), ['serve', '--dir', world], /listening /);
  const tokens = join(world, 'tokens');
  if (slug !== 'eden') { rmSync(tokens, { force: true }); symlinkSync(join(dir, 'eden', 'tokens'), tokens); }
  const port = await freePort(), receipts = join(dir, `${slug}-receipts`);
  await run(bin('gatewayd'), ['--listen', `127.0.0.1:${port}`, '--world', join(world, 'gateway.sock'), '--tokens', tokens,
    '--build', `1220${'ab'.repeat(32)}`, '--receipts', receipts], /listening (\S+)\n/);
  const count = () => { try { return readdirSync(receipts).flatMap((f) => readFileSync(join(receipts, f), 'utf8').trim().split('\n')).filter(Boolean).length; } catch { return 0; } };
  W[slug] = { port, count };
}
for (const slug of ['eden', 'hamlet']) await startWorld(slug);
const { m } = await run(bin('directoryd'), ['--listen', '127.0.0.1:0', '--public-url', FRONT, '--store', join(dir, 'accounts.sqlite'),
  '--test-sign-in', '--pairing', join(dir, 'pairing.sqlite'), '--gateway-tokens', join(dir, 'eden', 'tokens')], /listening on (\S+)\n/);
const directory = m[1];
const routes = join(dir, 'worlds.json');
writeFileSync(routes, JSON.stringify({ schema: 'souls/world-routes/1', worlds: Object.fromEntries(Object.entries(W).map(([slug, w]) => [slug, { gateway: `http://127.0.0.1:${w.port}`, stream: `/s/${slug}/`, canonical: slug === 'eden' }])) }));
const streams = join(dir, 'streams');
mkdirSync(join(streams, 'eden'), { recursive: true });
writeFileSync(join(streams, 'eden', 'marker.txt'), 'the viewers origin\n');
const listen = (server) => new Promise((ok) => server.listen(0, '127.0.0.1', () => ok(server.address().port)));
const originPort = await listen(createOrigin(streams, { worldRoutes: routes }).server);
// The chat-app connector (#6198) as souls-mcp.service runs it: its worlds from the placement's record (mcp-worlds.mjs),
// the pinned client release's mcp/server.mjs (#7361), the site's origin
const mcpWorlds = join(dir, 'mcp-worlds.json'), mcpPort = await freePort();
execFileSync(process.execPath, [join(here, 'mcp-worlds.mjs'), routes, mcpWorlds]);
check(JSON.stringify(JSON.parse(readFileSync(mcpWorlds, 'utf8'))) === JSON.stringify({ eden: `ws://127.0.0.1:${W.eden.port}/v2/ws`, hamlet: `ws://127.0.0.1:${W.hamlet.port}/v2/ws` }),
  'mcp-worlds.mjs gives the connector each world\'s own gatewayd from the placement\'s record');
await run(process.execPath, [join(pinned.src, 'mcp/server.mjs'), '--listen', `127.0.0.1:${mcpPort}`, '--worlds', mcpWorlds, '--root', join(dir, 'mcp'),
  '--pkg', PKG, '--origin', FRONT, '--version', '0.0.0'], /listening /);

// ---- today's launcher, a stand-in --------------------------------------------------------------------------------
const client = join(dir, 'client');
await fetchServed({ out: client });
const launcherPort = await listen(createServer((req, res) => {
  const path = new URL(req.url, 'http://x').pathname;
  const a = req.method === 'GET' && /^\/w\/(eden|hamlet)\//.test(path) ? answer(client, path) : null;   // as cutover.mjs answers a moved world's client
  if (a) { res.writeHead(a.status, { 'content-type': a.type, 'content-length': a.body.length, 'x-stand-in': 'old-launcher' }); res.end(a.body); return; }
  if (/^\/w\/(eden|hamlet)\/v2\/kinds$/.test(path)) {   // as cutover.mjs answers a moved world's path it does not serve (0.157)
    res.writeHead(404, { 'content-type': 'application/json', 'x-stand-in': 'old-launcher' }).end(JSON.stringify({ ok: false, code: 'world.new-engine', message: 'This world uses the new engine.' }));
    return;
  }
  if (path === '/ops') {   // the owner's page refuses all framing itself, as the real launcher's does (launcher.mjs)
    res.writeHead(200, { 'content-type': 'text/html; charset=utf-8', 'x-frame-options': 'DENY', 'content-security-policy': "default-src 'none'; frame-ancestors 'none'", 'x-stand-in': 'old-launcher' }).end('<!doctype html><title>ops</title>');
    return;
  }
  const pageOf = /^\/w\/(eden|hamlet)\/$/.exec(path)?.[1];
  if (pageOf) {   // the page with its inline config, as the real launcher writes a moved world's page (page-meta.mjs)
    const config = { worldKey: pageOf, worldId: `${pageOf}-world`, worldPath: `/w/${pageOf}`, v2Stream: `/s/${pageOf}/` };
    res.writeHead(200, { 'content-type': 'text/html; charset=utf-8', 'x-stand-in': 'old-launcher' }).end(`<!doctype html><head><script>window.__simConfig=${JSON.stringify(config)}</script></head><body></body>`);
    return;
  }
  res.writeHead(path === '/' || path.endsWith('/') ? 200 : 404, { 'content-type': 'application/json', 'x-stand-in': 'old-launcher' }).end(JSON.stringify({ standIn: 'old-launcher', path }));
}));
log(`directory ${directory}, eden's gatewayd ${W.eden.port}, hamlet's ${W.hamlet.port}, origin ${originPort}, connector ${mcpPort}; old launcher ${launcherPort}; front door ${FRONT}`);

// ---- the scratch Caddy, in the live layout ---------------------------------------------------------------------------
const etc = join(dir, 'caddy'), web = join(dir, 'web');
mkdirSync(join(etc, 'sites'), { recursive: true }); mkdirSync(web);
writeFileSync(join(web, 'pair.html'), '<!doctype html><title>pairing card</title>');
copyFileSync(join(repo, 'tools/world-launcher/deploy/blobs/sim-blobs.snippet'), join(etc, 'sim-blobs.snippet'));
writeFileSync(join(etc, 'Caddyfile'), `{\n\tadmin 127.0.0.1:${admin}\n\tauto_https disable_redirects\n\tlocal_certs\n\tskip_install_trust\n\tstorage file_system ${join(etc, 'data')}\n}\nimport ${join(etc, 'sim-blobs.snippet')}\nimport sites/*.caddy\n`);
// The live 0.131 F0 soul.game file's shape (production's addresses swapped for this machine's)
const live = `http://127.0.0.1:${front}, https://localhost:${tls} {
  encode zstd gzip
  header {
    Strict-Transport-Security "max-age=31536000"
    -Server
  }
  import blobs
  handle_path /s/* {
    header X-Souls-System v2
    reverse_proxy localhost:${originPort}
  }
  handle {
    reverse_proxy 127.0.0.1:${launcherPort} {
      trusted_proxies private_ranges
    }
  }
}
`;
writeFileSync(join(etc, 'sites/soul-game.caddy'), live);
const caddyEnv = { HOME: dir, XDG_DATA_HOME: join(etc, 'data'), XDG_CONFIG_HOME: join(etc, 'config') };
await run('caddy', ['run', '--config', join(etc, 'Caddyfile'), '--adapter', 'caddyfile'], /serving initial configuration/, { cwd: etc, env: caddyEnv });
log('scratch Caddy up with the live-shaped file');
const reload = `caddy reload --config ${join(etc, 'Caddyfile')} --adapter caddyfile --address 127.0.0.1:${admin}`;
const reloaded = () => new Promise((ok) => execFile('bash', ['-c', reload], { env: { PATH: process.env.PATH, ...caddyEnv } }, ok));

// ---- the checks ------------------------------------------------------------------------------------------------
const get = async (path, init) => { const r = await fetch(FRONT + path, { redirect: 'manual', ...init }); return { status: r.status, sys: r.headers.get('x-souls-system'), old: r.headers.get('x-stand-in') === 'old-launcher', body: await r.text() }; };
/** A WebSocket upgrade of `path` through the front door: the answer's status (101 when a socket opens). */
const upgrade = (path) => new Promise((ok) => {
  const c = netConnect(front, '127.0.0.1', () => c.write(`GET ${path} HTTP/1.1\r\nHost: 127.0.0.1:${front}\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: ${randomBytes(16).toString('base64')}\r\n\r\n`));
  let got = '';
  c.on('data', (d) => { got += d; if (got.includes('\r\n')) { c.destroy(); ok(Number(got.split(' ')[1])); } });
  c.on('error', () => ok(0));
});
const eden = (home, ...args) => cli(join(home, '..', 'eden.mjs'), home, ...args);
const cli = (file, home, ...args) => new Promise((ok) => {
  const p = spawn(process.execPath, [file, ...args], { cwd: dirname(home), env: { PATH: process.env.PATH, SOULS_HOME: home, BRAIN_MODE: 'fake', SOULS_REPLICA_PKG: PKG } });
  let out = '';
  p.stdout.on('data', (d) => { out += d; }); p.stderr.on('data', (d) => { out += d; });
  p.on('exit', () => { const last = out.trim().split('\n').at(-1); try { ok(JSON.parse(last)); } catch { ok({ ok: false, raw: out.slice(-800) }); } });
});
let n = 0;
const freshHome = () => { const f = join(dir, `soul-${++n}`); mkdirSync(f); copyFileSync(join(client, 'eden.mjs'), join(f, 'eden.mjs')); return join(f, '.souls'); };

async function pairFails(when) {
  const r = await eden(freshHome(), 'pair', `${FRONT}/w/eden/`);
  check(r.ok === false && r.code === 'pair-world-routing', `${when}: a fresh \`eden.mjs pair ${FRONT}/w/eden/\` fails pair-world-routing (${r.code ?? JSON.stringify(r).slice(0, 200)})`);
}
// (0) production's two faults
await pairFails('live-shaped file');
const before410 = await get('/w/eden/mcp', { method: 'POST' });
check(before410.old, `live-shaped file: /w/eden/mcp reaches today's launcher (${before410.status}), where production answered 410`);
const was = execFileSync('git', ['-C', repo, 'show', '15bbffc12:v2/tools/ops/proxy/soul-game-moved.caddy'], { encoding: 'utf8' })
  .replace(/^https:\/\/soul\.game \{/m, `${FRONT} {`).replaceAll('@@TRUSTED_PROXIES@@', 'private_ranges').replaceAll('@@LAUNCHER_PORT@@', String(launcherPort))
  .replaceAll('localhost:7310', directory).replaceAll('localhost:7320', `127.0.0.1:${originPort}`).replaceAll('localhost:7330', `127.0.0.1:${W.eden.port}`)
  .replace('^/w/(eden)/', '^/w/(eden|hamlet)/').replaceAll('/srv/sim-worlds/production/apps/web/dist', web);
writeFileSync(join(etc, 'sites/soul-game.caddy'), was);
await reloaded();
check(await upgrade('/w/eden/v2/ws') === 404, '#4520\'s file, its 7330 being Eden\'s gatewayd: /w/eden/v2/ws is 404 (production\'s fault at 08:34)');
writeFileSync(join(etc, 'sites/soul-game.caddy'), live);
await reloaded();

// The repo file with this machine's worlds in its lines: eden canonical (moved-world), hamlet not (moved-gateway); one
// that sends hamlet to Eden's gatewayd; and one that moves hamlet's bootstrap although it is not canonical
const at = (slug) => `127.0.0.1:${W[slug].port}`;
const template = readFileSync(join(here, 'soul-game-moved.caddy'), 'utf8');
check(!/^\s*import moved-(world|gateway) [a-z]/m.test(template) && /^ {2}@@WORLD_LINES@@$/m.test(template), 'the repository\'s file names no world: one @@WORLD_LINES@@ line');
const withLines = (rows) => template.replace(/^ {2}@@WORLD_LINES@@\n/m, rows.map(([kind, s, p]) => `  import moved-${kind} ${s} ${p}\n`).join(''));
writeFileSync(join(dir, 'moved.caddy'), withLines([['world', 'eden', at('eden')], ['gateway', 'hamlet', at('hamlet')]]));
writeFileSync(join(dir, 'crossed.caddy'), withLines([['world', 'eden', at('eden')], ['gateway', 'hamlet', at('eden')]]));
writeFileSync(join(dir, 'kind.caddy'), withLines([['world', 'eden', at('eden')], ['world', 'hamlet', at('hamlet')]]));

// (1), (2) install, as the release owner runs it, with this machine's paths
const env = { PATH: process.env.PATH, ETC: etc, SAVED: join(etc, 'soul-game.caddy.before-moved'), // The script checks the front door over HTTPS, where curl negotiates HTTP/2 as it does against soul.game: the installed
  // site also answers on https://localhost:<tls> (Caddy's own local CA, trusted only by this run's curl)
  SITE: FRONT, SITE_LINE: `${FRONT}, https://localhost:${tls}`, FRONT: `https://localhost:${tls}`, CURL_CA: join(etc, 'data', 'pki', 'authorities', 'local', 'root.crt'), DIRECTORY: directory,
  ORIGIN: `127.0.0.1:${originPort}`, MCP: `127.0.0.1:${mcpPort}`, ROUTES: routes, WEB: web, POSTER: join(repo, 'tools/world-launcher/deploy/caddy'), SRC: join(dir, 'moved.caddy'), ...caddyEnv, RELOAD: reload,
  // the older names (souls-game.caddy) are not served by this scratch Caddy: frontdoor-install.test.mjs proves them
  OLD_NAMES: '' };
// asynchronous: the origin and the launcher stand-in answer from this process while the script runs
const sh = (a, extra = {}) => new Promise((ok) => execFile('bash', [join(here, 'moved-install.sh'), a], { env: { ...env, ...extra } }, (e, out, err) => ok({ code: e ? e.code : 0, out: `${out}${err}` })));
const crossed = await sh('install', { SRC: join(dir, 'crossed.caddy') });
check(crossed.code !== 0 && crossed.out.includes(`hamlet: the line says gatewayd at ${at('eden')}, but ${routes} says 'http://${at('hamlet')}'`)
  && readFileSync(join(etc, 'sites/soul-game.caddy'), 'utf8') === live && !existsSync(env.SAVED), 'a line that sends hamlet to Eden\'s gatewayd is refused, nothing changed');
const kind = await sh('install', { SRC: join(dir, 'kind.caddy') });
check(kind.code !== 0 && kind.out.includes(`hamlet: canonical is false in ${routes}, so its line is 'import moved-gateway hamlet ${at('hamlet')}'`)
  && readFileSync(join(etc, 'sites/soul-game.caddy'), 'utf8') === live, 'a line that moves the bootstrap of a world that is not canonical is refused, nothing changed');
const listed = await sh('lines');
console.log(listed.out.trim());
check(listed.out.includes(`import moved-world eden ${at('eden')}`) && listed.out.includes(`import moved-gateway hamlet ${at('hamlet')}`)
  && listed.out.includes('# hamlet: bootstrap stays on the launcher (not canonical)'), '`moved-install.sh lines` gives eden moved-world and hamlet moved-gateway, saying why');
const installed = await sh('install');
console.log(installed.out.trim());
check(installed.code === 0, 'moved-install.sh install: saved, validated, reloaded, checked');
// The script's own front-door checks went over HTTPS, where curl speaks HTTP/2 to this Caddy as to soul.game
const h2 = await new Promise((ok) => execFile('curl', ['-sI', '--cacert', env.CURL_CA, `${env.FRONT}/`], (e, out) => ok(String(out).split('\n')[0].trim())));
check(h2.startsWith('HTTP/2') && ['eden', 'hamlet'].every((w) => installed.out.includes(`front door /w/${w}/v2/ws: 101`)),
  `the script's socket checks through ${env.FRONT} (${h2}) got 101 for both worlds`);
check(['eden', 'hamlet'].every((w) => installed.out.includes(`front door /w/${w}/ page config: ok`)) && installed.out.includes('front door /w/hamlet/v1/bootstrap (not canonical): 404 today'),
  'after the reload both pages load their own config, and hamlet\'s bootstrap stays on the launcher');
check(existsSync(env.SAVED) && readFileSync(env.SAVED, 'utf8') === live, 'the live file is saved byte for byte');
check(installed.out.includes('the chat-app connector (127.0.0.1:') && installed.out.includes('front door /.well-known/mcp/server.json: 200 v2')
  && installed.out.includes('front door POST /w/eden/mcp (no token): 401 v2'), 'moved-install.sh checked the connector on loopback before, and its card and a world\'s 401 through the front door after');

// The connector's discovery and sign-in paths through the front door (#6198), as a chat app given only the address asks
const card = await get('/.well-known/mcp/server.json');
check(card.status === 200 && card.sys === 'v2' && !card.old && JSON.parse(card.body).name !== undefined, `/.well-known/mcp/server.json: the connector's card (${card.status} ${card.sys})`);
const noToken = await fetch(`${FRONT}/w/eden/mcp`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: '{"jsonrpc":"2.0","id":1,"method":"initialize"}' });
const challenge = noToken.headers.get('www-authenticate') ?? '';
check(noToken.status === 401 && challenge.includes(`resource_metadata="${FRONT}/.well-known/oauth-protected-resource/w/eden/mcp"`), `POST /w/eden/mcp with no token: 401 naming the sign-in's metadata on the site's origin (${challenge})`);
const prm = await get('/.well-known/oauth-protected-resource/w/eden/mcp');
check(prm.status === 200 && prm.sys === 'v2' && JSON.parse(prm.body).resource === `${FRONT}/w/eden/mcp`, `the protected resource's metadata comes from the connector (${prm.status})`);
const asm = await get('/.well-known/oauth-authorization-server/w/eden');
const meta = asm.status === 200 ? JSON.parse(asm.body) : {};
check(asm.sys === 'v2' && meta.registration_endpoint === `${FRONT}/w/eden/oauth/register` && meta.token_endpoint === `${FRONT}/w/eden/oauth/token`, `the authorization server's metadata names the world's /oauth/ paths (${asm.status})`);
for (const p of ['/w/eden/.well-known/oauth-authorization-server', '/.well-known/openid-configuration/w/eden', '/w/eden/.well-known/openid-configuration']) {
  const r = await get(p); check(r.status === 200 && r.sys === 'v2' && !r.old, `${p}: the connector (${r.status})`);
}
const reg = await fetch(`${FRONT}/w/eden/oauth/register`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ client_name: 'stand-in chat app', redirect_uris: ['https://chat.example/callback'] }) });
const app = await reg.json().catch(() => ({}));
check(reg.status === 201 && reg.headers.get('x-souls-system') === 'v2' && typeof app.client_id === 'string', `POST /w/eden/oauth/register: the app is registered (${reg.status})`);
const auth = await get(`/w/eden/oauth/authorize?response_type=code&client_id=${encodeURIComponent(app.client_id)}&redirect_uri=${encodeURIComponent('https://chat.example/callback')}&code_challenge=${'a'.repeat(43)}&code_challenge_method=S256&state=s&resource=${encodeURIComponent(`${FRONT}/w/eden/mcp`)}`, { headers: { accept: 'text/html' } });
check(auth.sys === 'v2' && !auth.old && auth.status < 500, `GET /w/eden/oauth/authorize: the connector's sign-in page (${auth.status})`);
for (const p of ['/w/eden/oauth/token', '/w/eden/oauth/revoke']) {
  const r = await get(p, { method: 'POST', headers: { 'content-type': 'application/x-www-form-urlencoded' }, body: 'grant_type=refresh_token&refresh_token=x' });
  check(r.sys === 'v2' && !r.old && r.status >= 200 && r.status < 500, `POST ${p}: the connector (${r.status})`);
}
const put = readFileSync(join(etc, 'sites/soul-game.caddy'), 'utf8').split('\n').filter((l) => /^\s*#/.test(l));
check(!put.some((l) => l.includes('private_ranges') || l.includes(String(launcherPort))), 'the installed file\'s comments carry no host values');

// (3) for each world: a fresh pair approved through the front door, and a join that reaches that world's own gatewayd
for (const [slug, other] of [['eden', 'hamlet'], ['hamlet', 'eden']]) {
  const home = freshHome();
  let asked;
  if (slug === 'eden') {
    asked = await eden(home, 'pair', `${FRONT}/w/${slug}/`, '--name', 'Standin');
    check(asked.ok !== false && typeof asked.code === 'string', `${slug}: a fresh \`eden.mjs pair ${FRONT}/w/${slug}/\` asks the directory (code ${asked.code}, link ${asked.link})`);
  } else {
    // not canonical: its bootstrap is the launcher's, so the world URL does not pair (by design, until it is canonical);
    // pair.mjs, with the directory and the gateway named, pairs through the front door all the same
    const r = await eden(home, 'pair', `${FRONT}/w/${slug}/`);
    check(r.code === 'pair-world-routing', `${slug}: not canonical, so \`eden.mjs pair ${FRONT}/w/${slug}/\` gets pair-world-routing (${r.code})`);
    const asking = run(process.execPath, [join(pinned.src, 'pair/pair.mjs'), '--directory', FRONT, '--world', slug, '--gateway', `ws://127.0.0.1:${front}/w/${slug}/v2/ws`,
      '--device', 'stand-in', '--label', 'stand-in'], null, { cwd: dirname(home), env: { SOULS_HOME: home } });
    asked = await waitFor('the pairing code', () => asking.text().split('\n').map((l) => { try { return JSON.parse(l); } catch { return null; } }).find((j) => j?.code));
    check(typeof asked.code === 'string', `${slug}: pair.mjs through the front door asks the directory (code ${asked.code})`);
  }
  const show = await get('/pair?code=' + asked.code);
  check(show.status === 200 && show.sys === 'v2' && show.body.includes('pairing card'), `${slug}: the pairing link's card /pair comes from the release's web build (${show.status} ${show.sys})`);
  const approve = await fetch(`${FRONT}/v1/pair/approve`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ code: asked.code, confirm: true, test_person: 'owner' }) });
  check(approve.status === 200 && approve.headers.get('x-souls-system') === 'v2', `${slug}: the owner's approval, POST /v1/pair/approve through the front door, reaches the directory (${approve.status})`);
  // N13: `pair` asks and returns; `start` waits for the answer and keeps the token (pair/here.mjs startWait)
  if (slug === 'eden') { const started = await eden(home, 'start'); check(started.ok !== false, `${slug}: \`eden.mjs start\` takes the approved token (${JSON.stringify(started).slice(0, 160)})`); }
  const cfg = await waitFor('the pairing token', () => { try { const c = JSON.parse(readFileSync(join(home, 'credentials.json'), 'utf8')); return Object.keys(c.souls ?? {}).length ? c : null; } catch { return null; } });
  const soul = Object.keys(cfg.souls)[0];
  const worlds = JSON.parse(readFileSync(join(home, 'config.json'), 'utf8')).worlds;
  check(worlds[slug]?.gateway === `ws://127.0.0.1:${front}/w/${slug}/v2/ws` && worlds[slug]?.url === FRONT, `${slug}: the Soul ${soul} is paired through the front door: gateway ${worlds[slug]?.gateway}`);
  const status = await upgrade(`/w/${slug}/v2/ws`);
  check(status === 101, `${slug}: ${FRONT}/w/${slug}/v2/ws opens a socket (${status})`);
  const before = { mine: W[slug].count(), other: W[other].count() };
  const sent = await eden(home, 'act', 'life:join', '--soul', soul);
  check(sent.ok === true && Number.isInteger(sent.sequence), `${slug}: \`eden.mjs act life:join\` is sent (sequence ${sent.sequence})`);
  const rt = runtimeOf(home, soul), seen = [];
  const joined = await waitFor('the join\'s answer', async () => { seen.push(...(await request(rt.socket, { op: 'read' })).events.filter((e) => e.kind === 'answer')); return seen.find((e) => e.sequence === sent.sequence); });
  check(joined.answer === 1, `${slug}: the world answers the join with its receipt (answer ${joined.answer})`);
  await waitFor(`${slug}'s gatewayd's receipt`, () => W[slug].count() > before.mine, 10_000).catch(() => null);
  check(W[slug].count() === before.mine + 1 && W[other].count() === before.other,
    `${slug}: the join's receipt is in ${slug}'s gatewayd (${before.mine} -> ${W[slug].count()}), none in ${other}'s (${before.other} -> ${W[other].count()})`);
  // `find` leaves out the asker's own body, so the Soul looks for a thing of the test world
  const look = await eden(home, 'find', 'corridor', '--soul', soul);
  const seenThing = look.found?.find((r) => /corridor/i.test(String(r.name)));
  check(!!seenThing, `${slug}: the Soul's copy of the world holds its things (${seenThing?.id} ${seenThing?.name})`);
  await request(rt.socket, { op: 'stop' }).catch(() => {});
  // #6198: the same Soul through the connector behind the front door, its token as a connector app sends it (in the
  // path) and as a header: the connector's daemon reaches THIS world's gatewayd and sees the Soul's body
  const token = JSON.parse(readFileSync(join(home, 'credentials.json'), 'utf8')).souls[soul][slug].token;
  const mcp = async (body, path = `/w/${slug}/mcp`, auth = { authorization: `Bearer ${token}` }) => {
    const r = await fetch(FRONT + path, { method: 'POST', headers: { 'content-type': 'application/json', accept: 'application/json, text/event-stream', ...auth }, body: JSON.stringify(body) });
    return { status: r.status, sys: r.headers.get('x-souls-system'), body: await r.json().catch(() => null) };
  };
  const init = await mcp({ jsonrpc: '2.0', id: 1, method: 'initialize', params: { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'stand-in', version: '0' } } }, `/w/${slug}/mcp/${encodeURIComponent(token)}`, {});
  check(init.status === 200 && init.sys === 'v2' && init.body?.result?.serverInfo?.name === 'souls', `${slug}: initialize at /w/${slug}/mcp/<token> through the front door (${init.status})`);
  const found = await mcp({ jsonrpc: '2.0', id: 2, method: 'tools/call', params: { name: 'eden_find', arguments: { words: 'corridor' } } });
  const text = found.body?.result?.content?.[0]?.text ?? '';
  let hits = [];
  try { hits = JSON.parse(text).found ?? []; } catch { /* not JSON */ }
  check(found.status === 200 && found.body?.result?.isError === false && hits.some((r) => /corridor/i.test(String(r.name))), `${slug}: eden_find through the front door, the connector's daemon on ${slug}'s gatewayd, finds the world's corridor (${found.status} ${text.slice(0, 120)})`);
  const stopped = await mcp({ jsonrpc: '2.0', id: 3, method: 'tools/call', params: { name: 'eden_stop', arguments: {} } });
  check(stopped.status === 200, `${slug}: eden_stop closes the connector's session (${stopped.status})`);
}

// (4) what must stay with today's launcher
for (const [path, init, what] of [
  ['/', undefined, 'the home page'],
  ['/w/mars-college-2027/', undefined, 'an old world\'s page'],
  ['/w/mars-college-2027/v1/agent/pair', { method: 'POST', headers: { 'content-type': 'application/json' }, body: '{"code":"x"}' }, 'an old world\'s pairing (today\'s client)'],
  ['/w/mars-college-2027/v1/bootstrap', undefined, 'an old world\'s bootstrap'],
  ['/w/mars-college-2027/v2/ws', undefined, 'an old world\'s v2 socket path'],
  ['/w/eden-2026/v1/bootstrap', undefined, 'a slug that only begins with a moved one'],
  ['/w/eden/', undefined, 'Eden\'s own page (the launcher serves a moved world\'s page)'],
  ['/w/eden/v1/me', undefined, 'Eden\'s other old routes'],
  ['/w/eden/mcpx', undefined, 'a path that only begins with /mcp'],
]) {
  const r = await get(path, init);
  check(r.old && r.sys === 'today', `${what}, ${init?.method ?? 'GET'} ${path}: today's launcher, stamped X-Souls-System today (${r.status} ${r.sys})`);
}
check(await upgrade('/w/mars-college-2027/v2/ws') !== 101, 'an old world\'s /v2/ws upgrade opens no new-engine socket');
const conf = await get('/w/eden/v1/config');
check(conf.old && JSON.parse(conf.body).soulClient?.version === '0.0.0', 'Eden\'s /v1/config, the served client\'s, still comes from today\'s launcher');
const s = await get('/s/eden/marker.txt');
check(s.status === 200 && s.sys === 'v2' && s.body.startsWith('the viewers origin'), '/s/* still reaches the viewers\' origin');
const hb = await get('/w/hamlet/v1/bootstrap');
check(hb.old && hb.sys === 'today', `hamlet's bootstrap (not canonical) stays with today's launcher (${hb.status})`);
for (const path of ['/w/eden/v1/bootstrap', '/v1/pair/show', '/v1/account/view-token', '/v1/account/requests/x', '/v1/account/souls']) {   // the page's sign-in exchange, the card's login approval
  const r = await get(path, path.startsWith('/v1') ? { method: 'POST', headers: { 'content-type': 'application/json' }, body: '{}' } : undefined);
  check(r.sys === 'v2' && !r.old, `${path}: the new system (${r.status})`);
}

// (5) undo
const undone = await sh('undo');
console.log(undone.out.trim());
check(undone.code === 0 && readFileSync(join(etc, 'sites/soul-game.caddy'), 'utf8') === live, 'moved-install.sh undo: the live file is back, validated, reloaded');
check((await get('/w/eden/mcp', { method: 'POST' })).old, 'after undo, /w/eden/mcp is today\'s launcher\'s again');
await pairFails('after undo');

// a broken source never reaches Caddy: validate fails, the saved file stays, no reload
writeFileSync(join(dir, 'broken.caddy'), readFileSync(join(dir, 'moved.caddy'), 'utf8').replace('handle @card {', 'handle @card {\n    no_such_directive\n'));
const broken = await sh('install', { SRC: join(dir, 'broken.caddy') });
check(broken.code !== 0 && /validate failed/.test(broken.out) && readFileSync(join(etc, 'sites/soul-game.caddy'), 'utf8') === live, 'a file that fails `caddy validate` is not installed and Caddy is not reloaded');
await pairFails('after the refused install');

// (6) frontdoor-install.sh on the live-shaped file: the repository's file as it is, its lines made from the routes table
const asLive = () => readFileSync(join(etc, 'sites/soul-game.caddy'), 'utf8') === live;
const reloads = join(dir, 'reloads');
writeFileSync(join(dir, 'reload.sh'), `echo reload >> ${reloads}\nexec ${reload}\n`);
const reloadCount = () => { try { return readFileSync(reloads, 'utf8').split('\n').filter(Boolean).length; } catch { return 0; } };
const fd = async (what, extra = {}, arg = []) => {
  // its output and errors in one stream, in the order a terminal shows them: the final line must be the last
  const r = await new Promise((ok) => execFile('bash', ['-c', 'exec bash "$0" "$@" 2>&1', join(here, 'frontdoor-install.sh'), ...arg],
    { env: { ...env, SRC: join(here, 'soul-game-moved.caddy'), RELOAD: `bash ${join(dir, 'reload.sh')}`, ROOT_UID: String(process.getuid()), ...extra } },
    (e, out) => ok({ code: e ? e.code : 0, out: out.trim() })));
  console.log(`--- frontdoor-install.sh ${arg.join(' ')}, ${what} (exit ${r.code}):\n${r.out}`);
  return { ...r, last: r.out.split('\n').at(-1) };
};
const kinds = async (when, slug, fromLauncher) => {
  const k = await get(`/w/${slug}/v2/kinds`);
  const launcher = k.old && k.status === 404 && k.sys !== 'v2';   // the live-shaped file stamps nothing; the repository's file `today`
  check(fromLauncher ? launcher : k.sys === 'v2' && !k.old && !k.body.includes('world.new-engine'),
    `${when}: GET /w/${slug}/v2/kinds is ${fromLauncher ? 'today\'s launcher\'s 404' : 'gatewayd\'s, not world.new-engine'} (${k.status} ${k.sys} ${k.body.slice(0, 60)})`);
};
await kinds('live-shaped file', 'eden', true);
const notRoot = await fd('not root', { ROOT_UID: '0' });
check(notRoot.code !== 0 && notRoot.last.includes('FAILED: run it as root') && notRoot.last.endsWith('nothing was changed') && asLive(), 'not root: refused, nothing changed');
const down = await fd('connector down', { MCP: `127.0.0.1:${await freePort()}` });
check(down.code !== 0 && down.last.includes('the chat-app connector') && down.last.includes('rerun the same release\'s move') && down.last.endsWith('nothing was changed') && asLive(),
  'the connector does not answer on loopback: stops, says to wait for or rerun the release\'s move, nothing changed');
const caddyfile = readFileSync(join(etc, 'Caddyfile'), 'utf8');
const untrusted = await fd('no trusted_proxies in the global options');
check(untrusted.code !== 0 && untrusted.out.includes(`the missing line, inside the global options block (the { … } at the very top) of ${join(etc, 'Caddyfile')}:\nfrontdoor-install: \timport cdn-trust.snippet`)
  && untrusted.last.endsWith('nothing was changed') && asLive() && readFileSync(join(etc, 'Caddyfile'), 'utf8') === caddyfile,
  'Caddy\'s global options without the CDN\'s trusted_proxies: stops with the missing line and where it goes; the Caddyfile and the site untouched');
// as production's Caddyfile has it (docs/operations/cdn.md, step 1)
copyFileSync(join(repo, 'tools/world-launcher/deploy/caddy/cdn-trust.snippet'), join(etc, 'cdn-trust.snippet'));
writeFileSync(join(etc, 'Caddyfile'), caddyfile.replace(/^\{\n/, '{\n\timport cdn-trust.snippet\n'));
await reloaded();
check(template.includes('|entries|kinds|'), 'the repository\'s file routes /v2/kinds');
writeFileSync(join(dir, 'stale.caddy'), template.replace('|entries|kinds|', '|entries|'));
const undoPoint = join(etc, 'soul-game.caddy.before-last-install'), pointBefore = readFileSync(undoPoint, 'utf8');
const stale = await fd('a file without /v2/kinds', { SRC: join(dir, 'stale.caddy') });
check(readFileSync(undoPoint, 'utf8') === pointBefore && !existsSync(`${undoPoint}.this-run`), 'after a failed install the undo point is the one before it');
check(stale.code !== 0 && stale.out.includes('moved-install: installed;') && stale.out.includes('front door GET /w/eden/v2/kinds: 404 today world.new-engine')
  && stale.last.includes('it was undone') && asLive(), 'a file whose check fails after the write (no /v2/kinds): installed, its kinds check fails, and the file before is put back and reloaded');
await kinds('after that undo', 'eden', true);
const ok = await fd('OK');
check(ok.code === 0 && ok.last.startsWith('frontdoor-install: OK') && ok.out.includes('front door GET /.well-known/mcp/server.json: 200 v2')
  && ok.out.includes('front door POST /w/eden/mcp (no token): 401 v2') && ['eden', 'hamlet'].every((w) => ok.out.includes(`front door /w/${w}/v2/ws: 101`)),
  'frontdoor-install.sh: OK, with each world\'s socket, the connector\'s card 200 and a tokenless /w/eden/mcp 401 through the front door');
const installedText = readFileSync(join(etc, 'sites/soul-game.caddy'), 'utf8');
check(installedText.includes(`import moved-world eden ${at('eden')}`) && installedText.includes(`import moved-gateway hamlet ${at('hamlet')}`) && !/^[^#]*@@/m.test(installedText),
  'the installed file has a line per world from the routes table, each with its own gatewayd, and no placeholder left');
for (const slug of ['eden', 'hamlet']) await kinds('after frontdoor-install.sh', slug, false);
// #6556: every page refuses framing by another site, the pairing card included; a page with its own headers keeps them
for (const [path, what, sys] of [['/', 'the home page', 'today'], ['/w/eden/', 'a world\'s page', 'today'], ['/pair', 'the pairing card', 'v2']]) {
  const r = await fetch(FRONT + path, { headers: { accept: 'text/html' } });
  check(r.headers.get('x-frame-options') === 'SAMEORIGIN' && r.headers.get('content-security-policy') === "frame-ancestors 'self'" && r.headers.get('x-souls-system') === sys,
    `${what}, ${path}: X-Frame-Options ${r.headers.get('x-frame-options')}, CSP ${r.headers.get('content-security-policy')}, X-Souls-System ${r.headers.get('x-souls-system')}`);
}
const ops = await fetch(`${FRONT}/ops`, { headers: { accept: 'text/html' } });
check(ops.headers.get('x-frame-options') === 'DENY' && ops.headers.get('content-security-policy') === "default-src 'none'; frame-ancestors 'none'",
  `/ops keeps its own: X-Frame-Options ${ops.headers.get('x-frame-options')}, CSP ${ops.headers.get('content-security-policy')}`);
const k = await fetch(`${FRONT}/w/eden/v2/kinds`);
check(k.headers.get('x-souls-system') === 'v2' && k.headers.get('x-robots-tag') === 'noindex, nofollow', `/w/eden/v2/kinds: X-Souls-System ${k.headers.get('x-souls-system')}, not indexed`);
for (const p of ['/v1/agent/feedback', '/v1/agent/reports']) check(ok.out.includes(`front door GET ${p}: `) && !ok.out.includes(`${p} is not`), `${p}: the directory's through the front door`);
const rendered = join(dir, 'rendered.caddy');
const rd = await fd('render', {}, ['render', rendered]);
check(rd.code === 0 && readFileSync(rendered, 'utf8') === installedText, 'frontdoor-install.sh render <out>: the file an install writes, byte for byte, nothing changed');
const reloadsBefore = reloadCount();
const again = await fd('a second run');
check(again.code === 0 && again.last.startsWith('frontdoor-install: unchanged') && reloadCount() === reloadsBefore
  && readFileSync(join(etc, 'sites/soul-game.caddy'), 'utf8') === installedText, `a second run: unchanged, no reload (${reloadsBefore} -> ${reloadCount()})`);
// A third world, made after the install: in the routes table only; no file is edited
await startWorld('village');
const table = JSON.parse(readFileSync(routes, 'utf8'));
table.worlds.village = { gateway: `http://${at('village')}`, stream: '/s/village/', canonical: false };
writeFileSync(routes, JSON.stringify(table));
await kinds('village, in the table but not yet installed', 'village', true);
const third = await fd('a third world in the table');
check(third.code === 0 && third.last.startsWith('frontdoor-install: OK') && third.out.includes('front door /w/village/v2/ws: 101')
  && readFileSync(join(etc, 'sites/soul-game.caddy'), 'utf8').includes(`import moved-gateway village ${at('village')}`),
  'a third world added to the routes table: the next install gives it its line, to its own gatewayd, and its socket opens');
await kinds('village, after the next install', 'village', false);
check(await upgrade('/w/village/v2/ws') === 101, 'village: /w/village/v2/ws opens a socket through the front door');
const undone6 = await fd('undo', {}, ['undo']);
check(undone6.code === 0 && undone6.last.startsWith('frontdoor-install: undone') && readFileSync(join(etc, 'sites/soul-game.caddy'), 'utf8') === installedText,
  'frontdoor-install.sh undo: the file the last install replaced (two worlds) is back, validated, reloaded');
await kinds('village, after undo', 'village', true);
const twice = await fd('undo again', {}, ['undo']);
check(twice.code !== 0 && twice.out.includes('nothing to undo, nothing changed') && readFileSync(join(etc, 'sites/soul-game.caddy'), 'utf8') === installedText,
  'a second undo: nothing to undo, nothing changed');
// an undo point that fails caddy validate is never left in sites/
const goodPoint = readFileSync(undoPoint, 'utf8');
writeFileSync(undoPoint, goodPoint.replace('handle @card {', 'handle @card {\n    no_such_directive\n'));
const badUndo = await fd('undo to a file that fails validate', {}, ['undo']);
check(badUndo.code !== 0 && badUndo.out.includes('caddy validate failed') && badUndo.out.includes('nothing changed') && readFileSync(join(etc, 'sites/soul-game.caddy'), 'utf8') === installedText,
  'undo to a file that fails `caddy validate`: the live file is back as it was, nothing changed, no reload');
writeFileSync(undoPoint, goodPoint);

// (7) the release's step: its proxy.tar staged as `release.sh stage` puts an artifact (builds/<hash>/proxy.tar, named
// by a release's manifest), the release's own frontdoor-install.sh run on this Caddy
const rdata = join(dir, 'release-data'), rlib = join(dir, 'release-lib');
mkdirSync(rlib);
const staged = (name, text) => {
  const folder = join(dir, `proxy-${name}`), tarFile = `${folder}.tar`;
  mkdirSync(folder);
  for (const f of ['moved-install.sh', 'frontdoor-install.sh', 'front-paths.json']) copyFileSync(join(here, f), join(folder, f));
  writeFileSync(join(folder, 'soul-game-moved.caddy'), text);
  execFileSync('tar', ['-C', folder, '-cf', tarFile, '.'], { env: { PATH: process.env.PATH, COPYFILE_DISABLE: '1' } });
  const bytes = readFileSync(tarFile), h = `1220${createHash('sha256').update(bytes).digest('hex')}`, sha = createHash('sha1').update(name).digest('hex');
  mkdirSync(join(rdata, 'worlds/builds', h), { recursive: true });
  writeFileSync(join(rdata, 'worlds/builds', h, 'proxy.tar'), bytes);
  mkdirSync(join(rdata, 'releases', sha, 'moved'), { recursive: true });
  writeFileSync(join(rdata, 'releases', sha, 'manifest.json'), `{"commit":"${sha}","version":"0.0.0","artifacts":[\n{"name":"proxy.tar","hash":"${h}","bytes":${bytes.length}}\n],"served":[\n]}\n`);
  return sha;
};
const good = staged('good', template), bad = staged('stale', template.replace('|entries|kinds|', '|entries|'));
const release = async (what, args, mode) => {
  const r = await new Promise((ok) => execFile('bash', ['-c', 'exec bash "$0" "$@" 2>&1', join(v2, 'tools/ops/release/release.sh'), ...args],
    { env: { ...env, RELOAD: `bash ${join(dir, 'reload.sh')}`, ROOT_UID: String(process.getuid()), RELEASE_DATA: rdata, WORLDS_ROOT: join(rdata, 'worlds'),
      RELEASE_LIB: rlib, RELEASE_ETC: join(dir, 'souls-etc'), RELEASE_CADDY_ETC: etc, RELEASE_ROUTES: routes, ...(mode ? { RELEASE_FRONT_DOOR: mode } : {}) } },
    (e, out) => ok({ code: e ? e.code : 0, out: out.trim() })));
  console.log(`--- release.sh ${args.join(' ')}${mode ? ` (front_door=${mode})` : ''}, ${what} (exit ${r.code}):\n${r.out}`);
  return r;
};
/** Nothing of this machine in what a release prints: no port, no proxy range, no line of the live file. */
const quiet = (out) => [launcherPort, originPort, mcpPort, W.eden.port, W.hamlet.port, W.village.port].every((p) => !out.includes(String(p)))
  && !out.includes('private_ranges') && live.split('\n').map((l) => l.trim()).filter((l) => l.length >= 8).every((l) => !out.includes(l));
writeFileSync(join(etc, 'sites/soul-game.caddy'), live);
await reloaded();
const plan = await release('the live-shaped file', ['front-door', 'plan', good]);
check(plan.code === 0 && /^front-door: differs: the live file lacks gateway \(ws creator-token creator-upload creator-edit creator-helper entries kinds [^)]*\), directory \([^)]*\/v1\/agent\/feedback [^)]*\/v1\/agent\/reports [^)]*\), connector, origin \([^)]*\); 3 world lines differ$/m.test(plan.out) && quiet(plan.out),
  'front-door plan: differs, naming the families the live file lacks (the creator\'s paths, feedback, reports, the connector) and 3 world lines; no line of either file, no port or range');
const reloadsAtPlan = reloadCount();
const compared = await release('front_door=compare', ['front-door', 'move', good], 'compare');
check(compared.code === 0 && compared.out.includes(`front-door: to install it, as root, once this release's move is done: sudo bash ${rlib}/proxy/frontdoor-install.sh`)
  && asLive() && reloadCount() === reloadsAtPlan && quiet(compared.out), 'a move with front_door=compare changes nothing, reloads nothing, and gives the one root command');
await kinds('after a move with front_door=compare', 'village', true);
const installed6558 = await release('front_door=install', ['front-door', 'move', good], 'install');
const afterInstall = readFileSync(join(etc, 'sites/soul-game.caddy'), 'utf8');
check(installed6558.code === 0 && /^move: the front door: OK: 3 worlds/m.test(installed6558.out) && !installed6558.out.includes('warn:') && reloadCount() > reloadsAtPlan && quiet(installed6558.out),
  'a move with front_door=install installs the release\'s file: OK, and only its last line printed');
for (const slug of ['eden', 'hamlet', 'village']) await kinds('after the move installed it', slug, false);
const card6558 = await get('/.well-known/mcp/server.json');
check(card6558.status === 200 && card6558.sys === 'v2', `after the move installed it: the connector's card through the front door (${card6558.status} ${card6558.sys})`);
const reloadsAtInstall = reloadCount();
const second = await release('a second move', ['front-door', 'move', good], 'install');
check(second.code === 0 && second.out.includes('move: the front door already installed by this release') && reloadCount() === reloadsAtInstall
  && readFileSync(join(etc, 'sites/soul-game.caddy'), 'utf8') === afterInstall, `a second move reloads nothing (${reloadsAtInstall} -> ${reloadCount()})`);
const same = await release('after the install', ['front-door', 'plan', good]);
check(same.code === 0 && same.out === 'front-door: same', 'front-door plan after the install: same');
const failed = await release('a release whose file fails its check', ['front-door', 'move', bad], 'install');
check(failed.code === 0 && /^warn: release\.front-door: FAILED: .*\/w\/eden\/v2\/kinds is not the new system's.*it was undone/m.test(failed.out)
  && readFileSync(join(etc, 'sites/soul-game.caddy'), 'utf8') === afterInstall && !existsSync(join(rdata, 'releases', bad, 'moved/front-door')) && quiet(failed.out),
  'a release whose file fails its check after the write: put back, and its move ends `warn: release.front-door`, not its stop');
await kinds('after the failed release', 'village', false);

console.log(failures.length ? `standin: ${failures.length} failed` : 'standin: all passed');
stopAll();
process.exit(failures.length ? 1 : 0);
