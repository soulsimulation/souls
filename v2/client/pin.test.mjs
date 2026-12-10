// The pick-up of a `soul` release by version and hash (K36b #6094): the pin read and checked, a release taken only when
// its bytes are the pin's and its kit speaks the world's protocol, unpacked and checked by K43's switch, and the world's
// minVersion written into the served soul-client.json. A made-up release, so nothing here reaches the network.
//   node --test v2/client/pin.test.mjs

import { strict as assert } from 'node:assert';
import { spawn, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { delimiter, join } from 'node:path';
import { after, test } from 'node:test';
import { check, checkProtocol, download, fetchRelease, PIN, pinTo, previousRelease, readPin, releaseVerdict, REPOSITORY, served, SOULS, stale, worldProtocol } from './pin.mjs';
import { answer } from './served/serve.mjs';

const dir = mkdtempSync(join(tmpdir(), 'souls-k36b-pin-'));
after(() => rmSync(dir, { recursive: true, force: true }));
const sha = (b) => createHash('sha256').update(b).digest('hex');

/** A release file as soul's release workflow packs one: the served files and soul-client.json listing them. */
function release(version, at = join(dir, `release-${version}`)) {
  const set = join(at, 'set');
  mkdirSync(set, { recursive: true });
  const client = Buffer.from(`#!/usr/bin/env node\nconst VERSION = "${version}";\n`);
  writeFileSync(join(set, 'eden.mjs'), client);
  writeFileSync(join(set, 'skill.md'), '---\nname: souls\n---\n');
  const files = ['eden.mjs', 'skill.md'].map((name) => { const b = readFileSync(join(set, name)); return { name, version, bytes: b.length, sha256: sha(b) }; });
  writeFileSync(join(set, 'soul-client.json'), JSON.stringify({ contract: 'souls-v2/1', version, bytes: client.length, sha256: sha(client), minVersion: '0.0.0', files }));
  const tar = join(at, `soul-client-${version}.tar`);
  assert.equal(spawnSync('tar', ['-cf', tar, '-C', set, '.'], { env: { ...process.env, COPYFILE_DISABLE: '1' } }).status, 0);
  const b = readFileSync(tar);
  return { tar, pin: { version, sha256: sha(b), bytes: b.length, kit: { version: '2.1', protocol: 2 }, minVersion: '0.150.0', supported: [] }, clientSha256: sha(client) };
}

test('the pin in this checkout names a release by version, hash and length, and a kit of the world\'s protocol', () => {
  const pin = readPin();
  assert.match(pin.version, /^\d+\.\d+\.\d+$/);
  assert.match(pin.sha256, /^[0-9a-f]{64}$/);
  assert.ok(pin.bytes > 0);
  assert.equal(pin.kit.protocol, worldProtocol());
  assert.doesNotThrow(() => checkProtocol(pin));
});

test('a pin without its hash, its length, its kit or minVersion is refused by name', () => {
  const good = JSON.parse(readFileSync(PIN, 'utf8'));
  for (const bad of [{ sha256: 'abc' }, { bytes: 0 }, { kit: { version: '2.1' } }, { minVersion: '1' }, { supported: null }, { supported: [{ version: '1.0.0' }] }]) {
    const f = join(dir, 'bad.json');
    writeFileSync(f, JSON.stringify({ ...good, ...bad }));
    assert.throws(() => readPin(f), { code: 'pin.bad' }, JSON.stringify(bad));
  }
});

test('the served set is the pinned release, checked, with the world\'s minVersion in its soul-client.json', async () => {
  const r = release('1.2.3'), out = join(dir, 'served');
  const c = await served({ out, pin: r.pin, from: r.tar, cache: join(dir, 'cache'), protocol: 2, release: '0.158' });
  assert.equal(c.version, '1.2.3');
  assert.equal(c.sha256, r.clientSha256);
  assert.deepEqual(readdirSync(out).sort(), ['eden.mjs', 'release.json', 'skill.md', 'soul-client.json']);
  assert.equal(JSON.parse(readFileSync(join(out, 'soul-client.json'), 'utf8')).minVersion, '0.150.0');
  // #6398: the pin's copy beside the set names the world; it is not a served file
  assert.deepEqual(JSON.parse(readFileSync(join(out, 'release.json'), 'utf8')), { ...r.pin, world: { release: '0.158', protocol: 2, kit: '2.1' } });
  assert.equal(answer(out, '/w/eden/release.json'), null);
  // cached by its hash: a second pick-up reads no source
  assert.ok(existsSync(join(dir, 'cache', `soul-client-1.2.3-${r.pin.sha256}.tar`)));
  const again = await fetchRelease(r.pin, { cache: join(dir, 'cache'), fetchFile: () => assert.fail('fetched again') });
  assert.equal(sha(readFileSync(again)), r.pin.sha256);
});

test('bytes that are not the pin\'s are refused and never cached; a kit of another protocol is refused before any fetch', async () => {
  const r = release('1.2.4'), other = release('1.2.5'), out = join(dir, 'refused'), cache = join(dir, 'cache-refused');
  await assert.rejects(served({ out, pin: r.pin, from: other.tar, cache, protocol: 2 }), { code: 'pin.hash-mismatch' });
  assert.deepEqual(existsSync(cache) ? readdirSync(cache) : [], []);
  assert.equal(existsSync(out), false);
  let fetched = 0;
  await assert.rejects(served({ out, pin: { ...r.pin, kit: { version: '3.1', protocol: 3 } }, cache, protocol: 2, fetchFile: () => { fetched++; } }), { code: 'pin.protocol' });
  assert.equal(fetched, 0);
  // a release whose files are not those its soul-client.json lists is refused by the switch's own check
  const forged = release('1.2.6');
  writeFileSync(join(dir, 'release-1.2.6/set/skill.md'), 'changed');
  assert.equal(spawnSync('tar', ['-cf', forged.tar, '-C', join(dir, 'release-1.2.6/set'), '.'], { env: { ...process.env, COPYFILE_DISABLE: '1' } }).status, 0);
  const b = readFileSync(forged.tar);
  await assert.rejects(served({ out, pin: { ...forged.pin, sha256: sha(b), bytes: b.length }, from: forged.tar, cache, protocol: 2 }), { code: 'switch.file-mismatch' });
});

test('check takes the pinned release and each supported one, by hash', async () => {
  const pinned = release('2.0.0'), older = release('1.9.0'), cache = join(dir, 'cache-check');
  // the supported release comes from its own source (gh in the real check); here, a copy into the cache's name
  const fetchFile = (r, to) => writeFileSync(to, readFileSync(r.version === '1.9.0' ? older.tar : pinned.tar));
  const out = await check({ pin: { ...pinned.pin, supported: [{ version: '1.9.0', sha256: older.pin.sha256, bytes: older.pin.bytes }] }, cache, scratch: join(dir, 'scratch'), protocol: 2, fetchFile });
  assert.deepEqual(out.releases.map((x) => [x.version, x.clientSha256, x.minVersion, !!x.supported]), [['2.0.0', pinned.clientSha256, '0.150.0', false], ['1.9.0', older.clientSha256, '0.150.0', true]]);
  assert.deepEqual(readdirSync(join(dir, 'scratch')), [], 'the check leaves no unpacked copy');
});

test('A2: pin <x.y.z> writes the release\'s hash, length and kit, and moves the window: the pin before is supported[0] and minVersion', () => {
  const f = join(dir, 'pin.json'), was = { version: '0.2.0', sha256: 'a'.repeat(64), bytes: 1 };
  writeFileSync(f, JSON.stringify({ ...was, kit: { version: '2.1', protocol: 2 }, minVersion: '0.1.0', supported: [{ version: '0.1.0', sha256: 'b'.repeat(64), bytes: 2 }], hold: 'waiting on a fix' }));
  const read = (v) => ({ version: v, sha256: 'c'.repeat(64), bytes: 3, clientSha256: 'd'.repeat(64), kit: { version: '2.2', sha256: 'e'.repeat(64), protocol: 2 } });
  const p = pinTo('0.3.0', { file: f, read });
  assert.deepEqual(p, { version: '0.3.0', sha256: 'c'.repeat(64), bytes: 3, kit: { version: '2.2', protocol: 2 }, minVersion: '0.2.0', supported: [was] });
  assert.deepEqual(p.supported.map((r) => r.version), ['0.2.0']);
  // the same version again keeps the window; a first pin's window is that release alone
  assert.deepEqual(pinTo('0.3.0', { file: f, read }), p);
  const first = join(dir, 'first-pin.json');
  assert.deepEqual([pinTo('0.3.0', { file: first, read }).minVersion, readPin(first).supported], ['0.3.0', []]);
});

test('a pin\'s hold is a reason; an empty one is refused', () => {
  const good = JSON.parse(readFileSync(PIN, 'utf8')), f = join(dir, 'hold.json');
  writeFileSync(f, JSON.stringify({ ...good, hold: 'the 0.5 walk fails' }));
  assert.equal(readPin(f).hold, 'the 0.5 walk fails');
  writeFileSync(f, JSON.stringify({ ...good, hold: ' ' }));
  assert.throws(() => readPin(f), { code: 'pin.bad' });
});

test('A3: check fails when a supported release cannot be fetched', async () => {
  const pinned = release('3.0.0'), cache = join(dir, 'cache-unreachable');
  const fetchFile = (r, to) => {
    if (r.version !== '3.0.0') throw Object.assign(new Error(`gh release download v${r.version}: release not found`), { code: 'pin.unreachable' });
    writeFileSync(to, readFileSync(pinned.tar));
  };
  const pin = { ...pinned.pin, minVersion: '2.9.0', supported: [{ version: '2.9.0', sha256: 'f'.repeat(64), bytes: 10 }] };
  await assert.rejects(check({ pin, cache, scratch: join(dir, 'scratch-unreachable'), protocol: 2, fetchFile }), { code: 'pin.unreachable' });
  // and when its bytes are not the pin's
  await assert.rejects(check({ pin, cache, scratch: join(dir, 'scratch-unreachable'), protocol: 2, fetchFile: (r, to) => writeFileSync(to, readFileSync(pinned.tar)) }), { code: 'pin.hash-mismatch' });
});

test('A1: a world\'s /v1/config lays the pin\'s minVersion and supported over soulClient and names the world', async () => {
  const r = release('4.0.0'), out = join(dir, 'served-config');
  const pin = { ...r.pin, minVersion: '3.9.0', supported: [{ version: '3.9.0', sha256: 'f'.repeat(64), bytes: 10 }] };
  await served({ out, pin, from: r.tar, cache: join(dir, 'cache-config'), protocol: 2, release: '0.159' });
  const c = JSON.parse(answer(out, '/w/eden/v1/config').body);
  assert.deepEqual([c.soulClient.version, c.soulClient.minVersion, c.soulClient.supported], ['4.0.0', '3.9.0', ['3.9.0']]);
  assert.deepEqual(c.world, { release: '0.159', protocol: 2, kit: '2.1' });
  // a set with no pin's copy (one a machine's switch laid alone) answers its soul-client.json as it is
  rmSync(join(out, 'release.json'));
  assert.deepEqual(JSON.parse(answer(out, '/w/eden/v1/config').body), { soulClient: JSON.parse(readFileSync(join(out, 'soul-client.json'), 'utf8')) });
});

// #6559: `stale`, on fixture answers. `gh api` answers by path; the client repository's newest release, the newest kit
// here and the client repository's kit pin (base64, as the contents endpoint gives it).
const answers = ({ releases = ['v0.4.3', 'v0.4.2', 'v0.4.1'], kits = ['refs/tags/kit-2.1', 'refs/tags/kit-2.2'], kitPin = '2.2' } = {}) => ({
  [`repos/${REPOSITORY}/releases`]: releases,
  [`repos/${SOULS}/git/matching-refs/tags/kit-`]: kits,
  [`repos/${REPOSITORY}/contents/kit.pin.json`]: [Buffer.from(JSON.stringify({ version: kitPin, sha256: 'a'.repeat(64) })).toString('base64')],
});
const pinAt = (version, extra = {}) => ({ version, sha256: 'a'.repeat(64), bytes: 1, kit: { version: '2.2', protocol: 2 }, minVersion: version, supported: [], ...extra });
const site = (version, status = 200) => async (url) => ({ ok: status === 200, status, json: async () => ({ soulClient: { version }, url }) });

test('the release before the pin is soul\'s newest published one older than it, named by its own hash and length', () => {
  const pin = { version: '0.6.0' }, h = 'a'.repeat(64);
  const ask = () => ['v0.6.0', 'v0.10.0', 'v0.4.3', 'v0.5.0', 'not-a-version'];
  const read = (v) => ({ version: v, sha256: h, bytes: 10, kit: { version: '2.2', protocol: 2 } });
  assert.deepEqual(previousRelease(pin, { ask, read }), { version: '0.5.0', sha256: h, bytes: 10 });
  assert.throws(() => previousRelease({ version: '0.4.3' }, { ask, read }), /no release before 0\.4\.3/);
  assert.throws(() => previousRelease(pin, { ask, read: () => ({ version: '0.5.0' }) }), /needs/);
});

test('#6559 A1: stale on a pin one release behind answers behind and names both versions; versions compare as numbers', async () => {
  const a = answers({ releases: ['v0.10.0', 'v0.9.0', 'kit-2.2', 'v0.9.1'] });
  const s = await stale({ pin: pinAt('0.9.1'), ask: (path) => a[path] });
  assert.deepEqual(s.client, { state: 'behind', pin: '0.9.1', newest: '0.10.0' });
  assert.equal(s.equal, false);
  assert.match(s.lines[0], /0\.9\.1.*0\.10\.0 \(behind\)/);
  assert.equal(s.site, undefined, 'no site asked, none compared');
  const same = await stale({ pin: pinAt('0.4.3'), ask: (path) => answers()[path], site: 'https://world.example', get: site('0.4.3') });
  assert.deepEqual([same.equal, same.client.state, same.site.state, same.site.site, same.kit.state], [true, 'equal', 'equal', 'https://world.example/w/eden/v1/config', 'equal']);
});

test('#6559 stale: what a site serves and soul\'s kit pin, each against its own; one that cannot be compared is unknown', async () => {
  const s = await stale({ pin: pinAt('0.4.3'), ask: (path) => answers({ kitPin: '2.1' })[path], site: 'https://world.example', get: site('0.4.2') });
  assert.deepEqual([s.client.state, s.site.state, s.site.serves, s.kit], ['equal', 'behind', '0.4.2', { state: 'behind', pin: '2.1', newest: '2.2' }]);
  assert.equal(s.equal, false);
  const down = await stale({ pin: pinAt('0.4.3'), ask: () => { throw new Error('gh: HTTP 404'); }, site: 'https://world.example', get: site('0.4.3', 502) });
  assert.deepEqual([down.client.state, down.site.state, down.kit.state, down.equal], ['unknown', 'unknown', 'unknown', false]);
  assert.match(down.site.message, /answered 502/);
  assert.match(down.lines.join('\n'), /not compared: gh: HTTP 404/);
});

test('#6559 A2: the release\'s line: a real run stops on a pin behind with no hold, a dry run prints it and goes on, a hold passes', async () => {
  const s = await stale({ pin: pinAt('0.4.2'), ask: (path) => answers()[path] });
  const real = releaseVerdict(s, { dryRun: false });
  assert.equal(real.stop, true);
  assert.equal(real.lines[0], 'Stopped: the client pin 0.4.2 is behind soul\'s newest release 0.4.3: move it with `node v2/client/pin.mjs pin 0.4.3`, or give v2/client/release.json a "hold": "<reason>".');
  const dry = releaseVerdict(s, { dryRun: true });
  assert.deepEqual([dry.stop, dry.lines[0].startsWith('A real run would stop here: the client pin 0.4.2 is behind soul\'s newest release 0.4.3')], [false, true]);
  const held = releaseVerdict(await stale({ pin: pinAt('0.4.2', { hold: 'the 0.4.3 walk fails' }), ask: (path) => answers()[path] }), { dryRun: false });
  assert.deepEqual([held.stop, held.lines[0]], [false, 'Held: the client pin 0.4.2 is behind soul\'s newest release 0.4.3; the pin\'s hold: the 0.4.3 walk fails']);
  assert.equal(releaseVerdict(await stale({ pin: pinAt('0.4.3'), ask: (path) => answers()[path] }), { dryRun: false }).stop, false);
  // a comparison that cannot be made warns and goes on: it does not say the pin is behind
  const unknown = releaseVerdict(await stale({ pin: pinAt('0.4.2'), ask: () => { throw new Error('gh: HTTP 401'); } }), { dryRun: false });
  assert.deepEqual([unknown.stop, unknown.warn], [false, true]);
});

test('#6559 A1, A2: the command itself, with gh answering from fixtures: stale answers behind; stale --release stops a real run only', () => {
  const bin = join(dir, 'fake-gh'), log = join(dir, 'gh-calls.txt');
  mkdirSync(bin, { recursive: true });
  writeFileSync(join(bin, 'gh'), `#!/usr/bin/env node
const fs = require('node:fs'), [, , cmd, path] = process.argv;
fs.appendFileSync(${JSON.stringify(log)}, process.argv.slice(2).join(' ') + '\\n');
const a = JSON.parse(process.env.FAKE_GH_ANSWERS)[path];
if (cmd !== 'api' || !a) { process.stderr.write('HTTP 404 ' + path); process.exit(1); }
process.stdout.write(a.join('\\n') + '\\n');
`);
  chmodSync(join(bin, 'gh'), 0o755);
  const run = (pin, args, env = {}) => {
    const f = join(dir, `cli-pin-${pin.version}-${pin.hold ? 'held' : 'free'}.json`);
    writeFileSync(f, JSON.stringify(pin));
    const r = spawnSync(process.execPath, [join(import.meta.dirname, 'pin.mjs'), 'stale', '--pin', f, ...args], {
      encoding: 'utf8', env: { ...process.env, PATH: `${bin}${delimiter}${process.env.PATH}`, FAKE_GH_ANSWERS: JSON.stringify(answers()), GITHUB_STEP_SUMMARY: '', ...env } });
    return { status: r.status, out: r.stdout };
  };
  const json = run(pinAt('0.4.2'), []);
  assert.equal(json.status, 0);
  const s = JSON.parse(json.out);
  assert.deepEqual([s.client, s.equal], [{ state: 'behind', pin: '0.4.2', newest: '0.4.3' }, false]);
  assert.match(readFileSync(log, 'utf8'), /^api repos\/soulsimulation\/soul\/releases --paginate --jq /m);

  const dry = run(pinAt('0.4.2'), ['--release'], { DRY_RUN: 'true' });
  assert.deepEqual([dry.status, /^A real run would stop here: the client pin 0\.4\.2 is behind soul's newest release 0\.4\.3/.test(dry.out)], [0, true]);
  const real = run(pinAt('0.4.2'), ['--release'], { DRY_RUN: 'false' });
  assert.equal(real.status, 1);
  assert.match(real.out, /^Stopped: .*0\.4\.2.*0\.4\.3: move it with `node v2\/client\/pin\.mjs pin 0\.4\.3`/m);
  assert.match(real.out, /^::error title=Client pin behind::Stopped:/m);
  const held = run(pinAt('0.4.2', { hold: 'waiting on a fix' }), ['--release'], { DRY_RUN: 'false' });
  assert.deepEqual([held.status, /^Held: .*waiting on a fix$/m.test(held.out)], [0, true]);
  assert.equal(run(pinAt('0.4.3'), ['--release'], { DRY_RUN: 'false' }).status, 0);
});

test('#7072: two processes fetching into one cache at once each write their own part file; both end with the pinned hash', async () => {
  const r = release('4.0.0'), cache = join(dir, 'cache-race'), script = join(dir, 'fetch-slowly.mjs');
  // each process writes the release in small pieces, a pause between them, so the two downloads overlap
  writeFileSync(script, `import { closeSync, openSync, readFileSync, writeSync } from 'node:fs';
import { fetchRelease } from ${JSON.stringify(new URL('./pin.mjs', import.meta.url).href)};
const [pin, cache, tar] = [JSON.parse(process.argv[2]), process.argv[3], process.argv[4]];
const slowly = (_r, to) => {
  const b = readFileSync(tar), fd = openSync(to, 'w'), step = Math.ceil(b.length / 20);
  for (let at = 0; at < b.length; at += step) { writeSync(fd, b, at, Math.min(step, b.length - at)); Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 15); }
  closeSync(fd);
};
try { console.log(JSON.stringify({ ok: true, file: await fetchRelease(pin, { cache, fetchFile: slowly }) })); }
catch (e) { console.log(JSON.stringify({ ok: false, code: e.code, message: e.message })); }
`);
  const one = () => new Promise((done) => {
    const c = spawn(process.execPath, [script, JSON.stringify(r.pin), cache, r.tar], { stdio: ['ignore', 'pipe', 'inherit'] });
    let out = ''; c.stdout.on('data', (d) => { out += d; }); c.on('close', () => done(JSON.parse(out.trim().split('\n').at(-1))));
  });
  const both = await Promise.all([one(), one()]);
  for (const x of both) {
    assert.equal(x.ok, true, x.message);
    assert.equal(sha(readFileSync(x.file)), r.pin.sha256);
  }
  assert.deepEqual(readdirSync(cache), [`soul-client-4.0.0-${r.pin.sha256}.tar`]);
});

test('a gh download that fails or times out is tried once more, then refused pin.unreachable, never left hanging', () => {
  const r = { version: '1.2.3' }, calls = [];
  const timedOut = (cmd, args, opts) => { calls.push(opts); return { error: Object.assign(new Error('spawnSync gh ETIMEDOUT'), { code: 'ETIMEDOUT' }), status: null }; };
  assert.throws(() => download(r, join(dir, 'never.tar'), { run: timedOut, timeout: 5000 }), (e) => e.code === 'pin.unreachable' && /2 tries/.test(e.message) && /no answer in 5 s/.test(e.message));
  assert.equal(calls.length, 2);
  assert(calls.every((o) => o.timeout === 5000 && o.killSignal === 'SIGKILL'), 'each try is bounded');
  let n = 0;
  const secondWorks = () => (++n === 1 ? { status: 1, stderr: 'HTTP 403: API rate limit exceeded' } : { status: 0, stderr: '' });
  download(r, join(dir, 'second.tar'), { run: secondWorks });
  assert.equal(n, 2);
  assert.throws(() => download(r, join(dir, 'limited.tar'), { run: () => ({ status: 1, stderr: 'HTTP 403: API rate limit exceeded\n' }) }), /rate limit exceeded$/);
});
