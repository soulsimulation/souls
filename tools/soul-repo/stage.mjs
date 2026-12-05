// The `soul` repository's first tree (K36a, #6087): what moves out of this repository, laid out as the new repository
// starts with it, plus the files only it has (package.json, its checks, its tagged build, README, LICENSE, AGENTS.md).
// The boundary and the release: docs/design/soul-repository.md, sections 2 to 4. The world kit it tests against:
// tools/kit/pack.mjs. This script creates nothing on GitHub; the owner creates the repository.
//
//   node tools/soul-repo/stage.mjs <empty folder> [--kit-version <p.n> --kit-sha256 <hex>]
//       writes the tree into the folder (it must be empty or absent) and prints what it moved, rewrote and could not
//       resolve. Without a kit pin, kit.pin.json names none and the new repository's checks say so until one is set.
//
// Paths keep their shape inside the client (`v2/client/src/x` becomes `src/x`). A relative path in a moved file that
// pointed at another moved file is rewritten to its new place; one that pointed at a file the world kit carries
// (section 3) is rewritten to `kit/share/<its path here>` (the library: `kit/lib`). Anything else it pointed at stays
// in Souls and is listed as unresolved: those are the tests that need a change in `soul` before they pass there.
import { execFileSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, posix } from 'node:path';
import { fileURLToPath } from 'node:url';
import { isMain } from '../lib/is-main.mjs';
import { SHARE, PROGRAMS } from '../kit/pack.mjs';

const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..', '..');

/** What moves (section 2): [path here, path in `soul`], a folder or a file; the longest match wins. */
export const MOVES = [
  ['v2/client/src', 'src'],
  ['v2/client/skill', 'skill'],
  ['v2/client/skills', 'skills'],
  ['v2/client/served', 'served'],
  ['v2/client/test/compat/released', 'test/compat/released'],
  ['tools/client-eval', 'tools/client-eval'],
  ['v2/tools/creator-eval', 'tools/creator-eval'],
  ['v2/tools/terrain/patch.ts', 'tools/terrain/patch.ts'],
  ['v2/tools/terrain/patch.test.ts', 'tools/terrain/patch.test.ts'],
  ['tools/lib/is-main.mjs', 'tools/lib/is-main.mjs'],
  ['v2/docs/agent-skill.md', 'docs/agent-skill.md'],
  ['v2/docs/creator-verbs.md', 'docs/creator-verbs.md'],
  ['v2/docs/automation-contract.md', 'docs/automation-contract.md'],
];
/** Inside a moved folder but staying here (section 2 and 6): serving, and the world's guard of released clients. */
export const STAYS = [
  'v2/client/served/serve.mjs',
  'v2/client/served/served.test.mjs',
];
/** Folders that are not files, mapped so that paths built from them land right (`join(v2, 'client/src/…')`). */
const ANCHORS = { '': '.', v2: '.', 'v2/client': '.', '.local': '.local' };
/** The walk of section 4, step 3: one local fake-mind world from an empty folder. Run apart from the other tests. */
export const WALK = ['served/e2e/world.test.mjs'];
/** The package the shared ground model imports, at the version this repository installs. */
const ZOD = '4.6.7';

/** The path in `soul` for a path here, or null when it stays here and the kit does not carry it. */
export function mapPath(p) {
  p = posix.normalize(p).replace(/\/$/, '');
  if (p === '.') p = '';
  if (p === 'v2/target/wasm-load/pkg' || p.startsWith('v2/target/wasm-load/pkg/')) return 'kit/lib' + p.slice('v2/target/wasm-load/pkg'.length);
  for (const e of SHARE.map((s) => s.replace(/\/\*\*$/, ''))) if (p === e || p.startsWith(e + '/')) return `kit/share/${p}`;
  if (p in ANCHORS) return ANCHORS[p];
  if (p.startsWith('.local/')) return p;   // a test's scratch stays under the repository's own ignored .local/
  if (STAYS.includes(p)) return null;
  let best = null;
  for (const [from, to] of MOVES) if ((p === from || p.startsWith(from + '/')) && (!best || from.length > best[0].length)) best = [from, to];
  return best ? best[1] + p.slice(best[0].length) : null;
}

const rel = (fromDir, to) => {
  const r = posix.relative(fromDir, to);
  return r === '' ? '.' : r.startsWith('.') ? r : `./${r}`;
};

const ANCHOR_DEF = /(?:const|let)\s+(\w+)\s*=\s*resolve\(\s*(?:here|__dirname|dirname\((?:fileURLToPath\(import\.meta\.url\)|new URL\(import\.meta\.url\)\.pathname)\))\s*,\s*(['"])(\.\.?(?:\/\.\.)*)\2\s*\)/g;
/** A relative path in quotes, or the fixed start of one in a template (`../kinds/${name}.json`). */
const RELATIVE = /(['"`])(\.\.?(?:\/[^'"`\n$]*)?)(['"`]|\$\{)/g;
const REPO_PATH = /(['"])((?:v2|packages|tools)\/[\w.@/-]+)\1/g;

/**
 * Rewrites the paths in one moved source file. Returns { text, rewrites, unresolved }: `unresolved` lists the paths
 * here that the file reaches and `soul` will not have.
 */
export function rewrite(text, from, to, exists = (p) => existsSync(join(ROOT, p))) {
  const fromDir = posix.dirname(from), toDir = posix.dirname(to);
  const edits = [], unresolved = new Set();
  const covered = (i) => edits.some((e) => i >= e.start && i < e.end);
  const edit = (start, end, before, after) => { edits.push({ start, end, text: after, changed: before !== after }); };
  // Anchors: a name set to a folder above the file (`const v2 = resolve(here, '../../..')`); paths joined onto it are
  // read from that folder, not from the file's own.
  for (const m of text.matchAll(ANCHOR_DEF)) {
    const dir = posix.normalize(posix.join(fromDir, m[3])), at = mapPath(dir === '.' ? '' : dir);
    if (at === null) continue;
    const joined = new RegExp(`\\b(?:join|resolve)\\(\\s*${m[1]}\\s*,\\s*(['"])([^'"\\n$]+)\\1`, 'g');
    for (const j of text.matchAll(joined)) {
      const s = j[2], start = j.index + j[0].length - s.length - 1;
      const orig = posix.normalize(posix.join(dir === '.' ? '' : dir, s));
      if (orig.startsWith('..')) { edit(start, start + s.length, s, s); continue; }
      const target = mapPath(orig);
      if (target === null) { if (exists(orig)) unresolved.add(orig); edit(start, start + s.length, s, s); continue; }
      const r = posix.relative(at, target) || '.';
      edit(start, start + s.length, s, s.endsWith('/') ? r + '/' : r);
    }
  }
  for (const m of text.matchAll(RELATIVE)) {
    const s = m[2], start = m.index + 1;
    if (m[3] === '${' ? m[1] !== '`' : m[3] !== m[1]) continue;
    if (covered(start) || s === '.' || s === './') continue;
    const orig = posix.normalize(posix.join(fromDir, s));
    if (orig.startsWith('..')) continue;
    const target = mapPath(orig);
    if (target === null) { if (exists(orig)) unresolved.add(orig); continue; }
    const r = rel(toDir, target);
    edit(start, start + s.length, s, s.endsWith('/') && !r.endsWith('/') ? r + '/' : r);
  }
  for (const m of text.matchAll(REPO_PATH)) {
    const s = m[2], start = m.index + 1;
    if (covered(start) || !exists(s.replace(/\/$/, ''))) continue;
    const target = mapPath(s);
    if (target === null) { unresolved.add(s.replace(/\/$/, '')); continue; }
    edit(start, start + s.length, s, s.endsWith('/') ? target + '/' : target);
  }
  edits.sort((a, b) => b.start - a.start);
  let out = text;
  for (const e of edits) out = out.slice(0, e.start) + e.text + out.slice(e.end);
  return { text: out, rewrites: edits.filter((e) => e.changed).length, unresolved: [...unresolved].sort() };
}

/**
 * Edits that are not a path's new place but what the move means: the bundle names `soul` as its source, at the tag.
 * Each text must appear exactly once in its file, or staging stops.
 */
export const PATCHES = {
  'src/hatch/hatch.test.mjs': [
    ['const pkg = `${target}wasm-load/pkg/`;', "const pkg = fileURLToPath(new URL('../../kit/lib/', import.meta.url));"],
  ],
  'served/build.mjs': [
    ["export const REPOSITORY = 'https://github.com/soulsimulation/souls';", "export const REPOSITORY = 'https://github.com/soulsimulation/soul';"],
    ['export const sourceOf = (commit) => `${REPOSITORY}/tree/${commit ?? \'main\'}/v2/client`;', 'export const sourceOf = (commit) => `${REPOSITORY}/tree/${commit ?? \'main\'}`;'],
  ],
};

function applyPatches(name, text) {
  for (const [before, after] of PATCHES[name] ?? []) {
    const n = text.split(before).length - 1;
    if (n !== 1) throw new Error(`stage: ${name} has ${n} copies of a text it patches, not one: ${before.slice(0, 80)}`);
    text = text.replace(before, () => after);
  }
  return text;
}

/** The tracked files here that move, as [path here, path in `soul`]. */
export function movedFiles() {
  const tracked = execFileSync('git', ['-C', ROOT, 'ls-files', '-z'], { encoding: 'utf8' }).split('\0').filter(Boolean);
  return tracked.map((f) => [f, mapPath(f)]).filter(([f, t]) => t !== null && !t.startsWith('kit/') && !(f in ANCHORS));
}

const TEXT = /\.(mjs|js|ts|cjs)$/;

/** Writes the tree into `out`. Returns { files, rewrites, unresolved: {file: [paths]} }. */
export function stage(out, { kitVersion = null, kitSha256 = null } = {}) {
  if (existsSync(out) && readdirSync(out).length) throw new Error(`stage: ${out} is not empty`);
  if ((kitVersion === null) !== (kitSha256 === null)) throw new Error('stage: --kit-version and --kit-sha256 go together');
  if (kitVersion !== null && (!/^\d+\.\d+$/.test(kitVersion) || !/^[0-9a-f]{64}$/.test(kitSha256))) throw new Error('stage: a kit pin is <p.n> and a 64-hex sha256');
  const written = [], unresolved = {};
  let rewrites = 0;
  const put = (name, bytes) => {
    mkdirSync(dirname(join(out, name)), { recursive: true });
    writeFileSync(join(out, name), bytes);
    written.push(name);
  };
  for (const [from, to] of movedFiles()) {
    if (!TEXT.test(from)) {
      mkdirSync(dirname(join(out, to)), { recursive: true });
      copyFileSync(join(ROOT, from), join(out, to));
      written.push(to);
      continue;
    }
    const r = rewrite(readFileSync(join(ROOT, from), 'utf8'), from, to);
    rewrites += r.rewrites;
    if (r.unresolved.length) unresolved[to] = r.unresolved;
    put(to, applyPatches(to, r.text));
  }
  const pin = kitVersion === null ? { version: null, sha256: null, url: null }
    : { version: kitVersion, sha256: kitSha256, url: `https://github.com/soulsimulation/souls/releases/download/kit-${kitVersion}/souls-kit-${kitVersion}.tar.gz` };
  for (const [name, text] of Object.entries(generated(pin))) put(name, text);
  put('LICENSE', readFileSync(join(ROOT, 'LICENSE')));
  return { files: written.sort(), rewrites, unresolved };
}

/** The files only `soul` has. */
export function generated(pin) {
  const programs = PROGRAMS.map((p) => `'${p}'`).join(', ');
  return {
    'package.json': JSON.stringify({
      name: 'soul',
      private: true,
      description: 'The Souls client: the program an owner\'s agent runs to control a Soul.',
      type: 'module',
      license: 'MIT',
      engines: { node: '>=22.18' },
      scripts: {
        kit: 'node tools/kit.mjs fetch',
        test: 'node tools/test.mjs',
        walk: 'node tools/test.mjs --walk',
        build: 'node tools/release.mjs build',
      },
      dependencies: { zod: ZOD },
    }, null, 2) + '\n',
    'kit.pin.json': JSON.stringify(pin, null, 2) + '\n',
    '.gitignore': ['node_modules/', 'kit/', '.cache/', '.local/', 'dist/', ''].join('\n'),
    'AGENTS.md': AGENTS,
    'README.md': README,
    'tools/kit.mjs': KIT_SCRIPT,
    'tools/test.mjs': TEST_SCRIPT.replace('__PROGRAMS__', programs).replace('__WALK__', JSON.stringify(WALK)),
    'tools/release.mjs': RELEASE_SCRIPT,
    '.github/workflows/check.yml': CHECK_WORKFLOW,
    '.github/workflows/release.yml': RELEASE_WORKFLOW,
  };
}

const AGENTS = `# AGENTS.md

Rules for anyone changing this repository, human or agent. Short on purpose: every line binds.

- This is the Souls client. The world side (worlds, the engine, the library's Rust source, the site) is in
  [soulsimulation/souls](https://github.com/soulsimulation/souls), and so is the agenda: a pull request here names its
  task as \`soulsimulation/souls#<n>\`.
- Minds are fake in every test (\`BRAIN_MODE=fake\`). Never run a live model unless the task is testing the models.
- A home's data and credentials are the owner's: never read, print, rewrite or delete \`.souls/credentials.json\` or
  a Soul's data, in code, tests or tools. Tests use a new temporary home.
- No secrets in the tree, and no device details (personal paths, usernames, hosts, private IPs, local URLs) in
  anything published: commits, pull requests, issues, releases.
- This repository never builds Rust. What it needs from the world side comes in the world kit, by hash
  (\`kit.pin.json\`; \`SOULS_KIT=<folder or tarball>\` for a local build). A change that needs both sides lands world
  first, additive, then here (soulsimulation/souls, docs/design/soul-repository.md, section 5).
- Checks: \`npm test\` and \`npm run walk\`. Green merges. Release notes are the merged titles.
- A release is a tag \`v<x.y.z>\` on main. The version is stamped by the tag, never in a pull request.
`;

const README = `# soul

The Souls client: one file an owner's agent runs to control a Soul in any Souls world, with its skill, its help and
the creator command. Served today as \`eden.mjs\`.

The world side, and the plan this repository follows, live in
[soulsimulation/souls](https://github.com/soulsimulation/souls) (docs/design/soul-repository.md).

## Working on it

Node 22.18 or newer.

    npm install
    npm run kit          # the world kit kit.pin.json names, fetched and checked by hash into kit/
    npm test             # the client's tests, against the kit's world programs and library
    npm run walk         # one walk on a local fake-mind world

The kit's world programs are built for Linux. On another machine, point at a kit built from a Souls checkout:
\`SOULS_KIT=<folder or souls-kit-*.tar.gz> npm run kit\` (souls: tools/kit/pack.mjs).

## A release

A tag \`v<x.y.z>\` on main. The release workflow fetches the pinned kit, runs the tests and the walk, builds the
served set stamped with the tag's version and commit, and publishes \`soul-client-<x.y.z>.tar\` with
\`release.json\` (\`{version, sha256, bytes, clientSha256, kit, commit, firstTryAcceptance}\`). Worlds start serving
it when Souls pins it.

## Licence

MIT, see LICENSE.
`;

const KIT_SCRIPT = `// The world kit: what this client borrows from the world side (the library, the world programs its tests start, a
// few shared files), one download from soulsimulation/souls, named by kit.pin.json and checked by hash.
//
//   node tools/kit.mjs fetch     unpacks the pinned kit into kit/, or with SOULS_KIT=<folder or .tar.gz> a local one
//   node tools/kit.mjs where     prints the kit's version and the folder its programs are in, for this machine
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { cpSync, existsSync, mkdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

export const ROOT = join(dirname(fileURLToPath(import.meta.url)), '..');
export const KIT = join(ROOT, 'kit');
const sha256 = (b) => createHash('sha256').update(b).digest('hex');

/** The pin: { version, sha256, url }. */
export const pin = () => JSON.parse(readFileSync(join(ROOT, 'kit.pin.json'), 'utf8'));

/** kit/kit.json, or null when no kit is unpacked. */
export function current() {
  const f = join(KIT, 'kit.json');
  return existsSync(f) ? JSON.parse(readFileSync(f, 'utf8')) : null;
}

/** Every file kit.json names is in kit/ with its bytes; returns the problems (none: []). */
export function verify(dir = KIT) {
  const kit = JSON.parse(readFileSync(join(dir, 'kit.json'), 'utf8'));
  const problems = [];
  for (const f of kit.files) {
    const p = join(dir, f.name);
    if (!existsSync(p)) { problems.push(\`\${f.name}: missing\`); continue; }
    const b = readFileSync(p);
    if (b.length !== f.bytes || sha256(b) !== f.sha256) problems.push(\`\${f.name}: not the bytes kit.json names\`);
  }
  return problems;
}

function unpack(tarball) {
  rmSync(KIT, { recursive: true, force: true });   // kit/ is this script's own folder, made again from the tarball
  mkdirSync(KIT, { recursive: true });
  const r = spawnSync('tar', ['-xzf', tarball, '-C', KIT], { stdio: 'inherit' });
  if (r.status !== 0) throw new Error(\`kit: tar exited \${r.status}\`);
}

export async function fetchKit() {
  const local = process.env.SOULS_KIT;
  if (local) {
    const from = resolve(local);
    if (statSync(from).isDirectory()) {
      rmSync(KIT, { recursive: true, force: true });   // kit/ is this script's own folder, copied again from SOULS_KIT
      cpSync(from, KIT, { recursive: true });
    } else unpack(from);
  } else {
    const p = pin();
    if (!p.version) throw new Error('kit: kit.pin.json names no kit yet. Publish one from soulsimulation/souls (kit.yml) and pin it, or set SOULS_KIT');
    if (current()?.version === p.version && existsSync(join(KIT, '.sha256')) && readFileSync(join(KIT, '.sha256'), 'utf8').trim() === p.sha256) return current();
    const cache = join(ROOT, '.cache', \`souls-kit-\${p.version}.tar.gz\`);
    if (!existsSync(cache) || sha256(readFileSync(cache)) !== p.sha256) {
      const res = await fetch(p.url);
      if (!res.ok) throw new Error(\`kit: \${p.url} answered \${res.status}\`);
      const bytes = Buffer.from(await res.arrayBuffer());
      if (sha256(bytes) !== p.sha256) throw new Error(\`kit: \${p.url} is not the kit kit.pin.json names (sha256 \${sha256(bytes)})\`);
      mkdirSync(dirname(cache), { recursive: true });
      writeFileSync(cache, bytes);
    }
    unpack(cache);
    writeFileSync(join(KIT, '.sha256'), p.sha256 + '\\n');
  }
  const problems = verify();
  if (problems.length) throw new Error(\`kit: \${problems.join('; ')}\`);
  return current();
}

/** The folder with the kit's world programs for this machine. */
export const programs = () => join(KIT, 'bin', \`\${process.platform}-\${process.arch}\`);

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const cmd = process.argv[2];
  try {
    if (cmd === 'fetch') {
      const k = await fetchKit();
      console.log(\`kit \${k.version} (protocol \${k.protocol}, from \${k.commit.slice(0, 12)}): \${k.files.length} files checked, programs for \${k.platforms.join(', ')}\`);
    } else if (cmd === 'where') {
      const k = current();
      console.log(k ? \`kit \${k.version}: \${programs()}\` : 'no kit: npm run kit');
    } else { console.error('usage: kit.mjs fetch | where'); process.exitCode = 2; }
  } catch (e) { console.error(e.message); process.exitCode = 1; }
}
`;

const TEST_SCRIPT = `// The client's checks: every test file, with the world kit's programs and library (npm run kit first).
//   node tools/test.mjs [files…]     the tests (all but the walk, or the files named)
//   node tools/test.mjs --walk       the walk: one local fake-mind world from an empty folder
// Each test starts the world programs it needs from the kit, in its own temporary folder.
import { spawnSync } from 'node:child_process';
import { existsSync, readdirSync } from 'node:fs';
import { availableParallelism } from 'node:os';
import { join, relative } from 'node:path';
import { current, KIT, programs, ROOT } from './kit.mjs';

const PROGRAMS = [__PROGRAMS__];
export const WALK = __WALK__;
const SKIP = new Set(['node_modules', 'kit', '.cache', '.local', 'dist', '.git']);

function tests(dir = ROOT) {
  return readdirSync(dir, { withFileTypes: true }).flatMap((e) => {
    if (SKIP.has(e.name)) return [];
    const p = join(dir, e.name);
    return e.isDirectory() ? tests(p) : /\\.test\\.(mjs|ts)$/.test(e.name) ? [relative(ROOT, p)] : [];
  }).sort();
}

const kit = current();
if (!kit) { console.error('no kit in kit/: npm run kit (or SOULS_KIT=<folder or tarball> npm run kit)'); process.exit(1); }
const env = { ...process.env, SOULS_REPLICA_PKG: join(KIT, 'lib') };
for (const p of PROGRAMS) {
  const at = join(programs(), p);
  if (!existsSync(at)) continue;
  env[p.toUpperCase()] = at;                        // WORLDD, GATEWAYD, …, and ASSETS-CHECK as the tests spell it
  env[p.toUpperCase().replaceAll('-', '_')] = at;   // ASSETS_CHECK
}
const args = process.argv.slice(2);
const walk = args.includes('--walk');
const named = args.filter((a) => !a.startsWith('--'));
const files = walk ? WALK : named.length ? named : tests().filter((f) => !WALK.includes(f));
const jobs = Number(process.env.TEST_CONCURRENCY) || Math.min(4, availableParallelism());
const r = spawnSync(process.execPath, ['--test', \`--test-concurrency=\${jobs}\`, ...files], { cwd: ROOT, env, stdio: 'inherit' });
process.exitCode = r.status ?? 1;
`;

const RELEASE_SCRIPT = `// A release's served set (soulsimulation/souls, docs/design/soul-repository.md, section 4, steps 4 and 5).
//   node tools/release.mjs build --version <x.y.z> [--commit <40 hex>] [--out dist] [--walk <walk.json>]
// builds the served set with the kit's library into <out>/client, packs <out>/soul-client-<x.y.z>.tar and writes
// <out>/release.json: {version, sha256, bytes, clientSha256, kit, commit, firstTryAcceptance}.
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { build } from '../served/build.mjs';
import { current, KIT, pin, ROOT } from './kit.mjs';

const sha256 = (b) => createHash('sha256').update(b).digest('hex');
const opts = Object.fromEntries(process.argv.slice(3).flatMap((a, i, all) => a.startsWith('--') ? [[a.slice(2), all[i + 1]]] : []));
if (process.argv[2] !== 'build' || !/^\\d+\\.\\d+\\.\\d+$/.test(opts.version ?? '')) {
  console.error('usage: release.mjs build --version <x.y.z> [--commit <40 hex>] [--out dist] [--walk <walk.json>]');
  process.exit(2);
}
const kit = current();
if (!kit) { console.error('no kit in kit/: npm run kit'); process.exit(1); }
const out = resolve(opts.out ?? join(ROOT, 'dist')), client = join(out, 'client');
mkdirSync(client, { recursive: true });
build({ out: client, version: opts.version, pkg: join(KIT, 'lib'), commit: opts.commit, strict: true });
const tar = join(out, \`soul-client-\${opts.version}.tar\`);
const names = readdirSync(client).sort();
const t = spawnSync('tar', ['-cf', tar, '-C', client, ...names], { stdio: 'inherit', env: { ...process.env, COPYFILE_DISABLE: '1' } });
if (t.status !== 0) { console.error(\`tar exited \${t.status}\`); process.exit(1); }
const bytes = readFileSync(tar);
const walked = opts.walk && existsSync(opts.walk) ? JSON.parse(readFileSync(opts.walk, 'utf8')) : null;
const release = {
  version: opts.version, sha256: sha256(bytes), bytes: bytes.length,
  clientSha256: sha256(readFileSync(join(client, 'eden.mjs'))),
  kit: { version: kit.version, sha256: pin().sha256 ?? null, protocol: kit.protocol },
  commit: opts.commit ?? null,
  firstTryAcceptance: walked?.firstTryAcceptance ?? null,
};
writeFileSync(join(out, 'release.json'), JSON.stringify(release, null, 2) + '\\n');
console.log(\`soul-client-\${opts.version}.tar: \${release.bytes} bytes, sha256 \${release.sha256}\`);
`;

const ACTIONS = `      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with: { persist-credentials: false }
      - uses: actions/setup-node@949feb2413d6458794dcd2491c4babbbce0c15c1 # v7.1.0
        with: { node-version: 22 }
      - name: The pinned world kit, by hash
        uses: actions/cache@55cc8345863c7cc4c66a329aec7e433d2d1c52a9 # v6.1.0
        with:
          path: .cache
          key: kit-\${{ hashFiles('kit.pin.json') }}
      - run: npm install --no-audit --no-fund
      - run: node tools/kit.mjs fetch
`;

const CHECK_WORKFLOW = `# The one required check (soulsimulation/souls, docs/design/soul-repository.md, section 4): the pinned world kit,
# the client's own tests against its world programs, and one walk on a local fake-mind world. No Rust is built.
name: check
on:
  pull_request:
  push:
    branches: [main]
permissions:
  contents: read
concurrency: { group: "check-\${{ github.ref }}", cancel-in-progress: true }
jobs:
  check:
    runs-on: ubuntu-24.04
    timeout-minutes: 20
    env:
      BRAIN_MODE: fake
    steps:
${ACTIONS}      - name: Tests
        run: node tools/test.mjs
      - name: Walk
        run: node tools/test.mjs --walk
`;

const RELEASE_WORKFLOW = `# A release is a tag v<x.y.z> on main (soulsimulation/souls, docs/design/soul-repository.md, section 4): the pinned
# kit, the tests and the walk, then the served set stamped with the tag's version and commit, published as a GitHub
# release with its hash. No Rust, no page build, no GPU. Aim: under 10 minutes from tag to published release.
name: release
on:
  push:
    tags: ['v[0-9]+.[0-9]+.[0-9]+']
permissions:
  contents: read
concurrency: { group: release, cancel-in-progress: false }
jobs:
  release:
    runs-on: ubuntu-24.04
    timeout-minutes: 20
    permissions:
      contents: write   # the release for this tag
    env:
      BRAIN_MODE: fake
    steps:
      - name: The tag is on main
        env:
          GH_TOKEN: \${{ github.token }}
        run: |
          echo "STARTED=$(date +%s)" >> "$GITHUB_ENV"
          status=$(gh api "repos/$GITHUB_REPOSITORY/compare/main...$GITHUB_SHA" --jq .status)
          [ "$status" = identical ] || [ "$status" = behind ] || { echo "::error::$GITHUB_REF_NAME is not on main ($status)"; exit 1; }
${ACTIONS}      - name: Tests
        run: node tools/test.mjs
      - name: Walk
        run: node tools/test.mjs --walk
      - name: Build the served set
        run: |
          node tools/release.mjs build --version "\${GITHUB_REF_NAME#v}" --commit "$GITHUB_SHA" --out "$RUNNER_TEMP/release"
          echo "Built in $(( $(date +%s) - STARTED )) s from the job's start" >> "$GITHUB_STEP_SUMMARY"
      - name: Publish
        env:
          GH_TOKEN: \${{ github.token }}
        run: |
          v="\${GITHUB_REF_NAME#v}"; d="$RUNNER_TEMP/release"
          hash=$(node -p "require('$d/release.json').sha256")
          printf 'Soul client %s, built from %s.\\n\\nsoul-client-%s.tar sha256 \`%s\`\\n' "$v" "$GITHUB_SHA" "$v" "$hash" > "$d/notes.md"
          gh release create "$GITHUB_REF_NAME" --verify-tag --title "Soul client $v" --notes-file "$d/notes.md" \\
            "$d/soul-client-$v.tar" "$d/release.json"
          echo "Published $GITHUB_REF_NAME in $(( $(date +%s) - STARTED )) s from the job's start: sha256 $hash" >> "$GITHUB_STEP_SUMMARY"
`;

if (isMain(import.meta.url)) {
  const argv = process.argv.slice(2);
  const opt = (name) => { const i = argv.indexOf(name); return i < 0 ? null : argv[i + 1]; };
  const out = argv.find((a, i) => !a.startsWith('--') && !argv[i - 1]?.startsWith('--'));
  if (!out) { console.error('usage: stage.mjs <empty folder> [--kit-version <p.n> --kit-sha256 <hex>]'); process.exit(2); }
  try {
    const r = stage(out, { kitVersion: opt('--kit-version'), kitSha256: opt('--kit-sha256') });
    console.log(`staged ${r.files.length} files, ${r.rewrites} paths rewritten`);
    const u = Object.entries(r.unresolved);
    if (u.length) {
      console.log(`${u.length} files reach paths that stay in Souls:`);
      for (const [f, paths] of u) console.log(`  ${f}: ${paths.join(', ')}`);
    }
  } catch (e) {
    console.error(e.message);
    process.exitCode = 1;
  }
}
