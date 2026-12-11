// engine-build.mjs (#5500): the key follows v2/ and content/ on disk, a new key is built once and shared atomically, a
// shared key is put into another checkout's target without building, and a dead builder's lock is taken over.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, utimesSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { engineBuild, engineKey, PROGRAMS } from './engine-build.mjs';

const git = (cwd, ...a) => execFileSync('git', a, { cwd, encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] }).trim();
function checkout(root, name) {
  const dir = join(root, name);
  mkdirSync(join(dir, 'v2/crates'), { recursive: true }); mkdirSync(join(dir, 'content'));
  writeFileSync(join(dir, 'v2/crates/a.rs'), 'fn a() {}\n'); writeFileSync(join(dir, 'v2/.gitignore'), '/target/\n');
  writeFileSync(join(dir, 'content/move.json'), '{}\n'); writeFileSync(join(dir, 'README'), 'outside\n');
  git(dir, 'init', '-q'); git(dir, 'add', '-A'); git(dir, '-c', 'user.name=t', '-c', 'user.email=t@t', 'commit', '-qm', 'one');
  return dir;
}
// a stand-in for cargo: what the real build leaves in the target, stamped with the key's source
const fake = (calls) => (co, target) => {
  calls.push(co);
  mkdirSync(join(target, 'release'), { recursive: true }); mkdirSync(join(target, 'wasm-load/pkg'), { recursive: true });
  for (const p of PROGRAMS) writeFileSync(join(target, 'release', p), `${p} of ${readFileSync(join(co, 'v2/crates/a.rs'), 'utf8')}`);
  for (const f of ['replica.js', 'replica_bg.wasm', 'replica.d.ts']) writeFileSync(join(target, 'wasm-load/pkg', f), f);
};

test('the key is the trees of v2/ and content/ on disk, ignored files left out', (t) => {
  const root = mkdtempSync(join(tmpdir(), 'engine-build-')); t.after(() => rmSync(root, { recursive: true, force: true }));
  const co = checkout(root, 'a'), clean = engineKey(co);
  assert.equal(clean, `${git(co, 'rev-parse', 'HEAD:v2')}-${git(co, 'rev-parse', 'HEAD:content').slice(0, 12)}`);
  mkdirSync(join(co, 'v2/target')); writeFileSync(join(co, 'v2/target/x'), 'built'); writeFileSync(join(co, 'README'), 'changed\n');
  assert.equal(engineKey(co), clean, 'ignored output and files outside v2/ and content/ do not count');
  writeFileSync(join(co, 'v2/crates/a.rs'), 'fn a() { 1; }\n');
  const edited = engineKey(co); assert.notEqual(edited, clean, 'an uncommitted v2/ edit is a new version');
  writeFileSync(join(co, 'content/move.json'), '{"a":1}\n'); assert.notEqual(engineKey(co), edited, 'content/ is in the key');
  assert.equal(git(co, 'status', '--porcelain', '--', 'v2/crates'), 'M v2/crates/a.rs', 'the checkout\'s own index is untouched');
});

test('a scratch index keeps racy file timestamps detectable', (t) => {
  const root = mkdtempSync(join(tmpdir(), 'engine-build-')); t.after(() => rmSync(root, { recursive: true, force: true }));
  const co = checkout(root, 'a'), source = join(co, 'v2/crates/a.rs');
  // Model Git's second-resolution stat check: a same-size edit shares the index's timestamp.
  git(co, 'config', 'core.checkStat', 'minimal'); git(co, 'config', 'core.trustctime', 'false');
  const stamp = new Date('2020-01-01T00:00:00Z');
  utimesSync(source, stamp, stamp); git(co, 'add', '-A');
  utimesSync(join(co, '.git/index'), stamp, stamp);
  const before = engineKey(co);
  writeFileSync(source, 'fn b() {}\n'); utimesSync(source, stamp, stamp);
  assert.notEqual(engineKey(co), before, 'copying the index must not make a racy file look older than it');
});

test('a new version is built once and shared; another checkout of it builds nothing', (t) => {
  const root = mkdtempSync(join(tmpdir(), 'engine-build-')); t.after(() => rmSync(root, { recursive: true, force: true }));
  const saved = { ...process.env }; t.after(() => { process.env = saved; });
  process.env.SOULS_ENGINE_BUILDS = join(root, 'shared'); delete process.env.CARGO_TARGET_DIR;
  const a = checkout(root, 'a'), b = checkout(root, 'b'), calls = [];
  const first = engineBuild({ checkout: a, compile: fake(calls) });
  assert.equal(first.built, true); assert.deepEqual(calls, [a]);
  assert.deepEqual(readdirSync(join(root, 'shared')), [first.key], 'published whole, no scratch or lock left');
  assert.deepEqual(readdirSync(join(first.shared, 'bin')).sort(), [...PROGRAMS].sort());
  const second = engineBuild({ checkout: b, compile: fake(calls) });
  assert.equal(second.key, first.key); assert.equal(second.built, false); assert.equal(calls.length, 1, 'b built nothing');
  assert.equal(second.bin, join(b, 'v2/target/release'));
  for (const p of PROGRAMS) assert.equal(readFileSync(join(second.bin, p), 'utf8'), readFileSync(join(first.bin, p), 'utf8'));
  assert.equal(readFileSync(join(second.pkg, 'replica.js'), 'utf8'), 'replica.js');
  writeFileSync(join(b, 'v2/crates/a.rs'), 'fn b() {}\n');
  const changed = engineBuild({ checkout: b, compile: fake(calls) });
  assert.equal(changed.built, true); assert.notEqual(changed.key, first.key); assert.equal(calls.length, 2);
  assert.match(readFileSync(join(changed.shared, 'bin/worldd'), 'utf8'), /fn b/);
});

test('a lock left by a builder that is gone is taken over', (t) => {
  const root = mkdtempSync(join(tmpdir(), 'engine-build-')); t.after(() => rmSync(root, { recursive: true, force: true }));
  const saved = { ...process.env }; t.after(() => { process.env = saved; });
  process.env.SOULS_ENGINE_BUILDS = join(root, 'shared'); delete process.env.CARGO_TARGET_DIR;
  const a = checkout(root, 'a'), key = engineKey(a), calls = [];
  // a pid that is not running: spawn and reap a process
  const dead = Number(execFileSync(process.execPath, ['-e', 'console.log(process.pid)'], { encoding: 'utf8' }).trim());
  mkdirSync(join(root, 'shared', `${key}.lock`), { recursive: true }); writeFileSync(join(root, 'shared', `${key}.lock`, 'pid'), String(dead));
  assert.equal(engineBuild({ checkout: a, compile: fake(calls), waitMs: 5000 }).built, true);
  assert.deepEqual(readdirSync(join(root, 'shared')), [key]);
});

// a stand-in for cargo's freshness: a target whose programs are newer than the checkout's files is left as it is,
// whichever checkout built them (cargo judges by time alone)
const cargoLike = (calls) => (co, target) => {
  const built = join(target, 'release/worldd');
  if (existsSync(built) && statSync(built).mtimeMs >= statSync(join(co, 'v2/crates/a.rs')).mtimeMs) return calls.push(`${co} fresh`);
  fake(calls)(co, target);
};

test('#6691: a target another checkout built last is not published as this checkout\'s version', (t) => {
  const root = mkdtempSync(join(tmpdir(), 'engine-build-')); t.after(() => rmSync(root, { recursive: true, force: true }));
  const saved = { ...process.env }; t.after(() => { process.env = saved; });
  process.env.SOULS_ENGINE_BUILDS = join(root, 'shared'); process.env.CARGO_TARGET_DIR = join(root, 'one-target');
  const main = checkout(root, 'main'), branch = checkout(root, 'branch'), calls = [];
  // main's files are older than anything built; a branch edits v2/ and builds first, into the same target
  const past = new Date('2026-01-01T00:00:00Z'); utimesSync(join(main, 'v2/crates/a.rs'), past, past);
  writeFileSync(join(branch, 'v2/crates/a.rs'), 'fn branch() {}\n');
  const b = engineBuild({ checkout: branch, compile: cargoLike(calls) });
  assert.match(readFileSync(join(b.shared, 'bin/worldd'), 'utf8'), /fn branch/);
  const m = engineBuild({ checkout: main, compile: cargoLike(calls) });
  assert.notEqual(m.key, b.key); assert.equal(m.built, true);
  assert.match(readFileSync(join(m.shared, 'bin/worldd'), 'utf8'), /fn a\(\)/, 'main\'s key holds main\'s programs, not the branch\'s');
  assert.deepEqual(calls, [branch, main], 'main\'s build was not taken as fresh');
  // the same checkout again, its files unchanged since its build: cargo's freshness stands
  writeFileSync(join(main, 'content/move.json'), '{"b":1}\n');
  assert.equal(engineBuild({ checkout: main, compile: cargoLike(calls) }).built, true);
  assert.deepEqual(calls.at(-1), `${main} fresh`);
});

// #7626: a file whose content changed while its time stayed before the last build (put back by `mv`, `cp -p`, a tool
// that restores a saved copy) looked built to cargo, so the old program was kept and shared under the new key
const restoredOld = (file, text) => { const { mtime } = statSync(file); writeFileSync(file, text); utimesSync(file, mtime, mtime); };

test('#7626: a change that keeps an old file time is still built, and only what changed is marked', (t) => {
  const root = mkdtempSync(join(tmpdir(), 'engine-build-')); t.after(() => rmSync(root, { recursive: true, force: true }));
  const saved = { ...process.env }; t.after(() => { process.env = saved; });
  process.env.SOULS_ENGINE_BUILDS = join(root, 'shared'); delete process.env.CARGO_TARGET_DIR; delete process.env.CARGO_BUILD_BUILD_DIR;
  const co = checkout(root, 'a'), calls = [];
  // Keep file times separate from the wall clock: a fast stand-in build may otherwise share the same
  // millisecond as markChanged's Date, or a sub-millisecond mtime rounded down by that Date.
  const before = new Date('2020-01-01T00:00:00Z'), after = new Date('2020-01-01T00:00:01Z');
  utimesSync(join(co, 'v2/crates/a.rs'), before, before);
  writeFileSync(join(co, 'v2/crates/b.rs'), 'fn b() {}\n');
  const first = engineBuild({ checkout: co, compile: cargoLike(calls) });
  assert.match(readFileSync(join(first.bin, 'worldd'), 'utf8'), /fn a\(\)/);
  utimesSync(join(first.bin, 'worldd'), after, after);
  const bTime = statSync(join(co, 'v2/crates/b.rs')).mtimeMs;
  restoredOld(join(co, 'v2/crates/a.rs'), 'fn restored() {}\n');
  const second = engineBuild({ checkout: co, compile: cargoLike(calls) });
  assert.notEqual(second.key, first.key); assert.equal(second.built, true);
  assert.deepEqual(calls, [co, co], 'the changed file was built again, not taken as fresh');
  assert.match(readFileSync(join(second.bin, 'worldd'), 'utf8'), /fn restored/);
  assert.match(readFileSync(join(second.shared, 'bin/worldd'), 'utf8'), /fn restored/, 'the new key shares the new program');
  assert.equal(statSync(join(co, 'v2/crates/b.rs')).mtimeMs, bTime, 'an unchanged file keeps its time');
});

// the same with cargo itself, on a one-file program
const hasCargo = (() => { try { execFileSync('cargo', ['--version'], { stdio: 'ignore' }); return true; } catch { return false; } })();
test('#7626: with cargo, a source put back with an old time is compiled again and the program differs', { skip: !hasCargo && 'no cargo here' }, (t) => {
  const root = mkdtempSync(join(tmpdir(), 'engine-build-')); t.after(() => rmSync(root, { recursive: true, force: true }));
  const saved = { ...process.env }; t.after(() => { process.env = saved; });
  process.env.SOULS_ENGINE_BUILDS = join(root, 'shared'); delete process.env.CARGO_TARGET_DIR; delete process.env.CARGO_BUILD_BUILD_DIR;
  const co = join(root, 'a'), main = join(co, 'v2/src/main.rs');
  mkdirSync(join(co, 'v2/src'), { recursive: true }); mkdirSync(join(co, 'content'));
  writeFileSync(join(co, 'v2/Cargo.toml'), '[package]\nname = "worldd"\nversion = "0.0.0"\nedition = "2021"\n\n[workspace]\n');
  writeFileSync(main, 'fn main() { println!("one"); }\n'); writeFileSync(join(co, 'v2/.gitignore'), '/target/\n'); writeFileSync(join(co, 'content/x.json'), '{}\n');
  execFileSync('cargo', ['generate-lockfile', '--offline'], { cwd: join(co, 'v2'), stdio: 'ignore' });
  git(co, 'init', '-q'); git(co, 'add', '-A'); git(co, '-c', 'user.name=t', '-c', 'user.email=t@t', 'commit', '-qm', 'one');
  const compiled = [];
  const cargo = (dir, target) => {
    const out = execFileSync('cargo', ['build', '--locked', '--offline', '--message-format=json'], { cwd: join(dir, 'v2'), encoding: 'utf8', env: { ...process.env, CARGO_TARGET_DIR: target }, stdio: ['ignore', 'pipe', 'ignore'] });
    compiled.push(out.split('\n').filter(Boolean).map((l) => JSON.parse(l)).some((m) => m.reason === 'compiler-artifact' && m.target?.name === 'worldd' && !m.fresh));
    // the program in release/, as the real build leaves it, and stand-ins for the rest
    mkdirSync(join(target, 'release'), { recursive: true }); mkdirSync(join(target, 'wasm-load/pkg'), { recursive: true });
    for (const p of PROGRAMS) copyFileSync(join(target, 'debug/worldd'), join(target, 'release', p));
    for (const f of ['replica.js', 'replica_bg.wasm']) writeFileSync(join(target, 'wasm-load/pkg', f), f);
  };
  const run = (bin) => execFileSync(join(bin, 'worldd'), { encoding: 'utf8' }).trim();
  assert.equal(run(engineBuild({ checkout: co, compile: cargo }).bin), 'one');
  restoredOld(main, 'fn main() { println!("two"); }\n');
  const second = engineBuild({ checkout: co, compile: cargo });
  assert.deepEqual(compiled, [true, true], 'cargo compiled the program again');
  assert.equal(run(second.bin), 'two'); assert.equal(run(join(second.shared, 'bin')), 'two');
});
