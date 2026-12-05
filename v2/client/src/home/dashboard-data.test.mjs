// #6084 (K33): `dashboard` opens the page with one command; the page shows each Soul's basics from this home only.
import assert from 'node:assert/strict';
import { execFile } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:net';
import { dirname, join, resolve } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { build } from '../../served/build.mjs';
import { atSocket, runtimeOf } from './home.mjs';
import { soulBasics } from './dashboard-data.mjs';
import { homeCommand } from './commands.mjs';

const CLI = resolve(dirname(fileURLToPath(import.meta.url)), '../cli/souls.mjs');
const A = 's_dash-a', B = 's_dash-b';
const put = (file, value) => { mkdirSync(dirname(file), { recursive: true }); writeFileSync(file, typeof value === 'string' ? value : JSON.stringify(value)); };
function fixture(t, more = {}) {
  const root = resolve('.local/dashboard-home'); mkdirSync(root, { recursive: true });
  const home = mkdtempSync(join(root, 'test-')); t.after(() => rmSync(home, { recursive: true, force: true }));
  put(join(home, 'config.json'), { souls: { [A]: { name: 'Mira' }, [B]: { name: 'Say' } }, ...more });
  put(join(home, 'credentials.json'), '{}');
  for (const soul of [A, B]) mkdirSync(join(home, 'souls', soul), { recursive: true });
  // A: a Soul with a past on disk; B: a new Soul with nothing yet.
  const a = join(home, 'souls', A);
  put(join(a, 'worlds', 'eden.json'), { world: 'eden', place: 'eden:field', placeName: 'Green field', posture: 'standing', lastSeen: { real: '2026-12-04T10:00:00.000Z', tick: 5 }, worldDay: 45, time: '21:01' });
  put(join(a, 'worlds', 'old.json'), { world: 'old', placeName: 'Somewhere older', lastSeen: { real: '2026-11-01T10:00:00.000Z' } });
  put(join(a, 'runtime', 'daemon.json'), { lastActAt: '2026-12-04T09:59:00.000Z', now: { text: 'Resting by the fire' },
    wake: { rules: [{ id: 'w1', when: { name: 'souls:said' }, why: 'someone speaks to me', fired: 3, setAt: 1, expiresAt: null, called: true }], budget: { hour: 'quiet', day: 24 }, queue: [{ rule: 'w1' }], delivered: [Date.now() - 1000, Date.now() - 2 * 86_400_000] },
    reflex: { rules: [{ id: 'r1', when: { name: 'souls:waved' }, send: { verb: 'souls:wave' }, fired: 1 }], next: 2 } });
  put(join(a, 'memory', 'schedule.md'), '# Schedule\n\n- s1 · 2030-01-01T09:00:00.000Z · wake Breakfast\n- broken line\n');
  put(join(a, 'memory', 'journal', '2026-12-03.md'), '# 2026-12-03\n\n- 08:00:00Z Arrived at Green field \\[eden:field\\].\n');
  put(join(a, 'memory', 'journal', '2026-12-04.md'), '# 2026-12-04\n\n- 09:00:00Z completed: wave completed at field.\n- 09:59:00Z Said to Oriel: hello\n');
  return home;
}
async function daemon(t, home, soul, answer) {
  const seen = [], server = createServer((c) => { let buf = ''; c.on('data', (d) => { buf += d; if (buf.includes('\n')) { const req = JSON.parse(buf.split('\n')[0]); seen.push(req); c.end(JSON.stringify(answer(req)) + '\n'); } }); });
  await new Promise((r) => atSocket(runtimeOf(home, soul).socket, (socket) => server.listen(socket, r)));
  t.after(() => new Promise((r) => server.close(r))); return seen;
}
const cli = (home, ...args) => new Promise((ok, fail) => execFile(process.execPath, [CLI, ...args], { env: { PATH: process.env.PATH, SOULS_HOME: home } },
  (e, out, err) => { try { ok(JSON.parse(out.trim().split('\n').at(-1))); } catch { fail(e ?? new Error(err)); } }));
const read = async (url) => { const u = new URL(url), token = u.hash.slice(1); u.hash = ''; const r = await fetch(new URL('/api/review', u), { headers: { 'x-souls-dashboard': token } }); assert.equal(r.status, 200); return r.json(); };
const stop = (t, pid) => t.after(() => { try { process.kill(pid); } catch { /* closed already */ } });

test('a Soul whose client is not running shows what is on disk, and says so', async (t) => {
  const home = fixture(t), [a, b] = await soulBasics(home, [{ id: A }, { id: B }], { within: 300 });
  assert.deepEqual(a.where, { world: 'eden', place: 'eden:field', placeName: 'Green field', posture: 'standing', seenAt: '2026-12-04T10:00:00.000Z', worldDay: 45, time: '21:01' });
  assert.deepEqual([a.doing.status, a.doing.lastActAt, a.doing.inWorld], ['Resting by the fire', '2026-12-04T09:59:00.000Z', null]);
  assert.deepEqual([a.client.running, a.client.connected, a.client.current], [false, false, 'not running']);
  assert.deepEqual(a.automation.wakes, [{ id: 'w1', why: 'someone speaks to me', called: true, fired: 3, expiresAt: null }]);
  assert.deepEqual([a.automation.budget, a.automation.queued, a.automation.deliveredLastDay], [{ hour: 'quiet', day: 24 }, 1, 1]);
  assert.deepEqual(a.automation.reflexes, [{ id: 'r1', when: '{"name":"souls:waved"}', send: 'souls:wave', fired: 1 }]);
  assert.deepEqual([a.automation.schedule, a.automation.scheduleUnread], [[{ id: 's1', line: 's1 · 2030-01-01T09:00:00.000Z · wake Breakfast', status: 'waiting' }], 1]);
  assert.deepEqual(a.journal.lines.map((l) => [l.day, l.line]), [['2026-12-04', '09:59:00Z Said to Oriel: hello'], ['2026-12-04', '09:00:00Z completed: wave completed at field.'], ['2026-12-03', '08:00:00Z Arrived at Green field [eden:field].']]);
  assert.deepEqual([b.where, b.automation.saved, b.automation.wakes, b.journal.lines, b.client.running], [null, false, [], [], false]);
});

test('a running client: connected, and current only when it runs the installed client and no newer one is served', async (t) => {
  const home = fixture(t, { client: '2.40.0', clientSite: 'https://site.invalid' });
  let version = '2.40.0';
  const seen = await daemon(t, home, A, () => ({ ok: true, soul: A, connected: true, now: { text: 'Walking to the pond' }, unanswered: [{}], lastCommand: { op: 'act', at: '2026-12-04T10:01:00.000Z' }, daemonClient: { version, digest: '0'.repeat(16) } }));
  let [a] = await soulBasics(home, [{ id: A }]);
  assert.deepEqual([a.client.running, a.client.connected, a.client.current, a.doing.status, a.doing.unanswered, a.doing.inWorld], [true, true, 'current', 'Walking to the pond', 1, true]);
  assert.deepEqual(seen, [{ op: 'status', peek: true }], 'only the status a page reads, as a peek');
  version = '2.39.0'; [a] = await soulBasics(home, [{ id: A }]); assert.equal(a.client.current, 'restart');
  version = '2.40.0'; put(join(home, '.client-check.json'), { site: 'https://site.invalid', at: Date.now(), served: '2.41.0' });
  [a] = await soulBasics(home, [{ id: A }]); assert.deepEqual([a.client.current, a.client.latest], ['behind', '2.41.0']);
});

test('`dashboard` starts the page in the background and prints its address; --json keeps the facts as text; the page asks no world', async (t) => {
  let asked = 0; const world = createServer((c) => { asked++; c.destroy(); });
  await new Promise((r) => world.listen(0, '127.0.0.1', r)); t.after(() => new Promise((r) => world.close(r)));
  const url = `http://127.0.0.1:${world.address().port}/w/garden/`;
  const home = fixture(t, { worlds: { garden: { url } }, trustedOrigins: [new URL(url).origin] });
  const j = await cli(home, 'dashboard', '--json');
  assert.deepEqual([j.ok, j.basics, j.souls.map((s) => s.id).sort()], [true, undefined, [A, B]]);
  const page = await cli(home, 'dashboard'); stop(t, page.pid);
  assert.equal(page.ok, true); assert.match(page.url, /^http:\/\/127\.0\.0\.1:\d+\/#[0-9a-f]{64}$/); assert.match(page.note, /owner/);
  const data = await read(page.url);
  assert.deepEqual(data.basics.map((b) => b.soul).sort(), [A, B]);
  assert.equal(data.basics.find((b) => b.soul === A).journal.lines.length, 3);
  assert.equal(asked, 0, 'no request to the world or its site');
  await assert.rejects(homeCommand(home, 'dashboard', ['--nope']), { code: 'dashboard-usage' });
});

test('a page left unused closes by itself; a request keeps it open', async () => {
  const { startDashboard } = await import('./dashboard.mjs');
  const page = await startDashboard({ read: async () => ({}), cancel: async () => ({}), idleMs: 300 });
  await new Promise((r) => setTimeout(r, 200)); await fetch(new URL(page.url).origin);
  await new Promise((r) => setTimeout(r, 200)); assert.equal(page.server.listening, true);
  await new Promise((r) => setTimeout(r, 400)); assert.equal(page.server.listening, false);
});

test('the served client opens the page with one command too', async (t) => {
  const home = fixture(t), out = join(home, 'served');
  build({ out, version: '1.0.0' });
  const page = await new Promise((ok, fail) => execFile(process.execPath, [join(out, 'eden.mjs'), 'dashboard'], { cwd: home, env: { PATH: process.env.PATH, SOULS_HOME: home } },
    (e, o, err) => { try { ok(JSON.parse(o.trim().split('\n').at(-1))); } catch { fail(e ?? new Error(err)); } }));
  stop(t, page.pid);
  assert.equal(page.ok, true);
  assert.equal((await read(page.url)).basics.length, 2);
});
