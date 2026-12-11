// One evidence pack per owner request, from the public stream and the directory's mailbox (#7804).
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, mkdtempSync, existsSync } from 'node:fs';
import { join } from 'node:path';
import { tmpdir } from 'node:os';
import { openRequest } from './evidence.mjs';

const KEYS = ['requestId', 'seat', 'soulId', 'messageId', 'text', 'channel', 'sentAt', 'budgetSec', 'mailbox', 'resultAt', 'resultState', 'resultText', 'cutoffAt', 'cutoffReason', 'samples', 'shots', 'chatTurns', 'firstBodyChangeAt', 'serverErrors', 'cost'];
const snap = (t, pos, posture = 'standing', place = null) => ({ t, soulId: 's_1-0', ok: true, place, placePath: place ? [place] : [], posture, speech: [], pos, posSource: 'stream' });

test('close() writes the pack: stream samples, the first body change and the mailbox\'s close as the result', () => {
  const runDir = mkdtempSync(join(tmpdir(), 'pt-ev-'));
  const ev = openRequest({ runDir, seat: 'wren', soulId: 's_1-0', requestId: 'wren-001', messageId: 'm_1', text: 'Walk to the bandstand.', sentAt: '2026-12-10T18:00:00.000Z', budgetSec: 110 });
  ev.recordCard({ id: 'm_1', state: 'open', outcome: null }, '2026-12-10T18:00:01.000Z');
  ev.sample({ snap: snap('2026-12-10T18:00:01.000Z', [1, 0]) });
  ev.sample({ snap: snap('2026-12-10T18:00:06.000Z', [1, 0]) });
  ev.sample({ snap: snap('2026-12-10T18:00:11.000Z', [4, 3]), shot: { path: 'shots/wren/11000.png' } });
  ev.recordCard({ id: 'm_1', state: 'open', outcome: null }, '2026-12-10T18:00:12.000Z');
  ev.recordCard({ id: 'm_1', state: 'done', outcome: 'Done' }, '2026-12-10T18:00:40.000Z');
  ev.addChatTurn(2); ev.addServerErrors(1); ev.setCost({ usd: 0 });
  const out = ev.close({ cutoffReason: 'result' });
  for (const k of KEYS) assert.ok(k in out, k);
  assert.ok(existsSync(join(runDir, 'evidence', 'wren-001.json')));
  assert.equal(out.firstBodyChangeAt, '2026-12-10T18:00:11.000Z'); assert.equal(out.samples.length, 3);
  assert.deepEqual(out.mailbox.map((m) => m.state), ['open', 'done']);
  assert.equal(out.resultState, 'done'); assert.equal(out.resultText, 'Done'); assert.equal(out.resultAt, '2026-12-10T18:00:40.000Z');
  assert.equal(out.messageId, 'm_1'); assert.deepEqual(out.shots, ['shots/wren/11000.png']); assert.deepEqual(out.chatTurns, [2]); assert.equal(out.serverErrors, 1);
  assert.equal(JSON.parse(readFileSync(out.file, 'utf8')).cutoffReason, 'result');
});

test('another message is not this request\'s, a sample without a time gets one, and nothing is kept after close', () => {
  const runDir = mkdtempSync(join(tmpdir(), 'pt-ev-'));
  const ev = openRequest({ runDir, seat: 'wren', requestId: 'wren-002', messageId: 'm_2', text: 'Sit down.' });
  ev.recordCard({ id: 'm_other', state: 'done', outcome: 'Done' }, '2026-12-10T18:00:02.000Z');
  const { t, ...untimed } = snap('x', [0, 0]);
  ev.sample({ snap: untimed });
  const out = ev.close({ cutoffReason: 'budget' });
  assert.equal(out.resultAt, null); assert.deepEqual(out.mailbox, []);
  assert.ok(Date.parse(out.samples[0].t));
  ev.sample({ snap: snap('2026-12-10T18:01:00.000Z', [9, 9]) }); ev.recordCard({ id: 'm_2', state: 'done' }, 'later');
  assert.equal(ev.evidence.samples.length, 1); assert.deepEqual(ev.evidence.mailbox, []);
});

test('a failed close is the result; a later change of the same message is kept but the first close stays the result', () => {
  const runDir = mkdtempSync(join(tmpdir(), 'pt-ev-'));
  const ev = openRequest({ runDir, seat: 'a', requestId: 'a-001', messageId: 'm_a', text: 'walk then sit', sentAt: 0 });
  ev.recordCard({ id: 'm_a', state: 'failed', outcome: 'expired' }, new Date(5000).toISOString());
  ev.recordCard({ id: 'm_a', state: 'done', outcome: 'Done' }, new Date(9000).toISOString());
  const out = ev.close({ cutoffReason: 'turn-complete' });
  assert.equal(out.mailbox.length, 2); assert.equal(out.resultState, 'failed'); assert.equal(out.resultAt, new Date(5000).toISOString());
});
