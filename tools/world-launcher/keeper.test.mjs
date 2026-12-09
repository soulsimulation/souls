// node --test tools/world-launcher/keeper.test.mjs
// The keeper (keeper.mjs) and launcher handover, on ports KEEPER_TEST_PORT (default 6017) to +2, and +3 to +5 for the socket-activation test.
// Throwaway "releases" in a temp dir hold this launcher's own files, so the real keeper forks the real launcher. Nothing
// outside the temp dir is read or written. #6563: the launcher has no world program of its own, so no world runs here;
// what the keeper did with world processes (their take-over, a canary that cannot boot) went with the old engine.
import { test, before, after } from 'node:test';
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { cpSync, mkdirSync, mkdtempSync, readFileSync, renameSync, symlinkSync, writeFileSync, unlinkSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { testPort } from '../lib/test-port.ts';

const here = dirname(fileURLToPath(import.meta.url));
const PORT = Number(process.env.KEEPER_TEST_PORT ?? await testPort(6)), RANGE = `${PORT + 1}-${PORT + 2}`;   // a lane may move it into its own range
const dir = mkdtempSync(join(tmpdir(), 'keeper-test-'));
const data = join(dir, 'data'), link = join(dir, 'current');
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
function release(name, { brokenLauncher = false } = {}) {
  const r = join(dir, name);
  mkdirSync(join(r, 'worlds/templates'), { recursive: true });
  mkdirSync(join(r, 'apps/web/dist'), { recursive: true }); writeFileSync(join(r, 'apps/web/dist/index.html'), `<!doctype html><title>${name}</title>`);
  cpSync(here, join(r, 'tools/world-launcher'), { recursive: true, filter: (f) => !f.includes('/deploy/') && !f.endsWith('.test.mjs') });
  // the launcher's own helpers (`../lib/is-main.mjs`)
  cpSync(join(here, '../lib'), join(r, 'tools/lib'), { recursive: true, filter: (f) => !f.endsWith('.test.mjs') });
  if (brokenLauncher) writeFileSync(join(r, 'tools/world-launcher/launcher.mjs'), 'process.exit(3);\n');
  writeFileSync(join(r, 'BUILD'), `we-${name}`);
  return r;
}
const point = (target) => { try { unlinkSync(`${link}.next`); } catch { /* none */ } symlinkSync(target, `${link}.next`); renameSync(`${link}.next`, link); };
const api = (p, o) => fetch(`http://127.0.0.1:${PORT}/worlds${p}`, o);
const status = () => JSON.parse(readFileSync(join(data, 'keeper.json'), 'utf8'));
async function handover(target) {
  const before = status().handover?.startedAt ?? null;
  point(target); keeper.kill('SIGHUP');
  for (let i = 0; i < 300; i++) { const h = status().handover; if (h && h.startedAt !== before && (h.state === 'done' || h.state === 'failed' || h.state === 'rolled-back')) return h; await sleep(50); }
  throw new Error('handover did not finish');
}
/** GETs every 20 ms while `during` runs: any refused connection or 5xx is what a visitor would see as an error page. */
async function watch(during) {
  let stop = false; const bad = [], slow = [];
  const loop = (async () => { while (!stop) { const t0 = performance.now(); try { const r = await api('/__sim/healthz'); await r.arrayBuffer(); if (r.status >= 500) bad.push(r.status); } catch (e) { bad.push(e.cause?.code ?? e.message); } slow.push(performance.now() - t0); await sleep(20); } })();
  const out = await during(); stop = true; await loop;
  return { out, bad, slowest: Math.max(0, ...slow) };
}
let keeper, A, B;
before(async () => {
  A = release('a'); B = release('b');
  point(A);
  keeper = spawn(process.execPath, [join(A, 'tools/world-launcher/keeper.mjs'), '--link', link, '--port', String(PORT), '--range', RANGE, '--data', data, '--base', '/worlds', '--eager', '0'], { stdio: ['ignore', 'pipe', 'pipe'] });
  let logs = ''; keeper.stdout.on('data', (d) => { logs += d; }); keeper.stderr.on('data', (d) => { logs += d; }); keeper.logs = () => logs;
  for (let i = 0; i < 100; i++) { try { if ((await api('/__sim/healthz')).ok) break; } catch { /* starting */ } await sleep(100); }
});
after(async () => { if (keeper && keeper.exitCode === null) { keeper.kill('SIGTERM'); await new Promise((r) => keeper.once('exit', r)); } });

test('the keeper serves the launcher of the linked release', async () => {
  const h = await (await api('/__sim/healthz')).json();
  assert.equal(h.build, 'we-a');
  const s = status(); assert.equal(s.keeper.pid, keeper.pid); assert.match(s.keeper.sha, /^[0-9a-f]{64}$/); assert.equal(s.active.build, 'we-a');
});
test('reload hands over to the new release with no refused connection and no 5xx', async () => {
  // the 0.130 switch (install.sh unload-still): the new generation reads <data>/launcher-settings.json at its start, so the
  // reload turns unloading on with no restart; the first launcher, started without the file, said the default. (The file
  // is removed after: later tests' new generations start from the default again.)
  writeFileSync(join(data, 'launcher-settings.json'), '{"unloadStill":1}\n');
  const { out: h, bad, slowest } = await watch(() => handover(B));
  unlinkSync(join(data, 'launcher-settings.json'));
  assert.match(keeper.logs(), /unload-still 0 \(the default\)[\s\S]*launcher-settings\.json: unloadStill 1[\s\S]*unload-still 1 \(launcher-settings\.json\)/, 'the first launcher had no file; the reload read it and turned unloading on');
  assert.equal(h.state, 'done', JSON.stringify(h)); assert.equal(h.from, 'we-a'); assert.equal(h.to, 'we-b');
  assert.deepEqual(h.worlds, {}, 'no world process to hand over');
  assert.deepEqual(bad, [], 'a visitor saw an error');
  assert.ok(slowest < 5000, `a request waited ${slowest} ms`);
  assert.equal((await (await api('/__sim/healthz')).json()).build, 'we-b');
  assert.equal(status().active.build, 'we-b');
});
test('a new release whose launcher cannot start changes nothing: the running one serves on', async () => {
  const { out: h, bad } = await watch(() => handover(release('broken', { brokenLauncher: true })));
  assert.equal(h.state, 'failed'); assert.match(h.error, /exited/);
  assert.deepEqual(bad, []);
  assert.equal((await (await api('/__sim/healthz')).json()).build, 'we-b');
});
test('SIGTERM stops the keeper and its launcher', async () => {
  const launcherPid = status().active?.pid;
  assert.ok(launcherPid > 0, 'the keeper names its launcher');
  keeper.kill('SIGTERM'); const code = await new Promise((r) => keeper.once('exit', r));
  assert.equal(code, 0);
  assert.throws(() => process.kill(launcherPid, 0), 'launcher process gone');
  assert.equal(status().active, null);
});
test('under socket activation (systemd holds the port, LISTEN_FDS=1) a keeper restart queues requests instead of refusing them', async (t) => {
  // python3 stands in for systemd's sim-worlds@.socket: it binds the port, never accepts, and starts the keeper again
  // with the socket as fd 3 whenever it exits (systemctl restart = stop + start)
  const py = spawn('python3', ['-c', 'import sys; sys.exit(0)']); if (await new Promise((r) => { py.once('exit', (c) => r(c)); py.once('error', () => r(-1)); }) !== 0) { t.skip('no python3'); return; }
  const P = PORT + 3, sdata = join(dir, 'data-socket'), pidFile = join(dir, 'socket-keeper.pid'), stopFile = join(dir, 'socket-stop'); mkdirSync(sdata, { recursive: true });
  const holder = spawn('python3', ['-c', `
import os, socket, subprocess, sys, time
s = socket.socket(); s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1); s.bind(('127.0.0.1', ${P})); s.listen(1024)
if s.fileno() != 3: os.dup2(s.fileno(), 3)
os.set_inheritable(3, True)
while not os.path.exists(sys.argv[1]):
    p = subprocess.Popen(sys.argv[3:], pass_fds=(3,), env={**os.environ, 'LISTEN_FDS': '1'})
    open(sys.argv[2], 'w').write(str(p.pid)); p.wait(); time.sleep(0.05)
`, stopFile, pidFile, process.execPath, join(A, 'tools/world-launcher/keeper.mjs'), '--link', A, '--port', String(P), '--range', `${P + 1}-${P + 2}`, '--data', sdata, '--base', '/worlds', '--eager', '0'], { stdio: ['ignore', 'pipe', 'pipe'] });
  let logs = ''; holder.stdout.on('data', (d) => { logs += d; }); holder.stderr.on('data', (d) => { logs += d; });
  const get = (ms = 15_000) => fetch(`http://127.0.0.1:${P}/worlds/__sim/healthz`, { signal: AbortSignal.timeout(ms) });   // queued requests wait; startup polls do not
  const keeperPid = () => { try { return Number(readFileSync(pidFile, 'utf8')); } catch { return 0; } };
  try {
    let up = false; for (let i = 0; i < 50 && !up; i++) { try { up = (await get(1000)).ok; } catch { await sleep(100); } }
    assert.ok(up, `socket-activated keeper serves (${logs.slice(-800)})`); assert.match(logs, /socket from systemd/);
    const first = keeperPid(); let stop = false; const bad = [];
    const loop = (async () => { while (!stop) { try { const r = await get(); await r.arrayBuffer(); if (r.status >= 500) bad.push(r.status); } catch (e) { bad.push(e.cause?.code ?? e.message); } await sleep(20); } })();
    await sleep(200); process.kill(first, 'SIGTERM');
    for (let i = 0; i < 200 && (keeperPid() === first || !keeperPid()); i++) await sleep(50);
    let back = false; for (let i = 0; i < 50 && !back; i++) { try { back = (await get(2000)).ok; } catch { /* restarting */ } if (!back) await sleep(100); }
    await sleep(300); stop = true; await loop;
    assert.ok(back && keeperPid() !== first, 'a new keeper took the same socket');
    assert.deepEqual(bad, [], 'no request was refused while the keeper restarted');
  } finally {
    writeFileSync(stopFile, ''); const k = keeperPid(); try { if (k) process.kill(k, 'SIGTERM'); } catch { /* gone */ }
    await new Promise((r) => (holder.exitCode !== null ? r() : holder.once('exit', r)));
  }
});
