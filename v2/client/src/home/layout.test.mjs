// #6074: v2/docs/home-layout.md lists every file the client keeps in a home. These checks hold the code to the page:
// a module that writes files and is not on it, a file name a home's writer uses that the page never names, or a file
// the client leaves in a home that no row of the page matches, each fails.
import { strict as assert } from 'node:assert';
import { mkdtempSync, readdirSync, readFileSync, realpathSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, relative, resolve } from 'node:path';
import { after, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { lock, writeState } from '../away/state.mjs';
import { logWake } from '../away/log.mjs';
import { sessionAct } from '../creator/session.mjs';
import { openCreatorTrace } from '../creator/trace.mjs';
import { setListening } from '../daemon/stream-lines.mjs';
import { rememberIn, soulDirOf } from '../memory/memory.mjs';
import { addEntry } from '../schedule/schedule.mjs';
import { openTrace } from '../stats/trace.mjs';
import { makeHome, runtimeOf } from './home.mjs';

const CLIENT = resolve(dirname(fileURLToPath(import.meta.url)), '../..');
const PAGE = readFileSync(join(CLIENT, '../docs/home-layout.md'), 'utf8');
const section = (heading) => PAGE.split(/^## /m).find((s) => s.startsWith(heading)) ?? '';

// The rows of the page's two home tables: `path` → a pattern (`<name>` is one part of a name, `**` anything below).
const ROWS = ['In the home', "In a Soul's folder"].flatMap((h) => [...section(h).matchAll(/^\| `([^`]+)` \|(.*)\|$/gm)]
  .map((m) => ({ path: m[1], cells: m[2].split(' | ').map((c) => c.trim()) })));
const patternOf = (path) => new RegExp(`^${path.split('/').map((part) => (part === '**' ? '\u0000' : part
  .replace(/[.+?^${}()|[\]\\]/g, '\\$&').replace(/<[^>]+>/g, '[^/]+'))).join('/')
  .replace(/^\u0000\//, '(?:.*/)?').replace(/\/\u0000$/, '/.+')}$`);
const PATTERNS = ROWS.map((r) => patternOf(r.path));
const listed = (rel) => PATTERNS.some((p) => p.test(rel));
// A folder is listed when some row's path goes through it.
const listedFolder = (rel) => ROWS.some(({ path }) => {
  const parts = path.split('/'), have = rel.split('/');
  for (let i = 0; i < have.length; i++) {
    if (parts[i] === '**') return true;
    if (i >= parts.length - 1 || !patternOf(parts[i]).test(have[i])) return false;
  }
  return true;
});

// Every module of the client that writes to disk: a write call of node:fs (or its promises) in its code.
const WRITES = /(?<![.\w])(?:writeFileSync|appendFileSync|mkdirSync|renameSync|copyFileSync|cpSync|createWriteStream|writeFile|appendFile|mkdir|rename)\s*\(|(?<![.\w])openSync\([^)]*['"][wa]/;
const codeOf = (text) => text.split('\n').filter((l) => !/^\s*(\/\/|\*|\/\*)/.test(l)).map((l) => l.replace(/\s\/\/ .*$/, '')).join('\n');
const modules = (dir) => readdirSync(dir, { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? modules(join(dir, e.name))
  : e.name.endsWith('.mjs') && !e.name.endsWith('.test.mjs') ? [join(dir, e.name)] : []));
const nameOf = (file) => relative(join(CLIENT, file.startsWith(join(CLIENT, 'src')) ? 'src' : ''), file).split('\\').join('/');
const writers = [...modules(join(CLIENT, 'src')), join(CLIENT, 'served/loader.mjs')]
  .filter((f) => WRITES.test(codeOf(readFileSync(f, 'utf8')))).map((f) => ({ file: f, name: nameOf(f) }));
const [homeWriters, otherWriters] = section('Writers').split('Modules that write but not to a home')
  .map((part) => new Set([...part.matchAll(/`([\w/-]+\.mjs)`/g)].map((m) => m[1])));

test('every module of the client that writes to disk is on the page, and nothing else is', () => {
  const found = new Set(writers.map((w) => w.name));
  assert.deepEqual([...found].filter((n) => !homeWriters.has(n) && !otherWriters.has(n)), [], 'modules that write and are not in the page\'s Writers');
  assert.deepEqual([...homeWriters, ...otherWriters].filter((n) => !found.has(n)), [], 'modules the page names as writers that write nothing');
});

test('every file name a home\'s writer uses is named on the page', () => {
  const missing = [];
  for (const { file, name } of writers.filter((w) => homeWriters.has(w.name))) {
    const code = codeOf(readFileSync(file, 'utf8'));
    const names = new Set([...code.matchAll(/(['"])([.\w@-]+\.(?:json|jsonl|md|log|lock|sock|sh|cmd|plist|timer|service|xml|kinds|diff|wasm|js|mjs|jpg))\1/g)].map((m) => m[2]));
    // Each part of a path made by `join(...)` that is written out whole.
    for (const m of code.matchAll(/(?<![.\w])join\(([^()]*(?:\([^()]*\)[^()]*)*)\)/g)) {
      for (const arg of m[1].split(',')) if (/^\s*'[.\w@-]+'\s*$/.test(arg)) names.add(arg.trim().slice(1, -1));
    }
    for (const n of names) if (!PAGE.includes(n)) missing.push(`${name}: ${n}`);
  }
  assert.deepEqual(missing, [], 'file names in a writer\'s code that the page does not name');
});

test('every row of the page says what it holds, who writes it, whose it is and what an upgrade may do', () => {
  assert.ok(ROWS.length > 50, `the page's tables were read (${ROWS.length} rows)`);
  for (const { path, cells } of ROWS) {
    assert.equal(cells.length, 5, `${path}: holds, written by, whose, upgrade, format`);
    assert.ok(['owner', 'client'].includes(cells[2]), `${path}: whose is owner or client, not "${cells[2]}"`);
    assert.ok(cells.every(Boolean), `${path}: no empty cell`);
  }
});

// Real path: memory refuses a folder reached through a symlink, as a system's temporary folder can be.
const dir = realpathSync(mkdtempSync(join(tmpdir(), 'souls-6074-')));
after(() => rmSync(dir, { recursive: true, force: true }));

test('a home the client has worked in holds only files the page lists', async () => {
  const home = join(dir, '.souls'), soul = 's_0123456789abcdef0123456789abcdef-0', world = 'test-world';
  makeHome(home);
  // As pairing leaves a home (pair/pair.mjs): the world, the Soul's name, its token (a test value).
  writeFileSync(join(home, 'config.json'), JSON.stringify({ worlds: { [world]: { url: 'https://world.test/', gateway: 'wss://world.test/v2/ws' } }, souls: { [soul]: { id: soul, world, name: 'Ada' } } }));
  writeFileSync(join(home, 'credentials.json'), JSON.stringify({ souls: { [soul]: { [world]: { token: `soul-${'0'.repeat(32)}-0.${'0'.repeat(64)}` } } } }), { mode: 0o600 });
  const rt = runtimeOf(home, soul);
  openTrace(rt.dir).write({ kind: 'act', verb: 'sit' });
  openCreatorTrace(rt.dir).add({ verb: 'place', ok: true });
  setListening(soulDirOf(home, soul), 'yes');
  rememberIn(home, soul, ['--self', 'I like the bench by the pier']);
  addEntry(join(soulDirOf(home, soul), 'memory', 'schedule.md'), { when: 'in 5m', does: 'wake look at the pier' }, Date.now());
  writeState(home, { mode: 'off' });
  logWake(home, { wakeId: 'w1', happenedAt: Date.now() }, 'woke', { soul });
  const release = lock(home);
  assert.ok(release, 'the away lock was taken');
  sessionAct(home, { act: 'start', name: 'frame', steps: ['posts', 'beams'] });

  const files = [], folders = [];
  const walk = (at) => { for (const e of readdirSync(at, { withFileTypes: true })) {
    const rel = relative(home, join(at, e.name)).split('\\').join('/');
    if (e.isDirectory()) { folders.push(rel); walk(join(at, e.name)); } else files.push(rel);
  } };
  walk(home);
  release();
  assert.ok(files.length >= 15, `the client wrote files to check (${files.length})`);
  assert.deepEqual(files.filter((f) => !listed(f)), [], 'files in the home that no row of the page lists');
  assert.deepEqual(folders.filter((f) => !listedFolder(f)), [], 'folders in the home that no row of the page goes through');
  // The check is not vacuous: a name the page does not list is caught.
  assert.equal(listed('souls/s_x-0/memory/notes.txt'), false);
  assert.equal(listed('unlisted.json'), false);
});
