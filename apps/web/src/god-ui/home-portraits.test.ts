// #7598: the home draws the portrait of a Soul whose directory keeps none, from its look, shows it and keeps it, once.
import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import type { HomeSoul } from './HomeSouls.tsx';
const { grantOf, keepHomePortraits, lookToDraw, portraitsToDraw } = await import('./home-portraits.ts');
const { seededLookOf, seededLooksReady } = await import('../v2-engine/take-bodies.ts');
await seededLooksReady();
const { soulIdOf } = await import('../v2-engine/bridge.ts');

const at = [{ slug: 'eden', name: 'Eden', url: '/w/eden/' }];
const look = { family: 'humanoid' as const, params: { height: 1.8, hair: { style: 'bob' } } };
const soul = (id: string, more: Partial<HomeSoul> = {}): HomeSoul => ({ id, name: id, description: '', bornAt: null, photoUrl: null, body: look, worlds: at, ...more });

test('a new-engine Soul\'s grant from its home id; an old-engine Soul has none here', () => {
  assert.equal(grantOf(soul('s_53db9cb75a8e6efed9b117fcac835ee3-0')), 'soul-53db9cb75a8e6efed9b117fcac835ee3-0');
  assert.equal(grantOf(soul('s_oldeden', { bornAt: 1000 })), null);
  assert.equal(grantOf(soul('s_x/../y-0')), null);
});

test('every new-engine Soul with no photo is drawn, one with no look of its own too', () => {
  const souls = [soul('s_aa-1'), soul('s_aa-2', { photoUrl: 'data:image/png;base64,AAAA' }), soul('s_aa-3', { body: null }),
    soul('s_aa-4', { bornAt: 1000 })];
  assert.deepEqual(portraitsToDraw(souls).map((s) => s.id), ['s_aa-1', 's_aa-3']);
});

test('#7620: a Soul with no look is drawn in the seeded look the world page dresses it in, by the same id', () => {
  const grant = 'soul-53db9cb75a8e6efed9b117fcac835ee3-0', id = soulIdOf(grant);
  const seeded = (soulId: string) => seededLookOf(soulId)!.params as Record<string, unknown>;
  // the world page: a Soul node with no body kind and no look of its own (bridge.ts) wears seededLookOf(soulIdOf(grant))
  assert.deepEqual(lookToDraw(soul(id, { body: null }), seeded), seededLookOf(id)!.params);
  assert.notDeepEqual(lookToDraw(soul(soulIdOf('soul-aa-1'), { body: null }), seeded), seededLookOf(id)!.params, 'another Soul, another face');
  assert.deepEqual(lookToDraw(soul(id), seeded), look.params, 'its own look wins');
});

test('the first visit draws, shows and keeps a portrait; the second lists it as the photo and draws nothing', async () => {
  const kept = new Map<string, string>(), drawn: string[] = [], shown: [string, string][] = [];
  const draw = async (s: HomeSoul) => { drawn.push(s.id); return s.id === 's_aa-2' ? null : 'data:image/png;base64,ab+/cd=='; };
  const keep = async (grant: string, portrait: string) => { kept.set(grant, portrait); return true; };
  // what the launcher lists: the directory's kept portrait as the photo, else none
  const visit = () => ['s_aa-1', 's_aa-2'].map((id) => soul(id, { photoUrl: kept.has(`soul-${id.slice(2)}`) ? 'data:image/png;base64,kept' : null }));

  await keepHomePortraits(visit(), draw, keep, (id, url) => shown.push([id, url]));
  assert.deepEqual(drawn, ['s_aa-1', 's_aa-2']);
  assert.deepEqual(shown, [['s_aa-1', 'data:image/png;base64,ab+/cd==']], 'shown at once; a failed drawing keeps its initials');
  assert.deepEqual([...kept], [['soul-aa-1', 'ab-_cd']], 'kept as the directory takes it, base64url');

  drawn.length = 0;
  await keepHomePortraits(visit(), draw, keep, () => {});
  assert.deepEqual(drawn, ['s_aa-2'], 'a Soul with a kept portrait is never drawn again; one that failed is tried again');
});
