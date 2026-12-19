// node --test apps/web/src/viewer-arrival.test.ts — #1266: one arrival progress for the bar and the light.
import test from 'node:test';
import assert from 'node:assert/strict';
import { BYTES_SHARE, FIRST_FRAME, STARTED, WORLD_DATA, arrivalFraction, heldLabel, reasonDelayMs, statusMessages } from './viewer-arrival.ts';
import { ARRIVAL_AT_MS, ARRIVAL_CATCH_MS, ARRIVAL_NOW_MS, ARRIVAL_SPAN_MS, ARRIVAL_STALE_MS, ArrivalLag, arrivalCatching } from './arrival-catching.ts';
import { STREAM_CATCHING, STREAM_NOTICE, STREAM_OUT_OF_STEP, STREAM_RELOADING } from './v2-engine/stream-health.ts';
import type { InitialWorldProgress } from './InitialWorldReadiness.ts';

const bytes = (loaded: number, total: number, known = true) => ({ loaded, total, known });
const gate = (stage: InitialWorldProgress['stage'], completed = 0, required = 0): InitialWorldProgress => ({ generation: 1, stage, required, completed, failed: [], bytesLoaded: 0, bytesTotal: null });
const at = (o: Partial<Parameters<typeof arrivalFraction>[0]>) => arrivalFraction({ card: true, bytes: bytes(0, 0, false), initial: null, arriving: true, ...o });

test('before any bytes: the steps that have happened, the code running, then the world data', () => {
  assert.equal(at({}), STARTED);
  assert.equal(at({ bytes: bytes(0, 4e6, false) }), STARTED, 'sizes only of files already started are not a total');
  assert.equal(at({ initial: gate('waiting') }), WORLD_DATA);
});

test('the download is the first share, in bytes, and moves with them', () => {
  const share = (d: number) => WORLD_DATA + (BYTES_SHARE - WORLD_DATA) * d;
  assert.equal(at({ bytes: bytes(0, 8e6) }), WORLD_DATA);
  assert.equal(at({ bytes: bytes(2e6, 8e6) }), share(0.25));
  assert.ok(Math.abs(at({ bytes: bytes(8e6, 8e6) }) - BYTES_SHARE) < 1e-9);
  assert.equal(at({ initial: gate('downloading', 3, 4) }), share(0.75), 'world parts when bytes are not known');
});

test('preparing is never 100%: it goes past the download share and stops short of the first frame', () => {
  const prep = [at({ bytes: bytes(8e6, 8e6), initial: gate('preparing', 4, 4) }), at({ bytes: bytes(1e6, 8e6), initial: gate('preparing', 4, 4) })];
  assert.ok(prep.every(f => f > BYTES_SHARE && f < FIRST_FRAME), JSON.stringify(prep));
  assert.equal(at({ initial: gate('first-frame', 4, 4) }), FIRST_FRAME);
  assert.ok(at({ initial: gate('first-frame', 4, 4) })! < 1);
});

test('100% only once the world is drawn', () => {
  assert.equal(arrivalFraction({ card: false, bytes: bytes(1, 2), initial: gate('preparing'), arriving: false }), 1);
  for (const f of [at({ bytes: bytes(9e6, 8e6) }), at({ initial: gate('preparing', 9, 4) })]) assert.ok(f! < 1, String(f));
});

test('#4691: a reader catching up replaces a showing "not available" at once; otherwise a reason waits 4 s', () => {
  // the status line's settle as ViewerFrame runs it: a reason shows reasonDelayMs after it came, given the line shown then
  const blocked = (r: string) => /stream is not available/.test(r);
  const run = (steps: [number, string | null][]) => {
    let shown: string | null = null, due: { at: number; reason: string } | null = null;
    const seen: [number, string | null][] = [[0, null]];
    for (let t = 0, i = 0; t <= 20_000; t += 100) {
      while (i < steps.length && steps[i][0] <= t) {
        const r = steps[i++][1];
        if (!r) { shown = null; due = null; } else due = { at: t + reasonDelayMs(r, shown, blocked(r)), reason: r };
      }
      if (due && t >= due.at) { shown = due.reason; due = null; }
      if (seen.at(-1)![1] !== shown) seen.push([t, shown]);
    }
    return seen;
  };
  // the notice, then the catch-up's words: "Catching up" at once, then live
  assert.deepEqual(run([[1000, STREAM_NOTICE], [5000, STREAM_CATCHING], [8700, null]]), [[0, null], [1000, STREAM_NOTICE], [5000, STREAM_CATCHING], [8700, null]]);
  // a catch-up with nothing showing still waits its 4 s: a short one never flashes, a long one shows
  assert.deepEqual(run([[1000, STREAM_CATCHING], [3000, null]]), [[0, null]]);
  assert.deepEqual(run([[1000, STREAM_CATCHING], [9000, null]]), [[0, null], [5000, STREAM_CATCHING], [9000, null]]);
  assert.equal(reasonDelayMs(STREAM_NOTICE, null, true), 0);
  assert.equal(reasonDelayMs('Reconnecting; displaying the last recorded frame.', STREAM_NOTICE, false), 4000);
});

test('#8082: with the stream notice showing, the status row reads as one message, never "Catching up" run into it', () => {
  // the row as ViewerFrame draws it: the pill, then the settled reason beside it
  const row = (pill: string, reason: string | null, lost = false) => { const m = statusMessages(pill, reason, lost); return [m.pill, m.reason].filter((x) => x !== null); };
  // a stopped world drawn from its checkpoint: the pill's word for the notice was "Catching up"
  assert.equal(heldLabel(STREAM_NOTICE), 'Catching up');
  assert.deepEqual(row(heldLabel(STREAM_NOTICE), STREAM_NOTICE), [STREAM_NOTICE]);
  // nothing drawn yet: "View unavailable" beside the notice said the same thing twice
  assert.deepEqual(row('View unavailable', STREAM_NOTICE), [STREAM_NOTICE]);
  // the stream's other notices are the one message too
  for (const n of [STREAM_CATCHING, STREAM_RELOADING, STREAM_OUT_OF_STEP]) assert.deepEqual(row(heldLabel(n), n), [n]);
  // no notice: the pill alone; another reason keeps its pill; a lost connection's pill speaks alone, as before
  assert.deepEqual(row('Live', null), ['Live']);
  const gap = 'No recording covers that moment; displaying the nearest recorded frame.';
  assert.deepEqual(row(heldLabel(gap), gap), ['Catching up', gap]);
  assert.deepEqual(row('Reconnecting…', STREAM_NOTICE, true), ['Reconnecting…']);
});

test('27 Nov: a cold arrival over an old checkpoint is catching up until it is within a few seconds of now, never for good', () => {
  const now = 1_800_000_000_000;
  assert.equal(arrivalCatching(now - 3600_000, now, 1000), true, 'an hour-old checkpoint is not Live');
  assert.equal(arrivalCatching(now - 22_000, now, 4000), true, 'nor the last 22 s it plays on through');
  assert.equal(arrivalCatching(now - ARRIVAL_NOW_MS, now, 5000), false, 'within a few seconds it is now');
  assert.equal(arrivalCatching(now - 2500, now, 5000), false, 'the page plays a little behind the world: that is Live');
  assert.equal(arrivalCatching(now - ARRIVAL_STALE_MS - 1, now, 1000), false, 'a clock far off is no catch-up');
  assert.equal(arrivalCatching(now - 3600_000, now, ARRIVAL_CATCH_MS), false, 'and the arrival is over after a minute');
});

test('N8: the pill waits for the picture to be at now, not for it to come within a few seconds of the clock', () => {
  const now = 1_800_000_000_000;
  // Verdelis Eden, 28 Nov: 6 s behind and still playing on fast to now is catching up; holding its lag, it is Live
  assert.equal(arrivalCatching(now - 5900, now, 5000, true), true, 'within a few seconds but still gaining');
  assert.equal(arrivalCatching(now - 5900, now, 5000, false), false, 'within a few seconds and holding');
  assert.equal(arrivalCatching(now - 5900, now, ARRIVAL_CATCH_MS, true), false, 'never for good');
  assert.equal(arrivalCatching(now - ARRIVAL_AT_MS, now, 5000, true), false, 'and within 5 s it is at now, though the clock still eases in');
  const fast = new ArrivalLag();
  const seen = [0, 250, 500, 750, 1000, 1250].map((t) => fast.gaining(t, 8000 - t));  // the lag falls 1 s a second
  assert.deepEqual(seen, [false, false, false, false, true, true], 'gaining once seen for a span');
  const held = new ArrivalLag();
  const steady = [0, 400, 800, 1200, 1600, 2000].map((t, i) => held.gaining(t, 2000 + (i % 2) * 100));  // a picture at the clock's pace
  assert.deepEqual(steady, [false, false, false, false, false, false]);
  const sparse = new ArrivalLag();  // a render a while after the last: the lag fell over the time between
  sparse.gaining(0, 9000);
  assert.equal(sparse.gaining(3 * ARRIVAL_SPAN_MS, 5500), true);
  assert.equal(sparse.gaining(4 * ARRIVAL_SPAN_MS, 5450), false, 'and holding since');
});
