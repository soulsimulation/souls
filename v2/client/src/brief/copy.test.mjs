// The daemon reads its copy as rows after every follow (`hearing`), and a walking body re-hashes itself and the room
// above it at each one. The rows' decoded records must stay those the copy still holds: before this, every version
// of the room stayed decoded and the daemon grew by megabytes a second while one Soul walked, until Node's heap ran
// out (Mars rehearsal, 22 Nov 2026).
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { test } from 'node:test';
import { setFlagsFromString } from 'node:v8';
import { runInNewContext } from 'node:vm';
import { encode } from '../history/day.mjs';
import { allFields, childrenOf, decode, posesOf, rememberPublicWords, rowsOf, shapesOf, takeRecords, wordsOf } from './copy.mjs';

setFlagsFromString('--expose-gc');
const gc = runInNewContext('gc');
const heap = () => { gc(); gc(); return process.memoryUsage().heapUsed; };

const scope = Buffer.from('scope');
const hashOf = (raw) => `1220${createHash('sha256').update(raw).digest('hex')}`;

/** A copy as replica's `Copy` keeps it after a sync: only the records its roots reach. */
function walkingCopy(things) {
  const held = new Map(), put = (m) => { const raw = encode(m), h = hashOf(raw); held.set(h, raw); return h; };
  const children = [];
  for (let i = 0; i < things; i++) {
    children.push(Buffer.from(put(new Map([[1, [scope, 100 + i]], [2, 'eden:chair'], [7, new Map([[2, [i * 1000, 0, 0]]])], [10, []]])), 'hex'));
  }
  let roots = {}, was = [];
  const copy = { roots: () => JSON.stringify(roots), record: (h) => held.get(h) };
  /** One stream part: the body a step on, so it and its room have new hashes, and the old ones are let go. */
  copy.step = (x) => {
    const body = put(new Map([[1, [scope, 2]], [2, 'souls:body'], [3, [scope, 1]], [7, new Map([[2, [x, 0, 0]]])], [10, []]]));
    const room = put(new Map([[1, [scope, 1]], [2, 'eden:place'], [10, [...children, Buffer.from(body, 'hex')]]]));
    for (const h of was) held.delete(h);
    was = [body, room];
    roots = { 0: room };
  };
  return copy;
}

test('rows read after every step of a walk keep the heap flat', () => {
  const copy = walkingCopy(2000);
  copy.step(0);
  rowsOf(copy);
  const before = heap();
  for (let x = 1; x <= 300; x++) { copy.step(x); rowsOf(copy); posesOf(copy); }
  const grew = heap() - before;
  // Every room version kept decoded was about 0.5 MB here (150 MB over the walk); the room's current one is all.
  assert.ok(grew < 10e6, `heap grew ${(grew / 1e6).toFixed(1)} MB over 300 steps`);
  const rows = rowsOf(copy);
  assert.equal(rows.size, 2002);
  assert.deepEqual(rows.get('73636f7065-2').pos, [300, 0, 0], 'the body where its last step put it');
  assert.deepEqual(posesOf(copy).get('73636f7065-101').at, [1, 0, 0]);
});

// 26 Nov 2026: the daemon read Eden's 9,588 rows afresh for every command, follow and hearing, and its loop was held for
// seconds at a time (`schedule: no beat for 25 s`, commands answered `daemon-not-answering`). An unchanged copy gives
// the rows it gave; a step reads again only the nodes it re-hashed, and a sync's records are decoded as they come.
test('rows are read again only where the copy changed', () => {
  const copy = walkingCopy(2000), record = copy.record;
  let reads = 0;
  copy.record = (h) => { reads++; return record(h); };
  copy.step(0);
  const first = rowsOf(copy);
  assert.equal(rowsOf(copy), first, 'an unchanged copy: the same rows, nothing read');
  copy.step(1);
  reads = 0;
  const after = rowsOf(copy);
  assert.equal(reads, 2, 'the body a step on and its room; no chair read again');
  assert.equal(after.get('73636f7065-100'), first.get('73636f7065-100'), 'a chair\'s row is the one read before');
  assert.notEqual(after.get('73636f7065-2'), first.get('73636f7065-2'));
  assert.deepEqual(after.get('73636f7065-2').pos, [1, 0, 0]);
  assert.equal(after.size, 2002);
});

test('a sync\'s records taken as they come are not decoded again when the rows are read', () => {
  const held = new Map(), put = (m) => { const raw = encode(m), h = hashOf(raw); held.set(h, raw); return h; };
  const chairs = Array.from({ length: 50 }, (_, i) => put(new Map([[1, [scope, 100 + i]], [2, 'eden:chair'], [10, []]])));
  const room = put(new Map([[1, [scope, 1]], [2, 'eden:place'], [10, chairs.map((h) => Buffer.from(h, 'hex'))]]));
  let reads = 0;
  const copy = { roots: () => JSON.stringify({ 0: room }), record: (h) => { reads++; return held.get(h); } };
  const asked = encode(new Map([[20, 1], [22, [room, ...chairs].map((h) => Buffer.from(h, 'hex'))]]));
  takeRecords(copy, encode(new Map([[22, [room, ...chairs].map((h) => held.get(h))]])), asked);
  assert.equal(rowsOf(copy).size, 51);
  assert.equal(reads, 0, 'every record was decoded as the sync took it');
});

// #4713: the open ground's terrain tiles are a record of their own, named by the ground's key 0.
test('a node\'s fields read its big field from its own record', () => {
  const held = new Map(), put = (m) => { const raw = encode(m), h = hashOf(raw); held.set(h, raw); return h; };
  const copy = { record: (h) => held.get(h) };
  const tiles = [[0, 0, Buffer.from('heights'), Buffer.from('classes')]];
  const big = put(new Map([[1, [scope, 1]], [5, new Map([[1, 1]])], [6, new Map([[25, tiles]])]]));
  const ground = new Map([[0, [[25, Buffer.from(big, 'hex')]]], [1, [scope, 1]], [6, new Map([[24, 64000]])], [10, []]]);
  const f = allFields(copy, ground);
  assert.equal(f.get(24), 64000);
  assert.deepEqual(f.get(25).map(([x, z]) => [x, z]), [[0, 0]]);
  assert.equal(allFields({ record: () => undefined }, ground).has(25), false, 'not held: left out');
});

// #5006 finding 5: a creator's where, clear and free read each node's shape from the copy, with no browser.
test('a node\'s shape: its slot, outline, solids, slots, line and scale, mm in its own frame', () => {
  const held = new Map(), put = (m) => { const raw = encode(m), h = hashOf(raw); held.set(h, raw); return Buffer.from(h, 'hex'); };
  const cup = put(new Map([[1, [scope, 3]], [2, 'eden:cup'], [3, [scope, 2]], [4, 1], [10, []]]));
  const table = put(new Map([[1, [scope, 2]], [2, 'eden:table'], [3, [scope, 1]], [6, new Map([[12, [[0, 0, 500, 250, 0, 0, 700]]], [13, [[1, 500, 0, 0, 90000, 1]]], [23, 2_000_000]])], [10, [cup]]]));
  const path = put(new Map([[1, [scope, 4]], [2, 'eden:footpath'], [3, [scope, 1]], [6, new Map([[16, [[0, 0], [5000, 0]]]])], [10, []]]));
  const room = put(new Map([[1, [scope, 1]], [2, 'eden:room'], [6, new Map([[11, [[0, 0], [4000, 0], [4000, 2000]]]])], [10, [table, path]]]));
  const s = shapesOf({ roots: () => JSON.stringify({ 0: room.toString('hex') }), record: (h) => held.get(h) });
  assert.deepEqual(s.get('73636f7065-1'), { outline: [[0, 0], [4000, 0], [4000, 2000]] });
  assert.deepEqual(s.get('73636f7065-2'), { solids: [[0, 0, 500, 250, 0, 0, 700]], slots: [[1, 500, 0, 0, 90000, 1]], scale: 2_000_000 });
  assert.deepEqual(s.get('73636f7065-3'), { slot: 1 });
  assert.deepEqual(s.get('73636f7065-4'), { line: [[0, 0], [5000, 0]] });
});

// #4837: a book a shelf's take made holds its title and first page as references (fields 29 and 30 of eden:book), and
// the sync answer that brings its record carries their words (key 27). Its row keeps them by field, and its entry
// names them; field 30 is a body's name only on a body, never a book's first page.
const PAGE = 'Every evening for forty-one years, Osric Vale had walked the canal path with his long brass pole, lighting the lamps one by one.';
test('a held book\'s title and first page are the words the world gave beside its record', () => {
  const held = new Map(), put = (m) => { const raw = encode(m), h = hashOf(raw); held.set(h, raw); return { raw, h }; };
  const ref = (n) => new Map([[21, [scope, n]]]);
  const book = put(new Map([[1, [scope, 9]], [2, 'eden:book@1220ab'], [3, [scope, 2]], [5, new Map([[1, 1]])], [6, new Map([[28, 0], [29, ref(41)], [30, ref(42)]])], [10, []]]));
  const body = put(new Map([[1, [scope, 2]], [2, 'souls:body'], [3, [scope, 1]], [5, new Map([[1, 1]])], [6, new Map([[30, ref(43)]])], [10, [Buffer.from(book.h, 'hex')]]]));
  const room = put(new Map([[1, [scope, 1]], [2, 'eden:place'], [10, [Buffer.from(body.h, 'hex')]]]));
  const copy = { roots: () => JSON.stringify({ 0: room.h }), record: (h) => held.get(h) };
  assert.equal(rowsOf(copy).get('73636f7065-9').words, undefined, 'no words given yet');
  rememberPublicWords(copy, encode(new Map([[22, [book.raw, body.raw]], [27, [
    [[scope, 41], Buffer.from("The Lamplighter's Last Summer")],
    [[scope, 42], Buffer.from(PAGE)],
    [[scope, 43], Buffer.from('Wren')],
  ]]])));
  const rows = rowsOf(copy), row = rows.get('73636f7065-9');
  assert.equal(row.name, 'book 9', 'a book is not named by its first page');
  assert.equal(rows.get('73636f7065-2').name, 'Wren', 'a body is named by its owner\'s words');
  const entry = { state: { open: { n: 28, type: 'bool' }, title: { n: 29, type: 'text' }, first_page: { n: 30, type: 'text' } } };
  assert.deepEqual(wordsOf(row, entry), {
    title: "The Lamplighter's Last Summer",
    first_page: PAGE,
  });
  assert.deepEqual(wordsOf(row, undefined), {}, 'no entry: no names for them');
  assert.ok(!Object.keys(row).includes('words'), 'kept off the printed row');
});

// #4837 review: a thing other than a body goes by its field 30 words when they read as a name (a screen's title, a
// calendar entry's words), as before; a page of text there (a book's first page) is never its name.
test('a screen and a calendar entry are named by their field 30 words; a book never by its first page', () => {
  const held = new Map(), put = (m) => { const raw = encode(m), h = hashOf(raw); held.set(h, raw); return { raw, h }; };
  const ref = (n) => new Map([[21, [scope, n]]]);
  const thing = (n, kind, f30) => put(new Map([[1, [scope, n]], [2, kind], [3, [scope, 1]], [5, new Map([[1, 1]])], [6, new Map([[30, ref(f30)]])], [10, []]]));
  const screen = thing(5, 'eden:screen@1220aa', 51), entry = thing(6, 'eden:calendar_entry@1220bb', 61), book = thing(7, 'eden:book@1220cc', 71);
  const room = put(new Map([[1, [scope, 1]], [2, 'eden:place'], [10, [screen, entry, book].map((t) => Buffer.from(t.h, 'hex'))]]));
  const copy = { roots: () => JSON.stringify({ 0: room.h }), record: (h) => held.get(h) };
  rememberPublicWords(copy, encode(new Map([[22, [screen.raw, entry.raw, book.raw]], [27, [
    [[scope, 51], Buffer.from('Tonight: the lantern parade')],
    [[scope, 61], Buffer.from('Pancakes at nine in the commons')],
    [[scope, 71], Buffer.from(PAGE)],
  ]]])));
  const rows = rowsOf(copy);
  assert.equal(rows.get('73636f7065-5').name, 'Tonight: the lantern parade', 'a screen by its title');
  assert.equal(rows.get('73636f7065-6').name, 'Pancakes at nine in the commons', 'a calendar entry by its words');
  assert.equal(rows.get('73636f7065-7').name, 'book 7', 'a book not by its first page');
});

test('#5374, #5412, E303: a bay\'s waits and braced places and a crew\'s goal and load are on their rows, not printed', () => {
  const held = new Map(), put = (m) => { const raw = encode(m), h = hashOf(raw); held.set(h, raw); return h; };
  const bay = put(new Map([[1, [scope, 2]], [2, 'mars:rack_bay@1220aa'], [3, [scope, 1]], [6, new Map([[147, new Map([[2, []], [3, [2]]])], [150, [1]]])], [10, []]]));
  const member = [['mars:front', [scope, 9], [scope, 8], [scope, 7], [scope, 6]]];
  const crew = put(new Map([[1, [scope, 3]], [2, 'mars:carry_activity@1220bb'], [3, [scope, 1]], [6, new Map([[2, 2], [4, member], [148, [[scope, 2], 3]], [149, [[scope, 4]]]])], [10, []]]));
  const room = put(new Map([[1, [scope, 1]], [2, 'eden:place'], [10, [bay, crew].map((h) => Buffer.from(h, 'hex'))]]));
  const rows = rowsOf({ roots: () => JSON.stringify({ 0: room }), record: (h) => held.get(h) });
  const b = rows.get('73636f7065-2'), c = rows.get('73636f7065-3');
  assert.deepEqual([...b.waits], [[2, []], [3, [2]]]);
  assert.deepEqual([...b.braced], [1], 'its braced places (F_BRACED)');
  assert.equal(c.braced, undefined, 'not stated: absent');
  assert.deepEqual(c.goal, { bay: '73636f7065-2', slot: 3 });
  assert.equal(c.load, '73636f7065-4', 'the load its goal names');
  assert.ok(!('waits' in JSON.parse(JSON.stringify(b))) && !('goal' in JSON.parse(JSON.stringify(c))), 'never printed');
  assert.ok(!('load' in JSON.parse(JSON.stringify(c))) && !('braced' in JSON.parse(JSON.stringify(b))), 'never printed');
});

// E305: an assembly's F_WAITS (147) maps each empty place's number to the places it waits on; on a plan of 21 or more
// places (`mars:deck_row_2`) its place 21's row is a list of numbers under key 21, which is not a words reference
// (`{21: [scope, counter]}`). Taken as one, the copy's sync threw and every Soul in the world was left unconnected.
test('a field keyed by place numbers, place 21 among them, is not a words reference: the sync takes it', () => {
  const held = new Map(), put = (m) => { const raw = encode(m), h = hashOf(raw); held.set(h, raw); return { raw, h }; };
  const waits = new Map([[20, [10, 11]], [21, [10, 12, 13]]]);
  const row = put(new Map([[1, [scope, 7]], [2, 'mars:deck_row_2@1220ab'], [3, [scope, 1]], [5, new Map([[1, 1]])], [6, new Map([[147, waits], [30, new Map([[21, [scope, 44]]])]])], [10, []]]));
  const room = put(new Map([[1, [scope, 1]], [2, 'eden:place'], [10, [Buffer.from(row.h, 'hex')]]]));
  const copy = { roots: () => JSON.stringify({ 0: room.h }), record: (h) => held.get(h) };
  const frame = encode(new Map([[22, [row.raw]], [27, [[[scope, 44], Buffer.from('deck row')]]]]));
  assert.doesNotThrow(() => takeRecords(copy, frame, encode(new Map([[22, [Buffer.from(row.h, 'hex')]]]))));
  assert.equal(rowsOf(copy).get('73636f7065-7').name, 'deck row', 'its own words still name it');
});

// K09a (#6059): a row carries its scale, what it is in by the tree (named rows only, nearest first) and its storey.
test('K09a: a row\'s scale, its chain of parents by the tree and its level; a renamed parent re-reads its rows', () => {
  const held = new Map(), put = (m) => { const raw = encode(m), h = hashOf(raw); held.set(h, raw); return { raw, h, b: Buffer.from(h, 'hex') }; };
  const ref = (n) => new Map([[21, [scope, n]]]), pub = new Map([[5, new Map([[1, 1]])]]);
  const named = (n, kind, parent, words, kids = [], extra = []) => put(new Map([[1, [scope, n]], [2, kind], [3, [scope, parent]], ...pub, [6, new Map([[4, ref(words)], ...extra])], [10, kids.map((k) => k.b)]]));
  const bench = named(6, 'eden:bench', 4, 61);
  const floor = put(new Map([[1, [scope, 4]], [2, 'eden:floor'], [3, [scope, 3]], [6, new Map([[5, 1]])], [10, [bench.b]]]));
  const house = named(3, 'eden:hall', 2, 31, [floor]);
  const area = named(2, 'eden:place', 1, 21, [house]);
  const ground = put(new Map([[1, [scope, 1]], [2, 'eden:ground'], [10, [area.b]]]));
  const copy = { roots: () => JSON.stringify({ 0: ground.h }), record: (h) => held.get(h) };
  const words = (pairs) => rememberPublicWords(copy, encode(new Map([[22, [bench.raw, house.raw, area.raw]], [27, pairs.map(([n, w]) => [[scope, n], Buffer.from(w)])]])));
  words([[61, 'garden bench'], [31, 'Eden House 3'], [21, 'Old Town']]);
  const rows = rowsOf(copy), b = rows.get('73636f7065-6');
  assert.deepEqual(b.up, [{ id: '73636f7065-3', name: 'Eden House 3', scale: 'building', by: 'tree' }, { id: '73636f7065-2', name: 'Old Town', scale: 'region', by: 'tree' }],
    'nearest first; the floor and the ground have no name of their own and are left out');
  assert.equal(b.level, 1, 'its storey, from the floor above it');
  assert.equal(b.scale, 'thing');
  assert.equal(rows.get('73636f7065-3').scale, 'building', 'a thing with a floor among its children');
  assert.equal(rows.get('73636f7065-4').scale, undefined, 'a floor is no place or thing');
  assert.equal(rows.get('73636f7065-1').scale, 'region', 'the ground');
  words([[61, 'garden bench'], [31, 'Eden House Three'], [21, 'Old Town']]);
  const again = rowsOf(copy).get('73636f7065-6');
  assert.notEqual(again, b, 'a parent renamed: a new row, so the find index reads it again');
  assert.equal(again.up[0].name, 'Eden House Three');
});

// K09b (#6093): a row carries its record's fields and the Souls' bodies sitting or lying in it, for its state; neither
// is printed. A body sitting down re-hashes its seat, so the seat's row is new and `find` reads it again.
test('K09b: a row holds its fields and how many bodies are in it', () => {
  const held = new Map(), put = (m) => { const raw = encode(m), h = hashOf(raw); held.set(h, raw); return Buffer.from(h, 'hex'); };
  const body = put(new Map([[1, [scope, 3]], [2, 'souls:body'], [3, [scope, 2]], [10, []]]));
  const cup = put(new Map([[1, [scope, 4]], [2, 'eden:cup'], [3, [scope, 2]], [10, []]]));
  const free = put(new Map([[1, [scope, 2]], [2, 'eden:bench'], [3, [scope, 1]], [6, new Map([[28, 1]])], [10, [cup]]]));
  const sat = put(new Map([[1, [scope, 2]], [2, 'eden:bench'], [3, [scope, 1]], [6, new Map([[28, 1]])], [10, [cup, body]]]));
  let roots = {};
  const copy = { roots: () => JSON.stringify(roots), record: (h) => held.get(h) };
  roots = { 0: put(new Map([[1, [scope, 1]], [2, 'eden:place'], [10, [free]]])).toString('hex') };
  const before = rowsOf(copy).get('73636f7065-2');
  assert.equal(before.seated, undefined, 'a cup is no body');
  assert.equal(Number(before.fields.get(28)), 1, 'a bool field, as replica holds it (0 or 1)');
  assert.ok(!Object.keys(before).includes('fields') && !JSON.stringify(before).includes('seated'), 'never printed');
  roots = { 0: put(new Map([[1, [scope, 1]], [2, 'eden:place'], [10, [sat]]])).toString('hex') };
  const after = rowsOf(copy).get('73636f7065-2');
  assert.notEqual(after, before);
  assert.equal(after.seated, 1);
});

// souls#6675: a node with more than 64 children lists chunk records' hashes (`{5: audience, 10: [hash, ...]}`, no id),
// and chunks of chunks past 64 chunks. Its rows, poses and children are read through them; a chunk is never a row.
test('souls#6675: a node\'s children are read through its chunks, which are never rows', () => {
  const held = new Map(), put = (m) => { const raw = encode(m), h = hashOf(raw); held.set(h, raw); return h; };
  const audience = new Map([[1, 1]]), bytes = (h) => Buffer.from(h, 'hex');
  const things = Array.from({ length: 130 }, (_, i) => put(new Map([[1, [scope, 10 + i]], [2, 'eden:chair'], [3, [scope, 1]], [7, new Map([[2, [i * 1000, 0, 0]]])], [10, []]])));
  const chunk = (hs) => put(new Map([[5, audience], [10, hs.map(bytes)]]));
  const runs = [things.slice(0, 64), things.slice(64, 128), things.slice(128)].map(chunk);
  // Two levels: the place lists one chunk of chunks, as a node past 64 chunks would
  const place = put(new Map([[1, [scope, 1]], [2, 'eden:place'], [5, audience], [10, [chunk(runs)].map(bytes)]]));
  const copy = { roots: () => JSON.stringify({ 0: place }), record: (h) => held.get(h) };
  const rows = rowsOf(copy);
  assert.equal(rows.size, 131, 'the place and its 130 things, no chunk');
  assert.equal(rows.get('73636f7065-1').children, 130);
  assert.equal(rows.get('73636f7065-139').parent, '73636f7065-1');
  assert.deepEqual(posesOf(copy).get('73636f7065-139').at, [129, 0, 0]);
  assert.deepEqual(childrenOf(copy, decode(held.get(place))), things);
});
