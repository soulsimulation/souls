import assert from 'node:assert/strict';
import test from 'node:test';
import { contextLocation } from '../WorldContextViews.ts';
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

test('#7962: the live listing\'s covered places (points at roof height, not enclosed) are shot from under cover, seeing what they hold', () => {
  // as soul.game's Eden lists them (v1/world/context): points 2.4 m up, between a table and the roof or inside a ceiling
  const listed = [
    { ref: 'e_a1f37024', title: 'Pergola Court', point: [99.5, 2.4, 48.25], radius: 4.242640687119286, enclosed: false },
    { ref: 'e_5e0d3d61', title: 'Eden Market Hall', point: [70, 2.4, 29], radius: 4.242640687119286, enclosed: false },
    { ref: 'e_bd53a194', title: 'Eden Bandstand', point: [38.5, 2.4, -26], radius: 4.242640687119286, enclosed: false },
    { ref: 'e_06d3654e', title: 'Eden Music Room', point: [101.1, 3, 59], radius: 9.219544457292887, enclosed: false },
  ] as const;
  // each built round its point as drawn there: a 0.1 m floor, posts, and its cover and furniture
  const at = (c: readonly number[], min: V3, max: V3): Box => ({ min: [c[0] + min[0], min[1], c[2] + min[2]], max: [c[0] + max[0], max[1], c[2] + max[2]] });
  const posts = (c: readonly number[], h: number, e: number) => [[-e, -e], [e, -e], [-e, e], [e, e]].map(([x, z]) => at(c, [x - 0.12, 0.1, z - 0.12], [x + 0.12, h, z + 0.12]));
  const world = (c: readonly number[], e: number): Box[] => [{ min: [c[0] - 30, -1, c[2] - 30], max: [c[0] + 30, 0, c[2] + 30] }, at(c, [-e, 0, -e], [e, 0.1, e])];
  const pergola = listed[0].point, hall = listed[1].point, stand = listed[2].point, room = listed[3].point;
  const pergolaWorld = [...world(pergola, 5), ...posts(pergola, 2.78, 4.8), at(pergola, [-5.2, 2.78, -5.2], [5.2, 2.84, 5.2]),
    // the party table, its underside a hand over the floor, a centrepiece on it and chairs along it
    at(pergola, [-0.4, 1.12, -1.2], [0.4, 1.22, 1.2]), at(pergola, [-0.35, 0.1, -1.1], [-0.25, 1.12, -1]), at(pergola, [0.25, 0.1, 1], [0.35, 1.12, 1.1]),
    at(pergola, [-0.15, 1.22, -0.15], [0.15, 1.6, 0.15]), at(pergola, [-1.1, 0.1, -1], [-0.7, 1, 1]), at(pergola, [0.7, 0.1, -1], [1.1, 1, 1])];
  const hallWorld = [...world(hall, 6), ...posts(hall, 3.18, 5.8), at(hall, [-6.5, 3.18, -6.5], [6.5, 3.24, 6.5]),
    // a row of stalls through the middle: counters a body cannot stand under, and their awnings under the hall's roof
    at(hall, [-3.5, 0.1, -0.6], [3.5, 0.89, 0.6]), at(hall, [-3.5, 2.14, -0.9], [3.5, 2.17, 0.9]), at(hall, [-3.5, 0.89, -0.05], [-3.4, 2.14, 0.05]), at(hall, [3.4, 0.89, -0.05], [3.5, 2.14, 0.05])];
  const standWorld = [...world(stand, 4), ...posts(stand, 2.66, 3.8), at(stand, [-4.3, 2.66, -4.3], [4.3, 2.8, 4.3]), at(stand, [-1, 4.45, -1], [1, 4.57, 1]),
    // music stands round the middle: a pole and a desk each
    ...[[1.2, 0], [-0.6, 1], [-0.6, -1]].flatMap(([x, z]) => [at(stand, [x - 0.02, 0.1, z - 0.02], [x + 0.02, 1.1, z + 0.02]), at(stand, [x - 0.25, 1.1, z - 0.02], [x + 0.25, 1.45, z + 0.02])])];
  // a room under a ceiling whose slab the point is in, a gable roof over it, tables along one wall
  const roomWorld = [...world(room, 5), at(room, [-4, 0.1, -3.6], [-3.8, 2.9, 3.6]), at(room, [3.8, 0.1, -3.6], [4, 2.9, 3.6]), at(room, [-4, 0.1, -3.6], [4, 2.9, -3.4]),
    at(room, [-4, 0.1, 3.4], [-0.6, 2.9, 3.6]), at(room, [0.6, 0.1, 3.4], [4, 2.9, 3.6]), at(room, [-0.6, 2.1, 3.4], [0.6, 2.9, 3.6]),
    at(room, [-4, 2.9, -3.6], [4, 3.02, 3.6]), at(room, [-4.5, 4.62, -4], [4.5, 4.7, 4]), at(room, [-3.8, 0.1, -3.4], [-2.8, 0.85, 3])];
  const worlds = [pergolaWorld, hallWorld, standWorld, roomWorld];
  listed.forEach((t, i) => {
    const all = worlds[i], probe = boxes(...all), shot = placeShot(contextLocation(t as never, 1), probe), say = `${t.title}: ${JSON.stringify(shot)}`;
    assert.equal(shot.how, 'under', say);
    for (const b of all) assert.ok(!inside(shot.p, b), `${say}: outside every solid`);
    assert.ok(probe(shot.p, [0, 1, 0], 4) !== null, `${say}: under cover`);
    assert.ok(Math.abs(shot.p[1] - 1.7) < 1e-9, `${say}: at eye height over the floor`);
    // a clear line to what stands round its middle (the centrepiece, a stand's desk)
    const line: V3 = [shot.target[0] - shot.p[0], shot.target[1] - shot.p[1], shot.target[2] - shot.p[2]], l = Math.hypot(...line);
    assert.equal(probe(shot.p, [line[0] / l, line[1] / l, line[2] / l], l - 1.5), null, `${say}: sees the place`);
  });
  // a block standing through the pergola's table, taller than a body (as on live Eden): no eye under the roof sees past
  // it, so the place keeps its view from outside rather than a frame filled by the block's face
  const block = at(pergola, [-0.45, 0.1, -1.7], [0.45, 2.2, 1.7]), blocked = boxes(...pergolaWorld, block);
  const kept = placeShot(contextLocation(listed[0] as never, 1), blocked);
  assert.notEqual(kept.how, 'under', JSON.stringify(kept));
  assert.ok(kept.p[1] > 2.84, 'over the roof, as the listing gave it');
  // and a smaller block (to the eye's knee) leaves an eye under the roof whose frame it does not fill
  const low = placeShot(contextLocation(listed[0] as never, 1), boxes(...pergolaWorld, at(pergola, [-0.45, 0.1, -1.7], [0.45, 0.6, 1.7])));
  assert.equal(low.how, 'under', JSON.stringify(low));
  // the pergola's table is looked at from over its top, never from inside it
  assert.ok(placeShot(contextLocation(listed[0] as never, 1), boxes(...pergolaWorld)).target[1] > 1.22, 'over the table');
});
