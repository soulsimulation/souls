// moved-install.sh install and the worlds a release's move leaves stopped on purpose (0.160's move: the front door
// refused on a disabled test world's gatewayd). A world whose worldd@ unit is disabled (release.sh `stopped`) never
// blocks the install: its line is kept, unchecked, with `warn: frontdoor.world-stopped`. Nor does a world whose gatewayd
// is not serving at all (0.161's move: walk-0148's gatewayd accepted no connection), with
// `warn: frontdoor.gateway-not-serving`; a gatewayd that is serving but does not open /v2/ws still refuses, changing nothing. Stand-ins for curl, systemctl and caddy; scratch folders only.
//   node --test v2/tools/ops/proxy/moved-install.test.mjs

import { strict as assert } from 'node:assert';
import { spawnSync } from 'node:child_process';
import { chmodSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { after, test } from 'node:test';
import { fileURLToPath } from 'node:url';

const here = dirname(fileURLToPath(import.meta.url));
const dir = mkdtempSync(join(tmpdir(), 'souls-moved-install-'));
after(() => rmSync(dir, { recursive: true, force: true }));
const exe = (path, body) => { mkdirSync(dirname(path), { recursive: true }); writeFileSync(path, `#!/bin/sh\n${body}\n`); chmodSync(path, 0o755); };
const RUNNING = 'a'.repeat(32) + '-' + 'a'.repeat(32) + '-0', WALK = 'b'.repeat(32) + '-' + 'b'.repeat(32) + '-0';

/** One machine: two moved lines (alpha, running, answers; walk-0148, whose gatewayd does not open /v2/ws), whether
 *  walk-0148's worldd@ is disabled, and whether anything accepts a connection at its gatewayd's address. Returns how the
 *  install ended and the live file after it. */
function machine(name, { walkDisabled, walkServing = true }) {
  const m = join(dir, name), etc = join(m, 'caddy'), souls = join(m, 'souls'), bin = join(m, 'bin');
  const web = join(m, 'web'), poster = join(m, 'poster'), routes = join(m, 'worlds.json'), src = join(m, 'soul-game-moved.caddy');
  for (const d of [join(etc, 'sites'), souls, web, poster]) mkdirSync(d, { recursive: true });
  const before = 'https://soul.game {\n  reverse_proxy 127.0.0.1:5000 {\n    trusted_proxies static 10.0.0.0/8\n  }\n}\n';
  writeFileSync(join(etc, 'sites/soul-game.caddy'), before);
  writeFileSync(src, '# the release\'s front door\nhttps://soul.game {\n  import moved-gateway alpha 127.0.0.1:7401\n  import moved-gateway walk-0148 127.0.0.1:7402\n  reverse_proxy 127.0.0.1:@@LAUNCHER_PORT@@\n}\n');
  writeFileSync(routes, JSON.stringify({ schema: 'souls/world-routes/1', worlds: {
    alpha: { gateway: 'http://127.0.0.1:7401', stream: 'views/a/' }, 'walk-0148': { gateway: 'http://127.0.0.1:7402', stream: 'views/b/' } } }));
  writeFileSync(join(web, 'pair.html'), '<!doctype html>');
  writeFileSync(join(poster, 'poster.html'), '<!doctype html>');
  // each world's gatewayd file, as the install writes it (GATEWAYD_ARGS=--listen <loopback>:<port> …)
  writeFileSync(join(souls, `gateway-${RUNNING}.env`), 'GATEWAYD_ARGS=--listen 127.0.0.1:7401 --world w.sock --tokens tokens\n');
  writeFileSync(join(souls, `gateway-${WALK}.env`), 'GATEWAYD_ARGS=--listen 127.0.0.1:7402 --world w.sock --tokens tokens\n');
  exe(join(bin, 'systemctl'), `case "$1 $2" in "is-enabled worldd@${WALK}.service") ${walkDisabled ? 'echo disabled; exit 1' : 'echo enabled; exit 0'} ;; "is-enabled "*) echo enabled ;; esac`);
  exe(join(bin, 'caddy'), 'exit 0');
  // curl: an upgrade (-w) of alpha's gatewayd, or of alpha through the front door, opens (101); walk-0148's gets nothing
  // (000); a header read (-D) is the launcher's 200 with no X-Souls-System; a plain request to walk-0148's gatewayd
  // could not connect (exit 7) when nothing serves there; anything else (the pairing card) answers.
  exe(join(bin, 'curl'), [
    'url=""; w=0; d=0; for a in "$@"; do url="$a"; [ "$a" = -w ] && w=1; [ "$a" = -D ] && d=1; done',
    ...(walkServing ? [] : ['case "$url" in *127.0.0.1:7402*) [ $w = 1 ] && printf 000; exit 7 ;; esac']),
    'if [ $w = 1 ]; then case "$url" in *7401/v2/ws|*/w/alpha/v2/ws) printf 101 ;; *) printf 000; exit 28 ;; esac; exit 0; fi',
    'if [ $d = 1 ]; then printf "HTTP/1.1 200 OK\\r\\n\\r\\n"; fi',
    'exit 0',
  ].join('\n'));
  const r = spawnSync('bash', [join(here, 'moved-install.sh'), 'install'], { encoding: 'utf8', env: {
    PATH: `${bin}:${process.env.PATH}`, SRC: src, ETC: etc, ROUTES: routes, SOULS_ETC: souls, WEB: web, POSTER: poster,
    CADDY: join(bin, 'caddy'), RELOAD: 'true', FRONT: 'http://front.invalid' } });
  const list = (cmd) => spawnSync('bash', [join(here, 'moved-install.sh'), cmd], { encoding: 'utf8', env: { PATH: `${bin}:${process.env.PATH}`, SRC: src, SOULS_ETC: souls } }).stdout;
  return { ...r, before, live: readFileSync(join(etc, 'sites/soul-game.caddy'), 'utf8'), stopped: list('stopped'), unserved: list('unserved') };
}

test('a world the move left stopped on purpose never blocks the install: its line stays, unchecked, with a named warning', () => {
  const r = machine('stopped', { walkDisabled: true });
  assert.equal(r.status, 0, r.stdout + r.stderr);
  assert.equal(r.stopped, `walk-0148 ${WALK}\n`);
  assert.match(r.stdout, new RegExp(`moved-install: warn: frontdoor\\.world-stopped: walk-0148: stopped on purpose \\(worldd@${WALK} is disabled\\): its line is kept as it is and not checked\\n`));
  assert.match(r.stdout, /moved-install: alpha: gatewayd at 127\.0\.0\.1:7401 opens \/v2\/ws \(101\)/);
  assert.doesNotMatch(r.stdout, /front door \/w\/walk-0148\//, 'nor checked through the front door after the reload');
  assert.match(r.stdout, /moved-install: installed;/);
  assert.match(r.live, /import moved-gateway walk-0148 127\.0\.0\.1:7402/, 'its line is kept as it is');
  assert.match(r.live, /reverse_proxy 127\.0\.0\.1:5000/);
});

test('a world whose gatewayd is not serving never blocks the install: its line stays, unchecked, with a named warning', () => {
  for (const walkDisabled of [false, true]) {
    const r = machine(`unserved-${walkDisabled}`, { walkDisabled, walkServing: false });
    assert.equal(r.status, 0, r.stdout + r.stderr);
    if (walkDisabled) { assert.match(r.stdout, /warn: frontdoor\.world-stopped: walk-0148:/); assert.equal(r.unserved, '', 'a stopped world is named once'); continue; }
    assert.equal(r.stopped, '');
    assert.equal(r.unserved, 'walk-0148 127.0.0.1:7402\n');
    assert.match(r.stdout, /moved-install: warn: frontdoor\.gateway-not-serving: walk-0148: nothing accepts a connection at 127\.0\.0\.1:7402 \(its gatewayd is not running\): its line is kept as it is and not checked\n/);
    assert.match(r.stdout, /moved-install: alpha: gatewayd at 127\.0\.0\.1:7401 opens \/v2\/ws \(101\)/);
    assert.doesNotMatch(r.stdout, /front door \/w\/walk-0148\//, 'nor checked through the front door after the reload');
    assert.match(r.stdout, /moved-install: installed;/);
    assert.match(r.live, /import moved-gateway walk-0148 127\.0\.0\.1:7402/, 'its line is kept as it is');
  }
});

test('a gatewayd that is serving but does not open /v2/ws still refuses, changing nothing', () => {
  const r = machine('running', { walkDisabled: false });
  assert.equal(r.status, 1, r.stdout + r.stderr);
  assert.equal(r.stopped, '');
  assert.equal(r.unserved, '');
  assert.match(r.stdout.trim().split('\n').at(-1), /^moved-install: walk-0148: its gatewayd at 127\.0\.0\.1:7402 does not open \/v2\/ws \(got '000', 101 expected\): nothing changed$/);
  assert.doesNotMatch(r.stdout, /frontdoor\.(world-stopped|gateway-not-serving)/);
  assert.equal(r.live, r.before, 'the live file is untouched');
});
