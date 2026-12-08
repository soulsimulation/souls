// The pick-up of a `soul` release by version and hash (K36b #6094): the pin read and checked, a release taken only when
// its bytes are the pin's and its kit speaks the world's protocol, unpacked and checked by K43's switch, and the world's
// minVersion written into the served soul-client.json. A made-up release, so nothing here reaches the network.
//   node --test v2/client/pin.test.mjs

import { strict as assert } from 'node:assert';
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, test } from 'node:test';
import { check, checkProtocol, fetchRelease, PIN, pinTo, readPin, served, worldProtocol } from './pin.mjs';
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
