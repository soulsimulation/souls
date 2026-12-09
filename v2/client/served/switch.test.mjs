// K43 (#6099): a world serves the client release a pin names by version and hash, with no Souls release and no
// restart. One machine's served folder answers a world's address through the site's real routes (v2/tools/origin/
// site.mjs, `siteRoutes`), which read it on each request. The releases are two real `soul` releases: the pinned one
// and the one soul published before it (pin.mjs `previousRelease`, whatever the pin's `supported` holds), each fetched
// and checked by hash once with pin.mjs (#7362), served from a stand-in release host. A home on the client the machine served before upgrades to the switched release with `node eden.mjs upgrade`.
// Scratch under .local/.

import { strict as assert } from 'node:assert';
import { spawn, spawnSync } from 'node:child_process';
import { createHash, randomBytes } from 'node:crypto';
import { mkdirSync, readFileSync, readdirSync, renameSync, rmSync, symlinkSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { dirname, join, resolve, sep } from 'node:path';
import { after, before, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { siteRoutes } from '../../tools/origin/site.mjs';
import { fetchRelease, previousRelease, readPin } from '../pin.mjs';
import { answer } from './serve.mjs';
import { switchRelease } from './switch.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const scratch = join(resolve(here, '../../..'), '.local', `switch-${randomBytes(4).toString('hex')}`);
const sha = (b) => createHash('sha256').update(b).digest('hex');
const lib = join(scratch, 'lib'), served = join(lib, 'client'), releases = join(scratch, 'releases');
const re = (v) => v.replaceAll('.', '\\.');
// The release the machine served before (soul's release before the pinned one), the pinned one, and the first again as
// a third switch.
const PIN = readPin(), BEFORE = previousRelease(PIN), SOULS_RELEASE = BEFORE.version, R1 = PIN.version, R2 = SOULS_RELEASE;
const pins = {}, clients = {}, commits = {};
let server, origin, site;
const untar = (tar, out) => {
  mkdirSync(out, { recursive: true });
  const t = spawnSync('tar', ['-xf', tar, '-C', out]);
  assert.equal(t.status, 0, String(t.stderr));
};

before(async () => {
  for (const d of [releases, join(scratch, 'web'), join(scratch, 'data')]) mkdirSync(d, { recursive: true });
  for (const r of [BEFORE, PIN]) {
    const file = await fetchRelease({ ...PIN, ...r }), tar = join(releases, `soul-client-${r.version}.tar`);
    writeFileSync(tar, readFileSync(file));
    const bytes = readFileSync(tar), set = join(scratch, `set-${r.version}`);
    pins[r.version] = { version: r.version, sha256: sha(bytes), bytes: bytes.length };
    untar(tar, set);
    clients[r.version] = readFileSync(join(set, 'eden.mjs'));
    commits[r.version] = JSON.parse(readFileSync(join(set, 'soul-client.json'), 'utf8')).commit;
  }
  // What the last Souls release put on the machine.
  untar(join(releases, `soul-client-${SOULS_RELEASE}.tar`), served);
  const routes = siteRoutes({ web: join(scratch, 'web'), data: join(scratch, 'data'), client: served, auth: {} });
  const stale = join(scratch, 'stale');
  untar(join(releases, `soul-client-${SOULS_RELEASE}.tar`), stale);
  server = createServer((req, res) => {
    const path = req.url.split('?')[0];
    if (path.startsWith('/releases/')) {   // the release host
      let body; try { body = readFileSync(join(releases, path.slice(10))); } catch { res.writeHead(404); return res.end(); }
      res.writeHead(200, { 'content-type': 'application/x-tar' }); return res.end(body);
    }
    if (path.startsWith('/hang/')) return; // a world that never answers
    if (path.startsWith('/stale/')) {      // a world on another machine, still on the folder it had
      const a = answer(stale, path);
      if (!a) { res.writeHead(404); return res.end(); }
      res.writeHead(a.status, { 'content-type': a.type }); return res.end(a.body);
    }
    if (!routes.handle(req, res)) { res.writeHead(404); res.end(); }
  });
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
  origin = `http://127.0.0.1:${server.address().port}`;
  site = `${origin}/w/eden`;
});
after(() => { server?.closeAllConnections(); server?.close(); rmSync(scratch, { recursive: true, force: true }); });

const config = async (world = site) => (await (await fetch(`${world}/v1/config`)).json()).soulClient;
const tree = (dir) => Object.fromEntries(readdirSync(dir, { recursive: true, withFileTypes: true }).filter((e) => e.isFile())
  .map((e) => { const p = join(e.parentPath, e.name); return [p.slice(dir.length + 1), sha(readFileSync(p))]; }));

/** A home on the client the Souls release served, as pair left it. */
function home() {
  const folder = join(scratch, 'home'), h = join(folder, '.souls');
  mkdirSync(join(h, 'bin'), { recursive: true });
  writeFileSync(join(h, 'config.json'), JSON.stringify({ worlds: { eden: { url: site, name: 'Eden' } }, souls: {}, client: SOULS_RELEASE, clientSite: site }));
  writeFileSync(join(h, 'bin', 'eden.mjs'), clients[SOULS_RELEASE]);
  writeFileSync(join(h, 'bin', 'skill.md'), readFileSync(join(served, 'skill.md')));
  writeFileSync(join(folder, 'eden.mjs'), clients[SOULS_RELEASE]);
  return { folder, h };
}
/** `node eden.mjs <args>` in the folder, as an agent runs it; its last line. */
function eden(folder, ...args) {
  return new Promise((ok) => {
    const p = spawn(process.execPath, ['eden.mjs', ...args], { cwd: folder, env: { PATH: process.env.PATH, SOULS_HOME: join(folder, '.souls') }, stdio: ['ignore', 'pipe', 'pipe'] });
    let o = '', err = '';
    p.stdout.on('data', (d) => { o += d; }); p.stderr.on('data', (d) => { err += d; });
    p.on('close', (code) => { try { ok(JSON.parse(o.trim().split('\n').at(-1))); } catch { ok({ unparsed: o + err, code }); } });
  });
}

test('K43 A1, A3: a world switches to the release a pin names, with no restart, and a home on the earlier client upgrades to it', async () => {
  const { folder, h } = home();
  assert.equal((await config()).version, SOULS_RELEASE, 'the world serves what the Souls release put there');

  // From the release host, checked on the world after the switch.
  const one = await switchRelease({ served, pin: pins[R1], from: `${origin}/releases/soul-client-${R1}.tar`, check: site });
  assert.deepEqual([one.ok, one.version, one.sha256, one.from.version, one.kept], [true, R1, pins[R1].sha256, SOULS_RELEASE, `${served}.previous`], JSON.stringify(one));
  const c1 = await config();
  assert.deepEqual([c1.version, c1.sha256, c1.commit], [R1, sha(clients[R1]), commits[R1]], 'the same world, not restarted, gives the new release');
  assert.deepEqual(Buffer.from(await (await fetch(`${site}/eden.mjs`)).arrayBuffer()), clients[R1]);
  assert.equal(JSON.parse(readFileSync(join(`${served}.previous`, 'soul-client.json'), 'utf8')).version, SOULS_RELEASE, 'the one before is kept');
  assert.deepEqual(readdirSync(lib).sort(), ['client', 'client.previous'], 'no staging left');

  const up = await eden(folder, 'upgrade');
  assert.deepEqual([up.ok, up.upgraded], [true, { from: SOULS_RELEASE, to: R1 }], JSON.stringify(up));
  assert.deepEqual(readFileSync(join(h, 'bin', 'eden.mjs')), clients[R1], 'the home runs the release the world serves');

  // The next switch, from a file on the machine (here the release before again: a switch takes any release a pin names).
  const two = await switchRelease({ served, pin: pins[R2], from: join(releases, `soul-client-${R2}.tar`), check: site });
  assert.deepEqual([two.version, two.from.version], [R2, R1]);
  assert.deepEqual([(await config()).version, (await config()).sha256], [R2, sha(clients[R2])]);

  // The same pin again changes nothing.
  const again = await switchRelease({ served, pin: pins[R2], from: join(releases, `soul-client-${R2}.tar`) });
  assert.equal(again.unchanged, true);
  assert.equal(JSON.parse(readFileSync(join(`${served}.previous`, 'soul-client.json'), 'utf8')).version, R1, 'the kept release stays the one before');
  console.log(`K43: ${SOULS_RELEASE} -> ${R1} (${pins[R1].sha256.slice(0, 12)}) -> ${R2} (${pins[R2].sha256.slice(0, 12)}) served without a restart; the home upgraded to each`);
});

test('K43 A2: a wrong hash is refused with a reason, and the release before keeps being served', async () => {
  const atStart = tree(lib), servedBefore = await config();
  // The one pin, given the other release's file: the bytes are not the ones named.
  // (the larger release's pin and the smaller one's file, so the length is in bounds and the hash is what refuses it)
  const [big, small] = pins[R1].bytes > pins[R2].bytes ? [R1, R2] : [R2, R1];
  const wrong = { ...pins[big] };
  await assert.rejects(switchRelease({ served, pin: wrong, from: join(releases, `soul-client-${small}.tar`) }),
    { code: 'switch.hash-mismatch', message: new RegExp(`hashes to ${pins[small].sha256}, not the pin's ${pins[big].sha256}; nothing changed`) });
  // A tampered file under the right name.
  const tampered = join(scratch, `soul-client-${R1}.tar`);
  const bytes = readFileSync(join(releases, `soul-client-${R1}.tar`));
  bytes[bytes.length - 1] ^= 1;
  writeFileSync(tampered, bytes);
  await assert.rejects(switchRelease({ served, pin: pins[R1], from: tampered }), { code: 'switch.hash-mismatch' });
  // From the command line, as the workflow runs it.
  const pinFile = join(scratch, 'release.json');
  writeFileSync(pinFile, JSON.stringify(wrong));
  const r = spawnSync(process.execPath, [join(here, 'switch.mjs'), '--served', served, '--pin', pinFile, '--from', tampered, '--check', site], { encoding: 'utf8' });
  const said = JSON.parse(r.stdout.trim());
  assert.deepEqual([r.status, said.ok, said.code], [1, false, 'switch.hash-mismatch'], r.stdout + r.stderr);
  assert.deepEqual(tree(lib), atStart, 'every file on the machine as it was, no staging left');
  assert.deepEqual(await config(), servedBefore, 'the world still serves the release before');
  console.log(`K43 A2: refused: ${said.message}`);
});

test('K43: a world that does not then give the new release gets the earlier folder back', async () => {
  const servedBefore = tree(served), before = await config();
  await assert.rejects(switchRelease({ served, pin: pins[R1], from: join(releases, `soul-client-${R1}.tar`), check: `${origin}/stale/w/eden` }),
    { code: 'switch.not-served', message: new RegExp(`gives ${re(R2)} .* not ${re(R1)} .*the earlier client is served again`) });
  assert.deepEqual(tree(served), servedBefore);
  assert.deepEqual(await config(), before);
  assert.deepEqual(readdirSync(lib).filter((n) => n.startsWith('.')), [], 'no staging left');
});

test('K43: a release past the pin\'s length is refused while it streams; a world that does not answer in time gets the earlier folder back', async () => {
  const atStart = tree(lib), before = await config();
  await assert.rejects(switchRelease({ served, pin: { ...pins[R1], bytes: 1000 }, from: `${origin}/releases/soul-client-${R1}.tar` }),
    { code: 'switch.too-large', message: /runs past 1000 bytes; nothing changed/ });
  assert.deepEqual(tree(lib), atStart);
  const servedBefore = tree(served), t0 = Date.now();
  await assert.rejects(switchRelease({ served, pin: pins[R1], from: join(releases, `soul-client-${R1}.tar`), check: `${origin}/hang/w/eden`, checkMs: 300 }),
    { code: 'switch.not-served', message: new RegExp(`gives no client, not ${re(R1)}`) });
  assert.ok(Date.now() - t0 < 5000, 'the check gave up in time');
  assert.deepEqual(tree(served), servedBefore, 'the old folder is back in place');
  assert.deepEqual(await config(), before, 'the world serves the release before');
  assert.deepEqual(readdirSync(lib).filter((n) => n.startsWith('.')), [], 'no staging left');
});

test('K43: a run after a stop between the two renames keeps the one copy left as the kept one', async () => {
  const was = (await config()).version;
  rmSync(`${served}.previous`, { recursive: true, force: true });
  renameSync(served, `${served}.previous`);   // the stop: the folder moved aside, the new one not yet in place
  const r = await switchRelease({ served, pin: pins[R1], from: join(releases, `soul-client-${R1}.tar`), check: site });
  assert.deepEqual([r.ok, r.version, r.from.version, r.kept], [true, R1, was, `${served}.previous`], JSON.stringify(r));
  assert.equal(JSON.parse(readFileSync(join(`${served}.previous`, 'soul-client.json'), 'utf8')).version, was, 'the one copy left was not deleted');
  assert.equal((await config()).version, R1);
});

test('K43: a rename that fails puts the old folder back, still served', async () => {
  const servedBefore = tree(served), before = await config();
  let failed = 0;
  const rename = (a, b) => {
    if (b === served && a.includes(`${sep}.client.`)) { failed++; throw Object.assign(new Error('injected rename failure'), { code: 'EIO' }); }
    return renameSync(a, b);
  };
  await assert.rejects(switchRelease({ served, pin: pins[R2], from: join(releases, `soul-client-${R2}.tar`), rename }), /injected rename failure/);
  assert.equal(failed, 1);
  assert.deepEqual(tree(served), servedBefore, 'the old folder is back in place');
  assert.deepEqual(await config(), before, 'and served');
  assert.deepEqual(readdirSync(lib).filter((n) => n.startsWith('.')), [], 'no staging left');
});

test('K43: a release holding a file soul-client.json does not list, or a link in place of a file, is refused', async () => {
  const atStart = tree(lib);
  const release = (name, change) => {
    const set = join(scratch, `set-${name}`), tar = join(scratch, `${name}.tar`);
    untar(join(releases, `soul-client-${R1}.tar`), set);
    change(set);
    assert.equal(spawnSync('tar', ['-cf', tar, '-C', set, '.'], { env: { ...process.env, COPYFILE_DISABLE: '1' } }).status, 0);
    return { from: tar, pin: { version: R1, sha256: sha(readFileSync(tar)) } };
  };
  const extra = release('extra', (set) => writeFileSync(join(set, 'extra.sh'), 'echo hi\n'));
  await assert.rejects(switchRelease({ served, ...extra }), { code: 'switch.not-a-release', message: /holds extra\.sh, not a file soul-client\.json lists/ });
  const link = release('link', (set) => { rmSync(join(set, 'skill.md')); symlinkSync('eden.mjs', join(set, 'skill.md')); });
  await assert.rejects(switchRelease({ served, ...link }), { code: 'switch.not-a-release', message: /holds skill\.md/ });
  assert.deepEqual(tree(lib), atStart);
});
