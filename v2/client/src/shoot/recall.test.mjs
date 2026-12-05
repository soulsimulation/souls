// #6086 (K35): recordings in retrospect. Off by default; a picture is made only for a moment asked for, from the
// world's page at that moment and place, anonymous; kept within a size limit, oldest made first out; with no browser
// nothing is made and the page says so; nothing outside a request ever opens a browser. A stand-in for Playwright
// draws here; the real page is the world's (place link + capture hook), named in the pull request's first step.
process.env.TZ = 'UTC';
import assert from 'node:assert/strict';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, relative, resolve } from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { HOME_COMMANDS } from '../home/commands.mjs';
import { startDashboard } from '../home/dashboard.mjs';
import { soulDay } from '../home/soul-day.mjs';
import { recordingsLine } from '../home/soul-day-app.mjs';
import { MOMENT_SLACK_US, filmMoment, momentAddress, notableMoments, recordingsCommand } from './recall.mjs';
import { LIMIT_BYTES, fileOf, readRecordings, recordingsDir } from './recordings.mjs';

const SOUL = 's_mira', PAGE = 'https://soul.example/w/garden?token=secret&as=ann&directory=https://d';
const at = (hhmm, day = '2026-12-04') => `${day}T${hhmm}:00.000Z`;
const ev = (id, time, value, day) => ({ version: 'eden-memory-folder/1', kind: 'event', value: { id, at: at(time, day), world: 'garden', ...value } });
const LOG = [
  ev('arrival:garden:1:pond', '08:00', { type: 'arrival', placeId: 'garden-3', seen: { 'garden-3': 'The pond' } }, '2026-12-03'),
  ev('arrival:garden:9:hall', '09:00', { type: 'arrival', placeId: 'garden-7', seen: { 'garden-7': 'Music hall' } }),
  ev('meet:garden:s_bo', '09:01', { type: 'meet', person: { id: 's_bo', name: 'Bo' }, placeId: 'garden-7', seen: { s_bo: 'Bo', 'garden-7': 'Music hall' } }),
  ev('told:1', '09:03', { type: 'told', personIds: ['s_bo'], text: 'Hi Bo.', channel: 'public-speech', seen: {} }),
  ev('terminal:garden:r1', '09:10', { type: 'outcome', receiptId: 'garden:r1', act: 'dance:here', phase: 'completed', summary: 'You danced.', untrusted: true, learned: [], produced: [], met: [{ id: 's_bo', name: 'Bo', where: 'garden-7' }], seen: {} }),
  ev('arrival:garden:20:yard', '10:00', { type: 'arrival', placeId: 'garden-9', seen: { 'garden-9': 'Yard' } }),
  ev('arrival:garden:30:gate', '10:30', { type: 'arrival', placeId: 'garden-11', seen: { 'garden-11': 'Gate' } }),
];

function homeWith(log = LOG) {
  const home = mkdtempSync(join(tmpdir(), 'k35-')), file = join(home, 'souls', SOUL, 'memory', 'log', 'memory-events.jsonl');
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, log.map((r) => JSON.stringify(r)).join('\n') + '\n');
  writeFileSync(join(home, 'config.json'), JSON.stringify({ worlds: { garden: { page: PAGE } } }));
  return home;
}
const soulDir = (home) => join(home, 'souls', SOUL);

/** A stand-in for Playwright: each launch and page address is counted; the page draws world time `drawn(asked)` and
 *  its pictures are `bytes` long. */
function fakePw({ drawn = (t) => t + 2_000_000, bytes = 1000, seen = { launches: 0, urls: [], cleared: 0 } } = {}) {
  let asked = null;
  const page = {
    goto: async (url) => { seen.urls.push(url); asked = Number(new URLSearchParams(new URL(url).hash.slice(1)).get('t')); },
    waitForTimeout: async () => {},
    waitForFunction: async () => ({ jsonValue: async () => 'capture' }),
    screenshot: async (o) => { writeFileSync(o.path, Buffer.alloc(bytes, 7)); return Buffer.alloc(bytes); },
    evaluate: async (fn, args) => {
      const src = String(fn);
      if (src.includes('webgl2')) return true;
      if (src.includes('capture.aim')) return { spot: { id: args[0], name: 'Music hall', role: 'place' }, aim: { eye: [1, 9, 1], target: [0, 0, 0] } };
      if (src.includes('director')) return drawn(asked);
      return undefined;
    },
  };
  return { seen, chromium: { launchPersistentContext: async () => (seen.launches++, { pages: () => [page], clearCookies: async () => { seen.cleared++; }, close: async () => {} }) } };
}

test('off by default: no index, nothing filmed, no browser opened, and the page offers the owner a yes', async () => {
  const home = homeWith(), pw = fakePw();
  assert.equal(readRecordings(soulDir(home)).on, false);
  const r = await filmMoment({ home, soul: SOUL, record: 'arrival:garden:9:hall', pw });
  assert.deepEqual([r.ok, r.code], [false, 'recordings-off']);
  assert.equal(pw.seen.launches, 0);
  assert.equal(existsSync(recordingsDir(soulDir(home))), false, 'nothing written');
  const line = recordingsLine(soulDay(soulDir(home)).recordings, true);
  assert.equal(line.can, 'on');
  assert.match(line.text, /off.*only when you ask for it, afterwards, from the world's public history/);
});

test('a moment asked for is filmed from the page at its place and time, anonymous, and shown at its moment', async () => {
  const home = homeWith(), pw = fakePw();
  const on = await recordingsCommand(home, SOUL, ['on'], { pw });
  assert.deepEqual([on.on, on.limitBytes, pw.seen.launches], [true, LIMIT_BYTES, 0], 'saying yes opens nothing');
  const r = await recordingsCommand(home, SOUL, ['film', 'arrival:garden:9:hall'], { pw });
  assert.equal(r.ok, true, JSON.stringify(r));
  const url = new URL(pw.seen.urls[0]);
  assert.equal(url.searchParams.get('place'), 'garden-7');
  assert.equal(url.hash, `#t=${Date.parse(at('09:00')) * 1000}`, 'the world time of the moment');
  assert.deepEqual([...url.searchParams.keys()].sort(), ['place', 'shot'], 'no token, person or directory: what any visitor sees');
  assert.equal(pw.seen.cleared, 1, 'cookies cleared');
  const row = readRecordings(soulDir(home)).items[0];
  assert.deepEqual([row.record, row.place, row.name, row.bytes, row.file], ['arrival:garden:9:hall', 'garden-7', 'Music hall', 1000, fileOf('arrival:garden:9:hall')]);
  assert.ok(existsSync(join(recordingsDir(soulDir(home)), row.file)));
  assert.deepEqual(readdirSync(recordingsDir(soulDir(home))).sort(), [row.file, 'index.json'].sort(), 'no part file left');
  const day = soulDay(soulDir(home)), entry = day.days[0].entries.find((e) => e.refs.includes('arrival:garden:9:hall'));
  assert.equal(entry.recording, 'arrival:garden:9:hall', 'the timeline shows it at its moment');
  assert.equal(day.days[0].entries.find((e) => e.refs.includes('told:1')).film, null, 'a line with no place offers nothing to film');
  const again = await recordingsCommand(home, SOUL, ['film', 'arrival:garden:9:hall'], { pw });
  assert.equal(again.made[0].already, true);
  assert.equal(pw.seen.launches, 1, 'one moment, one picture');
});

test('the world\'s own clock, when the Soul\'s client answers, names the moment; else wall time', async () => {
  const home = homeWith(), pw = fakePw();
  await recordingsCommand(home, SOUL, ['on'], { pw });
  const asked = [];
  const r = await filmMoment({ home, soul: SOUL, record: 'arrival:garden:9:hall', pw, worldOf: async (ms) => (asked.push(ms), { worldUs: 86_400_000_000 + 5, body: 'ab-3' }) });
  assert.deepEqual([r.ok, r.clock, asked], [true, 'world', [Date.parse(at('09:00'))]]);
  assert.equal(new URL(pw.seen.urls[0]).hash, '#t=86400000005');
  assert.ok(['launchMs', 'loadMs', 'drawnMs', 'totalMs'].every((k) => Number.isFinite(r.cost[k])), JSON.stringify(r.cost));
  const wall = await filmMoment({ home, soul: SOUL, record: 'arrival:garden:20:yard', pw });
  assert.equal(wall.clock, 'wall', 'no client of this Soul answers: nothing is started, wall time is taken');
});

test('a picture that is not of the moment (history not kept, or another clock) is not kept', async () => {
  const home = homeWith(), pw = fakePw({ drawn: (t) => t + MOMENT_SLACK_US + 1 });
  await recordingsCommand(home, SOUL, ['on'], { pw });
  const r = await filmMoment({ home, soul: SOUL, record: 'arrival:garden:9:hall', pw });
  assert.deepEqual([r.ok, r.code], [false, 'moment-not-kept']);
  assert.deepEqual(readdirSync(recordingsDir(soulDir(home))), ['index.json']);
  assert.equal(readRecordings(soulDir(home)).lastRefusal.code, 'moment-not-kept');
});

test('with no browser on the machine nothing is made, and the page says so', async () => {
  const home = homeWith();
  await recordingsCommand(home, SOUL, ['on'], { pw: null });
  const r = await recordingsCommand(home, SOUL, ['film', '--notable'], { pw: null });
  assert.deepEqual([r.ok, r.made.length, r.made[0].code], [false, 1, 'no-browser'], 'stops at the first: no browser for any');
  assert.match(r.made[0].detail, /No headless browser/);
  assert.deepEqual(readdirSync(recordingsDir(soulDir(home))), ['index.json'], 'no picture');
  const line = recordingsLine(soulDay(soulDir(home)).recordings, false);
  assert.match(line.text, /no headless browser, so no recording can be made here/);
  assert.equal(line.warn, true);
});

test('a size limit, the oldest made removed first; the one just made is kept', async () => {
  const home = homeWith(), pw = fakePw({ bytes: 400 * 1024 });
  await recordingsCommand(home, SOUL, ['on', '--limit-mb', '1'], { pw });
  let clock = 0;
  const now = () => new Date(Date.UTC(2026, 11, 5, 0, 0, clock++)).toISOString();
  for (const record of ['arrival:garden:1:pond', 'arrival:garden:9:hall', 'arrival:garden:20:yard', 'arrival:garden:30:gate']) {
    assert.equal((await filmMoment({ home, soul: SOUL, record, pw, now })).ok, true);
  }
  const kept = readRecordings(soulDir(home)).items.map((r) => r.record);
  assert.deepEqual(kept, ['arrival:garden:20:yard', 'arrival:garden:30:gate'], '2 × 400 KB fit in 1 MB; the two made first went');
  assert.deepEqual(readdirSync(recordingsDir(soulDir(home))).sort(), [...kept.map(fileOf), 'index.json'].sort());
  await assert.rejects(recordingsCommand(home, SOUL, ['on', '--limit-mb', '0.1'], { pw }), { code: 'recordings-limit' });
});

test('the digest\'s notable moments: the day\'s entries that have a place and no picture yet, at most three', async () => {
  const home = homeWith();
  assert.deepEqual(notableMoments(soulDir(home)), ['arrival:garden:9:hall', 'meet:garden:s_bo', 'terminal:garden:r1']);
  assert.deepEqual(notableMoments(soulDir(home), { day: '2026-12-03' }), ['arrival:garden:1:pond']);
  const pw = fakePw();
  await recordingsCommand(home, SOUL, ['on'], { pw });
  const r = await recordingsCommand(home, SOUL, ['film', '--notable'], { pw });
  assert.deepEqual(r.made.map((m) => m.ok), [true, true, true]);
  assert.deepEqual(notableMoments(soulDir(home)), ['arrival:garden:20:yard', 'arrival:garden:30:gate']);
});

test('the link: the place and the world time; the page\'s own address otherwise as it is', () => {
  assert.equal(momentAddress('https://soul.example/w/garden', { place: 'garden-7', worldUs: 5 }), 'https://soul.example/w/garden?place=garden-7#t=5');
});

test('nothing is captured while the Soul lives: only `recordings` and the dashboard\'s film route reach the recorder', () => {
  const src = resolve(dirname(fileURLToPath(import.meta.url)), '..'), files = [];
  const walk = (d) => { for (const e of readdirSync(d, { withFileTypes: true })) e.isDirectory() ? walk(join(d, e.name)) : e.name.endsWith('.mjs') && !e.name.endsWith('.test.mjs') && files.push(join(d, e.name)); };
  walk(src);
  const using = (re) => files.filter((f) => re.test(readFileSync(f, 'utf8'))).map((f) => relative(src, f).split('\\').join('/')).sort();
  assert.deepEqual(using(/shoot\/recall\.mjs|from '\.\/recall\.mjs'/), ['home/commands.mjs'], 'the recorder is loaded by the home commands alone');
  assert.deepEqual(using(/\bfilmMoment\(/), ['home/commands.mjs', 'shoot/recall.mjs']);
  assert.ok(HOME_COMMANDS.includes('recordings'));
  const commands = readFileSync(join(src, 'home/commands.mjs'), 'utf8');
  assert.equal([...commands.matchAll(/filmMoment\(/g)].length, 1, 'one call: the dashboard\'s film route');
  assert.match(commands, /film: async \(soul, record\)/);
});

test('the dashboard: pictures as blobs only, and the yes, the film and the picture all need the page\'s capability', async () => {
  const calls = [];
  const page = await startDashboard({ read: async () => ({}), cancel: async () => ({}), recordings: {
    turn: async (soul, on) => (calls.push(['turn', soul, on]), { on }),
    film: async (soul, record) => (calls.push(['film', soul, record]), { ok: true }),
    picture: async (soul, record) => (record === 'r1' ? Buffer.from([0xff, 0xd8, 0xff]) : null),
  } });
  try {
    const origin = new URL(page.url).origin, token = new URL(page.url).hash.slice(1);
    const post = (path, body, t = token) => fetch(`${origin}${path}`, { method: 'POST', headers: { 'x-souls-dashboard': t, 'content-type': 'application/json', origin }, body: JSON.stringify(body) });
    const html = await fetch(`${origin}/`);
    assert.match(html.headers.get('content-security-policy'), /img-src blob:;/);
    assert.equal((await post('/api/film', { soul: SOUL, record: 'r1' }, '0'.repeat(64))).status, 403);
    assert.equal((await post('/api/recordings', { soul: SOUL, on: true })).status, 200);
    assert.equal((await post('/api/film', { soul: SOUL, record: 'r1' })).status, 200);
    assert.equal((await post('/api/film', { soul: SOUL })).status, 400);
    const plain = await fetch(`${origin}/api/film`, { method: 'POST', headers: { 'x-souls-dashboard': token, 'content-type': 'text/plain', origin }, body: '{}' });
    assert.deepEqual([plain.status, (await plain.json()).code], [403, 'same-origin-json-required']);
    assert.deepEqual(calls, [['turn', SOUL, true], ['film', SOUL, 'r1']]);
    const pic = await fetch(`${origin}/api/recording?soul=${SOUL}&record=r1`, { headers: { 'x-souls-dashboard': token } });
    assert.deepEqual([pic.status, pic.headers.get('content-type')], [200, 'image/jpeg']);
    assert.equal((await fetch(`${origin}/api/recording?soul=${SOUL}&record=r2`, { headers: { 'x-souls-dashboard': token } })).status, 404);
    assert.equal((await fetch(`${origin}/api/recording?soul=${SOUL}&record=r1`)).status, 403);
  } finally { page.server.close(); page.server.closeAllConnections(); }
});
