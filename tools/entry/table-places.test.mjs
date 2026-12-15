// #8301: a place at a table. A seat of a thing is got onto from its stand point, which stands on clear ground (in none
// of the thing's walk boxes), and the step from there onto the seat crosses none of them but the seat's own: nobody
// walks to a place at a table, or sits down, through the table. And at a shared meal each diner's place has its own bowl
// in front of it, in the eating hand's reach. Read from every entry, so a new table is checked when it is added; the
// shared meal and the panel table are named so the rule is known to have run on both.
import test from 'node:test';
import assert from 'node:assert/strict';
import {readdirSync, readFileSync} from 'node:fs';
import {join} from 'node:path';
import {KINDS_DIR} from './check.mjs';

const ROOT = new URL('../../', import.meta.url);
const entries = (dir) => readdirSync(dir, {withFileTypes: true}).flatMap((d) =>
  d.isDirectory() ? entries(join(dir, d.name)) : d.name.endsWith('.json') ? [join(dir, d.name)] : []);
const all = entries(KINDS_DIR).map((f) => JSON.parse(readFileSync(f, 'utf8')));
const entry = (kind) => all.find((e) => e.kind === kind);

/** The way a body in `slot` faces on the level: the thing's +z turned by the slot's yaw (sim::slots `sat_facing`). */
const facing = (slot) => { const yaw = (slot.yaw_mdeg ?? 0) / 1000 * Math.PI / 180; return [Math.sin(yaw), Math.cos(yaw)]; };

/** A thing's walk boxes as level rectangles, from `solids_mm` (`[cx, cz, hx, hz, yaw_mdeg, y0, y1]`), each a test of
 *  whether point [x, z] is inside it and of whether the step from a to b crosses it. */
function boxes(e) {
  return (e.geometry?.solids_mm ?? []).map(([cx, cz, hx, hz, yaw]) => {
    const t = (yaw ?? 0) / 1000 * Math.PI / 180, [c, s] = [Math.cos(t), Math.sin(t)];
    const local = ([x, z]) => [(x - cx) * c - (z - cz) * s, (x - cx) * s + (z - cz) * c];
    const inside = (p) => { const [u, v] = local(p); return Math.abs(u) < hx && Math.abs(v) < hz; };
    // the step crosses the box when a point along it is inside (sampled every 10 mm)
    const crossed = (a, b) => { const n = Math.ceil(Math.hypot(b[0] - a[0], b[1] - a[1]) / 10); for (let k = 0; k <= n; k++) if (inside([a[0] + (b[0] - a[0]) * k / n, a[1] + (b[1] - a[1]) * k / n])) return true; return false; };
    return {inside, crossed};
  });
}

/** Each seat of a thing that gives its walk boxes (`solids_mm`) and names a stand point: whether its stand point is in
 *  a box, and the boxes its step onto the seat crosses other than the one it sits on. A thing with no `solids_mm` is
 *  one box its bounds' size, and the world moves a stand point inside it to clear ground when it registers the seat
 *  (worldd's places, C15), so its seats are not read here. */
function tableSeats() {
  const out = [];
  for (const e of all) {
    const bs = boxes(e);
    if (!bs.length) continue;
    for (const [name, slot] of Object.entries(e.slots ?? {})) {
      if (slot.admits !== 'body' || slot.posture !== 'sit' || !slot.at_mm || !slot.stand) continue;
      const stand = e.points?.[slot.stand]?.at_mm;
      if (!stand) continue;
      const seat = [slot.at_mm[0], slot.at_mm[2]], from = [stand[0], stand[2]];
      out.push({kind: e.kind, name, in: bs.some((b) => b.inside(from)), crosses: bs.filter((b) => !b.inside(seat) && b.crossed(from, seat)).length});
    }
  }
  return out;
}

test('a seat at a table is got onto from clear ground, and the step onto it crosses nothing but its own seat', () => {
  const seats = tableSeats();
  for (const kind of ['eden:shared_meal', 'eden:panel_table']) assert.ok(seats.some((s) => s.kind === kind), `${kind} is checked`);
  assert.deepEqual(seats.filter((s) => s.in).map((s) => `${s.kind} ${s.name}`), [], 'a stand point in a walk box');
  assert.deepEqual(seats.filter((s) => s.crosses).map((s) => `${s.kind} ${s.name}`), [], 'a step onto a seat across the table');
});

test('the shared meal: each diner has a place of the table\'s own, with its own bowl in reach in front of it', () => {
  const e = entry('eden:shared_meal');
  const dine = JSON.parse(readFileSync(new URL('content/moves/dine.json', ROOT), 'utf8'));
  const places = e.roles.diner.places;
  assert.equal(places.in, 'this');
  assert.equal(places.posture, 'sit');
  assert.equal(e.links.diner.most, places.slots.length, 'as many diners as places');
  const bowls = Object.keys(e.points).filter((p) => e.points[p].role === 'contact' && p.startsWith('bowl_'));
  assert.deepEqual(bowls.sort(), places.slots.map((s) => `bowl_${s}`).sort(), 'one bowl a place, named by it');
  for (const s of places.slots) {
    const slot = e.slots[s], bowl = e.points[`bowl_${s}`].at_mm, [fx, fz] = facing(slot);
    const [dx, dz] = [bowl[0] - slot.at_mm[0], bowl[2] - slot.at_mm[2]];
    assert.ok(dx * fx + dz * fz > 200, `${s}: its bowl is in front of it`);
    assert.ok(Math.abs(dx * fz - dz * fx) < 100, `${s}: its bowl is straight in front of it`);
    assert.ok(Math.hypot(dx, dz) <= dine.reach_mm, `${s}: its bowl is in the eating hand's reach`);
    // no other place's bowl is nearer
    const near = places.slots.filter((o) => o !== s).map((o) => e.points[`bowl_${o}`].at_mm).map((b) => Math.hypot(b[0] - slot.at_mm[0], b[2] - slot.at_mm[2]));
    assert.ok(near.every((d) => d > Math.hypot(dx, dz)), `${s}: its own bowl is the nearest`);
  }
  // two stand points are never nearer than a body's clearance diameter, so two diners can stand up at once
  const stands = places.slots.map((s) => e.points[e.slots[s].stand].at_mm);
  for (let i = 0; i < stands.length; i++) for (let j = i + 1; j < stands.length; j++) {
    assert.ok(Math.hypot(stands[i][0] - stands[j][0], stands[i][2] - stands[j][2]) >= 560, `${places.slots[i]} and ${places.slots[j]} stand apart`);
  }
});
