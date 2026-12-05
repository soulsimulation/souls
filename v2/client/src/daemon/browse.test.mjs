// K11 (#6061): browse the copy as a tree, inspect's related rows, and catalog's nearest of each kind, a page at a time.
import { strict as assert } from 'node:assert';
import { test } from 'node:test';
import { BROWSE_PAGE, browse, related } from './browse.mjs';
import { BUDGET, catalog } from './reads.mjs';
import { requestOf } from '../cli/souls.mjs';

const M = 1e6; // µm a metre
const u = (id, name, scale) => ({ id, name, scale, by: 'tree' });
const WORLD = u('w-0', 'Eden', 'region'), HOUSE = u('w-2', 'Eden house 3', 'building'), LIVING = u('w-4', 'Living room', 'place');
const row = (id, name, kind, parent, { scale, up = [], level, pos, children = 0, entry, soul } = {}) =>
  [id, { id, name, kind, ...(entry ? { entry } : {}), ...(scale ? { scale } : {}), parent, path: [], ...(up.length ? { up } : {}), ...(level !== undefined ? { level } : {}), children, ...(pos ? { pos: pos.map((c) => c * M) } : {}), ...(soul ? { soul } : {}) }];
const base = () => new Map([
  row('w-0', 'Eden', 'eden:world', null, { scale: 'region', children: 1 }),
  row('w-1', 'ground 1', 'eden:ground', 'w-0', { up: [WORLD], children: 3 }), // nameless: no scale of its own here
  row('w-2', 'Eden house 3', 'eden:building', 'w-1', { scale: 'building', up: [WORLD], pos: [100, 0, 0], children: 1 }),
  row('w-3', 'floor 7', 'eden:floor', 'w-2', { up: [HOUSE, WORLD], children: 3 }), // no scale: never listed
  row('w-4', 'Living room', 'eden:room', 'w-3', { scale: 'place', up: [HOUSE, WORLD], level: 0, children: 2 }),
  row('w-5', 'piano', 'eden:piano', 'w-4', { scale: 'thing', up: [LIVING, HOUSE, WORLD], level: 0, pos: [2, 0, 0] }),
  row('w-6', 'sofa', 'eden:sofa', 'w-4', { scale: 'thing', up: [LIVING, HOUSE, WORLD], level: 0, pos: [5, 0, 0] }),
  row('w-7', 'bookcase', 'eden:bookcase', 'w-3', { scale: 'thing', up: [HOUSE, WORLD], level: 0, pos: [-30, 0, 0] }),
  row('w-8', 'west lake', 'eden:place', 'w-1', { scale: 'region', up: [WORLD] }),
  row('w-9', 'bench', 'eden:bench', 'w-1', { scale: 'thing', up: [WORLD], pos: [0, 0, 5] }),
  row('w-10', 'piano', 'eden:piano', 'w-1', { scale: 'thing', up: [WORLD], pos: [140, 0, 0] }),
  row('w-11', 'chair', 'souls:kind', 'w-1', { scale: 'thing', up: [WORLD] }), // a kind's record: never listed
  row('w-12', 'Ada', 'souls:body', 'w-1', { scale: 'soul', up: [WORLD], pos: [0, 0, 0], soul: 's-1' }),
]);

test('browse: the top of the world, then a building, its rooms before its floors\' things, then a room', () => {
  const rows = base(), top = browse(rows);
  assert.equal(top.ok, true);
  assert.equal(top.at, 'the world');
  assert.equal(top.world, 'Eden');
  assert.deepEqual(top.rows.map((r) => r.name), ['west lake', 'Eden house 3', 'bench', 'piano', 'Ada'], 'bigger first, then by name; the ground, a floor and a kind record are walked through or left out');
  assert.deepEqual(top.rows[1], { id: 'w-2', name: 'Eden house 3', kind: 'eden:building', scale: 'building', holds: 2 });
  assert.equal(top.next, undefined);
  const house = browse(rows, 'w-2');
  assert.deepEqual(house.rows.map((r) => [r.name, r.scale, r.level, r.holds]), [['Living room', 'place', 0, 2], ['bookcase', 'thing', 0, undefined]]);
  assert.deepEqual(house.up, [{ id: 'w-0', name: 'Eden' }]);
  assert.deepEqual(browse(rows, 'w-4').rows.map((r) => r.id), ['w-5', 'w-6']);
  assert.match(browse(rows, 'w-5').note, /holds nothing/);
  assert.equal(browse(rows, 'w-0').at, 'the world', 'the root is the top');
  assert.equal(browse(rows, 'nope').code, 'browse.unknown-id');
});

test('browse: a named place lists the rows whose up holds it (K16\'s outline places)', () => {
  const rows = base(), CAMP = u('w-8', 'west lake', 'region');
  rows.set('w-9', { ...rows.get('w-9'), up: [{ ...CAMP, by: 'outline' }, WORLD] });
  assert.deepEqual(browse(rows, 'w-8').rows.map((r) => r.name), ['bench']);
  assert.equal(browse(rows).rows.find((r) => r.id === 'w-8').holds, 1);
});

test('browse: pages of at most BROWSE_PAGE rows within the byte budget, each saying how to get the next', () => {
  const rows = base();
  for (let i = 0; i < 100; i++) rows.set(`b-${i}`, row(`b-${i}`, `book ${i}`, 'eden:book', 'w-4', { scale: 'thing', up: [LIVING, HOUSE, WORLD], level: 0, pos: [1, 1, i / 10] })[1]);
  // More than a page in few kinds: the kinds, with how many of each; --kind lists one kind's rows, --all every row.
  const grouped = browse(rows, 'w-4');
  assert.deepEqual(grouped.kinds, [{ kind: 'eden:book', scale: 'thing', count: 100 }, { kind: 'eden:piano', scale: 'thing', count: 1 }, { kind: 'eden:sofa', scale: 'thing', count: 1 }]);
  assert.equal(grouped.rows, undefined);
  assert.match(grouped.then, /browse w-4 --kind <kind>/);
  assert.deepEqual(browse(rows, 'w-4', { kind: 'eden:piano' }).rows.map((r) => r.id), ['w-5']);
  const books = browse(rows, 'w-4', { kind: 'eden:book' });
  assert.deepEqual([books.total, books.rows.length, books.next], [100, BROWSE_PAGE, `browse w-4 --kind eden:book --cursor ${BROWSE_PAGE}`]);
  const first = browse(rows, 'w-4', { all: true });
  assert.equal(first.rows.length, BROWSE_PAGE);
  assert.equal(first.total, 102);
  assert.equal(first.next, `browse w-4 --all --cursor ${BROWSE_PAGE}`);
  assert.ok(Buffer.byteLength(JSON.stringify(first)) <= BUDGET);
  const last = browse(rows, 'w-4', { all: true, cursor: 80 });
  assert.deepEqual([last.from, last.rows.length, last.next], [80, 22, undefined]);
  const tight = browse(rows, 'w-4', { all: true, budget: 1200 });
  assert.ok(Buffer.byteLength(JSON.stringify(tight)) <= 1200, 'a page past the budget is cut');
  assert.equal(tight.next, `browse w-4 --all --cursor ${tight.rows.length}`);
  // Every row reached by following `next`, none twice.
  const seen = [];
  for (let c = 0; c !== undefined;) { const p = browse(rows, 'w-4', { all: true, cursor: c, budget: 1200 }); seen.push(...p.rows.map((r) => r.id)); c = p.next ? Number(p.next.split(' ').at(-1)) : undefined; }
  assert.equal(new Set(seen).size, 102);
  // As many kinds as rows: no use grouping them, the rows are paged.
  const many = new Map(rows); // a copy's rows are a new Map when they change (`rowsOf`)
  for (let i = 0; i < 100; i++) many.set(`b-${i}`, { ...rows.get(`b-${i}`), kind: `eden:book_${i}` });
  assert.equal(browse(many, 'w-4').rows.length, BROWSE_PAGE);
});

test('related: part of, parts, near (same nearest row, within 10 m, at most eight) and the three nearest of its kind', () => {
  const rows = base();
  for (let i = 0; i < 12; i++) rows.set(`c-${i}`, row(`c-${i}`, `cup ${i}`, 'eden:cup', 'w-4', { scale: 'thing', up: [LIVING, HOUSE, WORLD], level: 0, pos: [2, 0, 0.5 * (i + 1)] })[1]);
  const piano = related(rows, 'w-5');
  assert.deepEqual(piano.partOf.map((p) => p.name), ['Living room', 'Eden house 3', 'Eden']);
  assert.equal(piano.parts, undefined);
  assert.equal(piano.near.length, 8, 'at most eight');
  assert.deepEqual(piano.near.slice(0, 2).map((n) => [n.name, n.metres]), [['cup 0', 0.5], ['cup 1', 1]]);
  assert.ok(piano.near.every((n) => n.metres <= 10));
  assert.deepEqual(piano.sameKind.map((s) => [s.id, s.metres, s.in]), [['w-10', 38, 'Eden']], 'the other piano, with metres and where it is');
  const room = related(rows, 'w-4');
  assert.equal(room.parts.total, 14);
  assert.equal(room.parts.rows.length, 12);
  assert.equal(room.parts.all, 'browse w-4');
  assert.equal(room.near, undefined, 'a room drawn at its parent\'s origin has no distances');
  const sofa = related(rows, 'w-6');
  assert.ok(!sofa.near.some((n) => n.id === 'w-7'), 'the bookcase is in the house, not the living room: not near by this rule');
  assert.deepEqual(related(rows, 'nope'), {});
});

test('catalog: each kind with how many and where the nearest is to the asking Soul, a page at a time', () => {
  const rows = base(), c = catalog(rows, {}, { me: 'w-12' });
  const piano = c.kinds.find((k) => k.kind === 'eden:piano');
  assert.deepEqual(piano, { kind: 'eden:piano', count: 2, nearest: { id: 'w-5', name: 'piano', in: 'Living room, Eden house 3, Eden', metres: 102 } });
  assert.equal(c.kinds.find((k) => k.kind === 'eden:world').nearest, undefined, 'nothing places the world');
  assert.equal(c.total, c.kinds.length);
  for (let i = 0; i < 300; i++) rows.set(`k-${i}`, row(`k-${i}`, `thing ${i}`, `eden:kind_number_${i}`, 'w-1', { scale: 'thing', up: [WORLD], pos: [i, 0, 0] })[1]);
  const first = catalog(rows, {}, { me: 'w-12' });
  assert.ok(Buffer.byteLength(JSON.stringify(first)) <= BUDGET);
  assert.match(first.next, /^catalog --cursor \d+$/);
  const kinds = [];
  for (let at = 0; at !== undefined;) { const p = catalog(rows, {}, { me: 'w-12', cursor: at }); kinds.push(...p.kinds.map((k) => k.kind)); at = p.next ? Number(p.next.split(' ').at(-1)) : undefined; }
  assert.equal(new Set(kinds).size, first.total);
});

test('the commands: browse [<id>] [--cursor n], catalog [--cursor n]', () => {
  assert.deepEqual(requestOf(['browse']).req, { op: 'browse' });
  assert.deepEqual(requestOf(['browse', 'w-2', '--cursor', '40']).req, { op: 'browse', this: 'w-2', cursor: 40 });
  assert.deepEqual(requestOf(['browse', '--kind', 'eden:hall']).req, { op: 'browse', kind: 'eden:hall' });
  assert.deepEqual(requestOf(['browse', 'w-2', '--all']).req, { op: 'browse', this: 'w-2', all: true });
  assert.deepEqual(requestOf(['catalog', '--cursor', '30']).req, { op: 'catalog', cursor: 30 });
  assert.deepEqual(requestOf(['batch', '[{"browse":"w-2"}]']).req.reads, [{ op: 'browse', this: 'w-2' }]);
});
