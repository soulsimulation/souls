// frontdoor-install.sh's older names (#4972): souls-game.caddy installed as sites/souls-game.caddy beside soul.game's
// file, on stand-ins for Caddy (validate, adapt), its reload and curl: the loopback services and the front door answer
// as a healthy machine's do (FAKE_CURL below), and souls.game asked through this host's Caddy as FAKE_GET / FAKE_POST say.
// soul.game's own file is the release's in every test but one, where both are installed in one run.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const here = new URL('.', import.meta.url).pathname;
const script = join(here, 'frontdoor-install.sh');
const ours = readFileSync(join(here, 'souls-game.caddy'), 'utf8');
/** A stand-in for curl: what a healthy machine answers on loopback and through the front door, and souls.game as
 *  FAKE_GET / FAKE_POST say ("<status> <location> <mark>", - for none). Prints as curl does for -D -, -o and -w. */
const FAKE_CURL = `
const a = process.argv.slice(2), opt = (k) => { const i = a.lastIndexOf(k); return i >= 0 ? a[i + 1] : undefined; };
const headers = []; a.forEach((x, i) => { if (x === '-H') headers.push(a[i + 1]); });
const url = new URL(a.filter((x) => /^https?:/.test(x)).at(-1)), m = opt('-X') ?? 'GET', p = url.pathname;
const old = (a.includes('--resolve') && opt('--resolve').startsWith('souls.game:')) || url.host === 'souls.game';
let status = 200, h = {}, body = '';
if (old) { const [s, l, o] = (process.env['FAKE_' + m] ?? '404 - -').split(' '); status = Number(s); if (l !== '-') h.location = l; if (o !== '-') h['x-souls-redirect'] = o; }
else if (headers.some((x) => /^upgrade: websocket/i.test(x))) status = 101;
else if (/^\\/w\\/[a-z-]+\\/v1\\/bootstrap$/.test(p) && !p.includes('no-such')) { h['x-souls-system'] = 'v2'; body = JSON.stringify({ gateway: p.replace('v1/bootstrap', 'v2/ws') }); }
else if (/^\\/w\\/[a-z-]+\\/mcp$/.test(p) && m === 'POST') { status = 401; h['x-souls-system'] = 'v2'; }
else if (/\\/v2\\/kinds$/.test(p) || p.startsWith('/v1/agent/') || p === '/.well-known/mcp/server.json') h['x-souls-system'] = 'v2';
else if (/^\\/w\\/[a-z-]+\\/$/.test(p)) { const w = p.split('/')[2]; h['x-souls-system'] = 'today'; h['x-frame-options'] = 'SAMEORIGIN'; body = '<script>window.__simConfig=' + JSON.stringify({ worldKey: w, worldId: w + '-1', worldPath: '/w/' + w }) + '</script>'; }
else { h['x-souls-system'] = 'today'; h['x-frame-options'] = 'SAMEORIGIN'; }
let out = '';
if (a.includes('-D')) out += 'HTTP/2 ' + status + '\\r\\n' + Object.entries(h).map(([k, v]) => k + ': ' + v + '\\r\\n').join('') + '\\r\\n';
if (opt('-o') !== '/dev/null') out += body;
if (a.includes('-w')) out += String(status);
process.stdout.write(out);
process.exit(a.some((x) => /^-[a-zA-Z]*f/.test(x)) && status >= 400 ? 22 : 0);
`;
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
exe(join(bin, 'curl'), `exec "${process.execPath}" "${join(bin, 'curl.mjs')}" "$@"`);
writeFileSync(join(bin, 'curl.mjs'), FAKE_CURL);
exe(join(bin, 'reload'), `[ -z "$FAKE_RELOAD_FAILS" ] || exit 1; echo reload >> "${reloads}"`);
const web = join(dir, 'web');
mkdirSync(web);
for (const f of ['pair.html', 'poster.html']) writeFileSync(join(web, f), '<!doctype html>');
const P = '/w/x/v1/front-check?x=1';
const right = { FAKE_GET: `301 https://soul.game${P} old-domain`, FAKE_POST: `308 https://soul.game${P} old-domain` };
const env = { ...process.env, PATH: `${bin}:${process.env.PATH}`, ETC: etc, ROUTES: routes, WEB: web, POSTER: web, SOULS_ETC: join(dir, 'souls-etc'), RELOAD: join(bin, 'reload'),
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
  assert.match(r.last, /FAILED: caddy validate refused .*souls-game\.caddy \(above\): .*souls-game\.caddy is what it was before this run, Caddy not reloaded; nothing changed for souls\.game/);
  assert.equal(existsSync(old), false);
  assert.equal(count(), 0);
});

test('a failed reload: the file before is put back from its copy beside soul.game\'s undo point; nothing changed', () => {
  const before = '# a hand-made site\nhttps://souls.game {\n  redir https://soul.game{uri} 308\n}\n';
  writeFileSync(old, before);
  const n = count();
  const r = fd([], { FAKE_RELOAD_FAILS: '1' });
  assert.equal(r.code, 1, r.out);
  assert.match(r.last, /FAILED: Caddy's reload with .*souls-game\.caddy failed: .*souls-game\.caddy is what it was before this run, Caddy still serves the file before; nothing changed for souls\.game/);
  assert.equal(readFileSync(old, 'utf8'), before);
  assert.equal(readFileSync(join(etc, 'souls-game.caddy.before-last-install'), 'utf8'), before, 'kept in Caddy\'s folder, outside sites/');
  assert.equal(count(), n);
  rmSync(old);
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

test('one run installs soul.game\'s file, then refuses souls.game: the last line says which half landed', () => {
  const original = readFileSync(join(etc, 'soul-game.caddy.before-moved'), 'utf8');
  writeFileSync(live, original);
  rmSync(old, { force: true });
  writeFileSync(join(etc, 'sites/hand.caddy'), 'souls.game {\n  reverse_proxy 127.0.0.1:4987\n}\n');
  const n = count();
  const r = fd();
  assert.equal(r.code, 1, r.out);
  assert.match(r.last, /^frontdoor-install: FAILED: souls\.game already has a site in sites\/hand\.caddy .*nothing changed for it; soul\.game's file did land, installed and checked: 1 worlds' \/v2\/ws and \/v2\/kinds, the connector, the directory's agent paths and the launcher through the front door; /);
  assert.equal(readFileSync(live, 'utf8'), liveText, 'soul.game\'s file is the release\'s');
  assert.equal(readFileSync(join(etc, 'soul-game.caddy.before-last-install'), 'utf8'), original, 'its undo point is the file before');
  assert.equal(existsSync(old), false);
  assert.equal(count(), n + 1, 'one reload, soul.game\'s');
  rmSync(join(etc, 'sites/hand.caddy'));
});
