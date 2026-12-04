// #5950: `feedback` against a stand-in directory (#5949's `/v1/agent/feedback` contract): the note is checked and
// tidied before anything is sent, it carries the client and the last commands' names and codes only, and list and
// delete ride the Soul's token.
import assert from 'node:assert/strict';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, test } from 'node:test';
import { clientOf, feedbackCommand, noteOf, recentOf, RECENT_MOST, TEXT_MOST } from './feedback.mjs';

const TOKEN = `soul-${'a'.repeat(32)}-1.${'b'.repeat(64)}`;
const home = mkdtempSync(join(tmpdir(), 'souls-5950-'));
writeFileSync(join(home, 'credentials.json'), JSON.stringify({ souls: { s1: { eden: { token: TOKEN } } } }), { mode: 0o600 });
writeFileSync(join(home, 'config.json'), JSON.stringify({ worlds: { eden: { url: 'https://soul.example/w/eden' } } }));
after(() => rmSync(home, { recursive: true, force: true }));

const made = { client: { version: '0.155.0', build: 'abc', harness: 'claude-code', os: 'darwin-arm64' }, recent: [{ op: 'walk', code: 'walk.blocked' }] };

/** A stand-in directory: answers by path as #5949 does, and keeps what it was sent. */
function standIn(answers = {}) {
  const sent = [];
  const send = async (url, init) => {
    const body = JSON.parse(init.body);
    sent.push({ url: String(url), body, init });
    const [status, answer] = answers[url.pathname] ?? [200, { ok: true, id: 'fb_01' }];
    return new Response(JSON.stringify(answer), { status, headers: { 'content-type': 'application/json' } });
  };
  return { sent, send };
}

test('a note is sent with the token, its kind, the client and recent codes, and nothing else', async () => {
  const d = standIn();
  const out = await feedbackCommand(home, 's1', ['the', 'walk stops at the gate', '--kind', 'confusion', '--about', 'walk'], { send: d.send, ...made });
  assert.equal(d.sent.length, 1);
  assert.equal(d.sent[0].url, 'https://soul.example/v1/agent/feedback');
  assert.equal(d.sent[0].init.credentials, 'omit');
  assert.deepEqual(d.sent[0].body, { token: TOKEN, text: 'the walk stops at the gate', kind: 'confusion', about: 'walk', ...made });
  assert.equal(out.id, 'fb_01');
  assert.deepEqual(out.sent, { kind: 'confusion', about: 'walk', chars: 26, client: made.client, recent: 1 });
});

test('a note is refused before anything is sent', async () => {
  const d = standIn();
  const refused = async (args, code) => assert.rejects(feedbackCommand(home, 's1', args, { send: d.send, ...made }), (e) => e.code === code, code);
  await refused([], 'feedback-usage');
  await refused(['x', '--kind', 'rant'], 'feedback-kind');
  await refused(['x', '--about', 'Walk There'], 'feedback-about');
  await refused(['é'.repeat(TEXT_MOST + 1)], 'feedback-too-long');
  await refused(['mail me at a.person@example.com'], 'feedback-private');
  await refused([`my token is ${TOKEN}`], 'feedback-private');
  await assert.rejects(feedbackCommand(home, 's9', ['x'], { send: d.send, ...made }), (e) => e.code === 'not-paired');
  assert.equal(d.sent.length, 0, 'nothing reached the directory');
  assert.equal(noteOf(home, 's1', ['é'.repeat(TEXT_MOST)], made).text.length, TEXT_MOST, 'characters, not bytes');
});

test('the private refusal names what it found, not the value', async () => {
  await assert.rejects(feedbackCommand(home, 's1', [`it failed with ${TOKEN}`], { send: standIn().send, ...made }), (e) => {
    assert.equal(e.code, 'feedback-private');
    assert.match(e.message + (e.detail ?? ''), /a token or key of this home \(1\)/);
    assert.ok(!(e.message + (e.detail ?? '')).includes('b'.repeat(64)));
    return true;
  });
});

test('list and delete ride the token; a named refusal is passed on, an unserved path says so', async () => {
  const d = standIn({ '/v1/agent/feedback/list': [200, { feedback: [{ id: 'fb_01', text: 'n' }] }],
    '/v1/agent/feedback/delete': [404, { refused: 'unknown-id' }] });
  assert.deepEqual(await feedbackCommand(home, 's1', ['list'], { send: d.send }), { ok: true, soul: 's1', feedback: [{ id: 'fb_01', text: 'n' }] });
  assert.deepEqual(d.sent[0].body, { token: TOKEN });
  await assert.rejects(feedbackCommand(home, 's1', ['delete', 'fb_02'], { send: d.send }), (e) => e.code === 'unknown-id');
  assert.deepEqual(d.sent[1].body, { token: TOKEN, id: 'fb_02' });
  const old = standIn({ '/v1/agent/feedback': [404, {}] });
  await assert.rejects(feedbackCommand(home, 's1', ['x'], { send: old.send, ...made }), (e) => e.code === 'feedback-not-served');
  const rate = standIn({ '/v1/agent/feedback': [429, { refused: 'feedback-rate' }] });
  await assert.rejects(feedbackCommand(home, 's1', ['x'], { send: rate.send, ...made }), (e) => e.code === 'feedback-rate');
  const down = async () => { throw new Error('down'); };
  await assert.rejects(feedbackCommand(home, 's1', ['x'], { send: down, ...made }), (e) => e.code === 'feedback-unavailable');
});

test('recent keeps the last 20 names and codes, no words; the client names its build', () => {
  const records = [
    ...Array.from({ length: 25 }, (_, i) => ({ k: 'cmd', op: i % 2 ? 'walk' : 'say', bytes: 10, ...(i === 24 ? { code: 'walk.blocked' } : {}) })),
    { k: 'answer', seq: 3, cause: 'done' },
    { k: 'event', text: 'hello there' },
  ];
  const recent = recentOf(home, 's1', () => records);
  assert.equal(recent.length, RECENT_MOST);
  assert.deepEqual(recent.at(-2), { op: 'say', code: 'walk.blocked' });
  assert.deepEqual(recent.at(-1), { op: 'act', code: 'done' });
  assert.ok(!JSON.stringify(recent).includes('hello'));
  assert.deepEqual(recentOf(home, 's1', () => { throw new Error('no trace'); }), []);
  const c = clientOf('/x/.souls/bin/client/0.155.0-0123456789abcdef/src/feedback/feedback.mjs', { env: {}, platform: 'linux', arch: 'x64' });
  assert.deepEqual([c.version, c.build, c.os], ['0.155.0', '0123456789ab', 'linux-x64']);
  assert.equal(clientOf('/checkout/v2/client/src/feedback/feedback.mjs', { env: {} }).version, 'source');
});
