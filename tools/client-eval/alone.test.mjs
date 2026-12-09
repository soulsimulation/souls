// #7206: the counts of a Soul alone, from a command log. No world, no model.
import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { countsOf } from './alone.mjs';

test('acts, refusals by code, searches that found nothing and the longest stretch with no act', () => {
  const t0 = Date.parse('2026-12-09T10:00:00Z'), m = (min) => t0 + min * 6e4;
  const log = [
    { at: m(-1), words: ['act', 'life:join', '--wait'], answer: { ok: true, phase: 'done' } },
    { at: m(0.5), words: ['look'], answer: { ok: true } },
    { at: m(1), words: ['find', 'piano'], answer: { ok: true, found: [] } },
    { at: m(2), words: ['act', 'sit:bench-1'], answer: { ok: true, sequence: 2 } },
    { at: m(3), words: ['act', 'dance:here'], answer: { ok: false, code: 'intent.not-a-form-on-a-node' } },
    { at: m(4), words: ['act', 'sit:bench-1', '--wait'], answer: { ok: true, phase: 'done' } },
    { at: m(12), words: ['act', 'walk:pond'], answer: { ok: true, sequence: 4 } },
    { at: m(13), words: ['pending'], answer: { ok: true } },
  ];
  const c = countsOf(log, { item: 'alone', sentAt: new Date(t0).toISOString(), wallMs: 20 * 6e4, seat: { modelTurns: 1, tokensIn: 9, tokensOut: 2, costUsd: 0.1 } });
  assert.equal(c.acts, 3);
  assert.deepEqual(c.differentActs, ['sit:bench-1', 'walk:pond']);
  assert.deepEqual(c.refusals, { 'intent.not-a-form-on-a-node': 1 });
  assert.deepEqual(c.emptySearches, ['find piano']);
  assert.equal(c.longestNoActMin, 8);
  assert.equal(c.longestNoActFromMin, 4);
  assert.equal(c.commands, 6, 'the join before the message and the scheduler\'s pending are not the agent\'s');
});
