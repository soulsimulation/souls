// The served set and the release's manifest (Engine v2 R17, #2818): what `release.sh bundle` puts in client.tar is
// what its soul-client.json describes and what the manifest names, file by file. The served set is the `soul` release
// the pin names (K36b #6094, ../release.json), at the pin's version, not the world release's; fetched by hash (pin.mjs).
// Needs no build: the release's programs and the daemon's library are stand-ins here (their bytes are not what is checked).

import { strict as assert } from 'node:assert';
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { after, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { pinnedClient } from '../test/compat/pinned/source.mjs';
import { served as fetchServed } from '../pin.mjs';
import { answer, servedNames } from './serve.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const v2 = resolve(here, '../..');
const dir = mkdtempSync(join(tmpdir(), 'souls-r17-served-'));
after(() => rmSync(dir, { recursive: true, force: true }));
const sha = (b) => createHash('sha256').update(b).digest('hex');
const pinned = JSON.parse(readFileSync(join(v2, 'client/release.json'), 'utf8')).version;
// #7362: the served set is the pinned release's, fetched once by hash (pin.mjs `served`), never one built from a copy.
let set;
const servedSet = async () => {
  if (!set) { const out = join(dir, 'pinned-set'); set = { out, client: await fetchServed({ out }) }; }
  return set;
};

test('A2: each served file\'s version, length and hash equal the manifest\'s', () => {
  const bins = join(dir, 'bins'), page = join(dir, 'page'), pkg = join(dir, 'pkg'), out = join(dir, 'bundle'), x = join(dir, 'x');
  for (const d of [bins, page, pkg, x]) mkdirSync(d);
  for (const b of ['worldd', 'gatewayd', 'directoryd', 'deploy', 'gateway-upgrade', 'world-aside', 'assets-check', 'store-copy', 'templates']) writeFileSync(join(bins, b), `#!/bin/sh\n# ${b}\n`);
  writeFileSync(join(page, 'index.html'), '<!doctype html>');
  writeFileSync(join(pkg, 'replica.js'), 'export function initSync() {}\n');
  writeFileSync(join(pkg, 'replica_bg.wasm'), Buffer.from([0, 0x61, 0x73, 0x6d, 1, 0, 0, 0]));
  const r = spawnSync('bash', [join(v2, 'tools/ops/release/release.sh'), 'bundle', out, 'a'.repeat(40), '2.5.0', bins, page, join(v2, 'client'), pkg], { encoding: 'utf8' });
  assert.equal(r.status, 0, r.stderr + r.stdout);

  const manifest = JSON.parse(readFileSync(join(out, 'manifest.json'), 'utf8'));
  spawnSync('tar', ['-xf', join(out, 'artifacts/client.tar'), '-C', x]);
  const client = JSON.parse(readFileSync(join(x, 'soul-client.json'), 'utf8'));
  // creator.md joins them once G7 (#2796) adds v2/client/skills/creator.md.
  assert.deepEqual(manifest.served.map((f) => f.served).sort(), client.files.map((f) => f.name));
  for (const n of ['eden.mjs', 'instructions.md', 'replica.js', 'replica_bg.wasm', 'skill.md']) assert.ok(client.files.some((f) => f.name === n), n);
  const rows = [];
  for (const m of manifest.served) {
    const bytes = readFileSync(join(x, m.served)), d = client.files.find((f) => f.name === m.served);
    assert.deepEqual({ version: d.version, hash: `1220${d.sha256}`, bytes: d.bytes }, { version: m.version, hash: m.hash, bytes: m.bytes }, m.served);
    assert.deepEqual({ hash: `1220${sha(bytes)}`, bytes: bytes.length }, { hash: m.hash, bytes: m.bytes }, `${m.served} on disk`);
    rows.push(`${m.served} ${m.version} ${m.bytes} ${m.hash.slice(0, 16)}`);
  }
  // The manifest is the world release's (2.5.0); the served client is the pinned `soul` release, at its own version.
  assert.equal(manifest.version, '2.5.0');
  // The frozen parts: one version line, `name: souls`, and soulClient's shape for the client and its skill.
  const eden = readFileSync(join(x, 'eden.mjs'), 'utf8');
  assert.deepEqual(eden.match(/^const VERSION = "[^"]*";$/gm), [`const VERSION = "${pinned}";`]);
  assert.match(readFileSync(join(x, 'skill.md'), 'utf8'), new RegExp(`^---\\nname: souls\\n[\\s\\S]*version: "${pinned.replaceAll('.', '\\.')}"`));
  // A release on the soul line (0.1.0 on) adds `line: "soul"` after the version; the frozen keys keep their order.
  if ('line' in client) assert.equal(client.line, 'soul');
  assert.deepEqual(Object.keys(client).filter((k) => k !== 'line').slice(0, 6), ['contract', 'version', 'bytes', 'sha256', 'minVersion', 'skill']);
  assert.deepEqual({ v: client.version, b: client.bytes, s: client.sha256 }, { v: pinned, b: Buffer.byteLength(eden), s: sha(Buffer.from(eden)) });
  // Served at a world's address: /v1/config gives soulClient, a file its bytes.
  // (#6398: the world's window, the pin's minVersion and supported, laid over it)
  const pin = JSON.parse(readFileSync(join(v2, 'client/release.json'), 'utf8'));
  assert.deepEqual(JSON.parse(answer(x, '/w/eden/v1/config').body).soulClient, { ...client, minVersion: pin.minVersion, supported: pin.supported.map((r) => r.version) });
  assert.deepEqual(answer(x, '/w/eden/eden.mjs').body, Buffer.from(eden));
  assert.equal(answer(x, '/w/eden/soul-client.json'), null);
  console.log(`A2: manifest served rows equal soul-client.json and the bytes:\n  ${rows.join('\n  ')}`);
});

test('the served client carries the land verbs\' ground model and its zod (#3695): land loads from the unpacked client', async () => {
  const client = await pinnedClient();
  assert.ok(existsSync(join(client.root, 'node_modules/zod/package.json')), 'zod rides along');
  // The daemon imports the land verbs this way (`worldBatch`); a client without zod refused them `land.unavailable`.
  const land = await client.module('creator/terrain/land.mjs');
  assert.equal(typeof land.landOps, 'function');
});

test('K37 (#6088): /soul.mjs and /eden.mjs answer with the same bytes whichever name the release has; each check line names its own file', async () => {
  const { out: release } = await servedSet();
  const name0 = ['soul.mjs', 'eden.mjs'].find((n) => existsSync(join(release, n)));
  const bytes = readFileSync(join(release, name0)), hex = sha(bytes);
  // A release of either name alone: the same files under that one name.
  const first = join(dir, 'names-eden'), named = join(dir, 'names-soul');
  for (const [to, keep] of [[first, 'eden.mjs'], [named, 'soul.mjs']]) {
    mkdirSync(to);
    for (const f of readdirSync(release)) if (!/^(soul|eden)\.mjs/.test(f)) writeFileSync(join(to, f), readFileSync(join(release, f)));
    writeFileSync(join(to, keep), bytes);
    writeFileSync(join(to, `${keep}.sha256`), `${hex}  ${keep}\n`);
  }
  for (const r of [first, named]) {
    for (const name of ['soul.mjs', 'eden.mjs']) {
      const a = answer(r, `/w/eden/${name}`), check = answer(r, `/w/eden/${name}.sha256`);
      assert.deepEqual([a.status, a.type, a.body], [200, 'text/javascript; charset=utf-8', bytes], `${r}: ${name}`);
      assert.equal(check.body.toString(), `${hex}  ${name}\n`, `${r}: ${name}.sha256`);
      // As an agent checks it: the file and its check line fetched under one name, in a new folder.
      const got = join(dir, `got-${name}-${r === first ? 'eden' : 'soul'}`);
      mkdirSync(got);
      writeFileSync(join(got, name), a.body); writeFileSync(join(got, `${name}.sha256`), check.body);
      const c = spawnSync('shasum', ['-a', '256', '-c', `${name}.sha256`], { cwd: got, encoding: 'utf8' });
      if (c.error?.code !== 'ENOENT') assert.equal(c.stdout.trim(), `${name}: OK`, c.stderr);
    }
  }
  assert.equal(answer(join(dir, 'names-none'), '/w/eden/soul.mjs'), null, 'a folder with neither answers nothing');
});

test('pair prints its approval as plain lines: the link alone, the site to sign in to, the code, the world page', async () => {
  const { approvalText } = await (await pinnedClient()).module('cli/souls.mjs');
  const link = 'https://soul.game/pair?request=r_1';
  assert.equal(approvalText({ link, code: 'KQ7-4XM' }),
    'Approve this Soul: open this link while signed in to soul.game, and check it shows the code KQ7-4XM:\n' +
    `${link}\nThe card also appears on the world page if it is open.\n`);
});

test('#6341: every name the set\'s soul-client.json lists is served, a newly listed one too, and nothing else', async () => {
  const { out: release, client: c } = await servedSet();
  const out = join(dir, 'listed');
  mkdirSync(out);
  for (const f of readdirSync(release)) writeFileSync(join(out, f), readFileSync(join(release, f)));
  assert.deepEqual([...servedNames(out)].sort(), c.files.map((f) => f.name).filter((n) => !n.includes('/')).sort());
  for (const name of servedNames(out)) assert.deepEqual(answer(out, `/w/eden/${name}`)?.body, readFileSync(join(out, name)), name);
  assert.ok(servedNames(out).has('safety.md'), 'the safety page is listed, so served');
  // one more file in the list is served with no code change, its type by its ending
  writeFileSync(join(out, 'later.md'), 'a page a later release adds');
  writeFileSync(join(out, 'soul-client.json'), JSON.stringify({ ...c, files: [...c.files, { name: 'later.md' }, { name: '../soul-client.json' }, { name: 'x/../soul-client.json' }] }));
  const later = answer(out, '/w/eden/later.md');
  assert.deepEqual([later.status, later.type, later.body.toString()], [200, 'text/markdown; charset=utf-8', 'a page a later release adds']);
  for (const path of ['/w/eden/nowhere.md', '/w/eden/soul-client.json', '/w/eden/x/../soul-client.json', '/w/eden/..']) assert.equal(answer(out, path), null, path);
});
