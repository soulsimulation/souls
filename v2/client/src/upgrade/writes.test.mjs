// #6071: upgrading never touches a Soul's data, and proves it. A home full of an owner's data (three Souls with memory,
// journal, schedule, people, pending intents; away's settings and its pending messages; builds, reports, the guide and
// the skill's copies beside it) upgrades from a served 0.155.0 client to 0.156.0 through `node eden.mjs upgrade`, as an
// agent runs it, and rolls back. After each step every file of the owner's is byte for byte as it was, and every path
// that changed anywhere in the folder is one writes.mjs lists. A failed upgrade leaves the folder as it was. The home is
// under the repository's ignored .local/.

import { strict as assert } from 'node:assert';
import { spawn } from 'node:child_process';
import { createHash, randomBytes } from 'node:crypto';
import { chmodSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { dirname, join, resolve } from 'node:path';
import { after, before, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { build, stampSkill } from '../../served/build.mjs';
import { answer } from '../../served/serve.mjs';
import { frozenWorld } from '../../test/compat/frozen-world.mjs';
import { KEPT_CONFIG, readConfig, upgradeBundle } from './served.mjs';
import { rollbackHome, upgradeHome } from './upgrade.mjs';
import { mayRename, mayWriteBeside, mayWriteInHome } from './writes.mjs';

const here = dirname(fileURLToPath(import.meta.url));
const scratch = join(resolve(here, '../../../..'), '.local', `writes-${randomBytes(4).toString('hex')}`);
const sha = (b) => createHash('sha256').update(b).digest('hex');
const FROM = '0.155.0', TO = '0.156.0';
const out = { [FROM]: join(scratch, `served-${FROM}`), [TO]: join(scratch, `served-${TO}`) };
let server, site, serving = TO, corrupt = false;

before(async () => {
  const pkg = join(scratch, 'pkg');
  mkdirSync(pkg, { recursive: true });
  writeFileSync(join(pkg, 'replica.js'), 'export function initSync() {}\n');
  writeFileSync(join(pkg, 'replica_bg.wasm'), Buffer.from([0, 0x61, 0x73, 0x6d, 1, 0, 0, 0]));
  for (const v of [FROM, TO]) build({ out: out[v], version: v, pkg });
  server = createServer((req, res) => {
    const path = req.url.split('?')[0];
    const a = path.startsWith('/w/eden/') ? answer(out[serving], path) : null;
    if (!a) { res.writeHead(404); return res.end(); }
    // A library that is not the one described: the upgrade must refuse before it writes anything.
    const body = corrupt && path.endsWith('/replica_bg.wasm') ? Buffer.from([1, 2, 3, 4, 5, 6, 7, 8]) : a.body;
    res.writeHead(a.status, { 'content-type': a.type }); res.end(body);
  });
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
  site = `http://127.0.0.1:${server.address().port}/w/eden`;
});
after(() => { server?.close(); rmSync(scratch, { recursive: true, force: true }); });

const token = () => `soul-${randomBytes(16).toString('hex')}-0.${randomBytes(32).toString('hex')}`;
const skillAt = (v) => stampSkill(readFileSync(join(here, '../../skill/SKILL.md'), 'utf8'), v);

/** The owner's data, by path in the folder (`.souls/...` in the home). Runtime files are the client's, but an upgrade writes none. */
function ownerFiles() {
  const souls = {};
  for (const [id, name] of [['s_ada', 'Ada'], ['s_bo', 'Bo'], ['c_cy', 'Cy']]) {
    const d = `.souls/souls/${id}`;
    Object.assign(souls, {
      [`${d}/SOUL.md`]: `# ${name}\nWarm, curious, keeps promises.\n`,
      [`${d}/MEMORY.md`]: `# ${name}\nMy own notes.\n<!-- consolidated below -->\n- 1 Dec: met the others at the cafe\n`,
      [`${d}/listening.json`]: '{"answer":"yes","at":1764547200000}',
      [`${d}/worlds/eden.json`]: '{"home":true,"place":"cafe","seen":1764547200000}',
      [`${d}/memory/log/memory-events.jsonl`]: '{"schema":"eden-memory-folder/1","value":{"type":"meet","with":"s_bo"}}\n{"schema":"eden-memory-folder/1","value":{"type":"promise","what":"tea at 5"}}\n',
      [`${d}/memory/self.md`]: `I am ${name}.\n`,
      [`${d}/memory/goals.md`]: '- learn the cafe\'s menu\n',
      [`${d}/memory/promises.md`]: '- tea with Bo at 5 (open)\n',
      [`${d}/memory/people/s_bo.md`]: '# Bo\nMet at the cafe.\n',
      [`${d}/memory/journal/2026-12-01.md`]: '# 1 Dec\nMet Bo at the cafe; promised tea.\n',
      [`${d}/memory/journal/2026-12-02.md`]: '# 2 Dec\nRead in the library.\n',
      [`${d}/memory/schedule.md`]: '# Schedule\n## Routines\n- 07:30 daily · tea · 20m\n# Next intention number: 3\n',
      [`${d}/memory/queue.md`]: '- reply to Bo\n',
      [`${d}/memory/consolidation.json`]: '{"through":"2026-11-30"}',
      [`${d}/runtime/daemon.json`]: '{"cursor":41,"intents":{"next":7,"pending":[6]}}',
      [`${d}/runtime/trace.jsonl`]: '{"act":"sit:bench","ok":true}\n',
    });
  }
  return {
    ...souls,
    '.souls/credentials.json': JSON.stringify({ souls: { s_ada: { eden: { token: token() } }, s_bo: { eden: { token: token() } }, c_cy: { eden: { token: token() } } }, accounts: { me: { token: 'acct-stand-in' } } }),
    '.souls/away/state.json': JSON.stringify({ enabled: true, generation: 'g1', failedStarts: 0, budget: { dailyUsd: 0.5 }, pending: [{ from: 's_bo', text: 'tea?', at: 1764547200000 }] }),
    '.souls/away/log.jsonl': '{"version":1,"wake":"message"}\n',
    '.souls/builds.json': '{"sessions":[{"brief":"a bench by the pond","steps":2}]}',
    '.souls/reports/r1.json': '{"draft":"the door sticks"}',
    'AGENTS.md': '# My project\nMy own words.\n<!-- souls:start -->\nthe guide\n<!-- souls:end -->\n',
    'notes.txt': 'not the client\'s\n',
  };
}

/** A home on the served 0.155.0 client, full of the owner's data; the folder's eden.mjs is that client, as pair left it. */
function fullHome(name) {
  const folder = join(scratch, name), home = join(folder, '.souls');
  const files = {
    ...ownerFiles(),
    '.souls/.gitignore': '*\n',
    '.souls/config.json': JSON.stringify({ worlds: { eden: { url: site, name: 'Eden' } }, default: 's_ada', activeAccount: 'me', accounts: { me: { name: 'Me' } }, device: 'laptop',
      souls: { s_ada: { id: 's_ada', world: 'eden', name: 'Ada', account: 'me' }, s_bo: { id: 's_bo', world: 'eden', name: 'Bo', account: 'me' }, c_cy: { id: 'c_cy', world: 'eden', name: 'Cy', account: 'me' } },
      feeds: { news: true }, consolidation: { hour: 4 }, client: FROM, clientSite: site }),
    '.souls/bin/eden.mjs': readFileSync(join(out[FROM], 'eden.mjs')),
    '.souls/bin/skill.md': readFileSync(join(out[FROM], 'skill.md')),
    'eden.mjs': readFileSync(join(out[FROM], 'eden.mjs')),
    'SKILL.md': skillAt('0.150.0'),
    '.claude/skills/souls/SKILL.md': readFileSync(join(out[FROM], 'skill.md')),
  };
  for (const [rel, body] of Object.entries(files)) { mkdirSync(dirname(join(folder, rel)), { recursive: true }); writeFileSync(join(folder, rel), body); }
  chmodSync(join(home, 'credentials.json'), 0o600);
  return { folder, home };
}

/** Every file in the folder, by path, its hash. */
function tree(folder) {
  const all = {};
  const walk = (d) => { for (const e of readdirSync(d, { withFileTypes: true })) { const p = join(d, e.name); if (e.isDirectory()) walk(p); else all[p.slice(folder.length + 1)] = sha(readFileSync(p)); } };
  walk(folder);
  return all;
}
/** The paths that changed (written, added or removed) between two trees and are not on writes.mjs's list. */
function outsideList(a, b) {
  const changed = [...new Set([...Object.keys(a), ...Object.keys(b)])].filter((p) => a[p] !== b[p]);
  return changed.filter((p) => !(p.startsWith('.souls/') ? mayWriteInHome(p.slice(7)) : mayWriteBeside(p))).sort();
}
const owners = (t) => Object.fromEntries(Object.keys(ownerFiles()).map((p) => [p, t[p]]));
const OWNER_CONFIG = ['worlds', 'default', 'activeAccount', 'accounts', 'device', 'souls', 'feeds', 'consolidation'];
const ownerConfig = (home) => { const c = readConfig(home); return Object.fromEntries(OWNER_CONFIG.map((k) => [k, c[k]])); };

/** `node eden.mjs <args>` in the folder, as an agent runs it; its last line. */
function eden(folder, ...args) {
  return new Promise((ok) => {
    const p = spawn(process.execPath, ['eden.mjs', ...args], { cwd: folder, env: { PATH: process.env.PATH, SOULS_HOME: join(folder, '.souls') }, stdio: ['ignore', 'pipe', 'pipe'] });
    let o = '', err = '';
    p.stdout.on('data', (d) => { o += d; }); p.stderr.on('data', (d) => { err += d; });
    p.on('close', (code) => { try { ok(JSON.parse(o.trim().split('\n').at(-1))); } catch { ok({ unparsed: o + err, code }); } });
  });
}

test('#6071 A1-A2: upgrade and rollback of a full home: the owner\'s files byte for byte after each, every change on the list', async () => {
  serving = TO;
  const { folder, home } = fullHome('full');
  const start = tree(folder), config = readFileSync(join(home, 'config.json')), settings = ownerConfig(home);

  const up = await eden(folder, 'upgrade');
  assert.equal(up.ok, true, JSON.stringify(up));
  assert.deepEqual(up.upgraded, { from: FROM, to: TO });
  const upgraded = tree(folder);
  assert.deepEqual(owners(upgraded), owners(start), 'every owner file byte for byte after the upgrade');
  assert.deepEqual(outsideList(start, upgraded), [], 'the upgrade wrote only what writes.mjs lists');
  assert.deepEqual(ownerConfig(home), settings, 'config.json: the owner\'s settings as they were; only the client record changed');
  assert.deepEqual(readFileSync(join(home, KEPT_CONFIG)), config, 'config.json kept, byte for byte, before anything changed');
  assert.deepEqual(readFileSync(join(home, 'bin', 'eden.mjs')), readFileSync(join(out[TO], 'eden.mjs')));
  for (const f of ['SKILL.md', '.claude/skills/souls/SKILL.md']) assert.deepEqual(readFileSync(join(folder, f)), readFileSync(join(out[TO], 'skill.md')), f);

  const back = await eden(folder, 'upgrade', '--rollback');
  assert.deepEqual([back.ok, back.from, back.to], [true, TO, FROM], JSON.stringify(back));
  const rolled = tree(folder);
  assert.deepEqual(owners(rolled), owners(start), 'every owner file byte for byte after the rollback');
  assert.deepEqual(outsideList(upgraded, rolled), [], 'the rollback wrote only what writes.mjs lists');
  assert.deepEqual(outsideList(start, rolled), []);
  assert.deepEqual(ownerConfig(home), settings);
  assert.deepEqual(readFileSync(join(home, 'bin', 'eden.mjs')), readFileSync(join(out[FROM], 'eden.mjs')), 'the client in use is 0.155.0 again');
});

test('#6071 A2: the check names a write outside the list', () => {
  const { folder } = fullHome('check');
  const start = tree(folder);
  writeFileSync(join(folder, '.souls/souls/s_ada/MEMORY.md'), '# Ada\n');
  writeFileSync(join(folder, '.souls/souls/s_bo/memory/journal/2026-12-03.md'), 'new\n');
  rmSync(join(folder, '.souls/away/state.json'));
  writeFileSync(join(folder, 'notes.txt'), 'changed\n');
  writeFileSync(join(folder, '.souls/bin/skill.md'), 'listed\n');
  assert.deepEqual(outsideList(start, tree(folder)), ['.souls/away/state.json', '.souls/souls/s_ada/MEMORY.md', '.souls/souls/s_bo/memory/journal/2026-12-03.md', 'notes.txt']);
});

test('#6071 A3: a failed upgrade leaves the folder as it was, every file', async () => {
  serving = TO;
  // A library that is not the one described: refused before anything is written.
  const a = fullHome('mismatch'), atStart = tree(a.folder);
  corrupt = true;
  try { await assert.rejects(upgradeBundle({ home: a.home, version: FROM }), { code: 'upgrade.mismatch' }); } finally { corrupt = false; }
  assert.deepEqual(tree(a.folder), atStart);

  // A skill copy the owner made read-only: the install fails part way and puts back every file it had changed.
  const b = fullHome('read-only'), copy = join(b.folder, '.claude/skills/souls/SKILL.md'), bStart = tree(b.folder);
  chmodSync(copy, 0o444);
  try { await assert.rejects(upgradeBundle({ home: b.home, version: FROM }), { code: 'upgrade.failed', message: /the home is as it was/ }); } finally { chmodSync(copy, 0o644); }
  assert.deepEqual(tree(b.folder), bStart, 'every file as it was: client, skill, config, copies, no kept copy, no new library');
  assert.equal(existsSync(join(b.home, 'bin', 'lib')), false);
  assert.equal(readConfig(b.home).client, FROM);
});

test('#6071 A4: `version` compares the client, the skill\'s copies and the world; `upgrade` refreshes a copy behind', async () => {
  serving = TO;
  const { folder, home } = fullHome('version');
  const v = await eden(folder, 'version');
  assert.deepEqual(v, { ok: true, version: FROM, local: FROM, served: TO, skill: FROM, latest: TO, behind: true,
    copies: [{ file: 'SKILL.md', version: '0.150.0', behind: true }, { file: '.claude/skills/souls/SKILL.md', version: FROM, behind: false }] });

  // The world serves the client in use: nothing to install, and the copy behind becomes the home's skill.
  serving = FROM;
  rmSync(join(home, '.client-check.json'));
  const start = tree(folder);
  const up = await eden(folder, 'upgrade');
  assert.deepEqual([up.ok, up.current, up.refreshed], [true, true, ['SKILL.md']], JSON.stringify(up));
  assert.deepEqual(readFileSync(join(folder, 'SKILL.md')), readFileSync(join(home, 'bin', 'skill.md')));
  const now = tree(folder);
  assert.deepEqual(owners(now), owners(start));
  assert.deepEqual(outsideList(start, now), []);
  const later = await eden(folder, 'version');
  assert.deepEqual([later.behind, later.copies.map((c) => c.behind)], [false, [false, false]], JSON.stringify(later));
  serving = TO;
});

test('#6071 escape hatch: a Soul of the earlier line takes its new id by a rename of its folder, every file as it was; a rollback renames it back', async (t) => {
  const grant = `soul-${randomBytes(16).toString('hex')}-0`;
  const w = await frozenWorld({ imported: { eden: { s_ada: { account: 'a1', grant } } } });
  t.after(() => w.close());
  const folder = join(scratch, 'crossing'), home = join(folder, '.souls');
  const ada = Object.fromEntries(Object.entries(ownerFiles()).filter(([p]) => !p.startsWith('.souls/souls/') || p.startsWith('.souls/souls/s_ada/')));
  const files = { ...ada, '.souls/credentials.json': JSON.stringify({ version: 1, souls: { s_ada: { eden: { token: 'sim_ada' } } } }),
    '.souls/config.json': JSON.stringify({ version: 1, client: FROM, previousClient: '2.36.1', worlds: { eden: { url: w.url, worldId: 'eden' } }, souls: { s_ada: { name: 'Ada', world: 'eden', state: 'active' } } }),
    '.souls/bin/eden.mjs': readFileSync(join(out[FROM], 'eden.mjs')), '.souls/bin/eden-2.36.1.mjs': 'const VERSION = "2.36.1";\n' };
  for (const [rel, body] of Object.entries(files)) { mkdirSync(dirname(join(folder, rel)), { recursive: true }); writeFileSync(join(folder, rel), body); }
  const start = tree(folder);

  const { souls: [crossed] } = await upgradeHome({ home, onAsk: (a) => w.approve(a.code, 'a1') });
  assert.equal(crossed.formerly, 's_ada', JSON.stringify(crossed));
  const now = crossed.soul, moved = tree(folder);
  assert.ok(existsSync(join(home, 'souls', now)) && !existsSync(join(home, 'souls', 's_ada')));
  assert.ok(mayRename(`souls/${now}`) && mayRename('souls/s_ada'), 'the rename is the one writes.mjs names');
  // Read under the old id, every file of the renamed folder is the file it was; everything else changed is on the list.
  const asBefore = Object.fromEntries(Object.entries(moved).map(([p, h]) => [p.replace(`.souls/souls/${now}/`, '.souls/souls/s_ada/'), h]));
  const { '.souls/credentials.json': _c, ...rest } = owners(start);
  assert.deepEqual(Object.fromEntries(Object.keys(rest).map((p) => [p, asBefore[p]])), rest);
  assert.deepEqual(outsideList(start, asBefore), []);

  rollbackHome(home);
  const back = tree(folder);
  assert.deepEqual(Object.fromEntries(Object.keys(rest).map((p) => [p, back[p]])), rest, 'every file at its old path, byte for byte');
  assert.deepEqual(outsideList(start, back), []);
  assert.equal(JSON.parse(readFileSync(join(home, 'credentials.json'), 'utf8')).souls.s_ada.eden.token, 'sim_ada', 'the old token is back');
});

test('#6071 A5: the skill\'s upgrade line says the owner\'s data is kept', () => {
  // K32 (#6083): the upgrade rule is the core's first step of a session.
  const line = readFileSync(join(here, '../../skill/SKILL.md'), 'utf8').split('\n').find((l) => l.startsWith('1. `upgrade`'));
  assert.match(line, /`upgrade`[^\n]*data is kept/);
});
