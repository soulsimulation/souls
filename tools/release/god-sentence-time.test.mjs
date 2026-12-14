// #8151 (tools/god-skill/e2e/god-sentence-time.mjs; tools/god-skill holds no tests, #6562): the sentence timer's pure parts: the stand-in agent's script, the message it heard, and the three times.
import test from 'node:test';
import assert from 'node:assert/strict';
import { CAFE, fill, mailOf, pick, sentenceOk, takeTimes } from '../god-skill/e2e/god-sentence-time.mjs';

test('the script fills from what earlier commands answered', () => {
  const kept = { fountain: 'e1', fx: 70, fz: 19, at: '75,28' };
  assert.equal(pick({ found: [{ id: 'e1' }] }, 'found.0.id'), 'e1');
  assert.equal(pick({}, 'found.0.id'), undefined);
  assert.equal(fill('free 9x7.5 --near {fx},{fz+9}', kept), 'free 9x7.5 --near 70,28');
  assert.equal(fill('where {fountain}', kept), 'where e1');
  assert.throws(() => fill('where {nope}', kept), /god-sentence\.unknown/);
  assert.ok(CAFE.at(-1).edit, 'the last command is the edit');
});

test('the message is the mail event, never an edit answer', () => {
  assert.equal(mailOf({ events: [{ kind: 'edit', id: 'x' }] }), null);
  assert.deepEqual(mailOf({ events: [{ kind: 'edit', id: 'x' }, { kind: 'mail', id: 'm1', text: 'a cafe' }] }), { kind: 'mail', id: 'm1', text: 'a cafe' });
  assert.equal(mailOf(null), null);
});

test('the three times come from the marks and the view socket frames', () => {
  const frames = [
    { at: 1010, frame: { sent: { id: 'm1' } } },
    { at: 1015, frame: { mail: { id: 'm1', state: 'picked' } } },
    { at: 1100, frame: { mail: { id: 'm1', state: 'read' } } },
    { at: 1500, frame: { doing: { seq: 1, verb: 'souls:edit', phase: 'sent' } } },
    { at: 1560, frame: { doing: { seq: 1, verb: 'souls:edit', phase: 'accepted' } } },
  ];
  const commands = [{ run: 'search fountain', start: 1030, end: 1140 }, { run: 'scene place cafe-corner --at 1,2', start: 1480, end: 1590, edit: true }];
  const t = takeTimes({ send: 1000, seen: 1025, commands, drawn: 2000, shown: 2900, frames });
  assert.equal(t.sendToSeenMs, 25);
  assert.equal(t.seenToEditMs, 475, 'to the edit reaching the world, not its command start');
  assert.equal(t.editToDrawnMs, 500);
  assert.equal(t.editToShownMs, 1400);
  assert.equal(t.ourMs, 1900);
  assert.equal(t.split.boxTookMs, 10);
  assert.equal(t.split.givenToAgentMs, 15);
  assert.equal(t.split.agentReadMs, 100);
  assert.equal(t.split.editAnsweredMs, 60);
  assert.deepEqual(t.split.commands[0], { run: 'search fountain', ms: 110, startAfterSeenMs: 5 });
  const missing = takeTimes({ send: 1000, seen: 1025, commands, shown: null, frames });
  assert.equal(missing.ourMs, null);
  assert.equal(sentenceOk([t], 5000), true);
  assert.equal(sentenceOk([t, missing], 5000), false);
  assert.equal(sentenceOk([t], 1000), false);
  assert.equal(sentenceOk([], 5000), false);
  assert.equal(sentenceOk([{ ...t, restored: false }], 5000), false, 'a build left standing spoils the next take');
});
