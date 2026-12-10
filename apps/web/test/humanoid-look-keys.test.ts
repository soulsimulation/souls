// Shared look plumbing every look task relies on: stored looks keep their template keys, a full look passes the key cap
// and fits the engine's look bytes (LOOK_MOST, v2/crates/skills/src/wear.rs).
import {test} from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import type {Field} from '@souls/world-compiler';
import * as L from '../src/humanoid/look.ts';

const LOOK_MOST = 2048;
const fixture = JSON.parse(readFileSync(new URL('./fixtures/humanoid-look-keys.json', import.meta.url), 'utf8')) as {looks: {key: string; params: unknown}[]};

test('stored looks keep their template keys (3 presets, 20 seeded looks)', () => {
  assert.equal(fixture.looks.length, 23);
  for (const {key, params} of fixture.looks) assert.equal(L.lookKey(params), key, JSON.stringify(params).slice(0, 80));
});

test('every added param is dropped from the key at its default', () => {
  const base = L.lookKey({});
  for (const k of L.ADDED_KEYS) assert.equal(L.lookKey({[k]: L.HUMANOID_PARAMS[k].default}), base, k);
});

/** Each param at a value other than its default, the longest such value for enums (the worst case for bytes). */
function everyKeyChanged(): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  for (const [k, f] of Object.entries(L.HUMANOID_PARAMS) as [string, Field][]) {
    if (k === 'preset') continue; // a preset stores only itself and its sizes
    if (f.type === 'enum') out[k] = f.values.filter(v => v !== f.default).sort((a, b) => b.length - a.length)[0];
    else if (f.type === 'number') out[k] = f.default === f.max ? f.min : f.max;
    else if (f.type === 'color') out[k] = f.default === '#123456' ? '#654321' : '#123456';
    else throw Error(`no non-default value for ${k} (${f.type})`);
  }
  out.beard = '#abcdef'; out.hair2 = '#fedcba'; // the beard colour and hair2 are stored only when they differ from hair1
  return out;
}

test('a look with every key changed passes the key cap and fits the engine\'s look bytes', () => {
  const look = L.resolveLook(everyKeyChanged()), stored = L.compactLook(look);
  assert.equal(Object.keys(stored).length, Object.keys(L.HUMANOID_PARAMS).length - 1, 'every key but preset is stored');
  assert.ok(Object.keys(L.HUMANOID_PARAMS).length <= L.LOOK_KEYS_MOST, `${Object.keys(L.HUMANOID_PARAMS).length} params ≤ ${L.LOOK_KEYS_MOST}`);
  assert.deepEqual(L.checkLook(stored), stored);
  const bytes = new TextEncoder().encode(JSON.stringify(stored)).length;
  assert.ok(bytes <= LOOK_MOST, `compact look is ${bytes} bytes (≤ ${LOOK_MOST})`);
  assert.throws(() => L.checkLook(Object.fromEntries(Array.from({length: L.LOOK_KEYS_MOST + 1}, (_, i) => ['k' + i, 1]))), new RegExp(`at most ${L.LOOK_KEYS_MOST} keys`));
});

test('the engine\'s look limit is the one this test checks', () => {
  const src = readFileSync(new URL('../../../v2/crates/skills/src/wear.rs', import.meta.url), 'utf8');
  assert.match(src, new RegExp(`pub const LOOK_MOST: usize = ${LOOK_MOST};`));
});

test('the engine tools\' pinned default look key is lookKey({}) (v2/tools/import-body/presets.ts DEFAULT_LOOK_KEY)', () => {
  const src = readFileSync(new URL('../../../v2/tools/import-body/presets.ts', import.meta.url), 'utf8');
  assert.equal(/DEFAULT_LOOK_KEY = '(humanoid2-[0-9a-f]{16})'/.exec(src)?.[1], L.lookKey({}));
});
