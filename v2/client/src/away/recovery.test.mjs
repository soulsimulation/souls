import { test } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, writeFileSync, readFileSync, rmSync, existsSync } from 'node:fs';
import { delimiter, dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { turnPath } from './runner.mjs';
import { spawn } from 'node:child_process';
import { dispatch, setMode } from './dispatcher.mjs';
import { awayCommand } from './away.mjs';
import { area, lock, readState } from './state.mjs';
const root = fileURLToPath(new URL('../../../../.local/5749/', import.meta.url)); mkdirSync(root, { recursive: true });
const pause = (ms) => new Promise((r) => setTimeout(r, ms));
function home(t) { const h = mkdtempSync(join(root, 'recovery-')); t.after(() => rmSync(h, { recursive: true, force: true })); return h; }
test('an orphan child keeps owner exclusion across different Souls after dispatcher crash', async (t) => {
  const h = home(t), child = spawn(process.execPath, ['-e', 'setInterval(()=>{},1000)'], { detached: true, stdio: 'ignore' });
  t.after(() => { try { process.kill(-child.pid, 'SIGKILL'); } catch {} });
  mkdirSync(join(area(h), 'turn.lock'), { recursive: true });
  writeFileSync(join(area(h), 'turn.lock/owner.json'), JSON.stringify({ pid: 2147483647 }));
  writeFileSync(join(area(h), 'child.json'), JSON.stringify({ pid: child.pid, turnId: 'old', generation: 'old' }));
  const second = lock(h); second?.(); assert.equal(second, null);
  const opts = { home: h, souls: ['s_other'], ask: async () => ({ ok: true }) }; await setMode(opts, true);
  assert.equal((await dispatch({ ...opts, run: () => assert.fail('a different Soul cannot bypass the owner lock') })).reason, 'turn-running');
});
test('away off cannot complete ahead of an in-flight installation then leave a job behind', async (t) => {
  const h = home(t); let entered, resume;
  const ready = new Promise((r) => { entered = r; }), held = new Promise((r) => { resume = r; }); let installed = false;
  const options = { home: h, souls: [], script: 'stand-in', env: {}, resolveHarness: () => process.execPath,
    install: async () => { entered(); await held; installed = true; return { platform: 'darwin' }; }, remove: async () => { installed = false; return { removed: true }; } };
  const on = awayCommand(['on', '--harness', 'codex'], options); await ready;
  let offReturned = false; const off = awayCommand(['off'], options).then((v) => { offReturned = true; return v; });
  await pause(30); const premature = offReturned; resume(); await on; const result = await off;
  assert.equal(premature, false); assert.equal(result.ok, true); assert.equal(installed, false); assert.equal(readState(h).enabled, false);
});
test('off stops the whole orphan group when its leader exits before a descendant', async (t) => {
  const h = home(t), marker = join(h, 'descendant');
  const source = `const {spawn}=require('node:child_process'); const{writeFileSync}=require('node:fs');const c=spawn(process.execPath,['-e','process.on("SIGTERM",()=>{});setInterval(()=>{},1000)'],{stdio:'ignore'});writeFileSync(${JSON.stringify(marker)},String(c.pid));setInterval(()=>{},1000);`;
  const parent = spawn(process.execPath, ['-e', source], { detached: true, stdio: 'ignore' });
  t.after(() => { try { process.kill(-parent.pid, 'SIGKILL'); } catch {} });
  const until = Date.now() + 2000; while (!existsSync(marker)) { assert.ok(Date.now() < until); await pause(5); }
  await pause(50); const descendant = Number(readFileSync(marker, 'utf8'));
  mkdirSync(join(area(h), 'turn.lock'), { recursive: true });
  writeFileSync(join(area(h), 'turn.lock/owner.json'), JSON.stringify({ pid: 2147483647 }));
  writeFileSync(join(area(h), 'child.json'), JSON.stringify({ pid: parent.pid, turnId: 'orphan', generation: 'old' }));
  const off = await awayCommand(['off'], { home: h, souls: [], remove: async () => ({ removed: true }), waitMs: 100 });
  let alive = true; try { process.kill(descendant, 0); } catch { alive = false; }
  assert.equal(off.ok, true); assert.equal(alive, false); assert.equal(existsSync(join(area(h), 'child.json')), false);
});
test('Windows orphan cleanup enumerates descendants and taskkills each live branch with tree flag', async (t) => {
  const { stopOwnedChild } = await import('./process.mjs'); const h = home(t);
  mkdirSync(area(h), { recursive: true }); writeFileSync(join(area(h), 'child.json'), JSON.stringify({ pid: 400, turnId: 'windows-orphan' }));
  const live = new Set([401, 402]), commands = [];
  const exec = (file, args) => {
    commands.push({ file, args });
    if (file === 'powershell.exe') return JSON.stringify([{ ProcessId: 401, ParentProcessId: 400 }, { ProcessId: 402, ParentProcessId: 401 }]);
    assert.equal(file, 'taskkill.exe'); assert.ok(args.includes('/T')); assert.ok(args.includes('/F')); live.delete(Number(args[1])); return '';
  };
  const kill = (pid) => { if (!live.has(pid)) throw Object.assign(new Error('gone'), { code: 'ESRCH' }); };
  assert.equal(await stopOwnedChild(h, { platform: 'win32', exec, kill, waitMs: 0 }), true);
  assert.equal(live.size, 0); assert.equal(commands.filter((c) => c.file === 'taskkill.exe').length, 2);
  assert.equal(existsSync(join(area(h), 'child.json')), false);
});
test('off cannot report success while a process group remains after cleanup', async (t) => {
  const h = home(t); mkdirSync(area(h), { recursive: true });
  writeFileSync(join(area(h), 'child.json'), JSON.stringify({ pid: 400001, turnId: 'stubborn' }));
  const result = await awayCommand(['off'], { home: h, souls: [], platform: 'linux', kill: () => {}, waitMs: 0, remove: async () => ({ removed: true }) });
  assert.equal(result.ok, false); assert.equal(result.code, 'away-turn-stopping');
});
test('off leaves no saved agent PATH, harness or command behind', async (t) => {
  const h = home(t), options = { home: h, souls: [], env: { PATH: '/usr/bin' }, script: 'stand-in', resolveHarness: () => process.execPath,
    install: async () => ({ platform: 'darwin' }), remove: async () => ({ removed: true }) };
  await awayCommand(['on', '--harness', 'codex'], options);
  assert.equal(readState(h).path, '/usr/bin');
  assert.equal((await awayCommand(['off'], options)).ok, true);
  const state = readState(h);
  for (const key of ['path', 'harness', 'command']) assert.equal(key in state, false, key);
  // The state that enables away already names the agent to launch; a failed install leaves none of it behind.
  let enabledWithout = false;
  const failing = { ...options, ask: async (_, req) => { if (req.do === 'mode' && req.enabled && !readState(h).command) enabledWithout = true; return { ok: true }; },
    install: async () => { throw new Error('scheduler refused'); } };
  await assert.rejects(awayCommand(['on', '--harness', 'codex'], { ...failing, souls: ['s_a'] }), /scheduler refused/);
  assert.equal(enabledWithout, false);
  const after = readState(h); assert.equal(after.enabled, false);
  for (const key of ['path', 'harness', 'command']) assert.equal(key in after, false, key);
});
test('the turn PATH keeps only absolute entries', () => {
  const parts = turnPath(['.', 'bin', '/usr/bin', ''].join(delimiter)).split(delimiter);
  assert.deepEqual(parts, [dirname(process.execPath), '/usr/bin']);
});
