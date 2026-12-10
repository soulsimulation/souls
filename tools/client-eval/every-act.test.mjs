import { test } from 'node:test';
import assert from 'node:assert/strict';
import { judge, kindWords, markdown, summary, RULES } from './every-act.mjs';

test('kindWords: a kind as an agent says it', () => {
  assert.equal(kindWords('eden:floor_lamp'), 'floor lamp');
  assert.equal(kindWords('core:bench-seat'), 'bench seat');
});

test('judge: done, a stated rule, and each defect', () => {
  assert.deepEqual(judge({ phase: 'done' }), { result: 'done', phase: 'done' });
  assert.equal(judge({ phase: 'running' }).result, 'done');
  assert.deepEqual(judge({ hang: true }).why, 'hang');
  const rule = Object.keys(RULES)[0];
  assert.equal(judge({ phase: 'refused', code: rule, detail: 'who may: whoever holds it' }).result, 'refused');
  assert.equal(judge({ phase: 'refused', code: 'made-up-code', detail: 'x' }).why, 'unruled-refusal');
  assert.equal(judge({ phase: 'refused', code: rule }).why, 'no-usable-reason', 'a code with no detail and no try is not usable');
  assert.equal(judge({ ok: false }).why, 'no-reason');
});

test('summary and markdown: shares and defect causes', () => {
  const rows = [
    { kind: 'k:a', thing: 'a-1', act: 'x', result: 'done' },
    { kind: 'k:a', thing: 'a-1', act: 'y', result: 'refused', code: Object.keys(RULES)[0], reason: 'who may' },
    { kind: 'k:b', thing: 'b|1', act: 'z', result: 'defect', why: 'unruled-refusal', code: 'odd', reason: 'r' },
    { kind: 'k:b', thing: 'b|1', act: 'w', result: 'defect', why: 'hang', reason: 'no answer' },
  ];
  const s = summary(rows);
  assert.deepEqual([s.tries, s.kinds, s.done, s.refused, s.defect], [4, 2, 1, 1, 2]);
  assert.deepEqual(s.defectCauses, { odd: 1, hang: 1 });
  const md = markdown(rows, s);
  assert.match(md, /done 1 \(25%\), refused by a stated rule 1 \(25%\), defect 2 \(50%\)/);
  assert.match(md, /\| k:b \| b\\\|1 \| z \| defect \| odd; r \|/);
});

test('judge: a rule the client checked on the Soul\'s machine, an act offered to nobody, a link the Soul already is', async () => {
  const local = judge({ ok: false, code: 'stopped-locally', sent: false, dropped: [{ reason: 'field_differs', detail: { field: 'level', found: 3, wanted: { at_most: 2 } }, fix: { form: 'dim' } }] });
  assert.equal(local.result, 'refused');
  assert.equal(local.code, 'field_differs');
  assert.match(local.reason, /"field":"level".*fix: dim/);
  assert.equal(judge({ phase: 'refused', code: 'not-permitted', detail: 'who may: nobody: it happens on its own' }).why, 'offered-to-nobody');
  assert.equal(judge({ phase: 'refused', code: 'already_linked', detail: 'Ada (x-4) is already a eden:sleeper of bed' }, undefined, { actor: 'Ada' }).why, 'already-its-own');
  assert.equal(judge({ phase: 'refused', code: 'already_linked', detail: 'Ada (x-4) is already a eden:sleeper of bed' }, undefined, { actor: 'Bea' }).result, 'refused');
  const { heldIds } = await import('./every-act.mjs');
  assert.deepEqual(heldIds('nothing'), []);
  assert.deepEqual(heldIds([{ id: 'a-1', name: 'pie' }, { id: 'b-2' }]), ['a-1', 'b-2']);
});

test('argsFor: an agent fills a text and a part from the offer; optional ones are left out', async () => {
  const { argsFor, optionalArgs } = await import('./every-act.mjs');
  assert.deepEqual(optionalArgs('act park:x [bike=<id>] [stand=<slot>]'), ['bike', 'stand']);
  assert.deepEqual(argsFor({ usage: 'act go_to_room:x room=<part>', params: { room: { type: 'part' } } }, [{ id: 'p-1' }]), ['room=p-1']);
  // A client that lists a part's names (soul#158) gives the first of them, never a part id (#7195).
  assert.deepEqual(argsFor({ usage: 'act go_to_room:x room=<living|kitchen>', params: { room: { type: 'part', of: ['living', 'kitchen'] } } }, [{ id: 'p-1' }]), ['room=living']);
  assert.deepEqual(argsFor({ usage: 'act write:x words=<text>', params: { words: { type: 'text' } } }), ['words=hello']);
  assert.deepEqual(argsFor({ usage: 'act park:x [stand=<slot>]', params: { stand: { type: 'slot' } } }), []);
  assert.deepEqual(argsFor({ usage: 'act take_out:x thing=<id>', params: { thing: { type: 'id' } } }), []);
});

test('argDefect: an optional argument refused as missing, a part whose names nothing lists', async () => {
  const { argDefect } = await import('./every-act.mjs');
  assert.equal(argDefect('arg-missing', 'stand', 'act park:x [bike=<id>] [stand=<slot>]').why, 'optional-arg-required');
  assert.equal(argDefect('arg-type', 'room', 'act go_to_room:x room=<part>').why, 'part-names-unlisted');
  assert.equal(argDefect('arg-missing', 'drawer', 'act open:x drawer=<part>').why, 'part-names-unlisted');
  assert.deepEqual(argDefect('arg-missing', 'thing', 'act take_out:x thing=<id>'), {}, 'an id the Soul must find is a stated rule');
});

test('finish: a running act is read to its end from its receipt', async () => {
  const { finish, finalAnswer } = await import('./every-act.mjs');
  const running = { ok: true, sequence: 7, phase: 'running', stillRunning: true };
  assert.equal(judge(running).why, 'unfinished', 'still running is not done');
  assert.equal(finalAnswer(running, { receipt: { answers: [{ answer: 'accepted' }] } }), null);
  assert.equal(finalAnswer(running, { receipt: { answers: [{ answer: 'accepted' }, { answer: 'receipt' }] } }).phase, 'done');
  const refused = finalAnswer(running, { receipt: { answers: [{ answer: 'refused', reason: 'out-of-reach', detail: '2 m' }] } });
  assert.deepEqual([refused.phase, refused.code, refused.detail], ['refused', 'out-of-reach', '2 m']);
  const reads = [{ receipt: { answers: [{ answer: 'accepted' }] } }, { receipt: { answers: [{ answer: 'accepted' }, { answer: 'receipt' }] } }];
  const seat = { cli: async () => reads.shift() };
  assert.equal((await finish(seat, running, { every: 1 })).phase, 'done');
  const lasting = await finish({ cli: async () => ({ receipt: { answers: [{ answer: 'accepted' }] } }) }, running, { ms: 0 });
  assert.deepEqual([lasting.ongoing, judge(lasting).result], [true, 'done']);
  assert.equal((await finish({ cli: async () => ({ receipt: { answers: [] } }) }, running, { ms: 0 })).hang, true);
});

test('#7569: a round blocked with words is a refusal by a stated rule; without words it stays a defect', () => {
  const blocked = (detail) => ({ phase: 'refused', code: 'round-blocked', receipt: { answers: [{ answer: 'refused', reason: 'round-blocked', ...(detail ? { detail } : {}) }] } });
  assert.deepEqual(judge(blocked('in the way: street bin 9824, 0.30 m away; stopped at (1.20, 3.40) m')).result, 'refused');
  assert.equal(judge(blocked(null)).why, 'no-usable-reason');
});
