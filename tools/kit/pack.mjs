// The world kit (K44, #6107): one download holding what the `soul` client borrows from the world side, so `soul`
// never builds Rust. Its contents and version rule: docs/design/soul-repository.md, section 3. Built and published
// by .github/workflows/kit.yml.
//
//   node tools/kit/pack.mjs version < tags.txt
//       prints the next kit version, <protocol>.<n>: the protocol is PROTOCOL in v2/crates/replica/src/intents.rs,
//       n is one more than the highest kit-<protocol>.<n> among the tag names read from stdin (any other line is ignored)
//   node tools/kit/pack.mjs pack --version <p.n> --commit <sha> --bin <dir> --pkg <dir> --out <dir> [--platform <os-arch>]
//       writes <out>/souls-kit-<p.n>.tar.gz, <out>/kit.json (the same file as inside) and <out>/souls-kit-<p.n>.sha256
//   node tools/kit/pack.mjs check <souls-kit-*.tar.gz>
//       unpacks the kit into a new temporary folder, checks every file against kit.json, loads the library, starts
//       one world program from it (worldd, linked for a gateway, until its socket answers), stops it, removes the folder
import { spawn, spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { chmodSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, dirname, join, relative } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { isMain } from '../lib/is-main.mjs';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..', '..');

/** The world programs the client's tests start, built in release mode (`v2/target/release`). */
export const PROGRAMS = ['worldd', 'gatewayd', 'directoryd', 'register-world', 'testworld', 'assets-check'];
/** The library, as wasm-bindgen writes it (`v2/target/wasm-load/pkg`). */
export const LIBRARY = ['replica.js', 'replica_bg.wasm'];
/**
 * Shared files, kept at their path in this repository under share/: a folder takes its files, tests left out; a folder
 * ending in `/**` takes its subfolders' files too. The kinds are the client's tests' fixtures (soul-repository.md, 2).
 */
export const SHARE = [
  'content/kinds/**',
  'packages/ground/src',
  'content/ground/palettes.json',          // packages/ground/src/palettes.ts reads it: the ground's palettes (#8148)
  'tools/god-skill/recipes/furnish',
  'tools/world-launcher/owner-overview-data.mjs',   // v2/tools/origin/ops.mjs imports it
  'tools/world-launcher/world-machines.mjs',        // v2/tools/origin/world-routes.mjs imports it (#6537)
  'v2/tools/origin',
  'v2/tools/teardown/stop.mjs',
  'v2/client/served/serve.mjs',
  'tools/entry/format.mjs',     // the client's define-activity carries these three and checks its copies (#7307)
  'tools/entry/activity.mjs',
  'packages/form-rules/placements.json',   // format.mjs reads it
  'packages/form-rules/cases/changes_over_time.json',   // the client's local check is held to the same answers (#8184)
  'tools/lib/is-main.mjs',                 // format.mjs and activity.mjs import it
  // The machine's host agent (#6591): the directory writes a world's files and asks for its archive only through it,
  // so the client's forsake test starts one beside directoryd (#6612). These four are what host.mjs imports.
  'v2/tools/ops/host-agent/host.mjs',
  'v2/tools/ops/is-main.mjs',
  'v2/tools/ops/place-created-world.mjs',
  'v2/tools/ops/archive-world.mjs',
  'v2/tools/ops/proxy/route-config.mjs',
];

const sha256 = bytes => createHash('sha256').update(bytes).digest('hex');

/** The wire protocol the library speaks: `pub const PROTOCOL: u64 = <n>;` in the replica crate. */
export function readProtocol(source = readFileSync(join(ROOT, 'v2/crates/replica/src/intents.rs'), 'utf8')) {
  const m = /^pub const PROTOCOL: u64 = (\d+);$/m.exec(source);
  if (!m) throw new Error('kit: no `pub const PROTOCOL: u64 = <n>;` in v2/crates/replica/src/intents.rs');
  return Number(m[1]);
}

/** The next kit version for `protocol`, given the tag names already published (any text around them is ignored). */
export function nextVersion(protocol, tags) {
  let n = 0;
  for (const tag of tags) {
    const m = /(?:^|\/)kit-(\d+)\.(\d+)$/.exec(tag.trim());
    if (m && Number(m[1]) === protocol) n = Math.max(n, Number(m[2]));
  }
  return `${protocol}.${n + 1}`;
}

/** This machine's platform as the kit names it: linux-x64, darwin-arm64, … */
export const hostPlatform = () => `${process.platform}-${process.arch}`;

export function shareFiles() {
  const out = [];
  for (const shared of SHARE) {
    const deep = shared.endsWith('/**'), entry = deep ? shared.slice(0, -3) : shared;
    const from = join(ROOT, entry);
    if (!existsSync(from)) throw new Error(`kit: shared path ${entry} is missing`);
    if (statSync(from).isFile()) { out.push(entry); continue; }
    for (const name of readdirSync(from, { recursive: deep }).sort()) {
      if (/\.test\.[cm]?[jt]s$/.test(name) || !statSync(join(from, name)).isFile()) continue;
      out.push(`${entry}/${name}`);
    }
  }
  return out;
}

/** The library's exports, read by loading it as the client does. */
async function libraryExports(dir) {
  const lib = await import(pathToFileURL(join(dir, 'replica.js')).href);
  lib.initSync({ module: readFileSync(join(dir, 'replica_bg.wasm')) });
  return Object.keys(lib).filter(k => k !== 'default').sort();
}

/** Builds the kit's folder, kit.json and tarball. Returns { tarball, sha256, kit }. */
export async function pack({ version, commit, bin, pkg, out, platform = hostPlatform() }) {
  if (!/^\d+\.\d+$/.test(version ?? '')) throw new Error(`kit: --version is <protocol>.<n>, not ${version}`);
  if (!/^[0-9a-f]{40}$/.test(commit ?? '')) throw new Error('kit: --commit is a full 40-hex commit');
  const protocol = Number(version.split('.')[0]);
  if (protocol !== readProtocol()) throw new Error(`kit: version ${version} is for protocol ${protocol}; this commit speaks ${readProtocol()}`);
  const stage = mkdtempSync(join(tmpdir(), 'souls-kit-'));
  try {
    const put = (from, name) => {
      if (!existsSync(from)) throw new Error(`kit: ${from} is missing (build it first)`);
      mkdirSync(dirname(join(stage, name)), { recursive: true });
      copyFileSync(from, join(stage, name));
      return name;
    };
    const names = [
      ...LIBRARY.map(f => put(join(pkg, f), `lib/${f}`)),
      ...PROGRAMS.map(p => { const n = put(join(bin, p), `bin/${platform}/${p}`); chmodSync(join(stage, n), 0o755); return n; }),
      ...shareFiles().map(f => put(join(ROOT, f), `share/${f}`)),
    ];
    const files = names.map(name => {
      const bytes = readFileSync(join(stage, name));
      return { name, bytes: bytes.length, sha256: sha256(bytes) };
    });
    const kit = {
      version, protocol, commit, platforms: [platform], programs: PROGRAMS,
      library: { sha256: sha256(readFileSync(join(stage, 'lib/replica_bg.wasm'))), exports: await libraryExports(join(stage, 'lib')) },
      files,
    };
    writeFileSync(join(stage, 'kit.json'), JSON.stringify(kit, null, 2) + '\n');
    mkdirSync(out, { recursive: true });
    const tarball = join(out, `souls-kit-${version}.tar.gz`);
    const tar = spawnSync('tar', ['-czf', tarball, '-C', stage, 'kit.json', 'lib', 'bin', 'share'],
      { stdio: 'inherit', env: { ...process.env, COPYFILE_DISABLE: '1' } });
    if (tar.status !== 0) throw new Error(`kit: tar exited ${tar.status}`);
    copyFileSync(join(stage, 'kit.json'), join(out, 'kit.json'));
    const hash = sha256(readFileSync(tarball));
    writeFileSync(join(out, `souls-kit-${version}.sha256`), `${hash}  ${basename(tarball)}\n`);
    return { tarball, sha256: hash, kit };
  } finally {
    rmSync(stage, { recursive: true, force: true });   // the staging folder this call made
  }
}

/** Every file kit.json lists is in `dir` with its bytes and hash; returns the problems found (none: []). */
export function verifyFiles(dir, kit) {
  const problems = [];
  for (const f of kit.files) {
    const path = join(dir, f.name);
    if (!existsSync(path)) { problems.push(`${f.name}: missing`); continue; }
    const bytes = readFileSync(path);
    if (bytes.length !== f.bytes || sha256(bytes) !== f.sha256) problems.push(`${f.name}: not the bytes kit.json names`);
  }
  if (sha256(readFileSync(join(dir, 'lib/replica_bg.wasm'))) !== kit.library.sha256) problems.push('lib/replica_bg.wasm: not the library kit.json names');
  return problems;
}

/** Starts `worldd gateway-link` from the kit and resolves once its socket answers; always stops it. */
async function startWorld(program, dir, timeoutMs) {
  const socket = join(dir, 'w.sock');
  const child = spawn(program, ['gateway-link', '--socket', socket, '--lineage', 'ab'.repeat(16), '--epoch', '1', '--arrivals', join(dir, 'arrivals.txt')],
    { stdio: ['ignore', 'ignore', 'pipe'] });
  let stderr = '';
  child.stderr.on('data', d => { stderr += d; });
  const exited = new Promise(resolve => child.once('exit', (code, signal) => resolve({ code, signal })));
  try {
    const started = Date.now();
    for (;;) {
      if (existsSync(socket) && statSync(socket).isSocket()) return Date.now() - started;
      if (child.exitCode !== null || child.signalCode !== null) throw new Error(`kit: worldd exited before its socket answered: ${stderr.slice(-500)}`);
      if (Date.now() - started > timeoutMs) throw new Error(`kit: worldd's socket did not answer in ${timeoutMs} ms`);
      await new Promise(r => setTimeout(r, 50));
    }
  } finally {
    if (child.exitCode === null && child.signalCode === null) child.kill('SIGTERM');   // this call's own child, by its handle
    await exited;
  }
}

/** Unpacks a kit tarball, checks it and starts one world program from it. Returns a summary; throws on a problem. */
export async function check(tarball, { timeoutMs = 30_000, platform = hostPlatform() } = {}) {
  const dir = mkdtempSync(join(tmpdir(), 'souls-kit-check-'));
  try {
    const tar = spawnSync('tar', ['-xzf', tarball, '-C', dir], { stdio: 'inherit' });
    if (tar.status !== 0) throw new Error(`kit: tar exited ${tar.status}`);
    const kit = JSON.parse(readFileSync(join(dir, 'kit.json'), 'utf8'));
    if (!kit.platforms.includes(platform)) throw new Error(`kit: its programs are for ${kit.platforms.join(', ')}; this machine is ${platform}`);
    const problems = verifyFiles(dir, kit);
    const listed = new Set(kit.files.map(f => f.name));
    for (const name of walk(dir)) if (name !== 'kit.json' && !listed.has(name)) problems.push(`${name}: in the kit but not in kit.json`);
    if (problems.length) throw new Error(`kit: ${problems.join('; ')}`);
    const exports = await libraryExports(join(dir, 'lib'));
    const absent = kit.library.exports.filter(e => !exports.includes(e));
    if (absent.length) throw new Error(`kit: the library lacks exports kit.json lists: ${absent.join(', ')}`);
    const startedInMs = await startWorld(join(dir, 'bin', platform, 'worldd'), dir, timeoutMs);
    return { version: kit.version, protocol: kit.protocol, commit: kit.commit, files: kit.files.length, exports: exports.length, startedInMs };
  } finally {
    rmSync(dir, { recursive: true, force: true });   // the folder this call unpacked into
  }
}

function walk(dir, base = dir) {
  return readdirSync(dir, { withFileTypes: true }).flatMap(e =>
    e.isDirectory() ? walk(join(dir, e.name), base) : e.isFile() ? [relative(base, join(dir, e.name))] : []);
}

function args(argv) {
  const o = {};
  for (let i = 0; i < argv.length; i++) if (argv[i].startsWith('--')) o[argv[i].slice(2)] = argv[++i];
  return o;
}

if (isMain(import.meta.url)) {
  const [cmd, ...rest] = process.argv.slice(2);
  try {
    if (cmd === 'version') {
      console.log(nextVersion(readProtocol(), readFileSync(0, 'utf8').split('\n')));
    } else if (cmd === 'pack') {
      const r = await pack(args(rest));
      console.log(`kit ${r.kit.version} (protocol ${r.kit.protocol}, ${r.kit.files.length} files): ${r.tarball} sha256 ${r.sha256}`);
    } else if (cmd === 'check' && rest[0]) {
      const r = await check(rest[0]);
      console.log(`kit ${r.version} at ${r.commit.slice(0, 12)}: ${r.files} files match kit.json, the library loads with ${r.exports} exports, worldd answered on its socket in ${r.startedInMs} ms`);
    } else {
      console.error('usage: pack.mjs version < tags | pack --version <p.n> --commit <sha> --bin <dir> --pkg <dir> --out <dir> [--platform <os-arch>] | check <kit.tar.gz>');
      process.exitCode = 2;
    }
  } catch (e) {
    console.error(e.message);
    process.exitCode = 1;
  }
}
