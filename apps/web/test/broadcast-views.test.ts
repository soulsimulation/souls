import assert from 'node:assert/strict';
import { test } from 'node:test';
import { viewsFor, clusters, aerial, worldOrbit, sunInLens, sunClear, nightRank, AERIAL_LOW, AERIAL_HIGH, SUN_CLEAR, type FoundView } from '../src/camera/broadcast-views.ts';
import { makeMove, type MoveType } from '../src/WorldTour.ts';
import { WorldDirector, drawLandmark, MEMORY, type DirectorInput, type DirectorChoice, type Landmark } from '../src/WorldDirector.ts';
import { stories, type Story, type StoryActivity } from '../src/camera/broadcast-interest.ts';

// #6511 (live director 6): vistas and aerials in every world (camera/broadcast-views.ts) and the director's use of them.
const body = (id: string, x: number, z: number, activity = 'idle', y = 0) => ({ id, p: [x, y, z], activity });
const three = [body('a', 100, 100), body('b', 104, 101), body('c', 101, 106)];
const hamlet = { named: [], bodies: three, bounds: [60, 60, 160, 160] as [number, number, number, number], built: 14, daylight: .8, sun: null };
const DEG = Math.PI / 180;
const angle = (eye: readonly number[], target: readonly number[], sun: readonly number[]) => {
  const v = [target[0] - eye[0], target[1] - eye[1], target[2] - eye[2]], l = Math.hypot(...v);
  return Math.acos((v[0] * sun[0] + v[1] * sun[1] + v[2] * sun[2]) / l) / DEG;
};
/** Every pose WorldTour can make of a view, sampled finely. */
const poses = (v: FoundView) => (['flyover', 'crane-up', 'crane-down', 'dolly', 'orbit', 'push', 'glide', 'detail'] as MoveType[])
  .flatMap(t => [1, -1].flatMap(side => { const m = makeMove(v, t, 15, side as 1 | -1); return Array.from({ length: 21 }, (_, i) => m.at(i / 20)); }));

test('#6511 A1: a world with no named thing and three Souls together has at least two views: the world orbit and the area', () => {
  const v = viewsFor(hamlet);
  assert.ok(v.length >= 2, 'views: ' + v.map(x => x.id).join());
  assert.deepEqual(v.map(x => x.kind), ['world', 'area']);
  const area = v[1], [x, y, z] = area.p, t = area.target;
  assert.equal(area.id, 'area:3,3', 'the 30 m cell holding the middle of the three');
  assert.ok(y - t[1] >= AERIAL_LOW && y - t[1] <= AERIAL_HIGH, 'the aerial is 35 to 60 m up: ' + (y - t[1]));
  const down = Math.atan2(y - t[1], Math.hypot(x - t[0], z - t[2])) / DEG;
  assert.ok(Math.abs(down - 40) < 1, 'looking down about 40°: ' + down);
  // (on main, WorldBroadcast.viewsOf answers null for this world: no named thing, no view at all)
  assert.equal(viewsFor({ ...hamlet, bodies: three.slice(0, 2) }).length, 1, 'two Souls are no area: the world orbit alone');
});

test('#6511 clusters: a 30 m grid, neighbours merged; three or more', () => {
  const far = [body('d', 400, 400), body('e', 401, 400)];
  assert.deepEqual(clusters([...three, ...far]).map(c => c.n), [3]);
  // a group across a cell line is one area, not two of one and two
  const across = [body('a', 29, 0), body('b', 31, 0), body('c', 30, 2), body('d', 28, 3)];
  assert.deepEqual(clusters(across).map(c => c.n), [4]);
});

test('#6511 A2: the sun is never within 25° of the lens on any move of an aerial or the world orbit', () => {
  const cl = clusters(three)[0];
  for (let a = 0; a < 360; a += 15) for (const el of [5, 20, 35, 50]) {
    const sun = [Math.cos(el * DEG) * Math.cos(a * DEG), Math.sin(el * DEG), Math.cos(el * DEG) * Math.sin(a * DEG)];
    const v = aerial(cl, .35, sun);
    if (v) for (const q of poses(v).filter(q => q.position[1] - v.target[1] > 30)) assert.ok(angle(q.position, q.target, sun) >= SUN_CLEAR - 1e-6, `sun ${a}°/${el}°`);
    assert.ok(sunClear(v ?? worldOrbit(hamlet.bounds, 14, () => 0, sun), sun) || !v, 'a view is offered only with the sun clear');
  }
  // the sun straight down the arrival side's sightline: that side is refused, another taken
  const first = aerial(cl, .8, null)!, d = [first.target[0] - first.p[0], first.target[1] - first.p[1], first.target[2] - first.p[2]], n = Math.hypot(...d);
  const sun = d.map(x => x / n), turned = aerial(cl, .8, sun)!;
  assert.ok(sunInLens(first.p, first.target, sun) && !sunInLens(turned.p, turned.target, sun), 'turned away from the sun');
});

test('#6511 A2: the night order: views with a Soul near (as #5182), then lit things, water and open ground last', () => {
  const L: Landmark[] = [
    { id: 'lake', label: 'Lake', p: [0, 20, 40], target: [0, 0, 0], rank: nightRank({ id: 'lake', label: 'Lake' }) },
    { id: 'world:overview', label: 'Overview', p: [300, 40, 300], target: [260, 0, 260], rank: 2 },
    { id: 'plaza', label: 'Plaza', p: [-200, 20, 40], target: [-200, 0, 0], rank: nightRank({ id: 'plaza', label: 'Plaza' }) },
    { id: 'hill', label: 'Hill', p: [500, 20, 40], target: [500, 0, 0], rank: nightRank({ id: 'hill', label: 'Hill' }) }];
  assert.deepEqual(L.map(l => l.rank), [2, 2, 0, 1]);
  const input = (bodies: DirectorInput['bodies']): DirectorInput => ({ bodies, speaking: new Map(), now: 0, landmarks: L, daylight: .1 });
  for (let s = 0; s < 20; s++) assert.equal(drawLandmark(input([body('a', 1000, 1000)]), [], () => s / 20)?.id, 'plaza', 'nobody near a view: the lit one');
  const noLit = { ...input([body('a', 1000, 1000)]), landmarks: L.filter(l => l.id !== 'plaza') };
  for (let s = 0; s < 20; s++) assert.equal(drawLandmark(noLit, [], () => s / 20)?.id, 'hill', 'then the rest, water and open ground last');
  assert.equal(drawLandmark(input([body('a', 2, 2)]), [], () => .5)?.id, 'lake', 'a Soul near the lake: #5182 keeps it first');
  const day = { ...input([body('a', 1000, 1000)]), daylight: .8 };
  assert.equal(new Set(Array.from({ length: 40 }, (_, s) => drawLandmark(day, [], () => s / 40)?.id)).size, 4, 'by day, all');
});

test('#6511 A2: the bridge picks the view nearest the next story; the 5-minute rule keeps a shown view out while others exist', () => {
  const L: Landmark[] = [{ id: 'a', label: 'A', p: [0, 20, 40], target: [0, 0, 0] }, { id: 'b', label: 'B', p: [100, 20, 40], target: [100, 0, 0] }, { id: 'c', label: 'C', p: [200, 20, 40], target: [200, 0, 0] }];
  const input: DirectorInput = { bodies: [body('x', 90, 5)], speaking: new Map(), now: 0, landmarks: L };
  for (let s = 0; s < 10; s++) assert.equal(drawLandmark(input, [], () => s / 10, new Set(), [190, 10])?.id, 'c');
  assert.equal(drawLandmark(input, [], () => 0, new Set(['c']), [190, 10])?.id, 'b', 'shown in the last five minutes: the next nearest');
  assert.equal(drawLandmark(input, [], () => 0, new Set(['a', 'b', 'c']), [190, 10])?.id, 'c', 'all shown: the nearest still');
  // the director: an area view shown is not drawn again within MEMORY (300 s) while another view exists
  const d = new WorldDirector(1, { cast: true }), V: Landmark[] = [{ id: 'world:overview', label: 'Overview', p: [0, 40, 60], target: [0, 0, 0] }, { id: 'area:3,3', label: 'Where 3 Souls are', p: [100, 40, 140], target: [100, 0, 100] }];
  d.remember({ key: 'view:area:3,3', souls: [], t0: 0, t1: 20, scale: null, move: 'flyover', view: 'area:3,3', place: null, tier: null });
  const seen = new Set<string>();
  for (let t = 20; t < 20 + MEMORY - 30; t += .25) { const c = d.choose({ bodies: three, speaking: new Map(), now: t, landmarks: V }); if (c?.kind === 'landmark' && t > 30) seen.add(c.landmark.id); }
  assert.deepEqual([...seen], ['world:overview']);
});

// The director over a scene every 0.25 s, the stories made as the stage makes them.
type Scene = (t: number) => { input: Omit<DirectorInput, 'stories'>; activities: StoryActivity[] };
function film(d: WorldDirector, scene: Scene, from: number, to: number) {
  let before: Story[] | null = null; const out: { t: number; c: DirectorChoice | null }[] = [];
  for (let t = from; t < to; t += .25) { const { input, activities } = scene(t); before = stories({ activities, bodies: input.bodies, speaking: input.speaking, now: t, before }); out.push({ t, c: d.choose({ ...input, stories: before }) }); }
  return out;
}
const L3: Landmark[] = [{ id: 'commons', label: 'Commons', p: [35, 20, 35], target: [8, 1, 0] }, { id: 'market', label: 'Market', p: [83, 12, 42], target: [70, 1, 29] }, { id: 'farm', label: 'Farm', p: [-40, 15, 10], target: [-30, 1, 0] }];

test('#6511: with a story live, a view every 60 to 90 s, at most 15% of the air time, the one nearest the story', () => {
  const scene: Scene = t => ({ input: { bodies: [body('a', 70, 30, 'sit'), body('b', 71, 30, 'sit'), body('c', 70, 31, 'sit'), body('w', -30 + (t % 20), 0, 'walk')], speaking: new Map(), now: t, landmarks: L3 },
    activities: [{ id: 'table', started: true, members: [{ body: 'a' }, { body: 'b' }, { body: 'c' }] }] });
  const shot = film(new WorldDirector(5, { cast: true, stories: true }), scene, 0, 400).filter(x => x.t >= 30);
  const views = shot.filter(x => x.c?.kind === 'landmark');
  assert.ok(views.length / shot.length <= .15, 'views ' + (100 * views.length / shot.length).toFixed(1) + '% of air time');
  const starts = views.filter((x, i, a) => i === 0 || a[i - 1].t !== x.t - .25);
  assert.ok(starts.length >= 3, 'a view now and then: ' + starts.map(x => x.t).join());
  for (let i = 1; i < starts.length; i++) assert.ok(starts[i].t - starts[i - 1].t >= 60 - 1e-9, 'never two within 60 s: ' + starts.map(x => x.t).join());
  for (const x of starts) assert.ok(x.c?.kind === 'landmark' && x.c.landmark.id === 'market' && x.c.bridge, 'the view nearest the story (the market): ' + (x.c?.kind === 'landmark' && x.c.landmark.id));
});

test('#6511 A4 the quiet world: each view once in the five minutes, run on, walkers in turn between; nobody standing idle while a view exists', () => {
  const scene: Scene = t => ({ input: { bodies: [body('i', -80, -80, 'idle'), body('j', -76, -80, 'idle'), body('w', -30 + (t % 30) * 1.2, 0, 'walk'), body('v', 60, -10 + (t % 30) * 1.2, 'walk')], speaking: new Map(), now: t, landmarks: L3 }, activities: [] });
  const all = film(new WorldDirector(7, { cast: true, stories: true }), scene, 0, 300), shot = all.filter(x => x.t >= 30);
  const starts = all.filter((x, i, a) => x.c?.kind === 'landmark' && a[i - 1]?.c?.key !== x.c.key).map(x => x.c?.kind === 'landmark' ? x.c.landmark.id : '');
  assert.deepEqual([...starts].sort(), ['commons', 'farm', 'market'], 'each view once: ' + starts.join());
  const views = shot.filter(x => x.c?.kind === 'landmark').length / shot.length;
  assert.ok(views > .1 && views <= .6, 'views ' + (100 * views).toFixed(0) + '% of air time (three views, each once)');
  assert.ok(!shot.some(x => x.c?.kind === 'subjects' && x.c.members.some(m => m === 'i' || m === 'j')), 'an idle Soul never chosen');
  assert.ok(shot.some(x => x.c?.kind === 'subjects' && x.c.focus === 'w') && shot.some(x => x.c?.kind === 'subjects' && x.c.focus === 'v'), 'walkers in turn');
});

test('#6511 while Souls act, a wide shot of the planner\'s is the establishing beat: no view within 45 s of one', () => {
  const scene: Scene = t => ({ input: { bodies: [body('a', 70, 30, 'sit'), body('b', 71, 30, 'sit'), body('c', 70, 31, 'sit')], speaking: new Map(), now: t, landmarks: L3 },
    activities: [{ id: 'table', started: true, members: [{ body: 'a' }, { body: 'b' }, { body: 'c' }] }] });
  // a W shot every 40 s (as the planner frames an activity starting), remembered as the rundown closes it
  const d = new WorldDirector(9, { cast: true, stories: true }), wides = [50, 90, 130, 170];
  let before: Story[] | null = null; const views: number[] = [];
  for (let t = 0; t < 300; t += .25) {
    for (const w of wides) if (t === w) d.remember({ key: 'activity:table', souls: ['a', 'b', 'c'], t0: w - 6, t1: w, scale: 'W', move: 'still', view: null, place: null, tier: 1 });
    const { input, activities } = scene(t); before = stories({ activities, bodies: input.bodies, speaking: input.speaking, now: t, before });
    const c = d.choose({ ...input, stories: before }); if (c?.kind === 'landmark' && t >= 30 && !views.includes(c.since)) views.push(c.since);
  }
  assert.ok(views.every(v => !wides.some(w => v >= w && v - w < 45)), 'views at ' + views.join() + ', wides end at ' + wides.join());
  assert.ok(views.some(v => v > 215), 'once the wides stop, a view again: ' + views.join());
});

test('#6511 the quiet world with every view shown and nobody walking: a view again, never a Soul standing idle', () => {
  const scene: Scene = t => ({ input: { bodies: [body('i', -80, -80, 'idle'), body('j', -76, -80, 'idle')], speaking: new Map(), now: t, landmarks: L3.slice(0, 2) }, activities: [] });
  // (#7048: near no view, the first choice is one of them; then views only)
  const first = film(new WorldDirector(3, { cast: true, stories: true }), scene, 0, 300), lead = first.findIndex(x => x.c?.kind === 'landmark');
  assert.ok(lead > 0 && first.slice(0, lead).every(x => x.c?.kind === 'subjects' && x.c.key === first[0].c?.key), 'a Soul first: ' + first[0].c?.key);
  const all = first.slice(lead);
  assert.ok(all.every(x => x.c?.kind === 'landmark'), 'views only: ' + [...new Set(all.map(x => x.c?.key))].join());
  const starts = all.filter((x, i, a) => a[i - 1]?.c?.key !== x.c?.key).map(x => x.c?.key);
  assert.ok(starts.length >= 3 && new Set(starts).size === 2, 'both views, each again: ' + starts.join());
});

test('#6511 A4: two Souls apart in a world with nothing named: the world orbit and a view of each of its largest built places', () => {
  const house = (x: number, z: number) => Array.from({ length: 5 }, (_, i) => ({ p: [x + i * 2, 0, z + (i % 2) * 3], top: 4 }));
  const things = [...house(0, 0), ...house(90, 40), ...house(-120, 80), ...house(200, -150), { p: [400, 0, 400], top: 1 }];
  const v = viewsFor({ ...hamlet, bodies: [body('a', 0, 0), body('b', 90, 40)], things });
  assert.equal(v[0].id, 'world:overview');
  assert.deepEqual(v.slice(1).map(x => x.id).sort(), ['built:-10,6', 'built:0,0', 'built:17,-13'], 'then the three largest places (of four alike, three; a lone shed is none)');
  assert.deepEqual(viewsFor({ ...hamlet, bodies: [], things: [...house(0, 0), ...house(24, 0)] }).slice(1).map(x => x.id).sort(), ['built:0,0', 'built:2,0'], 'two houses 24 m apart are two places');
  for (const x of v.slice(1)) { const d = Math.hypot(x.p[0] - x.target[0], x.p[2] - x.target[2]); assert.ok(d >= 10 && d <= 70 && x.p[1] > x.target[1] + 2, x.id); }
  assert.equal(viewsFor({ ...hamlet, named: [{ id: 'god:a', label: 'Cottage', p: [0, 10, 30], target: [0, 0, 0] }], bodies: [], things }).length, 1, 'with something named: the named views alone');
});

test('#6511 built places from the space map: 8 m blocks of hard cover standing 1.5 m or more; soft cover and low things are none', async () => {
  const { builtFromMap } = await import('../src/camera/broadcast-views.ts');
  const tile = (tx: number, tz: number, fill: (i: number, j: number) => [number, number, number] | null) => {
    const n = 64 * 64, t = { tx, tz, base: 0, ground: new Int16Array(n), bottom: new Int16Array(n).fill(1), top: new Int16Array(n), flags: new Uint8Array(n) };
    for (let j = 0; j < 64; j++) for (let i = 0; i < 64; i++) { const f = fill(i, j); if (f) { const c = j * 64 + i; t.bottom[c] = 0; t.top[c] = f[0]; t.flags[c] = f[1]; t.ground[c] = f[2]; } }
    return t;
  };
  // a 4 m × 4 m house (8 × 8 cells, 3 m) in the first block; a tree canopy (soft) and a low wall elsewhere
  const things = builtFromMap([tile(1, 0, (i, j) => i < 8 && j < 8 ? [300, 0, 0] : i >= 16 && i < 24 && j < 8 ? [500, 2, 0] : i >= 32 && j < 2 ? [80, 0, 0] : null)]);
  assert.deepEqual(things, [{ p: [36, 0, 4], top: 3 }]);
});

test('#6511 with a story live and nobody else to turn to, views still keep 60 s apart (the floor\'s turn away waits for one)', () => {
  const scene: Scene = t => ({ input: { bodies: [body('a', 70, 30, 'sit'), body('b', 71, 30, 'sit'), body('c', 70, 31, 'sit')], speaking: new Map(), now: t, landmarks: L3 },
    activities: [{ id: 'table', started: true, members: [{ body: 'a' }, { body: 'b' }, { body: 'c' }] }] });
  const shot = film(new WorldDirector(9, { cast: true, stories: true }), scene, 0, 400);
  const starts = shot.filter((x, i, a) => x.c?.kind === 'landmark' && a[i - 1]?.c?.kind !== 'landmark').map(x => x.t);
  assert.ok(starts.length >= 3, 'views: ' + starts.join());
  for (let i = 1; i < starts.length; i++) assert.ok(starts[i] - starts[i - 1] >= 60 - 1e-9, 'views at ' + starts.join());
  assert.ok(shot.filter(x => x.t >= 30 && x.c?.kind === 'landmark').length / shot.filter(x => x.t >= 30).length <= .15);
});
