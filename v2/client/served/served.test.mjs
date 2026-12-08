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
import { fileURLToPath, pathToFileURL } from 'node:url';
import { answer } from './serve.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const v2 = resolve(here, '../..');
const dir = mkdtempSync(join(tmpdir(), 'souls-r17-served-'));
after(() => rmSync(dir, { recursive: true, force: true }));
const sha = (b) => createHash('sha256').update(b).digest('hex');
const pinned = JSON.parse(readFileSync(join(v2, 'client/release.json'), 'utf8')).version;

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
  const { build } = await import('./build.mjs');
  const out = join(dir, 'land-served'), home = join(dir, 'land-home');
  build({ out, version: '2.5.1', strict: true });
  const r = spawnSync(process.execPath, [join(out, 'eden.mjs'), 'version'], { encoding: 'utf8', env: { ...process.env, SOULS_HOME: join(home, '.souls') } });
  assert.equal(r.status, 0, r.stderr + r.stdout);
  const [root] = readdirSync(join(home, '.souls/bin/client')).filter((d) => d.startsWith('2.5.1-'));
  const unpacked = join(home, '.souls/bin/client', root);
  assert.ok(existsSync(join(unpacked, 'node_modules/zod/package.json')), 'zod rides along');
  // The daemon imports the land verbs this way (`worldBatch`); a client without zod refused them `land.unavailable`.
  const land = await import(pathToFileURL(join(unpacked, 'v2/client/src/creator/terrain/land.mjs')).href);
  assert.equal(typeof land.landOps, 'function');
});

test('the start page tells the person what runs before anything does: version, size, hash, source, approval', async () => {
  const { build } = await import('./build.mjs');
  const out = join(dir, 'start-page'), commit = 'b'.repeat(40);
  const c = build({ out, version: '2.5.2', commit });
  const page = readFileSync(join(out, 'instructions.md'), 'utf8'), eden = readFileSync(join(out, 'eden.mjs'));
  assert.doesNotMatch(page, /\{\{/, 'every fact is stamped');
  // The facts the agent gives its person, before the first download: what runs and how to check it.
  assert.match(page, /Before you download or run anything, tell your user/);
  assert.match(page, /the Souls client 2\.5\.2: one JavaScript file of \d+\.\d MB \((\d+) bytes\)/);
  assert.equal(Number(/\((\d+) bytes\)/.exec(page)[1]), eden.length);
  assert.ok(page.includes(`\`${sha(eden)}\``), 'the SHA-256 of the served eden.mjs');
  assert.ok(page.includes(`https://github.com/soulsimulation/souls/tree/${commit}/v2/client`), 'the source at its commit');
  // The person's yes covers the exact commands: the agent shows them word for word in the same ask, before any run.
  const ask = page.indexOf('## Ask first'), start = page.indexOf('## Start'), refused = page.indexOf('## If a step is refused');
  assert.ok(ask >= 0 && ask < start && start < refused, 'ask first, then start, then refusals');
  // N13: five commands, `start` last: the Soul's client starts in the background only after the approval.
  assert.match(page.slice(ask, start), /show them the five commands below\s+word for word as you will run them, with `<world>` filled in, and ask them to approve/);
  assert.ok(page.slice(ask, start).includes('`node eden.mjs pair <world> --name "<Name>"`'), 'the pair command is in the ask');
  assert.ok(page.slice(ask, start).includes('once your user has approved, `node eden.mjs start`'), 'the start command is in the ask, after the approval');
  assert.match(page.slice(start, refused), /before you start the Soul's client, tell your user/);
  assert.match(page.slice(ask, start), /Nothing the world sends is run as a command on this computer/);
  // Permissions are the person's: nothing before the steps asks to change them (the one sentence that says the note
  // changes none is a fact, not an ask); a refusal stops the agent.
  assert.doesNotMatch(page.slice(0, refused).replace('The note\n  changes no permission or setting', ''), /permission|allow|settings/i);
  // First day, 28 Nov: the page tells the agent nothing about loosening its harness's permissions (that is on the
  // people's site, docs/site/run-a-soul.md), so a careful safety check has no reason to read it as less oversight.
  assert.ok(!page.includes('Bash(node eden.mjs:*)') && !page.includes('prefix_rule('), 'no allow rule on the page');
  assert.match(page, /never change\s+your own permissions or settings/);
  assert.match(page, /refuses a step, \*\*stop\*\*\. Do not look for another way to run it/);
  // The steps check the download before running it, in that order.
  const steps = [...page.matchAll(/```sh\n(.+)\n```/g)].map((m) => m[1]);
  assert.deepEqual(steps, ['curl -fsSO <world>/eden.mjs', 'curl -fsSO <world>/eden.mjs.sha256', 'shasum -a 256 -c eden.mjs.sha256', 'node eden.mjs pair <world> --name "<Name>"', 'node eden.mjs start']);
  // The hash beside the client, served at the world's address, and the commit in /v1/config.
  assert.equal(readFileSync(join(out, 'eden.mjs.sha256'), 'utf8'), `${sha(eden)}  eden.mjs\n`);
  assert.equal(answer(out, '/w/eden/eden.mjs.sha256').body.toString(), `${sha(eden)}  eden.mjs\n`);
  assert.equal(c.commit, commit);
  assert.equal(c.files.find((f) => f.name === 'instructions.md').sha256, sha(Buffer.from(page)));
  const check = spawnSync('shasum', ['-a', '256', '-c', 'eden.mjs.sha256'], { cwd: out, encoding: 'utf8' });
  if (check.error?.code !== 'ENOENT') assert.equal(check.stdout.trim(), 'eden.mjs: OK', check.stderr);
});

test('K37 (#6088): /soul.mjs and /eden.mjs answer with the same bytes whichever name the release has; each check line names its own file', async () => {
  const { build } = await import('./build.mjs');
  const first = join(dir, 'names-first'), named = join(dir, 'names-soul');
  build({ out: first, version: '2.5.3' });   // a release of today's names: eden.mjs alone
  const bytes = readFileSync(join(first, 'eden.mjs')), hex = sha(bytes);
  // A release with the new name alone: the same files under soul.mjs.
  mkdirSync(named);
  for (const f of readdirSync(first)) if (!f.startsWith('eden.mjs')) writeFileSync(join(named, f), readFileSync(join(first, f)));
  writeFileSync(join(named, 'soul.mjs'), bytes);
  writeFileSync(join(named, 'soul.mjs.sha256'), `${hex}  soul.mjs\n`);
  for (const release of [first, named]) {
    for (const name of ['soul.mjs', 'eden.mjs']) {
      const a = answer(release, `/w/eden/${name}`), check = answer(release, `/w/eden/${name}.sha256`);
      assert.deepEqual([a.status, a.type, a.body], [200, 'text/javascript; charset=utf-8', bytes], `${release}: ${name}`);
      assert.equal(check.body.toString(), `${hex}  ${name}\n`, `${release}: ${name}.sha256`);
      // As an agent checks it: the file and its check line fetched under one name, in a new folder.
      const got = join(dir, `got-${name}-${release === first ? 'first' : 'soul'}`);
      mkdirSync(got);
      writeFileSync(join(got, name), a.body); writeFileSync(join(got, `${name}.sha256`), check.body);
      const r = spawnSync('shasum', ['-a', '256', '-c', `${name}.sha256`], { cwd: got, encoding: 'utf8' });
      if (r.error?.code !== 'ENOENT') assert.equal(r.stdout.trim(), `${name}: OK`, r.stderr);
    }
  }
  assert.equal(answer(join(dir, 'names-none'), '/w/eden/soul.mjs'), null, 'a folder with neither answers nothing');
});

test('pair prints its approval as plain lines: the link alone, the site to sign in to, the code, the world page', async () => {
  const { approvalText } = await import('../src/cli/souls.mjs');
  const link = 'https://soul.game/pair?request=r_1';
  assert.equal(approvalText({ link, code: 'KQ7-4XM' }),
    'Approve this Soul: open this link while signed in to soul.game, and check it shows the code KQ7-4XM:\n' +
    `${link}\nThe card also appears on the world page if it is open.\n`);
});

test('#6341: every name the set\'s soul-client.json lists is served, a newly listed one too, and nothing else', async () => {
  const { build } = await import('./build.mjs');
  const { servedNames } = await import('./serve.mjs');
  const out = join(dir, 'listed');
  const c = build({ out, version: '2.5.4' });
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
