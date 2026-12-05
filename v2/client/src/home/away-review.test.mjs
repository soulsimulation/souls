import { execFileSync, spawn } from 'node:child_process';
import { build, payloadFiles } from '../../served/build.mjs';
import assert from 'node:assert/strict';
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:net';
import { request as httpRequest } from 'node:http';
import { dirname, join, resolve } from 'node:path';
import { test } from 'node:test';
import { atSocket, runtimeOf } from './home.mjs';
import { readAwayReview, cancelIntention } from './away-review.mjs';
import { startDashboard } from './dashboard.mjs';
import { homeCommand } from './commands.mjs';
import { guideText } from './guide.mjs';
const A = 's_review-a', B = 's_review-b';
const json = (file, value) => { mkdirSync(dirname(file), { recursive: true }); writeFileSync(file, JSON.stringify(value)); };
function fixture(t) {
  const root = resolve('.local/away-home'); mkdirSync(root, { recursive: true });
  const home = mkdtempSync(join(root, 'test-')); t.after(() => rmSync(home, { recursive: true, force: true }));
  json(join(home, 'config.json'), { souls: { [A]: { name: 'Mira' }, [B]: { name: 'Say' } } });
  mkdirSync(join(home, 'away'));
  for (const soul of [A, B]) mkdirSync(join(home, 'souls', soul), { recursive: true });
  return home;
}
const row = (more = {}) => ({ version: 1, wakeId: 'wake-one', intentionId: 'dinner', soul: A, happenedAt: '2026-12-02T17:00:00.000Z', at: '2026-12-02T18:00:00.000Z', event: 'queued', reason: 'Dinner is due', turnId: null, outcome: null, ...more });
async function daemon(t, home, soul, answer) {
  const seen = [], server = createServer((c) => { let buf = ''; c.on('data', (d) => { buf += d; if (buf.includes('\n')) { const req = JSON.parse(buf.split('\n')[0]); seen.push(req); c.end(JSON.stringify(answer(req)) + '\n'); } }); });
  await new Promise((r) => atSocket(runtimeOf(home, soul).socket, (socket) => server.listen(socket, r)));
  t.after(() => new Promise((r) => server.close(r))); return seen;
}
test('several Souls: v1 lifecycle, original/event times and real evidence; partial history never invents an act', async (t) => {
  const home = fixture(t); json(join(home, 'away/state.json'), { enabled: true, failedStarts: 1 });
  const rows = [row(), row({ event: 'started', turnId: 'turn-one' }), row({ event: 'completed', turnId: 'turn-one', outcome: 'handled in review turn; consult receipts for acts' }), row({ soul: B, wakeId: 'wake-two', intentionId: null, event: 'failed', reason: 'Agent could not start' }), row({ soul: B, wakeId: 'wake-three', event: 'resting', reason: 'Inbox message expired' })];
  writeFileSync(join(home, 'away/log.jsonl'), rows.map(JSON.stringify).join('\n') + '\n{"version":1');
  writeFileSync(join(home, 'away/log-dropped'), '12');
  const seen = await daemon(t, home, A, () => ({ ok: true, pending: [], intentions: [{ intentionId: 'dinner', kind: 'schedule', reason: 'Dinner' }], inbox: { items: [{ id: 'old-words', words: 'Earlier invitation', speaker: 'Speaker', saidAt: 1800000000000, ageMs: 7200000, untrusted: true }], coverage: { complete: false } }, outcomes: [{ wakeId: 'wake-one', intentionId: 'dinner', turnId: 'turn-one', action: { sequence: 7, verbs: ['sit'] }, receipt: { sequence: 7, phase: 'ended', code: 'taken' } }] }));
  const review = await readAwayReview(home, [{ id: A }, { id: B }]);
  assert.equal(review.mode, 'on'); assert.equal(review.dropped, 12); assert.equal(review.invalid, 1);
  assert.equal(review.events.length, 5); assert.equal(review.events[0].at, rows[0].at); assert.equal(review.events[0].happenedAt, rows[0].happenedAt);
  assert.equal(review.souls[0].inbox.items[0].ageMs, 7200000); assert.equal(review.souls[0].inbox.coverage.complete, false);
  assert.equal(review.souls[0].outcomes[0].receipt.sequence, 7); assert.equal(review.souls[1].available, false);
  assert.deepEqual(seen, [{ op: 'away', do: 'snapshot' }]);
  assert.equal(review.events[3].event, 'failed'); assert.equal(review.events[4].event, 'resting');
});
test('empty and missing/off state are explicit; JSON dashboard still works without starting a daemon', async (t) => {
  const home = fixture(t);
  const review = await readAwayReview(home, [{ id: A }, { id: B }]);
  assert.equal(review.mode, 'off'); assert.equal(review.events.length, 0);
  assert.equal((await homeCommand(home, 'dashboard', ['--json'])).away.mode, 'off');
  writeFileSync(join(home, 'away/state.json'), '{');
  assert.equal((await readAwayReview(home, [])).mode, 'unknown');
});
test('the review reads the job and launch error that away status reads, and starts nothing', async (t) => {
  const home = fixture(t); json(join(home, 'away/state.json'), { enabled: true });
  let review = await readAwayReview(home, []);
  assert.deepEqual([review.mode, review.job.recorded, review.launchError], ['on', false, null]);
  json(join(home, 'away/state.json'), { enabled: true, job: { id: 'job', platform: 'darwin' }, restingReason: 'three-failed-starts' });
  json(join(home, 'away/launch-error.json'), { reason: 'away-client-missing' });
  review = await readAwayReview(home, []);
  assert.deepEqual([review.job, review.launchError, review.restingReason], [{ recorded: true, platform: 'darwin' }, 'away-client-missing', 'three-failed-starts']);
  writeFileSync(join(home, 'away/launch-error.json'), '{');
  assert.equal((await readAwayReview(home, [])).launchError, 'away-launch-error-unreadable');
});
test('home commands load the page server only for dashboard --serve', () => {
  const probe = `import { registerHooks } from 'node:module'; const seen = [];
registerHooks({ resolve(s, c, next) { const r = next(s, c); seen.push(r.url); return r; } });
await import(${JSON.stringify(new URL('./commands.mjs', import.meta.url).href)});
console.log(JSON.stringify(seen.filter((u) => u.endsWith('/dashboard.mjs') || u === 'node:http')));`;
  const out = execFileSync(process.execPath, ['--input-type=module', '-e', probe], { encoding: 'utf8' });
  assert.deepEqual(JSON.parse(out), []);
});
test('cancel goes to exactly one resident daemon, preserves its truthful already-sent outcome and rejects traversal', async (t) => {
  const home = fixture(t), seen = await daemon(t, home, A, () => ({ ok: true, cancelled: { intentionId: 'dinner' }, activeAct: 'unchanged' }));
  assert.equal((await cancelIntention(home, A, 'dinner', [{ id: A }, { id: B }])).activeAct, 'unchanged');
  assert.deepEqual(seen, [{ op: 'away', do: 'cancel', intentionId: 'dinner' }]);
  await assert.rejects(cancelIntention(home, '../elsewhere', 'dinner', [{ id: A }]), { code: 'no-such-soul' });
  assert.equal((await cancelIntention(home, B, 'dinner', [{ id: B }])).ok, false);
});
test('browser binds loopback and protects read/cancel against cross-origin, missing capability, and hostile Host', async (t) => {
  let cancels = 0, reads = 0;
  const page = await startDashboard({ read: async () => { reads++; return { souls: [], away: {} }; }, cancel: async () => { cancels++; return { ok: true }; } });
  t.after(() => new Promise((r) => page.server.close(r)));
  const url = new URL(page.url), token = url.hash.slice(1); url.hash = '';
  assert.equal(page.server.address().address, '127.0.0.1');
  assert.equal((await fetch(url)).status, 200);
  assert.equal((await fetch(new URL('/api/review', url))).status, 403);
  const headers = { 'x-souls-dashboard': token, 'content-type': 'application/json', origin: url.origin };
  assert.equal((await fetch(new URL('/api/review', url), { headers })).status, 200);
  assert.equal(reads, 1);
  const post = (extra = {}) => fetch(new URL('/api/cancel', url), { method: 'POST', headers: { ...headers, ...extra }, body: JSON.stringify({ soul: A, intentionId: 'dinner' }) });
  assert.equal((await post({ origin: 'https://untrusted.example' })).status, 403);
  const hostile = await new Promise((ok, fail) => { const r = httpRequest(url, { headers: { host: 'untrusted.example' } }, (res) => { res.resume(); ok(res.statusCode); }); r.on('error', fail); r.end(); });
  assert.equal(hostile, 403);
  assert.equal((await post({ 'x-souls-dashboard': '' })).status, 403);
  assert.equal(cancels, 0); assert.equal((await post()).status, 200); assert.equal(cancels, 1);
  const script = await (await fetch(new URL('/app.mjs', url))).text();
  assert.doesNotMatch(script, /innerHTML|insertAdjacentHTML|eval\(/);
});
test('home guide teaches explicit owner presence and leaves policy to the served skill', () => {
  const text = guideText([{ id: A, name: 'Mira', world: 'eden' }]);
  // One Soul: commands need no name, presence included. Several: each command names its Soul.
  assert.match(text, /commands need no name/); assert.match(text, /`node eden\.mjs presence hold`/); assert.doesNotMatch(text, /--soul/);
  assert.match(guideText([{ id: A, name: 'Mira', world: 'eden' }, { id: B, name: 'Say', world: 'eden' }]), /presence hold --soul <id>/); assert.match(text, /stdin open/); assert.match(text, /chat end/); assert.match(text, /SOULS_AWAY_TURN_ID/); assert.match(text, /must not claim/); assert.match(text, /\.souls\/bin\/skill\.md/);
});

test('served client retains browser assets and HOME_COMMANDS forwards --serve without a CLI edit', async (t) => {
  const home = fixture(t), out = join(home, 'served');
  assert.ok(payloadFiles().includes('v2/client/src/home/dashboard-assets.mjs'));
  assert.ok(payloadFiles().includes('v2/client/src/home/dashboard-app.mjs'));
  assert.ok(payloadFiles().includes('v2/client/src/home/inbox-review.mjs'));
  build({ out, version: '1.0.0' });
  const child = spawn(process.execPath, [join(out, 'eden.mjs'), 'dashboard', '--serve'], { cwd: home, env: { PATH: process.env.PATH, SOULS_HOME: home, BRAIN_MODE: 'fake' }, stdio: ['ignore', 'pipe', 'pipe'] });
  t.after(() => child.kill());
  const line = await new Promise((ok, fail) => {
    let buf = ''; child.stdout.on('data', (d) => { buf += d; if (buf.includes('\n')) ok(JSON.parse(buf.split('\n')[0])); }); child.on('error', fail); child.on('exit', (code) => { if (!buf.includes('\n')) fail(new Error(`browser command exited ${code}`)); });
  });
  assert.equal(line.ok, true);
  const url = new URL(line.url);
  assert.match(await (await fetch(url)).text(), /Your Souls/);
  assert.match(await (await fetch(new URL('/style.css', url))).text(), /color-scheme/);
  assert.match(await (await fetch(new URL('/app.mjs', url))).text(), /textContent/);
  assert.match(await (await fetch(new URL('/inbox-review.mjs', url))).text(), /Historical gateway loss reports may overlap/);
});
