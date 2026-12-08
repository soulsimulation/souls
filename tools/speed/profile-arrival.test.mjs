import assert from 'node:assert/strict';
import { test } from 'node:test';
import { LIVE_WAIT_MS, arrivalWindow } from './profile-arrival.mjs';

test('a Live after the card extends the arrival: its long tasks count (#5957)', () => {
  const longtasks = [[1000, 300], [9000, 1200], [20000, 2600], [40000, 5000]];
  const late = arrivalWindow({ cardDone: 11000, live: 26500 }, longtasks);
  assert.deepEqual(late, { arrivalEnd: 26500, longestTaskMs: 2600, arrivalLongtaskMs: 4100 });
  // without Live (the old tool on a slowed public load) the 2.6 s task after the card was left out
  assert.deepEqual(arrivalWindow({ cardDone: 11000 }, longtasks), { arrivalEnd: 11000, longestTaskMs: 1200, arrivalLongtaskMs: 1500 });
  // Live before the card's end: the card's end bounds it
  assert.equal(arrivalWindow({ cardDone: 11000, live: 6000 }, longtasks).arrivalEnd, 11000);
});

test('the tool waits for Live well past the 10 s steady-frame window', () => {
  assert.ok(LIVE_WAIT_MS >= 30_000);
});

test('importing the tool starts no browser and exits nothing', () => {
  assert.equal(typeof arrivalWindow, 'function');
});
