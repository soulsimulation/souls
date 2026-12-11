import { test } from 'node:test';
import assert from 'node:assert/strict';
import { WorldTour, type TourView } from './WorldTour.ts';

// #6939: Broadcast's town views repeated themselves: every move on a view began at its authored eye, so a view shown
// again within the rundown's three minutes was the same shot from the same side (9 of 13 repeats in two pages).
const side = (p: { position: number[]; target: number[] }) => ((Math.round(Math.atan2(p.position[2] - p.target[2], p.position[0] - p.target[0]) / (Math.PI / 4)) % 8) + 8) % 8;
const views: TourView[] = [{ id: 'built:12,2', label: 'Built', p: [0, 70, 70], target: [0, 0, 0] }];
const open = { daylight: 1, clear: () => true, sight: () => true, open: () => true };

test('#6939: a view shown again within three minutes begins from another side each time', () => {
  for (const seed of [1, 2, 3, 4, 5]) {
    const tour = new WorldTour(views, seed), sides: number[] = [];
    let t = 0;
    for (let i = 0; i < 4; i++) { const p = tour.pose(t, open); sides.push(side(p)); t += 26; }
    assert.equal(new Set(sides).size, sides.length, `seed ${seed}: four moves on one view in 78 s, four sides: ${sides}`);
  }
});

test('#6939: a side that is not clear is passed over, and a turned view keeps its height and distance', () => {
  for (const seed of [1, 2, 3]) {
    const tour = new WorldTour(views, seed), first = tour.pose(0, open);
    const b0 = Math.atan2(first.position[2], first.position[0]), off = (p: readonly number[]) => Math.abs(Math.atan2(Math.sin(Math.atan2(p[2], p[0]) - b0 - Math.PI / 2), Math.cos(Math.atan2(p[2], p[0]) - b0 - Math.PI / 2)));
    // a quarter turn one way is blocked (a wall there): the view is shown again from somewhere else
    const again = tour.pose(30, { ...open, clear: (p: readonly number[]) => off(p) > .7 });
    assert.ok(off(again.position) > .7, `seed ${seed}: not from the blocked side`);
    assert.notEqual(side(again), side(first), `seed ${seed}: another side`);
    const r = (p: { position: number[] }) => Math.hypot(p.position[0], p.position[2]);
    assert.ok(Math.abs(r(again) - r(first)) < 35 && Math.abs(again.position[1] - first.position[1]) < 30, `seed ${seed}: about as far and as high`);
  }
});
