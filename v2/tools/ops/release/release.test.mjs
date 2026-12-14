// release.sh's release-head checks, the reseed it carries (0.133 R13) and its move of the directory and the origin,
// with stand-ins for gh and the machine's programs: the merge queue's green ci run counts for ci-ok and the v2 legs, a
// staged release runs Eden's reseed pre-check with its own kinds on a fresh store generation, and the move restarts the directory
// and the origin once, after the worlds and the gateway, on the release's programs and units, and puts each back on its
// previous ones when it does not answer as healthy.
//   node --test v2/tools/ops/release/release.test.mjs

import { strict as assert } from 'node:assert';
import { spawn, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { after, test } from 'node:test';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const release = join(here, 'release.sh');
const dir = mkdtempSync(join(tmpdir(), 'souls-r13-release-'));
after(() => rmSync(dir, { recursive: true, force: true }));
const sha = 'a'.repeat(40);
const exe = (path, body) => { mkdirSync(dirname(path), { recursive: true }); writeFileSync(path, `#!/bin/sh\n${body}\n`); chmodSync(path, 0o755); };
// The world programs here are stand-ins with no socket: the move's serving probe (#7527) is off unless a test asks for it.
const run = (args, env = {}) => spawnSync('bash', [release, ...args], { encoding: 'utf8', env: { ...process.env, RELEASE_PROBE_SERVING: '0', ...env } });
/** Worlds that serve (#7527): one process listening on `<folder>/<world>.sock` for each, by name from that folder (a
 *  world's path is longer than a socket address allows); resolves once all listen, with the process to stop. */
const serve = (folder, worlds) => new Promise((ok, fail) => {
  mkdirSync(folder, { recursive: true });
  const p = spawn(process.execPath, ['-e', 'const net = require("net"), n = process.argv.slice(1); let up = 0;'
    + 'for (const w of n) net.createServer((s) => s.destroy()).listen(`${w}.sock`, () => { if (++up === n.length) console.log("up"); });', ...worlds],
  { cwd: folder, stdio: ['ignore', 'pipe', 'inherit'] });
  p.stdout.once('data', () => ok(p)); p.once('exit', (c) => fail(new Error(`the stand-in worlds ended (${c})`)));
});
/** The stand-in client's connector, as its `soul.mjs version` unpacks it (#7361). */
const STAND_IN_SERVER = "// the pinned client's connector\nexport function mcpService() {}\n";
/** A stand-in client pin (pin.test.mjs checks the real one): `pin.mjs served --out` writes a served set at the pinned
 *  version, so a bundle needs no network and no installed packages: its `soul.mjs version` unpacks the client into
 *  $SOULS_HOME/bin/client/<version>-<digest>/ as the real one does, here only the connector's server. */
const standInClient = (client) => {
  mkdirSync(client, { recursive: true });
  writeFileSync(join(client, 'release.json'), '{"version": "1.0.0"}\n');
  const soul = [
    "import { mkdirSync, writeFileSync } from 'node:fs';",
    "const at = process.env.SOULS_HOME + '/bin/client/1.0.0-0123456789abcdef/src/mcp';",
    "mkdirSync(at, { recursive: true, mode: 0o700 });",   // private, as the real client unpacks a person's home
    `writeFileSync(at + '/server.mjs', ${JSON.stringify(STAND_IN_SERVER)});`,
  ].join('\n');
  writeFileSync(join(client, 'pin.mjs'), [
    "import { mkdirSync, writeFileSync } from 'node:fs';",
    "const out = process.argv[process.argv.indexOf('--out') + 1];",
    "mkdirSync(out, { recursive: true });",
    "writeFileSync(out + '/eden.mjs', '// client');",
    `writeFileSync(out + '/soul.mjs', ${JSON.stringify(soul + '\n')});`,
    "writeFileSync(out + '/soul-client.json', '{\"version\": \"1.0.0\"}');",
  ].join('\n') + '\n');
};

test('checks: the merge queue\'s green ci run at the head counts for ci-ok and the v2 legs', () => {
  const bin = join(dir, 'gh-bin');
  // gh api: the head's successful check runs are the security ones only (main's push run was cancelled); the Actions
  // runs API answers how many merge_group ci runs passed there (QUEUED).
  exe(join(bin, 'gh'), 'case "$*" in *check-runs*) printf "scrub-guard\\ngitleaks\\n" ;; *actions/runs*) echo "${QUEUED:-0}" ;; esac');
  const env = { PATH: `${bin}:${process.env.PATH}`, GITHUB_REPOSITORY: 'o/r' };
  const refused = run(['checks', sha], { ...env, QUEUED: '0' });
  assert.equal(refused.status, 3, refused.stdout + refused.stderr);
  for (const n of ['ci-ok', 'v2-rust', 'v2-sim', 'v2-worldd', 'v2-worldd-long', 'v2-worldd-edit', 'v2-wasm', 'v2-client']) assert.match(refused.stdout, new RegExp(`release.missing-check: ${n} `));
  const passed = run(['checks', sha], { ...env, QUEUED: '1' });
  assert.equal(passed.status, 0, passed.stdout + passed.stderr);
  assert.match(passed.stdout, /merge queue's ci run passed/);
  assert.match(passed.stdout, /every listed check passed/);
  // the security checks still have to pass at the head itself
  exe(join(bin, 'gh'), 'case "$*" in *check-runs*) printf "gitleaks\\n" ;; *actions/runs*) echo 1 ;; esac');
  const noScrub = run(['checks', sha], env);
  assert.equal(noScrub.status, 3);
  assert.match(noScrub.stdout, /release.missing-check: scrub-guard /);
});

test('a staged release carries the reseed, and its pre-check uses that release\'s kinds and a fresh store generation', () => {
  const bins = join(dir, 'bins'), page = join(dir, 'page'), pkg = join(dir, 'pkg'), out = join(dir, 'bundle');
  const data = join(dir, 'data'), etc = join(dir, 'etc'), lib = join(dir, 'lib');
  for (const d of [page, pkg, etc, lib]) mkdirSync(d, { recursive: true });
  const world = `${'c'.repeat(32)}-${'c'.repeat(32)}-0`;
  // Stand-ins: worldd answers `schemas` (stage's start check); deploy says what is pinned; both read a store generation
  // (#4954: they carry its refusal, 'generation-bad: '), and so does the installed supervisor.
  exe(join(bins, 'worldd'), '# generation-bad: \nexit 0');
  exe(join(bins, 'gatewayd'), 'exit 0');
  exe(join(bins, 'directoryd'), 'exit 0');
  exe(join(bins, 'deploy'), '# generation-bad: \necho 1220' + '0'.repeat(64));
  exe(join(bins, 'gateway-upgrade'), 'exit 0');
  exe(join(bins, 'world-aside'), 'echo "dry run: 3 objects of $1 would move; nothing changed"');
  exe(join(bins, 'assets-check'), 'exit 0');
  exe(join(bins, 'store-copy'), 'exit 0');
  exe(join(bins, 'templates'), 'exit 0');
  exe(join(lib, 'supervisor'), 'if [ "$1" = generation ]; then echo none; exit 0; fi; if command -v sha256sum > /dev/null; then s=$(sha256sum "$2"); else s=$(shasum -a 256 "$2"); fi; echo "1220$(echo "$s" | cut -c1-64)"');
  writeFileSync(join(page, 'index.html'), '<!doctype html>');
  writeFileSync(join(pkg, 'replica.js'), 'export function initSync() {}\n');
  writeFileSync(join(pkg, 'replica_bg.wasm'), Buffer.from([0, 0x61, 0x73, 0x6d, 1, 0, 0, 0]));
  writeFileSync(join(etc, 'cutover.env'), `WORLD="${world}"\n`);
  const folder = join(data, 'worlds/worlds', world);
  mkdirSync(folder, { recursive: true });
  writeFileSync(join(folder, 'facts.json'), '{}');
  writeFileSync(join(folder, 'world.json'), '{"entry": [1000, 2000]}');

  const client = join(dir, 'client');
  standInClient(client);
  const bundled = run(['bundle', out, sha, '0.133.1', bins, page, client, pkg]);
  assert.equal(bundled.status, 0, bundled.stdout + bundled.stderr);
  const env = { RELEASE_DATA: data, WORLDS_ROOT: join(data, 'worlds'), RESEED_DATA: data, RESEED_ETC: etc, RESEED_LIB: lib };
  const staged = run(['stage', out], env);
  assert.equal(staged.status, 0, staged.stdout + staged.stderr);
  const check = run(['reseed', sha, 'check'], env);
  assert.equal(check.status, 0, check.stdout + check.stderr);
  const rel = join(data, 'releases', sha);
  assert.match(check.stdout, new RegExp(`kind entries +${rel}/reseed/kinds \\(\\d+ entries\\)`));
  // #4837: Eden's stock and its libraries go with the release, as a world folder keeps them, and the reseed seeds with them
  assert.match(check.stdout, new RegExp(`stock +${rel}/reseed/stock/stock\\.json`));
  for (const f of ['stock.json', 'library/books.json', 'library/garments.json']) assert.ok(existsSync(join(rel, 'reseed/stock', f)), f);
  assert.match(check.stdout, /generation +the fresh world's objects under g\/\d{8}T\d{6}Z\/; the old world's \(at their keys\) stay where they are: none moves/);
  assert.match(check.stdout, /check only; nothing changed/);
  // a fresh reseed refuses while a reseed to this build is not undone, and names the label to resume
  const manifest = readFileSync(join(rel, 'manifest.json'), 'utf8');
  const built = /"name":"worldd","hash":"(1220[0-9a-f]{64})"/.exec(manifest)[1];
  mkdirSync(join(data, 'worlds/aside'), { recursive: true });
  writeFileSync(join(data, 'worlds/aside', `${world}-20261124T000000Z.reseed`), `world=${world}\nold=1220${'0'.repeat(64)}\nnew=${built}\nlabel=20261124T000000Z\n`);
  const again = run(['reseed', sha, 'check'], env);
  assert.equal(again.status, 1, again.stdout + again.stderr);
  assert.match(again.stderr, /reseed 20261124T000000Z to this build is not undone: resume it \(reseed=20261124T000000Z/);
  writeFileSync(join(data, 'worlds/aside', `${world}-20261124T000000Z.reseed`), `world=${world}\nnew=${built}\nlabel=20261124T000000Z\nundone=20261124T010000Z\n`);
  assert.equal(run(['reseed', sha, 'check'], env).status, 0, 'an undone reseed does not block a fresh one');
  // and an undone reseed is not resumed
  const resumed = run(['reseed', sha, 'check', '20261124T000000Z'], env);
  assert.equal(resumed.status, 1, resumed.stdout + resumed.stderr);
  assert.match(resumed.stderr, /reseed 20261124T000000Z was undone: start a fresh reseed instead/);
  // a label that is not one is refused before anything runs
  assert.equal(run(['reseed', sha, 'run', 'tomorrow'], env).status, 1);
  assert.equal(run(['reseed-undo', 'nope', 'check'], env).status, 2);
});

test('move: the directory and the origin go on the release once, after the worlds and the gateway, and go back when unhealthy', async () => {
  const t = join(dir, 'services'), bins = join(t, 'bins'), page = join(t, 'page'), pkg = join(t, 'pkg');
  const client = join(t, 'client'), out = join(t, 'bundle');
  for (const d of [page, pkg]) mkdirSync(d, { recursive: true });
  standInClient(client);
  // Stand-ins: deploy and gateway-upgrade say what they moved in the machine's log; directoryd is the release's.
  exe(join(bins, 'worldd'), 'exit 0');
  exe(join(bins, 'gatewayd'), 'exit 0');
  exe(join(bins, 'directoryd'), '# the release\'s directoryd');
  // FENCE_DURING: a fence file the first deploy sets, as an archive asked for while the move runs (#7498)
  // ARCHIVED_ROW: the world whose directory row the launch guard reads as archived (#7677); ROW_DURING: a world whose
  // row the first deploy marks so, as an archive asked for while the move runs
  exe(join(bins, 'deploy'), ['if [ "$1" = archived ]; then if [ "$2" = "${ARCHIVED_ROW:-}" ] || { [ -n "${ROW_DURING:-}" ] && [ -e "$LOG.row" ] && [ "$2" = "$ROW_DURING" ]; }; then echo "archived world-archived"; else echo active; fi; exit 0; fi',
    // #6586: a world ASLEEP names, deployed with --leave-asleep, is pinned and not started: it ends MovedAsleep
    'case " $* " in *" --leave-asleep "*) case " ${ASLEEP:-} " in *" $1 "*) echo "deploy $1 moved asleep" >> "$LOG"; echo MovedAsleep; exit 0 ;; esac ;; esac',
    'echo "deploy $1" >> "$LOG"; [ -z "${FENCE_DURING:-}" ] || touch "$FENCE_DURING"; [ -z "${ROW_DURING:-}" ] || touch "$LOG.row"'].join('\n'));
  exe(join(bins, 'gateway-upgrade'), 'echo "gateway-upgrade" >> "$LOG"; echo "$*" >> "$LOG.gateways"');
  exe(join(bins, 'world-aside'), 'exit 0');
  exe(join(bins, 'assets-check'), 'exit 0');
  exe(join(bins, 'store-copy'), 'exit 0');
  exe(join(bins, 'templates'), 'exit 0');
  writeFileSync(join(page, 'index.html'), '<!doctype html>');
  writeFileSync(join(pkg, 'replica.js'), 'export function initSync() {}\n');
  writeFileSync(join(pkg, 'replica_bg.wasm'), Buffer.from([0, 0x61, 0x73, 0x6d, 1, 0, 0, 0]));
  const bundled = run(['bundle', out, sha, '0.135.1', bins, page, client, pkg]);
  assert.equal(bundled.status, 0, bundled.stdout + bundled.stderr);
  for (const a of ['directoryd', 'origin\\.tar', 'units\\.tar', 'watch\\.tar', 'mcp\\.tar', 'proxy\\.tar']) assert.match(bundled.stdout, new RegExp(`  ${a} +1220`));
  // #6558: the front door's files, as frontdoor-install.sh needs them beside it
  const proxyTar = spawnSync('tar', ['-tf', join(out, 'artifacts/proxy.tar')], { encoding: 'utf8' }).stdout.split('\n').map((f) => f.replace(/^\.\//, '')).filter((f) => f && f !== '.');
  assert.deepEqual(proxyTar.sort(), ['front-paths.json', 'frontdoor-install.sh', 'moved-install.sh', 'soul-game-moved.caddy', 'souls-game.caddy']);
  const unitsDir = join(here, '../units');
  const read = (f) => readFileSync(f, 'utf8');

  // One machine: two worlds (the first's stream named in its views/world.json), the previous directoryd, origin and
  // directory unit (the origin's unit is already the release's), and systemctl and curl that write to its log. curl
  // answers the directory 401 and the origin 200, unless BAD_DIRECTORY or BAD_ORIGIN makes the release's one unhealthy.
  const machine = (name, extra = {}) => {
    const m = join(t, name), data = join(m, 'data'), lib = join(m, 'lib'), etc = join(m, 'etc'), units = join(m, 'units');
    const shim = join(m, 'shim'), log = join(m, 'log');
    for (const d of [etc, units, join(lib, 'origin')]) mkdirSync(d, { recursive: true });
    const worlds = ['a', 'b'].map((c) => `${c.repeat(32)}-${c.repeat(32)}-0`);
    for (const w of worlds) mkdirSync(join(data, 'worlds/worlds', w, 'views'), { recursive: true });
    writeFileSync(join(data, 'worlds/worlds', worlds[0], 'views/world.json'), '{"stream": "views/root/", "history": "history/"}');
    writeFileSync(join(lib, 'directoryd'), '# the previous directoryd\n');
    writeFileSync(join(lib, 'origin/origin.mjs'), '// the previous origin\n');
    writeFileSync(join(units, 'souls-directory.service'), '# the previous unit\n');
    writeFileSync(join(units, 'souls-origin.service'), readFileSync(join(unitsDir, 'souls-origin.service')));
    writeFileSync(join(etc, 'directory.args'), 'DIRECTORYD_ARGS=--listen 127.0.0.1:7999 --store /nowhere\n');
    // WATCH: the operator installed the watcher's look (its env file), a hand-made copy and unit before releases moved it
    if (extra.WATCH) {
      writeFileSync(join(etc, 'watch.env'), 'WATCH_TOKEN=test\n');
      mkdirSync(join(lib, 'watch'));
      writeFileSync(join(lib, 'watch/look.mjs'), '// the previous look\n');
      writeFileSync(join(units, 'souls-watch-look.service'), '# the previous look unit\n');
    }
    // MCP_BEFORE: a connector an earlier release moved and enabled (its copy answers its card)
    if (extra.MCP_BEFORE) {
      mkdirSync(join(lib, 'mcp'));
      writeFileSync(join(lib, 'mcp/version.env'), 'MCP_VERSION=previous\n');
      writeFileSync(join(units, 'souls-mcp.service'), '# the previous connector unit\n');
      writeFileSync(`${log}.mcp-enabled`, '');
    }
    // is-enabled answers, unlogged: each world's worldd is enabled unless DISABLED names it (worldd@<world>)
    // #6198: the connector's unit is disabled until the release enables it (then $LOG.mcp-enabled says so)
    // #6586: worldd@<world> is inactive with last exit 75 (asleep) when ASLEEP names it, else active; unlogged
    exe(join(shim, 'systemctl'), [
      'case "$1 $2" in "is-active --quiet") case $3 in worldd@*) w=${3#worldd@}; case " $ASLEEP " in *" ${w%.service} "*) exit 3 ;; esac; exit 0 ;; esac ;; esac',
      'case "$1 $2 $3 $4" in "show -p ExecMainStatus --value") w=${5#worldd@}; case " $ASLEEP " in *" ${w%.service} "*) echo 75 ;; *) echo 0 ;; esac; exit 0 ;; esac',
      'case "$1 $2" in "is-enabled souls-mcp.service") if [ -f "$LOG.mcp-enabled" ]; then echo enabled; exit 0; fi; echo disabled; exit 1 ;; esac',
      'case "$1" in is-enabled) case " $DISABLED " in *" ${2%.service} "*) echo disabled; exit 1 ;; esac; echo enabled; exit 0 ;; esac',
      'case "$1 $3" in "enable souls-mcp.service") touch "$LOG.mcp-enabled" ;; esac',
      'echo "systemctl $*" >> "$LOG"',
    ].join('\n'));
    exe(join(shim, 'curl'), [
      'for a in "$@"; do url=$a; done',
      'echo "curl $url" >> "$LOG"',
      'case $url in',
      '  */v1/account/session) if [ -n "$BAD_DIRECTORY" ] && grep -q release "$RELEASE_LIB/directoryd"; then printf 500; else printf 401; fi ;;',
      '  */ops/watch) if [ -n "$BAD_WATCH" ] && [ -f "$RELEASE_LIB/watch/watch/look.mjs" ]; then printf 000; else printf 401; fi ;;',
      '  */.well-known/mcp/server.json) if [ -n "$BAD_MCP" ] && ! { [ -f "$RELEASE_LIB/mcp/version.env" ] && grep -q previous "$RELEASE_LIB/mcp/version.env"; }; then printf 000; else printf 200; fi ;;',
      '  *) if [ -n "$BAD_ORIGIN" ] && ! grep -q previous "$RELEASE_LIB/origin/origin.mjs"; then printf 503; else printf 200; fi ;;',
      'esac',
    ].join('\n'));
    const env = { RELEASE_DATA: data, WORLDS_ROOT: join(data, 'worlds'), RELEASE_LIB: lib, RELEASE_ETC: etc, RELEASE_UNITS: units,
      RELEASE_CADDY_ETC: join(m, 'caddy'), RELEASE_HEALTH_S: '1', LOG: log, PATH: `${shim}:${process.env.PATH}`, ...extra };
    const staged = run(['stage', out], env);
    assert.equal(staged.status, 0, staged.stdout + staged.stderr);
    return { env, lib, units, worlds, rel: join(data, 'releases', sha), lines: () => read(log).trim().split('\n') };
  };

  // Healthy: both worlds and the gateway first, then one daemon-reload for the changed directory unit, then each
  // service restarted once and asked; the release's programs and units are in place and nothing is left beside them.
  const ok = machine('ok');
  // #6199: Eden registered in the world-authority map, its alias not yet set
  const okMap = join(ok.env.RELEASE_ETC, 'placement-data/authority.json');
  mkdirSync(dirname(okMap));
  writeFileSync(okMap, JSON.stringify({ format: 'souls/world-authority/1', worlds: { eden: { instance: ok.worlds[0], creator: `${'0'.repeat(32)}:1` } } }));
  const moved = run(['move', sha], ok.env);
  assert.equal(moved.status, 0, moved.stdout + moved.stderr);
  assert.deepEqual(ok.lines(), [
    `deploy ${ok.worlds[0]}`, `deploy ${ok.worlds[1]}`, 'gateway-upgrade',
    'systemctl daemon-reload', 'systemctl restart souls-directory.service', 'curl http://127.0.0.1:7999/v1/account/session',
    'systemctl restart souls-origin.service', `curl http://localhost:7320/w/${ok.worlds[0]}/views/root/pointer`,
    'systemctl daemon-reload', 'systemctl restart souls-mcp.service', 'curl http://127.0.0.1:7360/.well-known/mcp/server.json',
    'systemctl enable --quiet souls-mcp.service',
  ]);
  assert.equal(read(join(ok.lib, 'directoryd')), read(join(bins, 'directoryd')));
  assert.equal(read(join(ok.lib, 'origin/origin.mjs')), read(join(here, '../../origin/origin.mjs')));
  assert.equal(read(join(ok.units, 'souls-directory.service')), read(join(unitsDir, 'souls-directory.service')));
  assert.equal(existsSync(join(ok.lib, '.directoryd.prev')) || existsSync(join(ok.lib, '.origin.prev')), false);
  assert.match(moved.stdout, /souls-directory\.service answers 401/);
  assert.match(moved.stdout, /souls-origin\.service answers 200/);
  assert.match(moved.stdout, /the directory and the origin$/m);
  // #6558: last, the front door's files beside the library's others; no front door on this machine, nothing to compare
  assert.equal(read(join(ok.lib, 'proxy/frontdoor-install.sh')), read(join(here, '../proxy/frontdoor-install.sh')));
  assert.match(moved.stdout, /front-door: no live front door here \(\S+caddy\/sites\/soul-game\.caddy\): nothing to compare\nmoved: /);
  assert.doesNotMatch(moved.stdout, /warn: /);
  assert.match(moved.stdout, /move: no \S+watch\.env: the watcher's look is not installed on this machine/);
  // #6198: the chat-app connector, installed by its first release: its unit, the pinned client release unpacked (#7361;
  // its modules load where they are), the daemon's library and the release's version; enabled once it answered its card
  assert.match(moved.stdout, /souls-mcp\.service answers 200/);
  assert.equal(read(join(ok.units, 'souls-mcp.service')), read(join(unitsDir, 'souls-mcp.service')));
  assert.equal(read(join(ok.lib, 'mcp/app/src/mcp/server.mjs')), STAND_IN_SERVER, 'the pinned client\'s own connector (#7361)');
  // root unpacks mcp.tar and souls-mcp.service runs as souls (0.159): the client's private folders are readable by others
  for (const d of ['mcp/app', 'mcp/app/src', 'mcp/app/src/mcp']) assert.equal(statSync(join(ok.lib, d)).mode & 0o055, 0o055, d);
  assert.equal(read(join(ok.lib, 'mcp/pkg/replica.js')), read(join(pkg, 'replica.js')));
  assert.equal(read(join(ok.lib, 'mcp/version.env')), 'MCP_VERSION=0.135.1\n');
  const mcpLoads = spawnSync(process.execPath, ['--input-type=module', '-e', `const m = await import(${JSON.stringify(join(ok.lib, 'mcp/app/src/mcp/server.mjs'))}); console.log(typeof m.mcpService)`], { encoding: 'utf8' });
  assert.equal(mcpLoads.stdout.trim(), 'function', mcpLoads.stderr);
  const routes = join(t, 'routes.json'), mcpWorlds = join(t, 'mcp-worlds.json');
  writeFileSync(routes, JSON.stringify({ schema: 'souls/world-routes/1', worlds: { eden: { gateway: 'http://127.0.0.1:7330' }, gone: { gateway: 'http://127.0.0.1:7501', archived: true } } }));
  const wrote = spawnSync(process.execPath, [join(ok.lib, 'mcp/ops/proxy/mcp-worlds.mjs'), routes, mcpWorlds], { encoding: 'utf8' });
  assert.equal(wrote.status, 0, wrote.stderr);
  assert.deepEqual(JSON.parse(read(mcpWorlds)), { eden: 'ws://127.0.0.1:7330/v2/ws' }, 'each world not archived, at its own gatewayd');
  assert.equal(statSync(mcpWorlds).mode & 0o777, 0o600);
  // R13: the move gave the directory the mailbox key before it restarted it, and checked the gateways (none here)
  assert.match(read(join(ok.env.RELEASE_ETC, 'directory.args')), / --mailbox-key \S+mailbox\.key\n$/);
  assert.match(moved.stdout, /mailbox: add --mailbox-key [\s\S]*mailbox: no gateway here to check/);
  // #6535: the move adds the kept inbox after the mailbox, before the gateway (none here)
  assert.match(moved.stdout, /mailbox: add --mailbox-key [\s\S]*inbox: no gateway here\n[\s\S]*move: gateway-upgrade/);
  // #6199: the move set the Eden alias, after the mailbox and before the gateway
  assert.match(moved.stdout, /mailbox: [\s\S]*eden-alias: created: eden-2026 -> eden\n[\s\S]*move: gateway-upgrade/);
  assert.equal(JSON.parse(read(okMap)).aliases['eden-2026'], 'eden');
  // a second dispatch of the same release restarts nothing again, and leaves the alias alone
  const before = ok.lines().length;
  const again = run(['move', sha], ok.env);
  assert.equal(again.status, 0);
  assert.match(again.stdout, /eden-alias: unchanged: eden-2026 -> eden/);
  assert.equal(ok.lines().slice(before).filter((l) => l.startsWith('systemctl')).length, 0);

  // A world whose worldd unit is disabled was stopped on purpose (29 Nov): the move leaves it stopped. It is not
  // deployed (a deploy restarts the world), its gateway is not upgraded, and the move still ends moved.
  const off = machine('off');
  off.env.DISABLED = `worldd@${off.worlds[1]}`;
  const skipped = run(['move', sha], off.env);
  assert.equal(skipped.status, 0, skipped.stdout + skipped.stderr);
  assert.deepEqual(off.lines().filter((l) => l.startsWith('deploy')), [`deploy ${off.worlds[0]}`]);
  assert.doesNotMatch(read(`${off.env.LOG}.gateways`), new RegExp(off.worlds[1]));
  assert.match(skipped.stdout, new RegExp(`move: ${off.worlds[1]} stays stopped: worldd@${off.worlds[1]} is disabled`));
  assert.match(skipped.stdout, /is live on 1 worlds/);

  // #6586: a sleeper is deployed --leave-asleep, pinned and not started, and the move is green; with no canary named the
  // canary is the first awake world. A sleeping canary is restarted and watched (deployed without the flag).
  const sleepy = machine('asleep');
  sleepy.env.ASLEEP = sleepy.worlds[0];
  const slept = run(['move', sha], sleepy.env);
  assert.equal(slept.status, 0, slept.stdout + slept.stderr);
  assert.deepEqual(sleepy.lines().filter((l) => l.startsWith('deploy')), [`deploy ${sleepy.worlds[1]}`, `deploy ${sleepy.worlds[0]} moved asleep`]);
  assert.match(slept.stdout, new RegExp(`move: ${sleepy.worlds[0]} is asleep: it is moved asleep unless it is the canary`));
  assert.match(slept.stdout, new RegExp(`canary ${sleepy.worlds[1]}, then 2 worlds`));
  assert.match(slept.stdout, new RegExp(`move: 1 moved asleep \\(pinned, not started; each takes the build at its next wake\\): ${sleepy.worlds[0]}$`, 'm'));
  assert.match(slept.stdout, /is live on 2 worlds \(1 of them asleep, at their next wake\)/);
  assert.equal(read(join(sleepy.rel, 'moved', sleepy.worlds[0])), 'asleep\n');
  const woken = machine('asleep-canary');
  woken.env.ASLEEP = woken.worlds[0];
  const named = run(['move', sha, woken.worlds[0]], woken.env);
  assert.equal(named.status, 0, named.stdout + named.stderr);
  assert.deepEqual(woken.lines().filter((l) => l.startsWith('deploy')), [`deploy ${woken.worlds[0]}`, `deploy ${woken.worlds[1]}`]);

  // #7498: a world being archived carries the archive's fence, which both its units test before they start, so a
  // deploy could only fail (0.163). The move names it and leaves it, and news announces the release without it.
  const fenced = machine('fenced');
  mkdirSync(join(fenced.env.RELEASE_ETC, 'placement-data/archived'), { recursive: true });
  writeFileSync(join(fenced.env.RELEASE_ETC, 'placement-data/archived', fenced.worlds[1]), '{"format":"souls/archive-fence/1"}\n');
  const left = run(['move', sha], fenced.env);
  assert.equal(left.status, 0, left.stdout + left.stderr);
  assert.deepEqual(fenced.lines().filter((l) => l.startsWith('deploy')), [`deploy ${fenced.worlds[0]}`]);
  assert.doesNotMatch(read(`${fenced.env.LOG}.gateways`), new RegExp(fenced.worlds[1]));
  assert.match(left.stdout, new RegExp(`move: ${fenced.worlds[1]} left as it is: its archive fence is set`));
  const told = run(['news', sha, '0.0', 'https://example.invalid/r', '2026-12-10'], fenced.env);
  assert.equal(told.status, 0, told.stdout + told.stderr);
  assert.match(told.stdout, /news: one entry/);
  // An archive asked for while the move runs: the fence is checked again just before each deploy, and the world's
  // gateway is not upgraded either.
  const during = machine('fenced-during', { FENCE_DURING: '' });
  const fence = join(during.env.RELEASE_ETC, 'placement-data/archived', during.worlds[1]);
  mkdirSync(dirname(fence), { recursive: true });
  const mid = run(['move', sha], { ...during.env, FENCE_DURING: fence });
  assert.equal(mid.status, 0, mid.stdout + mid.stderr);
  assert.deepEqual(during.lines().filter((l) => l.startsWith('deploy')), [`deploy ${during.worlds[0]}`]);
  assert.match(mid.stdout, new RegExp(`move: ${during.worlds[1]} left as it is: its archive fence is set .*\\(set during the move\\)`));
  assert.doesNotMatch(read(`${during.env.LOG}.gateways`), new RegExp(during.worlds[1]));

  // #7717: a world in a restart loop (it serves, then is killed, again and again: 0.167's held world) answers a probe in
  // one window and not the next. Its supervisor's restart record holds 3 failed exits in the last 10 minutes: the move
  // leaves it as it is, named, its gateway not upgraded, and goes on; news names it. The other world's record holds
  // only old failures and planned stops: it is deployed as ever.
  const loop = machine('looping');
  const health = join(loop.env.WORLDS_ROOT, 'health'), now = Date.now();
  mkdirSync(health, { recursive: true });
  const lines = (...l) => l.map(([ago, what]) => `${now - ago * 1000} ${what}\n`).join('');
  writeFileSync(join(health, `${loop.worlds[1]}.log`), lines([300, 'start'], [295, 'ready'], [230, 'exit oom-kill (killed KILL)'], [195, 'start'], [190, 'ready'],
    [125, 'exit oom-kill (killed KILL)'], [90, 'start'], [85, 'ready'], [20, 'exit oom-kill (killed KILL)']));
  writeFileSync(join(health, `${loop.worlds[0]}.log`), lines([7200, 'exit crashed'], [7000, 'exit crashed'], [6900, 'exit crashed'], [6800, 'start'], [6790, 'ready'], [60, 'stop'], [59, 'start'], [55, 'ready']));
  const looped = run(['move', sha], loop.env);
  assert.equal(looped.status, 0, looped.stdout + looped.stderr);
  assert.deepEqual(loop.lines().filter((l) => l.startsWith('deploy')), [`deploy ${loop.worlds[0]}`]);
  assert.match(looped.stdout, new RegExp(`move: ${loop.worlds[1]} left as it is: restarting in a loop \\(3 failed exits in the last 10 min\\)`));
  assert.doesNotMatch(looped.stdout, new RegExp(`move: ${loop.worlds[0]} left as it is`));
  assert.doesNotMatch(read(`${loop.env.LOG}.gateways`), new RegExp(loop.worlds[1]));
  assert.match(read(`${loop.env.LOG}.gateways`), new RegExp(loop.worlds[0]));
  assert.match(looped.stdout, /is live on 1 worlds/);
  const loopNews = run(['news', sha, '0.0', 'https://example.invalid/r', '2026-12-10'], loop.env);
  assert.equal(loopNews.status, 0, loopNews.stdout + loopNews.stderr);
  assert.match(loopNews.stdout, new RegExp(`news: ${loop.worlds[1]} left as it is: restarting in a loop`));

  // #7677: a world whose directory row is archiving or archived with no fence (an archive that failed after the row
  // changed, 0.166) still serves, but the launch guard refuses every restart: the move leaves it as it is, its gateway
  // not upgraded, the other worlds move, and news announces the release without it, naming it.
  const row = machine('archive-row', { ARCHIVED_ROW: '' });
  const rowLeft = run(['move', sha], { ...row.env, ARCHIVED_ROW: row.worlds[1] });
  assert.equal(rowLeft.status, 0, rowLeft.stdout + rowLeft.stderr);
  assert.deepEqual(row.lines().filter((l) => l.startsWith('deploy')), [`deploy ${row.worlds[0]}`]);
  assert.match(rowLeft.stdout, new RegExp(`move: ${row.worlds[1]} left as it is: its directory row is archived or being archived`));
  assert.doesNotMatch(read(`${row.env.LOG}.gateways`), new RegExp(row.worlds[1]));
  assert.match(rowLeft.stdout, /is live on 1 worlds/);
  const rowNews = run(['news', sha, '0.0', 'https://example.invalid/r', '2026-12-10'], { ...row.env, ARCHIVED_ROW: row.worlds[1] });
  assert.equal(rowNews.status, 0, rowNews.stdout + rowNews.stderr);
  assert.match(rowNews.stdout, new RegExp(`news: ${row.worlds[1]} left as it is: its directory row is archived`));
  // a row marked while the move runs: asked again just before each deploy
  const rowMid = machine('archive-row-during');
  const marked = run(['move', sha], { ...rowMid.env, ROW_DURING: rowMid.worlds[1] });
  assert.equal(marked.status, 0, marked.stdout + marked.stderr);
  assert.deepEqual(rowMid.lines().filter((l) => l.startsWith('deploy')), [`deploy ${rowMid.worlds[0]}`]);
  assert.match(marked.stdout, new RegExp(`move: ${rowMid.worlds[1]} left as it is: its directory row is archived .*\\(set during the move\\)`));
  assert.doesNotMatch(read(`${rowMid.env.LOG}.gateways`), new RegExp(rowMid.worlds[1]));

  // #7527: a world whose socket does not answer before the move is dead on any build (0.164): it is left as it is,
  // named, its gateway not upgraded or asked, and news announces the release without it, naming it.
  const dead = machine('dead', { RELEASE_PROBE_SERVING: '1', RELEASE_SERVING_S: '1' });
  const live = await serve(join(dead.env.RELEASE_DATA, 'run'), [dead.worlds[0]]);
  try {
    const passed = run(['move', sha], dead.env);
    assert.equal(passed.status, 0, passed.stdout + passed.stderr);
    assert.deepEqual(dead.lines().filter((l) => l.startsWith('deploy')), [`deploy ${dead.worlds[0]}`]);
    assert.match(passed.stdout, new RegExp(`move: ${dead.worlds[1]} left as it is: not serving before the move`));
    assert.doesNotMatch(read(`${dead.env.LOG}.gateways`), new RegExp(dead.worlds[1]));
    assert.match(passed.stdout, /is live on 1 worlds/);
    const named = run(['news', sha, '0.0', 'https://example.invalid/r', '2026-12-10'], dead.env);
    assert.equal(named.status, 0, named.stdout + named.stderr);
    assert.match(named.stdout, new RegExp(`news: ${dead.worlds[1]} left as it is: not serving before the move`));
    assert.match(named.stdout, /news: one entry/);
    // the dead world as the named canary: the move refuses, and says why
    const deadCanary = run(['move', sha, dead.worlds[1]], dead.env);
    assert.equal(deadCanary.status, 3, deadCanary.stdout + deadCanary.stderr);
    assert.match(deadCanary.stdout, /refused: release\.canary-not-serving/);
  } finally { live.kill(); }

  // An unhealthy directory: its previous program and unit go back, it is restarted on them, and the release stops
  // before the origin.
  const bad = machine('bad-directory', { BAD_DIRECTORY: '1' });
  const refused = run(['move', sha], bad.env);
  assert.equal(refused.status, 3, refused.stdout + refused.stderr);
  assert.match(refused.stdout, /refused: release\.directory-unhealthy: souls-directory\.service answered 500, not 401, on 1220[0-9a-f]{12}…; back on its previous program it answers 401/);
  assert.equal(read(join(bad.lib, 'directoryd')), '# the previous directoryd\n');
  assert.equal(read(join(bad.units, 'souls-directory.service')), '# the previous unit\n');
  assert.deepEqual(bad.lines().filter((l) => l.startsWith('systemctl')), [
    'systemctl daemon-reload', 'systemctl restart souls-directory.service', 'systemctl daemon-reload', 'systemctl restart souls-directory.service',
  ]);
  assert.equal(existsSync(join(bad.rel, 'moved/directory')), false);

  // An unhealthy origin: the directory stays on the release; the previous origin folder goes back.
  const badOrigin = machine('bad-origin', { BAD_ORIGIN: '1' });
  const refusedOrigin = run(['move', sha], badOrigin.env);
  assert.equal(refusedOrigin.status, 3, refusedOrigin.stdout + refusedOrigin.stderr);
  assert.match(refusedOrigin.stdout, /refused: release\.origin-unhealthy: souls-origin\.service answered 503, not 200, .*answers 200/);
  assert.equal(read(join(badOrigin.lib, 'origin/origin.mjs')), '// the previous origin\n');
  assert.equal(existsSync(join(badOrigin.lib, 'origin/site.mjs')), false);
  assert.equal(read(join(badOrigin.lib, 'directoryd')), read(join(bins, 'directoryd')));
  assert.equal(existsSync(join(badOrigin.rel, 'moved/directory')), true);
  assert.equal(existsSync(join(badOrigin.rel, 'moved/origin')), false);
  // the origin's unit was already the release's: only the directory's change reloaded systemd
  assert.equal(badOrigin.lines().filter((l) => l === 'systemctl daemon-reload').length, 1);

  // M10: where the operator installed the watcher's look (its env file), each release refreshes its copy and unit, and
  // puts them back when it does not answer.
  const wanted = (lines) => lines.filter((l) => /watch/.test(l));
  const m = machine('watch', { WATCH: '1' });
  const watched = run(['move', sha], m.env);
  assert.equal(watched.status, 0, watched.stdout + watched.stderr);
  assert.deepEqual(wanted(m.lines()), ['systemctl restart souls-watch-look.service', 'curl http://127.0.0.1:8091/ops/watch']);
  assert.match(watched.stdout, /souls-watch-look\.service answers 401/);
  assert.equal(read(join(m.lib, 'watch/watch/look.mjs')), read(join(here, '../watch/look.mjs')));
  assert.equal(read(join(m.lib, 'watch/health/read.mjs')), read(join(here, '../health/read.mjs')));
  assert.equal(existsSync(join(m.lib, 'watch/look.mjs')), false, 'the hand-made copy is replaced, not kept beside');
  assert.equal(read(join(m.units, 'souls-watch-look.service')), read(join(here, '../units/souls-watch-look.service')));
  assert.match(read(join(m.units, 'souls-watch-look.service')), /ExecStart=\/usr\/bin\/node \/usr\/local\/lib\/souls\/watch\/watch\/look\.mjs /);
  // the installed copy loads where it is: its imports stay inside $LIB/watch
  const loads = spawnSync(process.execPath, ['--input-type=module', '-e', `const l = await import(${JSON.stringify(join(m.lib, 'watch/watch/look.mjs'))}); console.log(l.PATH)`], { encoding: 'utf8' });
  assert.equal(loads.stdout.trim(), '/ops/watch', loads.stderr);
  // once per release
  const seen = m.lines().length;
  assert.equal(run(['move', sha], m.env).status, 0);
  assert.deepEqual(wanted(m.lines().slice(seen)), []);

  // A look that does not answer: the previous copy and unit go back, and the release stops
  const badWatch = machine('bad-watch', { WATCH: '1', BAD_WATCH: '1' });
  const refusedWatch = run(['move', sha], badWatch.env);
  assert.equal(refusedWatch.status, 3, refusedWatch.stdout + refusedWatch.stderr);
  assert.match(refusedWatch.stdout, /refused: release\.watch-unhealthy: souls-watch-look\.service answered 000, not 401, .*answers 401/);
  assert.equal(read(join(badWatch.lib, 'watch/look.mjs')), '// the previous look\n');
  assert.equal(read(join(badWatch.units, 'souls-watch-look.service')), '# the previous look unit\n');

  // #6198: a connector whose first install does not answer its card is stopped and not enabled, after the mailbox
  // check, and the release goes on: a named warning, never its stop. A retry of the move (the same failure) ends the
  // same way: stopped, never restarted on the copy the first try left, which never passed.
  const mcpLines = (lines) => lines.filter((l) => /mcp/.test(l)).filter((l, i, all) => l !== all[i - 1]);
  const badMcp = machine('bad-mcp', { BAD_MCP: '1' });
  for (const attempt of ['first', 'retry']) {
    const before = existsSync(badMcp.env.LOG) ? badMcp.lines().length : 0;
    const warned = run(['move', sha], badMcp.env);
    assert.equal(warned.status, 0, `${attempt}: ${warned.stdout}${warned.stderr}`);
    assert.match(warned.stdout, /warn: release\.mcp-unhealthy: souls-mcp\.service answered 000, not 200, on 1220[0-9a-f]{12}…, and was never healthy here: stopped/);
    assert.match(warned.stdout, /the rest of the release stands\. Retry: rerun this move/);
    assert.ok(warned.stdout.indexOf('mailbox: ') < warned.stdout.indexOf('warn: '), `${attempt}: the connector moves after the mailbox check`);
    assert.match(warned.stdout, /^moved: /m);
    assert.deepEqual(mcpLines(badMcp.lines().slice(before)), ['systemctl restart souls-mcp.service', 'curl http://127.0.0.1:7360/.well-known/mcp/server.json', 'systemctl stop souls-mcp.service'], attempt);
  }
  assert.equal(existsSync(join(badMcp.rel, 'moved/origin')), true);
  // #6558: with front_door=install, the front door's install asks the connector first: the connector's warning is its
  // reason, nothing is installed, and the release still ends moved
  const noMcp = machine('bad-mcp-front-door', { BAD_MCP: '1', RELEASE_FRONT_DOOR: 'install' });
  const noFront = run(['move', sha], noMcp.env);
  assert.equal(noFront.status, 0, noFront.stdout + noFront.stderr);
  assert.match(noFront.stdout, /warn: release\.front-door: the chat-app connector did not move \(release\.mcp-unhealthy: souls-mcp\.service answered 000, not 200, .*\), and the front door's install asks it first: nothing changed\. Retry: rerun this move once the connector answers\nmoved: /);
  assert.equal(existsSync(join(noMcp.rel, 'moved/front-door')), false);
  assert.equal(existsSync(join(badMcp.rel, 'moved/mcp')), false);
  assert.equal(existsSync(`${badMcp.env.LOG}.mcp-enabled`), false, 'never enabled');

  // A connector that was healthy (enabled) and whose new copy does not answer: its previous copy and unit go back, it is
  // restarted on them and answers, and the release goes on with a warning.
  const prevMcp = machine('prev-mcp', { BAD_MCP: '1', MCP_BEFORE: '1' });
  const reverted = run(['move', sha], prevMcp.env);
  assert.equal(reverted.status, 0, reverted.stdout + reverted.stderr);
  assert.match(reverted.stdout, /warn: release\.mcp-unhealthy: souls-mcp\.service answered 000, not 200, on 1220[0-9a-f]{12}…; back on its previous program it answers 200/);
  assert.equal(read(join(prevMcp.lib, 'mcp/version.env')), 'MCP_VERSION=previous\n');
  assert.equal(read(join(prevMcp.units, 'souls-mcp.service')), '# the previous connector unit\n');
  assert.deepEqual(mcpLines(prevMcp.lines()), ['systemctl restart souls-mcp.service', 'curl http://127.0.0.1:7360/.well-known/mcp/server.json', 'systemctl restart souls-mcp.service', 'curl http://127.0.0.1:7360/.well-known/mcp/server.json']);
});

test('a move gives each world the page\'s body catalogue before its deploy, and the binding the page\'s catalogue folder', () => {
  const root = join(dir, 'bodies'), bins = join(root, 'bins'), page = join(root, 'page'), out = join(root, 'bundle');
  const data = join(root, 'data'), etc = join(root, 'etc'), lib = join(root, 'lib'), worlds = join(data, 'worlds/worlds');
  for (const d of [etc, lib, join(page, 'assets/bodies')]) mkdirSync(d, { recursive: true });
  const h = (c) => c.repeat(64), cat = (...hs) => JSON.stringify({ format: 'souls/bodies/1', bodies: hs.map((hash, i) => ({ preset: `p${i}`, hash, size: 'standard', height: 1000, hover: 0 })) });
  const released = cat(h('a'), h('b'));
  writeFileSync(join(page, 'assets/bodies/bodies.json'), released);
  exe(join(bins, 'worldd'), 'exit 0');
  exe(join(bins, 'gatewayd'), 'exit 0');
  exe(join(bins, 'directoryd'), 'exit 0');
  // deploy restarts the world: the stand-in says whether the world's folder held a catalogue then
  const deployed = join(root, 'deployed');
  exe(join(bins, 'deploy'), `[ "$1" != archived ] || { echo active; exit 0; }\nif [ -f "$WORLDS_ROOT/worlds/$1/bodies.json" ]; then echo "$1 has" >> "${deployed}"; else echo "$1 none" >> "${deployed}"; fi`);
  exe(join(bins, 'gateway-upgrade'), 'exit 0');
  exe(join(bins, 'world-aside'), 'exit 0');
  exe(join(bins, 'assets-check'), 'exit 0');
  exe(join(bins, 'store-copy'), 'exit 0');
  exe(join(bins, 'templates'), 'exit 0');
  const client = join(root, 'client'), pkg = join(root, 'pkg');
  standInClient(client);
  mkdirSync(pkg, { recursive: true });
  // none: no catalogue; fork: none, and a fork's boot pins it; older: one the release's admits; other: one with a body
  // the release's lacks
  const world = (name, meta, bodies) => {
    mkdirSync(join(worlds, name), { recursive: true });
    writeFileSync(join(worlds, name, 'world.json'), meta);
    if (bodies) writeFileSync(join(worlds, name, 'bodies.json'), bodies);
  };
  world('none', '{"format":"souls/world/1"}');
  world('fork', '{"format":"souls/world/1","fork":true}');
  world('older', '{"format":"souls/world/1"}', cat(h('a')));
  world('other', '{"format":"souls/world/1"}', cat(h('c')));
  writeFileSync(join(etc, 'cutover-binding.json'), JSON.stringify({ schema: 'souls/cutover-binding/2', worlds: [
    { oldWorldId: 'eden-1', canonicalSlug: 'eden', routesFile: '/r.json', clientDir: '/c' },
    { oldWorldId: 'lab-1', canonicalSlug: 'lab', routesFile: '/r.json', clientDir: '/c', v2Bodies: '/elsewhere/' }] }, null, 2));
  writeFileSync(join(pkg, 'replica.js'), 'export function initSync() {}\n');   // #6198: mcp.tar carries the daemon's library
  const bundled = run(['bundle', out, sha, '0.135', bins, page, client, pkg]);
  assert.equal(bundled.status, 0, bundled.stdout + bundled.stderr);
  // the directory and origin step has its own test
  const env = { RELEASE_DATA: data, WORLDS_ROOT: join(data, 'worlds'), RELEASE_LIB: lib, RELEASE_ETC: etc, RELEASE_SERVICES: '' };
  const staged = run(['stage', out], env);
  assert.equal(staged.status, 0, staged.stdout + staged.stderr);
  const moved = run(['move', sha, 'none'], env);
  assert.equal(moved.status, 0, moved.stdout + moved.stderr);
  const read = (...p) => readFileSync(join(...p), 'utf8');
  assert.equal(read(worlds, 'none/bodies.json'), released);
  assert.equal(read(worlds, 'older/bodies.json'), released);
  assert.equal(read(worlds, 'other/bodies.json'), cat(h('c')));
  assert.throws(() => read(worlds, 'fork/bodies.json'));
  assert.deepEqual(read(deployed).trim().split('\n').sort(), ['fork none', 'none has', 'older has', 'other has']);
  assert.match(moved.stdout, /bodies: other keeps its own catalogue \(this release's does not admit every body it does\)/);
  const binding = JSON.parse(read(etc, 'cutover-binding.json'));
  assert.equal(binding.worlds[0].bodiesDir, join(lib, 'web/assets/bodies'));
  assert.equal(binding.worlds[1].bodiesDir, undefined, 'a world that names its catalogue keeps it');
  assert.equal(read(lib, 'web/assets/bodies/bodies.json'), released);
  assert.match(moved.stdout, /bodies: the binding serves .* for eden; 1 already named a catalogue/);
  // #6530: the move puts every world's stream on the CDN, site-wide, with no hand step
  assert.equal(binding.streamOriginDefault, 'https://stream.soul.game');
  assert.match(moved.stdout, /stream: every world now reads its stream from https:\/\/stream\.soul\.game/);
  // the release's own appearance step (#6798), run from the staged release; these worlds have no route, so each keeps its binding
  assert.match(moved.stdout, /appearance: eden keeps its binding: ENOENT\nappearance: lab keeps its binding: ENOENT/);
  // again: nothing changes
  assert.match(run(['bodies', 'binding'], env).stdout, /for no other world; 2 already named a catalogue/);
  const pageHash = /"name":"page.tar","hash":"(1220[0-9a-f]{64})"/.exec(read(data, 'releases', sha, 'manifest.json'))[1];
  assert.match(run(['bodies', 'worlds', join(data, 'worlds/builds', pageHash, 'page.tar')], env).stdout, /bodies: none has this release's catalogue/);
});

test('#6530: stream binding sets the site-wide stream CDN on a binding that has none, keeps the owner\'s off and any world\'s own', () => {
  const etc = join(dir, 'stream-etc'), file = join(etc, 'cutover-binding.json'), env = { RELEASE_ETC: etc };
  const read = () => JSON.parse(readFileSync(file, 'utf8')), CDN = 'https://stream.soul.game';
  mkdirSync(etc, { recursive: true });
  assert.match(run(['stream', 'binding'], env).stdout, /stream: no cutover binding at/);
  // the one world's binding, as installed: the setting goes on its top level, where the launcher reads it
  const eden = { oldWorldId: 'eden-1', canonicalSlug: 'eden', routesFile: '/r.json', clientDir: '/c', v2StreamOrigin: CDN };
  writeFileSync(file, JSON.stringify(eden), { mode: 0o640 });
  const set = run(['stream', 'binding'], env);
  assert.equal(set.status, 0, set.stderr);
  assert.match(set.stdout, /stream: every world now reads its stream from https:\/\/stream\.soul\.game, but one switched off by name/);
  assert.deepEqual(read(), { ...eden, streamOriginDefault: CDN });
  assert.equal(statSync(file).mode & 0o777, 0o640, 'the file keeps its mode');
  assert.match(run(['stream', 'binding'], env).stdout, /already reads its stream from https:\/\/stream\.soul\.game/);
  // the owner's off (stream-cdn-switch.mjs --default off writes false) is kept, and so is a world's own false
  const off = { schema: 'souls/cutover-binding/2', worlds: [eden, { ...eden, oldWorldId: 'mars-1', canonicalSlug: 'mars', v2StreamOrigin: false }], streamOriginDefault: false };
  writeFileSync(file, JSON.stringify(off));
  assert.match(run(['stream', 'binding'], env).stdout, /keeps every world on its own origin/);
  assert.deepEqual(read(), off);
  writeFileSync(file, '{ not json');
  const bad = run(['stream', 'binding'], env);
  assert.equal(bad.status, 0, 'an unreadable binding never stops a move');
  assert.match(bad.stdout, /could not be read; it is unchanged/);
  assert.equal(readFileSync(file, 'utf8'), '{ not json');
});

test('mailbox: plan shows, apply makes the key once (0600) and adds only the missing flags, a second apply changes nothing', () => {
  const etc = join(dir, 'mailbox-etc'), key = join(etc, 'mailbox.key'), env = { RELEASE_ETC: etc, RELEASE_ACCOUNT: 'nobody-here' };
  const read = (f) => readFileSync(f, 'utf8');
  mkdirSync(etc, { recursive: true });
  assert.match(run(['mailbox', 'plan'], env).stdout, /no directory here .*nothing to set\nchanged: *\n?$/);
  writeFileSync(join(etc, 'directory.args'), 'DIRECTORYD_ARGS="--listen 127.0.0.9:7310 --store /s"\n');
  writeFileSync(join(etc, 'gateway-a.env'), 'GATEWAYD_ARGS=--listen 127.0.0.1:7500 --view-key /v\n', { mode: 0o640 });
  writeFileSync(join(etc, 'gateway-b.env'), 'GATEWAYD_ARGS=--listen 127.0.0.1:7501 --mailbox 127.0.0.1:1 --view-key /v\n');
  const plan = run(['mailbox', 'plan'], env);
  assert.equal(plan.status, 0, plan.stderr);
  assert.match(plan.stdout, /would make .*mailbox\.key \(a new key, 0600\)/);
  assert.match(plan.stdout, /^changed: key directory a b$/m);
  assert.equal(existsSync(key), false, 'a plan changes nothing');
  assert.doesNotMatch(read(join(etc, 'directory.args')), /mailbox/);
  const applied = run(['mailbox', 'apply'], env);
  assert.equal(applied.status, 0, applied.stderr);
  assert.match(read(key), /^[0-9a-f]{64}$/);
  assert.equal(statSync(key).mode & 0o777, 0o600);
  assert.equal(read(join(etc, 'directory.args')), `DIRECTORYD_ARGS="--listen 127.0.0.9:7310 --store /s --mailbox-key ${key}"\n`, 'inside its quotes');
  assert.equal(read(join(etc, 'gateway-a.env')), `GATEWAYD_ARGS=--listen 127.0.0.1:7500 --view-key /v --mailbox 127.0.0.9:7310 --mailbox-key ${key}\n`, 'the directory\'s own address');
  assert.equal(read(join(etc, 'gateway-b.env')), `GATEWAYD_ARGS=--listen 127.0.0.1:7501 --mailbox 127.0.0.1:1 --view-key /v --mailbox-key ${key}\n`, 'a flag already there is kept');
  assert.equal(statSync(join(etc, 'gateway-a.env')).mode & 0o777, 0o640, 'the file keeps its mode');
  const first = read(key), again = run(['mailbox', 'apply'], env);
  assert.match(again.stdout, /already have it\nchanged: *\n?$/);
  assert.equal(read(key), first, 'the key is never made again');
  // the check, with no gateway to ask, says so and passes
  rmSync(join(etc, 'gateway-a.env')); rmSync(join(etc, 'gateway-b.env'));
  const checked = run(['mailbox', 'check'], env);
  assert.equal(checked.status, 0, checked.stderr);
  assert.match(checked.stdout, /no gateway here to check/);
  // A world stopped on purpose (its worldd unit disabled, 29 Nov) is not asked: the move leaves it stopped, so its
  // gateway cannot answer. Every other gateway still must accept (here none answers on port 1).
  const shim = join(dir, 'mailbox-shim'), viewKey = join(etc, 'view.key');
  exe(join(shim, 'systemctl'), 'case "$1" in is-enabled) case " $DISABLED " in *" ${2%.service} "*) echo disabled; exit 1 ;; esac; echo enabled ;; esac');
  writeFileSync(viewKey, `${'0'.repeat(64)}\n`);
  for (const w of ['a', 'b']) writeFileSync(join(etc, `gateway-${w}.env`), `GATEWAYD_ARGS=--listen 127.0.0.1:1 --view-key ${viewKey}\n`);
  const shimmed = { ...env, PATH: `${shim}:${process.env.PATH}` };
  const oneOff = run(['mailbox', 'check'], { ...shimmed, DISABLED: 'worldd@a' });
  assert.equal(oneOff.status, 1, 'b is enabled and does not answer');
  assert.match(oneOff.stdout, /mailbox: a: not asked, stopped on purpose \(worldd@a is disabled\)/);
  assert.match(oneOff.stdout, /mailbox: b: an owner send was not accepted \(not-reachable\)/);
  assert.doesNotMatch(oneOff.stderr, /RangeError/, 'a socket that fails ends once');
  // #6586: gateways here and none asked is no check: it fails, named
  const bothOff = run(['mailbox', 'check'], { ...shimmed, DISABLED: 'worldd@a worldd@b' });
  assert.equal(bothOff.status, 1, bothOff.stdout + bothOff.stderr);
  assert.match(bothOff.stdout, /mailbox: b: not asked, stopped on purpose/);
  assert.match(bothOff.stdout, /mailbox: no gateway was asked: every world here was set aside$/m);
  // #7498: a world whose archive fence is set is not asked either, and the check says so
  mkdirSync(join(etc, 'placement-data/archived'), { recursive: true });
  writeFileSync(join(etc, 'placement-data/archived/b'), '{}\n');
  const fencedOff = run(['mailbox', 'check'], { ...shimmed, DISABLED: 'worldd@a' });
  assert.equal(fencedOff.status, 1, fencedOff.stdout + fencedOff.stderr);
  assert.match(fencedOff.stdout, /mailbox: b: not asked, its archive fence is set \(archived, or being archived\)/);
  assert.match(fencedOff.stdout, /mailbox: no gateway was asked/);
  rmSync(join(etc, 'placement-data/archived/b'));
  // #6586: a world asleep is not asked, save the move's canary: an all-asleep machine still asks its canary
  exe(join(shim, 'systemctl'), ['case "$1" in is-enabled) echo enabled; exit 0 ;; is-active) exit 3 ;;',
    '  show) w=${5#worldd@}; case " $ASLEEP " in *" ${w%.service} "*) echo 75 ;; *) echo 0 ;; esac ;; esac'].join('\n'));
  const allAsleep = run(['mailbox', 'check'], { ...shimmed, ASLEEP: 'a b' });
  assert.equal(allAsleep.status, 1, allAsleep.stdout + allAsleep.stderr);
  assert.match(allAsleep.stdout, /mailbox: a: not asked, asleep[\s\S]*mailbox: b: not asked, asleep[\s\S]*no gateway was asked/);
  const canaryAsked = run(['mailbox', 'check'], { ...shimmed, ASLEEP: 'a b', RELEASE_CANARY: 'a' });
  assert.match(canaryAsked.stdout, /mailbox: a: an owner send was not accepted \(not-reachable\)/, 'the canary is asked, asleep or not');
  assert.match(canaryAsked.stdout, /mailbox: b: not asked, asleep/);
  assert.doesNotMatch(canaryAsked.stdout, /no gateway was asked/);
});

test('inbox: plan names each gateway file without --inbox-dir and changes nothing; apply adds it once, last; a placed world is left alone and still resumes', () => {
  const root = join(dir, 'inbox-root'), etc = join(root, 'etc/souls'), env = { RELEASE_ETC: etc };
  const read = (f) => readFileSync(f, 'utf8');
  const place = (name) => spawnSync('bash', [join(here, '..', 'place-world.sh'), '--configuration-only', '--instance', name, '--port', '7500', '--resume'], { encoding: 'utf8', env: { ...process.env, PLACE_ROOT: root } });
  const fresh = `${'a'.repeat(32)}-${'1'.repeat(32)}-0`, old = `${'b'.repeat(32)}-${'2'.repeat(32)}-0`;
  assert.match(run(['inbox', 'plan'], env).stdout, /no gateway here\nchanged: *\n?$/);
  for (const w of [fresh, old]) { const p = place(w); assert.equal(p.status, 0, p.stderr); }
  const freshFile = join(etc, `gateway-${fresh}.env`), oldFile = join(etc, `gateway-${old}.env`), placed = read(oldFile), freshText = read(freshFile);
  assert.match(placed, new RegExp(` --inbox-dir /var/lib/souls/worlds/worlds/${old}/inbox\n$`), 'place-world.sh writes it last');
  // a world placed before #6535: the same line without the flag; and a file with no tokens to place it beside
  writeFileSync(oldFile, placed.replace(/ --inbox-dir \S+\n$/, '\n')); chmodSync(oldFile, 0o640);
  writeFileSync(join(etc, 'gateway-odd.env'), 'GATEWAYD_ARGS=--listen 127.0.0.1:7502\n');
  const before = read(oldFile), plan = run(['inbox', 'plan'], env);
  assert.equal(plan.status, 0, plan.stderr);
  assert.match(plan.stdout, new RegExp(`inbox: would add --inbox-dir /var/lib/souls/worlds/worlds/${old}/inbox to \\S+gateway-${old}\\.env`));
  assert.match(plan.stdout, /gateway-odd\.env has no --tokens; left as it is/);
  assert.match(plan.stdout, new RegExp(`^changed: ${old}$`, 'm'), 'only the file without it');
  assert.equal(read(oldFile), before, 'a plan changes nothing');
  const applied = run(['inbox', 'apply'], env);
  assert.equal(applied.status, 0, applied.stderr);
  assert.match(applied.stdout, new RegExp(`^changed: ${old}$`, 'm'));
  assert.equal(read(oldFile), placed, 'apply adds the flag at the end: the line place-world.sh writes');
  assert.equal(statSync(oldFile).mode & 0o777, 0o640, 'the file keeps its mode');
  assert.equal(read(freshFile), freshText, 'a world placed with the flag is left alone');
  assert.equal(read(join(etc, 'gateway-odd.env')), 'GATEWAYD_ARGS=--listen 127.0.0.1:7502\n');
  const again = run(['inbox', 'apply'], env);
  assert.match(again.stdout, /every gateway already has --inbox-dir\nchanged: *\n?$/);
  assert.equal(read(oldFile), placed, 'a second apply changes nothing');
  const resumed = place(old);
  assert.equal(resumed.status, 0, `place-world.sh --resume accepts the file apply changed: ${resumed.stderr}`);
});

test('eden-alias: created, unchanged, a stale one of Eden\'s replaced, one held by another world refused; plan changes nothing', () => {
  const etc = join(dir, 'alias-etc'), map = join(etc, 'placement-data/authority.json'), env = { RELEASE_ETC: etc };
  const inst = (c) => `${c.repeat(32)}-${c.repeat(32)}-0`, creator = `${'0'.repeat(32)}:1`;
  const put = (aliases) => writeFileSync(map, JSON.stringify({ format: 'souls/world-authority/1', worldsRoot: '/w',
    worlds: { eden: { instance: inst('e'), creator }, garden: { instance: inst('9'), creator } }, ...(aliases ? { aliases } : {}) }));
  const aliases = () => JSON.parse(readFileSync(map, 'utf8')).aliases;
  mkdirSync(dirname(map), { recursive: true });
  // no map on this machine: nothing to set
  assert.match(run(['eden-alias', 'plan'], env).stdout, /eden-alias: no world-authority map here .*: nothing to set/);

  // create: a plan says so and writes nothing; apply writes it, keeping the file's mode
  put();
  chmodSync(map, 0o640);
  const bytes = readFileSync(map, 'utf8');
  const plan = run(['eden-alias', 'plan'], env);
  assert.equal(plan.status, 0, plan.stdout + plan.stderr);
  assert.equal(plan.stdout, 'eden-alias: would be created: eden-2026 -> eden\n');
  assert.equal(readFileSync(map, 'utf8'), bytes);
  const created = run(['eden-alias', 'apply'], env);
  assert.equal(created.stdout, 'eden-alias: created: eden-2026 -> eden\n');
  assert.deepEqual(aliases(), { 'eden-2026': 'eden' });
  assert.equal(statSync(map).mode & 0o777, 0o640);
  assert.deepEqual(readdirSync(dirname(map)), ['authority.json']);

  // unchanged: a correct entry is left alone, byte for byte
  const same = readFileSync(map, 'utf8'), kept = run(['eden-alias', 'apply'], env);
  assert.equal(kept.stdout, 'eden-alias: unchanged: eden-2026 -> eden\n');
  assert.equal(readFileSync(map, 'utf8'), same);

  // stale, the same world: Eden named by its instance, or a name the map no longer holds; other aliases are kept
  for (const [was, why] of [[inst('e'), 'eden by another key'], ['eden-old', 'nothing the map holds']]) {
    put({ 'eden-2026': was, 'old-garden': 'garden' });
    const p = run(['eden-alias', 'plan'], env);
    assert.equal(p.stdout, `eden-alias: would be replaced: eden-2026 -> eden (was "${was}": ${why})\n`);
    assert.equal(aliases()['eden-2026'], was);
    const replaced = run(['eden-alias', 'apply'], env);
    assert.equal(replaced.status, 0);
    assert.equal(replaced.stdout, `eden-alias: replaced: eden-2026 -> eden (was "${was}": ${why})\n`);
    assert.deepEqual(aliases(), { 'eden-2026': 'eden', 'old-garden': 'garden' });
  }

  // held by another world (by its name, its instance or its alias), or the alias is a world's own name or instance:
  // refused by name, exit 3, the map unchanged, by plan and apply alike
  for (const [aliasesNow, name, want] of [
    [{ 'eden-2026': 'garden' }, 'eden-2026', /eden-2026 -> garden, the world garden/],
    [{ 'eden-2026': inst('9') }, 'eden-2026', /the world garden/],
    [{ 'eden-2026': 'old-garden', 'old-garden': 'garden' }, 'eden-2026', /the world garden/],
    [undefined, 'garden', /garden is the world garden/],
    [undefined, inst('9'), /is the instance of the world garden/],
  ]) {
    put(aliasesNow);
    const before = readFileSync(map, 'utf8');
    for (const act of ['plan', 'apply']) {
      const held = run(['eden-alias', act], { ...env, RELEASE_EDEN_ALIAS: name });
      assert.equal(held.status, 3, held.stdout + held.stderr);
      assert.match(held.stdout, /^eden-alias: held: /);
      assert.match(held.stdout, want);
      assert.match(held.stdout, /the map is unchanged\n$/);
      assert.equal(readFileSync(map, 'utf8'), before);
    }
  }

  // Eden is the world cutover.env's SLUG names; one the map does not hold is refused, as is a map that is not one
  put();
  writeFileSync(join(etc, 'cutover.env'), 'SLUG=garden\nWORLD=x\n');
  assert.match(run(['eden-alias', 'apply'], env).stdout, /eden-alias: created: eden-2026 -> garden\n/);
  writeFileSync(join(etc, 'cutover.env'), 'SLUG="paradise"\n');
  const noEden = run(['eden-alias', 'apply'], env);
  assert.equal(noEden.status, 3);
  assert.match(noEden.stdout, /eden-alias: no-eden: paradise is not in the map/);
  writeFileSync(map, '{"format":"something else"}');
  assert.match(run(['eden-alias', 'plan'], env).stdout, /eden-alias: invalid: /);
  // the directory's own map, when directory.env names one
  const own = join(etc, 'own-authority.json');
  writeFileSync(own, JSON.stringify({ format: 'souls/world-authority/1', worlds: { paradise: { instance: inst('e'), creator } } }));
  writeFileSync(join(etc, 'directory.env'), `DIRECTORYD_AUTHORITY_MAP=${own}\n`);
  assert.match(run(['eden-alias', 'apply'], env).stdout, /eden-alias: created: eden-2026 -> paradise\n/);
});

test('entries: plan lists each world\'s changes and changes nothing; the move stages a world\'s just before its deploy, which takes them, and a failed deploy leaves none', () => {
  const root = join(dir, 'entries'), bins = join(root, 'bins'), page = join(root, 'page'), out = join(root, 'bundle');
  const data = join(root, 'data'), etc = join(root, 'etc'), lib = join(root, 'lib'), worlds = join(data, 'worlds/worlds');
  for (const d of [etc, lib, page]) mkdirSync(d, { recursive: true });
  writeFileSync(join(page, 'index.html'), '<!doctype html>');
  // Stand-in worldd: `entries plan|stage --dir <w> --kinds <k>` says it changes the humanoid, and stage writes "new"
  // as <w>/entries.next. Stand-in deploy: records what it rehearses on and, unless FAIL_DEPLOY, swaps it in as the
  // real one does between the pin and the restart.
  exe(join(bins, 'worldd'), [
    'case "$1" in schemas) exit 0 ;; entries) ;; *) exit 1 ;; esac',
    '[ -d "$6/body" ] || exit 1',
    'echo "ride: a ride line the world prints"',
    'echo "entries: ${4##*/}: change eden:humanoid aaaaaaaaaaaa..bbbbbbbbbbbb (eden.humanoid.json)"',
    'if [ "$2" = stage ]; then mkdir -p "$4/entries.next"; echo new > "$4/entries.next/eden.humanoid.json"; echo "entries: ${4##*/}: 1 staged, 0 unchanged"; fi',
  ].join('\n'));
  exe(join(bins, 'gatewayd'), 'exit 0');
  exe(join(bins, 'directoryd'), 'exit 0');
  const deployed = join(root, 'deployed');
  exe(join(bins, 'deploy'), [
    '[ "$1" != archived ] || { echo active; exit 0; }',
    'f="$WORLDS_ROOT/worlds/$1"',
    `if [ -d "$f/entries.next" ]; then echo "$1 rehearsed $(cat "$f/entries.next/eden.humanoid.json")" >> "${deployed}"; else echo "$1 rehearsed own" >> "${deployed}"; fi`,
    '[ -z "$FAIL_DEPLOY" ] || exit 1',
    'if [ -d "$f/entries.next" ]; then mv "$f/entries" "$f/entries.before"; mv "$f/entries.next" "$f/entries"; fi',
  ].join('\n'));
  exe(join(bins, 'gateway-upgrade'), 'exit 0');
  exe(join(bins, 'world-aside'), 'exit 0');
  exe(join(bins, 'assets-check'), 'exit 0');
  exe(join(bins, 'store-copy'), 'exit 0');
  exe(join(bins, 'templates'), 'exit 0');
  const client = join(root, 'client'), pkg = join(root, 'pkg');
  standInClient(client);
  mkdirSync(pkg, { recursive: true });
  for (const w of ['none', 'up']) {
    mkdirSync(join(worlds, w), { recursive: true });
    writeFileSync(join(worlds, w, 'world.json'), '{"format":"souls/world/1"}');
  }
  mkdirSync(join(worlds, 'up/entries'));
  writeFileSync(join(worlds, 'up/entries/eden.humanoid.json'), 'old\n');
  // a stale staging in a world with no entries is never taken
  mkdirSync(join(worlds, 'none/entries.next'));
  writeFileSync(join(pkg, 'replica.js'), 'export function initSync() {}\n');   // #6198: mcp.tar carries the daemon's library
  const bundled = run(['bundle', out, sha, '0.136.1', bins, page, client, pkg]);
  assert.equal(bundled.status, 0, bundled.stdout + bundled.stderr);
  const env = { RELEASE_DATA: data, WORLDS_ROOT: join(data, 'worlds'), RELEASE_LIB: lib, RELEASE_ETC: etc, RELEASE_SERVICES: '' };
  const staged = run(['stage', out], env);
  assert.equal(staged.status, 0, staged.stdout + staged.stderr);
  const read = (...p) => readFileSync(join(...p), 'utf8');

  const plan = run(['entries', 'plan', sha], env);
  assert.equal(plan.status, 0, plan.stdout + plan.stderr);
  assert.match(plan.stdout, /^entries: none: kept: no entries$/m);
  assert.match(plan.stdout, /^entries: up: change eden:humanoid aaaaaaaaaaaa\.\.bbbbbbbbbbbb/m);
  assert.doesNotMatch(plan.stdout, /ride:/, 'the build\'s own lines are left out');
  assert.equal(read(worlds, 'up/entries/eden.humanoid.json'), 'old\n', 'a plan changes nothing');
  assert.equal(existsSync(join(worlds, 'up/entries.next')), false, 'a plan stages nothing');

  // A failed deploy leaves the world's own entries and nothing staged.
  const failed = run(['move', sha, 'up'], { ...env, FAIL_DEPLOY: '1' });
  assert.equal(failed.status, 3, failed.stdout + failed.stderr);
  assert.match(failed.stdout, /entries: up: 1 staged, 0 unchanged\nmove: deploy up \(the canary\)/);
  assert.equal(read(worlds, 'up/entries/eden.humanoid.json'), 'old\n');
  assert.equal(existsSync(join(worlds, 'up/entries.next')), false);
  assert.deepEqual(read(deployed).trim().split('\n'), ['up rehearsed new'], 'the deploy rehearsed the release\'s entries');

  rmSync(deployed);
  const moved = run(['move', sha, 'up'], env);
  assert.equal(moved.status, 0, moved.stdout + moved.stderr);
  assert.deepEqual(read(deployed).trim().split('\n'), ['up rehearsed new', 'none rehearsed own']);
  assert.equal(read(worlds, 'up/entries/eden.humanoid.json'), 'new\n', 'the deploy took them');
  assert.equal(read(worlds, 'up/entries.before/eden.humanoid.json'), 'old\n', 'the world\'s own kept beside them');
});

test('rollback refuses a build from before #4954 for a world on a store generation, and takes back every other world', () => {
  const m = join(dir, 'rollback'), data = join(m, 'data'), root = join(data, 'worlds'), log = join(m, 'log');
  const [from, to, toOld] = ['f', '7', '0'].map((c) => `1220${c.repeat(64)}`);
  const [fresh, kept] = ['c', 'd'].map((c) => `${c.repeat(32)}-${c.repeat(32)}-0`);
  // The release that brought <from>, its deploy a stand-in that logs; <to> reads store generations, <toOld> does not.
  exe(join(data, 'releases', sha, 'bin/deploy'), `echo "deploy $*" >> ${log}`);
  writeFileSync(join(data, 'releases', sha, 'manifest.json'),
    `{"commit":"${sha}","version":"0.135.1","files":[]}\n{"name":"worldd","hash":"${from}","path":"bin/worldd"}\n`);
  exe(join(root, 'builds', to, 'worldd'), '# generation-bad: ');
  exe(join(root, 'builds', toOld, 'worldd'), '# a build from before #4954');
  for (const w of [fresh, kept]) mkdirSync(join(root, 'worlds', w), { recursive: true });
  writeFileSync(join(root, 'worlds', fresh, 'generation'), '20261125T010000Z\n');
  const env = { RELEASE_DATA: data, WORLDS_ROOT: root, RELEASE_ETC: join(m, 'etc') };

  const old = run(['rollback', toOld, from, fresh, kept], env);
  assert.equal(old.status, 3, old.stdout + old.stderr);
  assert.match(old.stdout, new RegExp(`refused: rollback\\.generation: ${fresh} is on store generation g/20261125T010000Z/, which 1220000000000000… cannot read`));
  assert.deepEqual(readFileSync(log, 'utf8').trim().split('\n'), [`deploy rollback ${kept} ${toOld} --from ${from} --leave-asleep`], 'only the world on no generation');
  rmSync(log);
  const ok = run(['rollback', to, from, fresh], env);
  assert.equal(ok.status, 0, ok.stdout + ok.stderr);
  assert.deepEqual(readFileSync(log, 'utf8').trim().split('\n'), [`deploy rollback ${fresh} ${to} --from ${from} --leave-asleep`]);
});

test('move: a world whose rehearsal fails keeps its build and the other worlds move; the canary\'s, or any later failure, stops the move', async () => {
  const m = join(dir, 'kept'), data = join(m, 'data'), root = join(data, 'worlds'), rel = join(data, 'releases', sha);
  const log = join(m, 'log');
  const hash = (c) => `1220${c.repeat(64)}`;
  mkdirSync(join(rel, 'moved'), { recursive: true });
  writeFileSync(join(rel, 'manifest.json'), `{"commit":"${sha}","version":"0.143.1","files":[]}\n`
    + ['worldd', 'gatewayd', 'page.tar', 'client.tar'].map((n, i) => `{"name":"${n}","hash":"${hash(String(i + 1))}","bytes":1}\n`).join(''));
  // Stand-in deploy: as `deploy` ends (its last line), by the world's FAIL_<world> setting: a failed rehearsal, a
  // rollback after a canary fault, or kept.
  exe(join(rel, 'bin/deploy'), [
    '[ "$1" != archived ] || { echo active; exit 0; }',
    `echo "$1" >> ${log}`,
    'case $(eval echo "\\${FAIL_$1:-}") in',
    '  rehearsal) echo "  120466 ms  rehearsal failed: rehearsal.no-start: x"; echo "NotDeployed { why: \\"rehearsal.no-start: the build did not serve the scratch copy\\" }"; exit 1 ;;',
    '  canary) echo "RolledBack { fault: \\"canary.unanswered\\" }"; exit 1 ;;',
    'esac',
    'echo Kept',
  ].join('\n'));
  for (const w of ['a', 'b', 'c']) mkdirSync(join(root, 'worlds', w), { recursive: true });
  const env = { RELEASE_DATA: data, WORLDS_ROOT: root, RELEASE_ETC: join(m, 'etc'), RELEASE_LIB: join(m, 'lib') };
  const deployed = () => { const l = readFileSync(log, 'utf8').trim().split('\n'); rmSync(log); return l; };
  const moved = (w) => existsSync(join(rel, 'moved', w));

  // The canary's failed rehearsal stops the move: no other world is deployed.
  const canary = run(['move', sha, 'a'], { ...env, FAIL_a: 'rehearsal' });
  assert.equal(canary.status, 3, canary.stdout + canary.stderr);
  assert.match(canary.stdout, /refused: release\.deploy-failed: a \(worlds after it keep their build/);
  assert.deepEqual(deployed(), ['a']);

  // b's rehearsal fails: it keeps its build and is named, c moves, and nothing after the worlds moves.
  const kept = run(['move', sha, 'a'], { ...env, FAIL_b: 'rehearsal' });
  assert.equal(kept.status, 3, kept.stdout + kept.stderr);
  assert.match(kept.stdout, /move: b keeps its build: its rehearsal failed; the other worlds move/);
  assert.match(kept.stdout, /refused: release\.deploy-failed: b kept their build \(rehearsal failed\); every other world moved$/m);
  assert.deepEqual(deployed(), ['a', 'b', 'c']);
  assert.deepEqual(['a', 'b', 'c', 'gateway'].map(moved), [true, false, true, false]);

  // A fault after b's pin (rolled back) stops the move as before; a rerun deploys only b.
  const fault = run(['move', sha, 'a'], { ...env, FAIL_b: 'canary' });
  assert.equal(fault.status, 3, fault.stdout + fault.stderr);
  assert.match(fault.stdout, /refused: release\.deploy-failed: b \(worlds after it keep their build/);
  assert.deepEqual(deployed(), ['b']);

  // #7527: with the serving probe on, b served before the move and fails after it: the release still stops there;
  // d, new here and not serving before the move, is left as it is and never deployed (c, already moved by this
  // release, is not asked again).
  mkdirSync(join(root, 'worlds', 'd'), { recursive: true });
  const live = await serve(join(data, 'run'), ['b']);
  try {
    const served = run(['move', sha, 'b'], { ...env, FAIL_b: 'canary', RELEASE_PROBE_SERVING: '1', RELEASE_SERVING_S: '1' });
    assert.equal(served.status, 3, served.stdout + served.stderr);
    assert.match(served.stdout, /move: d left as it is: not serving before the move/);
    assert.doesNotMatch(served.stdout, /move: c left/);
    assert.match(served.stdout, /refused: release\.deploy-failed: b \(worlds after it keep their build/);
    assert.deepEqual(deployed(), ['b']);
  } finally { live.kill(); }
});

test('placement: New world on the release\'s build, the templates republished and dry-run forked first, nothing changed by a check or a failure', () => {
  const m = join(dir, 'placement'), bins = join(m, 'bins'), page = join(m, 'page'), client = join(m, 'client'), pkg = join(m, 'pkg');
  const out = join(m, 'bundle'), data = join(m, 'data'), etc = join(m, 'etc'), lib = join(m, 'lib'), shim = join(m, 'shim');
  const tpl = join(lib, 'templates'), log = join(m, 'systemctl.log'), units = join(m, 'units');
  for (const d of [page, pkg, etc, units]) mkdirSync(d, { recursive: true });
  writeFileSync(join(units, 'souls-host.service'), '# the host agent unit an older install laid\n');
  standInClient(client);
  writeFileSync(join(page, 'index.html'), '<!doctype html>');
  // The release's worldd: its seed pins `new` in the support's boot (entry.json from --at, truncated as worldd does), and
  // its fork accepts only a template sealed with those pins (FAIL_FORK plants a refusal for a template by name).
  exe(join(bins, 'worldd'), `# the release's worldd
cmd=$1; shift; at=0,0; e=; b=
while [ $# -gt 0 ]; do case $1 in --facts) f=$2 ;; --entries) e=$2 ;; --dir) d=$2 ;; --at) at=$2 ;; --bodies) b=$2 ;; --template) t=$2 ;; --to) to=$2 ;; esac; shift; done
case $cmd in
  schemas) exit 0 ;;
  seed) mkdir -p "$d/entries"; cp "$f" "$d/facts.json"; [ -z "$e" ] || cp -R "$e"/. "$d/entries/"; [ -z "$b" ] || cp "$b" "$d/bodies.json"
    node -e 'const [x, z] = process.argv[1].split(",").map(Number); process.stdout.write("[" + Math.trunc(x * 1000) + ", " + Math.trunc(z * 1000) + "]")' "$at" > "$d/entry.json"
    echo "pins new" > "$d/boot"; echo "seeded" ;;
  fork) case " $FAIL_FORK " in *" \${t##*/} "*) echo "worldd: fork: template-pins-mismatch: planted" >&2; exit 1 ;; esac
    grep -q "pins new" "$t/template" || { echo "worldd: fork: template-pins-mismatch: public boot pins differ from the sealed template" >&2; exit 1; }
    mkdir -p "$to"; echo "fork: lineage $(cat "$t/lineage") at sequence 7, 0 bodies removed" ;;
esac`);
  // publish-template (#5047): <out>/<name> with the support's files, sealed with its boot's pins, under a fresh lineage.
  exe(join(bins, 'templates'), `facts=$1 o=$2; shift 2
while [ $# -gt 0 ]; do case $1 in --name) n=$2 ;; --support) s=$2 ;; esac; shift; done
mkdir -p "$o/$n/ckpt" "$o/$n.source"; cp -R "$s/entries" "$s/facts.json" "$s/boot" "$s/entry.json" "$o/$n/"
for f in moves.json bodies.json; do [ ! -f "$s/$f" ] || cp "$s/$f" "$o/$n/"; done
echo "$$" > "$o/$n/lineage"; echo "$(cat "$s/boot") lineage $$" > "$o/$n/template"`);
  for (const b of ['gatewayd', 'directoryd', 'deploy', 'gateway-upgrade', 'world-aside', 'assets-check', 'store-copy']) exe(join(bins, b), 'exit 0');
  writeFileSync(join(pkg, 'replica.js'), 'export function initSync() {}\n');   // #6198: mcp.tar carries the daemon's library
  const bundled = run(['bundle', out, sha, '0.143.0', bins, page, client, pkg]);
  assert.equal(bundled.status, 0, bundled.stdout + bundled.stderr);
  const env = { RELEASE_DATA: data, WORLDS_ROOT: join(data, 'worlds'), RELEASE_ETC: etc, RELEASE_LIB: lib, RELEASE_SERVICES: 'directory',
    RELEASE_HEALTH_S: '1', RELEASE_DIRECTORY_URL: 'http://directory.test', RELEASE_UNITS: units, PATH: `${shim}:${process.env.PATH}` };
  assert.equal(run(['stage', out], env).status, 0);
  const pinOf = (f) => `1220${createHash('sha256').update(readFileSync(f)).digest('hex')}`;
  const built = pinOf(join(bins, 'worldd'));

  // No placement.json: this machine makes no worlds.
  const none = run(['placement', sha, 'run'], env);
  assert.equal(none.status, 0, none.stdout + none.stderr);
  assert.match(none.stdout, /this machine makes no new worlds/);

  // The machine as 0.142's hand fix left it: the previous worldd (pinned), ops/ and two templates it published, which
  // the release's worldd refuses; the operator's own copy aside.
  exe(join(lib, 'worldd'), '# the previous worldd');
  mkdirSync(join(lib, 'ops'), { recursive: true });
  writeFileSync(join(lib, 'ops/place-created-world.mjs'), '// the previous\n');
  const template = (name, entry, extra = {}) => {
    const t = join(tpl, name);
    mkdirSync(join(t, 'entries'), { recursive: true });
    mkdirSync(join(t, 'ckpt'));
    writeFileSync(join(t, 'facts.json'), `{"name": "${name}"}`);
    writeFileSync(join(t, 'entries/mars.rack_bay.json'), '{"kind": "mars:rack_bay"}');
    writeFileSync(join(t, 'entry.json'), entry);
    writeFileSync(join(t, 'lineage'), 'old');
    writeFileSync(join(t, 'template'), 'pins old lineage old\n');
    for (const [f, text] of Object.entries(extra)) writeFileSync(join(t, f), text);
  };
  template('eden-2026', '[0, 0]', { 'bodies.json': '{"format": "souls/bodies/1", "bodies": []}' });
  template('mars-camp', '[12345, -6789]', { 'moves.json': '{"moves": []}' });
  mkdirSync(join(tpl, '.aside/mars-camp.20261126'), { recursive: true });
  const config = { format: 'souls/placement/1', build: pinOf(join(lib, 'worldd')), worldsRoot: join(data, 'worlds'), templates: tpl,
    library: lib, placement: join(etc, 'placement-data'), portFirst: 7500, portLast: 7999 };
  writeFileSync(join(etc, 'placement.json'), `${JSON.stringify(config)}\n`);
  chmodSync(join(etc, 'placement.json'), 0o640);
  // No host key: the directory could reach no world here, so even a check stops by name.
  const keyless = run(['placement', sha, 'check'], env);
  assert.equal(keyless.status, 3, keyless.stdout + keyless.stderr);
  assert.match(keyless.stdout, /refused: release\.host-agent-missing: no .*host\.key/);
  writeFileSync(join(etc, 'host.key'), 'ab'.repeat(32));
  // systemctl: the host agent and the directory run, souls-place.service is placing a world only while BUSY is set; it
  // logs every other call. curl answers the directory 401, or 500 while BAD_DIRECTORY is set.
  exe(join(shim, 'systemctl'), `case "$*" in
  "is-active --quiet souls-place.service") [ -n "$BUSY" ] ;;
  "is-active --quiet souls-host.service") [ -z "$PATH_FAILED" ] && [ -z "$HOST_DOWN" ] ;;
  "is-failed --quiet souls-host.service") [ -n "$PATH_FAILED" ] ;;
  "is-active --quiet souls-usage.timer") [ -z "$USAGE_DOWN" ] ;;
  "is-active --quiet "*) exit 0 ;;
  *) echo "$*" >> ${log} ;;
esac`);
  exe(join(shim, 'curl'), 'if [ -n "$BAD_DIRECTORY" ]; then echo 500; else echo 401; fi');
  // Everything under the library and the settings, by path and bytes.
  const tree = (root) => {
    const seen = {};
    const walk = (d) => { for (const e of readdirSync(d, { withFileTypes: true })) {
      const p = join(d, e.name);
      if (e.isDirectory()) { seen[p] = 'dir'; walk(p); } else seen[p] = readFileSync(p, 'utf8');
    } };
    walk(root);
    return seen;
  };
  const before = { ...tree(lib), ...tree(etc) };
  const unchanged = (what) => assert.deepEqual({ ...tree(lib), ...tree(etc) }, before, `${what} changes nothing`);
  const restarts = () => (existsSync(log) ? readFileSync(log, 'utf8').trim().split('\n') : []);

  const check = run(['placement', sha, 'check'], env);
  assert.equal(check.status, 0, check.stdout + check.stderr);
  assert.match(check.stdout, /^placement: eden-2026 republished and dry-run forked: fork: lineage \d+ at sequence 7/m);
  assert.match(check.stdout, /^placement: mars-camp republished and dry-run forked: fork: lineage \d+ at sequence 7/m);
  // E105: the repository's empty template, which the catalogue does not hold yet, made from its facts and the kinds
  assert.match(check.stdout, /templates: eden-2026 empty mars-camp pond-village \(from the repository: empty pond-village\)$/m);
  assert.match(check.stdout, /^placement: empty republished and dry-run forked: fork: lineage \d+ at sequence 7/m);
  assert.match(check.stdout, /run would rename into place: the library's worldd its ops\/ the pin \(was 1220[0-9a-f]{12}…\) eden-2026 empty mars-camp pond-village; check only, nothing changed/);
  unchanged('a check');
  assert.deepEqual(restarts(), []);

  // A template the release cannot fork stops it before any rename: the previous templates, worldd, ops/ and pin stay.
  const failed = run(['placement', sha, 'run'], { ...env, FAIL_FORK: 'mars-camp' });
  assert.equal(failed.status, 3, failed.stdout + failed.stderr);
  assert.match(failed.stdout, /^refused: release\.template-fork: mars-camp: worldd: fork: template-pins-mismatch: planted$/m);
  unchanged('a failed fork');
  assert.deepEqual(restarts(), []);

  // A world still being placed: it is waited for, then nothing is renamed and the host agent runs again.
  const busy = run(['placement', sha, 'run'], { ...env, BUSY: '1', RELEASE_PLACE_WAIT_S: '1' });
  assert.equal(busy.status, 3, busy.stdout + busy.stderr);
  assert.match(busy.stdout, /refused: release\.placement-busy: souls-place\.service was still placing a world after 1 s; nothing renamed/);
  unchanged('a placement in flight');
  // The release's host agent unit is laid before it is stopped, so the stop waits for a placement in flight; the usage
  // counts' two units (#8161) beside it, with one reload of their own.
  assert.deepEqual(restarts(), ['daemon-reload', 'daemon-reload', 'stop souls-host.service', 'start souls-host.service']);
  for (const t of ['souls-usage.service', 'souls-usage.timer']) assert.equal(readFileSync(join(units, t), 'utf8'), readFileSync(join(here, '../units', t), 'utf8'));
  assert.equal(readFileSync(join(units, 'souls-host.service'), 'utf8'), readFileSync(join(here, '../units/souls-host.service'), 'utf8'));
  assert.match(readFileSync(join(units, 'souls-host.service'), 'utf8'), /^KillMode=mixed$/m);
  rmSync(log);

  // A host agent systemd failed for its start limit is cleared and started again, even when nothing is renamed.
  // (A usage timer that is not running, #8161, is enabled and started on the way, its units already the release's.)
  const revived = run(['placement', sha, 'run'], { ...env, BUSY: '1', RELEASE_PLACE_WAIT_S: '1', PATH_FAILED: '1', USAGE_DOWN: '1' });
  assert.equal(revived.status, 3, revived.stdout + revived.stderr);
  unchanged('a revived host agent');
  assert.match(revived.stdout, /^placement: souls-host\.service had failed \(New world was not placing\): reset/m);
  // The shim keeps it failed: the release names that it did not come back.
  assert.match(revived.stdout, /^placement: warning: souls-host\.service is not active after its reset/m);
  assert.deepEqual(restarts(), ['enable --now --quiet souls-usage.timer', 'reset-failed souls-host.service', 'start souls-host.service']);
  rmSync(log);

  // A host agent never started (a machine installed before #6591) is started; one that does not come up stops it.
  const down = run(['placement', sha, 'run'], { ...env, HOST_DOWN: '1' });
  assert.equal(down.status, 3, down.stdout + down.stderr);
  assert.match(down.stdout, /refused: release\.host-agent-missing: souls-host\.service does not start .*; nothing renamed/);
  unchanged('a host agent that does not start');
  assert.deepEqual(restarts(), ['enable --now souls-host.service']);
  rmSync(log);

  // A directory that does not answer on the new catalogue: all of it goes back, and it is restarted on the previous one.
  const unhealthy = run(['placement', sha, 'run'], { ...env, BAD_DIRECTORY: '1' });
  assert.equal(unhealthy.status, 3, unhealthy.stdout + unhealthy.stderr);
  assert.match(unhealthy.stdout, /refused: release\.placement-directory-unhealthy: souls-directory\.service answered 500, not 401/);
  unchanged('an unhealthy directory');
  assert.deepEqual(restarts(), ['stop souls-host.service', 'stop souls-directory.service', 'start souls-directory.service',
    'start souls-host.service', 'restart souls-directory.service']);
  rmSync(log);

  // A stray folder the directory would list as a template stops even a check, by name.
  mkdirSync(join(tpl, '.mars-camp.new'));
  writeFileSync(join(tpl, '.mars-camp.new/template'), 'pins old\n');
  const stray = run(['placement', sha, 'check'], env);
  assert.equal(stray.status, 3, stray.stdout + stray.stderr);
  assert.match(stray.stdout, /refused: release\.placement-stray: .*\/\.mars-camp\.new is listed by the directory/);
  rmSync(join(tpl, '.mars-camp.new'), { recursive: true });

  const ran = run(['placement', sha, 'run'], env);
  assert.equal(ran.status, 0, ran.stdout + ran.stderr);
  assert.match(ran.stdout, /souls-directory\.service reads the new catalogue and answers 401\nplacement: new worlds are made on 1220/);
  assert.deepEqual(restarts(), ['stop souls-host.service', 'stop souls-directory.service', 'start souls-directory.service',
    'start souls-host.service'], 'nothing creates during the renames; the directory starts on the new catalogue');
  assert.equal(pinOf(join(lib, 'worldd')), built, 'the library\'s worldd is the release\'s');
  assert.equal(readFileSync(join(lib, '.worldd.prev'), 'utf8'), '#!/bin/sh\n# the previous worldd\n');
  assert.equal(readFileSync(join(lib, 'ops/place-created-world.mjs'), 'utf8'), readFileSync(join(here, '../place-created-world.mjs'), 'utf8'));
  assert.equal(readFileSync(join(lib, '.ops.prev/place-created-world.mjs'), 'utf8'), '// the previous\n');
  assert.deepEqual(JSON.parse(readFileSync(join(etc, 'placement.json'), 'utf8')), { ...config, build: built }, 'only the pin moved');
  assert.equal(statSync(join(etc, 'placement.json')).mode & 0o777, 0o640);
  assert.equal(JSON.parse(readFileSync(join(etc, '.placement.json.prev'), 'utf8')).build, config.build);
  // Only the three templates beside the aside folder: nothing stray the directory would list.
  assert.deepEqual(readdirSync(tpl).sort(), ['.aside', 'eden-2026', 'empty', 'mars-camp', 'pond-village']);
  assert.deepEqual(readdirSync(join(tpl, '.aside')).sort(), ['eden-2026', 'mars-camp', 'mars-camp.20261126']);
  assert.equal(existsSync(join(lib, '.templates.next')), false);
  for (const n of ['eden-2026', 'mars-camp']) {
    assert.match(readFileSync(join(tpl, n, 'template'), 'utf8'), /^pins new lineage \d+$/m, n);
    assert.equal(readFileSync(join(tpl, '.aside', n, 'template'), 'utf8'), 'pins old lineage old\n', `${n}'s previous, aside`);
  }
  assert.equal(readFileSync(join(tpl, 'mars-camp/entry.json'), 'utf8'), '[12345, -6789]', 'the entry point exactly');
  assert.equal(readFileSync(join(tpl, 'mars-camp/moves.json'), 'utf8'), '{"moves": []}');
  assert.equal(readFileSync(join(tpl, 'eden-2026/bodies.json'), 'utf8'), '{"format": "souls/bodies/1", "bodies": []}');
  assert.equal(readFileSync(join(tpl, 'eden-2026/entries/mars.rack_bay.json'), 'utf8'), '{"kind": "mars:rack_bay"}');
  // E105: the empty template is the repository's facts and entry point, its entries every kind of the library
  const repo = join(here, '../../../..');
  assert.match(readFileSync(join(tpl, 'empty', 'template'), 'utf8'), /^pins new lineage \d+$/m);
  assert.equal(readFileSync(join(tpl, 'empty/facts.json'), 'utf8'), readFileSync(join(repo, 'worlds/templates/empty/facts.json'), 'utf8'));
  assert.equal(readFileSync(join(tpl, 'empty/entry.json'), 'utf8'), '[0, 0]');
  const kinds = (d) => readdirSync(d, { recursive: true }).filter((f) => f.endsWith('.json')).sort();
  assert.deepEqual(kinds(join(tpl, 'empty/entries')), kinds(join(repo, 'content/kinds')));
  for (const k of ['construction/rack_beam.json', 'seating/bench.json', 'lights/desk_lamp.json']) assert.ok(existsSync(join(tpl, 'empty/entries', k)), k);
  // #6606: the repository's starter, Pond village, is made the same way from its own facts and entry point
  assert.equal(readFileSync(join(tpl, 'pond-village/facts.json'), 'utf8'), readFileSync(join(repo, 'worlds/templates/pond-village/facts.json'), 'utf8'));
  assert.equal(readFileSync(join(tpl, 'pond-village/entry.json'), 'utf8'), '[0, 0]');
  assert.deepEqual(kinds(join(tpl, 'pond-village/entries')), kinds(join(repo, 'content/kinds')));

  // Once per release: a second run changes and restarts nothing.
  const again = run(['placement', sha, 'run'], env);
  assert.equal(again.status, 0, again.stdout + again.stderr);
  assert.match(again.stdout, /already done by this release/);
  assert.equal(restarts().length, 4);
});

// #6558: the front door, from a staged release's proxy.tar (the repository's files), on a machine whose live file is
// shaped as production's before its first install: plan says which path families the live file lacks and how many world
// lines differ, and never a line of either file; the move compares (default) or installs, and only warns on a failure.
test('front-door: plan names what the live file lacks and prints no line of either file; the move compares, or installs and only warns; a rerun puts the release\'s own files back', () => {
  const t = join(dir, 'front-door'), data = join(t, 'data'), caddy = join(t, 'caddy'), lib = join(t, 'lib'), tarDir = join(t, 'proxy');
  const proxy = join(here, '../proxy');
  for (const d of [join(caddy, 'sites'), join(data, 'routes'), lib, tarDir]) mkdirSync(d, { recursive: true });
  for (const f of ['soul-game-moved.caddy', 'moved-install.sh', 'frontdoor-install.sh', 'front-paths.json', 'souls-game.caddy']) writeFileSync(join(tarDir, f), readFileSync(join(proxy, f)));
  const tar = join(t, 'proxy.tar');
  assert.equal(spawnSync('tar', ['-C', tarDir, '-cf', tar, '.'], { env: { ...process.env, COPYFILE_DISABLE: '1' } }).status, 0);
  const bytes = readFileSync(tar), h = `1220${createHash('sha256').update(bytes).digest('hex')}`;
  mkdirSync(join(data, 'worlds/builds', h), { recursive: true });
  writeFileSync(join(data, 'worlds/builds', h, 'proxy.tar'), bytes);
  const rel = join(data, 'releases', sha);
  mkdirSync(join(rel, 'moved'), { recursive: true });
  writeFileSync(join(rel, 'manifest.json'), `{"commit":"${sha}","version":"0.0.1","artifacts":[\n{"name":"proxy.tar","hash":"${h}","bytes":${bytes.length}}\n],"served":[\n]}\n`);
  // the machine's own values: the launcher's port, the proxy ranges and a world's gateway, none of which may be printed
  const secret = ['4987', '10.9.8.0', '192.0.2.0', '7431'];
  const live = 'https://soul.game {\n  handle_path /s/* {\n    header X-Souls-System v2\n    reverse_proxy localhost:7320\n  }\n  handle {\n    reverse_proxy 127.0.0.1:4987 {\n      trusted_proxies 10.9.8.0/24 192.0.2.0/24\n    }\n  }\n}\n';
  const livePath = join(caddy, 'sites/soul-game.caddy'), routes = join(data, 'routes/worlds.json');
  writeFileSync(livePath, live);
  // #4972: the older name's site, already the release's (its own lines are below)
  const oldPath = join(caddy, 'sites/souls-game.caddy');
  writeFileSync(oldPath, readFileSync(join(proxy, 'souls-game.caddy')));
  const table = (worlds) => writeFileSync(routes, JSON.stringify({ schema: 'souls/world-routes/1', worlds }));
  table({ eden: { gateway: 'http://127.0.0.1:7431', canonical: true } });
  // #7336: the install's own checks, which the plan runs read only, on stand-ins: a connector that answers its card (curl)
  // and a Caddy whose adapted config is the file FAKE_ADAPT (every server trusting the CDN, unless a test says not)
  const fake = join(t, 'bin'), adapt = join(t, 'adapted.json');
  exe(join(fake, 'curl'), 'exit 0');
  exe(join(fake, 'caddy'), '[ "$1" = adapt ] && cat "$FAKE_ADAPT"');
  const adapted = (trusted) => writeFileSync(adapt, JSON.stringify({ apps: { http: { servers: { srv0: { listen: [':443'], ...(trusted ? { trusted_proxies: { source: 'static', ranges: ['198.51.100.0/24'] } } : {}) } } } } }));
  adapted(true);
  const env = { RELEASE_DATA: data, WORLDS_ROOT: join(data, 'worlds'), RELEASE_LIB: lib, RELEASE_CADDY_ETC: caddy, ROUTES: '/nowhere', SRC: '/nowhere', PATH: `${fake}:${process.env.PATH}`, FAKE_ADAPT: adapt };
  const rendered = join(t, 'rendered.caddy');
  const render = spawnSync('bash', [join(proxy, 'frontdoor-install.sh'), 'render', rendered], { encoding: 'utf8', env: { ...process.env, ETC: caddy, ROUTES: routes } });
  assert.equal(render.status, 0, render.stdout + render.stderr);
  /** A4: no line of either file is in what a run prints, nor any of the machine's values. */
  const printsNoLine = (out) => {
    for (const l of [...live.split('\n'), ...readFileSync(rendered, 'utf8').split('\n')].map((x) => x.trim()).filter((x) => x.length >= 8 && !/^[{}]/.test(x))) assert.ok(!out.includes(l), `prints a line of a file: ${l}`);
    for (const v of secret) assert.ok(!out.includes(v), `prints ${v}`);
  };

  const plan = run(['front-door', 'plan', sha], env);
  assert.equal(plan.status, 0, plan.stdout + plan.stderr);
  const [verdict, command, ...more] = plan.stdout.trim().split('\n');
  assert.deepEqual(more, [], plan.stdout);
  assert.match(verdict, /^front-door: differs: the live file lacks gateway \(ws creator-token creator-upload creator-edit creator-helper entries kinds uploads uploads\/1220\[0-9a-f\]\{64\}\), directory \([^)]*\/v1\/agent\/feedback [^)]*\/v1\/agent\/reports [^)]*\), connector, origin \(\/w\/<slug>\/v1\/bootstrap\); 1 world line differs$/);
  assert.equal(command, `front-door: to install it, as root, once this release's move is done: sudo bash ${lib}/proxy/frontdoor-install.sh`);
  assert.doesNotMatch(plan.stdout, /\/s\/\*/, 'the live file has the streams');
  printsNoLine(plan.stdout + plan.stderr);
  // #7336: Caddy's global options without the CDN's trust: the plan warns with the line the install itself refuses
  // with (run here as its root, on the same files), between the verdict and the command; it still exits 0
  adapted(false);
  const untrusted = run(['front-door', 'plan', sha], env);
  assert.equal(untrusted.status, 0, untrusted.stdout + untrusted.stderr);
  const install = spawnSync('bash', [join(proxy, 'frontdoor-install.sh')], { encoding: 'utf8', env: { ...process.env, ...env, ETC: caddy, ROUTES: routes, SRC: join(proxy, 'soul-game-moved.caddy'), ROOT_UID: String(process.getuid()) } });
  assert.equal(install.status, 1, install.stdout + install.stderr);
  const refusal = install.stdout.trim().split('\n').at(-1);
  assert.match(refusal, /^frontdoor-install: FAILED: Caddy's global options do not trust the CDN .*; nothing was changed$/);
  assert.deepEqual(untrusted.stdout.trim().split('\n'), [verdict, `warn: release.front-door: the install would refuse: ${refusal}`, command]);
  assert.equal(readFileSync(livePath, 'utf8'), live, 'neither wrote the live file');
  printsNoLine(untrusted.stdout);
  adapted(true);
  // #7079: a live file that serves /mars-assets from a folder by hand says so, with a count and never the folder; the
  // same rule in another Caddy file is named by that file, since installing the front door leaves it
  const hand = '/srv/hand-mars-folder';
  writeFileSync(livePath, live.replace('https://soul.game {\n', `https://soul.game {\n  handle_path /mars-assets/* {\n    root * ${hand}\n    file_server\n  }\n`));
  const marsPlan = run(['front-door', 'plan', sha], env);
  assert.equal(marsPlan.status, 0, marsPlan.stdout + marsPlan.stderr);
  assert.match(marsPlan.stdout, /^front-door: differs: the live file lacks .*; 1 world line differs; the live file serves 1 folder the release's does not, with a \/mars-assets rule \(gone at install\)\nfront-door: to install it/);
  assert.ok(!marsPlan.stdout.includes(hand), marsPlan.stdout);
  writeFileSync(livePath, live);
  const other = join(caddy, 'Caddyfile');
  writeFileSync(other, `(blobs) {\n  @legacy path /mars-assets/*\n  handle @legacy {\n    root * /srv/sim-blobs/legacy\n  }\n}\nhandle_path /mars-assets/* {\n  root * ${hand}\n}\n`);
  const elsewhere = run(['front-door', 'plan', sha], env);
  assert.match(elsewhere.stdout, /^front-door: differs: the live file lacks .*; 1 world line differs\nfront-door: Caddyfile also serves \/mars-assets from 1 folder no release writes: installing the front door does not change it\nfront-door: to install it/);
  assert.ok(!elsewhere.stdout.includes(hand), elsewhere.stdout);
  // the blobs folder is the release's (activate.sh restages it): no line
  writeFileSync(other, '(blobs) {\n  @legacy path /mars-assets/*\n  handle @legacy {\n    root * /srv/sim-blobs/legacy\n  }\n}\n');
  assert.doesNotMatch(run(['front-door', 'plan', sha], env).stdout, /also serves/);
  rmSync(other);
  // the release's file live: the same; a world added to the table since: only its line differs
  writeFileSync(livePath, readFileSync(rendered));
  assert.equal(run(['front-door', 'plan', sha], env).stdout, 'front-door: same\n');
  // #4972: the older name's site missing, then not the release's: a difference with the one root command; a site for
  // the name in another file Caddy imports is the line the install would refuse with, naming that file
  rmSync(oldPath);
  assert.equal(run(['front-door', 'plan', sha], env).stdout, `front-door: differs: sites/souls-game.caddy is not installed\n${command}\n`);
  writeFileSync(oldPath, '# a hand-made site\nhttps://souls.game {\n  redir https://soul.game{uri} 308\n}\n');
  assert.equal(run(['front-door', 'plan', sha], env).stdout, `front-door: differs: sites/souls-game.caddy is not this release's\n${command}\n`);
  rmSync(oldPath);
  writeFileSync(join(caddy, 'sites/hand.caddy'), 'souls.game, www.souls.game {\n  reverse_proxy 127.0.0.1:4987\n}\n');
  const taken = run(['front-door', 'plan', sha], env);
  assert.equal(taken.status, 0, taken.stdout + taken.stderr);
  assert.match(taken.stdout, /^front-door: differs: sites\/souls-game\.caddy is not installed\nwarn: release\.front-door: the install would refuse: frontdoor-install: FAILED: souls\.game already has a site in sites\/hand\.caddy .*nothing changed for it; soul\.game: .*\nfront-door: to install it/);
  printsNoLine(taken.stdout);
  rmSync(join(caddy, 'sites/hand.caddy'));
  writeFileSync(oldPath, readFileSync(join(proxy, 'souls-game.caddy')));
  table({ eden: { gateway: 'http://127.0.0.1:7431', canonical: true }, hamlet: { gateway: 'http://127.0.0.1:7432' } });
  const added = run(['front-door', 'plan', sha], env);
  assert.match(added.stdout, /^front-door: differs: the live file lacks no path family; 1 world line differs\nfront-door: to install it/);
  printsNoLine(added.stdout);
  // a table that does not render: the reason, its addresses hidden, and a plan that cannot compare exits 1
  table({ eden: { gateway: 'http://127.0.0.1:7431/x' } });
  const unknown = run(['front-door', 'plan', sha], env);
  assert.equal(unknown.status, 1, unknown.stdout + unknown.stderr);
  assert.match(unknown.stdout, /^front-door: unknown: the release's file did not render: moved-install: eden: no line: its gateway "http:\/\/<address>\/x" is not http:\/\/<host>:<port>/);
  printsNoLine(unknown.stdout);
  // #7023: a name or an IPv6 address there is hidden as well
  for (const gateway of ['http://worlds-box.example.internal:7431/x', 'http://[2001:db8::5]:7431/x']) {
    table({ eden: { gateway } });
    const named = run(['front-door', 'plan', sha], env);
    assert.equal(named.status, 1, named.stdout + named.stderr);
    assert.match(named.stdout, /^front-door: unknown: the release's file did not render: moved-install: eden: no line: its gateway "http:\/\/<(host|address)>\/x" is not http:\/\/<host>:<port>/);
    for (const v of ['worlds-box', 'example.internal', '2001', 'db8', '7431']) assert.ok(!named.stdout.includes(v), `prints ${v}: ${named.stdout}`);
  }
  table({ eden: { gateway: 'http://127.0.0.1:7431', canonical: true } });
  writeFileSync(livePath, live);

  // The move, compare (the default): the release's files at $LIB/proxy, the verdict, and the one root command
  const compared = run(['front-door', 'move', sha], env);
  assert.equal(compared.status, 0, compared.stdout + compared.stderr);
  assert.match(compared.stdout, /^move: the front door's files are 1220[0-9a-f]{12}… \(\S+\/lib\/proxy\)\nfront-door: differs: the live file lacks .*connector.*; 1 world line differs\nfront-door: to install it, as root, once this release's move is done: sudo bash \S+\/lib\/proxy\/frontdoor-install\.sh\n$/);
  printsNoLine(compared.stdout);
  assert.equal(readFileSync(livePath, 'utf8'), live);
  for (const f of ['soul-game-moved.caddy', 'moved-install.sh', 'frontdoor-install.sh', 'front-paths.json']) assert.equal(readFileSync(join(lib, 'proxy', f), 'utf8'), readFileSync(join(proxy, f), 'utf8'), f);
  // install, refused by the script's first check (not root here): a warning with its last line; the move still ends 0
  const refused = run(['front-door', 'move', sha], { ...env, RELEASE_FRONT_DOOR: 'install' });
  assert.equal(refused.status, 0, refused.stdout + refused.stderr);
  assert.match(refused.stdout, /^move: the front door's files are already this release's\nmove: the front door: frontdoor-install\.sh \(about a minute\) …\nwarn: release\.front-door: FAILED: run it as root: sudo bash \S+\/lib\/proxy\/frontdoor-install\.sh; nothing was changed\nmove: the front door is not this release's/);
  assert.equal(readFileSync(livePath, 'utf8'), live);
  assert.equal(existsSync(join(rel, 'moved/front-door')), false);
  assert.equal(statSync(join(rel, 'front-door.out')).mode & 0o777, 0o600);
  // #7023: a mistyped choice compares, and says so
  const odd = run(['front-door', 'move', sha], { ...env, RELEASE_FRONT_DOOR: 'yes' });
  assert.equal(odd.status, 0);
  assert.match(odd.stdout, /warn: release\.front-door: RELEASE_FRONT_DOOR is 'yes', not install or compare: compared, nothing installed\nfront-door: differs: .*\nfront-door: to install it/);
  assert.equal(readFileSync(livePath, 'utf8'), live);

  // #7023: a later release's move puts its own files at $LIB/proxy; a rerun of this release's move puts this one's back
  // (what its install would run), and a second rerun leaves them
  const later = 'b'.repeat(40), laterDir = join(t, 'proxy-later'), laterTar = join(t, 'proxy-later.tar');
  mkdirSync(laterDir);
  for (const f of ['moved-install.sh', 'frontdoor-install.sh', 'front-paths.json']) writeFileSync(join(laterDir, f), readFileSync(join(proxy, f)));
  writeFileSync(join(laterDir, 'soul-game-moved.caddy'), `# a later release's front door\n${readFileSync(join(proxy, 'soul-game-moved.caddy'), 'utf8')}`);
  assert.equal(spawnSync('tar', ['-C', laterDir, '-cf', laterTar, '.'], { env: { ...process.env, COPYFILE_DISABLE: '1' } }).status, 0);
  const laterBytes = readFileSync(laterTar), lh = `1220${createHash('sha256').update(laterBytes).digest('hex')}`;
  mkdirSync(join(data, 'worlds/builds', lh), { recursive: true });
  writeFileSync(join(data, 'worlds/builds', lh, 'proxy.tar'), laterBytes);
  mkdirSync(join(data, 'releases', later, 'moved'), { recursive: true });
  writeFileSync(join(data, 'releases', later, 'manifest.json'), `{"commit":"${later}","version":"0.0.2","artifacts":[\n{"name":"proxy.tar","hash":"${lh}","bytes":${laterBytes.length}}\n],"served":[\n]}\n`);
  const caddyFile = () => readFileSync(join(lib, 'proxy/soul-game-moved.caddy'), 'utf8');
  assert.match(run(['front-door', 'move', later], env).stdout, /^move: the front door's files are 1220/);
  assert.match(caddyFile(), /^# a later release's front door/);
  const back = run(['front-door', 'move', sha], env);
  assert.match(back.stdout, new RegExp(`^move: the front door's files are ${h.slice(0, 16)}…`));
  assert.equal(caddyFile(), readFileSync(join(proxy, 'soul-game-moved.caddy'), 'utf8'));
  assert.match(run(['front-door', 'move', sha], env).stdout, /^move: the front door's files are already this release's\n/);

  // #7023: a proxy.tar that does not unpack: the plan says so, exits 1 and leaves no folder behind
  const scratch = join(t, 'scratch');
  mkdirSync(scratch);
  writeFileSync(join(data, 'worlds/builds', lh, 'proxy.tar'), 'not a tar');
  const broken = run(['front-door', 'plan', later], { ...env, TMPDIR: scratch });
  assert.equal(broken.status, 1, broken.stdout + broken.stderr);
  assert.match(broken.stdout, /^front-door: unknown: the release's proxy\.tar did not unpack \(above\)$/m);
  assert.deepEqual(readdirSync(scratch), []);

  // remote: the choice goes with the command to the machine
  const ssh = join(t, 'ssh');
  exe(ssh, 'echo "$2"');
  const sent = run(['remote', 'front-door', 'plan', sha], { RELEASE_TARGET: 'machine', RELEASE_SSH: ssh, RELEASE_FRONT_DOOR: 'install' });
  assert.equal(sent.stdout, `RELEASE_FRONT_DOOR=install bash -s -- front-door plan ${sha} \n`);
  // #7023: anything else warns and compares; it never stops the move before anything moves
  const maybe = run(['remote', 'move', sha], { RELEASE_TARGET: 'machine', RELEASE_SSH: ssh, RELEASE_FRONT_DOOR: 'maybe' });
  assert.equal(maybe.status, 0, maybe.stdout + maybe.stderr);
  assert.equal(maybe.stdout, `RELEASE_FRONT_DOOR=compare bash -s -- move ${sha} \n`);
  assert.match(maybe.stderr, /warn: release\.front-door: RELEASE_FRONT_DOOR is 'maybe', not install or compare: compare/);
});
