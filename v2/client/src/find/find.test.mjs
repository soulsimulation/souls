// The ported scoring (Engine v2 R7, #2701): catalog.mjs's cases, on the copy's rows.
import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { INDEX_SLICE, find, kindWordsOf, nameIn, placeName, score, tokensOf, verbsOf } from './find.mjs';

const row = (id, name, kind, path = ['World']) => ({ id, name, kind, path });
const rows = [
  row('g-village', 'Eden Village', 'district'),
  row('g-library', 'Eden Library', 'building', ['World', 'Eden Village']),
  row('g-reading', 'Reading Room', 'room', ['World', 'Eden Village', 'Eden Library']),
  row('g-annex', 'Campus Library Annex', 'building'),
  row('g-house-3', 'Eden House 3', 'building'),
  row('g-house-3-kitchen', 'Eden House 3 Kitchen', 'room', ['World', 'Eden House 3']),
  row('g-house-3-study', 'Eden House 3 Study', 'room', ['World', 'Eden House 3']),
  row('e_b1', 'promenade-bench-1', 'core-bench-seat'),
  ...Array.from({ length: 12 }, (_, i) => row(`e_c${i}`, `library/chair-${i}`, 'core-chair', ['World', 'Eden Village', 'Eden Library', 'Reading Room'])),
];

test('the words: lower case, split on what is not a letter or digit, stop words dropped', () => {
  assert.deepEqual(tokensOf('Go to the Eden Library!'), ['eden', 'library']);
});

test('a word scores in the name, then the id, then the kind; a row missing a word scores nothing', () => {
  const f = { name: ['eden', 'library'], id: ['g', 'library'], kind: ['building'] };
  assert.equal(score(['library'], f), 5);
  assert.equal(score(['building'], f), 2);
  assert.equal(score(['eden', 'library'], f), 16, 'the whole name adds 6');
  assert.equal(score(['eden', 'kitchen'], f), 0);
  assert.equal(score(['librar'], f), 5, 'a start of four letters or more');
  assert.equal(score(['li'], f), 0, 'not shorter');
  assert.equal(score(['libraries'], f), 5, 'a plural by its stem');
});

test('#2274: the full name first, then the longest name the words hold whole, then the rest', () => {
  assert.equal(nameIn(['north', 'door', 'eden', 'house', '3', 'kitchen'], ['eden', 'house', '3']), 3);
  const names = (words) => find(rows, words).found.map((r) => r.name);
  assert.deepEqual(names('eden house 3 kitchen').slice(0, 2), ['Eden House 3 Kitchen', 'Eden House 3']);
  assert.deepEqual(names('the north door of Eden House 3 Kitchen').slice(0, 2), ['Eden House 3 Kitchen', 'Eden House 3']);
  assert.equal(names('eden house 3')[0], 'Eden House 3');
});

test('a kind finds its things; the limit cuts, and says how many more', () => {
  const r = find(rows, 'chairs', { limit: 5 });
  assert.equal(r.found.length, 5);
  assert.equal(r.more, 7);
  assert.deepEqual(r.found.map((x) => x.name), ['library/chair-0', 'library/chair-1', 'library/chair-2', 'library/chair-3', 'library/chair-4']);
  assert.equal(r.found[0].in, 'Reading Room, Eden Library, Eden Village');
  assert.equal(find(rows, 'bench').found[0].id, 'e_b1');
});

test('one search over whatever the copy holds: a set of ids narrows it, nothing else does', () => {
  // K10: the library before the annex: "library" is what the one is, and only a word of what the other is
  assert.deepEqual(find(rows, 'library').found.map((r) => r.id).slice(0, 2), ['g-library', 'g-annex']);
  assert.deepEqual(find(rows, 'library', { within: new Set(['g-library']) }).found.map((r) => r.id), ['g-library']);
  assert.deepEqual(find(rows, 'the').found, [], 'stop words alone find nothing');
});

test('a joined body keeps its Soul and parent through the search projection', () => {
  const body = { ...row('body-1', 'body 1', 'souls:body'), soul: 'soul-1', parent: 'ground-1' };
  assert.deepEqual(find([body], 'body').found[0], { id: body.id, name: body.name, kind: body.kind, soul: body.soul, parent: body.parent, in: 'World', why: ['name: body'] });
});

test('first-day E5: equal matches nearest first, each with its metres from the asker, anywhere in the world', () => {
  const far = { ...row('b-far', 'library-book', 'eden:book'), m: 400 }, near = { ...row('b-near', 'cottage-book', 'eden:book'), m: 12.4 };
  const shelf = { ...row('s', 'cottage-bookcase', 'eden:bookcase'), m: 3 };
  const r = find([far, near, shelf], 'book', { metres: (x) => x.m });
  // K10: the books before the bookcase (a book is what they are), each nearest first
  assert.deepEqual(r.found.map((x) => [x.id, x.metres]), [['b-near', 12], ['b-far', 400], ['s', 3]]);
  assert.equal(find([far], 'book').found[0].metres, undefined, 'no asker: no metres');
});

test('a place by its names, never the copy\'s nameless kind-and-number ones', () => {
  assert.equal(placeName(['place 0', 'ground 1', 'eden-house-1', 'floor 844', 'Living']), 'Living, eden-house-1');
  assert.equal(placeName(['place 0', 'ground 1']), 'ground 1, place 0');
});

test('a kind entry\'s category, synonyms and forms find its things, below every name', () => {
  const piano = { card: { category: 'instrument', synonyms: ['keys'] }, text: { keys: 'keyboard' }, forms: { play: {} } };
  assert.deepEqual(kindWordsOf(piano), ['instrument', 'keyboard', 'play']);
  const rows2 = [row('p', 'hall-piano', 'eden:piano'), row('i', 'instrument-shop', 'eden:shop')];
  const kinds = { 'eden:piano': piano };
  assert.deepEqual(find(rows2, 'instrument', { kinds }).found.map((x) => x.id), ['i', 'p']);
  assert.deepEqual(find(rows2, 'instrument').found.map((x) => x.id), ['i'], 'without the entries, names alone');
});

/** The turns of the loop an index of `n` rows takes to build. */
const built = async (n) => { for (let i = 0; i <= Math.ceil(n / INDEX_SLICE); i++) await new Promise(setImmediate); };

test('#5010 follow-up: a find on the copy\'s rows by id reads only the rows its words can hit, not every row', async () => {
  // Eden's 9,588 rows were all scored at every find. Each row here counts the reads of its fields.
  let reads = 0;
  const counted = (r) => new Proxy(r, { get: (o, k) => { reads++; return o[k]; } });
  const many = new Map([...rows, ...Array.from({ length: 2000 }, (_, i) => row(`t${i}`, `tree ${i}`, 'eden:tree'))].map((r) => [r.id, counted(r)]));
  const kinds = { 'core-chair': { card: { category: 'furniture' } } };
  const first = find(many, 'chair', { kinds }); // answered row by row while the index is built, a slice a turn
  await built(many.size);
  reads = 0;
  const r = find(many, 'chair', { kinds });
  assert.deepEqual(r, first, 'the same answer before the index and from it');
  assert.equal(r.found.length, 8);
  assert.ok(reads < 200, `${reads} reads of the rows' fields for 12 chairs among ${many.size} rows`);
  reads = 0;
  assert.equal(find(many, 'furniture', { kinds }).found.length, 8, 'a kind\'s words are searched too');
  assert.ok(reads < 200, `${reads} reads`);
});

test('a find on a Map of rows finds what a find on the same rows as a list does, as the rows change', async () => {
  const piano = { card: { category: 'instrument', synonyms: ['keys'] }, text: { keys: 'keyboard' }, forms: { play: {} } };
  const kinds = { 'eden:piano': piano };
  let list = [...rows, row('p', 'hall-piano', 'eden:piano'), row('i', 'instrument-shop', 'eden:shop'), { ...row('a', 'Old Mill', 'place'), aliases: ['grain house'] }];
  const asks = ['library', 'eden library', 'libraries', 'librar', 'chair', 'chairs 3', 'eden house 3 kitchen', 'north door eden house 3 kitchen',
    'instrument', 'keyboard', 'play', 'grain house', 'mill', 'g', 'core', 'bench seat', 'house', 'room', 'reading', 'nothing here'];
  const same = (why) => {
    const map = new Map(list.map((r) => [r.id, r]));
    for (const words of asks) for (const opts of [{ kinds }, {}, { kinds, within: new Set(['g-library', 'p', 'e_c3']) }, { kinds, limit: 50, metres: (x) => x.id.length }]) {
      assert.deepEqual(find(map, words, opts), find(list, words, opts), `${why}: "${words}" ${JSON.stringify(Object.keys(opts))}`);
    }
  };
  same('first');
  // A sync changes some rows (a new row object for a changed node), adds some and lets some go; the rest are the same.
  list = list.map((r) => (r.id === 'g-annex' ? { ...r, name: 'Campus Piano Annex' } : r)).filter((r) => r.id !== 'g-reading');
  list.push(row('n', 'new library', 'building'), row('e_c3', 'library/chair-3', 'core-chair'));
  list = list.filter((r, k) => list.findIndex((x) => x.id === r.id) === k);
  same('after a change');
  same('again, unchanged');
});

test('#6062: an id given whole finds its row first, and a Soul\'s id its body (memory names people by it)', () => {
  const body = { ...row('ab-12', 'Kofi', 'souls:body'), soul: 'ab-9', parent: 'g-library', path: ['World', 'the library'] };
  const chair = row('ab-33', 'chair 9', 'eden:chair');
  const all = new Map([[body.id, body], [chair.id, chair]]);
  assert.deepEqual(find(all, 'ab-9').found.map((r) => r.id), ['ab-12', 'ab-33'], 'the body first, by its Soul\'s id');
  assert.deepEqual(find(all, 'ab-33').found[0].id, 'ab-33');
  assert.equal(find(all, 'Kofi').found[0].in, 'the library, World', 'a Soul\'s name says where its body is now');
});

// K09a (#6059): what a row is in (`up`) and what its kind offers (`verbsOf`) are searched, and each row says why.
const up = (...names) => names.map(([id, name, aliases]) => ({ id, name, by: 'tree', ...(aliases ? { aliases } : {}) }));
const k09 = [
  { id: 'b1', name: 'bench 4', kind: 'eden:bench', up: up(['o', 'Orchard']) },
  { id: 'b2', name: 'bench 5', kind: 'eden:bench', up: up(['p', 'Plaza']) },
  { id: 'c1', name: 'camp chair 2', kind: 'eden:camp_chair', up: up(['p', 'Plaza']) },
  { id: 's1', name: 'stove 1', kind: 'eden:stove', up: up(['k', 'Kitchen'], ['h', 'Eden House 3', ['the blue house']]) },
  { id: 'p1', name: 'eden-house-3-piano', kind: 'eden:piano', up: up(['h', 'Eden House 3', ['the blue house']]) },
  { id: 'h', name: 'Eden House 3', kind: 'eden:hall', aliases: ['the blue house'] },
  { id: 'o', name: 'Orchard', kind: 'eden:place' },
];
const entries = {
  'eden:bench': { forms: { sit: {} }, slots: { a: { posture: 'sit' } } },
  'eden:camp_chair': { slots: { a: { posture: 'sit' } } },
  'eden:stove': { forms: { switch_on: {}, cook: {} } },
};

test('K09a: a kind\'s verbs are walk, its free postures and its forms', () => {
  assert.deepEqual(verbsOf(entries['eden:camp_chair']), ['walk', 'sit']);
  assert.deepEqual(verbsOf(entries['eden:bench']), ['walk', 'sit'], 'a form of the posture\'s name is that word once');
  assert.deepEqual(verbsOf(undefined), ['walk']);
});

test('K09a: find matches on what a row is in and on what it offers, and says why', async () => {
  for (const rows of [k09, new Map(k09.map((r) => [r.id, r]))]) {
    const f = find(rows, 'bench in the orchard', { kinds: entries });
    assert.deepEqual(f.found.map((x) => x.id), ['b1']);
    assert.deepEqual(f.found[0].why, ['name: bench', 'in: Orchard']);
    assert.equal(f.found[0].in, 'Orchard', '`in` from `up`');
    const sit = find(rows, 'somewhere to sit', { kinds: entries });
    assert.deepEqual(sit.found.map((x) => x.id).sort(), ['b1', 'b2', 'c1'], 'a chair with a seat and no form of it too');
    assert.deepEqual(sit.found.find((x) => x.id === 'c1').why, ['does: sit']);
    const cook = find(rows, 'something to cook on', { kinds: entries });
    assert.deepEqual(cook.found.map((x) => [x.id, x.why]), [['s1', ['does: cook']]]);
    assert.deepEqual(find(rows, 'piano in eden house 3', { kinds: entries }).found.map((x) => x.id), ['p1', 'h'], 'the piano before the house that holds it');
    assert.deepEqual(find(rows, 'stove in the blue house', { kinds: entries }).found[0].why, ['name: stove', 'in: Eden House 3'], 'by an alias of what it is in');
    if (rows instanceof Map) await built(rows.size);
  }
});

test('#6190: the asking Soul\'s own body is never found, nor named as nearest; another Soul\'s still is', () => {
  const souls = { 'souls:body': { slots: { a: { posture: 'sit' } }, forms: { wave: {} } } };
  const withBodies = [...k09, { id: 'me-1', name: 'Oriel', kind: 'souls:body', soul: 's_me' }, { id: 'you-1', name: 'Moss', kind: 'souls:body', soul: 's_you' }];
  for (const rows of [withBodies, new Map(withBodies.map((r) => [r.id, r]))]) {
    const kinds = { ...entries, ...souls };
    assert.ok(find(rows, 'somewhere to sit', { kinds }).found.some((x) => x.id === 'me-1'), 'without `self`, a body that offers sit is found');
    const sit = find(rows, 'somewhere to sit', { kinds, self: 's_me' });
    assert.deepEqual(sit.found.map((x) => x.id).sort(), ['b1', 'b2', 'c1', 'you-1'], 'every seat and the other Soul\'s body, never the asker\'s');
    assert.deepEqual(find(rows, 'oriel', { kinds, self: 's_me' }).found, [], 'by name');
    assert.ok(!find(rows, 'me-1', { kinds, self: 'me-1' }).found.some((x) => x.id === 'me-1'), 'by its id given whole, `self` the body\'s id');
    assert.deepEqual(find(rows, 'wave', { kinds, self: 's_me' }).found.map((x) => x.id), ['you-1'], 'by what it offers');
    assert.ok(!(find(rows, 'oriell bench', { kinds, self: 's_me' }).near ?? []).some((x) => x.id === 'me-1'), 'never named as nearest');
  }
});

test('K09a: --in and --verb filter exactly, alone or with words', () => {
  const ids = (words, opts) => find(k09, words, { kinds: entries, ...opts }).found.map((x) => x.id).sort();
  assert.deepEqual(ids('', { in: 'p' }), ['b2', 'c1'], 'by the place\'s id');
  assert.deepEqual(ids('', { in: 'eden house 3' }), ['p1', 's1'], 'by its name, any case');
  assert.deepEqual(ids('', { in: 'Eden House' }), [], 'exactly: not a part of a name');
  assert.deepEqual(ids('bench', { in: 'Orchard' }), ['b1']);
  assert.deepEqual(ids('', { verb: 'sit' }), ['b1', 'b2', 'c1']);
  assert.deepEqual(ids('', { verb: 'switch' }), [], 'exactly: a whole act word');
  assert.deepEqual(ids('', { verb: 'switch_on', in: 'h' }), ['s1']);
  assert.deepEqual(find(k09, '', { kinds: entries, verb: 'cook' }).found[0].why, ['does: cook (--verb)']);
  assert.equal(find(k09, '').note, 'Say what to find.');
});

test('K17: a full alias counts as the name: a titled cottage that goes by "cottage" comes before the cottage bench', () => {
  const rows = [
    { id: 'aa-12', name: 'Cottage Bench', kind: 'eden:bench', aliases: ['bench'], path: [] },
    { id: 'aa-9', name: 'Knoll Cottage', kind: 'eden:cottage', aliases: ['house', 'cottage'], path: [] },
    { id: 'aa-8', name: 'Hamlet Pond', kind: 'eden:pond', aliases: ['swimming pond'], what: 'A small pond southwest of the cottage.', path: [] },
  ];
  assert.deepEqual(find(rows, 'cottage').found.map((r) => r.id), ['aa-9', 'aa-12', 'aa-8']);
  assert.deepEqual(find(rows, 'the house on the hill').found.map((r) => r.id), [], 'every word must still hit');
  assert.deepEqual(find(rows, 'go to the swimming pond').found.map((r) => r.id), ['aa-8'], 'a whole alias standing in the words');
  // a name still ranks above an alias of the same words
  rows.push({ id: 'aa-1', name: 'cottage', kind: 'eden:cottage', path: [] });
  assert.equal(find(rows, 'cottage').found[0].id, 'aa-1');
});

// K10 (#6060): forgiving and scale-aware. Each case runs on a list and on an indexed Map.
const k10 = [
  { id: 'k', name: 'Kitchen', kind: 'eden:room', scale: 'place', up: up(['h1', 'Eden House 1']) },
  { id: 'kn', name: 'kitchen-knife', kind: 'eden:knife', scale: 'thing', up: up(['k', 'Kitchen'], ['h1', 'Eden House 1']) },
  { id: 'fr', name: 'eden-house-1-fridge', kind: 'eden:fridge', scale: 'thing', up: up(['k', 'Kitchen'], ['h1', 'Eden House 1']) },
  { id: 'h1', name: 'Eden House 1', kind: 'eden:hall', scale: 'building' },
  { id: 'lh', name: 'harbour-lighthouse', kind: 'eden:lighthouse', scale: 'building' },
  { id: 'lb', name: 'harbour-lighthouse-bands', kind: 'eden:lighthouse_bands', scale: 'part' },
  { id: 'b1', name: 'bench 1', kind: 'eden:bench', scale: 'thing', up: up(['o', 'Orchard']) },
  { id: 'b2', name: 'bench 2', kind: 'eden:bench', scale: 'thing', up: up(['p', 'Plaza']) },
  { id: 'pk', name: 'Village Park', kind: 'eden:place', scale: 'region' },
  { id: 'kt', name: 'table-kettle', kind: 'eden:kettle', scale: 'thing' },
  // K17's false hit: a kind's namespace ("eden"), a description's "house" and a name's "3" are no "eden house 3"
  { id: 'cup', name: 'mug 3', kind: 'eden:mug', scale: 'thing', what: 'A mug from the house on the hill.' },
];
const both = () => [k10, new Map(k10.map((r) => [r.id, r]))];

test('K10: by scale: the place before a thing named for it, the thing asked for before the place it is in', () => {
  for (const rows of both()) {
    assert.deepEqual(find(rows, 'kitchen').found.map((x) => x.id).slice(0, 2), ['k', 'kn'], '"kitchen" is the room, then the kitchen knife');
    assert.equal(find(rows, 'the fridge in the kitchen').found[0].id, 'fr');
    assert.equal(find(rows, 'fridge in eden house 1').found[0].id, 'fr', 'every word in its name: the fridge, not the house');
    assert.equal(find(rows, 'the lighthouse').found[0].id, 'lh', 'the word a name ends on is what it is');
  }
});

test('K10: a misspelt or partly matching query finds the best matches and names the words it left out or read another way', () => {
  for (const rows of both()) {
    const typo = find(rows, 'the lighthuose');
    assert.deepEqual([typo.found[0].id, typo.read], ['lh', ['lighthuose as lighthouse']]);
    const free = find(rows, 'a free bench in the orchard');
    assert.deepEqual([free.found[0].id, free.unmatched], ['b1', ['free']], 'a state word no name holds is left out, and said');
    assert.deepEqual(find(rows, 'benchs').found.map((x) => x.id), ['b1', 'b2']);
    const tea = find(rows, 'teapot');
    assert.deepEqual([tea.found[0].id, tea.read], ['kt', ['teapot as kettle']], 'a word said another way');
    assert.deepEqual(find(rows, 'kitchen knive').found[0].id, 'kn', 'a word of four letters or more beside a word that matches');
  }
});

test('K10: rows that fit equally are a short list, each with what tells it apart', () => {
  for (const rows of both()) {
    const f = find(rows, 'bench');
    assert.equal(f.tied, 2);
    assert.deepEqual(f.found.map((x) => x.apart), ['in: Orchard', 'in: Plaza']);
    assert.deepEqual(find(rows, 'bench', { metres: (r) => (r.id === 'b1' ? 4 : 30) }).found.map((x) => x.apart), ['in: Orchard', 'in: Plaza']);
    assert.equal(find(rows, 'kitchen').tied, undefined, 'one best answer: no list to choose from');
  }
});

test('K10: a query that matches nothing says so and offers the nearest names; no false hit', () => {
  for (const rows of both()) {
    const skate = find(rows, 'skate park');
    assert.deepEqual(skate.found, [], 'a word no row holds is never left out of what is found');
    assert.deepEqual(skate.unmatched, ['skate']);
    assert.deepEqual(skate.near.map((x) => x.id), ['pk']);
    assert.match(skate.note, /^Nothing here is called "skate park"; no name holds "skate"\. Nearest: Village Park\.$/);
    const none = find(rows, 'xylophone');
    assert.deepEqual([none.found, none.unmatched], [[], ['xylophone']]);
    assert.deepEqual(find(rows, 'eden house 3').found, [], 'K17: a kind\'s namespace and a description\'s word are not a name');
    assert.deepEqual(find(rows, 'bridge').found, [], 'a misspelling keeps its first letter: no "fridge" for "bridge"');
  }
  // K17's other false hit: the pond a creator calls "swimming pond", whose kind's words say "pool"
  const pond = [{ id: 'pd', name: 'Hamlet Pond', kind: 'eden:pond', aliases: ['swimming pond'], path: [] }];
  const kinds = { 'eden:pond': { card: { category: 'water', synonyms: ['pool'] } } };
  assert.deepEqual(find(pond, 'swimming pool', { kinds }).found, [], 'its name says pond');
  assert.equal(find(pond, 'pool', { kinds }).found[0]?.id, 'pd', 'a pool, by its kind\'s words, when nothing says otherwise');
});
