// K18 (#6069): Explore's live locations from the stream's named places and labelled parts (named-locations.ts).
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { internalWhat, locationMatches, namedCount, namedLocations, withNamed, type NamedNode } from './named-locations.ts';

const Q = 2 ** 30;
const turn = (yaw: number): [number, number, number, number] => [Math.round(Math.cos(yaw / 2) * Q), 0, Math.round(Math.sin(yaw / 2) * Q), 0];
const n = (id: string, kind: string, parent: string | null, pos: [number, number, number], more: Partial<NamedNode> = {}): NamedNode =>
  ({ id, kind, parent, pos, rot: turn(0), creatorNamed: true, ...more });

const world = () => new Map<string, NamedNode>([
  ['root', n('root', 'world', null, [0, 0, 0])],
  ['ground', n('ground', 'eden:ground@1', 'root', [0, 0, 0])],
  // a hall at (20, 0, 10) m, its upper storey 3.5 m up
  ['hall', n('hall', 'eden:building@1', 'ground', [20e6, 0, 10e6])],
  ['f0', n('f0', 'eden:floor@1', 'hall', [0, 0, 0], { fields: { 5: 0 } })],
  ['f1', n('f1', 'eden:floor@1', 'hall', [0, 3.5e6, 0], { fields: { 5: 1 } })],
  // the cinema: a room on the hall's upper storey, a 4 by 3 m outline in the world's frame (mm)
  ['cinema', n('cinema', 'eden:place@1', 'ground', [0, 0, 0], { placeName: 'Cinema', aliases: 'film room\npicture house', what: 'Where the films are shown.',
    outline: [[18000, 8000], [22000, 8000], [22000, 11000], [18000, 11000]], placeIn: { building: 'hall', level: 1 } })],
  // the screen: a labelled part on the upper floor, turned a quarter, its box 2 m ahead of its node (mm, its frame)
  ['screen', n('screen', 'eden:part@1', 'f1', [1e6, 0, 0], { rot: turn(Math.PI / 2), placeName: 'Screen', partBox: [0, 1500, 2000, 1500, 1000, 50] })],
  // an imported named area: listed by the published snapshot, not here
  ['lake', n('lake', 'eden:area@1', 'ground', [0, 0, 0], { placeName: 'Lake', outline: [[0, 0], [1000, 0], [1000, 1000]] })],
  // an imported place named by the import (field 4 its name's hash): the published listing's, not listed here
  ['pond', n('pond', 'eden:place@1', 'ground', [0, 0, 0], { placeName: 'pond', creatorNamed: undefined, origin: 'pond-1', outline: [[0, 0], [1000, 0], [1000, 1000]] })],
  // a place with no name yet (its words not read): not listed
  ['blank', n('blank', 'eden:place@1', 'ground', [0, 0, 0], { placeName: null, outline: [[0, 0], [1000, 0], [1000, 1000]] })],
]);

test('named places and labelled parts are listed by name, with their aliases and description', () => {
  const all = namedLocations(world());
  assert.deepEqual(all.map((l) => [l.id, l.label]), [['named:cinema', 'Cinema'], ['named:screen', 'Screen']]);
  const cinema = all[0]!;
  assert.deepEqual(cinema.aliases, ['film room', 'picture house']);
  assert.equal(cinema.what, 'Where the films are shown.');
  assert.equal(cinema.regionId, 'named:cinema', 'its picture is drawn by the page, as a region\'s');
  // a room: the camera looks at its middle on its storey (3.5 m up), from inside near a corner at eye height
  assert.deepEqual(cinema.target.map((v) => +v.toFixed(3)), [20, 4.5, 9.5]);
  assert.deepEqual(cinema.p.map((v) => +v.toFixed(3)), [18.6, 5.2, 8.45]);
  // on the open ground: from above one corner
  const all2 = world();
  all2.set('cinema', { ...all2.get('cinema')!, placeIn: undefined });
  const open = namedLocations(all2)[0]!;
  assert.ok(open.p[1] > open.target[1] + 1.5 && open.p[0] > open.target[0], 'seen from above one corner');
  const screen = all[1]!;
  // node at (21, 3.5, 10) m turned a quarter: its box's centre 2 m ahead along its own z is +2 m along the world's x
  assert.deepEqual(screen.target.map((v) => +v.toFixed(3)), [23, 5, 10]);
  assert.equal(screen.aliases.length, 0);
  assert.equal(screen.what, undefined);
});

test('a search finds a location by its name, an alias or its description, accents and case aside', () => {
  const all = world();
  assert.deepEqual(namedLocations(all, 'cinéma').map((l) => l.label), ['Cinema']);
  assert.deepEqual(namedLocations(all, 'PICTURE house').map((l) => l.label), ['Cinema']);
  assert.deepEqual(namedLocations(all, 'films are').map((l) => l.label), ['Cinema']);
  assert.deepEqual(namedLocations(all, 'scr').map((l) => l.label), ['Screen']);
  assert.deepEqual(namedLocations(all, 'nowhere'), []);
  assert.equal(locationMatches({ label: 'Tea house' }, '  '), true, 'an empty search finds everything');
});

test('a new or changed name is listed from the nodes as they are now', () => {
  const all = world();
  all.set('cinema', { ...all.get('cinema')!, placeName: 'Picture palace' });
  all.set('kiosk', n('kiosk', 'eden:place@1', 'ground', [0, 0, 0], { placeName: 'Kiosk', outline: [[0, 0], [2000, 0], [2000, 2000], [0, 2000]] }));
  assert.deepEqual(namedLocations(all).map((l) => l.label), ['Kiosk', 'Picture palace', 'Screen']);
  assert.deepEqual(namedLocations(null), [], 'no stream, nothing');
});

test('an imported place a creator renames stands for the published listing\'s stale row of it', () => {
  const all = world();
  all.set('pond', { ...all.get('pond')!, placeName: 'Lily pond', creatorNamed: true });
  const named = namedLocations(all);
  assert.equal(named.find((l) => l.label === 'Lily pond')?.origin, 'pond-1');
  const listed = [{ id: 'context:pond-1', label: 'Pond' }, { id: 'context:mill', label: 'Mill' }];
  assert.deepEqual(withNamed(named, listed).map((l) => l.label), ['Cinema', 'Lily pond', 'Screen', 'Mill']);
  assert.equal(withNamed([], listed), listed, 'nothing named: the listing as it is');
});

test('#7415: an imported place a creator renames is found by its new name, and counted', () => {
  const all = world();
  // before: its import name only, which the published listing searches; nothing here finds "main platform"
  assert.deepEqual(namedLocations(all, 'main platform'), []);
  // the creator's rename reaches the page's nodes as the stream plays it
  all.set('pond', { ...all.get('pond')!, placeName: 'Main Platform', aliases: 'station platform', creatorNamed: true });
  const found = namedLocations(all, 'main platform');
  assert.deepEqual(found.map((l) => [l.label, l.origin]), [['Main Platform', 'pond-1']]);
  assert.deepEqual(namedLocations(all, 'station').map((l) => l.label), ['Main Platform'], 'its other names too');
  // the published listing, searched by the new words, has no row of it: the page lists one and says "1 of 1", not "1 of 0"
  assert.equal(withNamed(found, []).length, 1);
  assert.equal(namedCount(found, []), 1);
  // searched by words the old row also has, the listing holds its stale row: the named one replaces it, and adds none
  const listed = [{ id: 'context:pond-1', label: 'Pond' }, { id: 'context:mill', label: 'Mill' }];
  assert.equal(namedCount(found, listed), 0);
  assert.equal(withNamed(found, listed).length, listed.length);
  assert.equal(namedCount([], listed), 0);
});

test('#6572: a creator\'s words on an imported thing at the top level (a zone, a hall) stand for its listed row', () => {
  const all = world();
  // as soul.game's Eden had them after the first naming sitting: a zone (an outline) and a hall (none), each named by
  // the creator, and a counter inside the hall, named too but not at the top level
  all.set('zone', n('zone', 'eden:zone@1', 'ground', [0, 0, 0], { placeName: 'Main Platform', aliases: 'station platform', origin: 'e_74b8fdec',
    outline: [[122000, -47400], [162000, -47400], [162000, -43800], [122000, -43800]] }));
  all.set('hall', { ...all.get('hall')!, placeName: 'Village Hall', origin: 'e_hall' });
  all.set('counter', n('counter', 'eden:counter@1', 'f0', [1e6, 0, 0], { placeName: 'tea counter', origin: 'e_counter' }));
  // found by the new words, which the published listing (the import's words) cannot find
  assert.deepEqual(namedLocations(all, 'main platform').map((l) => [l.label, l.origin]), [['Main Platform', 'e_74b8fdec']]);
  assert.deepEqual(namedLocations(all, 'station').map((l) => l.label), ['Main Platform']);
  const hall = namedLocations(all, 'village hall');
  assert.deepEqual(hall.map((l) => l.label), ['Village Hall'], 'a building, framed where it stands');
  assert.deepEqual(hall[0]!.target.map((v) => +v.toFixed(3)), [20, 2, 10]);
  assert.deepEqual(namedLocations(all, 'tea counter'), [], 'a thing inside a building is not a listed thing');
  // the unsearched listing loaded: the listed rows keep their framing and picture (their ids) and take the new words
  const listed = [{ id: 'context:e_74b8fdec', label: 'Station platform zone', p: [1, 2, 3] as const }, { id: 'context:e_hall', label: 'Hall 3', p: [4, 5, 6] as const },
    { id: 'context:mill', label: 'Mill', p: [7, 8, 9] as const }];
  const merged = withNamed(namedLocations(all), listed);
  assert.deepEqual(merged.map((l) => [l.id, l.label]), [['named:cinema', 'Cinema'], ['context:e_74b8fdec', 'Main Platform'], ['named:screen', 'Screen'],
    ['context:e_hall', 'Village Hall'], ['context:mill', 'Mill']]);
  assert.deepEqual((merged[1] as { p: readonly number[] }).p, [1, 2, 3], 'the listed row\'s framing');
  assert.deepEqual((merged[1] as { aliases?: readonly string[] }).aliases, ['station platform']);
  assert.equal(namedCount(namedLocations(all), listed), 2, 'the cinema and the screen; the zone and the hall replace their rows');
});

test('#7927: a thing a creator labels (a table, a light string) is not a place; an area and a building are', () => {
  const all = world();
  all.set('table', n('table', 'eden:long_table@1', 'ground', [5e6, 0, 5e6], { placeName: 'east table', aliases: 'commons-kitchen-table-4', origin: 'e_table' }));
  all.set('lights', n('lights', 'eden:string_lights@1', 'ground', [6e6, 0, 5e6], { placeName: 'dining lights', aliases: 'festoon lights\nlights-social-dining', origin: 'e_lights' }));
  all.set('zone', n('zone', 'eden:zone@1', 'ground', [0, 0, 0], { placeName: 'Market Kiosks', origin: 'e_zone', outline: [[50000, -30000], [60000, -30000], [60000, -20000], [50000, -20000]] }));
  all.set('hall', { ...all.get('hall')!, placeName: 'Village Hall', origin: 'e_hall' });
  assert.deepEqual(namedLocations(all).map((l) => l.label), ['Cinema', 'Market Kiosks', 'Screen', 'Village Hall']);
  assert.deepEqual(namedLocations(all, 'table'), []);
  assert.deepEqual(namedLocations(all, 'lights'), []);
  // a place named around the thing is listed, as any place
  all.set('supper', n('supper', 'eden:place@1', 'ground', [0, 0, 0], { placeName: 'Supper Lawn', aliases: 'dining lights', outline: [[3000, 3000], [8000, 3000], [8000, 8000], [3000, 8000]] }));
  assert.deepEqual(namedLocations(all, 'lights').map((l) => l.label), ['Supper Lawn']);
});

test('#7927: one place named twice is listed once; two places with one label say the place they are in', () => {
  const all = world();
  const square = (x: number, z: number, h: number) => [[x - h, z - h], [x + h, z - h], [x + h, z + h], [x - h, z + h]];
  // a quarter's zone (an imported thing, its listed row's) and its area, given the same label, as Eden's names batch did
  all.set('zone', n('zone', 'eden:zone@1', 'ground', [0, 0, 0], { placeName: 'Old Town', aliases: 'old-town-zone', origin: 'e_zone', outline: square(100000, 0, 40000) }));
  all.set('area', n('area', 'eden:place@1', 'ground', [0, 0, 0], { placeName: 'Old Town', aliases: 'town centre', what: 'The oldest streets.', origin: 'e_area', outline: square(101000, 0, 38000) }));
  const towns = namedLocations(all, 'old town');
  assert.deepEqual(towns.map((l) => [l.id, l.label]), [['named:zone', 'Old Town']], 'the row that stands for a listed row');
  assert.deepEqual([towns[0]!.aliases, towns[0]!.what], [['old-town-zone', 'town centre'], 'The oldest streets.']);
  const listed = [{ id: 'context:e_zone', label: 'Old town zone' }, { id: 'context:e_area', label: 'Old town' }, { id: 'context:mill', label: 'Mill' }];
  assert.deepEqual(withNamed(towns, listed).map((l) => l.label), ['Old Town', 'Mill'], 'both listed rows are stood for');
  assert.equal(namedCount(towns, listed), -1, 'one row for two');
  // two notice boards, one on the Commons and one at the Harbour, each a labelled part
  all.set('commons', n('commons', 'eden:place@1', 'ground', [0, 0, 0], { placeName: 'Commons', outline: square(0, 50000, 20000) }));
  all.set('harbour', n('harbour', 'eden:place@1', 'ground', [0, 0, 0], { placeName: 'Harbour', outline: square(0, -50000, 20000) }));
  all.set('b1', n('b1', 'eden:part@1', 'ground', [0, 0, 50e6], { placeName: 'notice board', partBox: [0, 1000, 0, 500, 500, 50] }));
  all.set('b2', n('b2', 'eden:part@1', 'ground', [0, 0, -50e6], { placeName: 'notice board', partBox: [0, 1000, 0, 500, 500, 50] }));
  assert.deepEqual(namedLocations(all, 'notice').map((l) => l.label), ['notice board, Commons', 'notice board, Harbour']);
  assert.deepEqual(namedLocations(all, 'harbour').map((l) => l.label), ['Harbour', 'notice board, Harbour']);
});

test('#7927: a description that only repeats an internal name is not shown', () => {
  const all = world();
  const at = (what: string) => { all.set('cinema', { ...all.get('cinema')!, aliases: 'film room\nstreet-notice-board-noticeboard-1', what }); return namedLocations(all, 'cinema')[0]!.what; };
  assert.equal(at('noticeboard 1'), undefined, 'a run of its import name\'s words');
  assert.equal(at('noticeboard-1'), undefined, 'a slug');
  assert.equal(at('Where the films are shown.'), 'Where the films are shown.');
  assert.equal(internalWhat('film room', ['street-notice-board-noticeboard-1']), false);
});

// #7967: a search finds a place by what is on there: a gathering in it (a thing many may join, by its entry's links)
test('a gathering\'s words find the smallest place that holds it, and Souls in a place are counted there', async () => {
  const { placeLife } = await import('./named-locations.ts');
  const w = world();
  // a court (10 by 10 m) inside a big green (100 by 100 m); a party table under a pavilion in the court; a bench beside it
  w.set('green', n('green', 'eden:place@1', 'ground', [0, 0, 0], { placeName: 'Village Green', outline: [[-50000, -50000], [50000, -50000], [50000, 50000], [-50000, 50000]] }));
  w.set('court', n('court', 'eden:place@1', 'ground', [0, 0, 0], { placeName: 'Pergola Court', outline: [[0, 0], [10000, 0], [10000, 10000], [0, 10000]] }));
  w.set('pavilion', n('pavilion', 'eden:pavilion@1', 'ground', [5e6, 0, 5e6]));
  w.set('party', n('party', 'eden:party@3', 'pavilion', [0, 0, 0], { placeName: 'Party table' }));
  w.set('bench', n('bench', 'eden:bench@1', 'ground', [-20e6, 0, 0], { placeName: 'East bench' }));
  w.set('ada', n('ada', 'eden:humanoid@1', 'ground', [2e6, 0, 3e6], { soul: 's-ada', creatorNamed: undefined }));
  const joins = { 'eden:party': 13, 'eden:bench': 3 };
  const places = placeLife(w, namedLocations(w), joins);
  const court = places.find((l) => l.label === 'Pergola Court'), green = places.find((l) => l.label === 'Village Green');
  assert.deepEqual(court?.doing, ['Party table', 'party'], 'the party, by its name and its kind\'s');
  assert.equal(court?.souls, 1, 'Ada stands in the court');
  assert.equal(green?.doing, undefined, 'the green around it is not "on" for it, nor for a bench (three may sit: no gathering)');
  assert.equal(locationMatches(court!, 'party'), true);
  assert.equal(locationMatches(green!, 'party'), false);
});
