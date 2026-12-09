// The chat-app connector a release moves (#7361, #7410): mcp.tar built from the real pinned client, the way
// `release.sh bundle` builds it (pin.mjs served, then install.sh mcp), unpacked the way the move unpacks it, then
// started exactly as souls-mcp.service starts it (its ExecStartPre and ExecStart, its environment) and probed the way the
// move probes it (its card, 200 within RELEASE_HEALTH_S's default 30 s). On the machine root unpacks the tar and the
// unit runs as souls, so every folder and file in it must be readable by others: 0.159's move answered 000 because the
// client unpacks its home private (0700) and souls could not read app/.
// Fetching the pinned release needs gh's sign-in or GH_TOKEN (v2/client/pin.mjs), or its file in .local/soul-releases.
//   node --test v2/tools/ops/release/connector.test.mjs

import { strict as assert } from 'node:assert';
import { spawn, spawnSync } from 'node:child_process';
import { lstatSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { after, test } from 'node:test';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const ops = join(here, '..'), v2 = join(here, '../../..');
const dir = mkdtempSync(join(tmpdir(), 'souls-connector-'));
let server;
after(() => {
  server?.kill('SIGKILL');
  rmSync(dir, { recursive: true, force: true });
});

const freePort = () => new Promise((ok, no) => {
  const s = createServer().once('error', no).listen(0, '127.0.0.1', () => { const { port } = s.address(); s.close(() => ok(port)); });
});

/** Each entry under `root` that a user other than its owner cannot read (a folder: list and enter). */
function unreadable(root) {
  const bad = [];
  const walk = (p) => {
    const st = lstatSync(p);
    if (st.isSymbolicLink()) return;
    if ((st.mode & (st.isDirectory() ? 0o005 : 0o004)) !== (st.isDirectory() ? 0o005 : 0o004)) bad.push(`${p.slice(root.length) || '/'} ${(st.mode & 0o777).toString(8)}`);
    if (st.isDirectory()) for (const e of readdirSync(p)) walk(join(p, e));
  };
  walk(root);
  return bad;
}

test('the pinned client\'s connector, from mcp.tar, starts as souls-mcp.service starts it and answers its card', async () => {
  const served = join(dir, 'served'), pkg = join(dir, 'pkg'), built = join(dir, 'mcp'), tar = join(dir, 'mcp.tar');
  const lib = join(dir, 'lib'), state = join(dir, 'state'), routes = join(dir, 'routes.json');
  // the bundle's served set: the release v2/client/release.json pins, checked by its hash
  const pinned = spawnSync(process.execPath, [join(v2, 'client/pin.mjs'), 'served', '--out', served, '--release', '0.159'], { encoding: 'utf8' });
  assert.equal(pinned.status, 0, pinned.stdout + pinned.stderr);
  mkdirSync(pkg);
  writeFileSync(join(pkg, 'replica.js'), 'export function initSync() {}\n');
  const made = spawnSync('bash', [join(ops, 'install.sh'), 'mcp', built, pkg, '0.159', served], { encoding: 'utf8' });
  assert.equal(made.status, 0, made.stdout + made.stderr);
  assert.equal(spawnSync('tar', ['-C', built, '-cf', tar, '.'], { env: { ...process.env, COPYFILE_DISABLE: '1' } }).status, 0);
  mkdirSync(join(lib, 'mcp'), { recursive: true });
  assert.equal(spawnSync('tar', ['--no-same-owner', '-xf', tar, '-C', join(lib, 'mcp')]).status, 0);
  assert.deepEqual(unreadable(join(lib, 'mcp')), [], 'root unpacks mcp.tar and souls runs it: every folder and file readable by others');

  // the unit's own lines, with this test's folders for the machine's and a free port for 7360
  const unit = readFileSync(join(ops, 'units/souls-mcp.service'), 'utf8');
  const line = (key) => unit.split('\n').find((l) => l.startsWith(`${key}=`))?.slice(key.length + 1);
  const port = await freePort();
  const env = Object.fromEntries(line('Environment').split(' ').map((kv) => kv.split('=')));
  for (const l of readFileSync(join(lib, 'mcp/version.env'), 'utf8').trim().split('\n')) { const [k, v] = l.split('='); env[k] = v; }
  const command = (key) => line(key)
    .replaceAll('/usr/local/lib/souls/mcp', join(lib, 'mcp'))
    .replaceAll('/var/lib/souls/routes/worlds.json', routes)
    .replaceAll('/var/lib/souls-mcp', state)
    .replaceAll('127.0.0.1:7360', `127.0.0.1:${port}`)
    .replace(/\$\{(\w+)\}/g, (_, k) => env[k])
    .split(' ');
  const pre = command('ExecStartPre'), start = command('ExecStart');
  assert.deepEqual([pre.slice(0, 2), start.slice(0, 2)], [['/usr/bin/env', 'node'], ['/usr/bin/env', 'node']]);
  // systemd's start: an empty environment but the unit's, the root folder as its working directory, no home to write
  const as = { cwd: '/', env: { PATH: process.env.PATH, HOME: join(dir, 'no-home'), ...env } };
  mkdirSync(join(state, 'sessions'), { recursive: true });
  writeFileSync(routes, JSON.stringify({ schema: 'souls/world-routes/1', worlds: { eden: { gateway: 'http://127.0.0.1:7330' } } }));
  const worlds = spawnSync(process.execPath, pre.slice(2), { ...as, encoding: 'utf8' });
  assert.equal(worlds.status, 0, worlds.stdout + worlds.stderr);

  let log = '';
  server = spawn(process.execPath, start.slice(2), as);
  server.stdout.on('data', (b) => { log += b; });
  server.stderr.on('data', (b) => { log += b; });
  // the move's probe (release.sh answers): its card, every half second, within the move's 30 s
  const card = `http://127.0.0.1:${port}/.well-known/mcp/server.json`, end = performance.now() + 30_000;
  let got = 0, body;
  while (performance.now() < end && server.exitCode === null) {
    try {
      const r = await fetch(card, { signal: AbortSignal.timeout(2000) });
      got = r.status;
      if (got === 200) { body = await r.json(); break; }
    } catch {}
    await new Promise((ok) => setTimeout(ok, 500));
  }
  assert.equal(got, 200, `souls-mcp.service's program answered ${got || '000'}, not 200:\n${log}`);
  assert.equal(body.name, 'game.soul/world');
  assert.match(body.version, /0\.159/, 'its card names the release (version.env)');
});
