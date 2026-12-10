// #6893: the page's pointer reads against a stream that names a part every half second, a steady lag after its end.
import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { LATE_PART_MS } from '../bridge.ts';
import { POLL_MS, PollDue, RETRY_MS, type DuePointer } from './poll-due.ts';

const PERIOD_US = 500_000, ANCHOR_WALL = 1_000_000, LAG_MS = 140;
// Part k covers [k·P, (k+1)·P) and is named LAG_MS (± a few ms, as the stream's own cut and syncs vary) after it ends.
const namedAt = (k: number) => ANCHOR_WALL + (k + 1) * PERIOD_US / 1000 + LAG_MS + ((k * 7) % 5) - 2;
const pointerAt = (now: number): DuePointer & { newest: number | null } => {
  let newest: number | null = null;
  for (let k = 0; namedAt(k) <= now; k++) newest = k;
  return { newest, newestTo: newest === null ? null : (newest + 1) * PERIOD_US, period: PERIOD_US, anchorWorld: 0, anchorWallMs: ANCHOR_WALL };
};
/** A reader for `ms` from `start`, as the worker reads: the fixed POLL_MS poll, and with `due` a read when the next
 *  part is due (and while it is late), the fixed poll passing over a tick within POLL_MS of one; the gaps between the
 *  parts' arrivals, and the reads. */
function read(start: number, ms: number, due?: PollDue) {
  const arrivals: number[] = [];
  let newest: number | null = null, reads = 0, at: number | null = null, dueRead = -Infinity, p = pointerAt(start);
  for (let now = start; now < start + ms; now++) {
    const timer = at !== null && now >= at, poll = (now - start) % POLL_MS === 0 && now - dueRead >= POLL_MS;
    if (!timer && !poll) continue;
    if (timer) { dueRead = now; at = null; }
    p = pointerAt(now); reads++;
    if (p.newest !== null && (newest === null || p.newest > newest)) {
      if (newest !== null) due?.arrived(p, now);
      for (let k = (newest ?? p.newest - 1) + 1; k <= p.newest; k++) arrivals.push(now);
      newest = p.newest;
    }
    const inMs = due?.dueIn(p, now) ?? null;
    at = inMs === null ? null : now + inMs;
  }
  return { gaps: arrivals.slice(1).map((a, i) => a - arrivals[i]!), reads };
}

test('#6893: a fixed 250 ms read finds parts named on time up to 750 ms apart when their lag sits on a read', () => {
  // the reads fall just around the parts' naming: each part's few ms decide which read finds it
  const fixed = read(ANCHOR_WALL + 640, 60_000);
  assert.ok(fixed.gaps.filter((g) => g > LATE_PART_MS).length > 10, 'the fixed poll counts parts late that were named on time');
});

test('#7644: reads when the next part is due find every part within LATE_PART_MS of the one before, and cost no more reads', () => {
  for (const offset of [0, 10, 20, 37, 120, 199, 240]) {
    const due = new PollDue();
    const fixed = read(ANCHOR_WALL + 400 + offset, 60_000);
    const timed = read(ANCHOR_WALL + 400 + offset, 60_000, due);
    assert.equal(timed.gaps.filter((g) => g > LATE_PART_MS).length, 0, `no part late (read phase ${offset} ms)`);
    assert.ok(Math.max(...timed.gaps) <= 500 + RETRY_MS, 'each part at most one retry after its time');
    assert.ok(timed.reads <= fixed.reads * 1.05, `about as many reads as the fixed poll (${timed.reads} against ${fixed.reads})`);
  }
});

test('#7644: with no part due, a still world or a part named but not yet played, the fixed poll reads', () => {
  const due = new PollDue();
  assert.equal(due.dueIn(null, 1000), null, 'no pointer yet');
  const still: DuePointer = { newestTo: 5 * PERIOD_US, period: PERIOD_US, anchorWorld: 0, anchorWallMs: ANCHOR_WALL };
  assert.equal(due.dueIn(still, ANCHOR_WALL + 3000), null, 'no part has come yet: no lag to go by');
  due.arrived(still, ANCHOR_WALL + 3000 + LAG_MS);
  const at = ANCHOR_WALL + 3500 + LAG_MS;
  assert.equal(due.dueAt(still, ANCHOR_WALL + 3000 + LAG_MS + 10), at, 'the next part is due a period after this one');
  assert.equal(due.dueIn(still, at - 490), 490, 'read when it is due');
  assert.equal(due.dueIn(still, at + 50), RETRY_MS, 'late: again every RETRY_MS');
  assert.equal(due.dueIn(still, at + 400), null, 'long overdue (a still world): the fixed poll');
  assert.equal(due.dueIn(still, at - 490, false), null, 'a part named but not yet played: the fixed poll');
});
