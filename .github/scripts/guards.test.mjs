import { test } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { addedLines, checkLedger, checkPaths, checkScrub, groupKills, ledgerEntries, readAllowlist, scrubLine } from './guards.mjs';

test('path guard flags databases, state files, env files and unlisted media', () => {
  const allow = readAllowlist('# comment\napps/web/pwa/icon-192.png\n');
  const files = ['a/world.sqlite', 'b/x.db-wal', 'c/.eden-agent.json', '.eden-god.json', '.env', 'apps/x/.env.local',
    '.env.example', 'apps/web/pwa/icon-192.png', 'worlds/mars/hall.glb', 'docs/a.md', 'tools/blob'];
  const problems = checkPaths(files, allow, f => f === 'tools/blob');
  const flagged = problems.map(p => p.split(':')[0]);
  assert.deepEqual(flagged, ['a/world.sqlite', 'b/x.db-wal', 'c/.eden-agent.json', '.eden-god.json', '.env', 'apps/x/.env.local',
    'worlds/mars/hall.glb', 'tools/blob']);
});

test('scrub guard flags private values', () => {
  const home = ['', 'Users', 'alice', 'x'].join('/');
  assert.deepEqual(scrubLine(`open ${home}`), ['home path']);
  assert.deepEqual(scrubLine('see ~/Eden/' + 'team/notes.md'), ['private workspace path']);
  assert.deepEqual(scrubLine('see ~/' + 'workspace/project'), ['private workspace path']);
  assert.deepEqual(scrubLine('host 93.184.215.14 here'), ['public IP address']);
  assert.deepEqual(scrubLine('box.tail1234.ts' + '.net'), ['private host name']);
  assert.deepEqual(scrubLine('ssh root' + '@prodbox'), ['ssh target']);
  assert.deepEqual(scrubLine('mail alice' + '@mail.com'), ['email address']);
});

test('scrub guard passes neutral and documentation values', () => {
  for (const line of [
    'listen on 127.0.0.1:4000 or 0.0.0.0', 'docs use 192.0.2.10 and 10.0.0.2', 'version 1.2.3', 'node@22.20.0',
    'import x from "@souls/web"', 'Co-Authored-By: Claude <noreply' + '@anthropic.com>', 'by someone' + '@users.noreply.github.com',
    'path /Users/you/project', 'git' + '@github.com:owner/repo.git', 'v1.2.3.4', 'resolver 8.8.8.8', 'key 7.2.3.0', 'fixture 93.184.215.14 # scrub-guard: allow',
    'unit sim-worlds' + '@production.service', 'https://user:pw' + '@host.example', '/home/sim/sim.env', 'rot=R' + '@np.array(row)', 'c=world' + '@f.center;', 'root' + '@unreachable.invalid',
  ]) assert.deepEqual(scrubLine(line), [], line);
});

test('scrub guard allows the product folder ~/souls and nothing near it', () => {
  for (const line of [
    'node ~/.souls/soul.mjs pair <world> --name X',
    'curl -fsS --create-dirs -o ~/.souls/soul.mjs <world>/soul.mjs',
    'the one home, ~/.souls/',
    'cd $HOME/souls && ls ${HOME}/souls/ %USERPROFILE%\\souls\\soul.mjs',
  ]) assert.deepEqual(scrubLine(line), [], line);
  for (const line of ['~/souls-work/x', '~/soulsX/y', '$HOME/work/souls/z', '~/Souls/x', '~/souls.bak/x'])
    assert.deepEqual(scrubLine(line), ['private workspace path'], line);
});

test('added lines carry file and line numbers; guard files are skipped', () => {
  const diff = [
    'diff --git a/x.md b/x.md', '--- a/x.md', '+++ b/x.md', '@@ -1,0 +5,2 @@', '+ok line', '+ip 93.184.215.14',
    'diff --git a/.gitleaks.toml b/.gitleaks.toml', '--- a/.gitleaks.toml', '+++ b/.gitleaks.toml', '@@ -0,0 +1 @@', '+93.184.215.14',
  ].join('\n');
  const lines = addedLines(diff);
  assert.deepEqual(lines.map(l => `${l.file}:${l.line}`), ['x.md:5', 'x.md:6', '.gitleaks.toml:1']);
  assert.deepEqual(checkScrub(lines), ['x.md:6: public IP address']);
});

test('scrub guard: workspace paths and SSH targets beyond the service users, with placeholders allowed', () => {
  for (const line of ['cd ~/' + 'Projects/app', 'see $HOME/' + 'code/app', 'ssh -p 2222 someuser' + '@some-host', 'x someuser' + '@192.168.' + '7.8'])
    assert.ok(scrubLine(line).length, line);
  for (const line of ['cache ~/.cache/sim-assets', 'set $HOME/.config/tool', 'clone into ~/<project>', 'a bare ~/ prefix',
    'ssh user' + '@host', 'ssh -T git' + '@github.com', 'pnpm add foo' + '@latest', 'ssh deploy' + '@<host>'])
    assert.deepEqual(scrubLine(line), [], line);
});

const entry = (family, n, hex, id = n === 1 ? family : `${family}-${n}`) => ` {id:'${id}',family:'${family}',n:${n},asset:'body_${hex.repeat(64)}'},`;
const ledger = (...lines) => `export type CoreRevision={readonly id:string};\nexport const CORE_REVISIONS:readonly CoreRevision[]=Object.freeze([\n${lines.join('\n')}\n].map(r=>Object.freeze(r)));\n`;
const pip = entry('pip', 1, 'a'), ghost = entry('ghost', 1, 'b'), base = ledger(pip, ghost);

test('ledger guard reads the real ledger', () => {
  const entries = ledgerEntries(readFileSync(new URL('../../tools/body-authoring/admit/core-revisions.ts', import.meta.url), 'utf8'));
  assert.ok(entries.length >= 4);
  assert.deepEqual(Object.keys(entries[0]), ['id', 'family', 'n', 'asset']);
  assert.equal(entries[0].id, 'pip');
});

// Text only: nothing here is run (#8748).
const GROUP_KILLS = [
  'let _ = Command::new("kill")\n    .args(["-9", &format!("-{}", self.child.id())])\n    .status();',
  'let _ = Command::new("/bin/kill")\n    .args(["-KILL", &format!("-{}", self.child.id())])',
  'Command::new("kill")\n    .args([\n        "-9",\n        &format!("-{pid}"),\n    ])',
  'Command::new("kill").arg("-9").arg(format!("-{pid}"))',
  'Command::new("kill").args(["-s", "KILL", &format!("-{pid}")])',
  "execFileSync('kill', ['-9', `-${pid}`])", "spawnSync('/bin/kill', ['-TERM', '-' + pid])", "execFileSync('kill', ['-9', String(-pid)])",
  'subprocess.run(["kill", "-9", f"-{pid}"])',
  'kill -9 -$pid', 'kill -TERM "-$pgid" 2>/dev/null', 'kill -s KILL -"$pid"', '/bin/kill -KILL -${pid}', 'kill -0 -199991', 'kill -$SIG -$(cat pid)',
];
test('scrub guard: a group is never ended through `kill` without `--` (#8748)', () => {
  for (const text of GROUP_KILLS) {
    const lines = text.split('\n').map((t, i) => ({ file: 'v2/crates/x/tests/a.rs', line: 40 + i, text: t }));
    const got = checkScrub(lines);
    assert.equal(got.length, 1, text);
    assert.match(got[0], /^v2\/crates\/x\/tests\/a\.rs:40: group kill without `--`/, text);
  }
  for (const text of [
    'kill -9 -- -$pid', 'kill -TERM -- "-$pgid" 2>/dev/null', 'kill -- -$pid', 'kill -9 "$pid"', 'kill -0 "$pid" 2>/dev/null || die', 'kill -$SIG $pid',
    'systemctl kill -s KILL souls.service', 'systemctl kill --kill-whom=main -s KILL a.service', 'pkill -KILL -f -- "--home /dev/shm/x-$pgid-"',
    'Command::new("kill").args(["-STOP", &pid]).status();', 'Command::new("/bin/kill")\n    .args(["-TERM", &self.child.id().to_string()])',
    'Command::new("kill").args(["-9", "--", &format!("-{pid}")])', "process.kill(-child.pid, 'SIGKILL')", "execFileSync('kill', ['-9', '--', `-${pid}`])",
  ]) assert.deepEqual(groupKills(text), [], text);
});

test('no tracked source ends a group through `kill` without `--` (#8748)', () => {
  const root = fileURLToPath(new URL('../../', import.meta.url));
  const files = execFileSync('git', ['ls-files', '-z', '--', 'v2', 'tools', '.github', '.claude'], { cwd: root, encoding: 'utf8', maxBuffer: 1 << 28 })
    .split('\0').filter(f => /\.(rs|[cm]?[jt]s|tsx|sh|py|ya?ml|service|md)$/.test(f) && !f.startsWith('.github/scripts/guards.'));
  assert.ok(files.includes('v2/crates/worldd/tests/host_faults.rs') && files.length > 1000, `${files.length} files read`);
  assert.deepEqual(files.flatMap(f => groupKills(readFileSync(root + f, 'utf8')).map(n => `${f}:${n}`)), []);
});

test('ledger guard passes an unchanged ledger, an append, and a file the base does not have', () => {
  assert.deepEqual(checkLedger(base, base), []);
  assert.deepEqual(checkLedger(base, ledger(pip, ghost, entry('pip', 2, 'c'))), []);
  assert.deepEqual(checkLedger(null, base), []);
});

test('ledger guard fails a changed, removed or reordered released entry (#845)', () => {
  const cases = {
    asset: ledger(entry('pip', 1, 'c'), ghost),
    id: ledger(entry('pip', 1, 'a', 'pip-x'), ghost),
    family: ledger(entry('pop', 1, 'a', 'pip'), ghost),
    number: ledger(entry('pip', 2, 'a', 'pip'), ghost),
    removed: ledger(pip),
    'removed first': ledger(ghost),
    reordered: ledger(ghost, pip),
    'inserted before': ledger(entry('new', 1, 'c'), pip, ghost),
  };
  for (const [what, head] of Object.entries(cases)) assert.ok(checkLedger(base, head).length, what);
});

test('ledger guard fails closed: comments, deletion and an unreadable shape never pass', () => {
  assert.ok(checkLedger(base, ledger(pip, `//${ghost}`)).length, 'commented out');
  assert.ok(checkLedger(base, ledger(pip, `/*${ghost}*/`)).length, 'block comment');
  assert.ok(checkLedger(base, null).length, 'file deleted');
  assert.ok(checkLedger(base, ledger(pip, ghost.replace("n:1", "n:1,note:'x'"))).length, 'an entry it cannot read');
  assert.ok(checkLedger('export const CORE_REVISIONS=load();', base).length, 'nothing readable at the base');
});
