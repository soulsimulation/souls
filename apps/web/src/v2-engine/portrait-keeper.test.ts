// #7074: the owner's world page keeps the portraits it draws of their Souls in the directory, for the home's My Souls.
import { strict as assert } from 'node:assert';
import { test } from 'node:test';
const { keepPortraits, keptPortraits, portraitBody, portraitsToSend } = await import('./portrait-keeper.ts');
const { soulAvatars } = await import('../SoulAvatars.ts');

const grant = `soul-${'ab'.repeat(16)}-1`, other = `soul-${'cd'.repeat(16)}-2`, third = `soul-${'ef'.repeat(16)}-3`;
const id = (g: string) => `s_${g.replace(/^soul-/, '')}`;

test('every Soul row the directory lists, with the portrait each has kept, whatever world it names', () => {
  // #7598: a Soul brought over from today's engine is listed under its old world's name, not this page's world
  const body = { souls: [{ soul: grant, world: 'eden', portrait: 'data:image/png;base64,AAAA' }, { soul: other, world: 'old-eden', portrait: null },
    { soul: third, world: 'mars', portrait: null }, { soul: `creator-${'ab'.repeat(16)}-1`, world: 'eden' }] };
  assert.deepEqual(keptPortraits(body, id), [
    { id: id(grant), grant, portrait: 'data:image/png;base64,AAAA' }, { id: id(other), grant: other, portrait: null },
    { id: id(third), grant: third, portrait: null }]);
  assert.deepEqual(keptPortraits(null, id), []);
});

test('the page asks the world for each listed Soul\'s portrait, shown or not, and lets go of one no longer listed', () => {
  // #7598: the world draws a portrait only while one is wanted; a navbar shows at most three avatars
  const rows = keptPortraits({ souls: [{ soul: grant, world: 'eden' }, { soul: other, world: 'eden' }] }, id);
  keepPortraits(rows, async () => true);
  assert.deepEqual([...soulAvatars.wanted.keys()].sort(), [id(grant), id(other)].sort());
  keepPortraits(rows.slice(1), async () => true);
  assert.deepEqual([...soulAvatars.wanted.keys()], [id(other)]);
  keepPortraits([], async () => true);
  assert.equal(soulAvatars.wanted.size, 0);
});

test('a drawn PNG goes as base64url without padding; nothing else goes', () => {
  assert.equal(portraitBody('data:image/png;base64,ab+/cd=='), 'ab-_cd');
  assert.equal(portraitBody('data:image/jpeg;base64,abcd'), null);
  assert.equal(portraitBody('https://example.test/face.png'), null);
});

test('a portrait is sent when it is drawn, not a stand-in\'s, differs from the kept one and was not sent already', () => {
  const rows = [{ id: 'a', grant: 'soul-a', portrait: null }, { id: 'b', grant: 'soul-b', portrait: 'data:image/png;base64,BBBB' },
    { id: 'c', grant: 'soul-c', portrait: null }, { id: 'd', grant: 'soul-d', portrait: null }, { id: 'e', grant: 'soul-e', portrait: null }];
  const drawn: Record<string, { url: string; standIn: boolean }> = {
    a: { url: 'data:image/png;base64,AAAA', standIn: false },  // none kept: sent
    b: { url: 'data:image/png;base64,BBBB', standIn: false },  // the kept one: not sent again
    c: { url: 'data:image/png;base64,CCCC', standIn: true },   // a stand-in before the body loads: never
    d: { url: 'data:image/png;base64,DDDD', standIn: false },  // sent already on this page
  };
  assert.deepEqual(portraitsToSend(rows, (x) => drawn[x], new Map([['d', 'data:image/png;base64,DDDD']])),
    [{ id: 'a', grant: 'soul-a', url: 'data:image/png;base64,AAAA' }]);
  // its body changed: the new face replaces the kept one
  drawn.b = { url: 'data:image/png;base64,B2B2', standIn: false };
  assert.deepEqual(portraitsToSend(rows, (x) => drawn[x], new Map()).map((p) => p.id), ['a', 'b', 'd']);
});
