#!/usr/bin/env node
// The engine's release programs and replica's WASM package, built once per engine version and shared by every checkout
// on this machine (#5500). A lane that does not change v2/ never compiles it: a fresh worktree gets its programs in a
// second instead of an hour.
//
//   node v2/tools/dev/engine-build.mjs [--checkout <dir>] [--key | --env]
//
// The version (the key) is the git tree hash of the checkout's v2/ as it is on disk, committed or not, and of content/,
// which the programs embed (`include_str!`). The shared folder is `.local/engine-builds/<key>/` beside the main
// checkout (the folder holding the git common directory; SOULS_ENGINE_BUILDS names another): `bin/` holds worldd,
// gatewayd, directoryd, testworld, assets-check and register-world (release), `pkg/` replica's wasm-bindgen package.
// A key the folder has is cloned into this checkout's Cargo target (`release/` and `wasm-load/pkg/`, where every tool
// looks; a copy-on-write clone where the disk allows). A key it lacks is built in this checkout's target, exactly as
// old-page.mjs and run.sh built it before, through sccache (one cache, `.local/sccache` beside the shared builds), then
// published by one rename, so another checkout sees all of it or none of it. One build per key at a time: another
// checkout asking for the same key waits for it.
//
// Prints JSON {key, shared, bin, pkg, built}; --key only the key; --env `V2_BIN=<dir>` and `V2_REPLICA_PKG=<dir>` lines
// (run.sh reads them). In CI (CI set) nothing here runs: CI builds as it always has.
import { execFileSync, spawnSync } from 'node:child_process';
import { constants, copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, renameSync, rmSync, statSync, utimesSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

export const PROGRAMS = ['worldd', 'gatewayd', 'directoryd', 'testworld', 'assets-check', 'register-world'];
const PKG_FILES = ['replica.js', 'replica_bg.wasm'];
const HERE_CHECKOUT = resolve(dirname(fileURLToPath(import.meta.url)), '../../..');
/** The one shared sccache on this machine: its size, set here only. */
export const SCCACHE_SIZE = '20G';

const git = (cwd, args, env = {}) => execFileSync('git', args, { cwd, encoding: 'utf8', env: { ...process.env, ...env }, stdio: ['ignore', 'pipe', 'pipe'] }).trim();
const say = (line) => process.stderr.write(`engine-build: ${line}\n`);

/** The trees of `checkout`'s v2/ and content/ as they are on disk, from a scratch index (the checkout's own index is
 *  never written; untracked files count, ignored ones do not). The trees are written to the repository's objects. */
export function engineTrees(checkout = HERE_CHECKOUT) {
  const index = join(tmpdir(), `engine-key-${process.pid}-${Date.now()}.index`);
  try {
    const real = resolve(checkout, git(checkout, ['rev-parse', '--git-path', 'index']));
    if (existsSync(real)) {
      const { atime, mtime } = statSync(real);
      copyFileSync(real, index);
      // Git rechecks files at least as new as its index. A newer scratch timestamp hides same-second edits.
      utimesSync(index, atime, mtime);
    }
    const env = { GIT_INDEX_FILE: index };
    git(checkout, ['add', '-A', '--', 'v2', 'content'], env);
    return { v2: git(checkout, ['write-tree', '--prefix=v2/'], env), content: git(checkout, ['write-tree', '--prefix=content/'], env) };
  } finally { rmSync(index, { force: true }); }
}

/** The engine version of `checkout` as it is on disk: v2/'s tree hash and content/'s. */
export const keyOf = (trees) => `${trees.v2}-${trees.content.slice(0, 12)}`;
export const engineKey = (checkout = HERE_CHECKOUT) => keyOf(engineTrees(checkout));

/** The machine's shared folder: SOULS_ENGINE_BUILDS, else .local/engine-builds beside the main checkout. */
export function sharedRoot(checkout = HERE_CHECKOUT) {
  if (process.env.SOULS_ENGINE_BUILDS) return resolve(process.env.SOULS_ENGINE_BUILDS);
  // (no --path-format: older git, as on the farm, does not know it)
  return join(dirname(resolve(checkout, git(checkout, ['rev-parse', '--git-common-dir']))), '.local/engine-builds');
}

/** The environment cargo builds in: the shared sccache when it is installed (a wrapper already set is kept), else a
 *  clear line and a plain build. */
export function sccacheEnv(root, env = process.env) {
  if (env.RUSTC_WRAPPER) return {};
  if (spawnSync('sccache', ['--version'], { stdio: 'ignore' }).status !== 0) {
    say('sccache is not installed, so this build shares no compiler cache (brew install sccache, or cargo install sccache)');
    return {};
  }
  return { RUSTC_WRAPPER: 'sccache', SCCACHE_DIR: env.SCCACHE_DIR ?? join(dirname(root), 'sccache'), SCCACHE_CACHE_SIZE: env.SCCACHE_CACHE_SIZE ?? SCCACHE_SIZE };
}

const complete = (dir) => PROGRAMS.every((p) => existsSync(join(dir, 'bin', p))) && PKG_FILES.every((f) => existsSync(join(dir, 'pkg', f)));
const alive = (pid) => { try { process.kill(pid, 0); return true; } catch (e) { return e.code === 'EPERM'; } };
const wait = (ms) => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);
// A clone where the file system makes one (APFS, btrfs, XFS), a copy elsewhere; always writable, so a later cargo or
// wasm-bindgen run replaces it as it would its own output.
const clone = (from, to) => { rmSync(to, { force: true }); copyFileSync(from, to, constants.COPYFILE_FICLONE); };

/** This checkout's Cargo target: CARGO_TARGET_DIR, else v2/target. */
export const targetOf = (checkout = HERE_CHECKOUT) => process.env.CARGO_TARGET_DIR ? resolve(process.env.CARGO_TARGET_DIR) : join(checkout, 'v2/target');

/** Where cargo keeps this checkout's fingerprints: CARGO_BUILD_BUILD_DIR, else its own v2/target, as v2/.cargo/config.toml
 *  says whatever the target (#8399). */
export const buildDirOf = (checkout = HERE_CHECKOUT) => process.env.CARGO_BUILD_BUILD_DIR ? resolve(process.env.CARGO_BUILD_BUILD_DIR) : join(checkout, 'v2/target');

/** #7626: cargo judges a workspace file by its time alone, so a file whose content changed while its time stayed at or
 *  before the last build (put back by `mv`, `cp -p`, a tar or rsync that keeps times, a tool that restores a saved copy)
 *  looks built, and cargo keeps the program it built from the old content, which a publish would then share under the
 *  new content's key. So the build folder records the trees it was last compiled from (`engine-build.compiled`), and
 *  before a compile every file whose content differs from them is given the time now: cargo rebuilds exactly what
 *  changed, and nothing else. A build folder with fingerprints and no record (or a record whose trees git no longer
 *  has) has all of v2/ and content/ marked once; sccache makes that rebuild cheap. Returns the files marked. */
export function markChanged(checkout, buildDir, trees) {
  const stamp = join(buildDir, 'engine-build.compiled');
  let last = null;
  try { last = JSON.parse(readFileSync(stamp, 'utf8')); } catch { /* none yet */ }
  if (last?.v2 === trees.v2 && last?.content === trees.content) return [];
  const list = (args) => git(checkout, args).split('\n').filter(Boolean);
  let files = null;
  if (last?.v2 && last?.content) {
    try {
      files = [...list(['diff-tree', '-r', '--name-only', last.v2, trees.v2]).map((f) => `v2/${f}`),
        ...list(['diff-tree', '-r', '--name-only', last.content, trees.content]).map((f) => `content/${f}`)];
    } catch { files = null; }   // a tree git no longer has: as if there were no record
  }
  if (files === null) {
    if (!existsSync(join(buildDir, 'release'))) return [];   // nothing built here yet: cargo builds it all anyway
    say(`${buildDir} has no record of what it was built from: every v2/ and content/ file is marked changed once`);
    files = [...list(['ls-tree', '-r', '--name-only', trees.v2]).map((f) => `v2/${f}`), ...list(['ls-tree', '-r', '--name-only', trees.content]).map((f) => `content/${f}`)];
  }
  const now = new Date(), marked = [];
  for (const f of files) { try { utimesSync(join(checkout, f), now, now); marked.push(f); } catch { /* removed since */ } }
  return marked;
}
const recordCompiled = (buildDir, trees) => { mkdirSync(buildDir, { recursive: true }); writeFileSync(join(buildDir, 'engine-build.compiled'), JSON.stringify(trees) + '\n'); };

/** What old-page.mjs's releaseBin and run.sh built before #5500, in `target`, unchanged. */
function build(checkout, target, env) {
  const v2 = join(checkout, 'v2'), run = (cmd, args) => execFileSync(cmd, args, { cwd: v2, stdio: ['ignore', 2, 2], env: { ...process.env, CARGO_TARGET_DIR: target, ...env } });
  run('cargo', ['build', '--release', '--locked', '-p', 'worldd', '-p', 'gatewayd', '-p', 'directoryd', '-p', 'testworld']);
  run('cargo', ['build', '--release', '--locked', '-p', 'assets', '--bin', 'assets-check']);
  run('cargo', ['build', '--release', '--locked', '-p', 'directoryd', '--bin', 'register-world']);
  const lock = readFileSync(join(v2, 'Cargo.lock'), 'utf8'), bindgen = /name = "wasm-bindgen"\nversion = "([^"]+)"/.exec(lock)?.[1];
  if (!bindgen) throw new Error('Cargo.lock names no wasm-bindgen version');
  run('cargo', ['install', 'wasm-bindgen-cli', '--locked', '--root', join(target, 'tools'), '--quiet', '--version', bindgen]);
  run('cargo', ['build', '-p', 'replica', '--release', '--target', 'wasm32-unknown-unknown', '--locked', '--features', 'vectors']);
  run(join(target, 'tools/bin/wasm-bindgen'), ['--target', 'web', '--out-dir', join(target, 'wasm-load/pkg'), join(target, 'wasm32-unknown-unknown/release/replica.wasm')]);
}

/** Publishes `target`'s build as `key`: copied into a scratch folder in the shared root, then renamed into place. */
function publish(root, key, target) {
  const tmp = join(root, `.tmp-${key}-${process.pid}`);
  rmSync(tmp, { recursive: true, force: true });
  mkdirSync(join(tmp, 'bin'), { recursive: true }); mkdirSync(join(tmp, 'pkg'));
  for (const p of PROGRAMS) clone(join(target, 'release', p), join(tmp, 'bin', p));
  for (const f of readdirSync(join(target, 'wasm-load/pkg'))) if (statSync(join(target, 'wasm-load/pkg', f)).isFile()) clone(join(target, 'wasm-load/pkg', f), join(tmp, 'pkg', f));
  writeFileSync(join(tmp, 'key.json'), JSON.stringify({ key, built: new Date().toISOString() }) + '\n');
  try { renameSync(tmp, join(root, key)); } catch (e) {
    rmSync(tmp, { recursive: true, force: true });
    if (!complete(join(root, key))) throw e;   // another checkout published the same key first: theirs stands
  }
}

/** Puts the shared build of `key` into `target` (its release/ and wasm-load/pkg/), unless it is there already. */
function materialize(dir, target, key) {
  const stamp = join(target, 'engine-build.key');
  const here = () => PROGRAMS.every((p) => existsSync(join(target, 'release', p))) && PKG_FILES.every((f) => existsSync(join(target, 'wasm-load/pkg', f)));
  if (existsSync(stamp) && readFileSync(stamp, 'utf8').trim() === key && here()) return;
  mkdirSync(join(target, 'release'), { recursive: true }); mkdirSync(join(target, 'wasm-load/pkg'), { recursive: true });
  for (const p of PROGRAMS) clone(join(dir, 'bin', p), join(target, 'release', p));
  for (const f of readdirSync(join(dir, 'pkg'))) clone(join(dir, 'pkg', f), join(target, 'wasm-load/pkg', f));
  writeFileSync(stamp, key + '\n');
}

/** Makes `target` this checkout's before a build (#6691). Cargo judges a unit fresh by time alone, not by which
 *  checkout's files it was built from: in a target another checkout built last (one CARGO_TARGET_DIR for two
 *  checkouts), this checkout's older files look built, and cargo leaves the other's programs in release/, which a
 *  publish would share under this checkout's key. (Main's key held an unmerged branch's worldd on 7 Dec 2026, and
 *  Eden and Mars could not be read.) So a target last built by another checkout, or by nobody this file knows, has its
 *  release builds removed first; sccache makes the rebuild cheap. A plain cargo run in a shared target is not seen. */
function ownTarget(checkout, target) {
  const stamp = join(target, 'engine-build.checkout');
  let last = null;
  try { last = readFileSync(stamp, 'utf8').trim(); } catch { /* none yet */ }
  if (last !== checkout) {
    if (last != null || existsSync(join(target, 'release'))) say(`${target} was last built by ${last ?? 'another build'}: its release builds are removed first`);
    for (const d of ['release', 'wasm32-unknown-unknown/release', 'wasm-load']) rmSync(join(target, d), { recursive: true, force: true });
  }
  mkdirSync(target, { recursive: true });
  writeFileSync(stamp, checkout + '\n');
}
/** This checkout's engine version, ready to run: from the shared folder, or built (through sccache) and shared.
 *  `compile` is the build (tests pass a stand-in).
 *  → {key, shared: its folder, bin: target/release, pkg: target/wasm-load/pkg, built: true when this call compiled} */
export function engineBuild({ checkout = HERE_CHECKOUT, waitMs = 2 * 3600_000, compile = build } = {}) {
  checkout = resolve(checkout);
  const trees = engineTrees(checkout), key = keyOf(trees), root = sharedRoot(checkout), dir = join(root, key), target = targetOf(checkout);
  const answer = (built) => ({ key, shared: dir, bin: join(target, 'release'), pkg: join(target, 'wasm-load/pkg'), built });
  mkdirSync(root, { recursive: true });
  const lock = join(root, `${key}.lock`);
  for (const until = Date.now() + waitMs; !complete(dir);) {
    try { mkdirSync(lock); } catch (e) {
      if (e.code !== 'EEXIST') throw e;
      // a lock whose builder is gone (or that never got its pid, a minute on) is taken over
      let owner = 0, age = 0;
      try { owner = Number(readFileSync(join(lock, 'pid'), 'utf8').trim()); } catch { try { age = Date.now() - statSync(lock).mtimeMs; } catch { continue; } }
      if (owner ? !alive(owner) : age > 60_000) { rmSync(lock, { recursive: true, force: true }); continue; }
      if (Date.now() > until) throw new Error(`engine-build: ${key} is still being built by another checkout after ${waitMs / 60000} min`);
      say(`another checkout is building ${key.slice(0, 12)}; waiting`); wait(10_000); continue;
    }
    try {
      writeFileSync(join(lock, 'pid'), String(process.pid));
      if (complete(dir)) break;
      say(`no shared build of this engine version (${key.slice(0, 12)}): building it once, in ${target}`);
      ownTarget(checkout, target);
      const marked = markChanged(checkout, buildDirOf(checkout), trees);
      if (marked.length) say(`${marked.length} file(s) changed since this target's last build: marked for cargo`);
      compile(checkout, target, sccacheEnv(root));
      // what cargo compiled: these trees, and any file changed during the build is newer than the build to cargo
      recordCompiled(buildDirOf(checkout), trees);
      // a checkout edited during the build is not the version it was asked for: that build is not shared
      if (engineKey(checkout) !== key) { say('v2/ or content/ changed during the build: kept in this checkout, not shared'); return answer(true); }
      publish(root, key, target);
      writeFileSync(join(target, 'engine-build.key'), key + '\n');
      return answer(true);
    } finally { rmSync(lock, { recursive: true, force: true }); }
  }
  materialize(dir, target, key);
  return answer(false);
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2), at = args.indexOf('--checkout');
  const checkout = at >= 0 ? resolve(args[at + 1]) : HERE_CHECKOUT;
  if (args.includes('--key')) console.log(engineKey(checkout));
  else {
    const r = engineBuild({ checkout });
    console.log(args.includes('--env') ? `V2_BIN=${r.bin}\nV2_REPLICA_PKG=${r.pkg}` : JSON.stringify(r));
  }
}
