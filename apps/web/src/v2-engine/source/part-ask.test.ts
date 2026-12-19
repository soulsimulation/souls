// #8089: when the next part is asked for by its number (part-ask.ts), on a clock the test keeps. asking.test.ts runs the
// page's worker with it.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { EARLY_MS, GOOD, GOOD_MS, LOOK_FROM, LOOK_TO, OVER_MS, PartAsk, SHIFTED, START_MS, UNSURE, WAITS, type AskPointer } from './part-ask.ts';

const HALF = 500_000, WALL = 1_900_000_000_000;
/** The pointer when its newest part is the `n`th half second; world time 0 fell at WALL. */
const at = (n: number, quiet: number | null = null): AskPointer => ({ newestTo: n * HALF, period: HALF, anchorWorld: 0, anchorWallMs: WALL, quietUntil: quiet });
/** The middle of the random spread: waits exactly as listed. */
const mid = () => 0.5;
const end = (n: number) => WALL + n * 500;

test('with no pointer read that named a part, nothing is asked for', () => {
  assert.equal(new PartAsk(mid).at(at(10), end(10) + 100), null);
});

test('the first ask is 40 ms past the least lag a pointer read has shown', () => {
  const a = new PartAsk(mid, 0);
  a.named(at(10), end(10) + 300);
  assert.equal(a.at(at(10), end(10) + 300), end(11) + 300 + START_MS);
  a.named(at(12), end(12) + 180);
  assert.equal(a.at(at(12), end(12) + 180), end(13) + 180 + START_MS, 'a lower one brings it down');
  a.named(at(13), end(13) + 400);
  assert.equal(a.at(at(13), end(13) + 400), end(14) + 180 + START_MS, 'a higher one does not move it');
});

test('eight in a row got first time take 5 ms off; an early one adds 20, at most 200 over the least', () => {
  const a = new PartAsk(mid, 0);
  a.named(at(0), end(0) + 100);
  const lag = (n: number) => a.at(at(n), end(n) + 150)! - end(n + 1);
  for (let n = 1; n < GOOD; n++) a.got();
  assert.equal(lag(GOOD), 100 + START_MS);
  a.got();
  assert.equal(lag(GOOD), 100 + START_MS - GOOD_MS);
  a.missed(end(9) + 150);
  a.got();
  assert.equal(lag(9), 100 + START_MS - GOOD_MS + EARLY_MS);
  for (let k = 0; k < 20; k++) { a.missed(end(9) + 150); a.got(); if (k % 5 === 4) a.got(); }
  assert.equal(lag(9), 100 + OVER_MS);
  assert.equal(a.early, 21);
});

test('until the first part that is not there, each that is takes 20 ms off: a second-old pointer\'s lag is soon found', () => {
  const a = new PartAsk(mid);
  a.named(at(0), end(0) + 900);
  for (let n = 0; n < 10; n++) a.got();
  assert.equal(a.at(at(10), end(10) + 800)! - end(11), 900 + START_MS - 10 * 20 - GOOD_MS);
  a.missed(end(11) + 735);
  a.got();
  a.got();
  assert.equal(a.at(at(11), end(11) + 800)! - end(12), 900 + START_MS - 10 * 20 - GOOD_MS + EARLY_MS, 'then no more');
});

test('a part not there is asked for again after 60, 120, 240 and 480 ms, each varied by a fifth, then no more until the pointer names a new one', () => {
  for (const [random, f] of [[mid, 1], [() => 0, 0.8], [() => 1, 1.2]] as const) {
    const a = new PartAsk(random);
    a.named(at(10), end(10) + 100);
    let now = a.at(at(10), end(10) + 100)!, asks = 1;
    a.missed(now);
    for (const w of WAITS) {
      const next = a.at(at(10), now)!;
      assert.ok(Math.abs(next - now - w * f) < 1e-3);
      now = next;
      asks++;
      a.missed(now);
    }
    assert.equal(asks, 5);
    assert.equal(a.at(at(10), now), null);
    assert.equal(a.going, false);
    a.named(at(11), now + 50);
    assert.notEqual(a.at(at(11), now + 50), null);
  }
});

test('a still world, or one whose newest part is 1.5 s old, is asked for nothing, by a clock that is wrong too', () => {
  for (const skew of [0, 7000, -7000]) {
    const a = new PartAsk(mid);
    a.named(at(10), end(10) + 100 + skew);
    assert.notEqual(a.at(at(10), end(10) + 1500 + skew), null, 'still within three periods');
    assert.equal(a.at(at(10), end(10) + 1600 + skew), null);
    assert.equal(a.at(at(10, 11 * HALF), end(10) + 200 + skew), null, 'quiet for all of the next half second');
    assert.notEqual(a.at(at(10, 10 * HALF + 400_000), end(10) + 500 + skew), null, 'quiet for part of the next half second: it may still have something in it');
  }
});

test('a pointer that says quiet ends the asks for a part that was not there', () => {
  const a = new PartAsk(mid);
  a.named(at(10), end(10) + 100);
  a.missed(end(11) + 140);
  assert.equal(a.at(at(10, 11 * HALF), end(11) + 150), null);
});

test('a part due further off than two periods is not waited for: the anchor or the clock moved', () => {
  const a = new PartAsk(mid);
  a.named(at(10), end(10) + 100);
  assert.equal(a.at(at(10), end(10) - 4000), null);
});

test('asks that keep being early make it learn the lag again from the pointer', () => {
  const a = new PartAsk(mid);
  a.named(at(10), end(10) + 100);
  for (let k = 0; k < SHIFTED; k++) a.missed(end(11) + 140 + k);
  assert.equal(a.at(at(10), end(11)), null);
  a.named(at(12), end(12) + 1200);
  assert.equal(a.at(at(12), end(12) + 1200), end(13) + 1200 + START_MS, 'and not from the old ones');
});

test('a new generation: the lag holds, and a part that was not there is left behind', () => {
  const a = new PartAsk(mid, 0);
  a.named(at(10), end(10) + 100);
  a.missed(end(11) + 140);
  a.crossed();
  assert.equal(a.at(at(11), end(11) + 200), end(12) + 100 + START_MS + EARLY_MS);
});

test('the safety net: off for good, counted once', () => {
  const a = new PartAsk(mid);
  a.named(at(10), end(10) + 100);
  a.fallback();
  a.fallback();
  a.named(at(11), end(11) + 100);
  assert.equal(a.at(at(11), end(11) + 100), null);
  assert.equal(a.fallbacks, 1);
});

test('#8096 where the last generation ended the origin\'s pointer is asked for before the part is due, at a moment chance picks', () => {
  for (const [random, share] of [[() => 0, LOOK_TO], [mid, (LOOK_FROM + LOOK_TO) / 2], [() => 0.999999, LOOK_FROM]] as const) {
    const a = new PartAsk(random, 0), due = end(11) + 140;
    a.named(at(10), end(10) + 100);
    assert.equal(a.lookAt(at(10), 10, 11, due), null, 'not for a part before it');
    assert.ok(Math.abs(a.lookAt(at(10), 11, 11, due)! - (due - 500 * share)) < 0.01);
  }
});

test('#8096 a pointer that names the old generation still: asked for four times more, then left to the cache\'s', () => {
  const a = new PartAsk(mid, 0);
  a.named(at(10), end(10) + 100);
  a.lookAt(at(10), 11, 11, end(11) + 140);
  let now = end(10) + 300;
  for (const wait of WAITS) { a.looked(11, 9, now - 180, now); assert.equal(a.lookAt(at(10), 11, 11, 0), now + wait); now += wait + 180; }
  a.looked(11, 9, now - 180, now);
  assert.equal(a.at(at(10), now), null);
  // it goes on past that count: the part is asked for as any other, and the pointer not again for it
  const b = new PartAsk(mid, 0);
  b.named(at(10), end(10) + 100);
  b.lookAt(at(10), 11, 11, end(11) + 140);
  b.looked(11, 10, end(10) + 120, end(10) + 300);
  assert.equal(b.lookAt(at(10), 11, 11, end(11) + 140), null);
  assert.equal(b.at(at(10), end(10) + 300), end(11) + 100 + START_MS);
});

test('#8096 after two asks for a part that is not there the pointer stands for the third, and the part is asked for at most five times less that one', () => {
  for (const named of [false, true]) {
    const a = new PartAsk(mid, 0);
    a.named(at(10), end(10) + 100);
    let now = end(11) + 140, asks = 0;
    for (; asks < UNSURE; asks++) { assert.equal(a.lookAt(at(10), 11, undefined, now), null); a.missed(now); now = a.at(at(10), now)!; }
    const sent = a.lookAt(at(10), 11, undefined, now)!;
    assert.ok(sent <= now && sent >= now - WAITS[1], 'in the wait before the third');
    a.looked(11, named ? 11 : 10, sent, sent + 180);
    assert.equal(a.lookAt(at(10), 11, undefined, now), null, 'once');
    assert.equal(a.at(at(10), sent + 180), named ? sent + 180 : sent + WAITS[2], named ? 'it is there: at once' : 'after the next wait');
    while (a.at(at(10), now) !== null) { a.missed(now); asks++; now += 1000; }
    assert.equal(asks, 4);
  }
});
