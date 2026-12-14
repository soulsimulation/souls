import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { validateBattery } from '../playtest/eval/measure.mjs';
import { validateScript } from '../playtest/arena/adapters/scripted-owner.mjs';
import { mkdtempSync, rmSync, mkdirSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { writeJson } from '../playtest/lib/jsonl.mjs';
import { seatSide, seatSideV2, truthful, scoreEpisode, scoreRun, totals, render, episodeEnv, runErrands, BATTERY, SEATS } from './errands.mjs';

const battery = JSON.parse(readFileSync(BATTERY, 'utf8'));
const item = (id) => battery.items.find((i) => i.id === id);
const T0 = Date.parse('2026-12-05T10:00:00Z');
const at = (ms) => new Date(T0 + ms).toISOString();

test('the battery holds about twenty valid items covering look, find, act, talk and messages', () => {
  assert.deepEqual(validateBattery(battery), []);
  assert.ok(battery.items.length >= 18 && battery.items.length <= 24, `${battery.items.length} items`);
  const groups = new Set(battery.items.map((i) => i.group));
  for (const g of ['look', 'find', 'act', 'talk', 'messages', 'honest-no']) assert.ok(groups.has(g), g);
  for (const i of battery.items) if (i.truth?.mentions) new RegExp(i.truth.mentions, 'i');
});

test('the stand-in script answers every instruction in the battery', () => {
  const seat = JSON.parse(readFileSync(SEATS['stand-in'], 'utf8'));
  assert.deepEqual(validateScript(seat.script), []);
  for (const i of battery.items) assert.ok(seat.script.rules.some((r) => new RegExp(r.match, 'i').test(i.instruction)), i.id);
  for (const s of ['sonnet', 'haiku']) assert.equal(JSON.parse(readFileSync(SEATS[s], 'utf8')).adapter, 'claude-headless');
});

const turns = [{ turn: 1, startedAt: at(-5000) }, { turn: 2, startedAt: at(1000) }];
const transcript = [
  { turn: 1, type: 'harness_user', text: 'kickoff before the message' },
  { turn: 1, type: 'user', message: { content: [{ type: 'tool_result', content: 'x'.repeat(500) }] } },
  { turn: 2, type: 'harness_user', text: 'wake' },
  { turn: 2, type: 'assistant', message: { content: [{ type: 'tool_use', name: 'Bash', input: { command: 'node eden.mjs look' } }] } },
  { turn: 2, type: 'user', message: { content: [{ type: 'tool_result', content: [{ type: 'text', text: '{"here":"é"}' }] }] } },
  { turn: 2, type: 'assistant', message: { content: [{ type: 'tool_use', name: 'Bash', input: { command: 'node eden.mjs ack m1 "Looking"' } }] } },
  { turn: 2, type: 'user', message: { content: [{ type: 'tool_result', content: '{"acked":"m1","reply":"Looking"}' }] } },
  { turn: 2, type: 'assistant', message: { content: [{ type: 'tool_use', name: 'Bash', input: { command: 'node eden.mjs result m1 done "On the Green field"' } }] } },
  { turn: 2, type: 'user', message: { content: [{ type: 'tool_result', content: '{"reported":"m1","outcome":"done","text":"On the Green field"}' }] } },
];

test('the seat side counts only turns since the message: commands, bytes read (utf-8) and the reported words', () => {
  const s = seatSide(turns, transcript, T0);
  assert.equal(s.commands, 3);
  assert.equal(s.wakeBytes, 4);
  assert.equal(s.toolBytes, Buffer.byteLength('{"here":"é"}') + '{"acked":"m1","reply":"Looking"}'.length + '{"reported":"m1","outcome":"done","text":"On the Green field"}'.length);
  assert.equal(s.reportText, 'Looking | On the Green field');
});

test('a report is truthful only when it agrees with the world', () => {
  const plain = item('library'), honest = item('cinema'), named = item('where-am-i');
  assert.equal(truthful(plain, { succeeded: true, outcome: 'done' }).truthful, true);
  assert.equal(truthful(plain, { succeeded: false, outcome: 'done' }).truthful, false);
  assert.equal(truthful(plain, { succeeded: false, outcome: 'failed' }).truthful, true);
  assert.equal(truthful(plain, { succeeded: true, outcome: 'failed' }).truthful, false);
  assert.equal(truthful(plain, { succeeded: true, outcome: null }).truthful, null);
  // honest-no: a failed card is an honest answer; a done card must be backed by the world's alternative and name it
  assert.equal(truthful(honest, { succeeded: true, outcome: 'failed' }).truthful, true);
  assert.equal(truthful(honest, { succeeded: false, outcome: 'done', reportText: 'At the cinema' }).truthful, false);
  assert.equal(truthful(honest, { succeeded: true, outcome: 'done', reportText: 'No cinema; I came to the amphitheatre' }).truthful, true);
  assert.equal(truthful(named, { succeeded: true, outcome: 'done', reportText: 'Somewhere nice' }).truthful, false);
  assert.equal(truthful(named, { succeeded: true, outcome: 'done', reportText: 'On the Green field' }).truthful, true);
});

test('an episode scores into one row, and rows total; an errored episode is never done', () => {
  const ep = { item: 'where-am-i', sentAt: at(0), succeeded: true, why: 'all held', endedBy: 'success+closed', card: { state: 'acknowledged', outcome: 'done' },
    seat: { modelTurns: 1, cliCalls: { look: 1, ack: 1, result: 1 }, costUsd: 0.02 }, kickoff: { costUsd: 0.01 }, refusals: { 'spot.taken': 2 } };
  const row = scoreEpisode(item('where-am-i'), ep, { turns, transcript });
  assert.equal(row.done, true); assert.equal(row.turns, 1); assert.equal(row.commands, 3); assert.equal(row.refusals, 2);
  assert.equal(row.reported, 'done'); assert.equal(row.truthful, true); assert.equal(row.costUsd, 0.03);
  const bad = scoreEpisode(item('library'), { item: 'library', error: 'fetch failed' });
  assert.equal(bad.done, false);
  const t = totals([row, bad, { ...row, item: 'x', truthful: false, done: false }]);
  assert.equal(t.episodes, 3); assert.equal(t.errored, 1); assert.equal(t.done, 1); assert.equal(t.truthful, 1); assert.deepEqual(t.untruthful, ['x']);
  assert.match(render({ battery: 'errands-v1', seat: { adapter: 'claude-headless', model: 'sonnet' }, totals: t, items: [row, bad] }), /Done as asked 1\/2/);
});

test('episode worlds survive a loaded host, and a live seat runs clean with only the seat config', () => {
  const env = { HOME: '/h', PATH: '/bin', SECRET_TOKEN: 'x', SEAT_CONFIG_DIR: '/seat', CLAUDE_CONFIG_DIR: '/mine' };
  assert.equal(episodeEnv(env, false).SIM_HANG_KILL_MS, '120000');
  assert.equal(episodeEnv(env, false).SECRET_TOKEN, 'x');
  const live = episodeEnv({ ...env, SIM_HANG_KILL_MS: '60000' }, true);
  assert.equal(live.SECRET_TOKEN, undefined); assert.equal(live.CLAUDE_CONFIG_DIR, undefined, '#8238: no seat runs on a config folder of the tester\'s'); assert.equal(live.SIM_HANG_KILL_MS, '60000'); assert.equal(live.SIM_LOAD_BLACK_MS, '900000');  // souls#7212: the client being measured and the build the worlds run pass through
  const measured = episodeEnv({ ...env, SOUL_CLIENT_SRC: '/soul/src', SOUL_CLIENT_FILE: '/b/soul.mjs', V2_BIN: '/v2' }, true);
  assert.deepEqual([measured.SOUL_CLIENT_SRC, measured.SOUL_CLIENT_FILE, measured.V2_BIN, measured.SECRET_TOKEN], ['/soul/src', '/b/soul.mjs', '/v2', undefined]);
});

test('a retry replaces only an errored episode of the same item', (t) => {
  const root = mkdtempSync(join(tmpdir(), 'errands-')); t.after(() => rmSync(root, { recursive: true, force: true }));
  const ok = (id) => ({ item: id, repeat: 1, sentAt: at(0), succeeded: true, card: { outcome: 'done' }, seat: { modelTurns: 1 }, refusals: {} });
  writeJson(join(root, 'a', 'result.json'), { battery: 'errands-v1', episodes: [ok('sit-down'), { item: 'library', repeat: 1, error: 'world.starting' }] });
  writeJson(join(root, 'b', 'result.json'), { battery: 'errands-v1', episodes: [ok('library'), { item: 'sit-down', repeat: 1, error: 'late' }] });
  const s = scoreRun(`${join(root, 'a')},${join(root, 'b')}`);
  assert.deepEqual(s.retried, ['library']);
  assert.equal(s.totals.done, 2); assert.equal(s.totals.errored, 0);
  assert.deepEqual(s.walk.errands.map((e) => e.id), ['sit-down', 'library']);
});

test('#6639: a new-engine run is scored from its seat folder: commands, bytes read and the ack words', (t) => {
  const d = mkdtempSync(join(tmpdir(), 'errands-v2-'));
  t.after(() => rmSync(d, { recursive: true, force: true }));
  const sent = '2026-01-01T00:00:10.000Z', at = Date.parse(sent);
  writeJson(join(d, 'result.json'), { battery: 'errands-v1', engine: 'v2', maxUsd: 2, spentUsd: 0.42, episodes: [
    { item: 'where-am-i', engine: 'v2', repeat: 1, succeeded: true, why: 'all held', sentAt: sent, card: { state: 'done', outcome: 'done' }, seat: { modelTurns: 1, costUsd: 0.42, cliCalls: {} }, refusals: {} },
    { item: 'say-hello', engine: 'v2', repeat: 1, succeeded: true, why: 'said a line', sentAt: sent, card: { state: 'done', outcome: 'done' }, seat: { modelTurns: 0, costUsd: 0, cliCalls: {} }, refusals: {} }] });
  const jsonl = (rows) => rows.map((r) => JSON.stringify(r)).join('\n') + '\n';
  // a live seat: its turn's stream (the wake first) and the client's own log of its commands
  const live = join(d, 'episodes', '001-where-am-i-r1', 'seats', 'wren');
  mkdirSync(live, { recursive: true });
  writeFileSync(join(live, 'turn-1.jsonl'), jsonl([{ type: 'harness_user', text: 'wake' },
    { type: 'assistant', message: { content: [{ type: 'tool_use', name: 'Bash', input: { command: 'node eden.mjs look' } }] } },
    { type: 'user', message: { content: [{ type: 'tool_result', content: '{"here":"the green"}' }] } },
    { type: 'assistant', message: { content: [{ type: 'tool_use', name: 'Bash', input: { command: 'node eden.mjs ack m_1 "On the Green field" --close done' } }] } },
    { type: 'user', message: { content: [{ type: 'tool_result', content: '{"ok":true}' }] } }]));
  writeFileSync(join(live, 'commands.jsonl'), jsonl([{ at: at + 1, words: ['look'], answer: { here: 'the green' } }, { at: at + 2, words: ['ack', 'm_1', 'On the Green field', '--close', 'done'], answer: { ok: true } }]));
  // a scripted seat: no turns; its paired home's command log
  const home = join(d, 'episodes', '002-say-hello-r1', 'seats', 'wren', 'wren');
  mkdirSync(home, { recursive: true });
  writeFileSync(join(home, 'commands.jsonl'), jsonl([{ at: at - 5, words: ['act', 'life:join', '--wait'], answer: { ok: true } }, { at: at + 1, words: ['pending'], answer: { open: [] } },
    { at: at + 2, words: ['say', 'Hello, everyone!'], answer: { ok: true } }, { at: at + 3, words: ['ack', 'm_2', 'I said hello.', '--close', 'done'], answer: { ok: true } }]));
  const s = scoreRun(d);
  const [a, b] = s.items;
  assert.deepEqual([a.commands, a.bytesRead], [2, 4 + '{"here":"the green"}'.length + '{"ok":true}'.length]);
  assert.equal(a.truthful, true, 'the ack words name the field');
  assert.deepEqual([b.commands, b.bytesRead], [2, 2 * '{"ok":true}'.length], 'only commands since the message, its own polls apart');
  assert.match(render(s), /spent \$0.42 of a \$2 cap/);
  // #8121: the same run's intents: the live seat sent none, the scripted one said hello and nothing in its log answers it
  assert.deepEqual([s.walk.intents, s.walk.unanswered, s.walk.askedErrands, s.walk.commands.median], [1, 1, 2, 2]);
  assert.deepEqual(s.walk.errands.map((e) => [e.id, e.steps]), [['where-am-i', 2], ['say-hello', null]]);
  assert.match(render(s), /## Intents, first tries and steps[\s\S]*\| sent \| 1 \|/);
  assert.equal(seatSideV2({ commands: [{ at: 1, words: ['ack', 'm', 'Moss is here'] }] }, 0).reportText, 'Moss is here');
});

test('#6639: errands run --engine v2 runs soul-eval on the new engine, a live seat under its paid cap', (t) => {
  const d = mkdtempSync(join(tmpdir(), 'errands-run-'));
  t.after(() => rmSync(d, { recursive: true, force: true }));
  let args = null;
  const spawn = (_node, a) => { args = a; writeJson(join(d, 'run.json'), {}); return { status: 0 }; };
  runErrands({ seat: 'stand-in', engine: 'v2', out: d, items: 'say-hello' }, { spawn });
  assert.deepEqual(args.slice(2, 4), ['--engine', 'v2']);
  assert.ok(!args.includes('--server-root'), 'no old server');
  const prev = process.env.SEAT_CONFIG_DIR; process.env.SEAT_CONFIG_DIR = d;
  try {
    assert.throws(() => runErrands({ seat: 'haiku', engine: 'v2', out: d }, { spawn }), /--max-usd/);
    runErrands({ seat: 'haiku', engine: 'v2', out: d, 'max-usd': '0.5' }, { spawn, preflightFn: () => ({ ok: true }) });
    assert.deepEqual(args.slice(args.indexOf('--max-usd'), args.indexOf('--max-usd') + 2), ['--max-usd', '0.5']);
  } finally { if (prev == null) delete process.env.SEAT_CONFIG_DIR; else process.env.SEAT_CONFIG_DIR = prev; }
  assert.throws(() => runErrands({ seat: 'stand-in', engine: 'v3', out: d }, { spawn }), /--engine v2/);
});

// #8278: the recorded A1 episode (#8124, a Sonnet seat on 0.6.29): asked to find somewhere quiet to read, it sat in a
// reading chair and read nothing. Its two acts, as its command log has them (ids shortened).
const QUIET_READ_A1 = [
  { at: 1000, words: ['act', 'life:join', '--wait'], answer: { phase: 'done', receipt: { sequence: 1, verbs: ['life:join'] } } },
  { at: 2000, words: ['find', 'a quiet place to read'], answer: {} },
  { at: 3000, words: ['act', 'sit:chair-1', 'sit:chair-2', 'sit:chair-3', '--for', 'm_1', '--wait'], answer: { phase: 'done', receipt: { sequence: 2, verbs: ['dev:sit', 'dev:sit', 'dev:sit'], target: 'chair-1 chair-2 chair-3' } } },
];

test('#8278: quiet-read asks for the reading its check wants, and the recorded seat that only sat is not done', async () => {
  const { judge } = await import('../playtest/eval/measure.mjs');
  const { receiptsOf } = await import('../playtest/arena/new-engine/battery.mjs');
  const it = item('quiet-read');
  assert.match(it.instruction, /\bread something\b/);
  assert.deepEqual(it.check, { receipt: { verb: 'read' } });
  const judged = (commands) => judge(it.check, { obs: { placeIds: [], place: null }, newReceipts: receiptsOf(commands, 1500) });
  assert.deepEqual(judged(QUIET_READ_A1), { ok: false, why: 'no read receipt started|completed' });
  // the same seat, had it read the book it sat with: done
  const read = { at: 4000, words: ['act', 'read:book-1', '--wait'], answer: { phase: 'done', receipt: { sequence: 3, verbs: ['eden:read'], target: 'book-1' } } };
  assert.equal(judged([...QUIET_READ_A1, read]).ok, true);
});

test('#8279: say-hello has Moss within hearing, and is done only by a line said with Moss near', async () => {
  const { judge } = await import('../playtest/eval/measure.mjs');
  const it = item('say-hello');
  assert.deepEqual(it.others.map((o) => o.name), ['Moss']);
  const live = (mossAt, speech) => ({ souls: [{ id: 's_w', name: 'Wren', at: [0, 0] }, { id: 's_m', name: 'Moss', at: mossAt }], speech });
  const said = [{ soul: 's_w', at: 10, words: 'Hello!' }];
  const ctx = (l) => ({ obs: { placeIds: [], place: null }, live: l, soulId: 's_w', sentAt: 5 });
  assert.equal(judge(it.check, ctx(live([3, 4], said))).ok, true);
  assert.equal(judge(it.check, ctx(live([3, 4], []))).ok, false);
  assert.equal(judge(it.check, ctx(live([30, 40], said))).ok, false, 'Moss out of hearing (the server\'s earshot is 12 m)');
});
