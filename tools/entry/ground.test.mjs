// #8371: what a kind is as ground cover is a fact of its entry, section 25 `ground`, beside the kind: a client and the
// page read it from the kind, never from its name.
import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync, readdirSync} from 'node:fs';
import {fileURLToPath} from 'node:url';
import {join} from 'node:path';
import * as F from './format.mjs';

const root = fileURLToPath(new URL('../../', import.meta.url));
const load = (file) => { const {entry, errors} = F.parseEntry(readFileSync(root + file, 'utf8')); assert.deepEqual(errors, []); return entry; };
const errorsOf = (entry) => F.validateEntry(entry).map((e) => e.path);

test('ground is section 25, beside the kind: saying it changes no kind\'s name', () => {
  assert.equal(F.SECTIONS.ground, 25);
  assert.ok(F.SECTIONS.ground >= F.BESIDE_FROM);
  const lawn = load('content/kinds/floors/lawn.json'), bare = structuredClone(lawn);
  delete bare.ground;
  assert.equal(F.hashKinds([lawn]).get('eden:lawn').ref, F.hashKinds([bare]).get('eden:lawn').ref);
});

test('a cover is plants or ground, with at most 8 palettes, none twice; palettes may be left out', () => {
  const lawn = load('content/kinds/floors/lawn.json');
  const as = (g) => errorsOf({...lawn, ground: g});
  assert.deepEqual(as({cover: 'plants'}), []);
  assert.deepEqual(as({cover: 'ground', palettes: ['sand', 'desert']}), []);
  assert.deepEqual(as({cover: 'water'}), ['ground.cover']);
  assert.deepEqual(as({palettes: ['grass']}), ['ground.cover']);
  assert.deepEqual(as({cover: 'ground', palettes: []}), ['ground.palettes']);
  assert.deepEqual(as({cover: 'ground', palettes: ['sand', 'sand']}), ['ground.palettes']);
  assert.deepEqual(as({cover: 'ground', palettes: ['Sand']}), ['ground.palettes']);
  assert.deepEqual(as({cover: 'ground', palettes: Array.from({length: 9}, (_, k) => `p${k}`)}), ['ground.palettes']);
  assert.ok(as({cover: 'ground', colour: 'green'}).includes('ground.colour'));
  assert.deepEqual(as('plants'), ['ground']);
  const body = load('content/kinds/body/humanoid.json');
  assert.deepEqual(errorsOf({...body, ground: {cover: 'plants'}}).filter((p) => p.startsWith('ground')), ['ground'], 'a body\'s family is no cover');
});

test('Eden\'s cover kinds say so, and each palette an area is laid in has one kind that lays it', () => {
  const dir = join(root, 'content/kinds'), covers = new Map();
  for (const family of readdirSync(dir, {withFileTypes: true}).filter((d) => d.isDirectory())) {
    for (const f of readdirSync(join(dir, family.name)).filter((f) => f.endsWith('.json'))) {
      const e = load(`content/kinds/${family.name}/${f}`);
      if (e.ground) covers.set(e.kind, e.ground);
    }
  }
  const plants = ['wildflowers', 'woodland', 'reedbed', 'orchard'], ground = ['lawn', 'ground_paint', 'rock_field', 'sand_patch', 'snow_patch', 'gravel_patch', 'dirt_patch', 'mud_patch'];
  assert.deepEqual([...covers.keys()].sort(), [...plants, ...ground].map((k) => `eden:${k}`).sort());
  for (const k of plants) assert.equal(covers.get(`eden:${k}`).cover, 'plants', k);
  for (const k of ground) assert.equal(covers.get(`eden:${k}`).cover, 'ground', k);
  const lays = {};
  for (const [kind, g] of covers) for (const p of g.palettes ?? []) (lays[p] ??= []).push(kind);
  assert.deepEqual(Object.fromEntries(Object.entries(lays).sort()), {
    desert: ['eden:sand_patch'], dust: ['eden:dirt_patch'], garden: ['eden:lawn'], grass: ['eden:lawn'], meadow: ['eden:wildflowers'],
    playa: ['eden:sand_patch'], rock: ['eden:gravel_patch'], sand: ['eden:sand_patch'], snow: ['eden:snow_patch'],
  });
});
