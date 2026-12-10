// #7780: nothing under tools/ starts the old engine's server (apps/server). Playtests, god-mode test tools and dev
// worlds start the new engine (v2/tools/dev/run.sh, through tools/playtest/arena/new-engine/world.mjs). This test reads
// every tracked code file under tools/ and fails, with the file and line, on one that starts an old-server program:
// a quoted `apps/server/src/main.ts` (or another of OLD_PROGRAMS) given as something to run, or a shell line that runs
// node on one. Reading a process's command line (`.includes(…)`, `.endsWith(…)`) is not starting it. A test file
// counts only where it also calls spawn/exec/fork on the same line (its fixtures may name the path).
// #7806: it also fails on a tool that imports the old server's code in-process: an import, a dynamic import or a
// require of a file under apps/server/src or apps/server/test (borrowing a package from apps/server's own dependencies,
// `createRequire('apps/server/package.json')`, is not its code).
//   node --test .github/scripts/old-server-gone.test.mjs

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = fileURLToPath(new URL('../..', import.meta.url));

/** The old server's programs a tool could run. */
const OLD_PROGRAMS = ['apps/server/src/main.ts', 'apps/server/src/god/walk-audit.ts'];
const program = OLD_PROGRAMS.map((p) => p.replace(/[.]/g, '\\.')).join('|');
/** A quoted program path, not read off a command line. */
const QUOTED = new RegExp(`(?<!(?:includes|endsWith|startsWith|indexOf)\\(\\s*)['"\`](?:\\./)?(?:${program})['"\`]`);
/** A shell line (not a comment) that runs node on a program. */
const SHELL = new RegExp(`^(?!\\s*#).*\\bnode\\b[^#]*?(?:${program})`);
const START = /\b(?:spawn|spawnSync|execFile|execFileSync|fork|exec|execSync)\s*\(/;
const CODE = /\.(?:mjs|cjs|js|ts|mts|sh)$/;
const TEST = /\.test\.(?:mjs|cjs|js|ts|mts)$/;

/** Files that still start an old-server program, each with why and the task it goes with. Each must still match:
 *  a file that stops starting the old server comes off this list in the same change. */
export const ALLOWED = {
  'tools/world-launcher/children.mjs': 'defaultCommand: the release boot rehearsal (deploy/ship/host-rehearse.sh) boots each old world\'s database with it; it goes with that rehearsal (#6561)',
  'tools/test-harness/walk/walk.mjs': 'the walk gate runs the old server\'s walk audit; the new engine has no per-place walk check with a baseline yet (#7780 report)',
};

/** A quoted path to the old server's code, and a line that loads one. */
const SERVER_CODE = /['"`](?:[^'"`\s]*\/)?apps\/server\/(?:src|test)\/[^'"`\s]+['"`]/;
const LOADS = /\bimport\s*\(|\bimport\s+[\w*{$]|\bfrom\s+['"`]|\brequire\s*\(|\bload\s*\(/;

/** Files that still import the old server's code in-process, each with why and the task it goes with. Each must still
 *  match: a file that stops importing it comes off this list in the same change. */
export const ALLOWED_IMPORTS = {
  'tools/world-launcher/deploy/boot-rehearsal.mjs': 'the release boot rehearsal (deploy/ship/host-rehearse.sh) opens each old world\'s database in-process; it goes with that rehearsal (#6561)',
  'tools/world-launcher/deploy/boot-rehearsal.test.mjs': 'the boot rehearsal\'s test and its old-owner fixture; it goes with that rehearsal (#6561)',
  'tools/world-launcher/deploy/eyes-browser.mjs': 'the post-deploy eyes take the old server\'s browser rule (browser-config.mjs); it goes with apps/server',
  'tools/meaning/materialize.mjs': 'writes a meaning\'s assets through the old server\'s asset store; it goes with apps/server',
};

/** Lines in `files` that import the old server's code in-process: [`file:line: text`]. */
export function importers(files, read) {
  const out = [];
  for (const f of files) {
    if (!f.startsWith('tools/') || !CODE.test(f) || f.includes('/node_modules/')) continue;
    let text;
    try { text = read(f); } catch { continue; }
    text.split('\n').forEach((line, i) => {
      if (/^\s*(?:\/\/|\*|#)/.test(line)) return;
      if (SERVER_CODE.test(line) && LOADS.test(line)) out.push(`${f}:${i + 1}: ${line.trim().slice(0, 160)}`);
    });
  }
  return out;
}

/** Lines in `files` that start an old-server program: [`file:line: text`]. */
export function starters(files, read) {
  const out = [];
  for (const f of files) {
    if (!f.startsWith('tools/') || !CODE.test(f) || f.includes('/node_modules/')) continue;
    let text;
    try { text = read(f); } catch { continue; }
    const shell = f.endsWith('.sh'), isTest = TEST.test(f);
    text.split('\n').forEach((line, i) => {
      if (/^\s*(?:\/\/|\*|#)/.test(line)) return;
      const hit = (QUOTED.test(line) && (!isTest || START.test(line))) || (shell && SHELL.test(line));
      if (hit) out.push(`${f}:${i + 1}: ${line.trim().slice(0, 160)}`);
    });
  }
  return out;
}

test('#7780: the pattern finds each way a tool started the old server, and not a command line read or a fixture', () => {
  const one = (f, line) => starters([f], () => line).length === 1;
  for (const [f, line] of [
    ['tools/a.mjs', "const child = spawn(process.execPath, ['apps/server/src/main.ts'], { cwd: root });"],
    ['tools/a.mjs', "return { cmd: process.execPath, args: [...hook, 'apps/server/src/main.ts'], env };"],
    ['tools/a.mjs', "export const AUDIT = 'apps/server/src/god/walk-audit.ts';"],
    ['tools/a.test.mjs', "const p = spawn('node', ['apps/server/src/main.ts']);"],
    ['tools/a.sh', 'node apps/server/src/main.ts --port 4000'],
    ['tools/a.sh', '  PORT=1 exec node --env-file=x ./apps/server/src/main.ts'],
  ]) assert.ok(one(f, line), line);
  for (const [f, line] of [
    ['tools/a.mjs', "if ((process.argv[1] ?? '').endsWith('apps/server/src/main.ts')) {"],
    ['tools/a.sh', "  } else if (kid?.pid && cl.includes('apps/server/src/main.ts')) rows.push(x);"],
    ['tools/a.mjs', '// one `apps/server/src/main.ts` per world'],
    ['tools/a.sh', '# older 22.x needs the flag for apps/server/src/main.ts'],
    ['tools/a.test.mjs', "for (const f of ['apps/server/src/main.ts', 'g.json']) writeFileSync(f, '');"],
    ['tools/a.mjs', "const { Db } = await load('apps/server/src/db.ts');"],
    ['apps/x.mjs', "spawn(process.execPath, ['apps/server/src/main.ts']);"],
    ['tools/a.mjs', "spawn('bash', [join(checkout, 'v2/tools/dev/run.sh')]);"],
  ]) assert.ok(!starters([f], () => line).length, line);
});

test('#7780: no tracked file under tools/ starts the old server (apps/server)', () => {
  const files = execFileSync('git', ['ls-files', '-z', 'tools'], { cwd: ROOT, encoding: 'utf8', maxBuffer: 256 << 20 }).split('\0').filter(Boolean);
  const found = starters(files, (f) => readFileSync(join(ROOT, f), 'utf8'));
  const allowed = found.filter((l) => Object.hasOwn(ALLOWED, l.split(':')[0]));
  assert.deepEqual(found.filter((l) => !allowed.includes(l)), [], 'start the new engine (tools/playtest/arena/new-engine/world.mjs, v2/tools/dev/run.sh) instead');
  for (const f of Object.keys(ALLOWED)) assert.ok(allowed.some((l) => l.startsWith(`${f}:`)), `${f} no longer starts the old server: take it off ALLOWED`);
});

test('#7806: the pattern finds each way a tool imported the old server in-process, and not a package borrowed or a name', () => {
  const one = (f, line) => importers([f], () => line).length === 1;
  for (const [f, line] of [
    ['tools/a.mjs', "import { Db } from '../../apps/server/src/db.ts';"],
    ['tools/a.mjs', "const { WorldHost } = await import(pathToFileURL(join(tree, 'apps/server/src/world.ts')).href);"],
    ['tools/a.mjs', "const {config} = await import(tree('apps/server/src/config.ts'));"],
    ['tools/a.mjs', "const { Db } = await load('apps/server/src/db.ts');"],
    ['tools/a.mjs', "const x = require('../apps/server/src/x.ts');"],
    ['tools/a.test.mjs', "import {fixture} from '../../../apps/server/test/native-owner-fixture.ts';"],
  ]) assert.ok(one(f, line), line);
  for (const [f, line] of [
    ['tools/a.mjs', "const req=createRequire(resolve(root,'apps/server/package.json'));"],
    ['tools/a.mjs', '// import from apps/server/src/world.ts'],
    ['tools/a.test.mjs', "const c = renderComment(r, { files: [{ file: 'apps/server/a.ts', tier: 'T1' }] });"],
    ['tools/a.mjs', "if (changed.some((f) => f.startsWith('apps/server/src/'))) scope.add('server');"],
    ['tools/a.mjs', "return { cmd: process.execPath, args: ['--import', './hook.mjs', 'apps/server/src/main.ts'] };"],
    ['apps/x.mjs', "import { Db } from './db.ts';"],
  ]) assert.ok(!importers([f], () => line).length, line);
});

test('#7806: no tracked file under tools/ imports the old server (apps/server) in-process', () => {
  const files = execFileSync('git', ['ls-files', '-z', 'tools'], { cwd: ROOT, encoding: 'utf8', maxBuffer: 256 << 20 }).split('\0').filter(Boolean);
  const found = importers(files, (f) => readFileSync(join(ROOT, f), 'utf8'));
  const allowed = found.filter((l) => Object.hasOwn(ALLOWED_IMPORTS, l.split(':')[0]));
  assert.deepEqual(found.filter((l) => !allowed.includes(l)), [], 'speak the new engine\'s Soul API instead, or delete the tool');
  for (const f of Object.keys(ALLOWED_IMPORTS)) assert.ok(allowed.some((l) => l.startsWith(`${f}:`)), `${f} no longer imports the old server: take it off ALLOWED_IMPORTS`);
});
