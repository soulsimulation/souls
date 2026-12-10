// frontdoor-install.sh's older names (#4972): souls-game.caddy installed as sites/souls-game.caddy beside soul.game's
// file, on stand-ins for Caddy (validate, adapt), its reload and curl (the name asked through this host's Caddy).
// soul.game's own file is already the release's here, so only the older name's step runs.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const here = new URL('.', import.meta.url).pathname;
const script = join(here, 'frontdoor-install.sh');
const ours = readFileSync(join(here, 'souls-game.caddy'), 'utf8');
const exe = (path, body) => { writeFileSync(path, `#!/bin/sh\n${body}\n`); chmodSync(path, 0o755); };

const dir = mkdtempSync(join(tmpdir(), 'frontdoor-old-names-'));
test.after(() => rmSync(dir, { recursive: true, force: true }));
const etc = join(dir, 'caddy'), bin = join(dir, 'bin'), routes = join(dir, 'worlds.json'), reloads = join(dir, 'reloads');
for (const d of [join(etc, 'sites'), bin]) mkdirSync(d, { recursive: true });
writeFileSync(join(etc, 'Caddyfile'), '{\n  import cdn-trust.snippet\n}\nimport sites/*.caddy\n');
writeFileSync(routes, JSON.stringify({ schema: 'souls/world-routes/1', worlds: { eden: { gateway: 'http://127.0.0.1:7431', canonical: true } } }));
// the first original file gives the launcher's port and trusted_proxies; the live file is then the release's own
writeFileSync(join(etc, 'soul-game.caddy.before-moved'), 'https://soul.game {\n  reverse_proxy 127.0.0.1:4987 {\n    trusted_proxies 192.0.2.0/24\n  }\n}\n');
writeFileSync(join(etc, 'adapted.json'), JSON.stringify({ apps: { http: { servers: { srv0: { listen: [':443'], trusted_proxies: { source: 'static', ranges: ['192.0.2.0/24'] } } } } } }));
exe(join(bin, 'caddy'), `case "$1" in adapt) cat "${join(etc, 'adapted.json')}" ;; validate) [ -z "$FAKE_INVALID" ] || { echo "$FAKE_INVALID" >&2; exit 1; } ;; esac`);
// the name asked through this host's Caddy answers as FAKE_GET / FAKE_POST say ("<status> <location> <mark>"); every
// other question (the connector's card, a gatewayd) answers with nothing and succeeds
exe(join(bin, 'curl'), `case "$*" in *souls.game:443:127.0.0.1*) ;; *) exit 0 ;; esac
m=GET; for a in "$@"; do [ "$prev" = -X ] && m=$a; prev=$a; done
eval "set -- \\$FAKE_$m"
printf 'HTTP/2 %s\\r\\n' "$1"; [ "$2" = - ] || printf 'location: %s\\r\\n' "$2"; [ "$3" = - ] || printf 'x-souls-redirect: %s\\r\\n' "$3"; printf '\\r\\n'`);
exe(join(bin, 'reload'), `echo reload >> "${reloads}"`);
const P = '/w/x/v1/front-check?x=1';
const right = { FAKE_GET: `301 https://soul.game${P} old-domain`, FAKE_POST: `308 https://soul.game${P} old-domain` };
const env = { ...process.env, PATH: `${bin}:${process.env.PATH}`, ETC: etc, ROUTES: routes, SOULS_ETC: join(dir, 'souls-etc'), RELOAD: join(bin, 'reload'),
  ROOT_UID: String(process.getuid()), OLD_TRIES: '1', ...right };
const fd = (args = [], extra = {}) => {
  const r = spawnSync('bash', [script, ...args], { encoding: 'utf8', env: { ...env, ...extra } });
  return { code: r.status, out: r.stdout + r.stderr, last: r.stdout.trim().split('\n').at(-1) };
};
const live = join(etc, 'sites/soul-game.caddy'), old = join(etc, 'sites/souls-game.caddy');
const count = () => existsSync(reloads) ? readFileSync(reloads, 'utf8').split('\n').filter(Boolean).length : 0;
assert.equal(fd(['render', live]).code, 0);
const liveText = readFileSync(live, 'utf8');

test('a site for the name in another file Caddy imports: refused, naming that file; nothing written, no reload', () => {
  writeFileSync(join(etc, 'sites/hand.caddy'), 'souls.game, www.souls.game {\n  reverse_proxy 127.0.0.1:4987\n}\n');
  const check = fd(['check']);
  assert.equal(check.code, 1, check.out);
  const r = fd();
  assert.equal(r.code, 1, r.out);
  assert.match(r.last, /^frontdoor-install: FAILED: souls\.game already has a site in sites\/hand\.caddy \(under .*\): take that site out of it, then run this again; souls-game\.caddy not installed, nothing changed for it; soul\.game: .* is already the file this would install$/);
  assert.equal(check.last, r.last);
  assert.equal(existsSync(old), false);
  assert.equal(count(), 0);
  rmSync(join(etc, 'sites/hand.caddy'));
});

test('check, not root: says it would install, writes nothing', () => {
  const r = fd(['check'], { ROOT_UID: '0' });
  assert.equal(r.code, 0, r.out);
  assert.match(r.last, /^frontdoor-install: OK: .* is already the file this would install; souls\.game: souls-game\.caddy would be installed as .*sites\/souls-game\.caddy$/);
  assert.equal(existsSync(old), false);
});

test('caddy validate refuses it: put back (here: removed), no reload', () => {
  const r = fd([], { FAKE_INVALID: 'ambiguous site definition' });
  assert.equal(r.code, 1, r.out);
  assert.match(r.out, /ambiguous site definition/);
  assert.match(r.last, /FAILED: caddy validate refused .*souls-game\.caddy \(above\): put back, Caddy not reloaded; nothing changed for souls\.game/);
  assert.equal(existsSync(old), false);
  assert.equal(count(), 0);
});

test('answers that are not the redirect after the reload: undone, the file before back and reloaded', () => {
  const before = '# the file before\nhttps://souls.game {\n  redir https://soul.game{uri} 308\n}\n';
  writeFileSync(old, before);
  const r = fd([], { FAKE_GET: `308 https://soul.game${P} -`, FAKE_POST: '404 - -' });
  assert.equal(r.code, 1, r.out);
  assert.match(r.last, /FAILED: souls\.game: GET is not marked X-Souls-Redirect .*, POST answers 404 - -; it was undone: .*souls-game\.caddy is what it was before this run and Caddy reloaded/);
  assert.equal(readFileSync(old, 'utf8'), before);
  assert.equal(count(), 2);
  rmSync(old);
});

test('installed: GET 301 and POST 308 to soul.game, marked; then a rerun is unchanged and reloads nothing', () => {
  const n = count();
  const r = fd();
  assert.equal(r.code, 0, r.out);
  assert.match(r.last, /^frontdoor-install: OK: .*; souls\.game redirects to https:\/\/soul\.game through this host's Caddy \(souls-game\.caddy installed as .*\)$/);
  assert.equal(readFileSync(old, 'utf8'), ours);
  assert.equal(readFileSync(live, 'utf8'), liveText, 'soul.game\'s file is untouched');
  assert.equal(count(), n + 1);
  const again = fd();
  assert.equal(again.code, 0, again.out);
  assert.match(again.last, /^frontdoor-install: unchanged: .*; souls\.game: .* is already this release's; Caddy not reloaded$/);
  assert.equal(count(), n + 1);
});

test('OLD_NAMES empty: soul.game alone, as before', () => {
  const r = fd([], { OLD_NAMES: '' });
  assert.equal(r.code, 0, r.out);
  assert.match(r.last, /^frontdoor-install: unchanged: .* is already the file this would install; Caddy not reloaded$/);
});
