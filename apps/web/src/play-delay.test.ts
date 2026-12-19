// #8093: how far behind the stream the page plays, with the page's own clock and target rule, on arrival times made here.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { LiveClock } from './live-clock.ts';
import { liveDelay, stepLive } from './live-target.ts';
import { followsConnection, GOOD_MS, MOST, NO_HELP, PlayDelay, REST_MS, STEP } from './play-delay.ts';

const BASE = 12, FRAME = 1000 / 60, MIN = 60_000;
/** Half-second chunks, the one that ends at `end` ms in hand 150 ms and `late(end)` after that, drawn at 60 frames a second. */
function run(seconds: number, late: (end: number) => number, poke?: (d: PlayDelay, now: number) => void) {
  const d = new PlayDelay(BASE), clock = new LiveClock(), said: { at: number; ticks: number }[] = [], rates: number[] = [];
  const takes = { serverTick: 10, receivedAt: 650, playDelay: BASE, follow: d };
  let end = 500, last = 650, held = 0;
  for (let now = 650; now < seconds * 1000; now += FRAME) {
    for (let due = end + 650 + late(end + 500); due <= now; due = end + 650 + late(end + 500)) { end += 500; takes.serverTick = end / 50; takes.receivedAt = due; }
    poke?.(d, now);
    const was = d.ticks, f = stepLive(clock, (now - last) / 1000, takes, [{ fromTick: 0, toTick: end / 50 }], 20, now);
    last = now;
    if (d.ticks !== was) said.push({ at: now, ticks: d.ticks });
    if (f.tick >= f.newest! && f.target > f.newest!) held++; else if (now > 10_000) rates.push(clock.rate);
  }
  return { d, said, held, slowest: Math.min(...rates), steps: said.map((x, i) => x.ticks - (said[i - 1]?.ticks ?? BASE)) };
}

test('A1: a steady line keeps 12 ticks, and so does a chunk that is only just in time', () => {
  assert.deepEqual(run(300, () => 0).said, []);
  assert.deepEqual(run(300, (end) => (end % 16_000 === 0 ? 90 : 0)).said, [], 'the asks made a moment too early (#8089)');
});

test('A1: one chunk 0.2 s late raises it by the freeze and a tick, two ticks at a time, and good minutes bring it back', () => {
  const r = run(330, (end) => (end === 30_000 ? 200 : 0)), top = Math.max(...r.said.map((x) => x.ticks));
  assert.ok(top >= 14 && top <= 16, `${top} ticks`);
  assert.ok(r.steps.every((s) => Math.abs(s) <= STEP), r.steps.join());
  assert.ok(r.said[0]!.at >= 30_000 && r.said[0]!.at < 31_000);
  assert.equal(r.d.ticks, BASE);
  const down = r.said.filter((x, i) => r.steps[i]! < 0);
  assert.ok(down.every((x, i) => r.steps[r.said.indexOf(x)] === -1 && (!i || x.at - down[i - 1]!.at >= GOOD_MS)), 'one tick a good minute');
});

test('A1: a poor minute never takes it over 18 ticks; good minutes bring it back, one each', () => {
  let seed = 5;
  const random = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
  const lates = Array.from({ length: 1000 }, () => random() ** 2 * 380), r = run(520, (end) => (end > 20_000 && end <= 80_000 ? lates[end / 500]! : 0));
  const top = Math.max(...r.said.map((x) => x.ticks));
  assert.ok(top > 14 && top <= MOST, `${top} ticks`);
  assert.ok(r.steps.every((s) => Math.abs(s) <= STEP), r.steps.join());
  assert.equal(r.d.ticks, BASE);
  assert.ok(r.said.at(-1)!.at <= 80_000 + (top - BASE) * (GOOD_MS + 2000) + 5000, `back at ${r.said.at(-1)!.at} ms from ${top}`);
});

test('a change of the delay alone moves the clock\'s rate by 0.05 at most', () => {
  let poked = false;
  const r = run(60, () => 0, (d, now) => { if (!poked && now > 20_000) { poked = true; d.arrived(now, -0.25); } });
  assert.equal(r.d.ticks, MOST);
  assert.ok(r.steps.length >= 3 && r.steps.every((s) => s <= STEP), r.steps.join());
  assert.ok(r.slowest >= 0.945, `${r.slowest}`);
});

test('ten freezes in a minute at the raised delay: it does not help, so it goes back to the shortest and rests five minutes', () => {
  const d = new PlayDelay(BASE), seen: { at: number; ticks: number }[] = [];
  d.start(0);
  for (let now = 0; now < 12 * MIN; now += 100) {
    if (now % 2000 === 0) d.arrived(now, -0.1);   // a freeze every two seconds whatever the delay
    const was = d.ticks;
    d.step(now, 100);
    if (d.ticks !== was) seen.push({ at: now, ticks: d.ticks });
  }
  const top = seen.find((x) => x.ticks === MOST)!, back = seen.find((x) => x.at > top.at && x.ticks === BASE)!, again = seen.find((x) => x.at > back.at)!;
  assert.ok(back.at - top.at <= NO_HELP * 2000 + 10_000, `back after ${back.at - top.at} ms`);
  assert.ok(again.at - back.at >= REST_MS - 10_000 && again.at - back.at <= REST_MS + 5000, `tried again after ${again.at - back.at} ms`);
});

test('a stop longer than the longest delay could hide, a hidden tab and a page still loading change nothing', () => {
  assert.deepEqual(run(120, (end) => (end === 40_000 ? 1500 : 0)).said, []);
  assert.deepEqual(run(60, (end) => (end < 8000 ? 200 : 0)).said, [], 'the first ten seconds');
  const d = new PlayDelay(BASE);
  d.frame(1000, 0, 10, 1000);
  for (let now = 1000; now < 20_000; now += FRAME) d.frame(now, (now - 1000) / 50, 1000, 1000);
  d.frame(50_000, 1600, 1620, 49_000);   // back after half a minute
  assert.equal(d.changes, 0);
});

test('the live delay is read from one place, and a page opened to be recorded, or with ?delay=fixed, keeps the fixed one', () => {
  const d = new PlayDelay(BASE), takes = { serverTick: 100, receivedAt: 0, playDelay: BASE, follow: d };
  d.ticks = 15;
  assert.equal(liveDelay(takes), 15);
  assert.equal(liveDelay({ ...takes, follow: undefined }), BASE);
  assert.equal(followsConnection(''), true);
  for (const s of ['?delay=fixed', '?feed=1', '?shot=1', '?track=walk']) assert.equal(followsConnection(s), false, s);
});
