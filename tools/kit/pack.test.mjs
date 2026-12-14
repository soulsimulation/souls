// The world kit's pack script (K44, #6107), with stand-in programs and library so it needs no Rust build. The real
// build is kit.yml's; the same `check` runs there on the real kit.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { chmodSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { after, before, test } from 'node:test';
import { PROGRAMS, check, hostPlatform, nextVersion, pack, readProtocol, shareFiles, verifyFiles } from './pack.mjs';

const dir = mkdtempSync(join(tmpdir(), 'kit-test-'));
const bin = join(dir, 'bin');
const pkg = join(dir, 'pkg');
const commit = 'c0ffee'.padEnd(40, '0');
let version;
let packed;

before(async () => {
  mkdirSync(bin);
  mkdirSync(pkg);
  // worldd stands in as a node script that answers on the socket it is given, as `worldd gateway-link` does.
  const world = `#!/usr/bin/env node
const net = require('node:net');
const at = process.argv.indexOf('--socket');
net.createServer(c => c.end()).listen(process.argv[at + 1]);
process.on('SIGTERM', () => process.exit(0));
`;
  for (const p of PROGRAMS) {
    writeFileSync(join(bin, p), p === 'worldd' ? world : '#!/bin/sh\nexit 0\n');
    chmodSync(join(bin, p), 0o755);
  }
  writeFileSync(join(pkg, 'replica.js'),
    'export function initSync({ module }) { new WebAssembly.Module(module); }\nexport class WasmReplica {}\nexport function wire_hello() {}\n');
  writeFileSync(join(pkg, 'replica_bg.wasm'), Buffer.from([0, 0x61, 0x73, 0x6d, 1, 0, 0, 0]));
  version = `${readProtocol()}.1`;
  packed = await pack({ version, commit, bin, pkg, out: join(dir, 'out') });
});
after(() => rmSync(dir, { recursive: true, force: true }));

test('the version is <protocol>.<n>: the protocol from the replica crate, n one more than its highest kit', () => {
  assert.equal(readProtocol('// x\npub const PROTOCOL: u64 = 7;\n'), 7);
  assert.throws(() => readProtocol('const PROTOCOL = 7;'), /PROTOCOL/);
  assert.equal(nextVersion(2, []), '2.1');
  assert.equal(nextVersion(2, ['refs/tags/kit-2.1', 'kit-2.10', 'kit-2.3', 'kit-3.40', 'v0.155.0', 'kit-2.x', '']), '2.11');
  assert.equal(nextVersion(3, ['kit-2.10']), '3.1');
});

test('the pack names the library, the programs and the shared files in kit.json, and publishes its hash', () => {
  const { kit, tarball, sha256 } = packed;
  assert.equal(kit.version, version);
  assert.equal(kit.commit, commit);
  assert.deepEqual(kit.platforms, [hostPlatform()]);
  assert.deepEqual(kit.library.exports, ['WasmReplica', 'initSync', 'wire_hello']);
  const names = kit.files.map(f => f.name);
  for (const p of PROGRAMS) assert.ok(names.includes(`bin/${hostPlatform()}/${p}`), p);
  for (const f of ['lib/replica.js', 'lib/replica_bg.wasm', 'share/packages/ground/src/index.ts', 'share/v2/tools/origin/origin.mjs',
    'share/v2/tools/teardown/stop.mjs', 'share/v2/client/served/serve.mjs', 'share/tools/god-skill/recipes/furnish/house.json',
    'share/tools/entry/format.mjs', 'share/tools/entry/activity.mjs', 'share/v2/tools/ops/host-agent/host.mjs']) {
    assert.ok(names.includes(f), f);
  }
  assert.ok(!names.some(n => /\.test\./.test(n)), 'no test files');
  assert.equal(names.filter(n => n.startsWith('share/packages/ground/src/')).length, 9);
  assert.ok(names.includes('share/content/ground/palettes.json'), 'the one list of ground palettes palettes.ts reads (#8148)');
  assert.equal(readFileSync(join(dir, 'out', `souls-kit-${version}.sha256`), 'utf8'), `${sha256}  souls-kit-${version}.tar.gz\n`);
  assert.deepEqual(JSON.parse(readFileSync(join(dir, 'out', 'kit.json'), 'utf8')), kit);
  assert.ok(tarball.endsWith(`souls-kit-${version}.tar.gz`));
});

test('kit.yml builds every program the kit carries, register-world among them (#6612)', () => {
  const workflow = readFileSync(new URL('../../.github/workflows/kit.yml', import.meta.url), 'utf8');
  const built = new Set([...workflow.matchAll(/^\s*cargo build --release [^\n]*$/gm)]
    .flatMap(([line]) => [...line.matchAll(/(?:-p|--bin) ([\w-]+)/g)].map(m => m[1])));
  assert.ok(PROGRAMS.includes('register-world'));
  for (const p of PROGRAMS) assert.ok(built.has(p), `kit.yml builds no ${p}`);
});

test('the check unpacks the kit, loads the library and starts worldd from it', async () => {
  const r = await check(packed.tarball);
  assert.equal(r.version, version);
  assert.equal(r.files, packed.kit.files.length);
  assert.equal(r.exports, 3);
  assert.ok(Number.isFinite(r.startedInMs));
});

test('the check refuses changed bytes and a kit for another platform', async () => {
  const open = join(dir, 'open');
  mkdirSync(open);
  assert.equal(spawnSync('tar', ['-xzf', packed.tarball, '-C', open]).status, 0);
  assert.deepEqual(verifyFiles(open, packed.kit), []);
  writeFileSync(join(open, 'share/v2/tools/teardown/stop.mjs'), '// changed\n');
  assert.deepEqual(verifyFiles(open, packed.kit), ['share/v2/tools/teardown/stop.mjs: not the bytes kit.json names']);
  await assert.rejects(check(packed.tarball, { platform: 'plan9-mips' }), /this machine is plan9-mips/);
});

test('the pack refuses a version for another protocol and a short commit', async () => {
  await assert.rejects(pack({ version: `${readProtocol() + 1}.1`, commit, bin, pkg, out: join(dir, 'x') }), /this commit speaks/);
  await assert.rejects(pack({ version, commit: 'c0ffee', bin, pkg, out: join(dir, 'x') }), /40-hex/);
});

test('every module a shared file names by a relative path is in the kit too (kit 2.3 lacked world-machines.mjs)', () => {
  const root = join(import.meta.dirname, '..', '..'), shared = new Set(shareFiles());
  const missing = [];
  for (const file of shared) {
    if (!file.endsWith('.mjs')) continue;
    const named = [...readFileSync(join(root, file), 'utf8').matchAll(/['"`](\.{1,2}\/[^'"`\s]+\.m?js)['"`]/g)].map((m) => join(dirname(file), m[1]));
    // a module named two ways (beside it, else at its path here: world-routes.mjs) is there when either is
    const byName = new Map();
    for (const path of named) byName.set(path.split('/').at(-1), [...(byName.get(path.split('/').at(-1)) ?? []), path]);
    for (const [name, paths] of byName) if (!paths.some((p) => shared.has(p))) missing.push(`${file} → ${name}`);
  }
  assert.deepEqual(missing, []);
});
