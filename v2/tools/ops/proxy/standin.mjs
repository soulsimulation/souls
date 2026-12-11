#!/usr/bin/env node
// A local stand-in for the front door (Engine v2 O19, #2830; since #6846 production's install, #6338). A scratch host
// under .local/: Caddy in production's layout (a Caddyfile with cdn-trust.snippet in its global options, the blobs
// snippet, sites/*.caddy) on loopback, starting from a soul.game file shaped as the live one before the first install,
// with souls-game.caddy beside it. In front of: a real launcher (fake minds, a synthetic Clerk issuer, soul.game as the
// sign-in home as on production since #4972, an alias and the /worlds prefix from reslug); the new system's parts as
// stand-ins (a directory answering W3's GET /v1/worlds and its pairing card, a gatewayd that opens /v2/ws and answers
// /v2/kinds, the chat-app connector's card and its 401), and the real viewers' origin on a routes table naming eden and
// new-town. sim.eden.art has no stand-in: the CDN redirects it before the machine sees it. Then, from outside with
// front-check.mjs: before the install (must fail), `frontdoor-install.sh` as the owner runs it (production's paths and
// ports swapped for the scratch host's), every point; with the launcher stopped, the poster point (back in a moment for
// a page, JSON naming `retry` for an API path, #6848) and the new system's parts (stream, gateway, pairing);
// `frontdoor-install.sh undo`, and again (must fail). #6339: installed, the check also runs as the release runs it (no
// --today, the stream read from the bootstrap); eden is bound as production's (the launcher serves its client and relays
// agent paths, #6553), so a world the routes table gains after the install passes as relayed, and fails by world and
// path with the launcher's relay off.
//   BRAIN_MODE=fake node v2/tools/ops/proxy/standin.mjs --web <the install's page folder> --today-web <apps/web build> [--keep]
// (the page folder: the body files, v2/tools/ops/release/bodies.ts; the pairing card is the --today-web build's pair.html)
// Needs caddy, curl and openssl on the path. Exit 0 when every step comes out as it should.
import { spawn, execFile, execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { createServer } from 'node:http';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { openLauncher } from '../../../../tools/world-launcher/launcher.mjs';
import { migrateRegistry } from '../../../../tools/world-launcher/reslug.mjs';
import { v2Switch } from '../../../../tools/world-launcher/v2-switch.mjs';
import { clerkKeys, ISSUER, PUBLISHABLE_KEY } from '../../../../tools/lib/clerk-fixture.ts';
import { testPort } from '../../../../tools/lib/test-port.ts';
import { createOrigin } from '../../origin/origin.mjs';
import { standInSet } from '../../../client/test/compat/stand-in-set.mjs';
import { frontCheck, POINTS } from '../front-check.mjs';

const here = dirname(fileURLToPath(import.meta.url)), repo = resolve(here, '../../../..');
const today = join(repo, 'tools/world-launcher/deploy/caddy');
const a = process.argv.slice(2), opt = (k, d) => { const i = a.indexOf(k); return i >= 0 ? a[i + 1] : d; };
const web = resolve(opt('--web', join(repo, 'v2/web/dist'))), todayWeb = resolve(opt('--today-web', join(repo, 'apps/web/dist')));
mkdirSync(join(repo, '.local'), { recursive: true });
const dir = mkdtempSync(join(repo, '.local', 'front-door-'));
const P0 = await testPort(17);
const port = { launcher: P0 + 9, directory: P0 + 10, origin: P0 + 11, admin: P0 + 12, public: P0 + 13, gateway: P0 + 14, old: P0 + 15, mcp: P0 + 16 };
const at = (p) => `http://127.0.0.1:${p}`;
const PUBLIC = 'https://soul.game', OLD = 'https://souls.game';
const stops = [];
const log = (s) => console.log(`standin: ${s}`);

// today's launcher, as production runs it: the public origin is the sign-in home, with no satellite and no bridge
const keys = await clerkKeys(PUBLIC);
writeFileSync(join(dir, 'jwks.json'), JSON.stringify({ keys: [keys.jwk] }));
const envFile = join(dir, 'clerk.env'), templatesDir = join(dir, 'templates'), dataDir = join(dir, 'data');
mkdirSync(templatesDir);
writeFileSync(envFile, [`CLERK_PUBLISHABLE_KEY=${PUBLISHABLE_KEY}`, `CLERK_ISSUER_URL=${ISSUER}`, `CLERK_AUTHORIZED_PARTIES=${PUBLIC}`,
  `SIM_TEST_JWKS_FILE=${join(dir, 'jwks.json')}`, `NODE_OPTIONS=--import=${join(repo, 'tools/lib/clerk-jwks-preload.mjs')}`, 'BRAIN_MODE=fake', ''].join('\n'));
const launcherCfg = { port: port.launcher, range: [P0, P0 + 8], dataDir, templatesDir, webDir: todayWeb, authEnvFile: envFile, publicOrigin: PUBLIC,
  eager: 0, oldEngine: true, log: () => {} };
let L = await openLauncher(launcherCfg);
const slugs = [];
for (const name of ['Eden 2026', 'Mars College 2027', 'Rehearsal (scratch)']) {
  const token = await keys.sign(`user_${slugs.length}`);
  const r = await fetch(`${at(port.launcher)}/__sim/worlds`, { method: 'POST', headers: { 'content-type': 'application/json', authorization: `Bearer ${token}` }, body: JSON.stringify({ name, template: 'empty' }) });
  const made = await r.json();
  if (r.status !== 201) throw Error(`creating ${name}: ${r.status} ${JSON.stringify(made)}`);
  slugs.push(made.slug);
  log(`today's launcher made ${made.slug}`);
}
await L.close();
migrateRegistry(dataDir, [[slugs[0], 'eden']], { apply: true, offline: true });   // its slug and /worlds/w/<slug>/ become eden's old addresses
L = await openLauncher(launcherCfg);
stops.push(() => L?.close());

// the new system's parts: the directory's list (W3's answer: eden moves across, new-town was made there) and pairing card,
// one gatewayd for both worlds, the connector, and the viewers' origin
const listed = { worlds: [{ name: 'eden', label: 'standin', template: 'eden', lineage: '00'.repeat(16), zone: 'z', creator: 'c', made: 0, awake: true, picture: null },
  { name: 'new-town', label: 'standin', template: 'eden', lineage: '11'.repeat(16), zone: 'z', creator: 'c', made: 0, awake: false, picture: null }], templates: ['eden'] };
const refused = (res, status = 404, why = 'not-found') => res.writeHead(status, { 'content-type': 'application/json' }).end(JSON.stringify({ refused: why }));
const directory = createServer((req, res) => {
  if (req.method === 'GET' && req.url === '/v1/worlds') return res.writeHead(200, { 'content-type': 'application/json', 'cache-control': 'public, max-age=5' }).end(JSON.stringify(listed));
  if (req.method === 'GET' && req.url === '/pair') return res.writeHead(200, { 'content-type': 'text/html' }).end('<!doctype html><title>pairing card</title>');
  if (/^\/v1\/agent\/(feedback|reports)$/.test(req.url) && req.method !== 'POST') return refused(res, 405, 'method');   // as directoryd's
  refused(res);
}).listen(port.directory, '127.0.0.1');
const gateway = createServer((req, res) => {
  if (req.method === 'GET' && req.url === '/v2/kinds') return res.writeHead(200, { 'content-type': 'text/plain' }).end('kinds\n');
  // gatewayd's answers to an anonymous GET (#6339's agents point): a socket without its upgrade 400, a creator's posts
  // 405, the entries 401, an upload nobody made 404 with no body
  if (req.url === '/v2/ws') return res.writeHead(400).end("Connection header did not include 'upgrade'");
  if (/^\/v2\/creator-[a-z]+$/.test(req.url)) return res.writeHead(405).end();
  if (req.url === '/v2/entries' || req.url === '/v2/uploads') return refused(res, 401, 'token.refused');
  if (/^\/v2\/uploads\/1220[0-9a-f]{64}$/.test(req.url)) return res.writeHead(404).end();
  refused(res);
}).listen(port.gateway, '127.0.0.1');
gateway.on('upgrade', (req, socket) => {   // /v2/ws opens (101); the stand-in sends nothing on it
  const accept = createHash('sha1').update(`${req.headers['sec-websocket-key']}258EAFA5-E914-47DA-95CA-C5AB0DC85B11`).digest('base64');
  socket.on('error', () => {});
  if (req.url !== '/v2/ws') return socket.end('HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\n\r\n');
  socket.write(`HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: ${accept}\r\n\r\n`);
  setTimeout(() => socket.destroy(), 5000).unref();
});
const mcp = createServer((req, res) => {
  if (req.method === 'GET' && req.url === '/.well-known/mcp/server.json') return res.writeHead(200, { 'content-type': 'application/json' }).end('{"name":"standin"}');
  if (req.method === 'POST' && /^\/w\/[a-z0-9-]+\/mcp$/.test(req.url)) return refused(res, 401, 'sign-in-required');
  refused(res);
}).listen(port.mcp, '127.0.0.1');
const streams = join(dir, 'streams');
mkdirSync(streams);
mkdirSync(join(streams, 'standin'));
writeFileSync(join(streams, 'standin/pointer'), 'standin'); // /s/standin/pointer: the front door strips /s
// the site's pages (O23): the page's changelog files and one release in news.jsonl, as release.sh news writes it
const news = join(dir, 'news');
mkdirSync(news);
writeFileSync(join(news, 'news.jsonl'), `${JSON.stringify({ kind: 'release', version: '0.0-standin', commit: '0'.repeat(40), date: '2026-11-19', link: `${PUBLIC}/changelog#v0.0-standin` })}\n`);
const client = join(dir, 'client');
standInSet({ out: client, version: '0.0.0' });
// the routes table (production's /var/lib/souls/routes/worlds.json): both worlds canonical, at the one gatewayd
const worldRoutes = join(dir, 'world-routes.json');
writeFileSync(worldRoutes, JSON.stringify({ schema: 'souls/world-routes/1', worlds: Object.fromEntries(listed.worlds.map(w => [w.name, { gateway: at(port.gateway), stream: '/s/standin/', canonical: true }])) }));
// #6339: eden bound to the new engine as production's is (v2-switch.mjs): the launcher serves its client and /v1/config,
// and relays the agent paths of a world the routes table routes (#6553) when the front door has no line for it
for (const f of ['replica.js', 'replica_bg.wasm']) writeFileSync(join(client, f), 'standin');
const binding = join(dir, 'binding.json');
const edenId = JSON.parse(readFileSync(join(dataDir, 'worlds.json'), 'utf8')).worlds.find((w) => w.slug === 'eden')?.worldId ?? 'eden-1';
v2Switch({ binding, slug: 'eden', oldWorld: edenId, stream: '/s/standin/', routes: worldRoutes, client, unit: false });
launcherCfg.cutoverBindingFile = binding;
await L.close();
L = await openLauncher(launcherCfg);
const origin = createOrigin(streams, { web, data: news, client, worldRoutes }).server.listen(port.origin, '127.0.0.1');
stops.push(() => directory.close(), () => gateway.close(), () => mcp.close(), () => origin.close());

// the scratch host's Caddy: production's layout, and the soul.game file as it was live before the first install
const etc = join(dir, 'etc/caddy');
mkdirSync(join(etc, 'sites'), { recursive: true });
writeFileSync(join(etc, 'cdn-trust.snippet'), readFileSync(join(today, 'cdn-trust.snippet')));
writeFileSync(join(etc, 'sim-blobs.snippet'), readFileSync(join(repo, 'tools/world-launcher/deploy/blobs/sim-blobs.snippet')));
const caddyfile = join(etc, 'Caddyfile');
writeFileSync(caddyfile, `{\n\tadmin localhost:${port.admin}\n\tauto_https off\n\timport ${join(etc, 'cdn-trust.snippet')}\n}\nimport ${join(etc, 'sim-blobs.snippet')}\nimport sites/*.caddy\n`);
// its trusted_proxies, which the install carries over, are the CDN's (production's are not in this repository)
const cdn = /trusted_proxies static ([^\n]+)/.exec(readFileSync(join(today, 'cdn-trust.snippet'), 'utf8'))[1].trim();
writeFileSync(join(etc, 'sites/soul-game.caddy'), `http://127.0.0.1:${port.public} {
  encode zstd gzip
  header {
    Strict-Transport-Security "max-age=31536000"
    -Server
  }
  import blobs
  handle_path /s/* {
    header X-Souls-System v2
    reverse_proxy localhost:${port.origin}
  }
  handle {
    reverse_proxy 127.0.0.1:${port.launcher} {
      trusted_proxies ${cdn}
    }
  }
}
`);
writeFileSync(join(etc, 'sites/souls-game.caddy'), readFileSync(join(here, 'souls-game.caddy'), 'utf8').replace(/^https:\/\/souls\.game \{/m, `http://127.0.0.1:${port.old} {`));
try { execFileSync('caddy', ['validate', '--config', caddyfile], { stdio: 'pipe' }); } catch (e) { throw Error(`caddy validate: ${String(e.stderr).split('\n').filter((l) => /error/.test(l)).join('\n')}`); }
const caddy = spawn('caddy', ['run', '--config', caddyfile], { cwd: etc, stdio: ['ignore', 'ignore', 'pipe'] });
let caddyLog = '';
caddy.stderr.on('data', (d) => { caddyLog += d; });
stops.push(() => caddy.kill());
for (let i = 0; i < 100; i++) { try { await fetch(at(port.public) + '/robots.txt'); break; } catch { await new Promise((r) => setTimeout(r, 100)); } }

/** `frontdoor-install.sh [undo]` as the owner runs it, with production's paths and ports swapped for the scratch host's. */
async function install(...args) {
  const env = { PATH: process.env.PATH, HOME: dir, ETC: etc, ROOT_UID: String(process.getuid()), RELOAD: `caddy reload --config ${caddyfile} --address localhost:${port.admin}`,
    SITE_LINE: at(port.public), FRONT: at(port.public), DIRECTORY: `127.0.0.1:${port.directory}`, ORIGIN: `127.0.0.1:${port.origin}`, MCP: `127.0.0.1:${port.mcp}`,
    ROUTES: worldRoutes, WEB: todayWeb, POSTER: today };
  const r = await new Promise((ok) => execFile('bash', [join(here, 'frontdoor-install.sh'), ...args], { env, cwd: etc }, (e, out, err) => ok({ code: e ? e.code : 0, out: `${out}${err}` })));
  const last = r.out.trim().split('\n').at(-1);
  log(`frontdoor-install.sh ${args.join(' ') || 'install'} (exit ${r.code}): ${last}`);
  if (r.code !== 0) console.log(r.out);
  return r.code === 0 && /^frontdoor-install: (OK|undone)/.test(last);
}

const map = { [PUBLIC]: at(port.public), [OLD]: at(port.old) };
// #6339: the worlds the agents point asks are the new system's (the launcher's list here still holds old-engine worlds)
const run = async (title, extra, quiet = false) => {
  const r = await frontCheck({ public: PUBLIC, old: [OLD], v2: 'eden', today: slugs[1], aliases: [[slugs[0], 'eden']], unlisted: slugs[2], stream: '/s/standin/', map,
    worlds: listed.worlds.map((w) => w.name), ...extra });
  console.log(`== ${title}`);
  if (!quiet) for (const s of r.seen) console.log(`  ${s}`);
  for (const w of r.warnings) console.log(`  WARNING ${w}`);
  for (const p of r.problems) console.log(`  PROBLEM ${p}`);
  console.log(r.pass ? 'PASS' : 'FAIL');
  return r;
};
let pass = false;
try {
  const before = (await run('before the install (must fail: today serves the gateway and pairing too)', { points: ['gateway', 'pairing'] }, true)).pass;
  const installed = await install();
  const up = installed && (await run('installed, everything up', { points: POINTS })).pass;
  // #6339: production's run, no --today (no listed world is on the old engine) and the stream read from the bootstrap
  const whole = installed && (await run('installed, no --today and no --stream (as the release runs it)', { points: POINTS, today: undefined, stream: undefined }, true)).pass;
  // a world the routes table gained after the install has no front-door line: the launcher relays its agent paths (#6553),
  // and the check passes it as relayed; with the launcher's relay off (no cutover binding) it names the world and each path
  const table = JSON.parse(readFileSync(worldRoutes, 'utf8'));
  writeFileSync(worldRoutes, JSON.stringify({ ...table, worlds: { ...table.worlds, later: { ...table.worlds.eden } } }));
  const relayed = await run('a world with no front-door line, relayed by the launcher', { points: ['agents'], worlds: ['eden', 'later'] }, true);
  const lineless = relayed.pass && relayed.seen.some((s) => s.startsWith('agents: relayed, the front door has no line for later'));
  console.log(relayed.seen.filter((s) => s.startsWith('agents: relayed')).map((s) => `  ${s}`).join('\n'));
  await L.close();
  L = await openLauncher({ ...launcherCfg, cutoverBindingFile: undefined });
  const noRelay = await run("the same with the launcher's relay off (must fail by name)", { points: ['agents'], worlds: ['eden', 'later'] }, true);
  const named = lineless && !noRelay.pass && noRelay.problems.length === 8 && noRelay.problems.every((p) => p.startsWith('agents: /w/later/v2/'));
  await L.close();
  L = await openLauncher(launcherCfg);
  writeFileSync(worldRoutes, JSON.stringify(table));
  await L.close();
  L = null;
  const down = (await run("installed, today's launcher stopped: back in a moment, and the new system's parts", { points: ['poster', 'stream', 'gateway', 'pairing'], today: undefined, stopped: `/w/${slugs[1]}/` })).pass;
  L = await openLauncher(launcherCfg);
  const undone = await install('undo');
  const back = (await run('undone (must fail as before the install)', { points: ['gateway', 'pairing'] }, true)).pass;
  pass = !before && installed && up && whole && named && down && undone && !back;
} finally {
  for (const s of stops.reverse()) { try { await s(); } catch { /* stopping */ } }
  if (!pass) console.log(caddyLog.split('\n').filter((l) => /"level":"error"/.test(l)).slice(-5).join('\n'));
  if (!a.includes('--keep')) rmSync(dir, { recursive: true, force: true });
}
console.log(pass ? 'standin: PASS (fails before, passes installed and as the release runs it, a world with no line relayed and named with the relay off, back in a moment and the new system up with the launcher stopped, fails again undone)' : 'standin: FAIL');
process.exitCode = pass ? 0 : 1;
