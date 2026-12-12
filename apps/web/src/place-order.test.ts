// #7967: Explore's order and numbered sets (place-order.ts).
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { entryPlaces, exploreEntries, plural, type ExploreEntry, type OrderedPlace } from './place-order.ts';

const p = (label: string, more: Partial<OrderedPlace> = {}): OrderedPlace => ({ id: `named:${label}`, label, ...more });
const cards = (entries: readonly ExploreEntry<OrderedPlace>[]) => entries.map((e) => ('place' in e ? e.place.label : `[${e.label}, ${e.members.length}]`));
// a listing as Eden's opened: woods and numbered rows first in the alphabet
const eden = () => [
  p('Abbey North Copse'), p('Alpine Chalet 1', { what: 'A chalet.' }), p('Alpine Chalet 2', { what: 'A chalet.' }), p('Alpine Chalet 10', { what: 'A chalet.' }),
  p('Approach Spinney'), p('Abbey Church', { what: 'The abbey\'s church.' }), p('Pergola Court', { doing: ['Party table', 'party'] }),
  p('Town Square', { what: 'The square.', souls: 1 }), p('Eden Café', { what: 'Coffee.', souls: 3 }), p('Beach Hut 4'), p('Lone Hut 1', { what: 'One hut.' }),
  p('Artists\' Studio 3', { what: 'A studio.', souls: 1 }), p('Artists\' Studio 1', { what: 'A studio.' }), p('Artists\' Studio 2', { what: 'A studio.' }),
];

test('the list opens on what is on, then landmarks, then numbered sets, then scenery', () => {
  assert.deepEqual(cards(exploreEntries(eden())), [
    'Eden Café', 'Artists\' Studio 3', 'Town Square',   // Souls there now, most first
    'Pergola Court',                                     // a gathering there
    'Abbey Church', 'Lone Hut 1',                        // a description (a number with no set is a place like any)
    '[Alpine Chalets, 3]', '[Artists\' Studios, 2]',     // numbered sets
    'Abbey North Copse', 'Approach Spinney', 'Beach Hut 4', // nothing more: scenery
  ]);
});

test('a set folds its members in number order and opens on them; a member with Souls in it stays its own card', () => {
  const entries = exploreEntries(eden()), chalets = entries.find((e) => 'set' in e && e.label === 'Alpine Chalets');
  assert.ok(chalets && 'set' in chalets);
  assert.deepEqual(chalets.members.map((m) => m.label), ['Alpine Chalet 1', 'Alpine Chalet 2', 'Alpine Chalet 10']);
  const studios = entries.find((e) => 'set' in e && e.label === 'Artists\' Studios');
  assert.ok(studios && 'set' in studios);
  assert.deepEqual(studios.members.map((m) => m.label), ['Artists\' Studio 1', 'Artists\' Studio 2'], 'studio 3 has a Soul in it: its own card');
  assert.equal(entryPlaces(entries).length, eden().length, 'every place is in a card or a set');
});

test('a search puts the places named by its words first; one found by what is on there follows', () => {
  const found = [p('Pergola Court', { doing: ['Party table', 'party'] }), p('Party Lawn'), p('Party Hut 1'), p('Party Hut 2', { what: 'x' })];
  assert.deepEqual(cards(exploreEntries(found, 'party')), ['[Party Huts, 2]', 'Party Lawn', 'Pergola Court']);
});

test('a set is named in the plural', () => {
  assert.deepEqual(['Alpine Chalet', 'Beach Hut', 'Glasshouse', 'Bench', 'Gallery', 'Bay'].map(plural),
    ['Alpine Chalets', 'Beach Huts', 'Glasshouses', 'Benches', 'Galleries', 'Bays']);
});
