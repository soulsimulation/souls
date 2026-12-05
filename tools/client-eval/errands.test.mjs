import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { validateBattery } from '../playtest/eval/measure.mjs';
import { validateScript } from '../playtest/arena/adapters/scripted-owner.mjs';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { writeJson } from '../playtest/lib/jsonl.mjs';
import { seatSide, truthful, scoreEpisode, scoreRun, totals, render, episodeEnv, BATTERY, SEATS } from './errands.mjs';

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
  assert.equal(live.SECRET_TOKEN, undefined); assert.equal(live.CLAUDE_CONFIG_DIR, '/seat'); assert.equal(live.SIM_HANG_KILL_MS, '60000'); assert.equal(live.SIM_LOAD_BLACK_MS, '900000');
});

test('a retry replaces only an errored episode of the same item', (t) => {
  const root = mkdtempSync(join(tmpdir(), 'errands-')); t.after(() => rmSync(root, { recursive: true, force: true }));
  const ok = (id) => ({ item: id, repeat: 1, sentAt: at(0), succeeded: true, card: { outcome: 'done' }, seat: { modelTurns: 1 }, refusals: {} });
  writeJson(join(root, 'a', 'result.json'), { battery: 'errands-v1', episodes: [ok('sit-down'), { item: 'library', repeat: 1, error: 'world.starting' }] });
  writeJson(join(root, 'b', 'result.json'), { battery: 'errands-v1', episodes: [ok('library'), { item: 'sit-down', repeat: 1, error: 'late' }] });
  const s = scoreRun(`${join(root, 'a')},${join(root, 'b')}`);
  assert.deepEqual(s.retried, ['library']);
  assert.equal(s.totals.done, 2); assert.equal(s.totals.errored, 0);
});
