// node --test tools/world-launcher/prepare-handover.test.mjs (lane soul3-prepare; fake worlds, on a free block of ports)
// The launcher's own prepareHandover (keeper step 1) must answer inside the keeper's 60 s even when a world is stuck
// booting (R389/R390) or a creation is in flight, without ever letting two processes hold one world's data, without
// touching a new world's data, and without freezing the registry after the keeper has given up and resumed it.
import { test, after } from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { openLauncher } from './launcher.mjs';
import { testPort } from '../lib/test-port.ts';
const P0 = await testPort(5);

const PORT = P0 + 4, RANGE = [P0, P0 + 3];
const dir = mkdtempSync(join(tmpdir(), 'prepare-test-'));
const templatesDir = join(dir, 'templates'); mkdirSync(templatesDir);
const webDir = join(dir, 'web'); mkdirSync(webDir); writeFileSync(join(webDir, 'index.html'), '<!doctype html><title>Sim</title>');
const fake = new URL('./fake-world.mjs', import.meta.url).pathname;
const hang = new Set();   // worlds whose next process never opens its port (stuck booting)
const held = new Set();   // worlds whose next process loads its code and waits until the test lets it open (SIGUSR2)
const command = (w, port) => ({ cmd: process.execPath, args: [fake], env: { ...process.env, WORLD_KEY: w.slug, PORT: String(port), ...(hang.has(w.slug) ? { FAKE_BOOT_MS: '600000' } : held.has(w.slug) ? { SIM_STANDBY: '1' } : {}) } });
// the launcher reads its prepare bounds from this object at each prepare, so a test can take one out of its way
const cfg = { port: PORT, range: RANGE, dataDir: join(dir, 'data'), webDir, templatesDir, command, eager: 0, idleMs: 0, sleepMs: 0, log: () => {},
  prepareCreateWaitMs: 600, prepareBootWaitMs: 600 };
const L = await openLauncher(cfg);
after(async () => { await L.close(); });
const api = (p, o = {}) => fetch(`http://127.0.0.1:${PORT}${p}`, o);
const create = (name) => api('/__sim/worlds', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ name }) });
const alive = (pid) => { try { process.kill(pid, 0); return true; } catch { return false; } };
const booting = async (slug) => { while (!L.pool.state(slug)?.child) await new Promise((r) => setTimeout(r, 10)); return L.pool.state(slug).child.pid; };   // until its process is spawned
const ms = async (p) => { const t0 = Date.now(); try { return { ms: Date.now() - t0, value: await p, at: Date.now() - t0 }; } catch (e) { return { error: e, at: Date.now() - t0 }; } };

test('setup: two healthy worlds', async () => {
  assert.equal((await create('Fine')).status, 201);
  assert.equal((await create('Wedged')).status, 201);
});

test('an existing world stuck booting: prepare answers in time, hands over the healthy one, the stuck process is gone', async () => {
  await L.pool.stop('wedged'); hang.add('wedged');
  api('/w/wedged/healthz').catch(() => {});   // a visit boots it again: this boot never opens its port
  const pid = await booting('wedged');
  const r = await ms(L.prepareHandover());
  assert.ifError(r.error);
  assert.ok(r.at < 3_000, `prepare answered in ${r.at} ms`);
  assert.deepEqual(r.value.children.map((c) => c.slug), ['fine']);
  assert.deepEqual(r.value.abandoned.map((b) => [b.slug, b.pid]), [['wedged', pid]]);
  assert.match(r.value.abandoned[0].error, /still booting/);
  assert.equal(alive(pid), false, 'the stuck process is gone before prepare answers');
  assert.equal(L.registry.frozen, true);
  assert.equal((await api('/w/fine/healthz')).status, 200, 'the healthy world serves through prepare');
  L.resumeHandover();   // (the keeper's next generation failed: carry on)
  assert.equal(L.registry.frozen, false);
  hang.delete('wedged');
  assert.equal((await api('/w/wedged/healthz')).status, 200, 'the abandoned world boots fresh on its next visit');
});

test('a creation in flight that cannot finish: prepare fails in time, touches nothing, and creations go on', async () => {
  hang.add('stalled');
  const making = create('Stalled');
  const pid = await booting('stalled');
  const r = await ms(L.prepareHandover());
  assert.match(r.error?.message ?? '', /a world creation is still in progress after 0.6 s: handover not prepared/);
  assert.ok(r.at < 3_000, `prepare failed in ${r.at} ms`);
  assert.equal(L.registry.frozen, false, 'the registry is not frozen');
  assert.ok(alive(pid), 'the creation\'s boot is not killed');
  assert.ok(L.registry.get('stalled') && existsSync(L.registry.worldDir('stalled')), 'the new world\'s data is untouched');
  // the launcher is active again: another prepare may run, a later creation is accepted
  hang.delete('stalled'); L.pool.state('stalled').child.kill('SIGKILL');
  await making;
  assert.equal((await create('After')).status, 201);
});

test('the keeper gives up (resume) while prepare waits on a stuck boot: nothing freezes late, no new boot is killed', async () => {
  await L.pool.stop('wedged'); hang.add('wedged');
  api('/w/wedged/healthz').catch(() => {});
  const pid = await booting('wedged');
  const pidFile = L.pool.o.pidFile;
  // #7951: the resume lands once prepare waits on the stuck boot (it has entered the pool's settle), not after a sleep
  const settled = L.pool.settled; let entered; const waiting = new Promise((r) => { entered = r; });
  L.pool.settled = (o) => { entered(); return settled.call(L.pool, o); };
  const preparing = ms(L.prepareHandover());
  try { await waiting; } finally { L.pool.settled = settled; }
  L.resumeHandover();
  const r = await preparing;
  assert.match(r.error?.message ?? '', /handover abandoned while preparing/);
  assert.equal(L.registry.frozen, false, 'not frozen after the resume');
  assert.equal(L.pool.o.pidFile, pidFile, 'the pid file is still written');
  assert.ok(alive(pid), 'a boot belonging to the resumed launcher is not killed by the abandoned prepare');
  hang.delete('wedged'); await L.pool.stop('wedged');
});

test('the keeper resumes while prepare drains a creation that then finishes: nothing is paused or closed afterwards', async () => {
  // #7951: ordered by events, not by a sleep against a boot time. The creation's process waits (code loaded) until the
  // test lets it open, so the resume lands while prepare is draining it; the drain bound is taken out of the way, so
  // prepare can only wake when the creation finishes.
  held.add('slowpoke');
  const bound = cfg.prepareCreateWaitMs; cfg.prepareCreateWaitMs = 600_000;
  try {
    const order = [];
    const making = create('Slowpoke').then((res) => { order.push('created'); return res; });
    const pid = await booting('slowpoke');
    const preparing = L.prepareHandover().then(() => { order.push('prepared'); return null; }, (e) => { order.push('prepare gave up'); return e; });
    L.resumeHandover();   // (the keeper's prepare timed out) while the creation is still booting
    await new Promise((r) => setImmediate(r));
    assert.deepEqual(order, [], 'prepare is still draining the creation');
    // its code is loaded and it listens for the go (the mark in its log, after this boot's start line)
    const logged = () => { try { return readFileSync(join(L.pool.o.logDir, 'slowpoke.log'), 'utf8').split('start slowpoke').at(-1).includes('[standby] ready'); } catch { return false; } };
    while (!logged()) await new Promise((r) => setTimeout(r, 10));
    order.push('released'); process.kill(pid, 'SIGUSR2');   // the creation's world opens its data and port
    assert.equal((await making).status, 201, 'the creation finishes');
    const e = await preparing;
    assert.match(e?.message ?? '', /handover abandoned while preparing/);
    // (the launcher's creation settles before its answer reaches this test, so only the release orders them)
    assert.deepEqual(order.filter((x) => x !== 'created'), ['released', 'prepare gave up'], 'prepare gave up on the resume once the creation finished, never before');
  } finally { cfg.prepareCreateWaitMs = bound; held.delete('slowpoke'); }
  assert.equal(L.pool.gate, null, 'the resumed launcher\'s pool is not paused');
  assert.equal(L.registry.frozen, false);
  assert.equal((await create('Later')).status, 201, 'a later creation (and its boot) works');
  await L.pool.stop('fine');
  assert.equal((await api('/w/fine/healthz')).status, 200, 'an existing world boots again on its next visit');
});
