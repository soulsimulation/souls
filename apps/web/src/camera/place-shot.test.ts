import assert from 'node:assert/strict';
import test from 'node:test';
import { placeShot, thingFront, type SolidProbe, type V3 } from './place-shot.ts';

type Box = { min: V3; max: V3 };
/** A world of solid boxes: the ray's first entry into one (a ray starting inside a box passes out of it, as a drawn
 *  mesh's back faces do). */
function boxes(...list: Box[]): SolidProbe {
  return (from, dir, far) => {
    let best: number | null = null;
    for (const b of list) {
      let t0 = -Infinity, t1 = Infinity;
      for (let i = 0; i < 3; i++) {
        if (Math.abs(dir[i]) < 1e-12) { if (from[i] < b.min[i] || from[i] > b.max[i]) { t0 = Infinity; break; } continue; }
        const a = (b.min[i] - from[i]) / dir[i], c = (b.max[i] - from[i]) / dir[i];
        t0 = Math.max(t0, Math.min(a, c)); t1 = Math.min(t1, Math.max(a, c));
      }
      if (t0 <= t1 && t0 > 1e-9 && t0 <= far && (best === null || t0 < best)) best = t0;
    }
    return best;
  };
}
const inside = (p: V3, b: Box) => [0, 1, 2].every((i) => p[i] > b.min[i] && p[i] < b.max[i]);
const ground: Box = { min: [-50, -1, -50], max: [50, 0, 50] };

test('a roofed place is shot from under its roof, at eye height, outside every solid, looking at what it holds', () => {
  // a pavilion: a deck 0.3 m up, four posts, a flat roof at 2.8 m, a table in the middle
  const deck: Box = { min: [-3, 0, -3], max: [3, 0.3, 3] }, roof: Box = { min: [-3.2, 2.8, -3.2], max: [3.2, 3.1, 3.2] };
  const posts = [[-3, -3], [3, -3], [-3, 3], [3, 3]].map(([x, z]): Box => ({ min: [x - 0.1, 0.3, z - 0.1], max: [x + 0.1, 2.8, z + 0.1] }));
  const table: Box = { min: [-1, 0.3, -0.5], max: [1, 1.05, 0.5] }, all = [ground, deck, roof, table, ...posts];
  // as Explore gave it: from high over a corner
  const shot = placeShot({ p: [6.4, 6.6, 6.4], target: [0, 1.6, 0], radius: 4.2 }, boxes(...all));
  assert.equal(shot.how, 'under');
  assert.ok(shot.p[1] < roof.min[1], `the eye ${shot.p[1]} is under the roof`);
  assert.ok(Math.abs(shot.p[1] - (0.3 + 1.6)) < 1e-9, 'at eye height over the deck');
  assert.ok(Math.hypot(shot.p[0], shot.p[2]) >= 1.2, 'away from the middle');
  for (const b of all) assert.ok(!inside(shot.p, b), 'outside every solid');
  assert.deepEqual(shot.target, [0, 1.3, 0], 'looking at the table');
  // a double-click on the roof: the middle of the picked thing is over its flat roof, whose top is no floor
  const fromRoof = placeShot({ p: [12, 10, 12], target: [0, 3.2, 0], radius: 5 }, boxes(...all));
  assert.equal(fromRoof.how, 'under');
  assert.ok(fromRoof.p[1] < roof.min[1] && Math.abs(fromRoof.target[1] - 1.3) < 1e-9, JSON.stringify(fromRoof));
});

test('a room is shot from inside it, never from inside its walls', () => {
  const t = 0.2, walls: Box[] = [
    { min: [-4, 0, -3], max: [4, 3, -3 + t] }, { min: [-4, 0, 3 - t], max: [4, 3, 3] },
    { min: [-4, 0, -3], max: [-4 + t, 3, 3] }, { min: [4 - t, 0, -3], max: [4, 3, 3] },
  ];
  const ceiling: Box = { min: [-4, 3, -3], max: [4, 3.2, 3] }, roof: Box = { min: [-4.5, 5.5, -3.5], max: [4.5, 5.7, 3.5] };
  const neighbour: Box = { min: [5, 0, 5], max: [20, 12, 20] }, all = [ground, ceiling, roof, neighbour, ...walls];
  // the listed eye stood inside the next building
  const shot = placeShot({ p: [12, 12, 12], target: [0, 3, 0], radius: 9 }, boxes(...all));
  assert.equal(shot.how, 'under');
  assert.ok(Math.abs(shot.p[0]) < 4 - t && Math.abs(shot.p[2]) < 3 - t, 'inside the room');
  assert.ok(shot.p[1] > 0 && shot.p[1] < 3, 'under its ceiling');
  for (const b of all) assert.ok(!inside(shot.p, b), 'outside every solid');
});

test('a thing with a front is shot from its front, an open place keeps its view unless a solid hides it', () => {
  // a board facing +x (its entry's stand point in front of it, turned a quarter)
  const front = thingFront({ points: { front: { role: 'stand', at_mm: [0, 0, 700] }, notes: { role: 'contact', at_mm: [0, 1350, 58] } } }, Math.PI / 2);
  assert.ok(front && Math.abs(front[0] - 1) < 1e-9 && Math.abs(front[2]) < 1e-9);
  const board: Box = { min: [-0.1, 0.5, -0.8], max: [0.05, 1.9, 0.8] }, probe = boxes(ground, board);
  const shot = placeShot({ p: [-3, 2, -3], target: [0.06, 1.2, 0], radius: 0.9 }, probe, front);
  assert.equal(shot.how, 'front');
  assert.ok(shot.p[0] > 1, 'on the face side');
  // open ground: the view as given
  const open = placeShot({ p: [5, 4, 5], target: [0, 1, 0], radius: 3 }, boxes(ground));
  assert.deepEqual([open.how, open.p], ['kept', [5, 4, 5]]);
  // a wall between: turned round the place to a clear line, at the same height and distance
  const wall: Box = { min: [2, 0, 2], max: [3, 8, 3] }, around = placeShot({ p: [5, 4, 5], target: [0, 1, 0], radius: 3 }, boxes(ground, wall));
  assert.equal(around.how, 'around');
  assert.ok(Math.abs(around.p[1] - 4) < 1e-9 && Math.abs(Math.hypot(around.p[0], around.p[2]) - Math.hypot(5, 5)) < 1e-9);
  assert.equal(thingFront({ points: { a: { role: 'stand', at_mm: [0, 0, 700] }, b: { role: 'stand', at_mm: [0, 0, -700] } } }, 0), null, 'stand points all round: no front');
});
