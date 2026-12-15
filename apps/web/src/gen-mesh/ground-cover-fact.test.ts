// #8371: the page's ground cover reads what a kind says it is as ground cover (its entry's `ground`, published with the
// kind), and its library def's tags only for a kind that says nothing.
//   node --test apps/web/src/gen-mesh/ground-cover-fact.test.ts
import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { CORE_KIT, WorldModel, applyBatch, coreLibrary, type DefInput, type Entity } from '@souls/world-compiler';
import terrainKit from '../../../../packages/world-compiler/src/core-kit/terrain.json' with { type: 'json' };
import { blockCellsOf, BLOCK_CELL } from './ecology.mesh.ts';
import { COVER_CELL, REC, areaKind, cellKind, cellSites, coverIndex, type CoverFact } from './ground-cover-recipe.ts';
import { libraryDef } from '../v2-engine/source/stream-scene.ts';
import { CreatorKinds } from '../v2-engine/creator-kinds.ts';

const kinds = fileURLToPath(new URL('../../../../content/kinds', import.meta.url));
/** What each content kind says it is as ground cover, as the build's KIND_COVER has it (vite.config.ts `kindBounds`). */
const KIND_COVER: Record<string, CoverFact> = {};
for (const family of readdirSync(kinds)) for (const f of readdirSync(join(kinds, family))) {
  if (!f.endsWith('.json')) continue;
  const e = JSON.parse(readFileSync(join(kinds, family, f), 'utf8')) as { kind: string; ground?: CoverFact };
  if (e.ground) KIND_COVER[e.kind] = e.ground;
}

const sq = (x0: number, z0: number, x1: number, z1: number) => [[x0, z0], [x1, z0], [x1, z1], [x0, z1]] as [number, number][];
/** A meadow world with the library's defs, and a world's own plants def by another name, tagged as no cover. */
function model() {
  const w = new WorldModel({ constants: { extent: 1000, ground: 'land' }, seed: 'cover' });
  const have = new Set(CORE_KIT.map((d) => d.name)), terrain = terrainKit as unknown as DefInput[];
  for (const d of [...CORE_KIT, ...terrain.filter((d) => !have.has(d.name))]) w.defineDef(d, 'core', 0);
  const wild = terrain.find((d) => d.name === 'core-wildflowers')!;
  w.defineDef({ ...wild, name: 'prairie-grass', tags: ['plant'], synonyms: [] } as DefInput, 'world', 0);
  const r = applyBatch(w, { ops: [{ op: 'world', state: { ground: { palette: 'grass' } } }] } as never, 'god', 0) as { result: { accepted: boolean } };
  assert.equal(r.result.accepted, true);
  return w;
}
const flowers = (w: WorldModel, [x0, z0, x1, z1]: number[]) => {
  const ix = coverIndex(w, blockCellsOf(w), BLOCK_CELL);
  let n = 0;
  for (let cj = Math.floor(z0 / COVER_CELL); cj < Math.ceil(z1 / COVER_CELL); cj++) for (let ci = Math.floor(x0 / COVER_CELL); ci < Math.ceil(x1 / COVER_CELL); ci++) {
    const rec = cellKind(ix, ci, cj, 2, cellSites(ix, ci, cj));
    for (let o = 0; o < rec.length; o += REC) if (rec[o] >= x0 && rec[o] < x1 && rec[o + 2] >= z0 && rec[o + 2] < z1) n++;
  }
  return n;
};

test('a world\'s own plants by another name grow as a meadow once their kind says so, and not before', () => {
  const w = model(), def = w.defs.get('prairie-grass@1')!;
  assert.ok(def, 'the world\'s own def');
  const e: Entity & { cover?: CoverFact } = { id: 'e_prairie1', def: def.ref, in: { parent: 'world' }, shape: { area: sq(100, 0, 148, 48) }, by: 'v2', born: 0, v: 1 };
  w.insert(e);
  const before = flowers(w, [100, 0, 148, 48]), open = flowers(w, [0, 0, 48, 48]);
  assert.equal(areaKind(e, w.resolvedDef(def.ref)!), null, 'its tags say no cover');
  e.cover = { cover: 'plants', palettes: ['meadow'] };
  assert.equal(areaKind(e, w.resolvedDef(def.ref)!, e.cover), 'meadow');
  const after = flowers(w, [100, 0, 148, 48]);
  assert.ok(Math.abs(before - open) < open, `before: as open ground (${before} vs ${open})`);
  assert.ok(after > before * 2, `flowers: ${after} once its kind says it is a meadow, ${before} before`);
  // ground laid on an outline by a world's own plain area def: bare unless a palette it lays grows grass
  w.defineDef({ schema: 'def/1', name: 'dune-floor', version: 1, tags: [], form: 'area', make: { kind: 'none' }, size: { box: [20, 0.1, 20] } } as unknown as DefInput, 'world', 0);
  const dune = w.resolvedDef('dune-floor@1')!, floor = { ...e, def: dune.ref };
  assert.equal(areaKind(floor, dune), null, 'its tags say no cover');
  assert.equal(areaKind(floor, dune, { cover: 'ground', palettes: ['desert'] }), 'bare');
  assert.equal(areaKind(floor, dune, { cover: 'ground', palettes: ['grass'] }), 'lawn');
  // strewn over the floor (a scatter, as a rock field is), the floor's grass keeps growing
  assert.equal(areaKind(e, w.resolvedDef(def.ref)!, { cover: 'ground' }), null);
});

test('Eden\'s cover kinds draw as they did: each with its fact as by its library def\'s tags, for every material and stripe', () => {
  const w = model(), lib = coreLibrary();
  assert.ok(Object.keys(KIND_COVER).length >= 12);
  let compared = 0;
  for (const [kind, fact] of Object.entries(KIND_COVER)) {
    const d = libraryDef(kind, undefined, lib);
    if (!d) continue;
    const def = w.resolvedDef(d.ref) ?? d;
    for (const params of [undefined, ...['grass', 'sand', 'gravel', 'moss', 'mud', 'rock', 'snow', 'dirt'].flatMap((material) => [{ material }, { material, stripes: true }]),
      { palette: [{ kind: 'grass' }, { kind: 'flower' }] }, { palette: [{ kind: 'oak' }] }]) {
      const e = { id: 'e_cover01', def: d.ref, in: { parent: 'world' }, shape: { area: sq(0, 0, 10, 10) }, by: 'v2', born: 0, v: 1, ...(params ? { params } : {}) } as Entity;
      assert.equal(areaKind(e, def, fact), areaKind(e, def), `${kind} ${JSON.stringify(params)}`);
      compared++;
    }
  }
  assert.ok(compared >= 7 * 19, `${compared} compared`);
});

test('a creator\'s own plants (mars:prairie_grass) placed on an outline are drawn as a meadow once their entry says so', () => {
  const Q = 2 ** 30, rot = [Q, 0, 0, 0] as [number, number, number, number];
  const entry = (ground?: unknown) => new TextEncoder().encode(JSON.stringify({ format: 'souls-entry/1', kind: 'mars:prairie_grass', owner: 'thing',
    geometry: { bounds_mm: [10000, 600, 10000], parts: [{ kind: 'box', at: [0, 300, 0], size: [10000, 600, 10000], tint: 'grass' }], palette: { grass: '#7a9a4a' } }, ...(ground ? { ground } : {}) }));
  // its outline (field 11, mm, its own frame) laid at its pose: 48 m square at x 100..148, z 0..48
  const outline = [[-24000, -24000], [24000, -24000], [24000, 24000], [-24000, 24000]];
  const drawn = (bytes: Uint8Array, hash: string) => {
    const k = new CreatorKinds(), w = model();
    k.apply([{ id: 'root', kind: 'souls:world', parent: null, pos: [0, 0, 0], rot, slot: null },
      { id: 'kp', kind: 'souls:kind', parent: 'root', pos: [0, 0, 0], rot, slot: null, defines: `mars:prairie_grass@${hash}`, entry: bytes },
      { id: 'pp11.1', kind: `mars:prairie_grass@${hash}`, parent: 'root', pos: [124_000_000, 0, 24_000_000], rot, slot: null, outline }], []);
    const d = k.next({ seq: 1, model: w as never }, 1)!;
    for (const def of d.diff.defs as never[]) w.defs.set((def as { ref: string }).ref, def);
    for (const e of d.diff.upserts as Entity[]) w.insert(e);
    return w;
  };
  const open = flowers(model(), [100, 0, 148, 48]);
  const before = flowers(drawn(entry(), 'aa'), [100, 0, 148, 48]), after = flowers(drawn(entry({ cover: 'plants', palettes: ['meadow'] }), 'bb'), [100, 0, 148, 48]);
  assert.ok(before <= open && before > open * 0.9, `saying nothing, it is not cover: ${before} flowers, ${open} on open ground`);
  assert.ok(after > before * 2, `flowers: ${after} once its entry says it is a meadow, ${before} before`);
  // an entry the world would refuse says nothing here either
  assert.equal(flowers(drawn(entry({ cover: 'plants', palettes: ['Meadow'] }), 'cc'), [100, 0, 148, 48]), before);
});
