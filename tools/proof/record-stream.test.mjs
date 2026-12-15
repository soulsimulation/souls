// #8447: the recorder keeps the page's stream state as a take ends, so a take whose page never drew an accepted move
// shows whether the move reached the page's stream at all.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readStreamState } from '../../.claude/skills/proof/record.mjs';

test('the stream state counts what the page holds: chunks, their span, activity changes, how far it reaches and draws', () => {
  globalThis.__soulsV2 = { newestTo: 5_000_000, takes: { chunks: [
    { take: { startTick: 100, ticks: 10, changes: [[0, 'a', 'activity', 'idle'], [4, 'a', 'activity', 'reach'], [4, 'a', 'prop', 'cup']] } },
    { take: { startTick: 110, ticks: 10, changes: [[0, 'a', 'activity', 'reach'], [6, 'a', 'activity', 'idle']] } }] } };
  globalThis.__soulsEntity = { layer: { depictedTick: 118.5 } };
  try {
    // a chunk's tick-0 rows are its keyframes, not changes
    assert.deepEqual(readStreamState(), { chunks: 2, firstTick: 100, lastTick: 120, activityChanges: 2, newestTo: 5_000_000, depictedTick: 118.5 });
  } finally { delete globalThis.__soulsV2; delete globalThis.__soulsEntity; }
});

test('a page with no stream says so with empty numbers, never an error', () => {
  assert.deepEqual(readStreamState(), { chunks: 0, firstTick: null, lastTick: null, activityChanges: 0, newestTo: null, depictedTick: null });
});
