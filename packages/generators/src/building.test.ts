// building/1 physics: plans, openings, stairs, floors, slots, checks. Owner: L2.
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { buildingLayout, buildingPhysics } from './building.ts';
import { buildingDoorFits } from './building-doors.ts';
import { LANDING_W, MIN_STAIR_W } from './building-plan.ts';
import { pointInPoly } from './geom.ts';
import type { Baked, LocalOBB } from './types.ts';

const violations = (b: Baked) => (b.notes ?? []).filter((n) => n.startsWith('violation: '));
/** Does any collider cover the point (x, z) at height y? */
function solidAt(b: Baked, x: number, z: number, y: number): LocalOBB | undefined {
  return b.colliders.find((o) => {
    if (y < o.y0 || y > o.y1) return false;
    const c = Math.cos(o.yaw), s = Math.sin(o.yaw), dx = x - o.c[0], dz = z - o.c[1];
    const u = dx * c - dz * s, v = dx * s + dz * c; // into the OBB's axes (x axis = (cos, -sin))
    return Math.abs(u) <= o.half[0] + 1e-6 && Math.abs(v) <= o.half[1] + 1e-6;
  });
}

test('cottage, one floor: three rooms, a front door you can walk through, windows with sills, all reachable', () => {
  const b = buildingPhysics({ style: 'cottage', w: 8, d: 6 });
  assert.deepEqual(b.rooms!.map((r) => r.id).sort(), ['bedroom', 'kitchen', 'living']);
  const door = b.openings!.find((o) => o.id === 'front-door')!;
  assert.ok(door && door.kind === 'door' && Math.abs(door.at[1] - 2.89) < 0.01, JSON.stringify(door));
  assert.equal(solidAt(b, door.at[0], door.at[1], 1.0), undefined, 'doorway is open');
  assert.ok(solidAt(b, door.at[0], door.at[1], 2.5), 'lintel above the door');
  const win = b.openings!.find((o) => o.kind === 'window')!;
  assert.ok(solidAt(b, win.at[0], win.at[1], 0.5), 'wall below the sill');
  assert.equal(solidAt(b, win.at[0], win.at[1], 1.5), undefined, 'glass gap at eye height');
  assert.equal(violations(b).length, 0, violations(b).join('\n'));
  assert.ok(b.notes!.some((n) => n === 'reachable from outside: all 3 rooms'));
  // the old placeholder's slots still exist: a floor slot and a stand outside the door
  assert.ok(b.slots.find((s) => s.id === 'ground' && s.kind === 'floor'));
  const front = b.slots.find((s) => s.id === 'front')!; assert.ok(front.p[2] > 3.5 && Math.abs(Math.abs(front.yaw) - Math.PI) < 1e-3, 'stands outside, facing the door');
  // the middle of the living room is free (S2 of the shared e2e puts a table at the origin)
  for (const [x, z] of [[0, 0], [1, 0], [-1, 0]]) assert.equal(solidAt(b, x, z, 0.4), undefined, `free at ${x},${z}`);
});

test('cottage, two floors: stairs link, stairwell cut from the upper floor, rooms upstairs, balcony and porch', () => {
  const b = buildingPhysics({ style: 'cottage', w: 8, d: 6, floors: 2, balcony: true, porch: 1.5 });
  assert.equal(violations(b).length, 0, violations(b).join('\n'));
  const link = b.links!.find((l) => l.kind === 'stairs')!;
  assert.ok(link && link.from === 0 && link.to === 1 && link.y1 - link.y0 === 2.8);
  const up = b.rooms!.filter((r) => r.floor === 1).map((r) => r.id).sort();
  assert.deepEqual(up, ['bedroom', 'bedroom-2', 'landing']);
  // the stairwell: no floor-1 surface over the middle of the flight; the ground floor is whole there
  const mid = link.path[1].map((v, i) => (v + link.path[2][i]) / 2) as [number, number];
  const at = (level: number) => b.surfaces!.filter((s) => s.level === level && pointInPoly(mid[0], mid[1], s.polygon));
  assert.equal(at(1).length, 0, 'stairwell open above the stairs');
  assert.equal(at(0).length, 1, 'ground floor under the stairs');
  // the head of the stairs lands on floor 1 inside the landing
  const head = link.path[link.path.length - 1];
  assert.ok(b.surfaces!.some((s) => s.level === 1 && s.tag === 'landing' && pointInPoly(head[0], head[1], s.polygon)));
  // room slots carry floor, height and polygon; children in `bedroom` sit at floor-1 height
  const bed = b.slots.find((s) => s.id === 'bedroom')!;
  assert.equal(bed.kind, 'room'); assert.equal(bed.floor, 1); assert.equal(bed.p[1], 2.9); assert.ok(bed.polygon!.length === 4 && (bed.height ?? 0) >= 2.0);
  assert.ok(b.slots.find((s) => s.id === 'balcony') && b.slots.find((s) => s.id === 'porch'));
  assert.ok(b.openings!.find((o) => o.id === 'balcony-door' && o.level === 1));
  assert.ok(b.colliders.some((c) => c.tag === 'rail') && b.colliders.some((c) => c.tag === 'post') && b.colliders.some((c) => c.tag?.startsWith('stairs:')));
  assert.ok(b.box[2] >= 6 + 3, 'box includes the porch');
});

test('ground-floor rooms keep their ids from one floor to two (furniture survives `set floors`)', () => {
  const one = buildingPhysics({ style: 'cottage', floors: 1 }), two = buildingPhysics({ style: 'cottage', floors: 2 });
  for (const id of ['kitchen', 'living']) {
    const a = one.rooms!.find((r) => r.id === id)!, c = two.rooms!.find((r) => r.id === id)!;
    assert.deepEqual(a.origin, c.origin, id); assert.equal(c.floor, 0);
  }
  assert.ok(two.rooms!.find((r) => r.id === 'bedroom')!.floor === 1, 'the bedroom moves upstairs');
});

test('every style bakes clean with its defaults and with more floors; triangles within budget', () => {
  const cases: [Record<string, unknown>, Record<string, unknown>][] = [
    [{ style: 'cottage' }, {}], [{ style: 'cottage', floors: 3, w: 9, d: 7 }, {}], [{ style: 'townhouse', w: 6, d: 10, floors: 3 }, {}],
    [{ style: 'shop', w: 8, d: 9, floors: 2 }, {}], [{ style: 'hall', w: 14, d: 12, floorHeight: 4 }, {}], [{ style: 'chapel', w: 8, d: 14, floorHeight: 5 }, {}],
    [{ style: 'barn', w: 10, d: 14, floorHeight: 4.2, floors: 2 }, {}], [{ style: 'shed', w: 3, d: 2.6 }, {}], [{ style: 'greenhouse', w: 6, d: 4 }, {}],
    [{ style: 'pavilion', w: 6, d: 6 }, {}], [{ style: 'tower', w: 5, d: 5, floors: 3, floorHeight: 3 }, { round: false }],
    [{ style: 'tower', w: 6, d: 6, floors: 5, floorHeight: 3, roof: 'dome' }, { round: true, lantern: true }],
    [{ style: 'cottage', floors: 2, front: 'e' }, {}], [{ style: 'townhouse', front: 'n', floors: 2 }, {}], [{ style: 'cottage', w: 4.5, d: 4, floors: 2 }, {}],
  ];
  for (const [p, a] of cases) {
    const b = buildingPhysics(p, a);
    assert.equal(violations(b).length, 0, `${JSON.stringify(p)}: ${violations(b).join('; ')}`);
    assert.ok(b.box.every((v) => v > 0) && b.tris <= 6000, `${JSON.stringify(p)} tris ${b.tris}`);
    assert.ok(b.surfaces!.length >= 1 && b.rooms!.length >= 1 && b.slots.some((s) => s.id === 'front'), JSON.stringify(p));
  }
});

test('front turns the plan: front e puts the door on +x and the stand slot beyond it', () => {
  const b = buildingPhysics({ style: 'cottage', w: 8, d: 6, front: 'e' });
  const door = b.openings!.find((o) => o.id === 'front-door')!;
  assert.ok(door.at[0] > 3.5 && Math.abs(door.yaw - Math.PI / 2) < 1e-3, JSON.stringify(door));
  assert.ok(b.slots.find((s) => s.id === 'front')!.p[0] > 5);
  assert.deepEqual(b.box.slice(0, 1), [8]);
});

test('lighthouse: a helix up five floors, a lantern room with glass all round and a gallery', () => {
  const b = buildingPhysics({ style: 'tower', w: 6, d: 6, floors: 5, floorHeight: 3, roof: 'dome' }, { round: true, lantern: true });
  assert.equal(b.links!.length, 4); assert.ok(b.links!.every((l, i) => l.from === i && l.to === i + 1 && l.path.length > 10));
  assert.equal(b.rooms![4].id, 'lantern');
  assert.ok(b.openings!.filter((o) => o.kind === 'window' && o.level === 4).length >= 8, 'lantern glazing');
  assert.ok(b.slots.find((s) => s.id === 'balcony' && s.floor === 4));
  assert.equal(violations(b).length, 0, violations(b).join('; '));
});

test('spiral stairs: no rail fences the arrival, whatever floor the flight arrives on (the flight into floor 3 was walled in by six rails)', () => {
  const BODY = 0.28;
  for (const [label, args] of [['lighthouse', { round: true, lantern: true }], ['tower', { round: false }]] as const) {
    for (const w of [5, 6, 8, 10]) for (let floors = 2; floors <= 6; floors++) {
      const b = buildingPhysics({ style: 'tower', w, d: w, floors, floorHeight: 3, roof: 'dome' }, args);
      if (violations(b).length) continue; // too narrow for stairs: the design check refuses it before any resident could try
      for (const l of b.links!) {
        const head = l.path[l.path.length - 1], len = Math.hypot(head[0], head[1]);
        const rails = b.colliders.filter((o) => o.tag === 'rail' && Math.abs(o.y0 - l.y1) < 0.2);
        // walk from the landing in to the middle of the well (stop short of the lamp): a body must not touch a rail
        for (let d = 0; d <= len - 0.9; d += 0.05) {
          const x = head[0] * (1 - d / len), z = head[1] * (1 - d / len);
          const hit = rails.find((o) => { const c = Math.cos(o.yaw), s = Math.sin(o.yaw), dx = x - o.c[0], dz = z - o.c[1]; return Math.abs(dx * c - dz * s) <= o.half[0] + BODY && Math.abs(dx * s + dz * c) <= o.half[1] + BODY; });
          assert.equal(hit, undefined, `${label} w=${w} floors=${floors}: a rail fences the landing of ${l.id} (into floor ${l.to}) ${d.toFixed(2)} m from it`);
        }
      }
    }
  }
});

test('explicit plan: rooms and doors as given; a sealed room is a violation the compiler can refuse', () => {
  const plan = { floors: [{ rooms: [{ id: 'kitchen', rect: [0, 0, 4, 6] }, { id: 'living', rect: [4, 0, 10, 6] }, { id: 'store', rect: [0, 6, 4, 8] }], doors: [{ between: ['kitchen', 'living'] }], exterior: [{ room: 'living', wall: 's', kind: 'door' }] }] };
  const b = buildingPhysics({ w: 10, d: 8, plan });
  const v = violations(b);
  assert.equal(v.length, 1, v.join('; '));
  assert.match(v[0], /room\.unreachable: store/);
  const fixed = buildingPhysics({ w: 10, d: 8, plan: { floors: [{ ...plan.floors[0], doors: [{ between: ['kitchen', 'living'] }, { between: ['store', 'kitchen'] }] }] } });
  assert.equal(violations(fixed).length, 0, violations(fixed).join('; '));
  // no doors key: rooms connect automatically
  const auto = buildingPhysics({ w: 10, d: 8, plan: { floors: [{ rooms: plan.floors[0].rooms, exterior: plan.floors[0].exterior }] } });
  assert.equal(violations(auto).length, 0, violations(auto).join('; '));
});

test('explicit plan with stairs: two floors joined; stairs through a wall are refused', () => {
  const plan = { floors: [
    { rooms: [{ id: 'hall', rect: [0, 0, 9, 6] }], exterior: [{ room: 'hall', wall: 's', kind: 'door' }] },
    { rooms: [{ id: 'loft', rect: [0, 0, 9, 6] }] },
  ], stairs: [{ from: 0, to: 1, room: 'hall', wall: 'n' }] };
  const b = buildingPhysics({ w: 9, d: 6, plan });
  assert.equal(violations(b).length, 0, violations(b).join('; '));
  assert.equal(b.links!.length, 1);
  const bad = buildingPhysics({ w: 9, d: 6, plan: { ...plan, floors: [{ rooms: [{ id: 'a', rect: [0, 0, 2, 6] }, { id: 'b', rect: [2, 0, 9, 6] }], exterior: [{ room: 'b', wall: 's', kind: 'door' }] }, plan.floors[1]], stairs: [{ from: 0, to: 1, room: 'a', wall: 'n' }] } });
  assert.ok(violations(bad).some((x) => /stairs\.outside-room/.test(x)), violations(bad).join('; '));
});

test('layout is shared with the mesh half and cached by value', () => {
  const a = buildingLayout({ style: 'cottage', floors: 2 }), b = buildingLayout({ style: 'cottage', floors: 2 });
  assert.equal(a, b); assert.ok(a.walls.length > 8 && a.checks.ok);
});

test('explicit plan: an upper-floor balcony opens off the named room through its south wall, at `at`', () => {
  const room = (id: string, rect: number[]) => ({ id, rect });
  const plan = { floors: [{ rooms: [room('lobby', [0, 0, 12, 8])], exterior: [{ room: 'lobby', wall: 's', kind: 'door' }] },
    { rooms: [room('west', [0, 0, 6, 8]), room('east', [6, 0, 12, 8])] }], stairs: [{ from: 0, to: 1, room: 'lobby', wall: 'n' }],
    balcony: { floor: 1, room: 'east', at: 0.8 } };
  const L = buildingLayout({ w: 12, d: 8, floors: 2, plan }) as unknown as { balcony?: { floor: number; rect: number[] }; openings: { id: string; floor: number; at: number[]; from?: string; to?: string }[] };
  const door = L.openings.find((o) => o.id === 'balcony-door');
  assert.ok(door && door.floor === 1 && door.from === 'east' && door.to === 'balcony');
  assert.ok(door.at[0] > 3, 'at 0.8 puts the door in the east part of the east room');
  assert.equal(L.balcony?.floor, 1);
  assert.ok(L.balcony!.rect[1] >= 3.9 && L.balcony!.rect[0] < door.at[0] && L.balcony!.rect[2] > door.at[0], 'the balcony sits outside the south wall in front of its door');
  const none = buildingLayout({ w: 12, d: 8, floors: 2, plan: { ...plan, balcony: { floor: 0, room: 'lobby' } } }) as unknown as { balcony?: unknown };
  assert.equal(none.balcony, undefined, 'no ground-floor balcony');
  assert.equal(buildingPhysics({ w: 12, d: 8, plan }).notes?.filter((n) => n.startsWith('violation: ')).length ?? 0, 0);
});

test('authored plans resize their room coordinates and keep their front entrance', () => {
  const plan = { size: [10, 8], floors: [{ rooms: [{ id: 'store', rect: [0, 0, 10, 3] }, { id: 'shop', rect: [0, 3, 10, 8] }], exterior: [{ room: 'shop', wall: 's', kind: 'door' }] }] };
  const b = buildingPhysics({ w: 8.5, d: 4, plan });
  assert.equal(violations(b).length, 0, violations(b).join('; '));
  assert.deepEqual(b.rooms!.map((r) => r.id), ['store', 'shop']);
  assert.ok(b.openings!.some((o) => o.id === 'front-door' && o.at[1] > 1.8));
  // Plans without an authored footprint retain their original metre coordinates.
  const fixed = buildingLayout({ w: 10, d: 10, plan: { ...plan, size: undefined } });
  const resized = buildingLayout({ w: 10, d: 10, plan });
  assert.notDeepEqual(fixed.rooms[0].poly, resized.rooms[0].poly);
});

test('small round entrances and tower stairs retain human clearance; low chapels keep a full-height door', () => {
  for (const [params, args] of [
    [{ style: 'tower', w: 5.1, d: 6, floors: 5, floorHeight: 3 }, { round: true, lantern: true }],
    [{ style: 'tower', w: 4, d: 5, floors: 3, floorHeight: 3 }, { round: false }],
    [{ style: 'chapel', w: 8, d: 14, floorHeight: 2.4 }, {}],
  ] as [Record<string, unknown>, Record<string, unknown>][]) {
    const b = buildingPhysics(params, args);
    assert.equal(violations(b).length, 0, `${JSON.stringify(params)}: ${violations(b).join('; ')}`);
    assert.ok(b.openings!.some((o) => o.id === 'front-door' && o.width >= 0.75 && o.height >= 2));
    assert.ok(b.links!.every((l) => l.width >= 0.75));
  }
});

test('narrow townhouse (Eden 2026 canal homes, 5.2 m): the upper flights narrow so the corridor beside them stays walkable; no door moves', () => {
  for (const floors of [3, 4]) {
    const L = buildingLayout({ style: 'townhouse', w: 5.2, d: 8.2, floors, floorHeight: 2.9 });
    // full-width flights left 0.51 m clear between the second flight and the room wall: no walk from the stair top to the bedrooms
    const hallWall = L.walls.find((w) => w.floor === 1 && !w.exterior && w.axis === 'z')!;
    for (const s of L.stairs) {
      assert.ok(s.width >= 0.75 && s.width < 0.95, `${s.id} width ${s.width}`);
      const clear = Math.abs(hallWall.a[0] - s.rect![2]) - 0.06;
      assert.ok(clear >= 0.8, `${s.id}: ${clear.toFixed(2)} m clear beside the flight`);
    }
    // doors sit where full-width flights put them (furniture stored beside a door stays clear of it)
    const at = (id: string) => L.openings.find((o) => o.id === id)!.at.map((v) => +v.toFixed(3));
    assert.deepEqual(at('door-bedroom-landing'), [0.09, 2.095]);
    assert.deepEqual(at('door-bath-landing'), [0.09, -3.295]);
    assert.deepEqual(at('door-bedroom-3-landing-2'), [0.09, -3.295]);
  }
  // a townhouse wide enough for full flights is unchanged
  for (const s of buildingLayout({ style: 'townhouse', w: 6, d: 10, floors: 3 }).stairs) assert.equal(s.width, 0.95);
});

test('two flights facing across a stair hall narrow to keep a landing strip a turned building\'s walk grid passes (apartment block, lane BSGEN)', () => {
  // core/apartment-block: the ground flight on the hall's west wall arrives on landing-1, whose flight leaves from the east
  // wall; at full width (0.95 m) the strip between them was 0.98 m, which the walk grid of a turned block cuts (the upper
  // flats sealed off: fuzz walk world 573 -> 173 bad over four turned blocks). With plan.landing both narrow, keep their wall side and the doors.
  const plan = {"floors":[{"rooms":[{"id":"hall","rect":[4.5,4,7.5,11]},{"id":"flat-1","rect":[0,4,4.5,11]},{"id":"flat-2","rect":[7.5,4,12,11]},{"id":"flat-3","rect":[0,0,6,4]},{"id":"flat-4","rect":[6,0,12,4]}],"doors":[{"between":["hall","flat-1"]},{"between":["hall","flat-2"]},{"between":["hall","flat-3"]},{"between":["hall","flat-4"]}],"exterior":[{"room":"hall","wall":"s","kind":"door","at":0.5,"width":1.2}]},{"rooms":[{"id":"landing-1","rect":[4.5,4,7.5,11]},{"id":"flat-5","rect":[0,4,4.5,11]},{"id":"flat-6","rect":[7.5,4,12,11]},{"id":"flat-7","rect":[0,0,6,4]},{"id":"flat-8","rect":[6,0,12,4]}],"doors":[{"between":["landing-1","flat-5"]},{"between":["landing-1","flat-6"]},{"between":["landing-1","flat-7"]},{"between":["landing-1","flat-8"]}],"exterior":[]},{"rooms":[{"id":"landing-2","rect":[4.5,4,7.5,11]},{"id":"flat-9","rect":[0,4,4.5,11]},{"id":"flat-10","rect":[7.5,4,12,11]},{"id":"flat-11","rect":[0,0,6,4]},{"id":"flat-12","rect":[6,0,12,4]}],"doors":[{"between":["landing-2","flat-9"]},{"between":["landing-2","flat-10"]},{"between":["landing-2","flat-11"]},{"between":["landing-2","flat-12"]}],"exterior":[]}],"stairs":[{"from":0,"to":1,"room":"hall","wall":"w","at":1},{"from":1,"to":2,"room":"landing-1","wall":"e","at":1}],"size":[12,11]};
  // opt-in per plan (plan.landing): the revision placed before it keeps its exact full-width flights
  for (const s of (buildingLayout({ w: 12, d: 11, floors: 3, floorHeight: 2.8, roof: 'flat', plan }) as any).stairs) assert.equal(s.width, 0.95);
  const L: any = buildingLayout({ w: 12, d: 11, floors: 3, floorHeight: 2.8, roof: 'flat', plan: { ...plan, landing: LANDING_W } });
  const [a, b] = L.stairs.map((s: any) => s.rect);
  assert.ok(b[0] - a[2] >= LANDING_W - 1e-6, `landing strip ${(b[0] - a[2]).toFixed(2)} m`);
  for (const r of [a, b]) assert.ok(r[2] - r[0] >= MIN_STAIR_W - 1e-6, `flight width ${(r[2] - r[0]).toFixed(2)}`);
  assert.ok(Math.abs(a[0] + 1.44) < 0.02 && Math.abs(b[2] - 1.44) < 0.02, 'each keeps its wall side');
  const doors = L.openings.filter((o: any) => o.kind === 'door' && o.from === 'landing-1').map((o: any) => o.at.map((x: number) => +x.toFixed(2)));
  assert.deepEqual(doors, [[-1.5, 0.09], [1.5, 0.09], [-0.75, -1.5], [0.75, -1.5]], 'doors stay where the full-width flights put them');
});

test('a bare doorway (#2282): leaf: false is honoured only where the def opts in (core/hall@2), and the walls are the same', () => {
  const plan = (leaf?: false) => ({ floors: [{ rooms: [{ id: 'classroom', rect: [0, 0, 16, 19] }], exterior: [{ room: 'classroom', wall: 's', kind: 'door', width: 1.5, ...(leaf === false ? { leaf } : {}) }, { room: 'classroom', wall: 'n', kind: 'window', leaf: false }] }] });
  const params = (leaf?: false) => ({ w: 16, d: 19, floorHeight: 2.6, roof: 'none', plan: plan(leaf) });
  const bare = buildingLayout(params(false), { style: 'hall', bareDoors: true });
  assert.deepEqual(bare.openings.map((o) => [o.kind, o.leaf]), [['door', false], ['window', undefined]], 'a door has no leaf; a window takes no flag');
  assert.equal(buildingLayout(params(false), { style: 'hall' }).openings.some((o) => 'leaf' in o), false, 'core/hall@1 draws every leaf as before');
  assert.deepEqual(buildingPhysics(params(false), { style: 'hall', bareDoors: true }), buildingPhysics(params(), { style: 'hall' }), 'same walls, same opening');
});

test('a door-fitted revision (#2383): only its outside ground-floor doors are bare (at least 1.2 m), each takes a door, rooms and openings in place', () => {
  for (const [style, params] of [['cottage', {}], ['townhouse', { floors: 3 }], ['hall', { front: 'e' }]] as const) {
    const L = buildingLayout(params, { style, doorThings: true });
    const bare = L.openings.filter((o) => o.leaf === false);
    assert.ok(bare.length >= 1 && bare.every((o) => o.kind === 'door' && o.exterior && o.floor === 0 && o.to !== 'balcony'), style);
    assert.equal(L.openings.some((o) => o.kind === 'door' && !o.exterior && o.leaf === false), false, `${style}: inside doors keep their leaf`);
    const [a, b] = [buildingPhysics(params, { style, doorThings: true }), buildingPhysics(params, { style })];
    assert.deepEqual([a.rooms, a.openings?.map((o) => [o.id, o.at, o.width >= 1.2])], [b.rooms, b.openings?.map((o) => [o.id, o.at, o.width >= 1.2 || bare.some((x) => x.id === o.id)])], `${style}: same rooms and openings; bare doorways at least 1.2 m`);
    assert.equal(buildingDoorFits(params, { style, doorThings: true }, { p: [10, 5], r: Math.PI / 2 }).length, bare.length);
    assert.equal(buildingDoorFits(params, { style }, { p: [0, 0] }).length, 0, 'the old revision takes no doors');
  }
});

// #8772: a body's whole way over each flight, its feet rising evenly along the line as the engine reads it (sim::links).
const BODY = 0.28, CLEAR = 0.06, STEP = 0.22, TALL = 1.8, GAP = 1;
/** The flight's line every centimetre: [x, feet, z]. */
function feet(l: { path: [number, number][]; y0: number; y1: number }): [number, number, number][] {
  const run = [0]; l.path.forEach((p, i) => { if (i) run.push(run[i - 1] + Math.hypot(p[0] - l.path[i - 1][0], p[1] - l.path[i - 1][1])); });
  const total = run[run.length - 1], out: [number, number, number][] = [];
  for (let i = 1; i < l.path.length; i++) { const n = Math.max(1, Math.ceil((run[i] - run[i - 1]) / 0.01));
    for (let k = 0; k <= n; k++) { const u = k / n, [a, b] = [l.path[i - 1], l.path[i]]; out.push([a[0] + (b[0] - a[0]) * u, l.y0 + (l.y1 - l.y0) * (run[i - 1] + (run[i] - run[i - 1]) * u) / total, a[1] + (b[1] - a[1]) * u]); } }
  return out;
}
const from = (o: LocalOBB, x: number, z: number) => { const c = Math.cos(o.yaw), s = Math.sin(o.yaw), dx = x - o.c[0], dz = z - o.c[1]; return Math.hypot(Math.max(0, Math.abs(dx * c - dz * s) - o.half[0]), Math.max(0, Math.abs(dx * s + dz * c) - o.half[1])); };
const blocks = (b: Baked, id: string) => b.colliders.filter((o) => o.tag === `stairs:${id}`);

test('spiral stairs: every block is one riser, no more than a step over the last and over the floor the flight below arrives on (#8772)', () => {
  for (const args of [{ round: true, lantern: true }, { round: true, home: true }, { round: false }]) for (const w of [5, 6, 8]) for (const floorHeight of [2.4, 2.6, 2.8, 3, 3.4, 5]) {
    const p = { style: 'tower', w, d: w, floors: 5, floorHeight }, b = buildingPhysics(p, { ...args, stairGap: GAP }), L = buildingLayout(p, { ...args, stairGap: GAP }), old = buildingPhysics(p, args);
    for (const l of old.links!) assert.equal(blocks(old, l.id).length, 8, 'a revision without the gap keeps its 8 blocks');
    for (const l of b.links!) {
      const own = blocks(b, l.id).map((o) => o.y1); assert.equal(own.length, L.stairs.find((s) => s.id === l.id)!.risers);
      [l.y0, ...own].forEach((y, i, all) => { if (i) assert.ok(y > all[i - 1] && y - all[i - 1] <= STEP + 1e-9, `${l.id}: block ${i} rises ${(y - all[i - 1]).toFixed(3)} m`); });
      assert.ok(Math.abs(own[own.length - 1] - l.y1) < 2e-3, 'the last block is level with the floor above');
      // the way off the stair: what stands more than a step over the floor is no nearer than a body's room
      const head = l.path[l.path.length - 1], next = b.links!.find((m) => m.from === l.to);
      for (const o of next ? blocks(b, next.id) : []) if (o.y1 > l.y1 + STEP && o.y0 < l.y1 + TALL) assert.ok(from(o, head[0], head[1]) >= BODY + CLEAR, `${next!.id} stands in the landing of ${l.id}`);
    }
  }
});

test('spiral stairs with a gap: a body meets nothing but its own flight, all the way over, and the revisions without it keep their shape (#8772)', () => {
  let flights = 0, met = 0;
  for (const [args, w, floors, floorHeight] of [
    // Eden's towers and lighthouse
    ...[[5, 2, 3], [5, 3, 3], [5, 4, 2.8], [5, 4, 3], [5, 5, 2.6], [5, 5, 3], [7, 4, 3]].map((x) => [{ round: false }, ...x] as const), [{ round: true, lantern: true }, 6, 5, 2.6] as const,
  ] as [Record<string, unknown>, number, number, number][]) {
    const p = { style: 'tower', w, d: w, floors, floorHeight };
    const over = (b: Baked, l: NonNullable<Baked['links']>[number]) => b.colliders.filter((o) => o.tag !== `stairs:${l.id}` && feet(l).some(([x, y, z]) => o.y1 > y + STEP && o.y0 < y + TALL && from(o, x, z) < BODY + CLEAR - 1e-3));
    const b = buildingPhysics(p, { ...args, stairGap: GAP }), old = buildingPhysics(p, args);
    for (const l of b.links!) { flights++;
      assert.deepEqual(over(b, l).map((o) => o.tag), [], `${w} m, ${floors} floors of ${floorHeight} m, ${l.id}`); }
    met += old.links!.filter((l) => over(old, l).some((o) => o.tag!.startsWith('stairs:'))).length;
    assert.deepEqual(b.links!.map((l) => l.path[0]), old.links!.map((l) => l.path[0]), 'every flight starts where it did');
    assert.deepEqual(b.colliders.filter((o) => o.tag!.startsWith('wall:')), old.colliders.filter((o) => o.tag!.startsWith('wall:')), 'no wall or window moves');
    assert.ok(b.colliders.filter((o) => o.tag === 'rail').length > 0, 'a rail still stands round the floor');
  }
  assert.ok(flights >= 20 && met > 0, `${met} of ${flights} flights met the next without the gap`);
});

test('straight stairs: a body keeps its room from every wall and rail all along a flight, in compact houses too (#8772)', () => {
  let turned = 0, met = 0;
  // the sizes of Eden's eleven cottages whose flights ran into the end wall, then a sweep of compact ones
  const sizes = [[7, 6.5, 3.4], [4.525, 4.5, 2.7], [5.887, 5.163, 2.7], [6.423, 4.5, 2.7], [5.61, 5.058, 2.7], [5.987, 5.042, 2.7], [5.65, 5, 2.7], [6.344, 6.253, 2.8], [6.542, 6.843, 2.8]];
  for (const [w, d, floorHeight] of sizes) for (const front of ['s', 'e']) {
    const [pw, pd] = front === 's' ? [w, d] : [d, w], params = { w: pw, d: pd, floors: 2, floorHeight, front }, args = { style: 'cottage', doorThings: 2 };
    const b = buildingPhysics(params, { ...args, stairTurn: 0.4 }), old = buildingPhysics(params, args);
    assert.deepEqual({ ...b, links: 0 }, { ...old, links: 0 }, 'only the line differs');
    for (const l of old.links!) if (old.colliders.some((o) => !o.tag!.startsWith('stairs:') && feet(l).some(([x, y, z]) => o.y1 > y + STEP && o.y0 < y + TALL && from(o, x, z) < BODY + CLEAR - 1e-3))) met++;
    for (const l of b.links!) { turned++;
      const hit = b.colliders.find((o) => !o.tag!.startsWith('stairs:') && feet(l).some(([x, y, z]) => o.y1 > y + STEP && o.y0 < y + TALL && from(o, x, z) < BODY + CLEAR - 1e-3));
      assert.equal(hit, undefined, `cottage ${w} x ${d}, front ${front}: the body meets ${hit?.tag} on ${l.id}`);
    }
  }
  assert.equal(turned, sizes.length * 2);
  assert.ok(met > 0, 'the revisions without it keep the line that met the wall');
});
