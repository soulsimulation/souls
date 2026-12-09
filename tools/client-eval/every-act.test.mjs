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
