// W7 soundscape planning (no WebAudio): lists of sounds per def, variants per instance, ambience by place and time,
// residents' chatter and footsteps, the visitor's feet, and settings that persist.
//   node --test apps/web/src/gen-mesh/sound-plan.test.ts
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { componentsSchema, coreLibrary } from '@souls/world-compiler';
import { ambienceAt, condition, DEFAULT_SETTINGS, defSpecs, distanceTo, emittersOf, exposureAt, impliedSpecs, treeIndex, treesOf, loadSettings, Movement, saveSettings, SETTINGS_KEY, specsOf, variantOf, VARIANTS, KINDS, MASTER_DEFAULT, QueuedNotes } from './sound-plan.ts';

test('a def may carry one sound or a list; unknown kinds are dropped; the schema accepts both', () => {
  assert.equal(specsOf({ components: { sound: { kind: 'water', radius: 10, volume: 0.5 } } } as never).length, 1);
  const two = specsOf({ components: { sound: { kind: 'water', radius: 10, volume: 0.5, also: [{ kind: 'hum', radius: 6, volume: 0.2 }, { kind: 'nope' }] } } } as never);
  assert.deepEqual(two.map((s) => s.kind), ['water', 'hum']);
  assert.ok(componentsSchema.safeParse({ sound: { kind: 'water', also: [{ kind: 'chatter', variant: 2 }] } }).success);
  assert.ok(componentsSchema.safeParse({ sound: { kind: 'crickets' } }).success);
  assert.ok(!componentsSchema.safeParse({ sound: { kind: 'kazoo' } }).success);
  assert.ok(!componentsSchema.safeParse({ sound: { kind: 'water', also: [] } }).success);
});

test('every kind has more than one voicing, and instances spread over them', () => {
  for (const k of KINDS) assert.ok(VARIANTS[k] >= 2, k);
  const seen = new Set<number>(); for (let i = 0; i < 40; i++) seen.add(variantOf('birds', `fountain-${i}`));
  assert.equal(seen.size, VARIANTS.birds);
  assert.equal(variantOf('music', 'x', 6), 6 % VARIANTS.music);   // a pinned variant wins
});

test('emittersOf: each spec of a multi-sound def is its own emitter with its own variant', () => {
  const def = { components: { sound: { kind: 'water', radius: 10, volume: 0.5, also: [{ kind: 'birds', radius: 20, volume: 0.3 }] } }, state: { on: { default: true } }, form: 'point', size: { box: [1, 2, 1] } };
  const model = {
    entities: new Map([['f1', { id: 'f1', def: 'd', in: { parent: 'world' }, params: { soundVariant: 2 } }], ['f2', { id: 'f2', def: 'd', in: { parent: 'world' }, params: {} }]]),
    resolvedDef: () => def, worldPose: () => ({ x: 1, y: 0, z: 2, s: 1 }), terrain: { sample: () => 0, peek: () => 0 },
  };
  const em = emittersOf(model as never);
  assert.deepEqual(em.map((e) => e.id), ['f1#0', 'f1#1', 'f2#0', 'f2#1']);
  assert.equal(em[0].spec.variant, 2);
  assert.deepEqual(em[0].pts, [[1, 1, 2]]);
  assert.ok(em.every((e) => e.source === 'object' && e.state.on === true));
});

test('ambience: no wind bed (lane S3), birds by day, crickets by night, waves near water, muffled indoors', () => {
  const base = { x: 10, y: 1.7, z: 10, ground: 0, night: 0, covered: false, waters: [] as never[] };
  const day = ambienceAt(base), night = ambienceAt({ ...base, night: 1 });
  assert.ok(!day.some((e) => e.spec.kind === 'wind') && !ambienceAt({ ...base, y: 60, exposure: 1 }).some((e) => e.spec.kind === 'wind'));
  assert.ok(day.some((e) => e.spec.kind === 'birds') && !day.some((e) => e.spec.kind === 'crickets'));
  assert.ok(night.some((e) => e.spec.kind === 'crickets') && !night.some((e) => e.spec.kind === 'birds'));
  const lake = ambienceAt({ ...base, waters: [{ area: [[0, 0], [5, 0], [5, 5], [0, 5]], level: 0 }] });
  assert.ok(lake.some((e) => e.spec.kind === 'waves' && e.area));
  const inside = ambienceAt({ ...base, covered: true });
  const birds = (a: ReturnType<typeof ambienceAt>) => a.filter((e) => e.spec.kind === 'birds').reduce((v, e) => v + e.spec.volume, 0);
  assert.ok(birds(inside) < birds(day));
  // deterministic: the same place gives the same singers
  assert.deepEqual(ambienceAt(base).map((e) => e.id), day.map((e) => e.id));
});

test('residents: footsteps where they walk, chatter where two or more stand together; the visitor walks at eye height', () => {
  const m = new Movement(), cam = { x: 0, y: 1.7, z: 0, ground: 0 };
  m.emitters([{ id: 'a', p: [0, 0, 0] }, { id: 'b', p: [2, 0, 0] }, { id: 'c', p: [20, 0, 0] }], cam, 0);
  const out = m.emitters([{ id: 'a', p: [0, 0, 0] }, { id: 'b', p: [2, 0, 0] }, { id: 'c', p: [20.5, 0, 0] }], { ...cam, x: 0.5 }, 0.5);
  assert.ok(out.some((e) => e.id === 'res:steps:c' && e.spec.kind === 'footsteps'));
  assert.ok(out.some((e) => e.id === 'res:chatter:a+b' && e.spec.kind === 'chatter' && e.state.size === 2));
  assert.ok(out.some((e) => e.id === 'me:steps' && e.source === 'visitor'));
  const high = m.emitters([], { x: 3, y: 40, z: 0, ground: 0 }, 1.0);
  assert.ok(!high.some((e) => e.id === 'me:steps'), 'no footsteps from an overhead camera');
});

test('settings: quiet by default, music on (the playlist, lane S3), remembered, robust to junk and to storage failures', () => {
  assert.deepEqual(loadSettings(null), { ...DEFAULT_SETTINGS });
  assert.ok(MASTER_DEFAULT <= 0.35 && DEFAULT_SETTINGS.music === true && DEFAULT_SETTINGS.muted === false);
  const mem = new Map<string, string>(), store = { getItem: (k: string) => mem.get(k) ?? null, setItem: (k: string, v: string) => void mem.set(k, v) };
  saveSettings(store, { muted: true, volume: 0.2, music: true });
  assert.deepEqual(loadSettings(store), { muted: true, volume: 0.2, music: true });
  mem.set(SETTINGS_KEY, '{bad'); assert.deepEqual(loadSettings(store), { ...DEFAULT_SETTINGS });
  saveSettings({ getItem: () => null, setItem: () => { throw new Error('quota'); } }, DEFAULT_SETTINGS);   // must not throw
});

// ---- release 0.6: a fuller soundscape
const fakeModel = (ents: [string, string, [number, number]][], defs: Record<string, unknown>) => ({
  entities: new Map(ents.map(([id, def, p]) => [id, { id, def, in: { parent: 'world' }, params: {}, p }])),
  resolvedDef: (d: string) => defs[d], worldPose: (e: { p: [number, number] }) => ({ x: e.p[0], y: 0, z: e.p[1], s: 1 }), terrain: { sample: () => 0, peek: () => 0 },
});

test('implied sounds: things sound like what they are; sounding things gain a second sound; no phantom work', () => {
  const kinds = (d: unknown) => impliedSpecs(d as never).map((s) => `${s.kind}${s.when ? '@' + s.when : ''}`);
  assert.deepEqual(kinds({ name: 'core-tree', form: 'point', tags: ['plant', 'tree', 'oak'] }), ['leaves']);
  assert.equal(impliedSpecs({ name: 'core-pine', tags: ['tree', 'pine'] } as never)[0].variant, 1);
  assert.deepEqual(kinds({ name: 'core-woodland', form: 'area', tags: ['cover', 'forest', 'plant'] }), ['leaves']);
  assert.deepEqual(kinds({ name: 'core-log', tags: ['log', 'wood', 'forest'] }), []);
  assert.deepEqual(kinds({ name: 'core-flower-bed', tags: ['plant', 'flowers', 'garden'] }), ['bees@day']);
  assert.deepEqual(kinds({ name: 'core-reedbed', form: 'area', tags: ['cover', 'water', 'plant'] }), ['frogs@night', 'leaves']);
  assert.deepEqual(kinds({ name: 'core-duck', tags: ['creature', 'duck', 'bird', 'water'] }), ['waterfowl@day']);
  assert.deepEqual(kinds({ name: 'core-flag', tags: [] }), ['flag']);
  assert.deepEqual(kinds({ name: 'core-mars-white-fridge', tags: ['mars', 'kitchen', 'fridge'] }), ['hum']);
  assert.deepEqual(kinds({ name: 'core-mars-kitchen', tags: ['mars', 'building', 'kitchen'] }), [], 'a kitchen with nobody in it is silent');
  assert.deepEqual(kinds({ name: 'core-fountain', tags: ['fountain', 'water'], components: { sound: { kind: 'water', radius: 14, volume: 0.5 } } }), ['water', 'birds@day']);
  assert.deepEqual(kinds({ name: 'core-watermill', tags: ['water', 'mill'], components: { sound: { kind: 'water', radius: 22, volume: 0.5, when: 'on' } } }), ['stream']);
  // and the fountain sounds as three emitters: its own water, the drip and the pigeons
  const fountain = { name: 'core-fountain', form: 'point', tags: ['fountain'], size: { box: [2, 2, 2] }, components: { sound: { kind: 'water', radius: 14, volume: 0.5 } } };
  const em = emittersOf(fakeModel([['f', 'fo', [0, 0]]], { fo: fountain }) as never);
  assert.deepEqual(em.map((e) => `${e.id}:${e.spec.kind}`), ['f#0:water', 'f#1:water', 'f#2:birds']);
});

test('#1571: a def\'s specs are made once per def object, frozen; the fountain re-voicing copies; a fresh def misses', () => {
  const fountain = { name: 'core-fountain', form: 'point', tags: ['fountain'], size: { box: [2, 2, 2] }, components: { sound: { kind: 'water', radius: 14, volume: 0.5 } } };
  const a = defSpecs(fountain as never);
  assert.equal(defSpecs(fountain as never), a, 'cached per def object');
  assert.ok(Object.isFrozen(a.own) && Object.isFrozen(a.own[0]) && Object.isFrozen(a.implied[0]));
  const once = emittersOf(fakeModel([['f', 'fo', [0, 0]], ['g', 'fo', [5, 0]]], { fo: fountain }) as never);
  const twice = emittersOf(fakeModel([['f', 'fo', [0, 0]], ['g', 'fo', [5, 0]]], { fo: fountain }) as never);
  assert.deepEqual(twice, once, 'the same emitters scan after scan');
  assert.equal(once[0].spec.variant, 0, 'the fountain\'s own water is the splashing voicing');
  assert.equal(a.own[0].variant, undefined, 'the cached spec is not changed');
  const merged = { ...fountain };   // a merged (extending) def: a fresh object per resolve
  assert.notEqual(defSpecs(merged as never), a); assert.deepEqual(defSpecs(merged as never), a);
});

test('a wood rustles as one voice per cluster, louder than a single tree; the distance is to the nearest tree', () => {
  const tree = { name: 'core-tree', form: 'point', tags: ['tree'], size: { box: [4, 8, 4] } };
  const ents: [string, string, [number, number]][] = [['lone', 't', [100, 100]]];
  for (let i = 0; i < 12; i++) ents.push([`w${i}`, 't', [2 + (i % 4) * 4, 2 + Math.floor(i / 4) * 5]]);
  const em = emittersOf(fakeModel(ents, { t: tree }) as never).filter((e) => e.spec.kind === 'leaves');
  assert.equal(em.length, 2, 'one cluster for the wood, one for the lone tree');
  const wood = em.find((e) => e.pts.length === 12)!, lone = em.find((e) => e.pts.length === 1)!;
  assert.ok(wood.cloud && wood.spec.volume > lone.spec.volume && wood.spec.volume <= 0.3);
  assert.ok(distanceTo(wood, 2, 4, 2) < 0.01);
  // the trees index puts birds in the wood, not in the open
  const idx = treeIndex(treesOf(fakeModel(ents, { t: tree }) as never));
  assert.equal(idx.count, 13);
  const base = { y: 1.7, ground: 0, night: 0, covered: false, waters: [] as never[], trees: idx };
  const inWood = ambienceAt({ ...base, x: 8, z: 8 }).filter((e) => e.spec.kind === 'birds');
  assert.ok(inWood.some((e) => e.id === 'amb:birds:0,0' && e.pts[0][1] > 2), 'a singer up in a tree of the wood');
  const far = ambienceAt({ ...base, x: 400, z: 400 }).filter((e) => e.spec.kind === 'birds');
  assert.ok(far.every((e) => e.spec.volume <= 0.1 + 1e-9), 'beside a wooded world, open ground has only rare quiet birds');
});

test('exposure still measures open, high ground (reported in state); the sea follows the listener', () => {
  const crowd: [number, number, number][] = Array.from({ length: 10 }, (_, i) => [i, 2, 0] as [number, number, number]);
  const sheltered = exposureAt(0, 0, 0, 0, crowd), open = exposureAt(0, 0, 0, 0, []), hill = exposureAt(0, 0, 14, 0, []);
  assert.ok(sheltered < open && open < hill && hill === 1, `${sheltered} ${open} ${hill}`);
  const shore = ambienceAt({ x: 0, y: 1.7, z: 0, ground: 0.5, night: 0, covered: false, waters: [] as never[], seaLevel: 0 });
  assert.ok(shore.find((e) => e.id === 'amb:sea')?.follow === true);
});

test('day/night conditions follow the world clock; frogs at ponds by night, gulls over the sea by day', () => {
  assert.equal(condition('night', {}, 0.9), true); assert.equal(condition('day', {}, 0.9), false); assert.equal(condition('!night', {}, 0.1), true);
  assert.equal(condition('night', { night: false }, 0.9), false, "an entity's own state wins");
  const base = { x: 2, y: 1.7, z: 2, ground: 0, covered: false, waters: [{ area: [[0, 0], [5, 0], [5, 5], [0, 5]] as [number, number][], level: 0 }] };
  assert.ok(ambienceAt({ ...base, night: 1 }).some((e) => e.spec.kind === 'frogs' && e.area));
  assert.ok(!ambienceAt({ ...base, night: 0 }).some((e) => e.spec.kind === 'frogs'));
  const sea = { x: 0, y: 1.7, z: 0, ground: 0.5, covered: false, waters: [], seaLevel: 0 };
  assert.ok(ambienceAt({ ...sea, night: 0 }).some((e) => e.id === 'amb:gulls' && e.spec.kind === 'waterfowl'));
  assert.ok(!ambienceAt({ ...sea, night: 1 }).some((e) => e.id === 'amb:gulls'));
});

test('a resident who is speaking murmurs where they stand, alone or not; silent residents do not', () => {
  const m = new Movement(), cam = { x: 0, y: 1.7, z: 0, ground: 0 };
  const out = m.emitters([{ id: 'a', p: [5, 0, 5], speaking: true }, { id: 'b', p: [30, 0, 0] }], cam, 0);
  const talk = out.filter((e) => e.id.startsWith('res:talk:'));
  assert.deepEqual(talk.map((e) => e.id), ['res:talk:a']);
  assert.equal(talk[0].spec.kind, 'chatter'); assert.equal(talk[0].state.size, 1); assert.equal(talk[0].pts[0][1], 1.6);
});

// #422: a piano note scheduled ahead never sounds once its player has stopped; a begun note keeps its decay.
test('queued notes: a stopped player loses only the notes that have not begun', () => {
  const q = new QueuedNotes<string>();
  q.add('a', 10.0, ['a-begun']); q.add('a', 10.2, ['a-next', 'a-next-octave']); q.add('b', 10.3, ['b-next']);
  assert.deepEqual(q.settle(10.1, new Set(['a', 'b'])), [], 'both playing: nothing cancelled');
  assert.equal(q.size, 2, 'the begun note is forgotten, not cancelled');
  assert.deepEqual(q.settle(10.15, new Set(['b'])), ['a-next', 'a-next-octave'], 'a stopped: its not-yet-begun note is silenced');
  assert.deepEqual(q.settle(10.35, new Set()), [], 'b had begun before it stopped');
  assert.equal(q.size, 0);
});

test('a switched-off record player is silent, whatever record is set (#1051)', () => {
  const def = coreLibrary().get('core/record-player@1')!, spec = (def.components as { sound: { when: string } }).sound;
  const model = fakeModel([['p', 'rp', [0, 0]]], { rp: def }), [em] = emittersOf(model as never);
  assert.equal(em.spec.when, 'on');
  assert.equal(condition(spec.when, { on: false, record: 'Low Tide' }), false, 'off: no emitter sounds and no note is scheduled (playJukeboxes reads this gate first)');
  assert.equal(condition(spec.when, { on: true, record: 'Low Tide' }), true);
});

test('PERF-ARRIVAL: emitters and trees on areas and paths read the ground through peek, with sample\'s heights, and bake no tile', async () => {
  const { Terrain, emptyGround, groundSchema } = await import('@souls/ground');
  const g = emptyGround(400, 0); g.landforms.push({ id: 'hill', kind: 'bump', c: [40, 60], r: 80, h: 9, peak: 1 } as never, { id: 'dip', kind: 'bump', c: [-120, -30], r: 40, h: -3, peak: 1 } as never);
  const ground = groundSchema.parse(g);
  // woods and a stream across the world: their outline points fall in many different terrain tiles
  const wood = { name: 'core-woodland', form: 'area', tags: ['cover', 'forest', 'plant'] }, reeds = { name: 'core-reedbed', form: 'area', tags: ['cover', 'water', 'plant'] };
  const ents = [] as { id: string; def: string; in: { parent: string }; params: object; shape: object }[];
  for (let i = 0; i < 12; i++) { const x = -180 + i * 32, z = -150 + (i % 4) * 90; ents.push({ id: 'w' + i, def: i % 3 ? 'wood' : 'reeds', in: { parent: 'world' }, params: {}, shape: { area: [[x, z], [x + 20, z], [x + 20, z + 25], [x, z + 25]] } }); }
  const modelOn = (terrain: unknown) => ({ entities: new Map(ents.map((e) => [e.id, e])), resolvedDef: (d: string) => (d === 'wood' ? wood : reeds), worldPose: () => ({ x: 0, y: 0, z: 0, s: 1 }), terrain });
  const baked = new Terrain(ground), peeked = new Terrain(ground);
  const sampledOnly = { sample: (x: number, z: number) => baked.sample(x, z), peek: (x: number, z: number) => baked.sample(x, z) };
  const a = emittersOf(modelOn(sampledOnly) as never), b = emittersOf(modelOn(peeked) as never);
  assert.ok(a.length > 0 && a.some((e) => e.pts.some((p) => p[1] > 1)), 'the woods sit on the hill');
  assert.deepEqual(b, a, 'the same emitters and heights');
  assert.deepEqual(treesOf(modelOn(peeked) as never), treesOf(modelOn(sampledOnly) as never));
  assert.ok(baked.cachedTiles > 4, 'sampling bakes a tile for each part of the world it reads');
  assert.equal(peeked.cachedTiles, 0, 'peek bakes none');
});

// SA-D7 (#2888): a looks table's sound rows are specs with the reach the row states; the names are the page's own set.
test('a looks-table sound row is a spec with its stated reach, and the table may name only the page\'s own sounds', async () => {
  const { SOUNDS } = await import('../../../../packages/form-rules/src/looks.ts');
  assert.deepEqual([...SOUNDS].filter((s) => s !== 'tune'), [...KINDS]);
  const table = [
    { do: 'sound', sound: 'tune', mood: 'sad', field: 'playing', at: { true: 700, false: 0 }, reach_mm: 18000 },
    { do: 'sound', sound: 'bell', mode: 'loop', field: 'ringing', at: { true: 400, false: 0 }, reach_mm: 6000 },
    { do: 'sound', sound: 'bell', event: 'struck', mode: 'once', level: 800, reach_mm: 40000 },
  ];
  const specs = specsOf({ components: {}, make: { kind: 'gen', args: { looks_table: table } } } as never);
  assert.deepEqual(specs.map((s) => [s.kind, s.radius, s.volume, s.mood ?? s.when]), [['music', 18, 0.7, 'sad'], ['bell', 6, 0.4, 'ringing']]);
});

// S04 (#6221): the dance floor's music. The real entry, as the page draws it, plays while its DJ field says so; the track
// keeps the world's beat (the one the dancers' loops start on); it follows the music switch and is silent for automation.
test('a dance floor plays its track while a DJ plays, on the world\'s beat, and only where the page may sound', async () => {
  const { readFileSync } = await import('node:fs');
  const { kindDef } = await import('../v2-engine/creator-kinds.ts');
  const { DANCE_BEAT, DANCE_MOOD, danceAudible, danceHits, isDanceTrack } = await import('./sound-plan.ts');
  const root = new URL('../../../../', import.meta.url);
  // #8133: each dance entry's sound is its own looks row, a tune of the dance mood while `playing`; never its tags or name
  for (const file of ['dance_floor', 'dance_hall']) {
    const floor = kindDef(`eden:${file}@0123456789abcdef`, readFileSync(new URL(`content/kinds/together/${file}.json`, root)))!.def;
    const specs = specsOf(floor as never);
    assert.deepEqual(specs, [{ kind: 'music', radius: 28, volume: 0.55, mode: 'loop', mood: DANCE_MOOD, when: 'playing' }], file);
    assert.ok(isDanceTrack(specs[0]));
    assert.deepEqual(impliedSpecs(floor as never), [], 'nothing implied from what the kind is called');
    // one emitter at the floor; silent until the DJ field is set, heard within earshot, fading with distance like the jukebox
    const model = (state: Record<string, unknown>) => ({ entities: new Map([['df', { id: 'df', def: 'd', in: { parent: 'world' }, params: {}, state }]]), resolvedDef: () => floor, worldPose: () => ({ x: 0, y: 0, z: 0, s: 1 }), terrain: { peek: () => 0 } });
    const [e] = emittersOf(model({}) as never);
    assert.equal(e.id, 'df');
    assert.equal(condition(e.spec.when, e.state), false, 'no DJ: silent');
    assert.equal(condition(e.spec.when, emittersOf(model({ playing: true }) as never)[0].state), true, 'a DJ plays: heard');
    // the same kind with its tags and name but no such row plays no dance track
    const bare = { ...floor, make: { ...floor.make, args: { ...(floor.make as { args: object }).args, looks_table: [] } } };
    assert.ok(!specsOf(bare as never).some(isDanceTrack) && !impliedSpecs(bare as never).some(isDanceTrack));
  }
  // a plain music row names its own field and is no dance track
  assert.ok(!isDanceTrack(specsOf({ components: {}, make: { kind: 'gen', args: { looks_table: [{ do: 'sound', sound: 'music', mode: 'loop', field: 'dj_on', at: { true: 600, false: 0 }, reach_mm: 30000 }] } } } as never)[0]));
  // the beat: worldd's timeline is 120 a minute from world time 0, so a beat is DANCE_BEAT s and a kick lands on each
  assert.match(readFileSync(new URL('v2/crates/worldd/src/engine.rs', root), 'utf8'), /Tempo::per_minute\(0, 0, 120\)/);
  assert.equal(DANCE_BEAT, 60 / 120);
  const { PIECE_COUNT, pieceNotes } = await import('../../../../mars/viewer/app/engine-view/piano-score.ts');
  const score = { notes: pieceNotes, pieces: PIECE_COUNT };
  const hits = danceHits('df', 100, 108, score), at = (k: string) => hits.filter((h) => h.kind === k).map((h) => h.t);
  assert.deepEqual(at('kick'), Array.from({ length: 16 }, (_, i) => 100 + i * DANCE_BEAT), 'a kick on every whole beat');
  assert.deepEqual(at('clap'), at('kick').filter((t) => Math.round(t / DANCE_BEAT) % 4 === 1 || Math.round(t / DANCE_BEAT) % 4 === 3), 'claps on the 2 and 4');
  assert.ok(at('hat').every((t) => Math.abs((t / DANCE_BEAT) % 1 - 0.5) < 1e-9) && at('bass').length === 16, 'hats and bass on the off-beats');
  assert.ok(at('lead').length > 0 && hits.every((h, i) => i === 0 || h.t >= hits[i - 1].t));
  // a pure function of (floor, world time): the same bar for every viewer, however the window is cut
  assert.deepEqual([...danceHits('df', 100, 104, score), ...danceHits('df', 104, 108, score)], hits);
  assert.ok(hits.filter((h) => h.kind === 'bass').every((h) => h.midi! < 48), 'the bass sits an octave under the piano\'s left hand');
  // the page's sound rules: the music switch, mute, and never for automation unless a proof asks with ?sound=1
  const page = { muted: false, music: true, webdriver: false, search: '' };
  assert.equal(danceAudible(page), true);
  assert.equal(danceAudible({ ...page, music: false }), false);
  assert.equal(danceAudible({ ...page, muted: true }), false);
  assert.equal(danceAudible({ ...page, webdriver: true }), false);
  assert.equal(danceAudible({ ...page, webdriver: true, search: '?world=eden&sound=1' }), true);
});

// #6484 (#6832): a band's tune row names its `player` link; its piece is its `tune` field
import { endsGain, entryPlayers, givesWay, pieceOf, tuneEnds, tunesNow, type LinkEnds, type Sounder } from './sound-plan.ts';
import type { LookRow } from '../../../../packages/form-rules/src/looks.ts';
const tunesList = [{ id: 'tune:a', moods: ['calm'] }, { id: 'tune:b', moods: ['calm'] }];
const stand = 'stand', linkRow: LookRow = { do: 'sound', sound: 'tune', field: 'playing', at: { true: 700, false: 0 }, tune_from: 'tune', link: 'player', reach_mm: 24000 };
const ownRow: LookRow = { do: 'sound', sound: 'tune', field: 'music', at: { calm: 700 }, mood: 'calm', reach_mm: 18000 };
const ensemble = (players: string[]): LinkEnds => ({
  ends: (t, l) => (t === stand && l === 'player' ? players : t === stand ? [] : null),
  holders: (t) => ({ piano: ['p1'], drums: ['p2'], harp: ['p9'] } as Record<string, string[]>)[t] ?? [],
  at: (b) => ({ p1: [0, 0, 0], p2: [10, 0, 0] } as Record<string, [number, number, number]>)[b] ?? null,
});

test('#6484: a tune row plays its tune, its mood\'s pick, or the piece its field names (a tune id, or a place in the list)', () => {
  const values = () => ['none', 'waltz', 'night_train'], pick = (m: string) => tunesList.find((t) => t.moods.includes(m));
  assert.deepEqual(pieceOf({ tune: 'tune:b' }, {}, values, tunesList, pick), { tune: tunesList[1] });
  assert.deepEqual(pieceOf({ mood: 'calm' }, {}, values, tunesList, pick), { tune: tunesList[0] });
  assert.deepEqual(pieceOf({ tune_from: 'tune' }, { tune: 'night_train' }, values, tunesList, pick), { record: 'night_train', list: ['none', 'waltz', 'night_train'] });
  assert.deepEqual(pieceOf({ tune_from: 'tune' }, { tune: 'tune:a' }, values, tunesList, pick), { tune: tunesList[0] });
  assert.equal(pieceOf({ tune_from: 'tune' }, { tune: 'polka' }, values, tunesList, pick), null);
  assert.equal(pieceOf({ tune_from: 'tune' }, {}, values, tunesList, pick), null);
});

test('#6484: instruments whose players are at a link row\'s ends give way to it; one played alone keeps its own tune', () => {
  const E = ensemble(['p1', 'p2']), table = (t: string) => (t === stand ? [linkRow] : [ownRow]);
  const ends = tuneEnds([stand, 'piano', 'drums', 'harp'], table, E);
  assert.deepEqual([...ends].sort(), ['p1', 'p2']);
  assert.equal(givesWay('piano', ends, E), true);
  assert.equal(givesWay('drums', ends, E), true);
  assert.equal(givesWay('harp', ends, E), false, 'its player is in no band');
  assert.equal(givesWay('piano', tuneEnds([stand], table, ensemble([])), ensemble([])), false, 'nobody has joined');
});

test('#8134: a band\'s players are heard by its entry\'s row: the page\'s scores by old activity names skip them, by entity id', () => {
  const looks = (t: string) => ({ table: t === stand ? [linkRow] : [ownRow], state: {}, values: () => undefined, at: null });
  const E: LinkEnds = { ...ensemble(['p1', 'p2']), sounders: () => [stand, 'piano', 'harp'], looks, entity: (b) => `v2_${b}` };
  assert.deepEqual([...entryPlayers(E)].sort(), ['v2_p1', 'v2_p2']);
  assert.deepEqual([...entryPlayers({ ...E, sounders: () => ['piano', 'harp'] })], [], 'an instrument played alone keeps the page\'s score');
  assert.deepEqual([...entryPlayers(null)], [], 'no published world: every score plays');
});

test('#6484: a link row is heard at its ends, as loud as at the nearest; unknown ends leave it at its thing', () => {
  const E = ensemble(['p1', 'p2']);
  assert.equal(endsGain(['p1', 'p2'], E, 9, 0, 0, 24, 0.7), 0.7 * (1 - 1 / 24) ** 2, 'from p2, 1 m away');
  assert.ok(endsGain(['p1', 'p2'], E, 9, 0, 0, 24, 0.7)! > endsGain(['p1'], E, 9, 0, 0, 24, 0.7)!);
  assert.equal(endsGain([], E, 0, 0, 0, 24, 0.7), 0, 'no player: heard nowhere');
  assert.equal(endsGain(null, E, 0, 0, 0, 24, 0.7), null);
});

test('#6832: a tune row whose piece is a state field\'s is a tune spec, not the generic music loop', () => {
  const [spec] = specsOf({ components: {}, make: { args: { looks_table: [linkRow] } } } as never);
  assert.equal(spec.kind, 'music');
  assert.equal(spec.tune_from, 'tune');
  assert.equal(spec.mood, undefined);
  assert.equal(spec.when, undefined);
});

test('#6832: an instrument played alone sounds its own tune from the rows the world publishes, though its drawing has none', () => {
  const pick = (m: string) => tunesList.find((t) => t.moods.includes(m));
  // the piano is drawn by a library def with no looks table: only the world's entry and fields say it plays
  const published: Record<string, Sounder> = {
    piano: { table: [ownRow], state: { music: 'calm' }, values: () => undefined },
    harp: { table: [ownRow], state: { music: 'silent' }, values: () => undefined },
    [stand]: { table: [linkRow], state: { playing: true, tune: 'night_train' }, values: () => ['none', 'night_train'] },
  };
  const drawnDefs: Record<string, Sounder> = { piano: { table: [], state: {}, values: () => undefined } };
  const heard = (E: LinkEnds | null, from: Record<string, Sounder>) => tunesNow(['piano', 'harp', stand], (t) => from[t] ?? null, E, tunesList, pick).map((r) => [r.id, 'tune' in r.piece ? r.piece.tune.id : r.piece.record]);
  assert.deepEqual(heard(ensemble([]), drawnDefs), [], 'read from the drawing: silent (the page before #6832)');
  assert.deepEqual(heard(ensemble([]), published), [['piano', 'tune:a'], [stand, 'night_train']], 'played alone: its own tune; the silent harp plays none');
  assert.deepEqual(heard(ensemble(['p1']), published), [[stand, 'night_train']], 'its player joined: it gives way to the band');
  assert.deepEqual(heard(null, published), [['piano', 'tune:a'], [stand, 'night_train']], 'no links known: every thing plays its own rows');
});
