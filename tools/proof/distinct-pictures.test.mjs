import test from 'node:test';
import assert from 'node:assert/strict';
import { pictureCounter, summarize, ENOUGH } from './distinct-pictures.mjs';

const frame = (value, changed = 0) => { const f = Buffer.alloc(640 * 480, 100); f.fill(value, 0, changed); return f; };

test('a new picture is 20 or more pixels moved by more than 4 levels from the frame before', () => {
  const c = pictureCounter();
  c.push(frame(100)); c.push(frame(105, 19)); c.push(frame(100)); c.push(frame(105, 20)); c.push(frame(104, 640 * 480)); c.push(frame(110, 30));
  assert.deepEqual(c.result(), { times: [3 / 25, 5 / 25], frames: 6 });
});

test('the rate is read over the seconds in which the picture moved, so a still wait does not count against a film', () => {
  // 10 s still, then 4 s at 20 pictures a second: a film that shows motion well, though only 5.7 a second overall
  const times = []; for (let s = 10; s < 14; s++) for (let i = 0; i < 20; i++) times.push(s + i / 25);
  const r = summarize({ times, frames: 14 * 25 });
  assert.equal(r.pictures, 80); assert.equal(r.perSecond, 5.7); assert.equal(r.movingSeconds, 4); assert.equal(r.movingPerSecond, 20);
  assert.equal(r.enough, true);
  // software drawing: about 3 pictures a second throughout
  const slow = []; for (let s = 0; s < 14; s++) for (let i = 0; i < 3; i++) slow.push(s + i * 0.3);
  const q = summarize({ times: slow, frames: 14 * 25 });
  assert.equal(q.movingPerSecond, 3); assert.equal(q.enough, false); assert.ok(q.movingPerSecond < ENOUGH);
  const w = summarize({ times, frames: 14 * 25 }, { from: 10, to: 12 });   // both ends included
  assert.equal(w.pictures, 41); assert.equal(w.perSecond, 20.5);
});
