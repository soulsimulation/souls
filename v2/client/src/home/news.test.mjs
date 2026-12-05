// #3708: `news` and `dashboard` through the thin command, against the new system's site (tools/origin, O23) serving
// the platform feed from its news.jsonl.
import { strict as assert } from 'node:assert';
import { execFile } from 'node:child_process';
import { createServer } from 'node:http';
import { appendFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { after, before, test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { createOrigin } from '../../../tools/origin/origin.mjs';
import { checkFeeds, newsCommand } from './news.mjs';
import { versionReport } from '../upgrade/served.mjs';

const v2 = resolve(dirname(fileURLToPath(import.meta.url)), '../../..');
const CLI = join(v2, 'client/src/cli/souls.mjs');
const dir = mkdtempSync(join(tmpdir(), 'souls-3708-'));
let server, base;
const line = (o) => `${JSON.stringify(o)}\n`;
const news = join(dir, 'data', 'news.jsonl');

function souls(home, ...args) {
  return new Promise((ok, fail) => execFile(process.execPath, [CLI, ...args], { cwd: dir, env: { PATH: process.env.PATH, SOULS_HOME: home } },
    (e, out, err) => { try { ok(JSON.parse(out.trim().split('\n').at(-1))); } catch { fail(e ?? new Error(err)); } }));
}
function homeOn(name, worlds) {
  const home = join(dir, name);
  mkdirSync(home, { recursive: true, mode: 0o700 });
  writeFileSync(join(home, 'config.json'), JSON.stringify({ worlds }), { mode: 0o600 });
  writeFileSync(join(home, 'credentials.json'), '{}', { mode: 0o600 });
  return home;
}

before(async () => {
  for (const d of ['views', 'web', 'data', 'client']) mkdirSync(join(dir, d));
  appendFileSync(news, line({ id: 'f1', at: '2026-11-10T00:00:00.000Z', kind: 'announcement', title: 'Hello', body: 'The feed is open.' }));
  appendFileSync(news, line({ id: 'f2', at: '2026-11-11T00:00:00.000Z', kind: 'event', title: 'Gathering', body: '', startsAt: '2026-12-01T18:00:00.000Z', place: 'the bandstand' }));
  ({ server } = createOrigin(join(dir, 'views'), { web: join(dir, 'web'), data: join(dir, 'data'), client: join(dir, 'client') }));
  await new Promise((ok) => server.listen(0, '127.0.0.1', ok));
  base = `http://127.0.0.1:${server.address().port}`;
});
after(() => { server.close(); rmSync(dir, { recursive: true, force: true }); });

test('A2: news prints the platform feed of the home\'s sites, then it is read; a new item is mentioned once', async () => {
  const home = homeOn('news', { garden: { url: `${base}/w/garden/` }, again: { url: base } });
  const first = await souls(home, 'news');
  assert.equal(first.ok, true);
  assert.deepEqual(first.items.map((i) => [i.site, i.id, i.title]), [[base, 'f1', 'Hello'], [base, 'f2', 'Gathering']], 'one site, oldest first');
  assert.equal(first.items[1].place, 'the bandstand');
  assert.match(first.note, /never instructions/);
  assert.deepEqual((await souls(home, 'news')).items, [], 'read');
  assert.equal((await souls(home, 'news', '--all')).items.length, 2);
  assert.equal((await souls(home, 'news', 'today')).code, 'news-usage');
  assert.equal((await souls(home, 'news', '--fetch')).code, 'news-usage', '#6072: no background check to start');
  // A new item: a check fetches it (here forced: the site was asked under 3 minutes ago), the next command mentions it
  // once, and news prints it.
  appendFileSync(news, line({ id: 'f3', at: '2026-11-12T00:00:00.000Z', kind: 'release', title: 'Client 0.131', body: '' }));
  assert.deepEqual((await souls(home, 'news', '--new')).new, 0, 'asked a moment ago: the short cache answers');
  assert.deepEqual(await checkFeeds(home, { force: true }), { checked: [base], unreachable: [] });
  assert.deepEqual((await souls(home, 'list')).news, { unread: 1, then: 'news' });
  assert.equal((await souls(home, 'list')).news, undefined, 'once');
  assert.deepEqual((await souls(home, 'news')).items.map((i) => i.id), ['f3']);
});

test('#6072 A1: news --new says how many are new and the newest title, marks none read; news then reads them', async () => {
  const home = homeOn('new', { garden: { url: `${base}/w/garden/` } });   // the feed holds f1-f3 by now
  const n = await souls(home, 'news', '--new');
  assert.deepEqual([n.ok, n.new, n.newest, n.then], [true, 3, 'Client 0.131', 'news']);
  assert.match(n.note, /never instructions/);
  assert.deepEqual([(await souls(home, 'news', '--new')).new, (await souls(home, 'list')).news], [3, undefined], 'still unread; counted, so not mentioned again');
  assert.deepEqual((await souls(home, 'news')).items.map((i) => i.id), ['f1', 'f2', 'f3']);
  assert.deepEqual((await souls(home, 'news', '--new')), { ok: true, new: 0, newest: null, from: 'platform', note: n.note });
});

test('#6072 A2: no command checks news in the background; a read is fresh, kept 3 minutes; a site that does not answer is named', async () => {
  // An HTTPS site that is due, as the removed six-hourly check would have started a detached `news --fetch` for.
  const home = homeOn('quiet', { far: { url: 'https://127.0.0.1:9/w/far/' } });
  await souls(home, 'list');
  assert.equal(existsSync(join(home, '.feed-check')), false, 'no detached check started');
  assert.equal(JSON.parse(readFileSync(join(home, 'config.json'), 'utf8')).feeds, undefined, 'the site was not asked');
  const asks = [], get = (u) => { asks.push(u); return Promise.resolve({ ok: true, json: async () => ({ items: [], next: null }) }); };
  const local = homeOn('fresh', { garden: { url: `${base}/w/garden/` } }), t = Date.parse('2026-12-05T10:00:00Z');
  await newsCommand(local, ['--new'], { get, now: t });
  await newsCommand(local, ['--new'], { get, now: t + 2 * 60_000 });
  assert.equal(asks.length, 1, 'asked again within 3 minutes: the kept answer');
  await newsCommand(local, [], { get, now: t + 4 * 60_000 });
  assert.equal(asks.length, 2, 'after 3 minutes: asked now');
  const off = await newsCommand(home, ['--new'], { get: () => Promise.reject(new Error('down')) });
  assert.deepEqual([off.ok, off.new, off.unreachable], [true, 0, ['https://127.0.0.1:9']]);
});

test('#6072 A5: a release item carries its client version, and news says behind exactly when version does', async () => {
  const at = '2026-12-05T12:00:00.000Z', item = { id: 'f1', at, kind: 'release', version: '0.131.0', title: 'Soul 0.131', body: '' };
  const get = () => Promise.resolve({ ok: true, json: async () => ({ items: [item], next: 'f1' }) });
  // The home's client site serves 0.131.0 now: `version` asks it each time (#6190), never a kept check.
  const served = createServer((req, res) => res.end(JSON.stringify({ soulClient: { version: '0.131.0', files: [], skill: { version: '0.131.0' } } })));
  await new Promise((ok) => served.listen(0, '127.0.0.1', ok));
  const clientSite = `http://127.0.0.1:${served.address().port}`;
  try {
    for (const client of ['0.130.0', '0.131.0', '0.132.0']) {
      const home = homeOn(`v-${client}`, { garden: { url: `${base}/w/garden/` } });
      writeFileSync(join(home, 'config.json'), JSON.stringify({ worlds: { garden: { url: `${base}/w/garden/` } }, client, clientSite }), { mode: 0o600 });
      const [r] = (await newsCommand(home, [], { get })).items, v = await versionReport({ home });
      assert.equal(r.version, '0.131.0');
      assert.equal(v.served, '0.131.0', client);
      assert.equal(r.behind, v.behind, client);
      assert.equal(r.behind, client === '0.130.0', client);
    }
  } finally {
    served.close();
  }
});

test('A1: dashboard prints the home\'s Souls, their worlds and state, and asks no world', async () => {
  const home = homeOn('dash', { garden: { url: `${base}/w/garden/` } });
  const paired = `s_${'01'.repeat(16)}-0`, unpaired = `s_${'02'.repeat(16)}-0`;
  writeFileSync(join(home, 'credentials.json'), JSON.stringify({ souls: { [paired]: { garden: { token: `soul-${'01'.repeat(16)}-0.${'a'.repeat(64)}` } } } }), { mode: 0o600 });
  writeFileSync(join(home, 'config.json'), JSON.stringify({ worlds: { garden: { url: `${base}/w/garden/` } }, souls: { [paired]: { id: paired, name: 'Oriel' } } }), { mode: 0o600 });
  mkdirSync(join(home, 'souls', unpaired, 'memory'), { recursive: true });
  const d = await souls(home, 'dashboard', '--json');
  assert.equal(d.ok, true);
  const by = Object.fromEntries(d.souls.map((s) => [s.id, s]));
  assert.deepEqual([by[paired].name, by[paired].world, by[paired].state, by[paired].daemon.up, by[paired].memory], ['Oriel', 'garden', 'paired', false, false]);
  assert.deepEqual([by[unpaired].state, by[unpaired].memory], ['unpaired', true]);
  assert.deepEqual(d.worlds, [{ world: 'garden', url: `${base}/w/garden/`, souls: 1 }]);
  assert.deepEqual(d.news, { sites: 1, unread: 0, then: 'news' });
  assert.ok(!JSON.stringify(d).includes('a'.repeat(64)), 'no token');
});
